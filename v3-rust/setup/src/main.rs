#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use arboard::Clipboard;
use flate2::read::DeflateDecoder;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};
#[allow(dead_code)]
#[path = "../../src/win_gfx.rs"]
mod win_gfx;

use std::sync::{
    atomic::{AtomicU8, Ordering},
    Arc, Mutex,
};
use win_gfx::{
    argb, dpi_scale, ensure_gdiplus, gp_draw_agnaa_brand_mark, gp_draw_agnaa_delta_logo,
    gp_draw_agnaa_upi_qr, gp_draw_aurora_canvas, gp_draw_ava_triangles, gp_draw_toggle_pill,
    gp_fill_gradient_round_rect, gp_fill_round_rect, palette, rect, rgb, rui_badge_bg,
    rui_button, rui_card, rui_status_dot, rui_tab_trigger, rui_tabs_track, sc, to_wide, AppleTypo,
    RuiBadgeTone, RuiBtnVariant,
};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, InvalidateRect, SelectObject, PAINTSTRUCT, SRCCOPY,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateFromHDC, GdipDeleteFont, GdipDeleteGraphics, GdipSetSmoothingMode, GpGraphics,
    SmoothingModeAntiAlias8x8,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, LoadIconW,
    MoveWindow, PostQuitMessage, RegisterClassExW, SetCursor, SetTimer, SetWindowLongPtrW,
    ShowWindow, TranslateMessage, CW_USEDEFAULT, GWLP_USERDATA, HTCLIENT, IDC_ARROW, IDC_HAND,
    MSG, SM_CXSCREEN, SM_CYSCREEN, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_MINIMIZEBOX,
    WS_OVERLAPPED, WS_SYSMENU,
};

const AVA_EXE: &[u8] = include_bytes!("../../target/release/ava.exe");
const AVA_ICO: &[u8] = include_bytes!("../../assets/ava.ico");
const LICENSES_TXT: &[u8] = include_bytes!("../../assets/THIRD_PARTY_LICENSES.txt");

const PARAKEET_DIR_NAME: &str = "parakeet-tdt-0.6b-v3-int8";
const PARAKEET_BASE_URL: &str =
    "https://huggingface.co/istupakov/parakeet-tdt-0.6b-v3-onnx/resolve/main";
const PARAKEET_FILES: &[&str] = &[
    "config.json",
    "vocab.txt",
    "decoder_joint-model.int8.onnx",
    "encoder-model.int8.onnx",
];
const PARAKEET_EST_BYTES: u64 = 670_482_073;

const UPI_ID: &str = "8826214348@ybl";
const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const TIMER_UPI_RESET: usize = 1;
const TIMER_MASCOT_ANIM: usize = 2;

const CLIENT_W: i32 = 520;
const CLIENT_H: i32 = 476;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupStep {
    WhatAvaDoes = 0,
    HowItWorks = 1,
    SupportQr = 2,
    InstallSetup = 3,
}

impl SetupStep {
    fn from_idx(i: usize) -> Self {
        match i {
            0 => Self::WhatAvaDoes,
            1 => Self::HowItWorks,
            2 => Self::SupportQr,
            _ => Self::InstallSetup,
        }
    }
    fn idx(self) -> usize {
        self as usize
    }
}

#[derive(Clone)]
struct InstallOptions {
    install_dir: PathBuf,
    dark_mode: bool,
    desktop_shortcut: bool,
    autostart: bool,
    hud_enabled: bool,
    isolated: bool,
    upgrade: bool,
}

impl Default for InstallOptions {
    fn default() -> Self {
        Self {
            install_dir: default_install_dir(),
            dark_mode: false,
            desktop_shortcut: true,
            autostart: false,
            hud_enabled: true,
            isolated: false,
            upgrade: false,
        }
    }
}

fn default_install_dir() -> PathBuf {
    env::var("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("AVA"))
        .unwrap_or_else(|_| PathBuf::from(r"C:\Program Files\AVA"))
}

pub fn normalize_chosen_install_dir(picked: &Path) -> PathBuf {
    let is_ava = picked
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("AVA"))
        .unwrap_or(false);
    if is_ava {
        picked.to_path_buf()
    } else {
        picked.join("AVA")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SetupBtn {
    StepDot(usize),
    Next,
    Back,
    ThemeDark,
    ThemeLight,
    BrowseDir,
    ToggleAutostart,
    ToggleDesktop,
    ToggleHud,
    Install,
    CopyUpi,
}

struct SetupUiState {
    step: SetupStep,
    status: String,
    accent: (u8, u8, u8),
    opts: InstallOptions,
    browsing_dir: bool,
    installing: bool,
    installed: bool,
    install_failed: bool,
    copied_upi: bool,
    offline_bundle: bool,
    anim_phase: u32,
    progress: Arc<AtomicU8>,
    status_slot: Arc<Mutex<String>>,
    install_slot: Arc<Mutex<Option<Result<PathBuf, String>>>>,
    dir_pick_slot: Arc<Mutex<Option<Option<PathBuf>>>>,
    hovered: Option<SetupBtn>,
    step_rcs: [RECT; 4],
    next_rc: RECT,
    back_rc: RECT,
    dark_rc: RECT,
    light_rc: RECT,
    browse_rc: RECT,
    auto_rc: RECT,
    desk_rc: RECT,
    hud_rc: RECT,
    install_rc: RECT,
    upi_rc: RECT,
}

fn write_asset(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = fs::File::create(path)
        .map_err(|e| format!("Failed to create {}: {e}", path.display()))?;
    f.write_all(bytes)
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(())
}

fn pick_install_folder(initial: &Path) -> Option<PathBuf> {
    let init_str = initial
        .parent()
        .unwrap_or(initial)
        .to_string_lossy()
        .replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = 'Choose folder where AVA should be installed'; \
         $d.ShowNewFolderButton = $true; \
         if (Test-Path '{}') {{ $d.SelectedPath = '{}' }}; \
         if ($d.ShowDialog() -eq 'OK') {{ [Console]::Out.Write($d.SelectedPath) }}",
        init_str, init_str
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Sta", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let chosen = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if chosen.is_empty() {
        None
    } else {
        Some(normalize_chosen_install_dir(Path::new(&chosen)))
    }
}

fn create_shortcut(
    target: &Path,
    work_dir: &Path,
    icon: &Path,
    special_folder: &str,
    filename: &str,
    only_if_exists: bool,
) -> Result<(), String> {
    let exist_guard = if only_if_exists {
        "if (-not (Test-Path $lnk)) { exit 0 }; "
    } else {
        ""
    };
    let ps_script = format!(
        "$dir = [Environment]::GetFolderPath('{special_folder}'); \
         if ([string]::IsNullOrWhiteSpace($dir)) {{ exit 1 }}; \
         if (-not (Test-Path $dir)) {{ New-Item -ItemType Directory -Force -Path $dir | Out-Null }}; \
         $lnk = Join-Path $dir '{}'; \
         {exist_guard}\
         $ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut($lnk); \
         $s.TargetPath = '{}'; \
         $s.WorkingDirectory = '{}'; \
         $s.IconLocation = '{}'; \
         $s.Description = 'AVA - AGNAA™ Voice Agent (Hold Ctrl+Win to dictate · Copyright © 2026 AGNAA™)'; \
         $s.Save();",
        filename.replace('\'', "''"),
        escape_ps(target),
        escape_ps(work_dir),
        escape_ps(icon),
    );

    let status = Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script])
        .status()
        .map_err(|e| format!("Failed to launch PowerShell for shortcut: {e}"))?;

    if !status.success() {
        return Err(format!("Shortcut creation failed for {special_folder}/{filename}"));
    }
    Ok(())
}

fn escape_ps(p: &Path) -> String {
    p.to_string_lossy().replace('\'', "''")
}

fn set_install_status(slot: &Mutex<String>, msg: impl Into<String>) {
    if let Ok(mut g) = slot.lock() {
        *g = msg.into();
    }
}

fn is_valid_parakeet_dir(dir: &Path) -> bool {
    PARAKEET_FILES.iter().all(|f| {
        let p = dir.join(f);
        p.metadata().map(|m| m.is_file() && m.len() > 0).unwrap_or(false)
    })
}

