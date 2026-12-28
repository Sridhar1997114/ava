use directories::ProjectDirs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::io::AsRawHandle;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Locates the bundled CUDA runtime directory containing `whisper-server.exe`
/// and `ggml-cuda.dll` (next to `ava.exe` first, then `%APPDATA%\agnaa\ava\data\cuda`).
pub fn cuda_runtime_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("cuda"));
            candidates.push(dir.to_path_buf());
        }
    }
    if let Some(dirs) = ProjectDirs::from("com", "agnaa", "ava") {
        candidates.push(dirs.data_dir().join("cuda"));
    }

    for dir in candidates {
        if dir.join("whisper-server.exe").is_file() && dir.join("ggml-cuda.dll").is_file() {
            return Some(dir);
        }
    }
    None
}

struct ServerHandle {
    port: u16,
    child: Child,
    loaded_model: PathBuf,
    ready: bool,
    warming: bool,
    #[cfg(target_os = "windows")]
    job_handle: usize,
}

#[derive(Default)]
struct WorkerState {
    server: Option<ServerHandle>,
    disabled: bool,
    disabled_reason: Option<String>,
}

pub struct CudaWorker {
    runtime_dir: PathBuf,
    state: Mutex<WorkerState>,
}

impl CudaWorker {
    pub fn discover() -> Option<Self> {
        let runtime_dir = cuda_runtime_dir()?;
        Some(Self {
            runtime_dir,
            state: Mutex::new(WorkerState::default()),
        })
    }

    pub fn is_disabled(&self) -> bool {
        self.state.lock().map(|g| g.disabled).unwrap_or(true)
    }

    /// Hot-swaps an already running CUDA server to `model_path` asynchronously (0.27s on GTX 1650)
    /// or starts prewarming if the server was not started yet.
    pub fn ensure_model_warm_async(
        worker: &std::sync::Arc<Self>,
        model_path: PathBuf,
        lang: &str,
    ) {
        let needs_spawn = {
            let mut g = match worker.state.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if g.disabled {
                return;
            }
            if let Some(ref mut srv) = g.server {
                if srv.child.try_wait().ok().flatten().is_none() {
                    if srv.ready && srv.loaded_model != model_path {
                        let port = srv.port;
                        let target = model_path.clone();
                        let w = std::sync::Arc::clone(worker);
                        drop(g);
                        thread::spawn(move || {
                            if hotload_model(port, &target).is_ok() {
                                if let Ok(mut g2) = w.state.lock() {
                                    if let Some(ref mut s2) = g2.server {
                                        if s2.port == port {
                                            s2.loaded_model = target;
                                        }
                                    }
                                }
                            }
                        });
                    }
                    false
                } else {
                    shutdown_locked(&mut g);
                    true
                }
            } else {
                true
            }
        };
        if needs_spawn {
            Self::prewarm_async(worker, model_path, lang);
        }
    }

    /// Spawns `whisper-server.exe` in the background so GPU model loading happens
    /// asynchronously while AVA finishes opening its UI (~0 ms perceived startup).
    pub fn prewarm_async(worker: &std::sync::Arc<Self>, model_path: PathBuf, lang: &str) {
        let port = match spawn_server_if_needed(&worker.runtime_dir, &worker.state, &model_path, lang) {
            Ok(Some(p)) => p,
            Ok(None) | Err(_) => return,
        };
        let w = std::sync::Arc::clone(worker);
        thread::spawn(move || {
            let ok = wait_server_ready(&w.state, port, Duration::from_secs(45));
            if let Ok(mut g) = w.state.lock() {
                if let Some(ref mut srv) = g.server {
                    if srv.port == port {
                        srv.warming = false;
                        srv.ready = ok;
                    }
                }
                if !ok {
                    shutdown_locked(&mut g);
                    g.disabled = true;
                    g.disabled_reason =
                        Some("CUDA worker failed to initialize (falling back to CPU)".into());
                }
            }
        });
    }

