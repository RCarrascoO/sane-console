use crate::config::expand_tilde;
use crate::sanerec;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

const SNIPPET_MAIN: &str = include_str!("../../vesktop-bridge/sane-bridge-main.cjs");
const SNIPPET_PRELOAD: &str = include_str!("../../vesktop-bridge/sane-bridge-preload.cjs");
const SNIPPET_RENDERER: &str = include_str!("../../vesktop-bridge/sane-bridge-renderer.js");

const MARKER_MAIN: &str = "SANE_CONSOLE_BRIDGE_MAIN";
const MARKER_PRELOAD: &str = "SANE_CONSOLE_BRIDGE_PRELOAD";
const MARKER_RENDERER: &str = "SANE_CONSOLE_BRIDGE_RENDERER";
const BRIDGE_VERSION: &str = "2.2.1";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VesktopMember {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub speaking: bool,
    #[serde(default)]
    pub mute: bool,
    #[serde(default)]
    pub deaf: bool,
    #[serde(default = "default_member_vol")]
    pub volume: f64,
    #[serde(default)]
    pub is_self: bool,
}

fn default_member_vol() -> f64 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VesktopChannel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub guild_id: String,
    #[serde(default)]
    pub guild_name: String,
    #[serde(default)]
    pub member_count: u32,
    #[serde(default)]
    pub members: Vec<VesktopMember>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct VesktopGuild {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub acronym: String,
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub active_voice_count: u32,
    #[serde(default)]
    pub channels: Vec<VesktopChannel>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct VesktopState {
    pub running: bool,
    pub bridge_prepared: bool,
    pub bridge_active_in_config: bool,
    pub bridge_connected: bool,
    #[serde(default)]
    pub bridge_version: String,
    #[serde(default)]
    pub bridge_outdated: bool,
    pub in_voice: bool,
    pub channel_id: Option<String>,
    pub channel_name: String,
    pub guild_name: String,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub members: Vec<VesktopMember>,
    pub voice_channels: Vec<VesktopChannel>,
    #[serde(default)]
    pub guilds: Vec<VesktopGuild>,
}

fn socket_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"));
    dir.join("sane-vesktop.sock")
}

pub fn bridge_bundle_dir() -> PathBuf {
    expand_tilde("~/.local/share/sane-console/vencord")
}

fn stock_vencord_dir() -> PathBuf {
    expand_tilde("~/.config/vesktop/sessionData/vencordFiles")
}

fn vesktop_state_json_path() -> PathBuf {
    expand_tilde("~/.config/vesktop/state.json")
}

/// Inserta o reemplaza de forma idempotente un snippet delimitado por marcadores,
/// justo antes del último `//# sourceURL=` para no romper source maps.
pub fn inject_snippet(original: &str, marker: &str, snippet: &str) -> String {
    let start_tag = format!("/* {marker}_START */");
    let end_tag = format!("/* {marker}_END */");

    let cleaned = if let (Some(s), Some(e)) = (original.find(&start_tag), original.find(&end_tag)) {
        if e >= s {
            let mut after = e + end_tag.len();
            if original.as_bytes().get(after) == Some(&b'\r') {
                after += 1;
            }
            if original.as_bytes().get(after) == Some(&b'\n') {
                after += 1;
            }
            format!("{}{}", &original[..s], &original[after..])
        } else {
            original.to_string()
        }
    } else {
        original.to_string()
    };

    let block = format!("{start_tag}\n{snippet}\n{end_tag}\n");
    if let Some(idx) = cleaned.rfind("//# sourceURL=") {
        let mut out = String::with_capacity(cleaned.len() + block.len() + 2);
        out.push_str(&cleaned[..idx]);
        if !out.ends_with('\n') && !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&block);
        out.push_str(&cleaned[idx..]);
        out
    } else {
        let mut out = cleaned;
        if !out.ends_with('\n') && !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&block);
        out
    }
}

