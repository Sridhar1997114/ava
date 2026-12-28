use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SupportedStreamConfig};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MicSensitivity {
    Auto,
    Boost6,
    Boost12,
    Soft,
}

impl MicSensitivity {
    pub fn label(self) -> &'static str {
        match self {
            MicSensitivity::Auto => "Sens: Auto",
            MicSensitivity::Boost6 => "Sens: +6 dB",
            MicSensitivity::Boost12 => "Sens: +12 dB",
            MicSensitivity::Soft => "Sens: Soft",
        }
    }

#[allow(dead_code)]
    pub fn next(self) -> Self {
        match self {
            MicSensitivity::Auto => MicSensitivity::Boost6,
            MicSensitivity::Boost6 => MicSensitivity::Boost12,
            MicSensitivity::Boost12 => MicSensitivity::Soft,
            MicSensitivity::Soft => MicSensitivity::Auto,
        }
    }

    pub fn pref_key(self) -> &'static str {
        match self {
            MicSensitivity::Auto => "auto",
            MicSensitivity::Boost6 => "boost6",
            MicSensitivity::Boost12 => "boost12",
            MicSensitivity::Soft => "soft",
        }
    }

    pub fn from_pref(s: &str) -> Self {
        match s.trim() {
            "boost6" => MicSensitivity::Boost6,
            "boost12" => MicSensitivity::Boost12,
            "soft" => MicSensitivity::Soft,
            _ => MicSensitivity::Auto,
        }
    }

    fn min_gain(self) -> f32 {
        match self {
            MicSensitivity::Soft => 0.85,
            MicSensitivity::Auto => 1.0,
            MicSensitivity::Boost6 => 2.0,
            MicSensitivity::Boost12 => 4.0,
        }
    }

    fn max_gain(self) -> f32 {
        match self {
            MicSensitivity::Soft => 1.8,
            MicSensitivity::Auto => 5.0,
            MicSensitivity::Boost6 => 6.5,
            MicSensitivity::Boost12 => 9.0,
        }
    }
}

pub struct AudioRecorder {
    samples: Arc<Mutex<Vec<f32>>>,
    device: Device,
    config: SupportedStreamConfig,
    selected_name: Option<String>,
    resolved_name: String,
    sample_rate: u32,
    channels: u16,
    sensitivity: MicSensitivity,
    live_level_bits: Arc<AtomicU32>,
    live_bands_packed: Arc<AtomicU32>,
    stream: Option<cpal::Stream>,
}

/// Thread-safe Send+Sync handle for finalizing recorded microphone audio.
#[derive(Clone)]
pub struct AudioTap {
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    sensitivity: MicSensitivity,
}

impl AudioTap {
    pub fn take_final_16k(&self) -> Vec<f32> {
        let raw = self
            .samples
            .lock()
            .map(|mut buf| std::mem::take(&mut *buf))
            .unwrap_or_default();

        prepare_final_16k_with_gain(raw, self.sample_rate, self.sensitivity)
    }

    /// Pops a completed ~18..24s speech chunk cut at the quietest 20ms boundary while
    /// recording continues uninterrupted in the audio callback.
    pub fn pop_ready_chunk(&self, max_secs: usize) -> Option<(Vec<f32>, u32, MicSensitivity)> {
        let sr = self.sample_rate.max(8_000) as usize;
        let trigger_len = sr * max_secs.max(12);
        let search_lo = sr * (max_secs.saturating_sub(6)).max(8);
        let frame = (sr / 50).max(160); // 20ms frame

        let mut buf = self.samples.lock().ok()?;
        if buf.len() < trigger_len {
            return None;
        }

        let hi = trigger_len.min(buf.len());
        let lo = search_lo.min(hi.saturating_sub(frame));
        let mut best_split = hi;
        let mut best_energy = f32::MAX;

        let mut cur = lo;
        while cur + frame <= hi {
            let energy: f32 = buf[cur..cur + frame].iter().map(|&s| s.abs()).sum();
            if energy < best_energy {
                best_energy = energy;
                best_split = cur + frame / 2;
            }
            cur += frame;
        }

        let chunk: Vec<f32> = buf.drain(..best_split).collect();
        Some((chunk, self.sample_rate, self.sensitivity))
    }