    pub fn transcribe_16k(
        &self,
        model_path: &Path,
        samples: &[f32],
        lang: &str,
        translate: bool,
        prompt: &str,
    ) -> Result<String, String> {
        let (port, loaded_model) = self.acquire_ready_server(model_path, lang)?;

        if loaded_model != model_path {
            hotload_model(port, model_path)?;
            if let Ok(mut g) = self.state.lock() {
                if let Some(ref mut srv) = g.server {
                    if srv.port == port {
                        srv.loaded_model = model_path.to_path_buf();
                    }
                }
            }
        }

        // Pad clips shorter than 1.05s slightly with trailing silence so GPU Whisper
        // encoder/decoder sees healthy frame margins cleanly.
        let mut padded;
        let pcm = if samples.len() < 16_800 {
            padded = Vec::with_capacity(16_800);
            padded.extend_from_slice(samples);
            padded.resize(16_800, 0.0);
            &padded[..]
        } else {
            samples
        };

        let wav = encode_wav_16k_mono(pcm);
        post_inference(port, &wav, lang, translate, prompt)
    }

    fn acquire_ready_server(&self, model_path: &Path, lang: &str) -> Result<(u16, PathBuf), String> {
        let wait_target = {
            let mut g = self.state.lock().map_err(|_| "CUDA lock poisoned".to_string())?;
            if g.disabled {
                return Err(g
                    .disabled_reason
                    .clone()
                    .unwrap_or_else(|| "CUDA unavailable".to_string()));
            }
            if let Some(ref mut srv) = g.server {
                if srv.child.try_wait().ok().flatten().is_some() {
                    shutdown_locked(&mut g);
                    None
                } else if srv.ready {
                    return Ok((srv.port, srv.loaded_model.clone()));
                } else if srv.warming {
                    Some(srv.port)
                } else {
                    return Ok((srv.port, srv.loaded_model.clone()));
                }
            } else {
                None
            }
        };

        if let Some(wp) = wait_target {
            let deadline = Instant::now() + Duration::from_millis(3_500);
            while Instant::now() < deadline {
                if probe_http_ready(wp) {
                    let mut g = self.state.lock().map_err(|_| "CUDA lock poisoned".to_string())?;
                    if let Some(ref mut srv) = g.server {
                        if srv.port == wp {
                            srv.ready = true;
                            srv.warming = false;
                            return Ok((wp, srv.loaded_model.clone()));
                        }
                    }
                }
                thread::sleep(Duration::from_millis(60));
            }
            return Err("CUDA GPU still warming up".to_string());
        }

        let Some(p) = spawn_server_if_needed(&self.runtime_dir, &self.state, model_path, lang)?
        else {
            return Err("CUDA unavailable".to_string());
        };
        let ok = wait_server_ready(&self.state, p, Duration::from_secs(45));
        let mut g = self.state.lock().map_err(|_| "CUDA lock poisoned".to_string())?;
        if let Some(ref mut srv) = g.server {
            if srv.port == p && ok {
                srv.warming = false;
                srv.ready = true;
                return Ok((p, srv.loaded_model.clone()));
            }
        }
        shutdown_locked(&mut g);
        g.disabled = true;
        g.disabled_reason = Some("CUDA worker failed to become ready".into());
        Err("CUDA worker failed to become ready".into())
    }

    pub fn shutdown(&self) {
        if let Ok(mut g) = self.state.lock() {
            shutdown_locked(&mut g);
        }
    }
}

