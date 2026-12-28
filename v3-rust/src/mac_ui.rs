#![cfg(target_os = "macos")]

use std::ffi::CString;
use std::os::raw::{c_char, c_float, c_int};

extern "C" {
    fn mac_ui_init(model_label: *const c_char, arch_label: *const c_char);
    fn mac_ui_show();
    fn mac_ui_set_status(msg: *const c_char, kind: c_int);
    fn mac_ui_set_recording(active: c_int);
    fn mac_ui_set_level(level: c_float);
    fn mac_ui_set_entries(
        transcripts_text: *const c_char,
        words_str: *const c_char,
        saved_str: *const c_char,
    );
    fn mac_ui_set_model(model_label: *const c_char, arch_label: *const c_char);
    fn mac_ui_poll_action() -> c_int;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacAction {
    ToggleDictate,
    CopyLast,
    ExportMd,
    CopyUpi,
    Quit,
}

fn to_cstr(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap_or_else(|_| CString::new("").unwrap())
}

pub fn init(model_label: &str, arch_label: &str) {
    let m = to_cstr(model_label);
    let a = to_cstr(arch_label);
    unsafe { mac_ui_init(m.as_ptr(), a.as_ptr()) };
}

pub fn show() {
    unsafe { mac_ui_show() };
}

pub fn set_status(msg: &str, kind: i32) {
    let s = to_cstr(msg);
    unsafe { mac_ui_set_status(s.as_ptr(), kind) };
}

pub fn set_recording(active: bool) {
    unsafe { mac_ui_set_recording(if active { 1 } else { 0 }) };
}

pub fn set_level(level: f32) {
    unsafe { mac_ui_set_level(level) };
}

pub fn set_entries(transcripts_text: &str, words: &str, saved: &str) {
    let t = to_cstr(transcripts_text);
    let w = to_cstr(words);
    let s = to_cstr(saved);
    unsafe { mac_ui_set_entries(t.as_ptr(), w.as_ptr(), s.as_ptr()) };
}

#[allow(dead_code)]
pub fn set_model(model_label: &str, arch_label: &str) {
    let m = to_cstr(model_label);
    let a = to_cstr(arch_label);
    unsafe { mac_ui_set_model(m.as_ptr(), a.as_ptr()) };
}

pub fn poll_action() -> Option<MacAction> {
    match unsafe { mac_ui_poll_action() } {
        1 => Some(MacAction::ToggleDictate),
        2 => Some(MacAction::CopyLast),
        3 => Some(MacAction::ExportMd),
        4 => Some(MacAction::CopyUpi),
        5 => Some(MacAction::Quit),
        _ => None,
    }
}
