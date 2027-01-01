use directories::ProjectDirs;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const STORE_PDP_URI: &str = "ms-windows-store://pdp/?ProductId=9PFQR9J8XBWP";

const RELEASES_LATEST_URL: &str = "https://github.com/Sridhar1997114/ava/releases/latest";
const RELEASE_DOWNLOAD_BASE: &str = "https://github.com/Sridhar1997114/ava/releases/download";
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
const RELEASES_TAG_BASE: &str = "https://github.com/Sridhar1997114/ava/releases/tag";
const AUTO_CHECK_INTERVAL_SECS: u64 = 12 * 3600;
const MIN_SETUP_BYTES: u64 = 5 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReleaseCheck {
    UpToDate {
        current: String,
    },
    Available {
        tag: String,
        version: String,
        page_url: String,
    },
}

/// Returns AVA's per-user local data directory (`%APPDATA%\agnaa\ava\data` on Windows).
pub fn data_dir() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        return dirs.data_dir().to_path_buf();
    }
    PathBuf::from(".")
}

/// Directory used to store throttled update timestamps and staged standalone installers.
pub fn updates_dir() -> PathBuf {
    data_dir().join("updates")
}

/// Detects Microsoft Store / MSIX packaged execution so Store builds delegate updates strictly to Windows Store.
#[cfg(target_os = "windows")]
pub fn is_packaged_store_app() -> bool {
    use std::ffi::c_void;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    type GetCurrentPackageFullNameFn = unsafe extern "system" fn(*mut u32, *mut u16) -> i32;
    const ERROR_INSUFFICIENT_BUFFER_CODE: i32 = 122;

    let k32: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
    unsafe {
        let hmod = GetModuleHandleW(k32.as_ptr());
        if !hmod.is_null() {
            if let Some(proc_ptr) = GetProcAddress(hmod, b"GetCurrentPackageFullName\0".as_ptr()) {
                let func: GetCurrentPackageFullNameFn =
                    std::mem::transmute::<*const c_void, GetCurrentPackageFullNameFn>(
                        proc_ptr as *const c_void,
                    );
                let mut len = 0u32;
                let rc = func(&mut len, std::ptr::null_mut());
                if rc == 0 || rc == ERROR_INSUFFICIENT_BUFFER_CODE {
                    return true;
                }
            }
        }
    }

    std::env::current_exe()
        .ok()
        .map(|p| {
            p.to_string_lossy()
                .to_ascii_lowercase()
                .contains("\\windowsapps\\")
        })
        .unwrap_or(false)
}

#[cfg(not(target_os = "windows"))]
pub fn is_packaged_store_app() -> bool {
    false
}