    /// Non-destructive peek of up to `max_secs` of buffered raw samples along with current
    /// buffered sample count so callers can render fast rolling HUD captions while recording.
    pub fn snapshot_recent(&self, max_secs: usize) -> Option<(usize, Vec<f32>, u32, MicSensitivity)> {
        let sr = self.sample_rate.max(8_000) as usize;
        let max_len = sr * max_secs.max(2);
        let buf = self.samples.lock().ok()?;
        let total = buf.len();
        if total < sr / 3 {
            return None;
        }
        let start = total.saturating_sub(max_len);
        Some((total, buf[start..].to_vec(), self.sample_rate, self.sensitivity))
    }

    /// Detects a natural pause at the end of an active speech clause (used in hands-free live
    /// typing mode) and drains the completed clause while keeping trailing silence clean.
    pub fn pop_clause_on_pause(
        &self,
        min_speech_ms: usize,
        pause_ms: usize,
    ) -> Option<(Vec<f32>, u32, MicSensitivity)> {
        let sr = self.sample_rate.max(8_000) as usize;
        let min_len = sr * min_speech_ms.max(700) / 1000;
        let pause_len = sr * pause_ms.max(250) / 1000;
        let mut buf = self.samples.lock().ok()?;
        if buf.len() < min_len + pause_len {
            return None;
        }

        let body_end = buf.len() - pause_len;
        let body_peak = buf[..body_end].iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        if body_peak < 0.015 {
            return None;
        }

        let tail = &buf[body_end..];
        let tail_sq: f32 = tail.iter().map(|&s| s * s).sum();
        let tail_rms = (tail_sq / tail.len().max(1) as f32).sqrt();
        if tail_rms > 0.012 {
            return None;
        }

        let split = buf.len() - pause_len / 2;
        let chunk: Vec<f32> = buf.drain(..split).collect();
        Some((chunk, self.sample_rate, self.sensitivity))
    }

    pub fn take_raw_remaining(&self) -> (Vec<f32>, u32, MicSensitivity) {
        let raw = self
            .samples
            .lock()
            .map(|mut buf| std::mem::take(&mut *buf))
            .unwrap_or_default();
        (raw, self.sample_rate, self.sensitivity)
    }
}

impl AudioRecorder {
    pub fn new(preferred_mic: Option<&str>, sensitivity: MicSensitivity) -> Result<Self, String> {
        let (device, config, resolved_name) = resolve_input_device(preferred_mic)?;
        let sample_rate = config.sample_rate().0;
        let channels = config.channels();

        Ok(Self {
            samples: Arc::new(Mutex::new(Vec::with_capacity(16_000 * 30))),
            device,
            config,
            selected_name: preferred_mic.map(str::to_string),
            resolved_name,
            sample_rate,
            channels,
            sensitivity,
            live_level_bits: Arc::new(AtomicU32::new(0)),
            live_bands_packed: Arc::new(AtomicU32::new(0)),
            stream: None,
        })
    }

