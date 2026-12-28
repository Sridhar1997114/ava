use crate::cuda_worker::CudaWorker;
use directories::ProjectDirs;
use parakeet_rs::{ExecutionConfig, ExecutionProvider, ParakeetTDT, TimestampMode, Transcriber};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{atomic::AtomicU8, Arc, Mutex, OnceLock};
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState,
};

const PARAKEET_DIR_NAME: &str = "parakeet-tdt-0.6b-v3-int8";
const PARAKEET_BASE_URL: &str =
    "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main";
const PARAKEET_MODEL_FILES: &[&str] = &[
    "config.json",
    "vocab.txt",
    "decoder_joint-model.int8.onnx",
    "encoder-model.int8.onnx",
];

const TURBO_V3_FILENAME: &str = "ggml-large-v3-turbo-q5_0.bin";
const TURBO_V3_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";

const INTL_BASE_FILENAME: &str = "ggml-base-q5_1.bin";
const INTL_BASE_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin";

const INTL_SMALL_FILENAME: &str = "ggml-small-q5_1.bin";
const INTL_SMALL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin";

const SMALL_EN_FILENAME: &str = "ggml-small.en-q5_1.bin";
const SMALL_EN_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en-q5_1.bin";

const BASE_EN_FILENAME: &str = "ggml-base.en-q5_1.bin";
const BASE_EN_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en-q5_1.bin";

static ORT_ENV: OnceLock<Result<parakeet_rs::ort::environment::Environment, String>> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModelTier {
    ParakeetV3,
    TurboV3,
    IntlBase,
    IntlSmall,
    SmallEn,
    BaseEn,
}

impl ModelTier {
    pub fn filename(self) -> &'static str {
        match self {
            ModelTier::ParakeetV3 => PARAKEET_DIR_NAME,
            ModelTier::TurboV3 => TURBO_V3_FILENAME,
            ModelTier::IntlBase => INTL_BASE_FILENAME,
            ModelTier::IntlSmall => INTL_SMALL_FILENAME,
            ModelTier::SmallEn => SMALL_EN_FILENAME,
            ModelTier::BaseEn => BASE_EN_FILENAME,
        }
    }

    pub fn url(self) -> &'static str {
        match self {
            ModelTier::ParakeetV3 => PARAKEET_BASE_URL,
            ModelTier::TurboV3 => TURBO_V3_URL,
            ModelTier::IntlBase => INTL_BASE_URL,
            ModelTier::IntlSmall => INTL_SMALL_URL,
            ModelTier::SmallEn => SMALL_EN_URL,
            ModelTier::BaseEn => BASE_EN_URL,
        }
    }

    pub fn is_parakeet(self) -> bool {
        matches!(self, ModelTier::ParakeetV3)
    }

    pub fn is_multilingual(self) -> bool {
        matches!(
            self,
            ModelTier::TurboV3 | ModelTier::IntlBase | ModelTier::IntlSmall
        )
    }

    pub fn short_label(self) -> &'static str {
        match self {
            ModelTier::ParakeetV3 => "Swift",
            ModelTier::TurboV3 => "Ultra",
            ModelTier::IntlBase => "Core",
            ModelTier::IntlSmall => "Pro",
            ModelTier::SmallEn => "Pro EN",
            ModelTier::BaseEn => "Core EN",
        }
    }

    pub fn pref_key(self) -> &'static str {
        match self {
            ModelTier::ParakeetV3 => "parakeet-v3",
            ModelTier::TurboV3 => "turbo-v3",
            ModelTier::IntlBase => "intl-base",
            ModelTier::IntlSmall => "intl-small",
            ModelTier::SmallEn => "small-en",
            ModelTier::BaseEn => "base-en",
        }
    }

    pub fn from_pref(s: &str) -> Option<Self> {
        match s.trim() {
            "parakeet-v3" => Some(ModelTier::ParakeetV3),
            "turbo-v3" => Some(ModelTier::TurboV3),
            "intl-base" => Some(ModelTier::IntlBase),
            "intl-small" => Some(ModelTier::IntlSmall),
            "small-en" => Some(ModelTier::SmallEn),
            "base-en" => Some(ModelTier::BaseEn),
            _ => None,
        }
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LangMode {
    English = 0,
    Auto = 1,
    TranslateEn = 2,
}

impl LangMode {
    pub fn short_label(self) -> &'static str {
        match self {
            LangMode::English => "EN Fast",
            LangMode::Auto => "Auto 99",
            LangMode::TranslateEn => "Tr -> EN",
        }
    }

    pub fn next(self) -> Self {
        match self {
            LangMode::Auto => LangMode::English,
            LangMode::English => LangMode::TranslateEn,
            LangMode::TranslateEn => LangMode::Auto,
        }
    }

    pub fn pref_key(self) -> &'static str {
        match self {
            LangMode::English => "en",
            LangMode::Auto => "auto",
            LangMode::TranslateEn => "translate",
        }
    }

    pub fn from_pref(s: &str) -> Self {
        match s.trim() {
            "auto" => LangMode::Auto,
            "translate" => LangMode::TranslateEn,
            _ => LangMode::English,
        }
    }
}