/// Parses a semantic or Windows 4-part version string (`ava-v2.0.2`, `v2.0.0.1`, `2.1`) into `[major, minor, patch, build]`.
pub fn parse_version_tuple(raw: &str) -> Option<[u32; 4]> {
    let mut s = raw.trim();
    for prefix in ["ava-v", "AVA-v", "ava-V", "ava-", "AVA-", "v", "V"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    let core = s.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = [0u32; 4];
    let mut count = 0usize;
    for seg in core.split('.') {
        if count >= 4 || seg.is_empty() {
            return None;
        }
        parts[count] = seg.parse::<u32>().ok()?;
        count += 1;
    }
    if count == 0 {
        None
    } else {
        Some(parts)
    }
}

/// Normalizes a release tag or version string (`ava-v2.0.2` -> `2.0.2`) for display.
pub fn display_version(tag: &str) -> String {
    let mut s = tag.trim();
    for prefix in ["ava-v", "AVA-v", "ava-", "AVA-", "v", "V"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s.to_string()
}

/// Returns `true` strictly when `candidate` represents a newer version than `current`.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_version_tuple(current), parse_version_tuple(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Extracts the release tag from a redirected GitHub `/releases/tag/<tag>` URL.
pub fn parse_tag_from_release_url(url: &str) -> Option<String> {
    let clean = url.split(['?', '#']).next()?.trim_end_matches('/');
    let (_, tag) = clean.rsplit_once("/releases/tag/")?;
    let tag = tag.trim();
    if tag.is_empty() || tag.contains('/') {
        None
    } else {
        Some(tag.to_string())
    }
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn should_auto_check_in(dir: &Path, now_secs: u64) -> bool {
    let marker = dir.join("last_check.txt");
    let Ok(raw) = fs::read_to_string(marker) else {
        return true;
    };
    let Ok(last) = raw.trim().parse::<u64>() else {
        return true;
    };
    now_secs.saturating_sub(last) >= AUTO_CHECK_INTERVAL_SECS
}

/// Returns `true` when at least 12 hours have elapsed since the previous background update check.
pub fn should_auto_check() -> bool {
    should_auto_check_in(&updates_dir(), unix_now_secs())
}

pub fn record_check_now() {
    let dir = updates_dir();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join("last_check.txt"), unix_now_secs().to_string());
}

fn build_http_agent(total_timeout_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout(Duration::from_secs(total_timeout_secs))
        .redirects(6)
        .build()
}

/// Queries GitHub's `/releases/latest` redirect (avoiding REST API IP rate limits) and compares against `APP_VERSION`.
pub fn check_latest_release() -> Result<ReleaseCheck, String> {
    let agent = build_http_agent(15);
    let ua = format!("AVA-Updater/{APP_VERSION}");

    let resp = match agent.head(RELEASES_LATEST_URL).set("User-Agent", &ua).call() {
        Ok(r) => r,
        Err(_) => agent
            .get(RELEASES_LATEST_URL)
            .set("User-Agent", &ua)
            .call()
            .map_err(|e| format!("Network check failed: {e}"))?,
    };

    let final_url = resp.get_url().to_string();
    let Some(tag) = parse_tag_from_release_url(&final_url) else {
        return Ok(ReleaseCheck::UpToDate {
            current: APP_VERSION.to_string(),
        });
    };

    if is_newer_version(APP_VERSION, &tag) {
        Ok(ReleaseCheck::Available {
            version: display_version(&tag),
            tag,
            page_url: final_url,
        })
    } else {
        Ok(ReleaseCheck::UpToDate {
            current: APP_VERSION.to_string(),
        })
    }
}

/// Validates that a downloaded Windows installer meets the minimum size and begins with an `MZ` PE header.
pub fn is_valid_windows_installer(path: &Path) -> bool {
    is_valid_pe_with_min_bytes(path, MIN_SETUP_BYTES)
}

fn is_valid_pe_with_min_bytes(path: &Path, min_bytes: u64) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if meta.len() < min_bytes {
        return false;
    }
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).is_ok() && &magic == b"MZ"
}

fn parse_pending_manifest(raw: &str) -> Option<(String, PathBuf)> {
    let mut lines = raw.lines().map(str::trim).filter(|l| !l.is_empty());
    let ver = lines.next()?.to_string();
    let path = PathBuf::from(lines.next()?);
    Some((ver, path))
}

fn format_pending_manifest(version: &str, staged_path: &Path) -> String {
    format!("{}\n{}\n", version.trim(), staged_path.display())
}

