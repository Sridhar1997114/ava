#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod audio;
mod cuda_worker;
mod formatter;
mod history;
mod paste;
mod stt;
mod supporter;
mod tts;
mod updater;
#[cfg(target_os = "macos")]
mod mac_ui;
#[cfg(target_os = "windows")]
mod ui;
#[cfg(target_os = "windows")]
mod win_gfx;

use audio::{AudioRecorder, AudioTap, MicSensitivity};
use history::HistoryStore;
#[cfg(target_os = "windows")]
use supporter::SupporterStore;
#[cfg(not(target_os = "windows"))]
#[allow(unused_imports)]
use supporter::SupporterStore;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Sender},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use stt::{LangMode, ModelTier, SttEngine};
use tray_icon::{
    menu::{Menu, MenuEvent, MenuItem},
    Icon, TrayIconBuilder, TrayIconEvent,
};
use tts::TtsEngine;
use winit::event_loop::{ControlFlow, EventLoop};

#[derive(Clone, Copy)]
enum TrayState {
    Idle,
    Recording,
    Processing,
}

#[derive(Clone, Copy)]
enum StatusKind {
    Idle,
    Recording,
    Processing,
    Speaking,
    Success,
    Error,
}

enum AppEvent {
    Tray(TrayState),
    Transcript(String, bool),
    MarkReadAloud,
    LiveText(String),
    Status(String, StatusKind),
    ModelAndLang(String, String),
    UpdateState {
        label: String,
        ready: bool,
        staged_exe: Option<std::path::PathBuf>,
        mac_url: Option<String>,
        store_uri: Option<String>,
        status_msg: Option<(String, StatusKind)>,
    },
    #[cfg(target_os = "macos")]
    EngineReady(Arc<SttEngine>),
    #[cfg(target_os = "macos")]
    EngineFailed(String),
    #[cfg(target_os = "windows")]
    MicTestFinish,
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
}

#[cfg(target_os = "macos")]
fn is_option_command_held() -> bool {
    const COMBINED_SESSION_STATE: i32 = 0;
    const MASK_SHIFT: u64 = 0x0002_0000;
    const MASK_CONTROL: u64 = 0x0004_0000;
    const MASK_ALTERNATE: u64 = 0x0008_0000;
    const MASK_COMMAND: u64 = 0x0010_0000;
    unsafe {
        let flags = CGEventSourceFlagsState(COMBINED_SESSION_STATE);
        let opt = (flags & MASK_ALTERNATE) != 0;
        let cmd = (flags & MASK_COMMAND) != 0;
        let ctrl = (flags & MASK_CONTROL) != 0;
        let shift = (flags & MASK_SHIFT) != 0;
        opt && cmd && !ctrl && !shift
    }
}

#[cfg(target_os = "windows")]
fn is_ctrl_win_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_RWIN,
    };
    unsafe {
        let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
        let lwin = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0;
        let rwin = (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
        ctrl && (lwin || rwin)
    }
}

#[cfg(target_os = "windows")]
fn is_ctrl_space_only_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SPACE,
    };
    unsafe {
        let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
        let space = (GetAsyncKeyState(VK_SPACE as i32) as u16 & 0x8000) != 0;
        let lwin = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0;
        let rwin = (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
        let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
        let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
        ctrl && space && !lwin && !rwin && !alt && !shift
    }
}

#[cfg(target_os = "windows")]
fn is_ctrl_shift_space_held() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT, VK_SPACE,
    };
    unsafe {
        let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
        let shift = (GetAsyncKeyState(VK_SHIFT as i32) as u16 & 0x8000) != 0;
        let space = (GetAsyncKeyState(VK_SPACE as i32) as u16 & 0x8000) != 0;
        let lwin = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0;
        let rwin = (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
        let alt = (GetAsyncKeyState(VK_MENU as i32) as u16 & 0x8000) != 0;
        ctrl && shift && space && !lwin && !rwin && !alt
    }
}

#[cfg(target_os = "windows")]
fn suppress_windows_start_menu() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    };
    unsafe {
        let mut inputs: [INPUT; 2] = std::mem::zeroed();
        inputs[0].r#type = INPUT_KEYBOARD;
        inputs[0].Anonymous.ki = KEYBDINPUT {
            wVk: 0xFF,
            wScan: 0,
            dwFlags: 0,
            time: 0,
            dwExtraInfo: 0,
        };
        inputs[1].r#type = INPUT_KEYBOARD;
        inputs[1].Anonymous.ki = KEYBDINPUT {
            wVk: 0xFF,
            wScan: 0,
            dwFlags: KEYEVENTF_KEYUP,
            time: 0,
            dwExtraInfo: 0,
        };
        SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32);
    }
}

fn create_tray_icon(state: TrayState) -> Icon {
    const IDLE_RGBA: &[u8] = include_bytes!("../assets/tray_idle.rgba");
    const REC_RGBA: &[u8] = include_bytes!("../assets/tray_recording.rgba");
    const PROC_RGBA: &[u8] = include_bytes!("../assets/tray_processing.rgba");

    let bytes = match state {
        TrayState::Idle => IDLE_RGBA,
        TrayState::Recording => REC_RGBA,
        TrayState::Processing => PROC_RGBA,
    };
    Icon::from_rgba(bytes.to_vec(), 32, 32).expect("Valid tray icon")
}

enum DictationCmd {
    Preview(Vec<f32>, u32, MicSensitivity),
    LiveClause(Vec<f32>, u32, MicSensitivity),
    Chunk(Vec<f32>, u32, MicSensitivity),
    Finish(Vec<f32>, u32, MicSensitivity, Instant, bool),
}

struct ActiveDictation {
    tx: Sender<DictationCmd>,
    stop_preview: Arc<AtomicBool>,
}