impl Drop for CudaWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn spawn_server_if_needed(
    runtime_dir: &Path,
    state: &Mutex<WorkerState>,
    model_path: &Path,
    lang: &str,
) -> Result<Option<u16>, String> {
    let mut g = state.lock().map_err(|_| "CUDA lock poisoned".to_string())?;
    if g.disabled {
        return Ok(None);
    }
    if let Some(ref mut srv) = g.server {
        if srv.child.try_wait().ok().flatten().is_none() {
            return Ok(Some(srv.port));
        }
        shutdown_locked(&mut g);
    }

    if !model_path.is_file() {
        return Err(format!("Missing model file {}", model_path.display()));
    }

    let port = pick_free_port()?;
    let exe = runtime_dir.join("whisper-server.exe");
    let mut cmd = Command::new(&exe);
    cmd.current_dir(runtime_dir)
        .args([
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--model",
            &model_path.to_string_lossy(),
            "-l",
            lang,
            "-t",
            "4",
            "-bo",
            "1",
            "-nf",
            "-nt",
            "-nth",
            "0.45",
            "-fa",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn whisper-server CUDA: {e}"))?;

    #[cfg(target_os = "windows")]
    let job_handle = attach_kill_on_close_job(&child);

    g.server = Some(ServerHandle {
        port,
        child,
        loaded_model: model_path.to_path_buf(),
        ready: false,
        warming: true,
        #[cfg(target_os = "windows")]
        job_handle,
    });
    Ok(Some(port))
}

fn wait_server_ready(state: &Mutex<WorkerState>, port: u16, max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    while Instant::now() < deadline {
        if probe_http_ready(port) {
            return true;
        }
        if let Ok(mut g) = state.lock() {
            if let Some(ref mut srv) = g.server {
                if srv.child.try_wait().ok().flatten().is_some() {
                    return false;
                }
            } else {
                return false;
            }
        }
        thread::sleep(Duration::from_millis(80));
    }
    false
}

fn shutdown_locked(state: &mut WorkerState) {
    if let Some(mut srv) = state.server.take() {
        let _ = srv.child.kill();
        let _ = srv.child.wait();
        #[cfg(target_os = "windows")]
        if srv.job_handle != 0 {
            unsafe {
                win_job::CloseHandle(srv.job_handle as isize);
            }
        }
    }
}

fn pick_free_port() -> Result<u16, String> {
    let l = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| format!("Failed to bind ephemeral port: {e}"))?;
    let port = l
        .local_addr()
        .map_err(|e| format!("Failed to inspect ephemeral port: {e}"))?
        .port();
    drop(l);
    Ok(port)
}

fn probe_http_ready(port: u16) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(120)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));
    if stream
        .write_all(b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut buf = [0u8; 64];
    matches!(stream.read(&mut buf), Ok(n) if n > 0 && buf[..n].starts_with(b"HTTP/1."))
}

fn hotload_model(port: u16, model_path: &Path) -> Result<(), String> {
    let boundary = "----AvaCudaBoundary7F9A3B";
    let mut body = Vec::with_capacity(256);
    append_form_text(
        &mut body,
        boundary,
        "model",
        &model_path.to_string_lossy(),
    );
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let (status, resp_body) = send_http_post(port, "/load", boundary, &body, Duration::from_secs(30))?;
    if !(200..300).contains(&status) {
        return Err(format!("CUDA model swap HTTP {status}: {resp_body}"));
    }
    Ok(())
}

fn post_inference(
    port: u16,
    wav_bytes: &[u8],
    lang: &str,
    translate: bool,
    prompt: &str,
) -> Result<String, String> {
    let boundary = "----AvaCudaBoundary9E2C41";
    let mut body = Vec::with_capacity(wav_bytes.len() + 1024);
    append_form_file(&mut body, boundary, "file", "audio.wav", "audio/wav", wav_bytes);
    append_form_text(&mut body, boundary, "response_format", "json");
    append_form_text(&mut body, boundary, "temperature", "0.0");
    append_form_text(&mut body, boundary, "language", lang);
    if translate {
        append_form_text(&mut body, boundary, "translate", "true");
    }
    if !prompt.is_empty() {
        append_form_text(&mut body, boundary, "prompt", prompt);
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let (status, resp_body) =
        send_http_post(port, "/inference", boundary, &body, Duration::from_secs(35))?;
    if !(200..300).contains(&status) {
        return Err(format!("CUDA inference HTTP {status}: {resp_body}"));
    }
    parse_whisper_json_text(&resp_body)
}

fn append_form_text(buf: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    buf.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        )
        .as_bytes(),
    );
}

fn append_form_file(
    buf: &mut Vec<u8>,
    boundary: &str,
    name: &str,
    filename: &str,
    mime: &str,
    data: &[u8],
) {
    buf.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    buf.extend_from_slice(data);
    buf.extend_from_slice(b"\r\n");
}