fn download_file_with_progress(
    agent: &ureq::Agent,
    url: &str,
    dest: &Path,
    label: &str,
    base_bytes: u64,
    total_bytes: u64,
    progress: &AtomicU8,
    status_slot: &Mutex<String>,
) -> Result<u64, String> {
    let mut last_err = String::new();
    for attempt in 0..3 {
        if attempt > 0 {
            set_install_status(status_slot, format!("Retrying {label} (attempt {})...", attempt + 1));
            std::thread::sleep(std::time::Duration::from_millis(800));
        }
        let resp = match agent.get(url).call() {
            Ok(r) => r,
            Err(e) => {
                last_err = format!("Network error downloading {label}: {e}");
                continue;
            }
        };
        let expected_len = resp
            .header("Content-Length")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|&n| n > 0);
        let tmp = dest.with_extension("ava_part");
        let mut reader = resp.into_reader();
        let file = match fs::File::create(&tmp) {
            Ok(f) => f,
            Err(e) => {
                last_err = format!("Cannot create {}: {e}", tmp.display());
                continue;
            }
        };
        let mut writer = BufWriter::with_capacity(1024 * 1024, file);

        let mut buf = vec![0u8; 64 * 1024];
        let mut file_bytes = 0u64;
        let mut last_ui_bytes = 0u64;
        let mut io_failed = None;
        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = writer.write_all(&buf[..n]) {
                        io_failed = Some(format!("Disk write error on {label}: {e}"));
                        break;
                    }
                    file_bytes += n as u64;
                    if file_bytes - last_ui_bytes >= 512 * 1024 {
                        last_ui_bytes = file_bytes;
                        let done = base_bytes + file_bytes;
                        let pct = 28 + ((done.min(total_bytes) * 58) / total_bytes.max(1)) as u8;
                        progress.store(pct.clamp(28, 86), Ordering::Relaxed);
                        set_install_status(status_slot, "Installing...");
                    }
                }
                Err(e) => {
                    io_failed = Some(format!("Stream interrupted for {label}: {e}"));
                    break;
                }
            }
        }
        if let Some(err) = io_failed {
            let _ = fs::remove_file(&tmp);
            last_err = err;
            continue;
        }
        if let Err(e) = writer.flush() {
            let _ = fs::remove_file(&tmp);
            last_err = format!("Flush failed for {label}: {e}");
            continue;
        }
        drop(writer);
        if let Some(exp) = expected_len {
            if file_bytes != exp {
                let _ = fs::remove_file(&tmp);
                last_err = format!("Incomplete download for {label}: got {file_bytes} of {exp} bytes");
                continue;
            }
        }
        if file_bytes == 0 {
            let _ = fs::remove_file(&tmp);
            last_err = format!("Empty response for {label}");
            continue;
        }
        let _ = fs::remove_file(dest);
        fs::rename(&tmp, dest)
            .map_err(|e| format!("Failed to save {}: {e}", dest.display()))?;
        return Ok(file_bytes);
    }
    Err(last_err)
}

fn ensure_parakeet_installed(
    models_dir: &Path,
    app_data: &Path,
    isolated: bool,
    progress: &AtomicU8,
    status_slot: &Mutex<String>,
) -> Result<(), String> {
    let dest_dir = models_dir.join(PARAKEET_DIR_NAME);
    if is_valid_parakeet_dir(&dest_dir)
        || (!isolated && is_valid_parakeet_dir(&app_data.join("models").join(PARAKEET_DIR_NAME)))
    {
        return Ok(());
    }
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("Failed to create {}: {e}", dest_dir.display()))?;
    set_install_status(status_slot, "Installing...");
    progress.store(28, Ordering::Relaxed);

    let tls = Arc::new(
        ureq::native_tls::TlsConnector::new()
            .map_err(|e| format!("TLS initialization failed: {e}"))?,
    );
    let agent = ureq::builder().tls_connector(tls).build();

    let mut downloaded = 0u64;
    for fname in PARAKEET_FILES {
        let dest = dest_dir.join(fname);
        if dest.metadata().map(|m| m.is_file() && m.len() > 0).unwrap_or(false) {
            downloaded += dest.metadata().map(|m| m.len()).unwrap_or(0);
            continue;
        }
        let url = format!("{PARAKEET_BASE_URL}/{fname}");
        downloaded += download_file_with_progress(
            &agent,
            &url,
            &dest,
            "voice engine",
            downloaded,
            PARAKEET_EST_BYTES,
            progress,
            status_slot,
        )?;
    }
    Ok(())
}

fn write_if_absent_or_fresh(path: &Path, content: &str, preserve_existing: bool) {
    if preserve_existing && path.exists() {
        return;
    }
    let _ = fs::write(path, content);
}

/// Persists setup preferences, preserving pre-existing theme, HUD, and voice-tier choices during `--upgrade`.
fn apply_install_prefs(app_data: &Path, install_dir: &Path, opts: &InstallOptions) {
    let _ = fs::create_dir_all(app_data);
    let _ = fs::write(
        app_data.join("install_dir.txt"),
        install_dir.to_string_lossy().as_bytes(),
    );
    write_if_absent_or_fresh(
        &app_data.join("prefs.txt"),
        if opts.dark_mode { "dark" } else { "light" },
        opts.upgrade,
    );
    write_if_absent_or_fresh(
        &app_data.join("hud_pref.txt"),
        if opts.hud_enabled { "1" } else { "0" },
        opts.upgrade,
    );
    write_if_absent_or_fresh(
        &app_data.join("model_pref_v3.txt"),
        "parakeet-v3",
        opts.upgrade,
    );
}

fn install_ava(
    opts: &InstallOptions,
    progress: &AtomicU8,
    status_slot: &Mutex<String>,
) -> Result<PathBuf, String> {
    progress.store(8, Ordering::Relaxed);
    set_install_status(status_slot, if opts.upgrade { "Updating..." } else { "Installing..." });
    if opts.upgrade && !opts.isolated {
        std::thread::sleep(std::time::Duration::from_millis(450));
    }
    let install_dir = opts.install_dir.clone();
    let models_dir = install_dir.join("models");

    let exe_path = install_dir.join("ava.exe");
    let ico_path = install_dir.join("ava.ico");
    if !opts.isolated && exe_path.exists() {
        let _ = Command::new("taskkill")
            .args(["/IM", "ava.exe", "/F", "/T"])
            .output();
        let _ = Command::new("taskkill")
            .args(["/IM", "whisper-server.exe", "/F", "/T"])
            .output();
        std::thread::sleep(std::time::Duration::from_millis(350));
    }

    fs::create_dir_all(&models_dir)
        .map_err(|e| format!("Failed to create {}: {e}", models_dir.display()))?;

    for attempt in 0..8 {
        match write_asset(&exe_path, AVA_EXE) {
            Ok(()) => break,
            Err(_) if !opts.isolated && attempt < 7 => {
                let _ = Command::new("taskkill")
                    .args(["/IM", "ava.exe", "/F", "/T"])
                    .output();
                let _ = Command::new("taskkill")
                    .args(["/IM", "whisper-server.exe", "/F", "/T"])
                    .output();
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
            Err(e) => return Err(e),
        }
    }
    write_asset(&ico_path, AVA_ICO)?;
    write_asset(&install_dir.join("THIRD_PARTY_LICENSES.txt"), LICENSES_TXT)?;

    progress.store(22, Ordering::Relaxed);
    set_install_status(status_slot, "Extracting runtime components...");
    let app_data = env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| install_dir.clone())
        .join("agnaa")
        .join("ava")
        .join("data");
    if !opts.isolated {
        apply_install_prefs(&app_data, &install_dir, opts);
    }
    extract_overlay_pack(&install_dir, &app_data)?;
    progress.store(26, Ordering::Relaxed);
    ensure_parakeet_installed(&models_dir, &app_data, opts.isolated, progress, status_slot)?;
    progress.store(90, Ordering::Relaxed);

    if !opts.isolated {
        set_install_status(status_slot, if opts.upgrade { "Updating..." } else { "Installing..." });
        if opts.desktop_shortcut || opts.upgrade {
            let _ = create_shortcut(
                &exe_path,
                &install_dir,
                &ico_path,
                "DesktopDirectory",
                "AVA - Agnaa Voice Agent.lnk",
                opts.upgrade,
            );
        }
        let _ = create_shortcut(
            &exe_path,
            &install_dir,
            &ico_path,
            "Programs",
            "AVA - Agnaa Voice Agent.lnk",
            false,
        );
        if !opts.upgrade && opts.autostart {
            let val = format!("\"{}\"", exe_path.display());
            let _ = Command::new("reg.exe")
                .args([
                    "add",
                    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                    "/v",
                    "AVA",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &val,
                    "/f",
                ])
                .status();
        }
    }
    progress.store(100, Ordering::Relaxed);
    set_install_status(status_slot, "Installed");

    let uninstall_bat = format!(
        "@echo off\r\n\
         taskkill /IM ava.exe /F >nul 2>&1\r\n\
         taskkill /IM whisper-server.exe /F >nul 2>&1\r\n\
         powershell -NoProfile -Command \"Remove-Item (Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'AVA - Agnaa Voice Agent.lnk'), (Join-Path ([Environment]::GetFolderPath('Programs')) 'AVA - Agnaa Voice Agent.lnk') -ErrorAction SilentlyContinue\"\r\n\
         rmdir /s /q \"{}\"\r\n\
         echo AVA uninstalled.\r\n",
        install_dir.display()
    );
    let _ = fs::write(install_dir.join("Uninstall.bat"), uninstall_bat);

    Ok(exe_path)
}