/// Copia los archivos de Vencord instalados en Vesktop hacia `~/.local/share/sane-console/vencord/`
/// e inyecta los tres hooks del puente sin tocar `~/.config/vesktop/`.
pub fn prepare_bridge_bundle() -> Result<PathBuf, String> {
    let src_dir = stock_vencord_dir();
    if !src_dir.is_dir() {
        return Err(format!(
            "No se encontró Vencord en {}. Abre Vesktop al menos una vez.",
            src_dir.display()
        ));
    }

    let dest_dir = bridge_bundle_dir();
    fs::create_dir_all(&dest_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", dest_dir.display()))?;

    for entry in fs::read_dir(&src_dir).map_err(|e| format!("Error leyendo Vencord: {e}"))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let src_path = entry.path();
        if !src_path.is_file() {
            continue;
        }
        let Some(name) = src_path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.contains(".bak") {
            continue;
        }
        let dest_path = dest_dir.join(name);
        fs::copy(&src_path, &dest_path)
            .map_err(|e| format!("Error copiando {name}: {e}"))?;
    }

    for (file_name, marker, snippet) in [
        ("vencordDesktopMain.js", MARKER_MAIN, SNIPPET_MAIN),
        ("vencordDesktopPreload.js", MARKER_PRELOAD, SNIPPET_PRELOAD),
        ("vencordDesktopRenderer.js", MARKER_RENDERER, SNIPPET_RENDERER),
    ] {
        let target = dest_dir.join(file_name);
        if !target.is_file() {
            return Err(format!("Falta {} en {}", file_name, src_dir.display()));
        }
        let original = fs::read_to_string(&target)
            .map_err(|e| format!("No se pudo leer {}: {e}", target.display()))?;
        let patched = inject_snippet(&original, marker, snippet);
        fs::write(&target, patched)
            .map_err(|e| format!("No se pudo escribir {}: {e}", target.display()))?;
    }

    let _ = fs::write(dest_dir.join(".sane-bridge-version"), BRIDGE_VERSION);
    Ok(dest_dir)
}

/// Si el usuario ya activó `vencordDir`, mantiene el bundle sincronizado con la versión embebida
/// sin tocar `~/.config/vesktop/state.json`.
pub fn sync_bridge_if_active() {
    if !is_bridge_active_in_config() {
        return;
    }
    let marker = bridge_bundle_dir().join(".sane-bridge-version");
    let current = fs::read_to_string(&marker).unwrap_or_default();
    if current.trim() == BRIDGE_VERSION {
        return;
    }
    if let Err(err) = prepare_bridge_bundle() {
        eprintln!("[vesktop] no se pudo actualizar bundle del puente: {err}");
    }
}

fn patch_state_json_vencord_dir(raw: &str, vencord_dir: Option<&str>) -> Result<String, String> {
    let mut val: Value = if raw.trim().is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_str(raw).map_err(|e| format!("state.json inválido: {e}"))?
    };
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "state.json no es un objeto JSON".to_string())?;
    match vencord_dir {
        Some(dir) => {
            obj.insert("vencordDir".to_string(), Value::String(dir.to_string()));
        }
        None => {
            obj.remove("vencordDir");
        }
    }
    serde_json::to_string_pretty(&val).map_err(|e| e.to_string())
}