/// Sends a direct localhost HTTP/1.1 POST over raw TCP (`127.0.0.1`) so system
/// proxy settings never intercept loopback requests.
fn send_http_post(
    port: u16,
    path: &str,
    boundary: &str,
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, String), String> {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(500))
        .map_err(|e| format!("CUDA TCP connect failed: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let header = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Content-Type: multipart/form-data; boundary={boundary}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        body.len()
    );
    stream
        .write_all(header.as_bytes())
        .map_err(|e| format!("CUDA HTTP header write failed: {e}"))?;
    stream
        .write_all(body)
        .map_err(|e| format!("CUDA HTTP body write failed: {e}"))?;
    let _ = stream.flush();

    let mut raw = Vec::with_capacity(4096);
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("CUDA HTTP read failed: {e}"))?;

    parse_http_response(&raw)
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "Invalid HTTP response from CUDA worker".to_string())?;
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("Malformed HTTP status line: {head}"))?;

    let is_chunked = head
        .lines()
        .any(|l| l.to_ascii_lowercase().contains("transfer-encoding: chunked"));
    let body_bytes = &raw[sep + 4..];
    let decoded = if is_chunked {
        decode_chunked_body(body_bytes)?
    } else {
        body_bytes.to_vec()
    };
    Ok((status, String::from_utf8_lossy(&decoded).to_string()))
}

fn decode_chunked_body(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let Some(crlf) = data.windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_str = std::str::from_utf8(&data[..crlf])
            .map_err(|_| "Invalid chunk size UTF-8".to_string())?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|e| format!("Invalid chunk hex size '{size_str}': {e}"))?;
        data = &data[crlf + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size {
            out.extend_from_slice(data);
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size..];
        if data.starts_with(b"\r\n") {
            data = &data[2..];
        }
    }
    Ok(out)
}

pub fn encode_wav_16k_mono(samples: &[f32]) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut wav = Vec::with_capacity(44 + samples.len() * 2);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk size
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format = 1
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&16_000u32.to_le_bytes()); // 16 kHz
    wav.extend_from_slice(&32_000u32.to_le_bytes()); // byte rate = 16000 * 1 * 2
    wav.extend_from_slice(&2u16.to_le_bytes()); // block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * 32767.0).round() as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }
    wav
}

pub fn parse_whisper_json_text(json: &str) -> Result<String, String> {
    let bytes = json.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                let (key, next_i) = read_json_string(bytes, i)?;
                i = next_i;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b':' {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if key == "text" && i < bytes.len() && bytes[i] == b'"' {
                        let (val, _) = read_json_string(bytes, i)?;
                        return Ok(val.trim().to_string());
                    }
                }
            }
            _ => i += 1,
        }
    }
    Err(format!("Missing 'text' field in CUDA response: {json}"))
}

fn read_json_string(bytes: &[u8], start_quote: usize) -> Result<(String, usize), String> {
    let mut i = start_quote + 1;
    let mut out = String::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            return Ok((out, i + 1));
        }
        if b == b'\\' {
            i += 1;
            if i >= bytes.len() {
                return Err("Unterminated JSON escape".into());
            }
            match bytes[i] {
                b'"' => out.push('"'),
                b'\\' => out.push('\\'),
                b'/' => out.push('/'),
                b'b' => out.push('\u{0008}'),
                b'f' => out.push('\u{000C}'),
                b'n' => out.push('\n'),
                b'r' => out.push('\r'),
                b't' => out.push('\t'),
                b'u' => {
                    if i + 4 >= bytes.len() {
                        return Err("Truncated \\uXXXX escape".into());
                    }
                    let hex1 = std::str::from_utf8(&bytes[i + 1..i + 5])
                        .map_err(|_| "Invalid UTF-8 in \\u escape".to_string())?;
                    let u1 = u16::from_str_radix(hex1, 16)
                        .map_err(|_| format!("Invalid hex in \\u{hex1}"))?;
                    i += 4;
                    if (0xD800..=0xDBFF).contains(&u1)
                        && i + 6 < bytes.len()
                        && bytes[i + 1] == b'\\'
                        && bytes[i + 2] == b'u'
                    {
                        let hex2 = std::str::from_utf8(&bytes[i + 3..i + 7])
                            .map_err(|_| "Invalid surrogate escape".to_string())?;
                        let u2 = u16::from_str_radix(hex2, 16)
                            .map_err(|_| format!("Invalid surrogate hex {hex2}"))?;
                        if (0xDC00..=0xDFFF).contains(&u2) {
                            let cp = 0x10000 + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00));
                            if let Some(ch) = char::from_u32(cp) {
                                out.push(ch);
                                i += 6;
                                i += 1;
                                continue;
                            }
                        }
                    }
                    if let Some(ch) = char::from_u32(u1 as u32) {
                        out.push(ch);
                    }
                }
                other => out.push(other as char),
            }
            i += 1;
        } else {
            let s = std::str::from_utf8(&bytes[i..])
                .map_err(|e| format!("Invalid UTF-8 in JSON string: {e}"))?;
            let ch = s.chars().next().ok_or_else(|| "Unexpected EOF".to_string())?;
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    Err("Unterminated JSON string".into())
}