/// Spawns one silent background worker per dictation session supporting:
/// - Background 22s chunk pipelining
/// - Near-live Parakeet HUD rolling captions (`Preview`)
/// - Pause-triggered direct Unicode clause insertion (`LiveClause`, hands-free mode)
fn start_streaming_dictation(
    engine_slot: &Arc<Mutex<Arc<SttEngine>>>,
    ev_tx: Sender<AppEvent>,
) -> ActiveDictation {
    let engine = {
        let guard = engine_slot.lock().expect("STT lock poisoned");
        Arc::clone(&*guard)
    };
    let (tx, rx) = mpsc::channel::<DictationCmd>();
    let stop_preview = Arc::new(AtomicBool::new(false));
    let preview_cancel = Arc::clone(&stop_preview);

    thread::spawn(move || {
        let mut combined = String::new();
        let mut used_any_gpu = false;
        let mut total_16k_samples = 0usize;

        while let Ok(cmd) = rx.recv() {
            match cmd {
                DictationCmd::Preview(raw, sr, sens) => {
                    if preview_cancel.load(Ordering::Relaxed) || !engine.tier.is_parakeet() {
                        continue;
                    }
                    let audio = audio::prepare_final_16k_with_gain(raw, sr, sens);
                    if audio.len() < 3_200 || preview_cancel.load(Ordering::Relaxed) {
                        continue;
                    }
                    if let Ok(out) = engine.transcribe_with_backend(&audio) {
                        if !preview_cancel.load(Ordering::Relaxed) && !out.text.trim().is_empty() {
                            let rolling = if combined.is_empty() {
                                out.text.trim().to_string()
                            } else {
                                format!("{} {}", combined.trim(), out.text.trim())
                            };
                            let _ = ev_tx.send(AppEvent::LiveText(rolling));
                        }
                    }
                }
                DictationCmd::LiveClause(raw, sr, sens) => {
                    let audio = audio::prepare_final_16k_with_gain(raw, sr, sens);
                    total_16k_samples += audio.len();
                    if audio.len() < 3_200 {
                        continue;
                    }
                    let tail = if combined.is_empty() {
                        None
                    } else {
                        Some(combined.as_str())
                    };
                    if let Ok(out) = engine.transcribe_with_context(&audio, tail) {
                        used_any_gpu |= out.used_gpu;
                        let seg = formatter::format_transcript(out.text.trim());
                        if !seg.is_empty() {
                            if !combined.is_empty() {
                                combined.push(' ');
                            }
                            combined.push_str(&seg);
                            let _ = paste::type_live_text(&format!("{seg} "));
                            let _ = ev_tx.send(AppEvent::LiveText(combined.clone()));
                        }
                    }
                }
                DictationCmd::Chunk(raw, sr, sens) => {
                    let audio = audio::prepare_final_16k_with_gain(raw, sr, sens);
                    total_16k_samples += audio.len();
                    if audio.len() < 3_200 {
                        continue;
                    }
                    let tail = if combined.is_empty() {
                        None
                    } else {
                        Some(combined.as_str())
                    };
                    match engine.transcribe_with_context(&audio, tail) {
                        Ok(out) => {
                            used_any_gpu |= out.used_gpu;
                            if !out.text.is_empty() {
                                if !combined.is_empty() {
                                    combined.push(' ');
                                }
                                combined.push_str(&out.text);
                                let _ = ev_tx.send(AppEvent::LiveText(combined.clone()));
                            }
                        }
                        Err(e) => {
                            eprintln!("Background chunk transcribe warning: {e}");
                        }
                    }
                }
                DictationCmd::Finish(raw_tail, sr, sens, released_at, hands_free) => {
                    let tail_16k = audio::prepare_final_16k_with_gain(raw_tail, sr, sens);
                    total_16k_samples += tail_16k.len();
                    let duration_s = total_16k_samples as f32 / 16_000.0;

                    if total_16k_samples < 3_200 && combined.is_empty() {
                        let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
                        let _ = ev_tx.send(AppEvent::Status(
                            format!("Too short ({duration_s:.1}s)  •  Hold [Ctrl + Win]"),
                            StatusKind::Idle,
                        ));
                        break;
                    }

                    let tail_ctx = if combined.is_empty() {
                        None
                    } else {
                        Some(combined.as_str())
                    };
                    let final_res = if tail_16k.len() >= 3_200 {
                        engine.transcribe_with_context(&tail_16k, tail_ctx)
                    } else {
                        Ok(stt::TranscribeOutput {
                            text: String::new(),
                            used_gpu: used_any_gpu,
                        })
                    };

                    match final_res {
                        Ok(out) => {
                            used_any_gpu |= out.used_gpu;
                            let seg = out.text.trim();
                            if hands_free {
                                if !seg.is_empty() {
                                    let fmt_seg = formatter::format_transcript(seg);
                                    if !fmt_seg.is_empty() {
                                        let _ = paste::type_live_text(&fmt_seg);
                                        if !combined.is_empty() {
                                            combined.push(' ');
                                        }
                                        combined.push_str(&fmt_seg);
                                    }
                                }
                            } else if !seg.is_empty() {
                                if !combined.is_empty() {
                                    combined.push(' ');
                                }
                                combined.push_str(seg);
                            }

                            let final_raw = combined.trim();
                            if final_raw.is_empty() {
                                let _ = ev_tx.send(AppEvent::Status(
                                    "No speech detected  •  Hold [Ctrl + Win]".to_string(),
                                    StatusKind::Idle,
                                ));
                            } else {
                                let formatted = if hands_free {
                                    final_raw.to_string()
                                } else {
                                    let f = formatter::format_transcript(final_raw);
                                    if let Err(e) = paste::copy_and_paste(&f) {
                                        eprintln!("Paste error (text is in clipboard): {e}");
                                    }
                                    f
                                };
                                let ms = released_at.elapsed().as_millis();
                                let accel = if used_any_gpu { "GPU" } else { "CPU" };
                                let _ = ev_tx.send(AppEvent::Transcript(formatted, hands_free));
                                let _ = ev_tx.send(AppEvent::Status(
                                    format!("Pasted in {ms} ms {accel} ({duration_s:.1}s)"),
                                    StatusKind::Success,
                                ));
                            }
                        }
                        Err(e) => {
                            if !hands_free && !combined.trim().is_empty() {
                                let formatted = formatter::format_transcript(combined.trim());
                                let _ = paste::copy_and_paste(&formatted);
                                let _ = ev_tx.send(AppEvent::Transcript(formatted, false));
                            }
                            let _ = ev_tx.send(AppEvent::Status(
                                format!("Error: {e}"),
                                StatusKind::Error,
                            ));
                        }
                    }
                    let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
                    break;
                }
            }
        }
    });

    ActiveDictation { tx, stop_preview }
}

fn spawn_transcribe(
    tap: AudioTap,
    engine_slot: Arc<Mutex<Arc<SttEngine>>>,
    ev_tx: Sender<AppEvent>,
    auto_paste: bool,
) {
    let _ = ev_tx.send(AppEvent::Tray(TrayState::Processing));
    let _ = ev_tx.send(AppEvent::Status(
        "Transcribing...".to_string(),
        StatusKind::Processing,
    ));

    thread::spawn(move || {
        let audio = tap.take_final_16k();
        let duration_s = audio.len() as f32 / 16_000.0;
        if audio.len() < 3_200 {
            #[cfg(target_os = "macos")]
            let hint = "⌥ Option + ⌘ Command";
            #[cfg(not(target_os = "macos"))]
            let hint = "Ctrl + Win";
            let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
            let _ = ev_tx.send(AppEvent::Status(
                format!("Too short ({duration_s:.1}s)  •  Hold [{hint}]"),
                StatusKind::Idle,
            ));
            return;
        }

        let engine = {
            let guard = engine_slot.lock().expect("STT lock poisoned");
            Arc::clone(&*guard)
        };
        let t0 = Instant::now();
        match engine.transcribe_with_backend(&audio) {
            Ok(out) if !out.text.is_empty() => {
                let formatted = formatter::format_transcript(&out.text);
                let ms = t0.elapsed().as_millis();
                if auto_paste {
                    if let Err(e) = paste::copy_and_paste(&formatted) {
                        eprintln!("Paste error (text is in clipboard): {e}");
                    }
                } else if let Ok(mut cb) = arboard::Clipboard::new() {
                    let _ = cb.set_text(formatted.clone());
                }
                let accel = if out.used_gpu { "GPU" } else { "CPU" };
                #[cfg(target_os = "macos")]
                let hint = "⌥ Option + ⌘ Command";
                #[cfg(not(target_os = "macos"))]
                let hint = "Ctrl + Win";
                let verb = if auto_paste { "Pasted" } else { "Copied" };
                let _ = ev_tx.send(AppEvent::Transcript(formatted, false));
                let _ = ev_tx.send(AppEvent::Status(
                    format!("{verb} in {ms} ms {accel} ({duration_s:.1}s)  •  Hold [{hint}]"),
                    StatusKind::Success,
                ));
            }
            Ok(_) => {
                #[cfg(target_os = "macos")]
                let hint = "⌥ Option + ⌘ Command";
                #[cfg(not(target_os = "macos"))]
                let hint = "Ctrl + Win";
                let _ = ev_tx.send(AppEvent::Status(
                    format!("No speech detected  •  Hold [{hint}]"),
                    StatusKind::Idle,
                ));
            }
            Err(e) => {
                let _ = ev_tx.send(AppEvent::Status(
                    format!("Error: {e}"),
                    StatusKind::Error,
                ));
            }
        }
        let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
    });
}

fn time_compare_subtitle(history: &HistoryStore) -> String {
    format!("vs {} typing", history.typing_time_short())
}

fn export_and_reveal_markdown(history: &HistoryStore, supporter_active: bool) -> Result<String, String> {
    let path = history.export_markdown_to_downloads_with_supporter(supporter_active)?;
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .args([format!("/select,{}", path.display())])
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .spawn();
    }
    Ok(path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string()))
}

fn spawn_manual_update_check(
    update_busy: &Arc<AtomicBool>,
    store_managed: bool,
    ev_tx: &Sender<AppEvent>,
    #[cfg(target_os = "windows")] window: Option<&ui::AvaWindow>,
) {
    if update_busy.swap(true, Ordering::SeqCst) {
        return;
    }
    #[cfg(target_os = "windows")]
    if let Some(w) = window {
        w.set_update_ui("Checking…", false);
        w.set_status("Checking for AVA updates...", ui::VisualState::Processing);
    }
    #[cfg(target_os = "macos")]
    mac_ui::set_status("Checking for AVA updates...", 2);

    let tx = ev_tx.clone();
    let busy = Arc::clone(update_busy);
    thread::spawn(move || {
        run_update_worker(&tx, false, store_managed);
        busy.store(false, Ordering::SeqCst);
    });
}

