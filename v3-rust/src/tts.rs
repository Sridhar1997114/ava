use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Sender},
    Arc,
};

pub type DoneCallback = Box<dyn Fn() + Send + 'static>;

enum TtsCmd {
    Speak(String, Option<DoneCallback>),
    Stop,
}

pub struct TtsEngine {
    tx: Sender<TtsCmd>,
    speaking: Arc<AtomicBool>,
    stop_req: Arc<AtomicBool>,
}

impl TtsEngine {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<TtsCmd>();
        let speaking = Arc::new(AtomicBool::new(false));
        let stop_req = Arc::new(AtomicBool::new(false));

        let spk_flag = Arc::clone(&speaking);
        let stp_flag = Arc::clone(&stop_req);

        std::thread::spawn(move || {
            worker_loop(rx, spk_flag, stp_flag);
        });

        Self {
            tx,
            speaking,
            stop_req,
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking.load(Ordering::SeqCst)
    }

    pub fn speak(&self, text: &str, on_done: Option<DoneCallback>) {
        let clean = clean_text_for_speech(text);
        if clean.is_empty() {
            if let Some(cb) = on_done {
                cb();
            }
            return;
        }
        self.stop_req.store(false, Ordering::SeqCst);
        let _ = self.tx.send(TtsCmd::Speak(clean, on_done));
    }

    pub fn stop(&self) {
        self.stop_req.store(true, Ordering::SeqCst);
        let _ = self.tx.send(TtsCmd::Stop);
    }
}

pub fn clean_text_for_speech(raw: &str) -> String {
    let mut words = Vec::new();
    for token in raw.split_whitespace() {
        if token.starts_with("http://") || token.starts_with("https://") {
            words.push("link".to_string());
        } else {
            let stripped = token.replace(['`', '*', '#'], "");
            if !stripped.is_empty() {
                words.push(stripped);
            }
        }
    }
    words.join(" ").trim().to_string()
}