#[cfg(target_os = "windows")]
mod win_job {
    use std::ffi::c_void;

    #[repr(C)]
    struct JobObjectBasicLimitInformation {
        per_process_user_time_limit: i64,
        per_job_user_time_limit: i64,
        limit_flags: u32,
        minimum_working_set_size: usize,
        maximum_working_set_size: usize,
        active_process_limit: u32,
        affinity: usize,
        priority_class: u32,
        scheduling_class: u32,
    }

    #[repr(C)]
    struct IoCounters {
        read_operation_count: u64,
        write_operation_count: u64,
        other_operation_count: u64,
        read_transfer_count: u64,
        write_transfer_count: u64,
        other_transfer_count: u64,
    }

    #[repr(C)]
    struct JobObjectExtendedLimitInformation {
        basic_limit_information: JobObjectBasicLimitInformation,
        io_info: IoCounters,
        process_memory_limit: usize,
        job_memory_limit: usize,
        peak_process_memory_used: usize,
        peak_job_memory_used: usize,
    }

    const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: u32 = 9;
    const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateJobObjectW(lp_job_attributes: *const c_void, lp_name: *const u16) -> isize;
        fn SetInformationJobObject(
            h_job: isize,
            job_object_information_class: u32,
            lp_job_object_information: *const c_void,
            cb_job_object_information_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(h_job: isize, h_process: isize) -> i32;
        pub fn CloseHandle(h_object: isize) -> i32;
    }

    pub unsafe fn create_kill_on_close_job(process_handle: isize) -> usize {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job == 0 {
            return 0;
        }
        let mut info: JobObjectExtendedLimitInformation = std::mem::zeroed();
        info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job,
            JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
        );
        if ok == 0 || AssignProcessToJobObject(job, process_handle) == 0 {
            CloseHandle(job);
            return 0;
        }
        job as usize
    }
}

#[cfg(target_os = "windows")]
fn attach_kill_on_close_job(child: &Child) -> usize {
    unsafe { win_job::create_kill_on_close_job(child.as_raw_handle() as isize) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_whisper_json_with_unicode_and_escapes() {
        let raw = r#"{"text":" Hello \"AVA\" \u2014 తెలుగు \n"} "#;
        assert_eq!(
            parse_whisper_json_text(raw).unwrap(),
            "Hello \"AVA\" — తెలుగు"
        );
    }

    #[test]
    fn encodes_valid_16k_wav_header() {
        let wav = encode_wav_16k_mono(&[0.0, 0.5, -0.5, 1.0]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(wav.len(), 44 + 8);
    }

    #[test]
    fn parses_chunked_http_response() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n15\r\n{\"text\":\" It works!\"}\r\n0\r\n\r\n";
        let (code, body) = parse_http_response(raw).unwrap();
        assert_eq!(code, 200);
        assert_eq!(parse_whisper_json_text(&body).unwrap(), "It works!");
    }
}