fn run_update_worker(tx: &Sender<AppEvent>, silent: bool, store_managed: bool) {
    updater::record_check_now();
    match updater::check_latest_release() {
        Ok(updater::ReleaseCheck::UpToDate { current }) => {
            if !silent {
                let _ = tx.send(AppEvent::UpdateState {
                    label: "Up to date".to_string(),
                    ready: false,
                    staged_exe: None,
                    mac_url: None,
                    store_uri: None,
                    status_msg: Some((
                        format!("AVA v{current} is up to date"),
                        StatusKind::Success,
                    )),
                });
            }
        }
        Ok(updater::ReleaseCheck::Available { tag, version, .. }) => {
            #[cfg(target_os = "windows")]
            if store_managed {
                let _ = tx.send(AppEvent::UpdateState {
                    label: format!("Store v{version}"),
                    ready: true,
                    staged_exe: None,
                    mac_url: None,
                    store_uri: Some(updater::STORE_PDP_URI.to_string()),
                    status_msg: Some((
                        format!("AVA v{version} available · Click Store v{version} to open Microsoft Store"),
                        StatusKind::Success,
                    )),
                });
                return;
            }
            #[cfg(not(target_os = "windows"))]
            let _ = store_managed;
            #[cfg(target_os = "windows")]
            {
                let _ = tx.send(AppEvent::UpdateState {
                    label: "Downloading…".to_string(),
                    ready: false,
                    staged_exe: None,
                    mac_url: None,
                    store_uri: None,
                    status_msg: if silent {
                        None
                    } else {
                        Some((format!("Downloading AVA v{version}..."), StatusKind::Processing))
                    },
                });
                match updater::download_windows_update(&tag) {
                    Ok((ver, path)) => {
                        let _ = tx.send(AppEvent::UpdateState {
                            label: format!("Install v{ver}"),
                            ready: true,
                            staged_exe: Some(path),
                            mac_url: None,
                            store_uri: None,
                            status_msg: Some((
                                format!("AVA v{ver} ready · Click Install v{ver} to update"),
                                StatusKind::Success,
                            )),
                        });
                    }
                    Err(e) => {
                        let _ = tx.send(AppEvent::UpdateState {
                            label: if silent {
                                "Check Updates".to_string()
                            } else {
                                "Retry Update".to_string()
                            },
                            ready: false,
                            staged_exe: None,
                            mac_url: None,
                            store_uri: None,
                            status_msg: if silent {
                                None
                            } else {
                                Some((format!("Update download failed: {e}"), StatusKind::Error))
                            },
                        });
                    }
                }
            }
            #[cfg(target_os = "macos")]
            {
                let url = updater::mac_download_url(&tag);
                let _ = tx.send(AppEvent::UpdateState {
                    label: format!("Get v{version}"),
                    ready: true,
                    staged_exe: None,
                    mac_url: Some(url),
                    store_uri: None,
                    status_msg: Some((
                        format!("AVA v{version} available · Open Tray -> Install Update"),
                        StatusKind::Success,
                    )),
                });
            }
            #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
            {
                let _ = (tag, version);
            }
        }
        Err(e) => {
            if !silent {
                let _ = tx.send(AppEvent::UpdateState {
                    label: "Retry Update".to_string(),
                    ready: false,
                    staged_exe: None,
                    mac_url: None,
                    store_uri: None,
                    status_msg: Some((e, StatusKind::Error)),
                });
            }
        }
    }
}