pub struct TranscribeOutput {
    pub text: String,
    pub used_gpu: bool,
}

enum EngineBackend {
    Parakeet(Mutex<ParakeetTDT>),
    Whisper {
        ctx: WhisperContext,
        ctx_tier: ModelTier,
        final_state: Mutex<Option<WhisperState>>,
        threads: i32,
        gpu_model_path: Option<PathBuf>,
    },
}

pub struct SttEngine {
    backend: EngineBackend,
    pub tier: ModelTier,
    cuda: Option<Arc<CudaWorker>>,
    lang_mode: AtomicU8,
}
impl SttEngine {
    pub fn load_preferred(saved_pref: Option<ModelTier>, lang_mode: LangMode) -> Result<Self, String> {
        let cuda = CudaWorker::discover().map(Arc::new);
        let has_cuda = cuda.is_some();
        let tier = match saved_pref {
            Some(t) => t,
            None => {
                if locate_onnxruntime_dll().is_some() {
                    ModelTier::ParakeetV3
                } else if has_cuda && locate_existing_model(ModelTier::TurboV3).is_some() {
                    ModelTier::TurboV3
                } else if locate_existing_model(ModelTier::IntlSmall).is_some() {
                    ModelTier::IntlSmall
                } else if locate_existing_model(ModelTier::SmallEn).is_some() {
                    ModelTier::SmallEn
                } else if locate_existing_model(ModelTier::IntlBase).is_some() {
                    ModelTier::IntlBase
                } else {
                    ModelTier::BaseEn
                }
            }
        };
        Self::load_tier_with_cuda(tier, lang_mode, cuda)
    }

    pub fn clone_cuda(&self) -> Option<Arc<CudaWorker>> {
        self.cuda.clone()
    }

    pub fn shutdown_gpu(&self) {
        if let Some(ref c) = self.cuda {
            c.shutdown();
        }
    }