/// Captures currently highlighted text via Ctrl+C without discarding previous clipboard text.
/// Falls back to existing non-empty clipboard text if no selection changed the clipboard sequence.
#[cfg(target_os = "windows")]
pub fn capture_selected_text() -> Result<String, String> {
    use arboard::Clipboard;
    use enigo::{Direction, Enigo, Key, Keyboard, Settings};
    use std::time::{Duration, Instant};
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_SPACE,
    };

    let deadline = Instant::now() + Duration::from_millis(450);
    while Instant::now() < deadline {
        unsafe {
            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let space = (GetAsyncKeyState(VK_SPACE as i32) as u16 & 0x8000) != 0;
            if !ctrl && !space {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
    std::thread::sleep(Duration::from_millis(20));

    let mut cb = Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let prev_text = cb.get_text().ok();
    let seq_before = unsafe { GetClipboardSequenceNumber() };

    let mut enigo = Enigo::new(&Settings::default()).map_err(|e| format!("Input error: {e}"))?;
    enigo
        .key(Key::Control, Direction::Press)
        .map_err(|e| format!("Copy failed: {e}"))?;
    let _ = enigo.key(Key::Unicode('c'), Direction::Click);
    let _ = enigo.key(Key::Control, Direction::Release);

    let copy_deadline = Instant::now() + Duration::from_millis(220);
    let mut seq_changed = false;
    while Instant::now() < copy_deadline {
        let seq_now = unsafe { GetClipboardSequenceNumber() };
        if seq_now != seq_before {
            seq_changed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(15));
    }

    if seq_changed {
        let copied = cb.get_text().unwrap_or_default().trim().to_string();
        if let Some(prev) = prev_text {
            let _ = cb.set_text(prev);
        }
        return Ok(copied);
    }

    Ok(prev_text.unwrap_or_default().trim().to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn capture_selected_text() -> Result<String, String> {
    use arboard::Clipboard;
    let mut cb = Clipboard::new().map_err(|e| format!("Clipboard unavailable: {e}"))?;
    Ok(cb.get_text().unwrap_or_default().trim().to_string())
}

#[cfg(target_os = "windows")]
fn worker_loop(
    rx: mpsc::Receiver<TtsCmd>,
    speaking: Arc<AtomicBool>,
    stop_req: Arc<AtomicBool>,
) {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::time::Duration;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };

    const CLSID_SPVOICE: GUID = GUID::from_u128(0x96749377_3391_11d2_9ee3_00c04f797396);
    const IID_ISPVOICE: GUID = GUID::from_u128(0x6c44df74_72b9_4992_a1ec_ef996e0422d4);
    const SVS_FLAGS_ASYNC: u32 = 1;
    const SVSF_PURGE_BEFORE_SPEAK: u32 = 2;
    const SVSF_IS_NOT_XML: u32 = 16;
    const SPRS_DONE: u32 = 1;

    #[repr(C)]
    #[derive(Default)]
    struct SpVoiceStatus {
        ul_current_stream: u32,
        ul_last_stream_queued: u32,
        hr_last_result: i32,
        dw_running_state: u32,
        ul_input_word_pos: u32,
        ul_input_word_len: u32,
        ul_input_sent_pos: u32,
        ul_input_sent_len: u32,
        l_bookmark_id: i32,
        phoneme_id: u16,
        viseme_id: i32,
        dw_reserved1: u32,
        dw_reserved2: u32,
    }

    type FnRelease = unsafe extern "system" fn(*mut c_void) -> u32;
    type FnSpeak = unsafe extern "system" fn(*mut c_void, *const u16, u32, *mut u32) -> i32;
    type FnGetStatus =
        unsafe extern "system" fn(*mut c_void, *mut SpVoiceStatus, *mut *mut u16) -> i32;

    unsafe fn vtbl_slot<T: Copy>(obj: *mut c_void, index: usize) -> T {
        let vtbl = *(obj as *const *const usize);
        std::mem::transmute_copy(&*vtbl.add(index))
    }

    unsafe {
        let _ = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let mut voice: *mut c_void = null_mut();
        let hr = CoCreateInstance(
            &CLSID_SPVOICE,
            null_mut(),
            CLSCTX_ALL,
            &IID_ISPVOICE,
            &mut voice,
        );
        if hr < 0 || voice.is_null() {
            CoUninitialize();
            return;
        }

        let speak_fn: FnSpeak = vtbl_slot(voice, 20);
        let get_status_fn: FnGetStatus = vtbl_slot(voice, 22);
        let release_fn: FnRelease = vtbl_slot(voice, 2);

        let empty: [u16; 1] = [0];
        let mut pending: Option<TtsCmd> = None;

        loop {
            let cmd = match pending.take() {
                Some(c) => c,
                None => match rx.recv() {
                    Ok(c) => c,
                    Err(_) => break,
                },
            };

            match cmd {
                TtsCmd::Stop => {
                    let _ = speak_fn(
                        voice,
                        empty.as_ptr(),
                        SVS_FLAGS_ASYNC | SVSF_PURGE_BEFORE_SPEAK,
                        null_mut(),
                    );
                    speaking.store(false, Ordering::SeqCst);
                }
                TtsCmd::Speak(text, on_done) => {
                    stop_req.store(false, Ordering::SeqCst);
                    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                    let hr_s = speak_fn(
                        voice,
                        wide.as_ptr(),
                        SVS_FLAGS_ASYNC | SVSF_PURGE_BEFORE_SPEAK | SVSF_IS_NOT_XML,
                        null_mut(),
                    );
                    if hr_s >= 0 {
                        speaking.store(true, Ordering::SeqCst);
                        loop {
                            if stop_req.load(Ordering::SeqCst) {
                                let _ = speak_fn(
                                    voice,
                                    empty.as_ptr(),
                                    SVS_FLAGS_ASYNC | SVSF_PURGE_BEFORE_SPEAK,
                                    null_mut(),
                                );
                                break;
                            }
                            if let Ok(next_cmd) = rx.try_recv() {
                                let _ = speak_fn(
                                    voice,
                                    empty.as_ptr(),
                                    SVS_FLAGS_ASYNC | SVSF_PURGE_BEFORE_SPEAK,
                                    null_mut(),
                                );
                                pending = Some(next_cmd);
                                break;
                            }
                            let mut st = SpVoiceStatus::default();
                            if get_status_fn(voice, &mut st, null_mut()) >= 0
                                && st.dw_running_state == SPRS_DONE
                            {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(55));
                        }
                    }
                    speaking.store(false, Ordering::SeqCst);
                    if pending.is_none() {
                        if let Some(cb) = on_done {
                            cb();
                        }
                    }
                }
            }
        }

        let _ = release_fn(voice);
        CoUninitialize();
    }
}

#[cfg(not(target_os = "windows"))]
fn worker_loop(
    rx: mpsc::Receiver<TtsCmd>,
    speaking: Arc<AtomicBool>,
    stop_req: Arc<AtomicBool>,
) {
    use std::process::{Child, Command};
    let mut active: Option<Child> = None;

    while let Ok(cmd) = rx.recv() {
        match cmd {
            TtsCmd::Stop => {
                if let Some(mut c) = active.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                speaking.store(false, Ordering::SeqCst);
            }
            TtsCmd::Speak(text, on_done) => {
                if let Some(mut c) = active.take() {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                stop_req.store(false, Ordering::SeqCst);
                if let Ok(mut child) = Command::new("say").arg(&text).spawn() {
                    speaking.store(true, Ordering::SeqCst);
                    loop {
                        if stop_req.load(Ordering::SeqCst) {
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        match child.try_wait() {
                            Ok(Some(_)) | Err(_) => break,
                            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(60)),
                        }
                    }
                }
                speaking.store(false, Ordering::SeqCst);
                if let Some(cb) = on_done {
                    cb();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_urls_and_markdown_for_speech() {
        let out = clean_text_for_speech("Check **this** link https://agnaa.in and `- item`");
        assert_eq!(out, "Check this link link and - item");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_spvoice_initializes() {
        use windows_sys::core::GUID;
        use windows_sys::Win32::System::Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
        };
        const CLSID_SPVOICE: GUID = GUID::from_u128(0x96749377_3391_11d2_9ee3_00c04f797396);
        const IID_ISPVOICE: GUID = GUID::from_u128(0x6c44df74_72b9_4992_a1ec_ef996e0422d4);
        unsafe {
            let _ = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut voice = std::ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_SPVOICE,
                std::ptr::null_mut(),
                CLSCTX_ALL,
                &IID_ISPVOICE,
                &mut voice,
            );
            assert!(hr >= 0 && !voice.is_null(), "CoCreateInstance failed: {hr:#x}");
            let vtbl = *(voice as *const *const usize);
            let release: unsafe extern "system" fn(*mut std::ffi::c_void) -> u32 =
                std::mem::transmute_copy(&*vtbl.add(2));
            release(voice);
            CoUninitialize();
        }
    }
}