fn main() {
    let is_smoke = std::env::args().any(|a| a == "--smoke-test");
    #[cfg(target_os = "windows")]
    if !is_smoke && updater::try_apply_pending_update_at_startup() {
        return;
    }

    let saved_model = history::load_model_pref().and_then(|s| ModelTier::from_pref(&s));
    let saved_lang = history::load_lang_pref()
        .map(|s| LangMode::from_pref(&s))
        .unwrap_or(LangMode::English);

    #[cfg(not(target_os = "macos"))]
    let initial_engine = Arc::new(
        SttEngine::load_preferred(saved_model, saved_lang)
            .expect("Failed to initialize AVA speech engine"),
    );
    #[cfg(not(target_os = "macos"))]
    let init_tier_lbl = initial_engine.ui_model_label().to_string();
    #[cfg(not(target_os = "macos"))]
    let init_lang_lbl = initial_engine.ui_lang_label().to_string();

    #[cfg(target_os = "macos")]
    let mac_init_engine: Option<Arc<SttEngine>> = if is_smoke || SttEngine::is_default_ready(saved_model) {
        match SttEngine::load_preferred(saved_model, saved_lang) {
            Ok(eng) => Some(Arc::new(eng)),
            Err(e) => {
                eprintln!("Initial engine load deferred to background: {e}");
                None
            }
        }
    } else {
        None
    };
    #[cfg(target_os = "macos")]
    let init_tier_lbl = mac_init_engine
        .as_ref()
        .map(|e| e.ui_model_label().to_string())
        .unwrap_or_else(|| "Setting up…".to_string());
    #[cfg(target_os = "macos")]
    let init_lang_lbl = mac_init_engine
        .as_ref()
        .map(|e| e.ui_lang_label().to_string())
        .unwrap_or_else(|| "Auto".to_string());

    let saved_mic = history::load_mic_pref();
    let saved_sens = history::load_mic_gain_pref()
        .map(|s| MicSensitivity::from_pref(&s))
        .unwrap_or(MicSensitivity::Auto);
    #[cfg(not(target_os = "macos"))]
    let mut recorder = AudioRecorder::new(saved_mic.as_deref(), saved_sens)
        .expect("Failed to initialize audio recorder");
    #[cfg(not(target_os = "macos"))]
    let init_mic_lbl = recorder.short_mic_label();
    #[cfg(not(target_os = "macos"))]
    let init_sens_lbl = recorder.sensitivity().label().to_string();
    #[cfg(target_os = "macos")]
    let mut recorder: Option<AudioRecorder> = AudioRecorder::new(saved_mic.as_deref(), saved_sens).ok();

    let tts = Arc::new(TtsEngine::new());
    let mut history = HistoryStore::load();
    #[allow(unused_mut)]
    let mut supporter = SupporterStore::load();

    if is_smoke {
        if let Some(dir) = directories::ProjectDirs::from("com", "agnaa", "ava") {
            let _ = std::fs::create_dir_all(dir.data_dir());
            let _ = std::fs::write(
                dir.data_dir().join("smoke.ok"),
                format!(
                    "READY tier={} lang={} words={} typed={} voice={} saved={}",
                    init_tier_lbl,
                    init_lang_lbl,
                    history.total_words(),
                    history.typing_time_short(),
                    history.voice_time_short(),
                    history.time_saved_short()
                ),
            );
        }
        #[cfg(not(target_os = "macos"))]
        initial_engine.shutdown_gpu();
        #[cfg(target_os = "macos")]
        if let Some(ref eng) = mac_init_engine {
            eng.shutdown_gpu();
        }
        return;
    }

    #[cfg(not(target_os = "macos"))]
    let engine_slot = Arc::new(Mutex::new(initial_engine));
    #[cfg(target_os = "macos")]
    let engine_slot: Arc<Mutex<Option<Arc<SttEngine>>>> = Arc::new(Mutex::new(mac_init_engine));
    let exit_engine_slot = Arc::clone(&engine_slot);
    let model_switching = Arc::new(AtomicBool::new(false));
    let is_recording = Arc::new(AtomicBool::new(false));
    let hands_free_mode = Arc::new(AtomicBool::new(false));
    let was_live_hotkey = Arc::new(AtomicBool::new(false));
    let mut active_dictation: Option<ActiveDictation> = None;
    let mut last_chunk_check = Instant::now();
    let mut last_preview_check = Instant::now();
    let mut last_preview_len = 0usize;
    let live_preview_enabled = Arc::new(AtomicBool::new(history::load_live_preview_enabled()));
    let mic_testing = Arc::new(AtomicBool::new(false));
    let was_ctrl_space = Arc::new(AtomicBool::new(false));
    let read_busy = Arc::new(AtomicBool::new(false));
    let event_loop = EventLoop::new().expect("Failed to create event loop");

    #[cfg(target_os = "windows")]
    let hotkey_label = "Hold Ctrl+Win dictate / Ctrl+Space read";
    #[cfg(target_os = "macos")]
    let hotkey_label = "Hold Option+Command";
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let hotkey_label = "Ctrl+Space";

    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let (hotkey_manager, active_hotkey) = {
        use global_hotkey::{
            hotkey::{Code, HotKey, Modifiers},
            GlobalHotKeyManager,
        };
        let mgr = GlobalHotKeyManager::new().expect("Failed to init global hotkey");
        let hk = HotKey::new(Some(Modifiers::CONTROL), Code::Space);
        mgr.register(hk).expect("Failed to register Ctrl+Space");
        (mgr, hk)
    };
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let _keep_mgr = hotkey_manager;

    #[cfg(target_os = "windows")]
    let (ui_tx, ui_rx) = mpsc::channel::<ui::UiAction>();
    #[cfg(target_os = "windows")]
    let window = ui::AvaWindow::create(
        to_ui_entries(&history),
        history.gamify_profile(supporter.is_active()),
        &history.total_words_formatted(),
        &history.time_saved_short(),
        &time_compare_subtitle(&history),
        &init_tier_lbl,
        &init_lang_lbl,
        &init_mic_lbl,
        &init_sens_lbl,
        history::load_dark_mode(),
        history::load_hud_enabled(),
        live_preview_enabled.load(Ordering::SeqCst),
        history::is_autostart_enabled(),
        supporter.ui_info(),
        ui_tx,
    );
    let app_started_at = Instant::now();
    let mut pending_daily_nudge_at: Option<Instant> = None;
    let mut last_idle_nudge_poll = Instant::now();
    #[cfg(target_os = "windows")]
    if let Some(ref w) = window {
        w.set_status(
            "Hold Ctrl + Win to dictate",
            ui::VisualState::Idle,
        );
    }

    #[cfg(target_os = "macos")]
    let mac_arch_label = if cfg!(target_arch = "aarch64") {
        "Apple Silicon"
    } else {
        "Intel"
    };
    #[cfg(target_os = "macos")]
    let mut mac_ui_ready = false;
    #[cfg(target_os = "macos")]
    let mut mac_btn_recording = false;

    let store_managed = updater::is_packaged_store_app();
    let update_busy = Arc::new(AtomicBool::new(false));
    let mut staged_update_exe: Option<std::path::PathBuf> = None;
    let mut staged_update_ver: Option<String> = None;
    let mut mac_update_url: Option<String> = None;
    let mut store_update_uri: Option<String> = None;
    if !store_managed {
        if let Some((ver, path)) = updater::ready_pending_update() {
            #[cfg(target_os = "windows")]
            if let Some(ref w) = window {
                w.set_update_ui(&format!("Install v{ver}"), true);
            }
            staged_update_ver = Some(ver);
            staged_update_exe = Some(path);
        }
    }

    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Open AVA", true, None);
    let export_item = MenuItem::new("Export Conversation (.md)", true, None);
    let update_tray_label = match staged_update_ver {
        Some(ref v) => format!("Install Update v{v}"),
        None => "Check for Updates".to_string(),
    };
    let update_item = MenuItem::new(&update_tray_label, true, None);
    let quit_item = MenuItem::new("Quit AVA", true, None);
    let open_id = open_item.id().clone();
    let export_id = export_item.id().clone();
    let update_id = update_item.id().clone();
    let quit_id = quit_item.id().clone();
    tray_menu.append(&open_item).unwrap();
    tray_menu.append(&export_item).unwrap();
    tray_menu.append(&update_item).unwrap();
    tray_menu.append(&quit_item).unwrap();

    let (menu_tx, menu_rx) = mpsc::channel::<MenuEvent>();
    let menu_wake = event_loop.create_proxy();
    MenuEvent::set_event_handler(Some(move |ev| {
        let _ = menu_tx.send(ev);
        let _ = menu_wake.send_event(());
    }));

    let (tray_click_tx, tray_click_rx) = mpsc::channel::<TrayIconEvent>();
    let tray_wake = event_loop.create_proxy();
    TrayIconEvent::set_event_handler(Some(move |ev| {
        let _ = tray_click_tx.send(ev);
        let _ = tray_wake.send_event(());
    }));

    let mut tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(tray_menu))
        .with_menu_on_left_click(false)
        .with_tooltip(format!("AVA - AGNAA™ Voice Agent ({hotkey_label}) · © 2026 AGNAA FOUNDATION"))
        .with_icon(create_tray_icon(TrayState::Idle))
        .build()
        .ok();

    let (ev_tx, ev_rx) = mpsc::channel::<AppEvent>();
    if !is_smoke && staged_update_exe.is_none() && updater::should_auto_check() {
        let tx = ev_tx.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(4));
            run_update_worker(&tx, true, store_managed);
        });
    }
    #[cfg(target_os = "macos")]
    let mut mac_bg_started = false;
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let hotkey_rx = global_hotkey::GlobalHotKeyEvent::receiver();
    let mut exiting = false;

    #[allow(deprecated)]
    let _ = event_loop.run(move |event, elwt| {
        if exiting || matches!(event, winit::event::Event::LoopExiting) {
            elwt.exit();
            return;
        }
        elwt.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(20),
        ));

        #[cfg(target_os = "macos")]
        if !mac_ui_ready {
            mac_ui_ready = true;
            mac_ui::init(&init_tier_lbl, mac_arch_label);
            let formatted = format_mac_history(&history);
            mac_ui::set_entries(
                &formatted,
                &history.total_words_formatted(),
                &history.time_saved_short(),
            );
            let ready = engine_slot.lock().ok().and_then(|g| g.clone()).is_some();
            if !ready {
                mac_ui::set_status("Setting up… please wait", 2);
                if !mac_bg_started {
                    mac_bg_started = true;
                    let tx = ev_tx.clone();
                    thread::spawn(move || {
                        match SttEngine::load_preferred(saved_model, saved_lang) {
                            Ok(eng) => {
                                let _ = tx.send(AppEvent::EngineReady(Arc::new(eng)));
                            }
                            Err(e) => {
                                eprintln!("Background setup error: {e}");
                                let _ = tx.send(AppEvent::EngineFailed(
                                    "Setup paused — check internet and reopen AVA".to_string(),
                                ));
                            }
                        }
                    });
                }
            }
            mac_ui::show();
        }

        while let Ok(menu_event) = menu_rx.try_recv() {
            if menu_event.id == quit_id {
                exiting = true;
                drop(tray_icon.take());
                is_recording.store(false, Ordering::SeqCst);
                tts.stop();
                #[cfg(not(target_os = "macos"))]
                recorder.stop_capture();
                #[cfg(target_os = "macos")]
                if let Some(ref mut rec) = recorder {
                    rec.stop_capture();
                }
                #[cfg(target_os = "windows")]
                if let Some(ref w) = window {
                    w.destroy();
                }
                try_shutdown_engine_fast(&engine_slot);
                elwt.exit();
                return;
            } else if menu_event.id == open_id {
                #[cfg(target_os = "windows")]
                if let Some(ref w) = window {
                    w.show();
                }
                #[cfg(target_os = "macos")]
                mac_ui::show();
            } else if menu_event.id == export_id {
                let sup_act = supporter.is_active();
                match export_and_reveal_markdown(&history, sup_act) {
                    Ok(fname) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref w) = window {
                            w.set_status(&format!("Exported {fname}"), ui::VisualState::Success);
                        }
                        #[cfg(target_os = "macos")]
                        mac_ui::set_status(&format!("Exported {fname}"), 4);
                        let _ = fname;
                    }
                    Err(e) => {
                        #[cfg(target_os = "windows")]
                        if let Some(ref w) = window {
                            w.set_status(&format!("Export error: {e}"), ui::VisualState::Error);
                        }
                        #[cfg(target_os = "macos")]
                        mac_ui::set_status(&format!("Export error: {e}"), 5);
                        let _ = e;
                    }
                }
            } else if menu_event.id == update_id {
                if let Some(ref staged) = staged_update_exe {
                    match updater::launch_staged_update(staged) {
                        Ok(()) => {
                            exiting = true;
                            drop(tray_icon.take());
                            is_recording.store(false, Ordering::SeqCst);
                            tts.stop();
                            #[cfg(not(target_os = "macos"))]
                            recorder.stop_capture();
                            #[cfg(target_os = "windows")]
                            if let Some(ref w) = window {
                                w.destroy();
                            }
                            try_shutdown_engine_fast(&engine_slot);
                            elwt.exit();
                            return;
                        }
                        Err(e) => {
                            staged_update_exe = None;
                            update_item.set_text("Check for Updates");
                            #[cfg(target_os = "windows")]
                            if let Some(ref w) = window {
                                w.set_update_ui("Retry Update", false);
                                w.set_status(&e, ui::VisualState::Error);
                            }
                            let _ = e;
                        }
                    }
                } else if let Some(ref uri) = store_update_uri {
                    #[cfg(target_os = "windows")]
                    {
                        let _ = std::process::Command::new("explorer.exe").arg(uri).spawn();
                        if let Some(ref w) = window {
                            w.set_status(
                                "Opening Microsoft Store update page...",
                                ui::VisualState::Success,
                            );
                        }
                    }
                    let _ = uri;
                } else if let Some(ref url) = mac_update_url {
                    #[cfg(target_os = "macos")]
                    let _ = std::process::Command::new("open").arg(url).spawn();
                    let _ = url;
                } else {
                    spawn_manual_update_check(
                        &update_busy,
                        store_managed,
                        &ev_tx,
                        #[cfg(target_os = "windows")]
                        window.as_ref(),
                    );
                }
            }
        }

        while let Ok(click) = tray_click_rx.try_recv() {
            if matches!(
                click,
                TrayIconEvent::Click {
                    button: tray_icon::MouseButton::Left,
                    button_state: tray_icon::MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: tray_icon::MouseButton::Left,
                    ..
                }
            ) {
                #[cfg(target_os = "windows")]
                if let Some(ref w) = window {
                    w.show();
                }
                #[cfg(target_os = "macos")]
                mac_ui::show();
            }
        }

        #[cfg(target_os = "macos")]
        while let Some(act) = mac_ui::poll_action() {
            match act {
                mac_ui::MacAction::ToggleDictate => {
                    let eng_ready = engine_slot.lock().ok().and_then(|g| g.clone());
                    let Some(eng) = eng_ready else {
                        mac_ui::set_status("Setting up… please wait", 2);
                        continue;
                    };
                    if !is_recording.load(Ordering::SeqCst) {
                        if recorder.is_none() {
                            recorder = AudioRecorder::new(saved_mic.as_deref(), saved_sens).ok();
                        }
                        match recorder.as_mut() {
                            Some(rec) => match rec.start() {
                                Ok(()) => {
                                    mac_btn_recording = true;
                                    is_recording.store(true, Ordering::SeqCst);
                                    mac_ui::set_recording(true);
                                    mac_ui::set_status("Listening… click Stop when done", 1);
                                    let _ = ev_tx.send(AppEvent::Tray(TrayState::Recording));
                                }
                                Err(e) => {
                                    mac_ui::set_status(&format!("Mic error: {e}"), 5);
                                }
                            },
                            None => {
                                mac_ui::set_status("No microphone detected — connect a mic", 5);
                            }
                        }
                    } else {
                        mac_btn_recording = false;
                        is_recording.store(false, Ordering::SeqCst);
                        mac_ui::set_recording(false);
                        if let Some(ref mut rec) = recorder {
                            rec.stop_capture();
                            let _ = ev_tx.send(AppEvent::Tray(TrayState::Processing));
                            let eng_wrap = Arc::new(Mutex::new(eng));
                            spawn_transcribe(rec.tap(), eng_wrap, ev_tx.clone(), false);
                        }
                    }
                }
                mac_ui::MacAction::CopyLast => {
                    if let Some(last) = history.latest() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(last.to_string());
                            mac_ui::set_status("Copied latest transcript", 4);
                        }
                    } else {
                        mac_ui::set_status("No transcripts yet", 0);
                    }
                }
                mac_ui::MacAction::ExportMd => {
                    match export_and_reveal_markdown(&history, supporter.is_active()) {
                        Ok(fname) => mac_ui::set_status(&format!("Exported {fname}"), 4),
                        Err(e) => mac_ui::set_status(&format!("Export error: {e}"), 5),
                    }
                }
                mac_ui::MacAction::CopyUpi => {
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        let _ = cb.set_text("8826214348@ybl".to_string());
                        mac_ui::set_status("Copied UPI: 8826214348@ybl", 4);
                    }
                }
                mac_ui::MacAction::Quit => {
                    exiting = true;
                    drop(tray_icon.take());
                    is_recording.store(false, Ordering::SeqCst);
                    tts.stop();
                    if let Some(ref mut rec) = recorder {
                        rec.stop_capture();
                    }
                    try_shutdown_engine_fast(&engine_slot);
                    elwt.exit();
                    return;
                }
            }
        }

        #[cfg(target_os = "windows")]
        while let Ok(act) = ui_rx.try_recv() {
            match act {
                ui::UiAction::CopyLast => {
                    if let Some(last) = history.latest() {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(last.to_string());
                        }
                        if let Some(ref w) = window {
                            w.set_status("Copied latest dictation!", ui::VisualState::Success);
                        }
                    }
                }
                ui::UiAction::CopyEntry(idx) => {
                    if let Some(entry) = history.entries.get(idx) {
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(entry.text.clone());
                        }
                        if let Some(ref w) = window {
                            w.set_status("Copied to clipboard!", ui::VisualState::Success);
                        }
                    }
                }
                ui::UiAction::SpeakEntry(idx) => {
                    if let Some(entry) = history.entries.get(idx) {
                        let text = entry.text.clone();
                        let words = entry.word_count();
                        let _ = ev_tx.send(AppEvent::MarkReadAloud);
                        let done_tx = ev_tx.clone();
                        let _ = ev_tx.send(AppEvent::Tray(TrayState::Processing));
                        let _ = ev_tx.send(AppEvent::Status(
                            format!("Reading {words} words... (Ctrl+Space stops)"),
                            StatusKind::Speaking,
                        ));
                        tts.speak(
                            &text,
                            Some(Box::new(move || {
                                let _ = done_tx.send(AppEvent::Tray(TrayState::Idle));
                                let _ = done_tx.send(AppEvent::Status(
                                    "Ready  •  Hold [Ctrl+Win] dictate  •  [Ctrl+Space] read"
                                        .to_string(),
                                    StatusKind::Idle,
                                ));
                            })),
                        );
                    }
                }
                ui::UiAction::StopSpeech => {
                    tts.stop();
                    let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
                    let _ = ev_tx.send(AppEvent::Status(
                        "Stopped reading  •  Hold [Ctrl+Win] dictate  •  [Ctrl+Space] read"
                            .to_string(),
                        StatusKind::Idle,
                    ));
                }
                ui::UiAction::DeleteEntry(idx) => {
                    if history.remove_at_with_supporter(idx, supporter.is_active()) {
                        if let Some(ref w) = window {
                            w.set_entries(
                                to_ui_entries(&history),
                                history.gamify_profile(supporter.is_active()),
                                &history.total_words_formatted(),
                                &history.time_saved_short(),
                                &time_compare_subtitle(&history),
                            );
                            w.set_status("Entry removed", ui::VisualState::Idle);
                        }
                    }
                }
                ui::UiAction::ClearHistory => {
                    history.clear_with_supporter(supporter.is_active());
                    if let Some(ref w) = window {
                        w.set_entries(
                            to_ui_entries(&history),
                            history.gamify_profile(supporter.is_active()),
                            &history.total_words_formatted(),
                            &history.time_saved_short(),
                            &time_compare_subtitle(&history),
                        );
                        w.set_status("Feed cleared (Day-1 journal preserved)", ui::VisualState::Idle);
                    }
                }
                ui::UiAction::ExportMd => match export_and_reveal_markdown(&history, supporter.is_active()) {
                    Ok(fname) => {
                        if let Some(ref w) = window {
                            w.set_status(
                                &format!("Saved {fname} in Downloads!"),
                                ui::VisualState::Success,
                            );
                        }
                    }
                    Err(e) => {
                        if let Some(ref w) = window {
                            w.set_status(&format!("Export error: {e}"), ui::VisualState::Error);
                        }
                    }
                },
                ui::UiAction::OpenJournal => {
                    history.sync_journals(supporter.is_active());
                    match history.open_live_journal() {
                        Ok(fname) => {
                            if let Some(ref w) = window {
                                w.set_status(
                                    &format!("Opened {fname} & .txt Day-1 log"),
                                    ui::VisualState::Success,
                                );
                            }
                        }
                        Err(e) => {
                            if let Some(ref w) = window {
                                w.set_status(&format!("Journal error: {e}"), ui::VisualState::Error);
                            }
                        }
                    }
                },
                ui::UiAction::SelectModelKey(key) => {
                    if let Some(next_tier) = ModelTier::from_pref(&key) {
                        let cur_tier = engine_slot.lock().expect("STT lock poisoned").tier;
                        if cur_tier != next_tier && !model_switching.swap(true, Ordering::SeqCst) {
                            let cur = engine_slot.lock().expect("STT lock poisoned");
                            let cur_lang = cur.lang_mode();
                            let prev_cuda = cur.clone_cuda();
                            drop(cur);

                            let msg = if SttEngine::is_cached(next_tier) {
                                format!("Loading {}...", next_tier.short_label())
                            } else {
                                let approx = match next_tier {
                                    ModelTier::ParakeetV3 => "~670 MB",
                                    ModelTier::TurboV3 => "~574 MB",
                                    ModelTier::IntlSmall => "~190 MB",
                                    _ => "~60 MB",
                                };
                                format!("Downloading {} ({approx})...", next_tier.short_label())
                            };
                            let _ = ev_tx.send(AppEvent::Status(msg, StatusKind::Processing));

                            let slot = Arc::clone(&engine_slot);
                            let sw = Arc::clone(&model_switching);
                            let tx = ev_tx.clone();
                            thread::spawn(move || {
                                match SttEngine::load_tier_with_cuda(next_tier, cur_lang, prev_cuda) {
                                    Ok(new_eng) => {
                                        let new_eng = Arc::new(new_eng);
                                        let l_lbl = new_eng.ui_lang_label().to_string();
                                        let t_lbl = new_eng.ui_model_label().to_string();
                                        if let Ok(mut g) = slot.lock() {
                                            *g = new_eng;
                                        }
                                        history::save_model_pref(next_tier.pref_key());
                                        let _ = tx.send(AppEvent::ModelAndLang(t_lbl.clone(), l_lbl));
                                        let _ = tx.send(AppEvent::Status(
                                            format!("{t_lbl} · Hold Ctrl + Win"),
                                            StatusKind::Success,
                                        ));
                                    }
                                    Err(e) => {
                                        let _ = tx.send(AppEvent::Status(
                                            format!("Model switch error: {e}"),
                                            StatusKind::Error,
                                        ));
                                    }
                                }
                                sw.store(false, Ordering::SeqCst);
                            });
                        }
                    }
                }
                ui::UiAction::ToggleLang => {
                    let eng = Arc::clone(&engine_slot.lock().expect("STT lock poisoned"));
                    if eng.tier.is_parakeet() {
                        if let Some(ref w) = window {
                            w.set_status(
                                "Swift auto-detects 25 languages (use Core or Pro for 99)",
                                ui::VisualState::Idle,
                            );
                        }
                    } else if !eng.tier.is_multilingual() {
                        if let Some(ref w) = window {
                            w.set_status(
                                "Select Core or Pro for 99 languages",
                                ui::VisualState::Idle,
                            );
                        }
                    } else {
                        let next_lang = eng.lang_mode().next();
                        eng.set_lang_mode(next_lang);
                        history::save_lang_pref(next_lang.pref_key());
                        let desc = match next_lang {
                            LangMode::English => "Language: EN Fast",
                            LangMode::Auto => "Language: Auto 99 (auto-detect)",
                            LangMode::TranslateEn => "Language: Translate -> EN",
                        };
                        if let Some(ref w) = window {
                            w.set_model_and_lang(eng.ui_model_label(), next_lang.short_label());
                            w.set_status(desc, ui::VisualState::Success);
                        }
                    }
                }
                ui::UiAction::ToggleTheme(dark) => {
                    history::save_dark_mode(dark);
                }
                ui::UiAction::ToggleHud(enabled) => {
                    history::save_hud_enabled(enabled);
                }
                ui::UiAction::ToggleLivePreview(enabled) => {
                    live_preview_enabled.store(enabled, Ordering::SeqCst);
                    history::save_live_preview_enabled(enabled);
                }
                ui::UiAction::ToggleAutostart(enable) => {
                    if let Err(e) = history::set_autostart_enabled(enable) {
                        if let Some(ref w) = window {
                            w.set_status(&e, ui::VisualState::Error);
                        }
                    }
                }
                ui::UiAction::OpenSite => {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg("https://agnaa.in")
                        .spawn();
                }
                ui::UiAction::OpenRazorpay => {
                    let url = supporter::razorpay_support_url();
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(url)
                        .spawn();
                }
                ui::UiAction::VerifySupporter(raw_ref) => {
                    match supporter.verify_and_activate(&raw_ref) {
                        Ok(info) => {
                            history.sync_journals(supporter.is_active());
                            let prof = history.gamify_profile(supporter.is_active());
                            let msg = format!(
                                "Verified {} · Daily reminders muted until {}",
                                info.confirmation_id, info.until_display
                            );
                            if let Some(ref w) = window {
                                w.set_supporter(info, prof, true, Some((&msg, ui::VisualState::Success)));
                            }
                        }
                        Err(err) => {
                            if let Some(ref w) = window {
                                w.set_status(&err, ui::VisualState::Error);
                            }
                        }
                    }
                }
                ui::UiAction::ClearSupporter => {
                    supporter.clear_pass();
                    history.sync_journals(false);
                    if let Some(ref w) = window {
                        w.set_supporter(
                            supporter.ui_info(),
                            history.gamify_profile(false),
                            false,
                            Some(("Supporter pass cleared  •  Daily reminders active", ui::VisualState::Idle)),
                        );
                    }
                }
                ui::UiAction::PreviewDailyNudge => {
                    if let Some(ref w) = window {
                        w.show_daily_nudge();
                    }
                }
                ui::UiAction::CycleMic => {
                    if is_recording.load(Ordering::SeqCst) || mic_testing.load(Ordering::SeqCst) {
                        if let Some(ref w) = window {
                            w.set_status("Wait for recording to finish first", ui::VisualState::Idle);
                        }
                    } else {
                        match recorder.cycle_mic() {
                            Ok(pref) => {
                                history::save_mic_pref(pref.as_deref());
                                let m_lbl = recorder.short_mic_label();
                                let s_lbl = recorder.sensitivity().label().to_string();
                                if let Some(ref w) = window {
                                    w.set_mic_and_sens(&m_lbl, &s_lbl);
                                    w.set_status(
                                        &format!("Switched mic to {m_lbl}"),
                                        ui::VisualState::Success,
                                    );
                                }
                            }
                            Err(e) => {
                                if let Some(ref w) = window {
                                    w.set_status(&format!("Mic error: {e}"), ui::VisualState::Error);
                                }
                            }
                        }
                    }
                }
                ui::UiAction::SelectSensKey(key) => {
                    let next_s = MicSensitivity::from_pref(&key);
                    recorder.set_sensitivity(next_s);
                    history::save_mic_gain_pref(next_s.pref_key());
                    let m_lbl = recorder.short_mic_label();
                    let s_lbl = next_s.label().to_string();
                    if let Some(ref w) = window {
                        w.set_mic_and_sens(&m_lbl, &s_lbl);
                        w.set_status(
                            &format!("Mic gain: {s_lbl}"),
                            ui::VisualState::Success,
                        );
                    }
                }
                ui::UiAction::TestMic => {
                    if !is_recording.load(Ordering::SeqCst) && !mic_testing.swap(true, Ordering::SeqCst) {
                        if let Err(e) = recorder.start() {
                            mic_testing.store(false, Ordering::SeqCst);
                            if let Some(ref w) = window {
                                w.set_status(&format!("Mic test error: {e}"), ui::VisualState::Error);
                            }
                        } else {
                            if let Some(ref w) = window {
                                w.set_status(
                                    "Speak for 2 seconds to check mic level...",
                                    ui::VisualState::Recording,
                                );
                            }
                            let tx = ev_tx.clone();
                            thread::spawn(move || {
                                thread::sleep(Duration::from_millis(2000));
                                let _ = tx.send(AppEvent::MicTestFinish);
                            });
                        }
                    }
                }
                ui::UiAction::UpdateAction => {
                    if let Some(ref staged) = staged_update_exe {
                        match updater::launch_staged_update(staged) {
                            Ok(()) => {
                                exiting = true;
                                drop(tray_icon.take());
                                is_recording.store(false, Ordering::SeqCst);
                                tts.stop();
                                recorder.stop_capture();
                                if let Some(ref w) = window {
                                    w.destroy();
                                }
                                try_shutdown_engine_fast(&engine_slot);
                                elwt.exit();
                                return;
                            }
                            Err(e) => {
                                staged_update_exe = None;
                                update_item.set_text("Check for Updates");
                                if let Some(ref w) = window {
                                    w.set_update_ui("Retry Update", false);
                                    w.set_status(&e, ui::VisualState::Error);
                                }
                            }
                        }
                    } else if let Some(ref uri) = store_update_uri {
                        let _ = std::process::Command::new("explorer.exe").arg(uri).spawn();
                        if let Some(ref w) = window {
                            w.set_status(
                                "Opening Microsoft Store update page...",
                                ui::VisualState::Success,
                            );
                        }
                    } else {
                        spawn_manual_update_check(
                            &update_busy,
                            store_managed,
                            &ev_tx,
                            window.as_ref(),
                        );
                    }
                }
            }
        }

        while let Ok(ev) = ev_rx.try_recv() {
            match ev {
                AppEvent::Tray(st) => {
                    if let Some(ref icon) = tray_icon {
                        let _ = icon.set_icon(Some(create_tray_icon(st)));
                    }
                }
                AppEvent::Status(msg, kind) => {
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_status(&msg, map_status(kind));
                    }
                    #[cfg(target_os = "macos")]
                    mac_ui::set_status(&msg, map_status_code(kind));
                    let _ = (msg, kind);
                }
                AppEvent::ModelAndLang(m_lbl, l_lbl) => {
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_model_and_lang(&m_lbl, &l_lbl);
                    }
                    let _ = (m_lbl, l_lbl);
                }
                AppEvent::UpdateState {
                    label,
                    ready,
                    staged_exe,
                    mac_url,
                    store_uri,
                    status_msg,
                } => {
                    if let Some(exe) = staged_exe {
                        staged_update_exe = Some(exe);
                        update_item.set_text(&format!("{label} & Relaunch"));
                    } else if let Some(url) = mac_url {
                        mac_update_url = Some(url);
                        update_item.set_text(&format!("Download AVA ({label})"));
                    } else if let Some(uri) = store_uri {
                        store_update_uri = Some(uri);
                        update_item.set_text(&format!("Update in Store ({label})"));
                    }
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_update_ui(&label, ready);
                        if let Some((ref msg, kind)) = status_msg {
                            w.set_status(msg, map_status(kind));
                        }
                    }
                    #[cfg(target_os = "macos")]
                    if let Some((ref msg, kind)) = status_msg {
                        mac_ui::set_status(msg, map_status_code(kind));
                    }
                    let _ = (ready, &label, &status_msg);
                }
                #[cfg(target_os = "macos")]
                AppEvent::EngineReady(eng) => {
                    let lbl = eng.ui_model_label().to_string();
                    if let Ok(mut g) = engine_slot.lock() {
                        *g = Some(eng);
                    }
                    mac_ui::set_model(&lbl, mac_arch_label);
                    mac_ui::set_status("Ready · Hold ⌥ Option + ⌘ Command", 0);
                }
                #[cfg(target_os = "macos")]
                AppEvent::EngineFailed(msg) => {
                    mac_ui::set_model("Retry", mac_arch_label);
                    mac_ui::set_status(&msg, 5);
                }
                AppEvent::LiveText(text) => {
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_live_transcript(&text);
                    }
                    let _ = text;
                }
                AppEvent::Transcript(text, hf) => {
                    #[cfg(target_os = "windows")]
                    let sup_act = supporter.is_active();
                    #[cfg(not(target_os = "windows"))]
                    let sup_act = false;
                    history.append_with_supporter(&text, hf, sup_act);
                    #[cfg(target_os = "macos")]
                    {
                        let formatted = format_mac_history(&history);
                        mac_ui::set_entries(
                            &formatted,
                            &history.total_words_formatted(),
                            &history.time_saved_short(),
                        );
                    }
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_entries(
                            to_ui_entries(&history),
                            history.gamify_profile(sup_act),
                            &history.total_words_formatted(),
                            &history.time_saved_short(),
                            &time_compare_subtitle(&history),
                        );
                        if pending_daily_nudge_at.is_none()
                            && supporter.should_show_daily_nudge(history.total_words(), 15)
                        {
                            pending_daily_nudge_at = Some(Instant::now() + Duration::from_millis(1400));
                        }
                    }
                }
                AppEvent::MarkReadAloud => {
                    #[cfg(target_os = "windows")]
                    let sup_act = supporter.is_active();
                    #[cfg(not(target_os = "windows"))]
                    let sup_act = false;
                    history.mark_read_aloud(sup_act);
                    #[cfg(target_os = "windows")]
                    if let Some(ref w) = window {
                        w.set_entries(
                            to_ui_entries(&history),
                            history.gamify_profile(sup_act),
                            &history.total_words_formatted(),
                            &history.time_saved_short(),
                            &time_compare_subtitle(&history),
                        );
                    }
                }
                #[cfg(target_os = "windows")]
                AppEvent::MicTestFinish => {
                    recorder.stop_capture();
                    let audio = recorder.tap().take_final_16k();
                    mic_testing.store(false, Ordering::SeqCst);
                    let peak = audio.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
                    let pct = (peak * 100.0).round() as u32;
                    let mic_lbl = recorder.short_mic_label();
                    if let Some(ref w) = window {
                        if audio.len() < 2_400 || peak < 0.04 {
                            w.set_status(
                                &format!("Mic quiet ({pct}% on {mic_lbl}) — try +12 dB or switch Mic"),
                                ui::VisualState::Error,
                            );
                        } else {
                            w.set_status(
                                &format!("Mic clear! Level {pct}% on {mic_lbl}"),
                                ui::VisualState::Success,
                            );
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "windows")]
        {
            let held = is_ctrl_win_held();
            let live_toggle_held = is_ctrl_shift_space_held();
            let was_live_toggle = was_live_hotkey.swap(live_toggle_held, Ordering::SeqCst);
            let live_toggle_edge = live_toggle_held && !was_live_toggle;
            let was_recording = is_recording.load(Ordering::SeqCst);
            let is_hf = hands_free_mode.load(Ordering::SeqCst);

            if ((held && !is_hf) || (live_toggle_edge && !was_recording))
                && !was_recording
                && !mic_testing.load(Ordering::SeqCst)
            {
                if tts.is_speaking() {
                    tts.stop();
                }
                let start_hf = live_toggle_edge;
                if !start_hf {
                    suppress_windows_start_menu();
                }
                if let Err(e) = recorder.start() {
                    let _ = ev_tx.send(AppEvent::Status(
                        format!("Mic error: {e}"),
                        StatusKind::Error,
                    ));
                } else {
                    hands_free_mode.store(start_hf, Ordering::SeqCst);
                    active_dictation = Some(start_streaming_dictation(&engine_slot, ev_tx.clone()));
                    last_chunk_check = Instant::now();
                    last_preview_check = Instant::now();
                    last_preview_len = 0;
                    is_recording.store(true, Ordering::SeqCst);
                    let _ = ev_tx.send(AppEvent::Tray(TrayState::Recording));
                    let _ = ev_tx.send(AppEvent::Status(
                        if start_hf {
                            "Hands-free live typing... (Ctrl+Shift+Space to stop)".to_string()
                        } else {
                            "Listening live...".to_string()
                        },
                        StatusKind::Recording,
                    ));
                }
            } else if was_recording && ((is_hf && !live_toggle_edge) || (!is_hf && held)) {
                if let Some(ref w) = window {
                    w.set_live_modulation(recorder.live_level(), recorder.live_bands());
                }
                if is_hf {
                    if last_chunk_check.elapsed() >= Duration::from_millis(160) {
                        last_chunk_check = Instant::now();
                        if let Some((clause, sr, sens)) = recorder.tap().pop_clause_on_pause(1100, 420) {
                            if let Some(ref active) = active_dictation {
                                let _ = active.tx.send(DictationCmd::LiveClause(clause, sr, sens));
                            }
                        } else if let Some((raw_chunk, sr, sens)) = recorder.tap().pop_ready_chunk(22) {
                            if let Some(ref active) = active_dictation {
                                let _ = active.tx.send(DictationCmd::LiveClause(raw_chunk, sr, sens));
                            }
                        }
                    }
                } else {
                    if last_chunk_check.elapsed() >= Duration::from_millis(200) {
                        last_chunk_check = Instant::now();
                        if let Some((raw_chunk, sr, sens)) = recorder.tap().pop_ready_chunk(22) {
                            last_preview_len = 0;
                            if let Some(ref active) = active_dictation {
                                let _ = active.tx.send(DictationCmd::Chunk(raw_chunk, sr, sens));
                            }
                        }
                    }
                    if live_preview_enabled.load(Ordering::Relaxed)
                        && last_preview_check.elapsed() >= Duration::from_millis(850)
                    {
                        last_preview_check = Instant::now();
                        if let Some((total, raw_snap, sr, sens)) = recorder.tap().snapshot_recent(12) {
                            if total.saturating_sub(last_preview_len) >= (sr as usize / 2) {
                                last_preview_len = total;
                                if let Some(ref active) = active_dictation {
                                    let _ = active.tx.send(DictationCmd::Preview(raw_snap, sr, sens));
                                }
                            }
                        }
                    }
                }
            } else if was_recording && ((is_hf && live_toggle_edge) || (!is_hf && !held)) {
                let hf_done = hands_free_mode.swap(false, Ordering::SeqCst);
                is_recording.store(false, Ordering::SeqCst);
                recorder.stop_capture();
                let released_at = Instant::now();
                if let Some(active) = active_dictation.take() {
                    active.stop_preview.store(true, Ordering::SeqCst);
                    let _ = ev_tx.send(AppEvent::Tray(TrayState::Processing));
                    let _ = ev_tx.send(AppEvent::Status(
                        "Finishing...".to_string(),
                        StatusKind::Processing,
                    ));
                    let (tail_raw, sr, sens) = recorder.tap().take_raw_remaining();
                    let _ = active
                        .tx
                        .send(DictationCmd::Finish(tail_raw, sr, sens, released_at, hf_done));
                } else {
                    spawn_transcribe(recorder.tap(), Arc::clone(&engine_slot), ev_tx.clone(), true);
                }
            } else if mic_testing.load(Ordering::SeqCst) {
                if let Some(ref w) = window {
                    w.set_live_modulation(recorder.live_level(), recorder.live_bands());
                }
            } else if !held && !was_recording && !mic_testing.load(Ordering::SeqCst) {
                let space_held = is_ctrl_space_only_held();
                let was_space = was_ctrl_space.swap(space_held, Ordering::SeqCst);
                if space_held && !was_space {
                    if tts.is_speaking() {
                        tts.stop();
                        let _ = ev_tx.send(AppEvent::Tray(TrayState::Idle));
                        let _ = ev_tx.send(AppEvent::Status(
                            "Stopped reading  •  Hold [Ctrl+Win] dictate  •  [Ctrl+Space] read"
                                .to_string(),
                            StatusKind::Idle,
                        ));
                    } else if !read_busy.swap(true, Ordering::SeqCst) {
                        let busy_flag = Arc::clone(&read_busy);
                        let tts_ref = Arc::clone(&tts);
                        let tx = ev_tx.clone();
                        thread::spawn(move || {
                            let _ = tx.send(AppEvent::Status(
                                "Reading highlighted text...".to_string(),
                                StatusKind::Processing,
                            ));
                            match tts::capture_selected_text() {
                                Ok(txt) if !txt.is_empty() => {
                                    let wc = txt.split_whitespace().count();
                                    let _ = tx.send(AppEvent::MarkReadAloud);
                                    let done_tx = tx.clone();
                                    let _ = tx.send(AppEvent::Tray(TrayState::Processing));
                                    let _ = tx.send(AppEvent::Status(
                                        format!("Reading {wc} words... (Ctrl+Space stops)"),
                                        StatusKind::Speaking,
                                    ));
                                    tts_ref.speak(
                                        &txt,
                                        Some(Box::new(move || {
                                            let _ = done_tx.send(AppEvent::Tray(TrayState::Idle));
                                            let _ = done_tx.send(AppEvent::Status(
                                                "Ready  •  Hold [Ctrl+Win] dictate  •  [Ctrl+Space] read"
                                                    .to_string(),
                                                StatusKind::Idle,
                                            ));
                                        })),
                                    );
                                }
                                Ok(_) => {
                                    let _ = tx.send(AppEvent::Status(
                                        "Highlight or copy text first  •  [Ctrl+Space]"
                                            .to_string(),
                                        StatusKind::Idle,
                                    ));
                                }
                                Err(e) => {
                                    let _ = tx.send(AppEvent::Status(
                                        format!("Read error: {e}"),
                                        StatusKind::Error,
                                    ));
                                }
                            }
                            busy_flag.store(false, Ordering::SeqCst);
                        });
                    }
                }
            }

            if !is_recording.load(Ordering::Relaxed)
                && !mic_testing.load(Ordering::Relaxed)
                && !tts.is_speaking()
            {
                let due_from_dict = pending_daily_nudge_at
                    .map(|t| Instant::now() >= t)
                    .unwrap_or(false);
                let due_from_startup = if pending_daily_nudge_at.is_none()
                    && app_started_at.elapsed() >= Duration::from_secs(12)
                    && last_idle_nudge_poll.elapsed() >= Duration::from_secs(2)
                {
                    last_idle_nudge_poll = Instant::now();
                    supporter.should_show_daily_nudge(history.total_words(), 25)
                } else {
                    false
                };
                if due_from_dict || due_from_startup {
                    pending_daily_nudge_at = None;
                    if supporter.should_show_daily_nudge(history.total_words(), 15) {
                        supporter.mark_daily_nudge_shown();
                        if let Some(ref w) = window {
                            w.show_daily_nudge();
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "macos")]
        {
            let held = is_option_command_held();
            let was_recording = is_recording.load(Ordering::SeqCst);
            if held && !was_recording {
                let eng_ready = engine_slot.lock().ok().and_then(|g| g.clone());
                if eng_ready.is_none() {
                    mac_ui::set_status("Setting up… please wait", 2);
                } else {
                    if recorder.is_none() {
                        recorder = AudioRecorder::new(saved_mic.as_deref(), saved_sens).ok();
                    }
                    match recorder.as_mut() {
                        Some(rec) => match rec.start() {
                            Ok(()) => {
                                mac_btn_recording = false;
                                is_recording.store(true, Ordering::SeqCst);
                                mac_ui::set_recording(true);
                                mac_ui::set_status("Listening…", 1);
                                let _ = ev_tx.send(AppEvent::Tray(TrayState::Recording));
                            }
                            Err(e) => {
                                mac_ui::set_status(&format!("Mic error: {e}"), 5);
                            }
                        },
                        None => {
                            mac_ui::set_status("No microphone detected — connect a mic", 5);
                        }
                    }
                }
            } else if was_recording && (held || mac_btn_recording) {
                if let Some(ref rec) = recorder {
                    mac_ui::set_level(rec.live_level());
                }
            } else if !held && was_recording && !mac_btn_recording {
                is_recording.store(false, Ordering::SeqCst);
                mac_ui::set_recording(false);
                if let Some(ref mut rec) = recorder {
                    rec.stop_capture();
                    if let Some(eng) = engine_slot.lock().ok().and_then(|g| g.clone()) {
                        let _ = ev_tx.send(AppEvent::Tray(TrayState::Processing));
                        let eng_wrap = Arc::new(Mutex::new(eng));
                        spawn_transcribe(rec.tap(), eng_wrap, ev_tx.clone(), true);
                    }
                }
            }
        }

        #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
        {
            use global_hotkey::HotKeyState;
            while let Ok(hk_event) = hotkey_rx.try_recv() {
                if hk_event.id != active_hotkey.id() {
                    continue;
                }
                match hk_event.state {
                    HotKeyState::Pressed if !is_recording.load(Ordering::SeqCst) => {
                        if recorder.start().is_ok() {
                            is_recording.store(true, Ordering::SeqCst);
                            let _ = ev_tx.send(AppEvent::Tray(TrayState::Recording));
                        }
                    }
                    HotKeyState::Released if is_recording.load(Ordering::SeqCst) => {
                        is_recording.store(false, Ordering::SeqCst);
                        recorder.stop_capture();
                        spawn_transcribe(recorder.tap(), Arc::clone(&engine_slot), ev_tx.clone(), true);
                    }
                    _ => {}
                }
            }
        }
    });
    try_shutdown_engine_fast(&exit_engine_slot);
    std::process::exit(0);
}

#[cfg(not(target_os = "macos"))]
fn try_shutdown_engine_fast(slot: &Arc<Mutex<Arc<SttEngine>>>) {
    for _ in 0..8 {
        if let Ok(eng) = slot.try_lock() {
            eng.shutdown_gpu();
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "macos")]
fn try_shutdown_engine_fast(slot: &Arc<Mutex<Option<Arc<SttEngine>>>>) {
    for _ in 0..8 {
        if let Ok(g) = slot.try_lock() {
            if let Some(ref eng) = *g {
                eng.shutdown_gpu();
            }
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[cfg(target_os = "macos")]
fn format_mac_history(history: &HistoryStore) -> String {
    history
        .entries
        .iter()
        .rev()
        .take(40)
        .map(|e| format!("[{}]\n{}", e.timestamp, e.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(target_os = "macos")]
fn map_status_code(kind: StatusKind) -> i32 {
    match kind {
        StatusKind::Idle => 0,
        StatusKind::Recording => 1,
        StatusKind::Processing => 2,
        StatusKind::Speaking => 3,
        StatusKind::Success => 4,
        StatusKind::Error => 5,
    }
}

#[cfg(target_os = "windows")]
fn to_ui_entries(history: &HistoryStore) -> Vec<ui::UiEntry> {
    history
        .entries
        .iter()
        .enumerate()
        .rev()
        .map(|(idx, e)| ui::UiEntry {
            orig_index: idx,
            timestamp: e.timestamp.clone(),
            text: e.text.clone(),
            words: e.word_count(),
        })
        .collect()
}

#[cfg(target_os = "windows")]
fn map_status(kind: StatusKind) -> ui::VisualState {
    match kind {
        StatusKind::Idle => ui::VisualState::Idle,
        StatusKind::Recording => ui::VisualState::Recording,
        StatusKind::Processing => ui::VisualState::Processing,
        StatusKind::Speaking => ui::VisualState::Speaking,
        StatusKind::Success => ui::VisualState::Success,
        StatusKind::Error => ui::VisualState::Error,
    }
}
