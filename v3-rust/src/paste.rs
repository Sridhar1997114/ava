use arboard::Clipboard;
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
fn wait_modifiers_released() {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_RWIN,
    };

    let deadline = Instant::now() + Duration::from_millis(600);
    while Instant::now() < deadline {
        unsafe {
            let ctrl = (GetAsyncKeyState(VK_CONTROL as i32) as u16 & 0x8000) != 0;
            let lwin = (GetAsyncKeyState(VK_LWIN as i32) as u16 & 0x8000) != 0;
            let rwin = (GetAsyncKeyState(VK_RWIN as i32) as u16 & 0x8000) != 0;
            if !ctrl && !lwin && !rwin {
                break;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    thread::sleep(Duration::from_millis(25));
}

#[cfg(target_os = "macos")]
#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceFlagsState(state_id: i32) -> u64;
}

#[cfg(target_os = "macos")]
fn wait_modifiers_released() {
    const COMBINED_SESSION_STATE: i32 = 0;
    const MASK_OPTION_OR_COMMAND: u64 = 0x0008_0000 | 0x0010_0000;
    let deadline = Instant::now() + Duration::from_millis(600);
    while Instant::now() < deadline {
        unsafe {
            if (CGEventSourceFlagsState(COMBINED_SESSION_STATE) & MASK_OPTION_OR_COMMAND) == 0 {
                break;
            }
        }
        thread::sleep(Duration::from_millis(15));
    }
    thread::sleep(Duration::from_millis(25));
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
fn wait_modifiers_released() {
    thread::sleep(Duration::from_millis(60));
}

pub fn copy_and_paste(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }

    let mut clipboard =
        Clipboard::new().map_err(|e| format!("Failed to access clipboard: {e}"))?;
    let prev_clip = clipboard.get_text().ok();
    clipboard
        .set_text(text.to_string())
        .map_err(|e| format!("Failed to set clipboard text: {e}"))?;

    // Wait until Ctrl / Win are physically released so Ctrl+V never turns into Win+V
    wait_modifiers_released();

    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| format!("Failed to init Enigo: {e}"))?;

    #[cfg(target_os = "macos")]
    let modifier = Key::Meta;
    #[cfg(not(target_os = "macos"))]
    let modifier = Key::Control;

    enigo
        .key(modifier, Direction::Press)
        .map_err(|e| format!("Paste modifier press failed: {e}"))?;
    enigo
        .key(Key::Unicode('v'), Direction::Click)
        .map_err(|e| format!("Paste 'v' click failed: {e}"))?;
    enigo
        .key(modifier, Direction::Release)
        .map_err(|e| format!("Paste modifier release failed: {e}"))?;

    // Allow target app to consume pasted data before restoring previous clipboard text
    if let Some(prev) = prev_clip {
        if !prev.is_empty() && prev != text {
            thread::sleep(Duration::from_millis(90));
            let _ = clipboard.set_text(prev);
        }
    }

    Ok(())
}

/// Types committed text directly at the cursor via Unicode keyboard events without
/// touching the user's clipboard (used in hands-free live typing mode).
pub fn type_live_text(text: &str) -> Result<(), String> {
    if text.is_empty() {
        return Ok(());
    }
    wait_modifiers_released();
    let mut enigo =
        Enigo::new(&Settings::default()).map_err(|e| format!("Failed to init Enigo: {e}"))?;
    enigo
        .text(text)
        .map_err(|e| format!("Live text injection failed: {e}"))?;
    Ok(())
}