fn overlay_entry_count() -> u32 {
    let Ok(cur) = env::current_exe() else {
        return 0;
    };
    let Ok(mut f) = fs::File::open(cur) else {
        return 0;
    };
    let Ok(len) = f.seek(SeekFrom::End(0)) else {
        return 0;
    };
    if len < 20 || f.seek(SeekFrom::End(-20)).is_err() {
        return 0;
    }
    let Ok(count) = read_u32_le(&mut f) else {
        return 0;
    };
    let Ok(_) = read_u64_le(&mut f) else {
        return 0;
    };
    let mut magic = [0u8; 8];
    if f.read_exact(&mut magic).is_ok() && &magic == b"AVAPACK2" {
        count
    } else {
        0
    }
}

fn has_full_parakeet_pack() -> bool {
    overlay_entry_count() >= 6
}

fn read_u16_le<R: Read>(r: &mut R) -> Result<u16, String> {
    let mut b = [0u8; 2];
    r.read_exact(&mut b).map_err(|e| format!("Read u16 failed: {e}"))?;
    Ok(u16::from_le_bytes(b))
}

fn read_u32_le<R: Read>(r: &mut R) -> Result<u32, String> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b).map_err(|e| format!("Read u32 failed: {e}"))?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64_le<R: Read>(r: &mut R) -> Result<u64, String> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b).map_err(|e| format!("Read u64 failed: {e}"))?;
    Ok(u64::from_le_bytes(b))
}

fn extract_overlay_pack(install_dir: &Path, app_data_dir: &Path) -> Result<(), String> {
    let cur = env::current_exe()
        .map_err(|e| format!("Could not open setup executable: {e}"))?;
    let mut f = BufReader::with_capacity(
        4 * 1024 * 1024,
        fs::File::open(&cur).map_err(|e| format!("Could not read setup executable: {e}"))?,
    );
    let file_len = f
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("Seek failed: {e}"))?;
    if file_len < 20 {
        return Ok(());
    }
    f.seek(SeekFrom::End(-20))
        .map_err(|e| format!("Footer seek failed: {e}"))?;
    let file_count = read_u32_le(&mut f)?;
    let payload_offset = read_u64_le(&mut f)?;
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic)
        .map_err(|e| format!("Magic read failed: {e}"))?;
    if &magic != b"AVAPACK2" {
        return Ok(());
    }
    if payload_offset >= file_len.saturating_sub(20) {
        return Err("Corrupted AVAPACK2 payload offset".to_string());
    }

    f.seek(SeekFrom::Start(payload_offset))
        .map_err(|e| format!("Payload seek failed: {e}"))?;

    for _ in 0..file_count {
        let mut hdr = [0u8; 2];
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Entry header read failed: {e}"))?;
        let target_kind = hdr[0];
        let mode = hdr[1];

        let rel_len = read_u16_le(&mut f)? as usize;
        let mut rel_buf = vec![0u8; rel_len];
        f.read_exact(&mut rel_buf)
            .map_err(|e| format!("Entry path read failed: {e}"))?;
        let rel_str = String::from_utf8(rel_buf)
            .map_err(|e| format!("Invalid UTF-8 entry path: {e}"))?;
        if rel_str.contains("..") || rel_str.starts_with('/') || rel_str.starts_with('\\') {
            return Err(format!("Unsafe archive entry path: {rel_str}"));
        }

        let uncomp_len = read_u64_le(&mut f)?;
        let comp_len = read_u64_le(&mut f)?;

        let root = if target_kind == 0 { install_dir } else { app_data_dir };
        let dest = root.join(rel_str.replace('/', "\\"));
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
        }

        let tmp_dest = dest.with_extension("ava_part");
        {
            let mut writer = BufWriter::with_capacity(
                2 * 1024 * 1024,
                fs::File::create(&tmp_dest)
                    .map_err(|e| format!("Failed to write {}: {e}", tmp_dest.display()))?,
            );
            let written = if mode == 1 {
                let limited = (&mut f).take(comp_len);
                let mut dec = DeflateDecoder::new(limited);
                io::copy(&mut dec, &mut writer)
                    .map_err(|e| format!("Failed to decompress {}: {e}", dest.display()))?
            } else {
                let mut limited = (&mut f).take(comp_len);
                io::copy(&mut limited, &mut writer)
                    .map_err(|e| format!("Failed to extract {}: {e}", dest.display()))?
            };
            writer
                .flush()
                .map_err(|e| format!("Flush failed on {}: {e}", dest.display()))?;
            if written != uncomp_len {
                let _ = fs::remove_file(&tmp_dest);
                return Err(format!(
                    "Size mismatch extracting {}: expected {uncomp_len}, wrote {written}",
                    dest.display()
                ));
            }
        }
        let _ = fs::remove_file(&dest);
        fs::rename(&tmp_dest, &dest)
            .map_err(|e| format!("Failed to finalize {}: {e}", dest.display()))?;
    }
    Ok(())
}

fn parse_cli_dir_arg() -> Option<PathBuf> {
    let args: Vec<String> = env::args().collect();
    for (i, arg) in args.iter().enumerate() {
        if let Some(val) = arg.strip_prefix("--dir=") {
            if !val.trim().is_empty() {
                return Some(PathBuf::from(val));
            }
        } else if arg == "--dir" {
            if let Some(val) = args.get(i + 1) {
                if !val.trim().is_empty() {
                    return Some(PathBuf::from(val));
                }
            }
        }
    }
    None
}

fn main() {
    let silent = env::args().any(|a| a == "--silent");
    let no_launch = env::args().any(|a| a == "--no-launch");
    let isolated = env::args().any(|a| a == "--isolated");
    let upgrade = env::args().any(|a| a == "--upgrade");
    if silent || no_launch || upgrade {
        let mut opts = InstallOptions::default();
        if let Some(dir) = parse_cli_dir_arg() {
            opts.install_dir = dir;
        }
        opts.isolated = isolated;
        opts.upgrade = upgrade;
        let prog = AtomicU8::new(0);
        let status_slot = Mutex::new(String::new());
        match install_ava(&opts, &prog, &status_slot) {
            Ok(exe_path) => {
                if !no_launch {
                    let _ = Command::new(&exe_path)
                        .current_dir(exe_path.parent().unwrap())
                        .spawn();
                }
            }
            Err(e) => {
                eprintln!("Installation failed: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    run_setup_gui();
}

unsafe fn apply_setup_dwm(hwnd: HWND, dark: bool) {
    let pal = palette(dark);
    let dark_val: i32 = if dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
        &dark_val as *const _ as *const c_void,
        4,
    );
    let cap_col = rgb(pal.bg.0, pal.bg.1, pal.bg.2);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_CAPTION_COLOR as u32,
        &cap_col as *const _ as *const c_void,
        4,
    );
    let txt_col = rgb(pal.ink.0, pal.ink.1, pal.ink.2);
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_TEXT_COLOR as u32,
        &txt_col as *const _ as *const c_void,
        4,
    );
    let bdr_col = if dark { rgb(30, 58, 138) } else { rgb(219, 224, 234) };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_BORDER_COLOR as u32,
        &bdr_col as *const _ as *const c_void,
        4,
    );
}

