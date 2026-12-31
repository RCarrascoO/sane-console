use crate::config::expand_tilde;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::process::Command;

fn has_bin(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(name);
        if !candidate.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(&candidate)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            true
        }
    })
}

pub fn select_clipboard_tool(
    is_wayland: bool,
    has_wl_copy: bool,
    has_xclip: bool,
    has_xsel: bool,
) -> Option<&'static str> {
    if is_wayland && has_wl_copy {
        Some("wl-copy")
    } else if has_xclip {
        Some("xclip")
    } else if has_xsel {
        Some("xsel")
    } else {
        None
    }
}

async fn pipe_to_clipboard(data: &[u8], mime_uri_list: bool) -> Result<(), String> {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let tool = select_clipboard_tool(
        is_wayland,
        has_bin("wl-copy"),
        has_bin("xclip"),
        has_bin("xsel"),
    )
    .ok_or_else(|| {
        "Instala wl-copy (Wayland) o xclip/xsel (X11) para copiar al portapapeles".to_string()
    })?;

    let mut cmd = Command::new(tool);
    match tool {
        "wl-copy" => {
            if mime_uri_list {
                cmd.args(["--type", "text/uri-list"]);
            }
        }
        "xclip" => {
            if mime_uri_list {
                cmd.args(["-selection", "clipboard", "-t", "text/uri-list"]);
            } else {
                cmd.args(["-selection", "clipboard"]);
            }
        }
        _ => {
            cmd.args(["--clipboard", "--input"]);
        }
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo ejecutar {tool}: {e}"))?;

    if let Some(mut stdin) = child.stdin.take() {
        use tokio::io::AsyncWriteExt;
        stdin
            .write_all(data)
            .await
            .map_err(|e| format!("Error escribiendo portapapeles: {e}"))?;
        drop(stdin);
    }
    let status = child
        .wait()
        .await
        .map_err(|e| format!("{tool} falló: {e}"))?;
    if !status.success() {
        return Err(format!("{tool} devolvió error"));
    }
    Ok(())
}

pub async fn copy_text_to_clipboard(text: &str) -> Result<(), String> {
    pipe_to_clipboard(text.as_bytes(), false).await
}

fn default_discord_target_mb() -> u32 {
    20
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SaneRecStatus {
    pub available: bool,
    #[serde(default)]
    pub installed: bool,
    pub is_running: bool,
    pub is_recording: bool,
    pub duration_secs: u32,
    pub current_buffer_secs: u32,
    pub recording_elapsed_secs: u32,
    pub max_memory_mb: u32,
    pub ram_usage_mb: f64,
    pub active_profile: String,
    pub output_dir: String,
    #[serde(default)]
    pub capture_mic: bool,
    #[serde(default = "default_true")]
    pub capture_desktop: bool,
    #[serde(default = "default_discord_target_mb")]
    pub discord_target_mb: u32,
}

impl Default for SaneRecStatus {
    fn default() -> Self {
        Self {
            available: false,
            installed: false,
            is_running: false,
            is_recording: false,
            duration_secs: 30,
            current_buffer_secs: 0,
            recording_elapsed_secs: 0,
            max_memory_mb: 150,
            ram_usage_mb: 0.0,
            active_profile: String::new(),
            output_dir: String::new(),
            capture_mic: false,
            capture_desktop: true,
            discord_target_mb: default_discord_target_mb(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaneRecActionResult {
    pub ok: bool,
    pub message: String,
    pub path: Option<String>,
    #[serde(default)]
    pub saved_duration_sec: Option<f64>,
    pub status: SaneRecStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClipItem {
    pub filename: String,
    pub path: String,
    pub discord_path: Option<String>,
    pub thumb_path: Option<String>,
    pub size_bytes: u64,
    pub discord_size_bytes: Option<u64>,
    pub modified_unix: u64,
    pub duration_sec: Option<f64>,
    #[serde(default)]
    pub is_discord: bool,
    #[serde(default)]
    pub pair_path: Option<String>,
    #[serde(default)]
    pub pair_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct IpcResponse {
    status: String,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    data: Option<Value>,
}

static LAST_IPC_OUTPUT_DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn remember_ipc_output_dir(dir: &str) {
    let trimmed = dir.trim();
    if trimmed.is_empty() {
        return;
    }
    let cell = LAST_IPC_OUTPUT_DIR.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = cell.lock() {
        *guard = Some(PathBuf::from(trimmed));
    }
}

fn cached_ipc_output_dir() -> Option<PathBuf> {
    let cell = LAST_IPC_OUTPUT_DIR.get()?;
    let guard = cell.lock().ok()?;
    guard.clone()
}

fn socket_path_from(xdg_runtime: Option<PathBuf>, uid: Option<u32>) -> PathBuf {
    if let Some(dir) = xdg_runtime.filter(|d| !d.as_os_str().is_empty()) {
        return dir.join("sane-rec.sock");
    }
    if let Some(u) = uid {
        return PathBuf::from(format!("/run/user/{u}/sane-rec.sock"));
    }
    PathBuf::from("/tmp/sane-rec.sock")
}

fn socket_path() -> PathBuf {
    let xdg_runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    let uid = fs::metadata("/proc/self").ok().map(|m| m.uid());
    socket_path_from(xdg_runtime, uid)
}

fn require_ipc_output_dir() -> Result<PathBuf, String> {
    cached_ipc_output_dir()
        .ok_or_else(|| "sane-rec no está activo o no informó carpeta de clips".to_string())
}

async fn ensure_ipc_output_dir() -> Result<PathBuf, String> {
    if let Some(dir) = cached_ipc_output_dir() {
        return Ok(dir);
    }
    if let Ok(resp) = send_ipc("status".to_string(), Duration::from_millis(1200)).await {
        if resp.status == "ok" {
            if let Some(dir) = resp
                .data
                .as_ref()
                .and_then(|d| d.get("output_dir"))
                .and_then(Value::as_str)
            {
                remember_ipc_output_dir(dir);
            }
        }
    }
    require_ipc_output_dir()
}

fn send_ipc_sync(action: &str, timeout: Duration) -> Result<IpcResponse, String> {
    let path = socket_path();
    let mut stream =
        UnixStream::connect(&path).map_err(|e| format!("sane-rec no responde: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let payload = serde_json::json!({ "action": action }).to_string();
    stream
        .write_all(payload.as_bytes())
        .and_then(|_| stream.write_all(b"\n"))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Error enviando comando a sane-rec: {e}"))?;

    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    let n = reader
        .read_line(&mut line)
        .map_err(|e| format!("Error leyendo respuesta de sane-rec: {e}"))?;
    if n == 0 {
        return Err("sane-rec cerró la conexión sin respuesta".to_string());
    }
    serde_json::from_str::<IpcResponse>(line.trim())
        .map_err(|e| format!("Respuesta IPC inválida de sane-rec: {e}"))
}

async fn send_ipc(action: String, timeout: Duration) -> Result<IpcResponse, String> {
    tokio::task::spawn_blocking(move || send_ipc_sync(&action, timeout))
        .await
        .map_err(|e| format!("Error interno IPC sane-rec: {e}"))?
}

pub fn parse_status_json(data: &Value) -> SaneRecStatus {
    let output_dir = data
        .get("output_dir")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();

    SaneRecStatus {
        available: true,
        installed: true,
        is_running: data
            .get("is_running")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        is_recording: data
            .get("is_recording")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        duration_secs: data
            .get("duration_secs")
            .and_then(Value::as_u64)
            .unwrap_or(30) as u32,
        current_buffer_secs: data
            .get("current_buffer_secs")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        recording_elapsed_secs: data
            .get("recording_elapsed_secs")
            .and_then(Value::as_u64)
            .unwrap_or(0) as u32,
        max_memory_mb: data
            .get("max_memory_mb")
            .and_then(Value::as_u64)
            .unwrap_or(150) as u32,
        ram_usage_mb: data
            .get("ram_usage_mb")
            .and_then(Value::as_f64)
            .unwrap_or(0.0),
        active_profile: data
            .get("active_profile")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        output_dir,
        capture_mic: data
            .get("capture_mic")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        capture_desktop: data
            .get("capture_desktop")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        discord_target_mb: data
            .get("discord_target_mb")
            .and_then(Value::as_u64)
            .filter(|v| *v > 0)
            .unwrap_or(20) as u32,
    }
}

pub async fn get_status(bin: &str) -> SaneRecStatus {
    match send_ipc("status".to_string(), Duration::from_millis(1200)).await {
        Ok(resp) if resp.status == "ok" => {
            if let Some(ref data) = resp.data {
                let st = parse_status_json(data);
                if !st.output_dir.is_empty() && Path::new(&st.output_dir).is_dir() {
                    remember_ipc_output_dir(&st.output_dir);
                }
                st
            } else {
                SaneRecStatus {
                    available: true,
                    installed: true,
                    ..SaneRecStatus::default()
                }
            }
        }
        _ => SaneRecStatus {
            installed: resolve_bin_opt(bin).is_some(),
            ..SaneRecStatus::default()
        },
    }
}

fn resolve_bin_in(
    bin: &str,
    path_env: Option<&OsStr>,
    extra_candidates: &[PathBuf],
) -> Option<PathBuf> {
    let trimmed = bin.trim();
    if !trimmed.is_empty() && (trimmed.contains('/') || trimmed.starts_with('~')) {
        let expanded = expand_tilde(trimmed);
        if expanded.is_file() {
            return Some(expanded);
        }
    }

    let basename = if trimmed.is_empty() {
        "sane-rec"
    } else {
        Path::new(trimmed)
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("sane-rec")
    };

    if let Some(paths) = path_env {
        for dir in std::env::split_paths(paths) {
            if dir.as_os_str().is_empty() {
                continue;
            }
            let candidate = dir.join(basename);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for candidate in extra_candidates {
        if candidate.is_file() {
            return Some(candidate.clone());
        }
    }

    None
}

fn resolve_bin_opt(bin: &str) -> Option<PathBuf> {
    let path_env = std::env::var_os("PATH");
    let extra_candidates = [
        expand_tilde("~/.local/bin/sane-rec"),
        PathBuf::from("/usr/bin/sane-rec"),
        PathBuf::from("/usr/local/bin/sane-rec"),
        expand_tilde("~/.cargo/bin/sane-rec"),
    ];
    resolve_bin_in(bin, path_env.as_deref(), &extra_candidates)
}

/// Inicia `sane-rec --start-hidden` en bandeja (búfer apagado) si está instalado y aún no corre.
pub async fn ensure_background(bin: &str) {
    if send_ipc("status".to_string(), Duration::from_millis(600))
        .await
        .is_ok_and(|r| r.status == "ok")
    {
        return;
    }
    let Some(exe) = resolve_bin_opt(bin) else {
        return;
    };
    let _ = crate::spotifast::ensure_fallback_watcher().await;
    if let Err(e) = std::process::Command::new("setsid")
        .arg("-f")
        .arg(&exe)
        .arg("--start-hidden")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        eprintln!("[sanerec] no se pudo iniciar en bandeja ({}): {e}", exe.display());
        return;
    }
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if send_ipc("status".to_string(), Duration::from_millis(400))
            .await
            .is_ok_and(|r| r.status == "ok")
        {
            return;
        }
    }
}

async fn ensure_ready(bin: &str) -> Result<(), String> {
    if send_ipc("status".to_string(), Duration::from_millis(600))
        .await
        .is_ok_and(|r| r.status == "ok")
    {
        return Ok(());
    }
    if resolve_bin_opt(bin).is_none() {
        return Err("sane-rec no está instalado".to_string());
    }
    ensure_background(bin).await;
    if send_ipc("status".to_string(), Duration::from_millis(600))
        .await
        .is_ok_and(|r| r.status == "ok")
    {
        Ok(())
    } else {
        Err("sane-rec no respondió tras iniciarse en bandeja".to_string())
    }
}

pub async fn save_clip(bin: &str) -> Result<SaneRecActionResult, String> {
    ensure_ready(bin).await?;
    let current = get_status(bin).await;
    if !current.is_running {
        return Err("El búfer de clips está detenido. Actívalo primero.".to_string());
    }
    let resp = send_ipc("save".to_string(), Duration::from_secs(25)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let path = resp
        .data
        .as_ref()
        .and_then(|d| d.get("path"))
        .and_then(Value::as_str)
        .map(String::from);
    let saved_duration_sec = if ok {
        if let Some(ref p) = path {
            let pbuf = PathBuf::from(p);
            tokio::task::spawn_blocking(move || probe_duration(&pbuf))
                .await
                .ok()
                .flatten()
        } else {
            None
        }
    } else {
        None
    };
    let message = resp
        .message
        .unwrap_or_else(|| if ok { "Clip guardado" } else { "Error al guardar clip" }.to_string());
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path,
            saved_duration_sec,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn toggle_record(bin: &str) -> Result<SaneRecActionResult, String> {
    ensure_ready(bin).await?;
    let resp = send_ipc("record_toggle".to_string(), Duration::from_secs(8)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp
        .message
        .unwrap_or_else(|| if status.is_recording { "Grabación iniciada" } else { "Grabación detenida" }.to_string());
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn toggle_replay(bin: &str) -> Result<SaneRecActionResult, String> {
    ensure_ready(bin).await?;
    let resp = send_ipc("toggle_replay".to_string(), Duration::from_secs(8)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp
        .message
        .unwrap_or_else(|| if status.is_running { "Búfer de clips activo" } else { "Búfer de clips detenido" }.to_string());
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn set_duration(bin: &str, secs: u32) -> Result<SaneRecActionResult, String> {
    if !matches!(secs, 15 | 30 | 60 | 120) {
        return Err(format!("Duración no soportada: {secs}s (usa 15, 30, 60 o 120)"));
    }
    ensure_ready(bin).await?;
    let resp = send_ipc(format!("set_duration:{secs}"), Duration::from_secs(6)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp
        .message
        .unwrap_or_else(|| format!("Duración fijada a {secs}s"));
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn set_max_memory(bin: &str, mb: u32) -> Result<SaneRecActionResult, String> {
    let clamped = mb.clamp(100, 4096);
    ensure_ready(bin).await?;
    let resp = send_ipc(format!("set_max_memory:{clamped}"), Duration::from_secs(6)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp
        .message
        .unwrap_or_else(|| format!("Límite de RAM fijado a {clamped} MB"));
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn set_capture_desktop(
    bin: &str,
    enabled: bool,
) -> Result<SaneRecActionResult, String> {
    ensure_ready(bin).await?;
    let resp = send_ipc(format!("set_capture_desktop:{enabled}"), Duration::from_secs(6)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp.message.unwrap_or_else(|| {
        if enabled {
            "Captura de escritorio activada".to_string()
        } else {
            "Captura de escritorio desactivada".to_string()
        }
    });
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn set_capture_mic(
    bin: &str,
    enabled: bool,
) -> Result<SaneRecActionResult, String> {
    ensure_ready(bin).await?;
    let resp = send_ipc(format!("set_capture_mic:{enabled}"), Duration::from_secs(6)).await?;
    let status = get_status(bin).await;
    let ok = resp.status == "ok";
    let message = resp.message.unwrap_or_else(|| {
        if enabled {
            "Captura de micrófono activada".to_string()
        } else {
            "Captura de micrófono desactivada".to_string()
        }
    });
    if ok {
        Ok(SaneRecActionResult {
            ok,
            message,
            path: None,
            saved_duration_sec: None,
            status,
        })
    } else {
        Err(message)
    }
}

pub async fn open_app(bin: &str) -> Result<(), String> {
    if send_ipc("show".to_string(), Duration::from_millis(800))
        .await
        .is_ok_and(|r| r.status == "ok")
    {
        return Ok(());
    }
    let exe = resolve_bin_opt(bin)
        .ok_or_else(|| "sane-rec no está instalado o no se encontró en PATH".to_string())?;
    std::process::Command::new("setsid")
        .arg("-f")
        .arg(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir sane-rec ({}): {e}", exe.display()))?;
    Ok(())
}

// ── Caché de miniaturas y metadatos de clips ─────────────────────────────────

fn cache_dir() -> PathBuf {
    expand_tilde("~/.cache/sane-console")
}

fn thumbs_dir() -> PathBuf {
    cache_dir().join("clip-thumbs")
}

fn meta_cache_path() -> PathBuf {
    cache_dir().join("clip-meta.json")
}

fn sanitize_key(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn load_meta_cache() -> HashMap<String, f64> {
    let Ok(raw) = fs::read_to_string(meta_cache_path()) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_meta_cache(map: &HashMap<String, f64>) {
    let dir = cache_dir();
    let _ = fs::create_dir_all(&dir);
    let path = meta_cache_path();
    let tmp = dir.join("clip-meta.json.tmp");
    if let Ok(json) = serde_json::to_string(map) {
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

fn generate_thumb(mp4: &Path, stem: &str, mtime: u64) -> Option<String> {
    let dir = thumbs_dir();
    let _ = fs::create_dir_all(&dir);
    let out = dir.join(format!("{}_{}.jpg", sanitize_key(stem), mtime));
    if out.is_file() {
        return Some(out.to_string_lossy().into_owned());
    }
    let status = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-ss",
            "1",
            "-i",
        ])
        .arg(mp4)
        .args(["-frames:v", "1", "-vf", "scale=360:-1", "-q:v", "5"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if status.success() && out.is_file() {
        return Some(out.to_string_lossy().into_owned());
    }
    // Fallback al segundo 0 para clips muy cortos.
    let status0 = std::process::Command::new("ffmpeg")
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(mp4)
        .args(["-frames:v", "1", "-vf", "scale=360:-1", "-q:v", "5"])
        .arg(&out)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if status0.success() && out.is_file() {
        Some(out.to_string_lossy().into_owned())
    } else {
        None
    }
}

fn probe_duration(mp4: &Path) -> Option<f64> {
    let out = std::process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(mp4)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

fn parse_clips_response(data: &Value) -> (Option<String>, Vec<ClipItem>) {
    let output_dir = data
        .get("output_dir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let clips = data
        .get("clips")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| serde_json::from_value::<ClipItem>(v.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    (output_dir, clips)
}

pub async fn list_clips(limit: usize) -> Vec<ClipItem> {
    let clamped = limit.clamp(1, 160);
    let Ok(resp) = send_ipc(format!("list_clips:{clamped}"), Duration::from_secs(4)).await else {
        return Vec::new();
    };
    if resp.status != "ok" {
        return Vec::new();
    }
    let Some(ref data) = resp.data else {
        return Vec::new();
    };
    let (ipc_dir, mut items) = parse_clips_response(data);
    if let Some(dir) = ipc_dir {
        remember_ipc_output_dir(&dir);
    }

    tokio::task::spawn_blocking(move || {
        let mut meta_cache = load_meta_cache();
        let mut cache_dirty = false;

        for item in &mut items {
            let p = Path::new(&item.path);
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("clip");
            item.thumb_path = generate_thumb(p, stem, item.modified_unix);

            let key = format!("{}:{}:{}", item.filename, item.modified_unix, item.size_bytes);
            if let Some(&dur) = meta_cache.get(&key) {
                item.duration_sec = Some(dur);
            } else if let Some(dur) = probe_duration(p) {
                item.duration_sec = Some(dur);
                meta_cache.insert(key, dur);
                cache_dirty = true;
            }
        }

        if cache_dirty {
            save_meta_cache(&meta_cache);
        }

        items
    })
    .await
    .unwrap_or_default()
}

fn validate_clip_inside_dir(clip_path: &str, base_dir: &Path) -> Result<PathBuf, String> {
    let base_canon = fs::canonicalize(base_dir)
        .map_err(|e| format!("Carpeta de clips no disponible ({}): {e}", base_dir.display()))?;
    let target_canon = fs::canonicalize(clip_path)
        .map_err(|e| format!("Clip no encontrado ({clip_path}): {e}"))?;
    if !target_canon.starts_with(&base_canon) || !target_canon.is_file() {
        return Err("Ruta de clip fuera de la carpeta de sane-rec".to_string());
    }
    Ok(target_canon)
}

pub async fn delete_clip(path: &str) -> Result<(), String> {
    let base = ensure_ipc_output_dir().await?;
    let target = validate_clip_inside_dir(path, &base)?;
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .map(String::from)
        .unwrap_or_default();
    let modified_unix = fs::metadata(&target)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let resp = send_ipc(
        format!("delete_clip:{}", target.to_string_lossy()),
        Duration::from_secs(6),
    )
    .await?;
    if resp.status != "ok" {
        return Err(resp
            .message
            .unwrap_or_else(|| "sane-rec rechazó eliminar el clip".to_string()));
    }

    // Limpiar solo la miniatura propia en ~/.cache/sane-console/clip-thumbs/
    if !stem.is_empty() {
        let thumb = thumbs_dir().join(format!("{}_{}.jpg", sanitize_key(&stem), modified_unix));
        if thumb.is_file() {
            let _ = fs::remove_file(thumb);
        }
    }
    Ok(())
}

fn encode_file_uri(abs_path: &Path) -> String {
    let raw = abs_path.to_string_lossy();
    let mut out = String::from("file://");
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

pub async fn copy_clip_to_clipboard(path: &str) -> Result<String, String> {
    let base = ensure_ipc_output_dir().await?;
    let target = validate_clip_inside_dir(path, &base)?;
    let uri_list = format!("{}\r\n", encode_file_uri(&target));

    pipe_to_clipboard(uri_list.as_bytes(), true).await?;
    Ok(target.to_string_lossy().into_owned())
}

// ── HTTP/1.1 Range Streamer local para clips MP4 (moov al final) ─────────────

struct ClipStreamServer {
    port: u16,
    token: String,
}

static STREAM_SERVER: OnceLock<Result<ClipStreamServer, String>> = OnceLock::new();

fn generate_stream_token() -> String {
    let mut seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
        ^ (std::process::id() as u128).rotate_left(37);
    if let Ok(mut f) = File::open("/dev/urandom") {
        let mut buf = [0u8; 16];
        if f.read_exact(&mut buf).is_ok() {
            return buf.iter().map(|b| format!("{b:02x}")).collect();
        }
    }
    seed ^= seed.rotate_right(19).wrapping_mul(0x9e3779b97f4a7c15);
    format!("{seed:032x}")
}

fn percent_encode_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query_param(query: &str, key: &str) -> Option<String> {
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

/// Parsea cabecera `Range: bytes=...` devolviendo `(start, end_inclusive)` acotado a `total`.
pub fn parse_range_header(header: &str, total: u64) -> Option<(u64, u64)> {
    if total == 0 {
        return None;
    }
    let spec = header.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (start_s, end_s) = first.split_once('-')?;
    if start_s.is_empty() {
        // Sufijo: bytes=-N
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total.saturating_sub(suffix);
        return Some((start, total - 1));
    }
    let start: u64 = start_s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end = if end_s.is_empty() {
        total - 1
    } else {
        let parsed: u64 = end_s.parse().ok()?;
        if parsed < start {
            return None;
        }
        parsed.min(total - 1)
    };
    Some((start, end))
}

fn send_http_error(stream: &mut TcpStream, code: u16, reason: &str) {
    let body = reason.as_bytes();
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn handle_stream_client(mut stream: TcpStream, expected_token: &str, fixed_dir: Option<&Path>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(4)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let mut reader = match stream.try_clone() {
        Ok(cloned) => BufReader::new(cloned),
        Err(_) => return,
    };

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    if method != "GET" && method != "HEAD" && method != "OPTIONS" {
        send_http_error(&mut stream, 405, "Method Not Allowed");
        return;
    }

    let mut range_header: Option<String> = None;
    let mut header_line = String::new();
    for _ in 0..64 {
        header_line.clear();
        if reader.read_line(&mut header_line).unwrap_or(0) == 0 {
            break;
        }
        let trimmed = header_line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range_header = Some(val.trim().to_string());
            }
        }
    }

    if method == "OPTIONS" {
        let resp = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, HEAD, OPTIONS\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(resp.as_bytes());
        let _ = stream.flush();
        return;
    }

    let (route, query) = target.split_once('?').unwrap_or((target, ""));
    if route != "/clip" {
        send_http_error(&mut stream, 404, "Not Found");
        return;
    }
    let token = parse_query_param(query, "token").unwrap_or_default();
    if token != expected_token {
        send_http_error(&mut stream, 403, "Forbidden");
        return;
    }
    let Some(filename) = parse_query_param(query, "file").filter(|s| !s.is_empty()) else {
        send_http_error(&mut stream, 400, "Bad Request");
        return;
    };
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        send_http_error(&mut stream, 400, "Invalid filename");
        return;
    }

    let base_dir_buf = match fixed_dir {
        Some(dir) => dir.to_path_buf(),
        None => match require_ipc_output_dir() {
            Ok(d) => d,
            Err(_) => {
                send_http_error(&mut stream, 503, "sane-rec unavailable");
                return;
            }
        },
    };
    let candidate = base_dir_buf.join(&filename);
    let Ok(safe_path) = validate_clip_inside_dir(&candidate.to_string_lossy(), &base_dir_buf)
    else {
        send_http_error(&mut stream, 404, "Clip Not Found");
        return;
    };
    let Ok(mut file) = File::open(&safe_path) else {
        send_http_error(&mut stream, 404, "Open Failed");
        return;
    };
    let Ok(meta) = file.metadata() else {
        send_http_error(&mut stream, 500, "Stat Failed");
        return;
    };
    let total = meta.len();

    let (status_line, start, end, extra_range_hdr) = if let Some(ref rh) = range_header {
        match parse_range_header(rh, total) {
            Some((s, e)) => (
                "HTTP/1.1 206 Partial Content",
                s,
                e,
                format!("Content-Range: bytes {s}-{e}/{total}\r\n"),
            ),
            None => {
                let resp = format!(
                    "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{total}\r\nAccept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
                return;
            }
        }
    } else if total == 0 {
        ("HTTP/1.1 200 OK", 0, 0, String::new())
    } else {
        ("HTTP/1.1 200 OK", 0, total - 1, String::new())
    };

    let content_len = if total == 0 { 0 } else { end - start + 1 };
    let head = format!(
        "{status_line}\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\nContent-Length: {content_len}\r\n{extra_range_hdr}Access-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    );
    if stream.write_all(head.as_bytes()).is_err() {
        return;
    }
    if method == "HEAD" || content_len == 0 {
        let _ = stream.flush();
        return;
    }

    if file.seek(SeekFrom::Start(start)).is_err() {
        return;
    }
    let mut remaining = content_len;
    let mut buf = [0u8; 65536];
    while remaining > 0 {
        let to_read = remaining.min(buf.len() as u64) as usize;
        match file.read(&mut buf[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                if stream.write_all(&buf[..n]).is_err() {
                    break;
                }
                remaining -= n as u64;
            }
            Err(_) => break,
        }
    }
    let _ = stream.flush();
}

fn spawn_stream_server_for_dir(fixed_dir: Option<PathBuf>) -> Result<ClipStreamServer, String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("No se pudo iniciar servidor local de clips: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("No se pudo leer puerto local de clips: {e}"))?
        .port();
    let token = generate_stream_token();
    let token_thread = token.clone();

    std::thread::Builder::new()
        .name("sanerec-clip-stream".to_string())
        .spawn(move || {
            for incoming in listener.incoming().flatten() {
                let tok = token_thread.clone();
                let dir = fixed_dir.clone();
                std::thread::spawn(move || {
                    handle_stream_client(incoming, &tok, dir.as_deref());
                });
            }
        })
        .map_err(|e| format!("No se pudo crear hilo servidor de clips: {e}"))?;

    Ok(ClipStreamServer { port, token })
}

pub fn clip_stream_url(path: &str) -> Result<String, String> {
    let base_dir = require_ipc_output_dir()?;
    let safe_path = validate_clip_inside_dir(path, &base_dir)?;
    let filename = safe_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Nombre de clip inválido".to_string())?;
    let server = STREAM_SERVER
        .get_or_init(|| spawn_stream_server_for_dir(None))
        .as_ref()
        .map_err(Clone::clone)?;
    Ok(format!(
        "http://127.0.0.1:{}/clip?token={}&file={}",
        server.port,
        server.token,
        percent_encode_component(filename)
    ))
}

pub async fn open_clip_external(path: &str) -> Result<(), String> {
    let base_dir = ensure_ipc_output_dir().await?;
    let safe_path = validate_clip_inside_dir(path, &base_dir)?;
    let spawned = std::process::Command::new("setsid")
        .args(["-f", "mpv", "--fullscreen"])
        .arg(&safe_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    if spawned.is_ok() {
        return Ok(());
    }
    std::process::Command::new("setsid")
        .args(["-f", "xdg-open"])
        .arg(&safe_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir clip externamente: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_sanerec_status_json() {
        let data = serde_json::json!({
            "active_profile": "amd-vaapi",
            "capture_mic": true,
            "current_buffer_secs": 18,
            "discord_target_mb": 25,
            "duration_secs": 30,
            "is_recording": true,
            "is_running": true,
            "max_memory_mb": 150,
            "output_dir": "/mnt/Files/Videos/Replays",
            "ram_usage_mb": 42.5,
            "recording_elapsed_secs": 12
        });
        let st = parse_status_json(&data);
        assert!(st.available);
        assert!(st.installed);
        assert!(st.is_running);
        assert!(st.is_recording);
        assert!(st.capture_mic);
        assert_eq!(st.discord_target_mb, 25);
        assert_eq!(st.duration_secs, 30);
        assert_eq!(st.current_buffer_secs, 18);
        assert_eq!(st.recording_elapsed_secs, 12);
        assert_eq!(st.max_memory_mb, 150);
        assert!((st.ram_usage_mb - 42.5).abs() < f64::EPSILON);
        assert_eq!(st.active_profile, "amd-vaapi");
        assert_eq!(st.output_dir, "/mnt/Files/Videos/Replays");
    }

    #[test]
    fn parse_status_json_capture_toggles() {
        let defaults = serde_json::json!({ "capture_mic": true });
        let st = parse_status_json(&defaults);
        assert!(st.capture_desktop);
        assert!(st.capture_mic);

        let explicit = serde_json::json!({
            "capture_desktop": false,
            "capture_mic": false
        });
        let st = parse_status_json(&explicit);
        assert!(!st.capture_desktop);
        assert!(!st.capture_mic);
        assert!(SaneRecStatus::default().capture_desktop);
        assert!(!SaneRecStatus::default().capture_mic);
    }

    #[test]
    fn parses_ipc_list_clips_response() {
        let data = serde_json::json!({
            "output_dir": "/tmp/replays",
            "clips": [
                {
                    "filename": "Replay_1.mp4",
                    "path": "/tmp/replays/Replay_1.mp4",
                    "discord_path": "/tmp/replays/Replay_1_discord.mp4",
                    "size_bytes": 156000000,
                    "discord_size_bytes": 16400000,
                    "modified_unix": 100,
                    "is_discord": false,
                    "pair_path": "/tmp/replays/Replay_1_discord.mp4",
                    "pair_size_bytes": 16400000
                }
            ]
        });
        let (dir, clips) = parse_clips_response(&data);
        assert_eq!(dir.as_deref(), Some("/tmp/replays"));
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].filename, "Replay_1.mp4");
        assert!(!clips[0].is_discord);
        assert_eq!(clips[0].pair_size_bytes, Some(16_400_000));
    }

    #[test]
    fn rejects_path_traversal_on_delete_validation() {
        let dir = std::env::temp_dir().join(format!("sane-rec-test-{}", std::process::id()));
        let outside = std::env::temp_dir().join(format!("sane-rec-outside-{}.mp4", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let inside = dir.join("ok.mp4");
        let _ = fs::write(&inside, b"ok");
        let _ = fs::write(&outside, b"nope");

        assert!(validate_clip_inside_dir(&inside.to_string_lossy(), &dir).is_ok());
        assert!(validate_clip_inside_dir(&outside.to_string_lossy(), &dir).is_err());

        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn selects_clipboard_tool() {
        // Wayland con wl-copy gana.
        assert_eq!(select_clipboard_tool(true, true, true, true), Some("wl-copy"));
        assert_eq!(select_clipboard_tool(true, true, false, false), Some("wl-copy"));
        // Wayland sin wl-copy cae a xclip/xsel.
        assert_eq!(select_clipboard_tool(true, false, true, true), Some("xclip"));
        assert_eq!(select_clipboard_tool(true, false, false, true), Some("xsel"));
        // X11 con xclip/xsel (wl-copy ignorado fuera de Wayland).
        assert_eq!(select_clipboard_tool(false, true, true, false), Some("xclip"));
        assert_eq!(select_clipboard_tool(false, false, false, true), Some("xsel"));
        assert_eq!(select_clipboard_tool(false, true, false, false), None);
        // Sin herramientas.
        assert_eq!(select_clipboard_tool(true, false, false, false), None);
        assert_eq!(select_clipboard_tool(false, false, false, false), None);
    }

    #[test]
    fn encodes_spaces_in_file_uri() {
        assert_eq!(
            encode_file_uri(Path::new("/mnt/Files/My Clips/clip 1.mp4")),
            "file:///mnt/Files/My%20Clips/clip%201.mp4"
        );
    }

    #[test]
    fn parses_http_range_headers() {
        assert_eq!(parse_range_header("bytes=0-1023", 5000), Some((0, 1023)));
        assert_eq!(parse_range_header("bytes=500-", 5000), Some((500, 4999)));
        assert_eq!(parse_range_header("bytes=-200", 5000), Some((4800, 4999)));
        assert_eq!(parse_range_header("bytes=4900-9999", 5000), Some((4900, 4999)));
        assert_eq!(parse_range_header("bytes=5000-", 5000), None);
        assert_eq!(parse_range_header("bytes=300-200", 5000), None);
        assert_eq!(parse_range_header("bytes=-0", 5000), None);
        assert_eq!(parse_range_header("items=0-10", 5000), None);
    }

    #[test]
    fn stream_server_serves_206_tail_range_over_loopback() {
        let dir = std::env::temp_dir().join(format!("sane-stream-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let clip = dir.join("sample.mp4");
        let payload: Vec<u8> = (0u8..=255).cycle().take(4096).collect();
        fs::write(&clip, &payload).unwrap();

        let srv = spawn_stream_server_for_dir(Some(dir.clone())).unwrap();
        let mut client = TcpStream::connect(("127.0.0.1", srv.port)).unwrap();
        let req = format!(
            "GET /clip?token={}&file=sample.mp4 HTTP/1.1\r\nHost: 127.0.0.1\r\nRange: bytes=4000-4095\r\n\r\n",
            srv.token
        );
        client.write_all(req.as_bytes()).unwrap();
        let mut resp = Vec::new();
        client.read_to_end(&mut resp).unwrap();

        let split = resp.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let headers = String::from_utf8_lossy(&resp[..split]);
        let body = &resp[split + 4..];

        assert!(headers.starts_with("HTTP/1.1 206 Partial Content"), "{headers}");
        assert!(headers.contains("Content-Range: bytes 4000-4095/4096"), "{headers}");
        assert!(headers.contains("Content-Length: 96"), "{headers}");
        assert_eq!(body, &payload[4000..4096]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_bin_from_explicit_path_path_env_and_fallbacks() {
        let base = std::env::temp_dir().join(format!("sane-rec-bin-test-{}", std::process::id()));
        let explicit_dir = base.join("explicit");
        let path_dir = base.join("path_bin");
        let fallback_dir = base.join("fallback_bin");
        let _ = fs::create_dir_all(&explicit_dir);
        let _ = fs::create_dir_all(&path_dir);
        let _ = fs::create_dir_all(&fallback_dir);

        let explicit_exe = explicit_dir.join("sane-rec");
        let path_exe = path_dir.join("sane-rec");
        let fallback_exe = fallback_dir.join("sane-rec");
        fs::write(&explicit_exe, b"bin").unwrap();
        fs::write(&path_exe, b"bin").unwrap();
        fs::write(&fallback_exe, b"bin").unwrap();

        // 1. Ruta explícita existente gana
        let found_explicit = resolve_bin_in(
            &explicit_exe.to_string_lossy(),
            Some(path_dir.as_os_str()),
            std::slice::from_ref(&fallback_exe),
        );
        assert_eq!(found_explicit, Some(explicit_exe.clone()));

        // 2. Ruta configurada movida/inexistente cae a PATH
        let missing = base.join("moved/sane-rec");
        let found_path = resolve_bin_in(
            &missing.to_string_lossy(),
            Some(path_dir.as_os_str()),
            std::slice::from_ref(&fallback_exe),
        );
        assert_eq!(found_path, Some(path_exe));

        // 3. Sin coincidencia en PATH cae a candidatos estándar
        let found_fallback = resolve_bin_in(
            "sane-rec",
            Some(OsStr::new("")),
            std::slice::from_ref(&fallback_exe),
        );
        assert_eq!(found_fallback, Some(fallback_exe));

        // 4. Ausente en todos lados devuelve None
        let not_found = resolve_bin_in(
            "sane-rec",
            Some(OsStr::new("")),
            &[base.join("nope/sane-rec")],
        );
        assert_eq!(not_found, None);

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn socket_path_matches_sanerec_contract() {
        assert_eq!(
            socket_path_from(Some(PathBuf::from("/run/user/1000")), Some(1000)),
            PathBuf::from("/run/user/1000/sane-rec.sock")
        );
        assert_eq!(
            socket_path_from(Some(PathBuf::new()), Some(1001)),
            PathBuf::from("/run/user/1001/sane-rec.sock")
        );
        assert_eq!(
            socket_path_from(None, None),
            PathBuf::from("/tmp/sane-rec.sock")
        );
    }

    #[test]
    fn parse_status_json_ignores_unknown_future_fields() {
        let data = serde_json::json!({
            "active_profile": "amd-vaapi",
            "current_buffer_secs": 30,
            "duration_secs": 30,
            "is_recording": false,
            "is_running": true,
            "max_memory_mb": 340,
            "output_dir": "/tmp/replays",
            "ram_usage_mb": 120.5,
            "recording_elapsed_secs": 0,
            "future_v2_field": { "nested": true },
            "encoder_backend": "vaapi-v2"
        });
        let st = parse_status_json(&data);
        assert!(st.available);
        assert!(st.is_running);
        assert_eq!(st.duration_secs, 30);
        assert_eq!(st.max_memory_mb, 340);
        assert_eq!(st.output_dir, "/tmp/replays");
    }
}