    pub fn load_tier_with_cuda(
        tier: ModelTier,
        lang_mode: LangMode,
        cuda: Option<Arc<CudaWorker>>,
    ) -> Result<Self, String> {
        if tier.is_parakeet() {
            return Self::load_parakeet(tier, lang_mode, cuda);
        }

        let model_path = ensure_model(tier)?;
        let effective_mode = if tier.is_multilingual() {
            lang_mode
        } else {
            LangMode::English
        };
        let lang_str = match effective_mode {
            LangMode::English => "en",
            LangMode::Auto | LangMode::TranslateEn => "auto",
        };

        let gpu_eligible = matches!(tier, ModelTier::TurboV3 | ModelTier::IntlSmall);
        let gpu_model_path = if cuda.is_some() && gpu_eligible {
            Some(model_path.clone())
        } else {
            None
        };

        if let (Some(ref c), Some(ref gpath)) = (&cuda, &gpu_model_path) {
            CudaWorker::ensure_model_warm_async(c, gpath.clone(), lang_str);
        }

        // Keep a compact CPU model in RAM for fast startup and immediate CPU fallback while CUDA prewarms.
        let (ctx_tier, cpu_path) = if tier == ModelTier::TurboV3 && cuda.is_some() {
            if let Some(p) = locate_existing_model(ModelTier::IntlSmall) {
                (ModelTier::IntlSmall, p)
            } else if let Some(p) = locate_existing_model(ModelTier::IntlBase) {
                (ModelTier::IntlBase, p)
            } else {
                (tier, model_path)
            }
        } else {
            (tier, model_path)
        };

        let mut params = WhisperContextParameters::default();
        params.flash_attn(true);

        let ctx = WhisperContext::new_with_params(
            cpu_path.to_str().ok_or("Invalid model path")?,
            params,
        )
        .map_err(|e| format!("Failed to load Whisper model: {e}"))?;

        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 6) as i32)
            .unwrap_or(4);

        Ok(Self {
            backend: EngineBackend::Whisper {
                ctx,
                ctx_tier,
                final_state: Mutex::new(None),
                threads,
                gpu_model_path,
            },
            tier,
            cuda,
            lang_mode: AtomicU8::new(lang_mode as u8),
        })
    }

    fn load_parakeet(
        tier: ModelTier,
        lang_mode: LangMode,
        cuda: Option<Arc<CudaWorker>>,
    ) -> Result<Self, String> {
        let model_dir = ensure_parakeet_dir()?;
        let env = get_or_init_ort_env()?;
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(2, 8))
            .unwrap_or(4);
        let cfg = ExecutionConfig::new()
            .with_environment(env)
            .with_execution_provider(ExecutionProvider::Cpu)
            .with_intra_threads(threads)
            .with_inter_threads(1);

        let mut parakeet = ParakeetTDT::from_pretrained(&model_dir, Some(cfg))
            .map_err(|e| format!("Failed to load Parakeet TDT model: {e}"))?;
        let hotwords = load_hotwords();
        if !hotwords.is_empty() {
            let refs: Vec<&str> = hotwords.iter().map(String::as_str).collect();
            parakeet.set_hotwords(&refs, 1.4);
        }

        Ok(Self {
            backend: EngineBackend::Parakeet(Mutex::new(parakeet)),
            tier,
            cuda,
            lang_mode: AtomicU8::new(lang_mode as u8),
        })
    }

    pub fn is_gpu_enabled_for_tier(&self) -> bool {
        matches!(
            &self.backend,
            EngineBackend::Whisper {
                gpu_model_path: Some(_),
                ..
            }
        ) && self.cuda.as_ref().is_some_and(|c| !c.is_disabled())
    }

    pub fn ui_model_label(&self) -> &'static str {
        let gpu = self.is_gpu_enabled_for_tier();
        match self.tier {
            ModelTier::ParakeetV3 => "Swift",
            ModelTier::TurboV3 => {
                if gpu { "Ultra GPU" } else { "Ultra" }
            }
            ModelTier::IntlSmall => {
                if gpu { "Pro GPU" } else { "Pro" }
            }
            ModelTier::IntlBase => "Core",
            ModelTier::SmallEn => "Pro EN",
            ModelTier::BaseEn => "Core EN",
        }
    }

    pub fn ui_lang_label(&self) -> &'static str {
        if self.tier.is_parakeet() {
            "Auto 25"
        } else if self.tier.is_multilingual() {
            self.lang_mode().short_label()
        } else {
            "EN Only"
        }
    }

    pub fn set_lang_mode(&self, mode: LangMode) {
        self.lang_mode.store(mode as u8, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn lang_mode(&self) -> LangMode {
        match self.lang_mode.load(std::sync::atomic::Ordering::SeqCst) {
            1 => LangMode::Auto,
            2 => LangMode::TranslateEn,
            _ => LangMode::English,
        }
    }

    pub fn is_cached(tier: ModelTier) -> bool {
        if tier.is_parakeet() {
            locate_parakeet_dir().is_some()
        } else {
            locate_existing_model(tier).is_some()
        }
    }

    #[cfg(target_os = "macos")]
    pub fn is_default_ready(saved_pref: Option<ModelTier>) -> bool {
        match saved_pref {
            Some(t) => Self::is_cached(t) && (!t.is_parakeet() || locate_onnxruntime_dll().is_some()),
            None => {
                if locate_onnxruntime_dll().is_some() {
                    locate_parakeet_dir().is_some()
                } else {
                    locate_existing_model(ModelTier::IntlSmall).is_some()
                        || locate_existing_model(ModelTier::SmallEn).is_some()
                        || locate_existing_model(ModelTier::IntlBase).is_some()
                        || locate_existing_model(ModelTier::BaseEn).is_some()
                }
            }
        }
    }

    #[cfg(test)]
    pub fn transcribe(&self, audio_16k: &[f32]) -> Result<String, String> {
        self.transcribe_with_backend(audio_16k).map(|r| r.text)
    }

    pub fn transcribe_with_backend(&self, audio_16k: &[f32]) -> Result<TranscribeOutput, String> {
        self.transcribe_with_context(audio_16k, None)
    }

    pub fn transcribe_with_context(
        &self,
        audio_16k: &[f32],
        prev_context: Option<&str>,
    ) -> Result<TranscribeOutput, String> {
        if !has_speech_energy(audio_16k) {
            return Ok(TranscribeOutput {
                text: String::new(),
                used_gpu: false,
            });
        }

        let chunks = split_long_audio_16k(audio_16k);
        match &self.backend {
            EngineBackend::Parakeet(parakeet_lock) => {
                transcribe_parakeet_chunks(parakeet_lock, &chunks)
            }
            EngineBackend::Whisper {
                ctx,
                ctx_tier,
                final_state,
                threads,
                gpu_model_path,
            } => self.transcribe_whisper_chunks(
                ctx,
                *ctx_tier,
                final_state,
                *threads,
                gpu_model_path.as_ref(),
                audio_16k.len(),
                &chunks,
                prev_context,
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn transcribe_whisper_chunks(
        &self,
        ctx: &WhisperContext,
        ctx_tier: ModelTier,
        final_state: &Mutex<Option<WhisperState>>,
        threads: i32,
        gpu_model_path: Option<&PathBuf>,
        total_len: usize,
        chunks: &[&[f32]],
        prev_context: Option<&str>,
    ) -> Result<TranscribeOutput, String> {
        let mode = self.effective_lang_mode();
        let use_fast_cpu_small = self.tier == ModelTier::IntlSmall
            && ctx_tier == ModelTier::IntlSmall
            && total_len <= 40_000;
        let translate = mode == LangMode::TranslateEn;

        if !use_fast_cpu_small {
            if let (Some(ref cuda), Some(gpu_model)) = (&self.cuda, gpu_model_path) {
                if !cuda.is_disabled() {
                    let lang_str = match mode {
                        LangMode::English => "en",
                        LangMode::Auto | LangMode::TranslateEn => "auto",
                    };
                    let mut combined = String::new();
                    let mut gpu_ok = true;
                    for chunk in chunks {
                        if !has_speech_energy(chunk) {
                            continue;
                        }
                        let tail_ctx = if combined.is_empty() {
                            prev_context
                        } else {
                            Some(combined.as_str())
                        };
                        let prompt = self.prompt_for_pass(tail_ctx);
                        match cuda.transcribe_16k(gpu_model, chunk, lang_str, translate, &prompt) {
                            Ok(seg) => append_segment(&mut combined, &seg),
                            Err(e) => {
                                eprintln!("CUDA transcribe fallback to CPU: {e}");
                                gpu_ok = false;
                                break;
                            }
                        }
                    }
                    if gpu_ok {
                        return Ok(TranscribeOutput {
                            text: combined.trim().to_string(),
                            used_gpu: true,
                        });
                    }
                }
            }
        }

        let mut guard = final_state
            .lock()
            .map_err(|_| "Whisper state lock poisoned".to_string())?;
        if guard.is_none() {
            *guard = Some(
                ctx.create_state()
                    .map_err(|e| format!("Failed to create Whisper state: {e}"))?,
            );
        }
        let state = guard.as_mut().expect("final WhisperState initialized");

        let mut combined = String::new();
        for chunk in chunks {
            if !has_speech_energy(chunk) {
                continue;
            }
            let tail_ctx = if combined.is_empty() {
                prev_context
            } else {
                Some(combined.as_str())
            };
            let prompt = self.prompt_for_pass(tail_ctx);
            let mut params = FullParams::new(SamplingStrategy::BeamSearch {
                beam_size: 2,
                patience: -1.0,
            });
            configure_common_params(&mut params, threads, mode, &prompt);
            params.set_temperature(0.0);
            params.set_temperature_inc(0.0);
            params.set_no_speech_thold(0.45);

            // Proportional encoder context cuts short-clip latency by ~8x while preserving full quality.
            let needed_frames = (chunk.len() / 320 + 96).div_ceil(64) * 64;
            if needed_frames < 1400 {
                params.set_audio_ctx(needed_frames.clamp(256, 1500) as i32);
            }

            state
                .full(params, chunk)
                .map_err(|e| format!("Whisper transcription failed: {e}"))?;

            append_segment(&mut combined, &collect_segments(state));
        }

        Ok(TranscribeOutput {
            text: combined.trim().to_string(),
            used_gpu: false,
        })
    }

    fn effective_lang_mode(&self) -> LangMode {
        if self.tier.is_multilingual() {
            self.lang_mode()
        } else {
            LangMode::English
        }
    }

    fn prompt_for_pass(&self, extra_context: Option<&str>) -> String {
        let base = build_initial_prompt();
        match extra_context {
            Some(ctx) if !ctx.trim().is_empty() => {
                // Supply tail ~24 words so Whisper aligns names, spelling, and sentence continuation.
                let words: Vec<&str> = ctx.split_whitespace().collect();
                let tail_start = words.len().saturating_sub(24);
                let tail = words[tail_start..].join(" ");
                format!("{base} Recent context: {tail}")
            }
            _ => base,
        }
    }
}
fn get_or_init_ort_env() -> Result<parakeet_rs::ort::environment::Environment, String> {
    let res = ORT_ENV.get_or_init(|| {
        let lib_name = ort_lib_names()[0];
        let dll = locate_onnxruntime_dll().ok_or_else(|| {
            format!("{lib_name} not found next to ava binary, in ort/, or app data ort directory")
        })?;
        let builder = parakeet_rs::ort::init_from(&dll)
            .map_err(|e| format!("Failed to load ONNX Runtime {}: {e}", dll.display()))?;
        builder
            .with_telemetry(false)
            .build()
            .map_err(|e| format!("Failed to initialize ONNX Runtime environment: {e}"))
    });
    res.clone()
}

fn transcribe_parakeet_chunks(
    parakeet_lock: &Mutex<ParakeetTDT>,
    chunks: &[&[f32]],
) -> Result<TranscribeOutput, String> {
    let mut parakeet = parakeet_lock
        .lock()
        .map_err(|_| "Parakeet state lock poisoned".to_string())?;
    let mut combined = String::new();
    for chunk in chunks {
        if !has_speech_energy(chunk) {
            continue;
        }
        let result = parakeet
            .transcribe_samples(chunk.to_vec(), 16_000, 1, Some(TimestampMode::Sentences))
            .map_err(|e| format!("Parakeet transcription failed: {e}"))?;
        append_segment(&mut combined, result.text.trim());
    }
    Ok(TranscribeOutput {
        text: combined.trim().to_string(),
        used_gpu: false,
    })
}

fn append_segment(combined: &mut String, seg: &str) {
    let clean = seg.trim();
    if clean.is_empty() {
        return;
    }
    if !combined.is_empty() {
        combined.push(' ');
    }
    combined.push_str(clean);
}

fn has_speech_energy(samples: &[f32]) -> bool {
    if samples.len() < 3_200 {
        return false;
    }
    let mut peak = 0.0f32;
    let mut sum_sq = 0.0f64;
    for &s in samples {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = (sum_sq / samples.len() as f64).sqrt();
    peak >= 0.004 && rms >= 0.0005
}

fn load_hotwords() -> Vec<String> {
    let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") else {
        return Vec::new();
    };
    let Ok(custom) = fs::read_to_string(dirs.data_dir().join("vocab.txt")) else {
        return Vec::new();
    };
    custom
        .split(['\n', '\r', ','])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(64)
        .map(str::to_string)
        .collect()
}

fn configure_common_params<'a>(
    params: &mut FullParams<'a, 'a>,
    threads: i32,
    mode: LangMode,
    prompt: &'a str,
) {
    params.set_n_threads(threads);
    match mode {
        LangMode::English => {
            params.set_language(Some("en"));
            params.set_translate(false);
        }
        LangMode::Auto => {
            params.set_language(None);
            params.set_translate(false);
        }
        LangMode::TranslateEn => {
            params.set_language(None);
            params.set_translate(true);
        }
    }
    params.set_no_context(true);
    params.set_no_timestamps(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_suppress_blank(true);
    params.set_suppress_nst(true);
    params.set_initial_prompt(prompt);
}

fn collect_segments(state: &whisper_rs::WhisperState) -> String {
    let num_segments = state.full_n_segments();
    let mut text = String::new();
    for i in 0..num_segments {
        if let Some(seg) = state.get_segment(i) {
            if let Ok(s) = seg.to_str() {
                text.push_str(s);
            }
        }
    }
    text.trim().to_string()
}

/// Splits recordings longer than 27s along natural quietest frames between 20s..27s
/// so long multi-minute dictations keep natural phrases and fast scaled encoding.
fn split_long_audio_16k(samples: &[f32]) -> Vec<&[f32]> {
    const MAX_CHUNK: usize = 16_000 * 27;
    const SEARCH_START: usize = 16_000 * 20;
    const WINDOW: usize = 320;

    if samples.len() <= MAX_CHUNK {
        return vec![samples];
    }

    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < samples.len() {
        let rem = samples.len() - pos;
        if rem <= MAX_CHUNK {
            out.push(&samples[pos..]);
            break;
        }
        let search_lo = pos + SEARCH_START;
        let search_hi = (pos + MAX_CHUNK).min(samples.len());
        let mut best_split = pos + 16_000 * 25;
        let mut best_energy = f32::MAX;

        let mut cur = search_lo;
        while cur + WINDOW <= search_hi {
            let energy: f32 = samples[cur..cur + WINDOW]
                .iter()
                .map(|&s| s.abs())
                .sum();
            if energy < best_energy {
                best_energy = energy;
                best_split = cur + WINDOW / 2;
            }
            cur += WINDOW;
        }

        out.push(&samples[pos..best_split]);
        pos = best_split;
    }
    out
}

fn build_initial_prompt() -> String {
    let mut base = String::from("Accurate natural English and Indian-English dictation.");
    let hotwords = load_hotwords();
    if !hotwords.is_empty() {
        base.push_str(" Vocabulary: ");
        base.push_str(&hotwords.join(", "));
    }
    base
}

fn ort_lib_names() -> &'static [&'static str] {
    #[cfg(target_os = "macos")]
    {
        &["libonnxruntime.dylib"]
    }
    #[cfg(target_os = "linux")]
    {
        &["libonnxruntime.so"]
    }
    #[cfg(target_os = "windows")]
    {
        &["onnxruntime.dll"]
    }
}

fn locate_onnxruntime_dll() -> Option<PathBuf> {
    let names = ort_lib_names();
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(5) {
            for name in names {
                for candidate in [
                    ancestor.join(name),
                    ancestor.join("ort").join(name),
                    ancestor.join("assets").join("ort").join(name),
                    ancestor.join("Frameworks").join(name),
                    ancestor.join("Resources").join("ort").join(name),
                ] {
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
        }
    }

    for name in names {
        let dev_path = PathBuf::from("assets").join("ort").join(name);
        if dev_path.is_file() {
            return Some(dev_path);
        }

        if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
            let p = dirs.data_dir().join("ort").join(name);
            if p.is_file() {
                return Some(p);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        for sys_path in [
            "/opt/homebrew/lib/libonnxruntime.dylib",
            "/usr/local/lib/libonnxruntime.dylib",
        ] {
            let p = Path::new(sys_path);
            if p.is_file() {
                return Some(p.to_path_buf());
            }
        }
    }

    None
}

fn is_valid_parakeet_dir(dir: &Path) -> bool {
    PARAKEET_MODEL_FILES.iter().all(|f| {
        let p = dir.join(f);
        p.metadata().map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
    })
}

fn locate_parakeet_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(5) {
            for candidate in [
                ancestor.join("models").join(PARAKEET_DIR_NAME),
                ancestor.join("Resources").join("models").join(PARAKEET_DIR_NAME),
                ancestor.join(PARAKEET_DIR_NAME),
                ancestor.join("assets").join(PARAKEET_DIR_NAME),
            ] {
                if is_valid_parakeet_dir(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    let dev_dir = PathBuf::from("assets").join(PARAKEET_DIR_NAME);
    if is_valid_parakeet_dir(&dev_dir) {
        return Some(dev_dir);
    }

    for dirs in [
        ProjectDirs::from("com", "agnaa", "ava"),
        ProjectDirs::from("com", "agnaa", "agnaa-flow"),
    ]
    .into_iter()
    .flatten()
    {
        let p = dirs.data_dir().join("models").join(PARAKEET_DIR_NAME);
        if is_valid_parakeet_dir(&p) {
            return Some(p);
        }
    }

    None
}

fn locate_existing_model(tier: ModelTier) -> Option<PathBuf> {
    if tier.is_parakeet() {
        return locate_parakeet_dir();
    }
    let fname = tier.filename();

    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors().take(5) {
            for candidate in [
                ancestor.join("models").join(fname),
                ancestor.join("Resources").join("models").join(fname),
                ancestor.join(fname),
            ] {
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
    }

    let dev_path = PathBuf::from("assets").join(fname);
    if dev_path.exists() {
        return Some(dev_path);
    }

    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        let p = dirs.data_dir().join("models").join(fname);
        if p.exists() {
            return Some(p);
        }
    }

    if let Some(flow_dirs) = ProjectDirs::from("com", "agnaa", "agnaa-flow") {
        let p = flow_dirs.data_dir().join("models").join(fname);
        if p.exists() {
            return Some(p);
        }
    }

    None
}

fn download_to_file(agent: &ureq::Agent, url: &str, dest_path: &Path, label: &str) -> Result<(), String> {
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("Failed to download {label}: {e}"))?;

    let tmp_path = dest_path.with_extension("part");
    let mut reader = resp.into_reader();
    let mut file = File::create(&tmp_path)
        .map_err(|e| format!("Failed to create temp file for {label}: {e}"))?;
    io::copy(&mut reader, &mut file)
        .map_err(|e| format!("Failed to write {label}: {e}"))?;
    fs::rename(&tmp_path, dest_path)
        .map_err(|e| format!("Failed to finalize {label}: {e}"))?;
    Ok(())
}

fn build_tls_agent() -> Result<ureq::Agent, String> {
    let tls = Arc::new(
        ureq::native_tls::TlsConnector::new()
            .map_err(|e| format!("Failed to initialize TLS: {e}"))?,
    );
    Ok(ureq::builder().tls_connector(tls).build())
}

fn ensure_parakeet_dir() -> Result<PathBuf, String> {
    if let Some(existing) = locate_parakeet_dir() {
        return Ok(existing);
    }

    let dirs = ProjectDirs::from("com", "agnaa", "ava")
        .ok_or_else(|| "Could not determine app data directory".to_string())?;
    let model_dir = dirs.data_dir().join("models").join(PARAKEET_DIR_NAME);
    fs::create_dir_all(&model_dir)
        .map_err(|e| format!("Failed to create Parakeet model directory: {e}"))?;

    let agent = build_tls_agent()?;
    for file in PARAKEET_MODEL_FILES {
        let dest = model_dir.join(file);
        if !dest.metadata().map(|m| m.is_file() && m.len() > 0).unwrap_or(false) {
            let url = format!("{PARAKEET_BASE_URL}/{file}");
            download_to_file(&agent, &url, &dest, file)?;
        }
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("osascript")
        .args([
            "-e",
            "display notification \"AVA is ready! Hold Option+Command to dictate.\" with title \"AVA by AGNAA\"",
        ])
        .spawn();
    Ok(model_dir)
}

fn ensure_model(tier: ModelTier) -> Result<PathBuf, String> {
    if let Some(existing) = locate_existing_model(tier) {
        return Ok(existing);
    }

    let dirs = ProjectDirs::from("com", "agnaa", "ava")
        .ok_or_else(|| "Could not determine app data directory".to_string())?;
    let model_dir = dirs.data_dir().join("models");
    fs::create_dir_all(&model_dir)
        .map_err(|e| format!("Failed to create model directory: {e}"))?;

    let fname = tier.filename();
    let model_path = model_dir.join(fname);
    if model_path.exists() {
        return Ok(model_path);
    }

    let agent = build_tls_agent()?;
    download_to_file(&agent, tier.url(), &model_path, fname)?;

    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("osascript")
        .args([
            "-e",
            "display notification \"AVA is ready! Hold Option+Command to dictate.\" with title \"AVA by AGNAA\"",
        ])
        .spawn();
    Ok(model_path)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_scaled_decode_and_long_chunk_split_work() {
        let long_audio = vec![0.1f32; 16_000 * 55];
        let chunks = split_long_audio_16k(&long_audio);
        assert!(chunks.len() >= 2 && chunks.iter().all(|c| c.len() <= 16_000 * 27));

        assert!(!has_speech_energy(&vec![0.0f32; 24_000]));
        assert!(has_speech_energy(&vec![0.05f32; 8_000]));

        let model_path = PathBuf::from("assets/ggml-base-q5_1.bin");
        if !model_path.exists() {
            return;
        }
        let mut cparams = WhisperContextParameters::default();
        cparams.flash_attn(true);
        let ctx = WhisperContext::new_with_params(model_path.to_str().unwrap(), cparams)
            .expect("Load bundled base model");
        let engine = SttEngine {
            backend: EngineBackend::Whisper {
                ctx,
                ctx_tier: ModelTier::IntlBase,
                final_state: Mutex::new(None),
                threads: 4,
                gpu_model_path: None,
            },
            tier: ModelTier::IntlBase,
            cuda: None,
            lang_mode: AtomicU8::new(LangMode::English as u8),
        };
        let audio = vec![0.0f32; 24_000];
        let res = engine.transcribe(&audio);
        assert!(res.is_ok(), "scaled transcribe errored: {res:?}");
        assert!(res.unwrap().is_empty(), "pure silence must return empty text");
    }

    #[test]
    fn parakeet_int8_loads_and_skips_silence() {
        if locate_parakeet_dir().is_none() || locate_onnxruntime_dll().is_none() {
            return;
        }
        let engine = SttEngine::load_preferred(None, LangMode::English)
            .expect("Parakeet INT8 should load as preferred default");
        assert_eq!(engine.tier, ModelTier::ParakeetV3);
        assert_eq!(engine.ui_model_label(), "Swift");
        assert_eq!(engine.ui_lang_label(), "Auto 25");

        let silence = vec![0.0f32; 32_000];
        let out = engine
            .transcribe_with_backend(&silence)
            .expect("silence transcribe must succeed");
        assert!(out.text.is_empty(), "Parakeet must skip silence without hallucination");
        assert!(!out.used_gpu);
    }

    #[test]
    #[ignore]
    fn e2e_gpu_hybrid_benchmark() {
        fn load_wav_16k(path: &str) -> Vec<f32> {
            let bytes = std::fs::read(path).expect("test wav missing");
            bytes[44..]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                .collect()
        }
        let temp = std::env::temp_dir();
        let wav2 = load_wav_16k(temp.join("ava_e2e_2s.wav").to_str().unwrap());
        let wav20 = load_wav_16k(temp.join("ava_e2e_20s.wav").to_str().unwrap());

        let t_init = std::time::Instant::now();
        let eng_turbo = SttEngine::load_preferred(None, LangMode::English).expect("init preferred");
        println!(
            "INIT tier={:?} lbl={} init_ms={}",
            eng_turbo.tier,
            eng_turbo.ui_model_label(),
            t_init.elapsed().as_millis()
        );
        std::thread::sleep(std::time::Duration::from_millis(1500));

        let t1 = std::time::Instant::now();
        let r1 = eng_turbo.transcribe_with_backend(&wav2).expect("2s");
        println!("P_2S ms={} gpu={} text={}", t1.elapsed().as_millis(), r1.used_gpu, r1.text);

        let t2 = std::time::Instant::now();
        let r2 = eng_turbo.transcribe_with_backend(&wav20).expect("20s");
        println!("P_20S ms={} gpu={} text={}", t2.elapsed().as_millis(), r2.used_gpu, r2.text);

        eng_turbo.shutdown_gpu();
    }
}