fn run_setup_gui() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        ensure_gdiplus();

        let hinstance = GetModuleHandleW(null());
        let class_name = to_wide("AvaSetupMinimalV5");
        let icon = LoadIconW(hinstance, 1usize as *const u16);

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(setup_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: icon,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: icon,
        };
        RegisterClassExW(&wc);

        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            to_wide("AVA Setup - AGNAA™ Voice Agent").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            CLIENT_W,
            CLIENT_H,
            null_mut(),
            null_mut(),
            hinstance,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        // Measure non-client title bar & borders so exact CLIENT_W x CLIENT_H canvas never clips across DPIs
        let s = dpi_scale(hwnd);
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        let mut wr: RECT = std::mem::zeroed();
        let mut cr: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut wr);
        GetClientRect(hwnd, &mut cr);
        let nc_w = ((wr.right - wr.left) - (cr.right - cr.left)).max(0);
        let nc_h = ((wr.bottom - wr.top) - (cr.bottom - cr.top)).max(0);
        let win_w = (sc(CLIENT_W, s) + nc_w).min((sw - 24).max(380));
        let win_h = (sc(CLIENT_H, s) + nc_h).min((sh - 24).max(360));
        let x = ((sw - win_w) / 2).max(0);
        let y = ((sh - win_h) / 2).max(0);
        MoveWindow(hwnd, x, y, win_w, win_h, 0);

        let opts = InstallOptions::default();
        apply_setup_dwm(hwnd, opts.dark_mode);
        let pal = palette(opts.dark_mode);

        let offline_bundle = has_full_parakeet_pack();
        let ready_status = "Ready";
        let state = Box::new(SetupUiState {
            step: SetupStep::WhatAvaDoes,
            status: ready_status.to_string(),
            accent: pal.violet,
            opts,
            browsing_dir: false,
            installing: false,
            installed: false,
            install_failed: false,
            copied_upi: false,
            offline_bundle,
            anim_phase: 1,
            progress: Arc::new(AtomicU8::new(0)),
            status_slot: Arc::new(Mutex::new(ready_status.to_string())),
            install_slot: Arc::new(Mutex::new(None)),
            dir_pick_slot: Arc::new(Mutex::new(None)),
            hovered: None,
            step_rcs: [rect(0, 0, 0, 0); 4],
            next_rc: rect(0, 0, 0, 0),
            back_rc: rect(0, 0, 0, 0),
            dark_rc: rect(0, 0, 0, 0),
            light_rc: rect(0, 0, 0, 0),
            browse_rc: rect(0, 0, 0, 0),
            auto_rc: rect(0, 0, 0, 0),
            desk_rc: rect(0, 0, 0, 0),
            hud_rc: rect(0, 0, 0, 0),
            install_rc: rect(0, 0, 0, 0),
            upi_rc: rect(0, 0, 0, 0),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        SetTimer(hwnd, TIMER_MASCOT_ANIM, 45, None);
        ShowWindow(hwnd, SW_SHOW);
        InvalidateRect(hwnd, null(), 0);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe fn hit_test_setup(st: &SetupUiState, mx: i32, my: i32) -> Option<SetupBtn> {
    if !st.installing {
        for (i, rc) in st.step_rcs.iter().enumerate() {
            if in_rect(*rc, mx, my) {
                return Some(SetupBtn::StepDot(i));
            }
        }
    }
    match st.step {
        SetupStep::WhatAvaDoes => {
            if in_rect(st.next_rc, mx, my) {
                Some(SetupBtn::Next)
            } else {
                None
            }
        }
        SetupStep::HowItWorks => {
            if in_rect(st.back_rc, mx, my) {
                Some(SetupBtn::Back)
            } else if in_rect(st.next_rc, mx, my) {
                Some(SetupBtn::Next)
            } else {
                None
            }
        }
        SetupStep::SupportQr => {
            if in_rect(st.upi_rc, mx, my) {
                Some(SetupBtn::CopyUpi)
            } else if in_rect(st.back_rc, mx, my) {
                Some(SetupBtn::Back)
            } else if in_rect(st.next_rc, mx, my) {
                Some(SetupBtn::Next)
            } else {
                None
            }
        }
        SetupStep::InstallSetup => {
            if !st.installing && !st.installed && in_rect(st.install_rc, mx, my) {
                Some(SetupBtn::Install)
            } else if !st.installing && !st.installed && in_rect(st.back_rc, mx, my) {
                Some(SetupBtn::Back)
            } else if !st.installing && in_rect(st.dark_rc, mx, my) {
                Some(SetupBtn::ThemeDark)
            } else if !st.installing && in_rect(st.light_rc, mx, my) {
                Some(SetupBtn::ThemeLight)
            } else if !st.installing && !st.installed && !st.browsing_dir && in_rect(st.browse_rc, mx, my) {
                Some(SetupBtn::BrowseDir)
            } else if !st.installing && in_rect(st.auto_rc, mx, my) {
                Some(SetupBtn::ToggleAutostart)
            } else if !st.installing && in_rect(st.desk_rc, mx, my) {
                Some(SetupBtn::ToggleDesktop)
            } else if !st.installing && in_rect(st.hud_rc, mx, my) {
                Some(SetupBtn::ToggleHud)
            } else {
                None
            }
        }
    }
}

unsafe extern "system" fn setup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let state_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SetupUiState;

    match msg {
        WM_CLOSE => {
            KillTimer(hwnd, TIMER_MASCOT_ANIM);
            KillTimer(hwnd, TIMER_UPI_RESET);
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SETCURSOR => {
            let code = (lparam & 0xFFFF) as u32;
            if code == HTCLIENT && !state_ptr.is_null() && (*state_ptr).hovered.is_some() {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                let mx = (lparam & 0xFFFF) as i16 as i32;
                let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                let next = hit_test_setup(st, mx, my);
                if next != st.hovered {
                    st.hovered = next;
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_MOUSELEAVE_MSG => {
            if !state_ptr.is_null() && (*state_ptr).hovered.is_some() {
                (*state_ptr).hovered = None;
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONDOWN => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                let mx = (lparam & 0xFFFF) as i16 as i32;
                let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
                match hit_test_setup(st, mx, my) {
                    Some(SetupBtn::StepDot(idx)) => {
                        st.step = SetupStep::from_idx(idx);
                        st.hovered = None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::Next) => {
                        let nxt = (st.step.idx() + 1).min(3);
                        st.step = SetupStep::from_idx(nxt);
                        st.hovered = None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::Back) => {
                        let prv = st.step.idx().saturating_sub(1);
                        st.step = SetupStep::from_idx(prv);
                        st.hovered = None;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::CopyUpi) => {
                        if let Ok(mut cb) = Clipboard::new() {
                            let _ = cb.set_text(UPI_ID.to_string());
                        }
                        st.copied_upi = true;
                        SetTimer(hwnd, TIMER_UPI_RESET, 1600, None);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::ThemeDark) => {
                        st.opts.dark_mode = true;
                        apply_setup_dwm(hwnd, true);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::ThemeLight) => {
                        st.opts.dark_mode = false;
                        apply_setup_dwm(hwnd, false);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::BrowseDir) => {
                        st.browsing_dir = true;
                        if let Ok(mut g) = st.dir_pick_slot.lock() {
                            *g = None;
                        }
                        let slot = Arc::clone(&st.dir_pick_slot);
                        let cur_dir = st.opts.install_dir.clone();
                        std::thread::spawn(move || {
                            let res = pick_install_folder(&cur_dir);
                            if let Ok(mut g) = slot.lock() {
                                *g = Some(res);
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::ToggleAutostart) => {
                        st.opts.autostart = !st.opts.autostart;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::ToggleDesktop) => {
                        st.opts.desktop_shortcut = !st.opts.desktop_shortcut;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::ToggleHud) => {
                        st.opts.hud_enabled = !st.opts.hud_enabled;
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(SetupBtn::Install) => {
                        st.installing = true;
                        st.install_failed = false;
                        st.progress.store(5, Ordering::Relaxed);
                        st.status = "Installing...".to_string();
                        set_install_status(&st.status_slot, "Installing...");
                        st.accent = (96, 165, 250);
                        if let Ok(mut g) = st.install_slot.lock() {
                            *g = None;
                        }
                        let slot = Arc::clone(&st.install_slot);
                        let prog = Arc::clone(&st.progress);
                        let status_slot = Arc::clone(&st.status_slot);
                        let opts = st.opts.clone();
                        std::thread::spawn(move || {
                            let res = install_ava(&opts, &prog, &status_slot);
                            if let Ok(mut g) = slot.lock() {
                                *g = Some(res);
                            }
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    None => {}
                }
            }
            0
        }
        WM_TIMER => {
            if !state_ptr.is_null() {
                let st = &mut *state_ptr;
                if wparam == TIMER_UPI_RESET {
                    KillTimer(hwnd, TIMER_UPI_RESET);
                    st.copied_upi = false;
                    InvalidateRect(hwnd, null(), 0);
                } else if wparam == TIMER_MASCOT_ANIM {
                    st.anim_phase = st.anim_phase.wrapping_add(1).max(1);
                    if st.browsing_dir {
                        if let Ok(mut g) = st.dir_pick_slot.try_lock() {
                            if let Some(res) = g.take() {
                                st.browsing_dir = false;
                                if let Some(dir) = res {
                                    st.opts.install_dir = dir;
                                }
                            }
                        }
                    }
                    if st.installing {
                        if let Ok(msg) = st.status_slot.try_lock() {
                            if !msg.is_empty() && *msg != st.status {
                                st.status = msg.clone();
                            }
                        }
                        if let Ok(mut g) = st.install_slot.try_lock() {
                            if let Some(res) = g.take() {
                                st.installing = false;
                                match res {
                                    Ok(exe_path) => {
                                        if let Some(dir) = exe_path.parent() {
                                            let _ = Command::new(&exe_path).current_dir(dir).spawn();
                                        }
                                        st.installed = true;
                                        st.status = "Installed! Hold Ctrl + Win anywhere.".to_string();
                                        st.accent = (96, 165, 250);
                                    }
                                    Err(e) => {
                                        st.install_failed = true;
                                        st.status = format!("Error: {e}");
                                        st.accent = (167, 139, 250);
                                    }
                                }
                            }
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !state_ptr.is_null() {
                paint_setup(hwnd, hdc, &mut *state_ptr);
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_setup(
    hwnd: HWND,
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    st: &mut SetupUiState,
) {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let s = dpi_scale(hwnd);
    paint_setup_dims(w, h, s, hdc, st);
}

const fn c_argb(c: (u8, u8, u8), alpha: u8) -> u32 {
    ((alpha as u32) << 24) | ((c.0 as u32) << 16) | ((c.1 as u32) << 8) | (c.2 as u32)
}

fn compact_path_display(path: &Path, max_chars: usize) -> String {
    let s = path.to_string_lossy().to_string();
    let count = s.chars().count();
    if count <= max_chars || max_chars < 16 {
        return s;
    }
    let head: String = s.chars().take(15).collect();
    let tail_len = max_chars - 18;
    let tail: String = s.chars().skip(count - tail_len).collect();
    format!("{head}...{tail}")
}

unsafe fn paint_setup_dims(
    w: i32,
    h: i32,
    s: f32,
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    st: &mut SetupUiState,
) {
    let pal = palette(st.opts.dark_mode);
    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp as _);

    let pad = sc(22, s);
    let cw = (w - pad * 2).max(sc(260, s));
    let typo = AppleTypo::new();
    let f_title = typo.font(20.0 * s, true);
    let f_hero = typo.font(17.5 * s, true);
    let f_sub = typo.font(12.5 * s, false);
    let f_lbl = typo.font(10.5 * s, true);
    let f_pill = typo.font(12.0 * s, true);
    let f_meta = typo.font(11.5 * s, false);
    let f_cta = typo.font(14.0 * s, true);

    // Header 4-step segmented pills (top right)
    let stp_track_w = sc(124, s);
    let stp_track_h = sc(26, s);
    let stp_track_rc = rect(pad + cw - stp_track_w, sc(19, s), stp_track_w, stp_track_h);
    let tp = sc(3, s);
    let dw = (stp_track_w - tp * 2) / 4;
    for i in 0..4 {
        let rx = stp_track_rc.left + tp + (i as i32) * dw;
        let rw = if i == 3 { stp_track_rc.right - tp - rx } else { dw };
        st.step_rcs[i] = rect(rx, stp_track_rc.top + tp, rw, stp_track_h - tp * 2);
    }

    // Shared Card + Status + Action Bar + Footer geometry inside exact CLIENT_W x CLIENT_H
    let card_y = sc(66, s);
    let card_h = sc(284, s);
    let inner_x = pad + sc(18, s);
    let inner_w = cw - sc(36, s);

    let status_y = card_y + card_h + sc(10, s);
    let bar_y = status_y + sc(24, s);
    let bar_h = sc(42, s);
    let back_w = sc(126, s);
    let gap_b = sc(10, s);
    let foot_y = (h - sc(34, s)).max(bar_y + bar_h + sc(10, s));

    st.next_rc = if st.step == SetupStep::WhatAvaDoes {
        rect(pad + cw - sc(220, s), bar_y, sc(220, s), bar_h)
    } else {
        rect(pad + back_w + gap_b, bar_y, cw - back_w - gap_b, bar_h)
    };
    st.back_rc = rect(pad, bar_y, back_w, bar_h);
    st.install_rc = if st.installed {
        rect(pad, bar_y, cw, bar_h)
    } else {
        rect(pad + back_w + gap_b, bar_y, cw - back_w - gap_b, bar_h)
    };
    st.dark_rc = rect(0, 0, 0, 0);
    st.light_rc = rect(0, 0, 0, 0);
    st.browse_rc = rect(0, 0, 0, 0);
    st.auto_rc = rect(0, 0, 0, 0);
    st.desk_rc = rect(0, 0, 0, 0);
    st.hud_rc = rect(0, 0, 0, 0);
    st.upi_rc = rect(0, 0, 0, 0);

    let mut gp: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(mem_dc, &mut gp);
    if !gp.is_null() {
        GdipSetSmoothingMode(gp, SmoothingModeAntiAlias8x8);
        gp_draw_aurora_canvas(gp, w as f32, h as f32, st.opts.dark_mode);

        // Living Header AVA Triangles
        let t = (st.anim_phase as f32) * 0.085;
        let sim_lvl = 0.42 + 0.35 * (t * 1.4).sin().abs();
        let sim_bands = [
            0.35 + 0.55 * (t * 2.1).sin().abs(),
            0.45 + 0.55 * (t * 3.0 + 0.9).sin().abs(),
            0.25 + 0.50 * (t * 4.2 + 1.8).sin().abs(),
        ];
        let hdr_kind = match st.step {
            SetupStep::WhatAvaDoes => 1,
            SetupStep::InstallSetup if st.installed => 4,
            SetupStep::InstallSetup if st.installing => 2,
            SetupStep::InstallSetup if st.install_failed => 5,
            _ => 0,
        };
        gp_draw_ava_triangles(
            gp,
            (pad + sc(18, s)) as f32,
            sc(34, s) as f32,
            34.0 * s,
            hdr_kind,
            sim_lvl,
            sim_bands,
            st.anim_phase,
            st.opts.dark_mode,
        );
        typo.draw_single(gp, f_title, "AVA", rect(pad + sc(46, s), sc(14, s), sc(180, s), sc(24, s)), c_argb(pal.ink, 255), 0);
        typo.draw_single(gp, f_meta, "by AGNAA™", rect(pad + sc(46, s), sc(39, s), sc(180, s), sc(16, s)), c_argb(pal.muted, 255), 0);

        // Top-right 1..4 Stepper Pill
        rui_tabs_track(gp, stp_track_rc, 7.0 * s, &pal);
        let step_labels = ["1", "2", "3", "4"];
        for i in 0..4 {
            let active = st.step.idx() == i;
            let hov = st.hovered == Some(SetupBtn::StepDot(i));
            rui_tab_trigger(gp, st.step_rcs[i], 5.0 * s, &pal, active, hov);
            let col = if active {
                argb(255, 255, 255, 255)
            } else if i < st.step.idx() {
                c_argb(pal.blue, 255)
            } else {
                c_argb(pal.muted, 255)
            };
            typo.draw_single(gp, f_lbl, step_labels[i], st.step_rcs[i], col, 1);
        }

        // Main Glass Card
        rui_card(gp, rect(pad, card_y, cw, card_h), 12.0 * s, &pal, false, false, false);

        match st.step {
            SetupStep::WhatAvaDoes => {
                typo.draw_single(gp, f_lbl, "WHAT AVA DOES", rect(inner_x, card_y + sc(16, s), inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
                typo.draw_single(gp, f_hero, "Speak naturally. Type 3× faster.", rect(inner_x, card_y + sc(36, s), inner_w, sc(24, s)), c_argb(pal.ink, 255), 0);

                // Miniature Live Floating HUD Preview
                let hud_y = card_y + sc(70, s);
                let hud_h = sc(44, s);
                let hud_rc = rect(inner_x, hud_y, inner_w, hud_h);
                rui_card(gp, hud_rc, 22.0 * s, &pal, true, false, false);
                gp_draw_ava_triangles(
                    gp,
                    (inner_x + sc(28, s)) as f32,
                    (hud_y + hud_h / 2) as f32,
                    38.0 * s,
                    1,
                    sim_lvl,
                    sim_bands,
                    st.anim_phase,
                    st.opts.dark_mode,
                );
                let live_rc = rect(inner_x + inner_w - sc(64, s), hud_y + sc(11, s), sc(52, s), sc(22, s));
                let l_fg = rui_badge_bg(gp, live_rc, 11.0 * s, &pal, RuiBadgeTone::Live);
                typo.draw_single(gp, f_lbl, "LIVE", live_rc, l_fg, 1);
                typo.draw_single(gp, f_sub, "Hold Ctrl + Win and just speak...", rect(inner_x + sc(56, s), hud_y, inner_w - sc(128, s), hud_h), c_argb(pal.ink, 255), 0);

                // 3 Crisp Key Rows
                let rows: [(&str, &str); 3] = [
                    ("Ctrl + Win", "Hold anywhere to dictate & paste"),
                    ("Ctrl + Shift + Space", "Hands-free live typing at cursor"),
                    ("Ctrl + Space", "Read highlighted text aloud"),
                ];
                for (idx, (key, desc)) in rows.iter().enumerate() {
                    let ry = card_y + sc(128, s) + (idx as i32) * sc(38, s);
                    let k_rc = rect(inner_x, ry, sc(140, s), sc(28, s));
                    let k_fg = rui_badge_bg(gp, k_rc, 7.0 * s, &pal, RuiBadgeTone::Outline);
                    typo.draw_single(gp, f_lbl, key, k_rc, k_fg, 1);
                    typo.draw_single(gp, f_sub, desc, rect(inner_x + sc(152, s), ry, inner_w - sc(152, s), sc(28, s)), c_argb(pal.ink, 255), 0);
                }

                typo.draw_single(gp, f_meta, "Works in Word, Chrome, WhatsApp, VS Code & every Windows app.", rect(inner_x, card_y + sc(252, s), inner_w, sc(18, s)), c_argb(pal.muted, 255), 0);

                // Action Bar (Next)
                typo.draw_single(gp, f_meta, "Step 1 of 4  ·  Overview", rect(pad, bar_y, st.next_rc.left - pad - sc(10, s), bar_h), c_argb(pal.muted, 255), 0);
                rui_button(gp, st.next_rc, 9.0 * s, &pal, RuiBtnVariant::Primary, st.hovered == Some(SetupBtn::Next));
                typo.draw_single(gp, f_cta, "Next  →", st.next_rc, argb(255, 255, 255, 255), 1);
            }
            SetupStep::HowItWorks => {
                typo.draw_single(gp, f_lbl, "PRIVACY & SPEED", rect(inner_x, card_y + sc(16, s), inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
                typo.draw_single(gp, f_hero, "100% on your PC. Zero cloud.", rect(inner_x, card_y + sc(36, s), inner_w, sc(24, s)), c_argb(pal.ink, 255), 0);

                let cards: [(&str, &str, bool); 3] = [
                    ("Private & Offline Forever", "Your voice never leaves your computer. Works without internet.", false),
                    ("Smart Punctuation & Lists", "Cleans fillers & pauses automatically and formats bullet points.", true),
                    ("Featherlight Tray Agent", "Fast local voice engine (~270ms latency, 25 languages).", false),
                ];
                for (i, (title, sub, accent)) in cards.iter().enumerate() {
                    let cy = card_y + sc(70, s) + (i as i32) * sc(62, s);
                    let c_rc = rect(inner_x, cy, inner_w, sc(52, s));
                    rui_card(gp, c_rc, 9.0 * s, &pal, *accent, false, !*accent && i == 0);
                    rui_status_dot(
                        gp,
                        (inner_x + sc(16, s)) as f32,
                        (cy + sc(17, s)) as f32,
                        3.8 * s,
                        if *accent { pal.violet } else { pal.blue },
                        false,
                    );
                    typo.draw_single(gp, f_pill, title, rect(inner_x + sc(28, s), cy + sc(7, s), inner_w - sc(40, s), sc(18, s)), c_argb(pal.ink, 255), 0);
                    typo.draw_single(gp, f_meta, sub, rect(inner_x + sc(28, s), cy + sc(26, s), inner_w - sc(40, s), sc(18, s)), c_argb(pal.muted, 255), 0);
                }

                // Back + Next
                rui_button(gp, st.back_rc, 9.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(SetupBtn::Back));
                typo.draw_single(gp, f_pill, "← Back", st.back_rc, c_argb(pal.ink, 255), 1);
                rui_button(gp, st.next_rc, 9.0 * s, &pal, RuiBtnVariant::Primary, st.hovered == Some(SetupBtn::Next));
                typo.draw_single(gp, f_cta, "Next  →", st.next_rc, argb(255, 255, 255, 255), 1);
            }
            SetupStep::SupportQr => {
                let qr_sz = sc(204, s);
                let qr_x = inner_x;
                let qr_y = card_y + sc(22, s);
                let info_x = qr_x + qr_sz + sc(18, s);
                let info_w = (inner_x + inner_w - info_x).max(sc(150, s));
                let badge_rc = rect(info_x, qr_y + sc(4, s), sc(154, s), sc(22, s));
                let copy_rc = rect(info_x, qr_y + sc(166, s), info_w, sc(36, s));
                st.upi_rc = copy_rc;

                gp_draw_agnaa_upi_qr(gp, qr_x as f32, qr_y as f32, qr_sz as f32, st.opts.dark_mode);
                let b_fg = rui_badge_bg(gp, badge_rc, 11.0 * s, &pal, RuiBadgeTone::Violet);
                gp_draw_agnaa_delta_logo(gp, (badge_rc.left + sc(12, s)) as f32, (badge_rc.top + sc(11, s)) as f32, 14.0 * s);
                rui_button(gp, copy_rc, 8.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(SetupBtn::CopyUpi));

                typo.draw_single(gp, f_lbl, "   AGNAA FOUNDATION", badge_rc, b_fg, 1);
                typo.draw_single(gp, f_hero, "Free forever.", rect(info_x, qr_y + sc(36, s), info_w, sc(24, s)), c_argb(pal.ink, 255), 0);
                typo.draw_single(gp, f_meta, "Optional UPI keeps AVA ad-free.", rect(info_x, qr_y + sc(61, s), info_w, sc(18, s)), c_argb(pal.muted, 255), 0);
                typo.draw_single(gp, f_pill, "AGNAA FOUNDATION", rect(info_x, qr_y + sc(92, s), info_w, sc(18, s)), c_argb(pal.ink, 255), 0);
                typo.draw_single(gp, f_meta, "Any UPI App · PhonePe · GPay · Paytm", rect(info_x, qr_y + sc(111, s), info_w, sc(16, s)), c_argb(pal.muted, 255), 0);
                typo.draw_single(gp, f_pill, "8826214348@ybl", rect(info_x, qr_y + sc(136, s), info_w, sc(18, s)), c_argb(pal.blue, 255), 0);
                typo.draw_single(gp, f_pill, if st.copied_upi { "Copied UPI!" } else { "Copy UPI ID" }, copy_rc, if st.copied_upi { c_argb(pal.violet, 255) } else { c_argb(pal.ink, 255) }, 1);

                typo.draw_single(gp, f_meta, "Optional · Scan now or anytime inside AVA Support.", rect(inner_x, card_y + sc(246, s), inner_w, sc(18, s)), c_argb(pal.muted, 255), 0);

                // Back + Continue to Install
                rui_button(gp, st.back_rc, 9.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(SetupBtn::Back));
                typo.draw_single(gp, f_pill, "← Back", st.back_rc, c_argb(pal.ink, 255), 1);
                rui_button(gp, st.next_rc, 9.0 * s, &pal, RuiBtnVariant::Primary, st.hovered == Some(SetupBtn::Next));
                typo.draw_single(gp, f_cta, "Continue to Install  →", st.next_rc, argb(255, 255, 255, 255), 1);
            }
            SetupStep::InstallSetup => {
                // Appearance + Theme
                let theme_y = card_y + sc(32, s);
                let track_h = sc(32, s);
                let track_rc = rect(inner_x, theme_y, inner_w, track_h);
                let th_w = (inner_w - tp * 2) / 2;
                let dark_rc = rect(inner_x + tp, theme_y + tp, th_w, track_h - tp * 2);
                let light_rc = rect(inner_x + tp + th_w, theme_y + tp, inner_w - tp * 2 - th_w, track_h - tp * 2);
                st.dark_rc = dark_rc;
                st.light_rc = light_rc;

                rui_tabs_track(gp, track_rc, 8.0 * s, &pal);
                rui_tab_trigger(gp, dark_rc, 6.0 * s, &pal, st.opts.dark_mode, st.hovered == Some(SetupBtn::ThemeDark));
                rui_tab_trigger(gp, light_rc, 6.0 * s, &pal, !st.opts.dark_mode, st.hovered == Some(SetupBtn::ThemeLight));
                typo.draw_single(gp, f_lbl, "APPEARANCE", rect(inner_x, card_y + sc(13, s), inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
                typo.draw_single(gp, f_pill, "Dark", dark_rc, if st.opts.dark_mode { argb(255, 255, 255, 255) } else { c_argb(pal.muted, 255) }, 1);
                typo.draw_single(gp, f_pill, "Light", light_rc, if !st.opts.dark_mode { argb(255, 255, 255, 255) } else { c_argb(pal.muted, 255) }, 1);

                // Install Location Picker Row
                let loc_lbl_y = card_y + sc(76, s);
                let loc_y = loc_lbl_y + sc(18, s);
                let brw_w = sc(92, s);
                let path_w = (inner_w - brw_w - sc(8, s)).max(sc(180, s));
                let path_rc = rect(inner_x, loc_y, path_w, sc(32, s));
                let brw_rc = rect(path_rc.right + sc(8, s), loc_y, brw_w, sc(32, s));
                st.browse_rc = brw_rc;

                typo.draw_single(gp, f_lbl, "INSTALL LOCATION", rect(inner_x, loc_lbl_y, inner_w, sc(16, s)), c_argb(pal.violet, 255), 0);
                gp_fill_round_rect(gp, path_rc.left as f32, path_rc.top as f32, path_w as f32, (path_rc.bottom - path_rc.top) as f32, 8.0 * s, pal.pill_bot, Some(pal.border));
                let path_disp = compact_path_display(&st.opts.install_dir, 40);
                typo.draw_single(gp, f_meta, &path_disp, rect(path_rc.left + sc(10, s), path_rc.top, path_w - sc(18, s), sc(32, s)), c_argb(pal.ink, 255), 0);
                rui_button(gp, brw_rc, 8.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(SetupBtn::BrowseDir));
                typo.draw_single(gp, f_pill, if st.browsing_dir { "..." } else { "Change" }, brw_rc, c_argb(pal.ink, 255), 1);

                // Toggles
                let tog_w = sc(38, s);
                let tog_h = sc(21, s);
                let t1_y = loc_y + sc(44, s);
                let t2_y = t1_y + sc(30, s);
                let t3_y = t2_y + sc(30, s);
                let auto_rc = rect(inner_x + inner_w - tog_w, t1_y, tog_w, tog_h);
                let desk_rc = rect(inner_x + inner_w - tog_w, t2_y, tog_w, tog_h);
                let hud_rc = rect(inner_x + inner_w - tog_w, t3_y, tog_w, tog_h);
                st.auto_rc = auto_rc;
                st.desk_rc = desk_rc;
                st.hud_rc = hud_rc;

                gp_draw_toggle_pill(gp, auto_rc, st.opts.autostart, &pal);
                gp_draw_toggle_pill(gp, desk_rc, st.opts.desktop_shortcut, &pal);
                gp_draw_toggle_pill(gp, hud_rc, st.opts.hud_enabled, &pal);
                typo.draw_single(gp, f_sub, "Launch at login", rect(inner_x, t1_y, inner_w - tog_w - sc(10, s), tog_h), c_argb(pal.ink, 255), 0);
                typo.draw_single(gp, f_sub, "Desktop shortcut", rect(inner_x, t2_y, inner_w - tog_w - sc(10, s), tog_h), c_argb(pal.ink, 255), 0);
                typo.draw_single(gp, f_sub, "Floating HUD", rect(inner_x, t3_y, inner_w - tog_w - sc(10, s), tog_h), c_argb(pal.ink, 255), 0);

                // Status / Progress Row
                let prog_pct = if st.installed { 100u8 } else { st.progress.load(Ordering::Relaxed) };
                if st.installing || st.installed {
                    let py = (status_y + sc(16, s)) as f32;
                    let ph = sc(4, s) as f32;
                    gp_fill_round_rect(gp, pad as f32, py, cw as f32, ph, 2.0 * s, pal.pill_bot, None);
                    let fw = ((cw as f32) * (prog_pct as f32 / 100.0)).max(8.0 * s);
                    gp_fill_gradient_round_rect(gp, pad as f32, py, fw, ph, 2.0 * s, argb(255, 30, 58, 138), argb(255, 124, 58, 237), true, None);
                    typo.draw_single(gp, f_meta, &st.status, rect(pad, status_y - sc(2, s), cw, sc(16, s)), c_argb(pal.muted, 255), 0);
                } else {
                    rui_status_dot(gp, (pad + sc(6, s)) as f32, (status_y + sc(9, s)) as f32, 3.6 * s, pal.violet, false);
                    typo.draw_single(gp, f_meta, &st.status, rect(pad + sc(16, s), status_y, cw - sc(16, s), sc(18, s)), c_argb(pal.muted, 255), 0);
                }

                // Back + Install Button
                if !st.installing && !st.installed {
                    rui_button(gp, st.back_rc, 9.0 * s, &pal, RuiBtnVariant::Outline, st.hovered == Some(SetupBtn::Back));
                    typo.draw_single(gp, f_pill, "← Back", st.back_rc, c_argb(pal.ink, 255), 1);
                }
                if st.installed {
                    gp_fill_gradient_round_rect(gp, st.install_rc.left as f32, st.install_rc.top as f32, (st.install_rc.right - st.install_rc.left) as f32, bar_h as f32, 9.0 * s, argb(255, 30, 58, 138), argb(255, 109, 40, 217), true, Some(argb(115, 139, 92, 246)));
                } else {
                    rui_button(gp, st.install_rc, 9.0 * s, &pal, RuiBtnVariant::Primary, st.hovered == Some(SetupBtn::Install));
                }
                let cta_lbl = if st.installed { "Installed" } else if st.installing { "Installing..." } else { "Install" };
                typo.draw_single(gp, f_cta, cta_lbl, st.install_rc, argb(255, 255, 255, 255), 1);
            }
        }

        // Persistent Footer with Official Pure White AGNAA™ Logo
        let brand_col = c_argb(pal.ink, 255);
        let mw = gp_draw_agnaa_brand_mark(gp, &typo, pad as f32, (foot_y + sc(1, s)) as f32, 21.0 * s, brand_col);
        let fx = pad + mw.round() as i32 + sc(10, s);
        typo.draw_single(gp, f_meta, "Designed by AGNAA FOUNDATION · © 2026 AGNAA™", rect(fx, foot_y, cw - sc(86, s) - (fx - pad), sc(24, s)), c_argb(pal.muted, 255), 0);
        typo.draw_single(gp, f_meta, "agnaa.in", rect(pad, foot_y, cw, sc(24, s)), c_argb(pal.muted, 255), 2);

        GdipDeleteGraphics(gp);
    }

    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    for gf in [f_title, f_hero, f_sub, f_lbl, f_pill, f_meta, f_cta] {
        if !gf.is_null() {
            GdipDeleteFont(gf);
        }
    }
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp as _);
    DeleteDC(mem_dc);
}

fn in_rect(rc: RECT, x: i32, y: i32) -> bool {
    x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_custom_install_directory() {
        assert_eq!(
            normalize_chosen_install_dir(Path::new(r"D:\Apps")),
            PathBuf::from(r"D:\Apps\AVA")
        );
        assert_eq!(
            normalize_chosen_install_dir(Path::new(r"D:\Apps\AVA")),
            PathBuf::from(r"D:\Apps\AVA")
        );
        assert_eq!(
            normalize_chosen_install_dir(Path::new(r"D:\Tools\ava")),
            PathBuf::from(r"D:\Tools\ava")
        );
    }

    #[test]
    fn upgrade_preserves_existing_user_prefs() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!("ava_setup_upg_{}_{nanos}", std::process::id()));
        let app_data = root.join("data");
        let install_dir = root.join("install");
        fs::create_dir_all(&app_data).unwrap();
        fs::write(app_data.join("prefs.txt"), "dark").unwrap();
        fs::write(app_data.join("hud_pref.txt"), "0").unwrap();
        fs::write(app_data.join("model_pref_v3.txt"), "intl-small").unwrap();

        let opts = InstallOptions {
            install_dir: install_dir.clone(),
            dark_mode: false,
            desktop_shortcut: true,
            autostart: false,
            hud_enabled: true,
            isolated: false,
            upgrade: true,
        };
        apply_install_prefs(&app_data, &install_dir, &opts);

        assert_eq!(fs::read_to_string(app_data.join("prefs.txt")).unwrap(), "dark");
        assert_eq!(fs::read_to_string(app_data.join("hud_pref.txt")).unwrap(), "0");
        assert_eq!(fs::read_to_string(app_data.join("model_pref_v3.txt")).unwrap(), "intl-small");
        assert_eq!(
            fs::read_to_string(app_data.join("install_dir.txt")).unwrap(),
            install_dir.to_string_lossy()
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    #[ignore]
    fn render_setup_screenshot() {
        unsafe {
            ensure_gdiplus();
            let w = CLIENT_W;
            let h = CLIENT_H;
            let screen_dc = windows_sys::Win32::Graphics::Gdi::GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let mut bits: *mut c_void = null_mut();
            let bmi = windows_sys::Win32::Graphics::Gdi::BITMAPINFO {
                bmiHeader: windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: windows_sys::Win32::Graphics::Gdi::BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed()],
            };
            let dib = windows_sys::Win32::Graphics::Gdi::CreateDIBSection(
                mem_dc, &bmi, windows_sys::Win32::Graphics::Gdi::DIB_RGB_COLORS, &mut bits, null_mut(), 0,
            );
            let old = SelectObject(mem_dc, dib as _);
            let mut st = SetupUiState {
                step: SetupStep::WhatAvaDoes,
                status: "Ready to install".to_string(),
                accent: (167, 139, 250),
                opts: InstallOptions {
                    install_dir: PathBuf::from(r"C:\Users\sridh\AppData\Local\AVA"),
                    ..InstallOptions::default()
                },
                browsing_dir: false,
                installing: false,
                installed: false,
                install_failed: false,
                copied_upi: false,
                offline_bundle: true,
                anim_phase: 14,
                progress: Arc::new(AtomicU8::new(0)),
                status_slot: Arc::new(Mutex::new("Ready to install".to_string())),
                install_slot: Arc::new(Mutex::new(None)),
                dir_pick_slot: Arc::new(Mutex::new(None)),
                hovered: None,
                step_rcs: [rect(0, 0, 0, 0); 4],
                next_rc: rect(0, 0, 0, 0),
                back_rc: rect(0, 0, 0, 0),
                dark_rc: rect(0, 0, 0, 0),
                light_rc: rect(0, 0, 0, 0),
                browse_rc: rect(0, 0, 0, 0),
                auto_rc: rect(0, 0, 0, 0),
                desk_rc: rect(0, 0, 0, 0),
                hud_rc: rect(0, 0, 0, 0),
                install_rc: rect(0, 0, 0, 0),
                upi_rc: rect(0, 0, 0, 0),
            };
            let save_dib = |path: &str| {
                let raw = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let file_size = 54u32 + raw.len() as u32;
                let mut bmp = Vec::with_capacity(file_size as usize);
                bmp.extend_from_slice(b"BM");
                bmp.extend_from_slice(&file_size.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&54u32.to_le_bytes());
                bmp.extend_from_slice(&40u32.to_le_bytes());
                bmp.extend_from_slice(&w.to_le_bytes());
                bmp.extend_from_slice(&(-h).to_le_bytes());
                bmp.extend_from_slice(&1u16.to_le_bytes());
                bmp.extend_from_slice(&32u16.to_le_bytes());
                bmp.extend_from_slice(&0u32.to_le_bytes());
                bmp.extend_from_slice(&(raw.len() as u32).to_le_bytes());
                bmp.extend_from_slice(&[0u8; 16]);
                bmp.extend_from_slice(raw);
                std::fs::write(path, bmp).unwrap();
            };

            st.step = SetupStep::WhatAvaDoes;
            paint_setup_dims(w, h, 1.0, mem_dc, &mut st);
            save_dib(r"C:\Users\sridh\.gemini\antigravity\brain\131e9f48-0e6e-4409-8efb-5bbf01be38a5\scratch\design_setup_step1.bmp");

            st.step = SetupStep::HowItWorks;
            paint_setup_dims(w, h, 1.0, mem_dc, &mut st);
            save_dib(r"C:\Users\sridh\.gemini\antigravity\brain\131e9f48-0e6e-4409-8efb-5bbf01be38a5\scratch\design_setup_step2.bmp");

            st.step = SetupStep::SupportQr;
            paint_setup_dims(w, h, 1.0, mem_dc, &mut st);
            save_dib(r"C:\Users\sridh\.gemini\antigravity\brain\131e9f48-0e6e-4409-8efb-5bbf01be38a5\scratch\design_setup_qr.bmp");

            st.step = SetupStep::InstallSetup;
            paint_setup_dims(w, h, 1.0, mem_dc, &mut st);
            save_dib(r"C:\Users\sridh\.gemini\antigravity\brain\131e9f48-0e6e-4409-8efb-5bbf01be38a5\scratch\design_setup_installer.bmp");

            SelectObject(mem_dc, old);
            DeleteObject(dib as _);
            DeleteDC(mem_dc);
            windows_sys::Win32::Graphics::Gdi::ReleaseDC(null_mut(), screen_dc);
        }
    }
}