/// Removes consumed or outdated staged setup executables inside `dir`.
fn cleanup_stale_installers_in(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            if name.starts_with("AVA-Web-Setup-")
                && (name.ends_with(".exe") || name.ends_with(".part"))
            {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

/// Returns `(version, installer_path)` if a newer validated Windows update is already staged on disk.
pub fn ready_pending_update() -> Option<(String, PathBuf)> {
    if is_packaged_store_app() {
        return None;
    }
    let udir = updates_dir();
    let pending_file = udir.join("pending.txt");
    let raw = fs::read_to_string(&pending_file).ok()?;
    let Some((ver, path)) = parse_pending_manifest(&raw) else {
        let _ = fs::remove_file(&pending_file);
        return None;
    };
    if !is_newer_version(APP_VERSION, &ver) {
        let _ = fs::remove_file(&pending_file);
        cleanup_stale_installers_in(&udir);
        return None;
    }
    if !is_valid_windows_installer(&path) {
        let _ = fs::remove_file(&pending_file);
        let _ = fs::remove_file(&path);
        return None;
    }
    Some((ver, path))
}

/// Cleans up leftovers from an already-completed upgrade on startup.
pub fn cleanup_completed_updates() {
    if is_packaged_store_app() {
        return;
    }
    let udir = updates_dir();
    let pending_file = udir.join("pending.txt");
    if let Ok(raw) = fs::read_to_string(&pending_file) {
        if let Some((ver, _)) = parse_pending_manifest(&raw) {
            if !is_newer_version(APP_VERSION, &ver) {
                let _ = fs::remove_file(&pending_file);
                cleanup_stale_installers_in(&udir);
            }
        }
    } else if udir.exists() {
        cleanup_stale_installers_in(&udir);
    }
}

/// Downloads `AVA-Web-Setup.exe` for `tag`, verifies its PE header, and stages `pending.txt`.
pub fn download_windows_update(tag: &str) -> Result<(String, PathBuf), String> {
    if is_packaged_store_app() {
        return Err("Store builds update automatically via Microsoft Store".to_string());
    }
    let version = display_version(tag);
    let udir = updates_dir();
    fs::create_dir_all(&udir).map_err(|e| format!("Failed creating updates folder: {e}"))?;

    let final_path = udir.join(format!("AVA-Web-Setup-{version}.exe"));
    if is_valid_windows_installer(&final_path) {
        fs::write(
            udir.join("pending.txt"),
            format_pending_manifest(&version, &final_path),
        )
        .map_err(|e| format!("Failed writing pending update state: {e}"))?;
        return Ok((version, final_path));
    }

    let part_path = udir.join(format!("AVA-Web-Setup-{version}.exe.part"));
    let _ = fs::remove_file(&part_path);

    let agent = build_http_agent(180);
    let ua = format!("AVA-Updater/{APP_VERSION}");
    let url = format!("{RELEASE_DOWNLOAD_BASE}/{tag}/AVA-Web-Setup.exe");

    let resp = agent
        .get(&url)
        .set("User-Agent", &ua)
        .call()
        .map_err(|e| format!("Download failed: {e}"))?;

    {
        let mut reader = resp.into_reader();
        let mut out =
            fs::File::create(&part_path).map_err(|e| format!("Write failed: {e}"))?;
        std::io::copy(&mut reader, &mut out).map_err(|e| format!("Stream error: {e}"))?;
    }

    if !is_valid_windows_installer(&part_path) {
        let _ = fs::remove_file(&part_path);
        return Err("Downloaded setup failed validation".to_string());
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Failed finalizing update file: {e}"))?;

    fs::write(
        udir.join("pending.txt"),
        format_pending_manifest(&version, &final_path),
    )
    .map_err(|e| format!("Failed staging update manifest: {e}"))?;

    Ok((version, final_path))
}

fn resolve_install_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.to_path_buf();
        }
    }
    if let Ok(raw) = fs::read_to_string(data_dir().join("install_dir.txt")) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    std::env::var("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("AVA"))
        .unwrap_or_else(|_| PathBuf::from(r"C:\Program Files\AVA"))
}

/// Spawns a staged `AVA-Web-Setup-*.exe` in silent preference-preserving upgrade mode.
pub fn launch_staged_update(staged_exe: &Path) -> Result<(), String> {
    if is_packaged_store_app() {
        return Err("Store builds update automatically via Microsoft Store".to_string());
    }
    if !is_valid_windows_installer(staged_exe) {
        return Err("Staged installer is missing or invalid".to_string());
    }
    // Remove pending.txt *before* launching so a canceled or failed install cannot loop forever at next boot.
    let _ = fs::remove_file(updates_dir().join("pending.txt"));

    let target_dir = resolve_install_dir();
    let dir_str = target_dir.to_string_lossy().to_string();
    Command::new(staged_exe)
        .args(["--silent", "--upgrade", "--dir", &dir_str])
        .spawn()
        .map_err(|e| format!("Failed launching updater: {e}"))?;
    Ok(())
}

/// If a valid newer standalone update was staged in an earlier session, launches it silently at startup before loading models.
pub fn try_apply_pending_update_at_startup() -> bool {
    if is_packaged_store_app() {
        return false;
    }
    let Some((_ver, path)) = ready_pending_update() else {
        cleanup_completed_updates();
        return false;
    };
    launch_staged_update(&path).is_ok()
}

/// Resolves the best macOS download URL for `tag` (direct architecture `.dmg` if published, else GitHub Release page).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn mac_download_url(tag: &str) -> String {
    let ver = display_version(tag);
    let candidates = if cfg!(target_arch = "aarch64") {
        [
            format!("{RELEASE_DOWNLOAD_BASE}/{tag}/AVA-v{ver}-macOS-Lite.dmg"),
            format!("{RELEASE_DOWNLOAD_BASE}/{tag}/AVA-v2.0-macOS-Lite.dmg"),
        ]
    } else {
        [
            format!("{RELEASE_DOWNLOAD_BASE}/{tag}/AVA-v{ver}-macOS-Intel-Lite.dmg"),
            format!("{RELEASE_DOWNLOAD_BASE}/{tag}/AVA-v2.0-macOS-Intel-Lite.dmg"),
        ]
    };
    let agent = build_http_agent(8);
    let ua = format!("AVA-Updater/{APP_VERSION}");
    for url in candidates {
        if let Ok(resp) = agent.head(&url).set("User-Agent", &ua).call() {
            if (200..400).contains(&resp.status()) {
                return url;
            }
        }
    }
    format!("{RELEASES_TAG_BASE}/{tag}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "ava_updater_{tag}_{}_{nanos}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn parses_version_tuples_across_formats() {
        assert_eq!(parse_version_tuple("2.0.2"), Some([2, 0, 2, 0]));
        assert_eq!(parse_version_tuple("ava-v2.0.2"), Some([2, 0, 2, 0]));
        assert_eq!(parse_version_tuple("v2.0.0.1"), Some([2, 0, 0, 1]));
        assert_eq!(parse_version_tuple("v2.1"), Some([2, 1, 0, 0]));
        assert_eq!(parse_version_tuple("ava-v2.0.3-beta"), Some([2, 0, 3, 0]));
        assert_eq!(parse_version_tuple(""), None);
        assert_eq!(parse_version_tuple("latest"), None);
    }

    #[test]
    fn compares_versions_strictly() {
        assert!(is_newer_version("2.0.0.1", "ava-v2.0.2"));
        assert!(is_newer_version("2.0.2", "ava-v2.0.3"));
        assert!(is_newer_version("2.0.2", "v2.1.0"));
        assert!(!is_newer_version("2.0.2", "ava-v2.0.2"));
        assert!(!is_newer_version("2.0.2", "ava-v2.0.1"));
        assert!(!is_newer_version("2.0.2", "2.0.0.1"));
    }

    #[test]
    fn parses_github_release_redirect_urls() {
        assert_eq!(
            parse_tag_from_release_url("https://github.com/Sridhar1997114/ava/releases/tag/ava-v2.0.2"),
            Some("ava-v2.0.2".to_string())
        );
        assert_eq!(
            parse_tag_from_release_url("https://github.com/Sridhar1997114/ava/releases/tag/v2.0.3?ref=ava"),
            Some("v2.0.3".to_string())
        );
        assert_eq!(
            parse_tag_from_release_url("https://github.com/Sridhar1997114/ava/releases"),
            None
        );
    }

    #[test]
    fn validates_pe_header_and_min_size() {
        let dir = temp_test_dir("pe");
        let small = dir.join("tiny.exe");
        fs::write(&small, b"MZ\x90\x00").unwrap();
        assert!(!is_valid_pe_with_min_bytes(&small, 1024));
        assert!(is_valid_pe_with_min_bytes(&small, 4));

        let html = dir.join("404.exe");
        fs::write(&html, b"<!DOCTYPE html>not found").unwrap();
        assert!(!is_valid_pe_with_min_bytes(&html, 4));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn enforces_twelve_hour_throttle() {
        let dir = temp_test_dir("throttle");
        assert!(should_auto_check_in(&dir, 100_000));
        fs::write(dir.join("last_check.txt"), "100000").unwrap();
        assert!(!should_auto_check_in(&dir, 100_000 + 3600));
        assert!(should_auto_check_in(&dir, 100_000 + AUTO_CHECK_INTERVAL_SECS));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn roundtrips_pending_manifest_and_cleanup() {
        let dir = temp_test_dir("manifest");
        let exe = dir.join("AVA-Web-Setup-2.0.3.exe");
        fs::write(&exe, b"MZ").unwrap();
        let raw = format_pending_manifest("2.0.3", &exe);
        assert_eq!(parse_pending_manifest(&raw), Some(("2.0.3".to_string(), exe.clone())));

        cleanup_stale_installers_in(&dir);
        assert!(!exe.exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