fn write_state_json_atomic(path: &Path, vencord_dir: Option<&str>) -> Result<(), String> {
    let raw = if path.is_file() {
        fs::read_to_string(path).map_err(|e| format!("No se pudo leer state.json: {e}"))?
    } else {
        "{}".to_string()
    };

    if path.is_file() {
        let backup = PathBuf::from(format!("{}.bak-sane", path.display()));
        if !backup.exists() {
            let _ = fs::copy(path, &backup);
        }
    } else if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let updated = patch_state_json_vencord_dir(&raw, vencord_dir)?;
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    fs::write(&tmp, updated).map_err(|e| format!("No se pudo escribir state.json.tmp: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("No se pudo reemplazar state.json: {e}"))?;
    Ok(())
}

/// Activa `vencordDir` en `~/.config/vesktop/state.json` (solo bajo clic explícito del usuario).
/// Nunca mata ni reinicia Vesktop automáticamente.
pub fn activate_bridge_in_vesktop_config() -> Result<String, String> {
    let bundle = prepare_bridge_bundle()?;
    let path = vesktop_state_json_path();
    let dir_str = bundle.to_string_lossy().into_owned();
    write_state_json_atomic(&path, Some(&dir_str))?;
    Ok("Puente activado. Reinicia Vesktop una vez para conectarlo en tiempo real.".to_string())
}

/// Quita `vencordDir` de `~/.config/vesktop/state.json` para volver al Vencord stock.
pub fn deactivate_bridge_in_vesktop_config() -> Result<String, String> {
    let path = vesktop_state_json_path();
    write_state_json_atomic(&path, None)?;
    Ok("Puente desactivado. Reinicia Vesktop para volver al Vencord original.".to_string())
}

fn is_bridge_prepared() -> bool {
    let dir = bridge_bundle_dir();
    dir.join("vencordDesktopMain.js").is_file()
        && dir.join("vencordDesktopPreload.js").is_file()
        && dir.join("vencordDesktopRenderer.js").is_file()
}

fn is_bridge_active_in_config() -> bool {
    let path = vesktop_state_json_path();
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return false;
    };
    let expected = bridge_bundle_dir().to_string_lossy().into_owned();
    val.get("vencordDir")
        .and_then(Value::as_str)
        .map(|s| s == expected)
        .unwrap_or(false)
}

async fn is_vesktop_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "vesktop"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

fn send_socket_sync(payload: Value, timeout: Duration) -> Result<Value, String> {
    let path = socket_path();
    let mut stream =
        UnixStream::connect(&path).map_err(|e| format!("Puente Vesktop no conectado: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(800)));

    let line_out = format!("{}\n", payload);
    stream
        .write_all(line_out.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Error escribiendo socket Vesktop: {e}"))?;

    let mut line_in = String::new();
    let mut reader = BufReader::new(stream);
    let n = reader
        .read_line(&mut line_in)
        .map_err(|e| format!("Error leyendo socket Vesktop: {e}"))?;
    if n == 0 {
        return Err("Socket Vesktop cerró la conexión".to_string());
    }
    serde_json::from_str::<Value>(line_in.trim())
        .map_err(|e| format!("Respuesta JSON inválida de Vesktop: {e}"))
}

async fn send_socket(payload: Value, timeout: Duration) -> Result<Value, String> {
    tokio::task::spawn_blocking(move || send_socket_sync(payload, timeout))
        .await
        .map_err(|e| e.to_string())?
}

fn apply_bridge_state(base: &mut VesktopState, st: &Value) {
    base.bridge_connected = true;
    base.bridge_version = st
        .get("bridge_version")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    base.bridge_outdated = base.bridge_version != BRIDGE_VERSION;
    base.in_voice = st.get("in_voice").and_then(Value::as_bool).unwrap_or(false);
    base.channel_id = st
        .get("channel_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(String::from);
    base.channel_name = st
        .get("channel_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    base.guild_name = st
        .get("guild_name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    base.self_mute = st.get("self_mute").and_then(Value::as_bool).unwrap_or(false);
    base.self_deaf = st.get("self_deaf").and_then(Value::as_bool).unwrap_or(false);
    base.members = st
        .get("members")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    base.voice_channels = st
        .get("voice_channels")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
    base.guilds = st
        .get("guilds")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default();
}

pub async fn get_state() -> VesktopState {
    let mut state = VesktopState {
        running: false,
        bridge_prepared: is_bridge_prepared(),
        bridge_active_in_config: is_bridge_active_in_config(),
        ..VesktopState::default()
    };

    if let Ok(resp) = send_socket(serde_json::json!({ "action": "status" }), Duration::from_millis(350)).await {
        if resp.get("ok").and_then(Value::as_bool) == Some(true) {
            if let Some(st) = resp.get("state") {
                apply_bridge_state(&mut state, st);
                state.running = true;
                return state;
            }
        }
    }
    state.running = is_vesktop_running().await;
    state
}

fn fallback_shortcut_for(action: &str) -> Option<&'static str> {
    match action {
        "toggle_mute" => Some("toggleMute"),
        "toggle_deafen" => Some("toggleDeafen"),
        "disconnect" => Some("disconnectFromVoiceChannel"),
        _ => None,
    }
}

async fn focus_or_launch_vesktop(vesktop_bin: &str) -> Result<(), String> {
    if let Ok(raw) = Command::new("niri").args(["msg", "-j", "windows"]).output().await {
        if raw.status.success() {
            let text = String::from_utf8_lossy(&raw.stdout);
            if let Ok(Value::Array(wins)) = serde_json::from_str::<Value>(&text) {
                if let Some(id) = wins.iter().find_map(|w| {
                    let aid = w
                        .get("app_id")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if aid == "vesktop" || aid == "discord" {
                        w.get("id").and_then(Value::as_u64)
                    } else {
                        None
                    }
                }) {
                    let _ = Command::new("niri")
                        .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                        .status()
                        .await;
                    return Ok(());
                }
            }
        }
    }
    let exe = expand_tilde(vesktop_bin);
    std::process::Command::new("setsid")
        .arg("-f")
        .arg(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo lanzar Vesktop ({}): {e}", exe.display()))?;
    Ok(())
}

pub async fn run_action(
    vesktop_bin: &str,
    action: &str,
    channel_id: Option<&str>,
    user_id: Option<&str>,
    volume: Option<f64>,
) -> Result<VesktopState, String> {
    if action == "focus_vesktop" {
        let _ = send_socket(
            serde_json::json!({ "action": "focus_vesktop" }),
            Duration::from_millis(600),
        )
        .await;
        focus_or_launch_vesktop(vesktop_bin).await?;
        return Ok(get_state().await);
    }

    let mut payload = serde_json::json!({ "action": action });
    if let Some(cid) = channel_id {
        payload["channel_id"] = Value::String(cid.to_string());
    }
    if let Some(uid) = user_id {
        payload["user_id"] = Value::String(uid.to_string());
    }
    if let Some(vol) = volume {
        payload["volume"] = serde_json::json!(vol.clamp(0.0, 200.0));
    }

    if let Ok(resp) = send_socket(payload, Duration::from_millis(2400)).await {
        if resp.get("ok").and_then(Value::as_bool) == Some(true) {
            let mut st = get_state().await;
            if let Some(s) = resp.get("state") {
                apply_bridge_state(&mut st, s);
            }
            return Ok(st);
        }
        let err = resp
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Error en acción Vesktop");
        return Err(err.to_string());
    }

    // Fallback nativo de Vesktop (--run-shortcut) cuando el puente aún no está activo.
    if let Some(shortcut) = fallback_shortcut_for(action) {
        let exe = expand_tilde(vesktop_bin);
        let status = Command::new(&exe)
            .args(["--run-shortcut", shortcut])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await
            .map_err(|e| format!("Error ejecutando vesktop --run-shortcut {shortcut}: {e}"))?;
        if !status.success() {
            return Err(format!("Vesktop no pudo ejecutar {shortcut}"));
        }
        return Ok(get_state().await);
    }

    Err("Esta acción requiere activar el puente Vesktop en la pestaña Voz.".to_string())
}

pub async fn share_clip_to_vesktop(clip_path: &str, vesktop_bin: &str) -> Result<String, String> {
    let copied = sanerec::copy_clip_to_clipboard(clip_path).await?;
    let _ = run_action(vesktop_bin, "focus_vesktop", None, None, None).await;
    Ok(copied)
}

/// Reinicia Vesktop limpiamente (solo bajo acción explícita del usuario) para cargar el puente actualizado.
pub async fn restart_vesktop(vesktop_bin: &str) -> Result<String, String> {
    if is_bridge_active_in_config() {
        let _ = prepare_bridge_bundle();
    }
    let _ = Command::new("pkill")
        .args(["-TERM", "-x", "vesktop"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;

    for _ in 0..20 {
        if !is_vesktop_running().await {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    let exe = expand_tilde(vesktop_bin);
    std::process::Command::new("setsid")
        .arg("-f")
        .arg(&exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo relanzar Vesktop ({}): {e}", exe.display()))?;

    Ok("Vesktop reiniciado. Conectando puente actualizado…".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inject_snippet_is_idempotent_and_preserves_source_url() {
        let original = "console.log('hi');\n//# sourceURL=file:///Test\n//# sourceMappingURL=test.map\n";
        let once = inject_snippet(original, "TEST_MK", "console.log('bridge');");
        assert!(once.contains("/* TEST_MK_START */"));
        assert!(once.contains("console.log('bridge');"));
        assert!(once.find("/* TEST_MK_END */").unwrap() < once.find("//# sourceURL=").unwrap());

        let twice = inject_snippet(&once, "TEST_MK", "console.log('bridge-v2');");
        assert_eq!(twice.matches("/* TEST_MK_START */").count(), 1);
        assert!(twice.contains("console.log('bridge-v2');"));
        assert!(!twice.contains("console.log('bridge');"));
        assert!(twice.contains("//# sourceMappingURL=test.map"));
    }

    #[test]
    fn patches_and_removes_vencord_dir_in_state_json() {
        let dir = std::env::temp_dir().join(format!("sane-vesktop-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let state_path = dir.join("state.json");
        fs::write(&state_path, "{\n  \"firstLaunch\": false\n}\n").unwrap();

        write_state_json_atomic(&state_path, Some("/tmp/sane-vencord")).unwrap();
        let after_on: Value =
            serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
        assert_eq!(after_on["firstLaunch"], false);
        assert_eq!(after_on["vencordDir"], "/tmp/sane-vencord");
        assert!(dir.join("state.json.bak-sane").is_file());

        write_state_json_atomic(&state_path, None).unwrap();
        let after_off: Value =
            serde_json::from_str(&fs::read_to_string(&state_path).unwrap()).unwrap();
        assert!(after_off.get("vencordDir").is_none());
        assert_eq!(after_off["firstLaunch"], false);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn fallback_shortcuts_match_vesktop_cli() {
        assert_eq!(fallback_shortcut_for("toggle_mute"), Some("toggleMute"));
        assert_eq!(fallback_shortcut_for("toggle_deafen"), Some("toggleDeafen"));
        assert_eq!(
            fallback_shortcut_for("disconnect"),
            Some("disconnectFromVoiceChannel")
        );
        assert_eq!(fallback_shortcut_for("join_voice"), None);
    }

    #[test]
    fn parses_bridge_voice_snapshot() {
        let mut st = VesktopState::default();
        let json = serde_json::json!({
            "bridge_version": "2.2.1",
            "in_voice": true,
            "channel_id": "12345",
            "channel_name": "General",
            "guild_name": "Sane Squad",
            "self_mute": true,
            "self_deaf": false,
            "members": [
                {
                    "id": "u1",
                    "name": "sane",
                    "avatar_url": "https://cdn.discordapp.com/avatars/u1/abc.webp?size=64",
                    "speaking": true,
                    "mute": false,
                    "deaf": false,
                    "volume": 100,
                    "is_self": true
                }
            ],
            "voice_channels": [
                { "id": "12345", "name": "General", "guild_id": "g1", "guild_name": "Sane Squad", "member_count": 1, "members": [] }
            ],
            "guilds": [
                {
                    "id": "g1",
                    "name": "Sane Squad",
                    "acronym": "SS",
                    "icon_url": "https://cdn.discordapp.com/icons/g1/icon.webp?size=64",
                    "active_voice_count": 1,
                    "channels": [
                        { "id": "12345", "name": "General", "guild_id": "g1", "guild_name": "Sane Squad", "member_count": 1, "members": [] }
                    ]
                }
            ]
        });
        apply_bridge_state(&mut st, &json);
        assert!(st.bridge_connected);
        assert!(!st.bridge_outdated);
        assert_eq!(st.bridge_version, "2.2.1");
        assert!(st.in_voice);
        assert_eq!(st.channel_name, "General");
        assert_eq!(st.members.len(), 1);
        assert!(st.members[0].speaking);
        assert!(st.members[0].avatar_url.contains("cdn.discordapp.com"));
        assert_eq!(st.voice_channels.len(), 1);
        assert_eq!(st.guilds.len(), 1);
        assert_eq!(st.guilds[0].acronym, "SS");
        assert_eq!(st.guilds[0].active_voice_count, 1);
    }
}