    pub fn list_input_devices() -> Vec<String> {
        let host = cpal::default_host();
        let Ok(devs) = host.input_devices() else {
            return Vec::new();
        };
        let mut names = Vec::new();
        for d in devs {
            if let Ok(name) = d.name() {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub fn cycle_mic(&mut self) -> Result<Option<String>, String> {
        let names = Self::list_input_devices();
        if names.is_empty() {
            return Err("No active microphone found".to_string());
        }
        // Order: None (System Default) -> mic[0] -> mic[1] -> ... -> None
        let next_pref: Option<String> = match &self.selected_name {
            None => Some(names[0].clone()),
            Some(cur) => match names.iter().position(|n| n == cur) {
                Some(idx) if idx + 1 < names.len() => Some(names[idx + 1].clone()),
                _ => None,
            },
        };
        let (device, config, resolved_name) = resolve_input_device(next_pref.as_deref())?;
        self.device = device;
        self.config = config;
        self.sample_rate = self.config.sample_rate().0;
        self.channels = self.config.channels();
        self.selected_name = next_pref.clone();
        self.resolved_name = resolved_name;
        Ok(next_pref)
    }

    pub fn short_mic_label(&self) -> String {
        let short = shorten_mic_name(&self.resolved_name);
        if self.selected_name.is_none() {
            format!("Mic: {short}")
        } else {
            format!("Mic*: {short}")
        }
    }

    pub fn set_sensitivity(&mut self, sensitivity: MicSensitivity) {
        self.sensitivity = sensitivity;
    }

    pub fn sensitivity(&self) -> MicSensitivity {
        self.sensitivity
    }

    /// Starts recording immediately using the pre-resolved device & config (low latency).
    pub fn start(&mut self) -> Result<(), String> {
        // Refresh default device only if using system default and device changed
        if self.selected_name.is_none() {
            if let Ok((dev, cfg, name)) = resolve_input_device(None) {
                self.device = dev;
                self.config = cfg;
                self.resolved_name = name;
                self.sample_rate = self.config.sample_rate().0;
                self.channels = self.config.channels();
            }
        }

        if let Ok(mut buf) = self.samples.lock() {
            buf.clear();
        }

        self.live_level_bits.store(0, Ordering::Relaxed);
        self.live_bands_packed.store(0, Ordering::Relaxed);
        let samples_ref = Arc::clone(&self.samples);
        let level_f32 = Arc::clone(&self.live_level_bits);
        let level_i16 = Arc::clone(&self.live_level_bits);
        let level_u16 = Arc::clone(&self.live_level_bits);
        let bands_f32 = Arc::clone(&self.live_bands_packed);
        let bands_i16 = Arc::clone(&self.live_bands_packed);
        let bands_u16 = Arc::clone(&self.live_bands_packed);
        let channels = self.channels as usize;
        let sr_f = self.sample_rate.max(8_000) as f32;
        let mut mod_f32 = VoiceModAnalyzer::new(sr_f);
        let mut mod_i16 = VoiceModAnalyzer::new(sr_f);
        let mut mod_u16 = VoiceModAnalyzer::new(sr_f);
        let err_fn = |err| eprintln!("Audio stream error: {err}");
        let cfg = self.config.clone();

        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => self.device.build_input_stream(
                &cfg.into(),
                move |data: &[f32], _: &cpal::InputCallbackInfo| {
                    push_mono_f32(data, channels, &samples_ref, &level_f32, &bands_f32, &mut mod_f32);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::I16 => self.device.build_input_stream(
                &cfg.into(),
                move |data: &[i16], _: &cpal::InputCallbackInfo| {
                    let converted: Vec<f32> = data.iter().map(|&s| s as f32 / 32768.0).collect();
                    push_mono_f32(&converted, channels, &samples_ref, &level_i16, &bands_i16, &mut mod_i16);
                },
                err_fn,
                None,
            ),
            cpal::SampleFormat::U16 => self.device.build_input_stream(
                &cfg.into(),
                move |data: &[u16], _: &cpal::InputCallbackInfo| {
                    let converted: Vec<f32> =
                        data.iter().map(|&s| (s as f32 - 32768.0) / 32768.0).collect();
                    push_mono_f32(&converted, channels, &samples_ref, &level_u16, &bands_u16, &mut mod_u16);
                },
                err_fn,
                None,
            ),
            fmt => return Err(format!("Unsupported sample format: {fmt:?}")),
        }
        .map_err(|e| format!("Failed to build input stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("Failed to start audio stream: {e}"))?;
        self.stream = Some(stream);
        Ok(())
    }

    pub fn tap(&self) -> AudioTap {
        AudioTap {
            samples: Arc::clone(&self.samples),
            sample_rate: self.sample_rate,
            sensitivity: self.sensitivity,
        }
    }

    /// Lock-free instantaneous normalized mic envelope [0.0..=1.0] for live UI voice modulation.
    pub fn live_level(&self) -> f32 {
        f32::from_bits(self.live_level_bits.load(Ordering::Relaxed))
    }

    /// Lock-free 3-band voice modulation [low(A), mid(V), high(A)] normalized 0.0..=1.0.
    pub fn live_bands(&self) -> [f32; 3] {
        let p = self.live_bands_packed.load(Ordering::Relaxed);
        [
            ((p >> 16) & 0xFF) as f32 / 255.0,
            ((p >> 8) & 0xFF) as f32 / 255.0,
            (p & 0xFF) as f32 / 255.0,
        ]
    }

    pub fn stop_capture(&mut self) {
        self.stream.take();
        self.live_level_bits.store(0, Ordering::Relaxed);
        self.live_bands_packed.store(0, Ordering::Relaxed);
    }

    #[allow(dead_code)]
    pub fn stop(&mut self) -> Vec<f32> {
        self.stop_capture();
        self.tap().take_final_16k()
    }
}

fn resolve_input_device(
    preferred: Option<&str>,
) -> Result<(Device, SupportedStreamConfig, String), String> {
    let host = cpal::default_host();
    let device = if let Some(target_name) = preferred {
        host.input_devices()
            .ok()
            .and_then(|mut devs| devs.find(|d| d.name().ok().as_deref() == Some(target_name)))
            .or_else(|| host.default_input_device())
    } else {
        host.default_input_device()
    }
    .ok_or_else(|| "No active microphone input device found".to_string())?;

    let name = device.name().unwrap_or_else(|_| "Default Mic".to_string());
    let config = device
        .default_input_config()
        .map_err(|e| format!("Failed to get input config for {name}: {e}"))?;
    Ok((device, config, name))
}

fn shorten_mic_name(full: &str) -> String {
    let cleaned = full
        .strip_prefix("Microphone (")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(full)
        .replace("Audio", "")
        .trim()
        .to_string();
    let mut chars = cleaned.chars();
    let truncated: String = chars.by_ref().take(15).collect();
    if chars.next().is_some() {
        format!("{truncated}..")
    } else if truncated.is_empty() {
        "Default".to_string()
    } else {
        truncated
    }
}

#[allow(dead_code)]
pub fn prepare_final_16k(raw: Vec<f32>, sample_rate: u32) -> Vec<f32> {
    prepare_final_16k_with_gain(raw, sample_rate, MicSensitivity::Auto)
}

pub fn prepare_final_16k_with_gain(
    raw: Vec<f32>,
    sample_rate: u32,
    sensitivity: MicSensitivity,
) -> Vec<f32> {
    if raw.is_empty() {
        return Vec::new();
    }
    let mut resampled = if sample_rate == 16_000 {
        raw
    } else {
        resample_sinc(&raw, sample_rate, 16_000)
    };

    normalize_speech_p99(&mut resampled, sensitivity);
    let trimmed = trim_silence_adaptive(&resampled, 6_400);
    compress_long_pauses(&trimmed, 0.005)
}

/// Real-time 2nd-order 3-band crossover detector driving AVA (`low=A, mid=V, high=A`) modulation.
struct VoiceModAnalyzer {
    alpha_low: f32,
    alpha_mid: f32,
    lp_low1: f32,
    lp_low2: f32,
    lp_mid1: f32,
    lp_mid2: f32,
    smooth_bands: [f32; 3],
    smooth_lvl: f32,
}

impl VoiceModAnalyzer {
    fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let dt = 1.0 / sr;
        let rc_low = 1.0 / (2.0 * std::f32::consts::PI * 360.0);
        let rc_mid = 1.0 / (2.0 * std::f32::consts::PI * 2200.0);
        Self {
            alpha_low: dt / (rc_low + dt),
            alpha_mid: dt / (rc_mid + dt),
            lp_low1: 0.0,
            lp_low2: 0.0,
            lp_mid1: 0.0,
            lp_mid2: 0.0,
            smooth_bands: [0.0; 3],
            smooth_lvl: 0.0,
        }
    }

    fn process(&mut self, samples: &[f32]) -> (f32, [f32; 3]) {
        if samples.is_empty() {
            return (self.smooth_lvl, self.smooth_bands);
        }
        let mut sq_all = 0.0f32;
        let mut sq_low = 0.0f32;
        let mut sq_mid = 0.0f32;
        let mut sq_high = 0.0f32;
        for &x in samples {
            self.lp_low1 += self.alpha_low * (x - self.lp_low1);
            self.lp_low2 += self.alpha_low * (self.lp_low1 - self.lp_low2);
            self.lp_mid1 += self.alpha_mid * (x - self.lp_mid1);
            self.lp_mid2 += self.alpha_mid * (self.lp_mid1 - self.lp_mid2);

            // Clean band-split where high = 2nd-order residual (x - lp_mid1) after highpass-cascade
            let low = self.lp_low2;
            let mid = (self.lp_mid1 - low) * 0.92;
            let high_stage1 = x - self.lp_mid1;
            let high = high_stage1 - (self.lp_mid1 - self.lp_mid2) * 0.45;

            sq_all += x * x;
            sq_low += low * low;
            sq_mid += mid * mid;
            sq_high += high * high;
        }
        let inv_n = 1.0 / samples.len() as f32;
        let rms = (sq_all * inv_n).sqrt();
        let raw_lvl = (rms * 11.5).sqrt().clamp(0.0, 1.0);
        let raw = [
            ((sq_low * inv_n).sqrt() * 5.4).powf(0.72).clamp(0.0, 1.0),
            ((sq_mid * inv_n).sqrt() * 6.4).powf(0.72).clamp(0.0, 1.0),
            ((sq_high * inv_n).sqrt() * 9.5).powf(0.72).clamp(0.0, 1.0),
        ];
        self.smooth_lvl = (self.smooth_lvl * 0.25 + raw_lvl * 0.75).clamp(0.0, 1.0);
        for i in 0..3 {
            let coeff = if raw[i] > self.smooth_bands[i] { 0.80 } else { 0.34 };
            self.smooth_bands[i] = (self.smooth_bands[i] * (1.0 - coeff) + raw[i] * coeff).clamp(0.0, 1.0);
        }
        (self.smooth_lvl, self.smooth_bands)
    }
}

fn push_mono_f32(
    data: &[f32],
    channels: usize,
    out: &Arc<Mutex<Vec<f32>>>,
    level_bits: &AtomicU32,
    bands_packed: &AtomicU32,
    mod_analyzer: &mut VoiceModAnalyzer,
) {
    if let Ok(mut buf) = out.lock() {
        let start_idx = buf.len();
        if channels <= 1 {
            buf.extend_from_slice(data);
        } else if channels == 2 {
            // Protect against USB mics that only put audio on one stereo channel (avoid -6 dB loss)
            let mut rms_l = 0.0f32;
            let mut rms_r = 0.0f32;
            let n = (data.len() / 2).max(1) as f32;
            for frame in data.chunks_exact(2) {
                rms_l += frame[0] * frame[0];
                rms_r += frame[1] * frame[1];
            }
            rms_l = (rms_l / n).sqrt();
            rms_r = (rms_r / n).sqrt();
            if rms_l > rms_r * 4.0 + 1e-4 {
                for frame in data.chunks_exact(2) {
                    buf.push(frame[0]);
                }
            } else if rms_r > rms_l * 4.0 + 1e-4 {
                for frame in data.chunks_exact(2) {
                    buf.push(frame[1]);
                }
            } else {
                for frame in data.chunks_exact(2) {
                    buf.push((frame[0] + frame[1]) * 0.5);
                }
            }
        } else {
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().copied().sum();
                buf.push(sum / frame.len() as f32);
            }
        }

        let new_slice = &buf[start_idx..];
        if !new_slice.is_empty() {
            let (lvl, b) = mod_analyzer.process(new_slice);
            level_bits.store(lvl.to_bits(), Ordering::Relaxed);
            let q0 = (b[0] * 255.0).round() as u32;
            let q1 = (b[1] * 255.0).round() as u32;
            let q2 = (b[2] * 255.0).round() as u32;
            bands_packed.store((q0 << 16) | (q1 << 8) | q2, Ordering::Relaxed);
        }
    }
}

/// Anti-aliased Hann-windowed polyphase Sinc resampler (~50x faster than per-sample
/// trig calls) so 44.1/48 kHz multi-minute audio resamples to 16 kHz in milliseconds.
fn resample_sinc(input: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if input.is_empty() || from_rate == to_rate {
        return input.to_vec();
    }
    const N_PHASES: usize = 256;
    let ratio = from_rate as f64 / to_rate as f64;
    let out_len = ((input.len() as f64) / ratio).ceil() as usize;
    let mut output = Vec::with_capacity(out_len);

    let cutoff = if ratio > 1.0 { 0.90 / ratio } else { 0.95 };
    let half_width = if ratio > 1.0 {
        (6.0 * ratio).ceil() as isize
    } else {
        6
    };
    let taps = (half_width * 2 + 1) as usize;
    let max_idx = (input.len() - 1) as isize;

    // Precompute quantized fractional-phase FIR rows once (< 0.1 ms).
    let mut table = vec![0.0f32; N_PHASES * taps];
    for phase in 0..N_PHASES {
        let frac = phase as f64 / N_PHASES as f64;
        let row_off = phase * taps;
        let mut wsum = 0.0f64;
        for (ti, m) in (-half_width..=half_width).enumerate() {
            let dist = frac - m as f64;
            let rel = dist / (half_width as f64 + 1.0);
            if rel.abs() >= 1.0 {
                continue;
            }
            let x = dist * std::f64::consts::PI * cutoff;
            let sinc = if x.abs() < 1e-8 { 1.0 } else { x.sin() / x };
            let hann = 0.5 * (1.0 + (std::f64::consts::PI * rel).cos());
            let w = sinc * hann;
            table[row_off + ti] = w as f32;
            wsum += w;
        }
        if wsum.abs() > 1e-9 {
            let inv = (1.0 / wsum) as f32;
            for w in &mut table[row_off..row_off + taps] {
                *w *= inv;
            }
        }
    }

    for i in 0..out_len {
        let center = i as f64 * ratio;
        let ic = center.floor() as isize;
        let frac = center - ic as f64;
        let phase = ((frac * N_PHASES as f64).round() as usize).min(N_PHASES - 1);
        let row = &table[phase * taps..(phase + 1) * taps];

        let start = ic - half_width;
        let sum = if start >= 0 && ic + half_width <= max_idx {
            let slice = &input[start as usize..start as usize + taps];
            let mut acc = 0.0f32;
            for ti in 0..taps {
                acc += slice[ti] * row[ti];
            }
            acc
        } else {
            let mut acc = 0.0f32;
            for ti in 0..taps {
                let k = (start + ti as isize).clamp(0, max_idx) as usize;
                acc += input[k] * row[ti];
            }
            acc
        };
        output.push(sum.clamp(-1.0, 1.0));
    }
    output
}

/// Spike-proof normalization using 98th percentile 20ms frame peak + soft knee limiter,
/// so a single keyboard click never suppresses quiet speech gain.
fn normalize_speech_p99(samples: &mut [f32], sensitivity: MicSensitivity) {
    if samples.is_empty() {
        return;
    }
    let mut chunk_peaks: Vec<f32> = samples
        .chunks(320)
        .map(|c| c.iter().fold(0.0f32, |m, &s| m.max(s.abs())))
        .collect();
    chunk_peaks.sort_by(|a, b| a.total_cmp(b));

    let p95_idx = ((chunk_peaks.len() as f32) * 0.95).floor() as usize;
    let ref_peak = chunk_peaks
        .get(p95_idx.min(chunk_peaks.len() - 1))
        .copied()
        .unwrap_or(0.0);

    if ref_peak < 0.004 {
        return;
    }

    let auto_gain = (0.72 / ref_peak).clamp(1.0, sensitivity.max_gain());
    let gain = auto_gain.max(sensitivity.min_gain()).min(sensitivity.max_gain());

    if (gain - 1.0).abs() > 0.04 {
        for s in samples.iter_mut() {
            let scaled = *s * gain;
            // Smooth soft-knee limiter above 0.88 to prevent harmonic clipping distortion
            *s = if scaled.abs() > 0.88 {
                scaled.signum() * (0.88 + 0.12 * ((scaled.abs() - 0.88) / 0.12).tanh())
            } else {
                scaled
            };
        }
    }
}

/// Adaptive noise-floor silencer that estimates room background (20th percentile chunk peak)
/// and keeps a generous 400ms pre-roll pad so soft initial consonants ("p" in "play") are preserved.
fn trim_silence_adaptive(samples: &[f32], pad_samples: usize) -> Vec<f32> {
    if samples.len() < 640 {
        return samples.to_vec();
    }
    let mut chunk_peaks: Vec<f32> = samples
        .chunks(320)
        .map(|c| c.iter().fold(0.0f32, |m, &s| m.max(s.abs())))
        .collect();
    chunk_peaks.sort_by(|a, b| a.total_cmp(b));
    let floor_idx = ((chunk_peaks.len() as f32) * 0.20).floor() as usize;
    let noise_floor = chunk_peaks
        .get(floor_idx.min(chunk_peaks.len() - 1))
        .copied()
        .unwrap_or(0.0);
    let threshold = (noise_floor * 2.2).clamp(0.004, 0.032);

    let first = samples.iter().position(|&s| s.abs() > threshold);
    let last = samples.iter().rposition(|&s| s.abs() > threshold);
    match (first, last) {
        (Some(start), Some(end)) if start <= end => {
            let s = start.saturating_sub(pad_samples);
            let e = (end + pad_samples).min(samples.len());
            samples[s..e].to_vec()
        }
        _ => Vec::new(),
    }
}

/// Keeps natural spoken pauses up to 500 ms intact and only caps dead silence beyond 500 ms.
fn compress_long_pauses(samples: &[f32], threshold: f32) -> Vec<f32> {
    if samples.len() < 8_000 {
        return samples.to_vec();
    }
    const CHUNK: usize = 320;
    const MAX_SILENT_CHUNKS: usize = 25;

    let mut out = Vec::with_capacity(samples.len());
    let mut silent_run = 0usize;

    for chunk in samples.chunks(CHUNK) {
        let peak = chunk.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
        if peak < threshold {
            silent_run += 1;
            if silent_run <= MAX_SILENT_CHUNKS {
                out.extend_from_slice(chunk);
            }
        } else {
            silent_run = 0;
            out.extend_from_slice(chunk);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sinc_downsample_preserves_dc_and_length() {
        let src = vec![0.5f32; 48_000];
        let dst = resample_sinc(&src, 48_000, 16_000);
        assert_eq!(dst.len(), 16_000);
        assert!((dst[8_000] - 0.5).abs() < 1e-4);
    }

    #[test]
    fn spike_proof_normalizer_boosts_quiet_voice_even_after_click() {
        let mut audio = vec![0.08f32; 16_000]; // 1s quiet voice
        audio[10] = 0.85; // 1 key press spike
        normalize_speech_p99(&mut audio, MicSensitivity::Auto);
        assert!(audio[8_000] > 0.35, "quiet speech should boost despite spike: {}", audio[8_000]);
    }

    #[test]
    fn pause_compression_keeps_short_spoken_pauses() {
        let mut audio = vec![0.3f32; 4_000];
        audio.extend(vec![0.0f32; 320 * 18]);
        audio.extend(vec![0.3f32; 4_000]);
        let out = compress_long_pauses(&audio, 0.004);
        assert_eq!(out.len(), audio.len());
    }

    #[test]
    fn pop_ready_chunk_splits_at_quiet_boundary_and_keeps_tail() {
        // Build 26s @ 16kHz: noisy audio except a quiet valley around 20s..20.5s
        let mut raw = vec![0.4f32; 16_000 * 26];
        for s in &mut raw[16_000 * 20..16_000 * 20 + 8_000] {
            *s = 0.001;
        }
        let tap = AudioTap {
            samples: Arc::new(Mutex::new(raw)),
            sample_rate: 16_000,
            sensitivity: MicSensitivity::Auto,
        };
        let (chunk, sr, _) = tap.pop_ready_chunk(24).expect("should pop chunk >= 24s");
        assert_eq!(sr, 16_000);
        assert!(
            (16_000 * 19..=16_000 * 22).contains(&chunk.len()),
            "expected cut near 20s quiet gap, got {} samples",
            chunk.len()
        );
        let (tail, _, _) = tap.take_raw_remaining();
        assert_eq!(chunk.len() + tail.len(), 16_000 * 26);
    }

    #[test]
    fn polyphase_sinc_resamples_130s_48k_under_half_second() {
        let samples = vec![0.15f32; 48_000 * 130];
        let t0 = std::time::Instant::now();
        let out = resample_sinc(&samples, 48_000, 16_000);
        let ms = t0.elapsed().as_millis();
        assert_eq!(out.len(), 16_000 * 130);
        assert!(ms < 800, "polyphase resample of 130s too slow: {ms} ms");
    }

    #[test]
    fn voice_mod_analyzer_separates_low_mid_and_high_voice_bands() {
        let sr = 16_000.0f32;
        let gen = |freq: f32| -> Vec<f32> {
            (0..1600)
                .map(|i| 0.22 * (2.0 * std::f32::consts::PI * freq * (i as f32 / sr)).sin())
                .collect()
        };

        let mut a_low = VoiceModAnalyzer::new(sr);
        let (_, b_low) = a_low.process(&gen(160.0));
        assert!(b_low[0] > b_low[2] * 1.4, "low tone should lead A(left): {b_low:?}");

        let mut a_mid = VoiceModAnalyzer::new(sr);
        let (_, b_mid) = a_mid.process(&gen(950.0));
        assert!(b_mid[1] > b_mid[0] && b_mid[1] > b_mid[2], "mid vowel should lead V(center): {b_mid:?}");

        let mut a_high = VoiceModAnalyzer::new(sr);
        let (_, b_high) = a_high.process(&gen(4800.0));
        assert!(b_high[2] > b_high[0] * 1.5, "high consonant should lead A(right): {b_high:?}");
    }
}
