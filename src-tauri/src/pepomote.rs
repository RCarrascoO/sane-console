use crate::config::expand_tilde;
use crate::types::{PepoMotePlayer, PepoMoteStatus};
use qrcode::{Color, QrCode};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub const OFFICIAL_APK_URL: &str =
    "https://github.com/PepoTechYT/PepoMote/releases/latest/download/PepoMote.apk";
pub const OFFICIAL_RELEASES_URL: &str = "https://github.com/PepoTechYT/PepoMote/releases/latest";

static PEPOMOTE_RUMBLE_ONLY: AtomicBool = AtomicBool::new(false);

pub fn is_rumble_only_mode() -> bool {
    PEPOMOTE_RUMBLE_ONLY.load(Ordering::Relaxed)
}

pub fn set_rumble_only_mode(v: bool) {
    PEPOMOTE_RUMBLE_ONLY.store(v, Ordering::Relaxed);
}

pub fn qr_svg(data: &str) -> Result<String, String> {
    let code = QrCode::new(data.as_bytes()).map_err(|e| format!("QR inválido: {e}"))?;
    let width = code.width();
    let size = width + 4;
    let colors = code.to_colors();
    let mut path = String::new();
    for y in 0..width {
        for x in 0..width {
            if colors[y * width + x] == Color::Dark {
                path.push_str(&format!("M{},{}h1v1h-1z", x + 2, y + 2));
            }
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {size} {size}\" shape-rendering=\"crispEdges\"><rect width=\"{size}\" height=\"{size}\" fill=\"#fff\"/><path fill=\"#000\" d=\"{path}\"/></svg>"
    ))
}

pub fn socket_path() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) {
        if !dir.as_os_str().is_empty() {
            return dir.join("pepomote.sock");
        }
    }
    let uid = fs::metadata("/proc/self").ok().map(|m| m.uid());
    match uid {
        Some(u) => PathBuf::from(format!("/tmp/pepomote-{u}.sock")),
        None => PathBuf::from("/tmp/pepomote.sock"),
    }
}

pub fn resolve_bin_opt(configured: &str) -> Option<PathBuf> {
    let trimmed = configured.trim();
    if !trimmed.is_empty() {
        let expanded = expand_tilde(trimmed);
        if expanded.is_file() {
            return Some(expanded);
        }
    }

    let local_bin = expand_tilde("~/.local/bin/PepoMote");
    if local_bin.is_file() {
        return Some(local_bin);
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for name in ["PepoMote", "pepomote"] {
            for dir in std::env::split_paths(&path_var) {
                if dir.as_os_str().is_empty() {
                    continue;
                }
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }

    let apps_dir = expand_tilde("~/Applications");
    if let Ok(entries) = fs::read_dir(&apps_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.contains("pepomote") && name.ends_with(".appimage") && path.is_file() {
                return Some(path);
            }
        }
    }

    None
}

fn send_ipc_sync(cmd: &str, timeout: Duration) -> Result<Value, String> {
    let path = socket_path();
    let mut stream =
        UnixStream::connect(&path).map_err(|e| format!("PepoMote no responde: {e}"))?;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(1200)));

    let mut payload = cmd.to_string();
    payload.push('\n');
    stream
        .write_all(payload.as_bytes())
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Error enviando comando a PepoMote: {e}"))?;

    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    let n = reader
        .read_line(&mut line)
        .map_err(|e| format!("Error leyendo respuesta de PepoMote: {e}"))?;
    if n == 0 {
        return Err("PepoMote cerró la conexión sin respuesta".to_string());
    }
    serde_json::from_str::<Value>(line.trim())
        .map_err(|e| format!("Respuesta IPC inválida de PepoMote: {e}"))
}

async fn send_ipc(cmd: &str, timeout: Duration) -> Result<Value, String> {
    let owned = cmd.to_string();
    tokio::task::spawn_blocking(move || send_ipc_sync(&owned, timeout))
        .await
        .map_err(|e| format!("Error interno IPC PepoMote: {e}"))?
}

fn status_is_ok(v: &Value) -> bool {
    v.get("status").and_then(Value::as_str) == Some("ok")
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

pub fn parse_status_value(v: &Value, installed: bool) -> PepoMoteStatus {
    let pair_url = str_field(v, "pair_url");
    let pair_qr_svg = if pair_url.is_empty() {
        String::new()
    } else {
        qr_svg(&pair_url).unwrap_or_default()
    };
    let players = v
        .get("players")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| serde_json::from_value::<PepoMotePlayer>(p.clone()).ok())
                .collect()
        })
        .unwrap_or_default();

    PepoMoteStatus {
        installed,
        running: true,
        ipc_supported: true,
        version: str_field(v, "version"),
        mode: str_field(v, "mode"),
        host: str_field(v, "host"),
        port: v.get("port").and_then(Value::as_u64).unwrap_or(0) as u16,
        pair_url,
        pair_qr_svg,
        pair_code: str_field(v, "pair_code"),
        pair_code_ttl_secs: v
            .get("pair_code_ttl_secs")
            .and_then(Value::as_u64)
            .unwrap_or(0),
        apk_url: OFFICIAL_APK_URL.to_string(),
        apk_qr_svg: qr_svg(OFFICIAL_APK_URL).unwrap_or_default(),
        releases_url: OFFICIAL_RELEASES_URL.to_string(),
        uinput_denied: v
            .get("uinput_denied")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        uinput_missing: v
            .get("uinput_missing")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        players,
        error: None,
    }
}

pub fn quick_status_sync() -> (String, Vec<PepoMotePlayer>) {
    if !socket_path().exists() {
        return (String::new(), Vec::new());
    }
    let Ok(v) = send_ipc_sync("status", Duration::from_millis(180)) else {
        return (String::new(), Vec::new());
    };
    if !status_is_ok(&v) {
        return (String::new(), Vec::new());
    }
    let mode = str_field(&v, "mode");
    set_rumble_only_mode(!mode.eq_ignore_ascii_case("gamepad"));
    let players = v
        .get("players")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|p| serde_json::from_value::<PepoMotePlayer>(p.clone()).ok())
                .collect()
        })
        .unwrap_or_default();
    (mode, players)
}

pub fn format_player_role_es(
    player: &PepoMotePlayer,
    mode: &str,
    all_players: &[PepoMotePlayer],
) -> (String, String) {
    let mut wiimotes: Vec<&PepoMotePlayer> =
        all_players.iter().filter(|p| p.role != "nunchuk").collect();
    wiimotes.sort_by_key(|p| p.slot);

    let mut nunchuks: Vec<&PepoMotePlayer> =
        all_players.iter().filter(|p| p.role == "nunchuk").collect();
    nunchuks.sort_by(|a, b| b.slot.cmp(&a.slot));

    if mode.eq_ignore_ascii_case("gamepad") {
        if player.role == "nunchuk" {
            return ("NC".to_string(), "Nunchuk (solo Wii)".to_string());
        }
        let i = wiimotes
            .iter()
            .position(|p| p.slot == player.slot)
            .unwrap_or(0);
        return (format!("M{}", i + 1), "Mando universal".to_string());
    }

    if player.role == "nunchuk" {
        let k = nunchuks
            .iter()
            .position(|p| p.slot == player.slot)
            .unwrap_or(usize::MAX);
        if k < wiimotes.len() {
            return (format!("NC{}", k + 1), format!("Nunchuk de J{}", k + 1));
        }
        return ("NC".to_string(), "Nunchuk (esperando Wiimote)".to_string());
    }

    let i = wiimotes
        .iter()
        .position(|p| p.slot == player.slot)
        .unwrap_or(0);
    if player.own_nunchuk {
        (format!("J{}", i + 1), "Wiimote + Nunchuk".to_string())
    } else if i < nunchuks.len() {
        (
            format!("J{}", i + 1),
            "Wiimote (con Nunchuk móvil)".to_string(),
        )
    } else {
        (format!("J{}", i + 1), "Wiimote".to_string())
    }
}

fn offline_status(installed: bool) -> PepoMoteStatus {
    PepoMoteStatus {
        installed,
        running: false,
        ipc_supported: !installed,
        version: String::new(),
        mode: String::new(),
        host: String::new(),
        port: 0,
        pair_url: String::new(),
        pair_qr_svg: String::new(),
        pair_code: String::new(),
        pair_code_ttl_secs: 0,
        apk_url: OFFICIAL_APK_URL.to_string(),
        apk_qr_svg: qr_svg(OFFICIAL_APK_URL).unwrap_or_default(),
        releases_url: OFFICIAL_RELEASES_URL.to_string(),
        uinput_denied: false,
        uinput_missing: false,
        players: Vec::new(),
        error: None,
    }
}

pub async fn ensure_running(bin: &str) -> Result<(), String> {
    if send_ipc("status", Duration::from_millis(500))
        .await
        .is_ok_and(|v| status_is_ok(&v))
    {
        return Ok(());
    }

    let exe = resolve_bin_opt(bin)
        .ok_or_else(|| "PepoMote no está instalado o no se encontró en PATH".to_string())?;
    std::process::Command::new("setsid")
        .arg("-f")
        .arg(&exe)
        .args(["--headless", "--default-mode", "gamepad", "--no-auto-mode"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo iniciar PepoMote ({}): {e}", exe.display()))?;

    for _ in 0..25 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        if send_ipc("status", Duration::from_millis(500))
            .await
            .is_ok_and(|v| status_is_ok(&v))
        {
            return Ok(());
        }
    }
    Err("PepoMote no respondió tras iniciarse en modo headless".to_string())
}

pub async fn get_status(bin: &str) -> PepoMoteStatus {
    if let Ok(v) = send_ipc("status", Duration::from_millis(800)).await {
        if status_is_ok(&v) {
            let mode = str_field(&v, "mode");
            set_rumble_only_mode(!mode.eq_ignore_ascii_case("gamepad"));
            return parse_status_value(&v, true);
        }
    }
    let installed = resolve_bin_opt(bin).is_some();
    offline_status(installed)
}

pub async fn set_mode(bin: &str, mode: &str) -> Result<PepoMoteStatus, String> {
    match mode {
        "pointer" | "dolphin" | "cemu" | "switch" | "retroarch" | "gamepad" => {}
        _ => return Err(format!("Modo PepoMote no soportado: {mode}")),
    }
    ensure_running(bin).await?;
    let resp = send_ipc(&format!("set_mode:{mode}"), Duration::from_secs(3)).await?;
    if !status_is_ok(&resp) {
        let message = resp
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("PepoMote rechazó el cambio de modo");
        return Err(message.to_string());
    }
    set_rumble_only_mode(mode != "gamepad");
    Ok(get_status(bin).await)
}

pub async fn prepare_dolphin(bin: &str) -> Result<String, String> {
    ensure_running(bin).await?;
    let resp = send_ipc("prepare:dolphin", Duration::from_secs(6)).await?;
    let message = resp.get("message").and_then(Value::as_str).unwrap_or("");
    if status_is_ok(&resp) {
        Ok(if message.is_empty() {
            "Dolphin preparado para PepoMote".to_string()
        } else {
            message.to_string()
        })
    } else {
        Err(if message.is_empty() {
            "PepoMote no pudo preparar Dolphin".to_string()
        } else {
            message.to_string()
        })
    }
}

pub async fn restore_dolphin() -> Result<String, String> {
    match send_ipc("restore:dolphin", Duration::from_secs(4)).await {
        Ok(resp) => {
            let message = resp.get("message").and_then(Value::as_str).unwrap_or("");
            if status_is_ok(&resp) {
                Ok(if message.is_empty() {
                    "Dolphin restaurado".to_string()
                } else {
                    message.to_string()
                })
            } else {
                Err(if message.is_empty() {
                    "PepoMote no pudo restaurar Dolphin".to_string()
                } else {
                    message.to_string()
                })
            }
        }
        Err(_) => Ok("PepoMote no estaba activo".to_string()),
    }
}

pub async fn stop_sidecar() -> Result<(), String> {
    let resp = send_ipc("shutdown", Duration::from_secs(2)).await?;
    if status_is_ok(&resp) {
        Ok(())
    } else {
        Err(resp
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("PepoMote rechazó el apagado")
            .to_string())
    }
}

fn prefs_path() -> PathBuf {
    expand_tilde("~/.local/share/sane-console/pepomote-prefs.json")
}

fn load_game_prefs_from(path: &Path) -> HashMap<String, String> {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn load_game_prefs() -> HashMap<String, String> {
    load_game_prefs_from(&prefs_path())
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("No se pudo crear {}: {e}", parent.display()))?;
        }
    }
    let tmp = tmp_path(path);
    fs::write(&tmp, content).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))
}

fn set_game_pref_at(
    path: &Path,
    game_id: &str,
    pref: &str,
) -> Result<HashMap<String, String>, String> {
    if !matches!(pref, "auto" | "always" | "physical") {
        return Err(format!("Preferencia PepoMote inválida: {pref}"));
    }
    let mut prefs = load_game_prefs_from(path);
    prefs.insert(game_id.to_string(), pref.to_string());
    let json = serde_json::to_string_pretty(&prefs)
        .map_err(|e| format!("No se pudo serializar preferencias PepoMote: {e}"))?;
    write_atomic(path, &json)?;
    Ok(prefs)
}

pub fn set_game_pref(game_id: &str, pref: &str) -> Result<HashMap<String, String>, String> {
    set_game_pref_at(&prefs_path(), game_id, pref)
}

const GCPAD_PEPOMOTE_SECTION: &str = "[GCPad1]\n\
Device = evdev/0/PepoMote Wiimote 1\n\
Buttons/A = BTN_SOUTH\n\
Buttons/B = BTN_EAST\n\
Buttons/X = BTN_WEST\n\
Buttons/Y = BTN_NORTH\n\
Buttons/Z = BTN_TR\n\
Buttons/Start = BTN_START\n\
Main Stick/Up = Axis 1-\n\
Main Stick/Down = Axis 1+\n\
Main Stick/Left = Axis 0-\n\
Main Stick/Right = Axis 0+\n\
C-Stick/Up = Axis 4-\n\
C-Stick/Down = Axis 4+\n\
C-Stick/Left = Axis 3-\n\
C-Stick/Right = Axis 3+\n\
Triggers/L = Axis 2+\n\
Triggers/R = Axis 5+\n\
Triggers/L-Analog = Axis 2+\n\
Triggers/R-Analog = Axis 5+\n\
D-Pad/Up = Axis 17-\n\
D-Pad/Down = Axis 17+\n\
D-Pad/Left = Axis 16-\n\
D-Pad/Right = Axis 16+\n\
Rumble/Motor = Strong|Weak\n";

fn strip_section(content: &str, section: &str) -> String {
    let mut kept = Vec::new();
    let mut skipping = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            skipping = trimmed.eq_ignore_ascii_case(section);
        }
        if !skipping {
            kept.push(line);
        }
    }
    kept.join("\n").trim().to_string()
}

pub fn configure_gcpad_for_pepomote(config_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(config_dir)
        .map_err(|e| format!("No se pudo crear {}: {e}", config_dir.display()))?;
    let ini = config_dir.join("GCPadNew.ini");
    let bak = config_dir.join("GCPadNew.ini.pepomote.bak");
    if ini.is_file() && !bak.is_file() {
        fs::copy(&ini, &bak).map_err(|e| format!("No se pudo respaldar {}: {e}", ini.display()))?;
    }
    let existing = if ini.is_file() {
        fs::read_to_string(&ini).map_err(|e| format!("No se pudo leer {}: {e}", ini.display()))?
    } else {
        String::new()
    };
    let rest = strip_section(&existing, "[GCPad1]");
    let content = if rest.is_empty() {
        GCPAD_PEPOMOTE_SECTION.to_string()
    } else {
        format!("{rest}\n\n{GCPAD_PEPOMOTE_SECTION}")
    };
    write_atomic(&ini, &content)
}

pub fn restore_gcpad(config_dir: &Path) -> Result<(), String> {
    let ini = config_dir.join("GCPadNew.ini");
    let bak = config_dir.join("GCPadNew.ini.pepomote.bak");
    if !bak.is_file() {
        return Ok(());
    }
    let content =
        fs::read_to_string(&bak).map_err(|e| format!("No se pudo leer {}: {e}", bak.display()))?;
    write_atomic(&ini, &content)?;
    fs::remove_file(&bak).map_err(|e| format!("No se pudo borrar {}: {e}", bak.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_test_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sane-console-pepomote-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn qr_svg_generates_valid_svg() {
        let svg = qr_svg("pepomote://pair?room=1234").unwrap();
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 "));
        assert!(svg.contains("shape-rendering=\"crispEdges\""));
        assert!(svg.contains("<rect width="));
        assert!(svg.contains("<path fill=\"#000\" d=\"M"));
        assert!(svg.contains("M2,2h1v1h-1z"));
        assert!(svg.contains("h1v1h-1z"));
        assert!(svg.ends_with("</svg>"));
        assert_ne!(svg, qr_svg("otro-dato").unwrap());
    }

    #[test]
    fn parse_status_value_populates_fields_and_qr() {
        let value = serde_json::json!({
            "status": "ok",
            "version": "1.2.3",
            "mode": "dolphin",
            "host": "192.168.1.20",
            "port": 26760,
            "pair_url": "pepomote://pair?host=192.168.1.20&port=26760",
            "pair_code": "0421",
            "pair_code_ttl_secs": 300,
            "uinput_denied": true,
            "uinput_missing": false,
            "players": [
                {
                    "slot": 0,
                    "name": "Pixel 8",
                    "model": "Pixel 8",
                    "battery_pct": 87,
                    "rtt_ms": 12.5,
                    "role": "wiimote",
                    "own_nunchuk": true
                },
                {
                    "slot": 1,
                    "name": "Tablet",
                    "model": "Tab",
                    "battery_pct": 40,
                    "rtt_ms": null,
                    "role": "nunchuk",
                    "own_nunchuk": false
                }
            ]
        });

        let st = parse_status_value(&value, true);
        assert!(st.installed);
        assert!(st.running);
        assert!(st.ipc_supported);
        assert_eq!(st.version, "1.2.3");
        assert_eq!(st.mode, "dolphin");
        assert_eq!(st.host, "192.168.1.20");
        assert_eq!(st.port, 26760);
        assert_eq!(st.pair_url, "pepomote://pair?host=192.168.1.20&port=26760");
        assert_eq!(st.pair_code, "0421");
        assert_eq!(st.pair_code_ttl_secs, 300);
        assert!(st.uinput_denied);
        assert!(!st.uinput_missing);
        assert_eq!(st.apk_url, OFFICIAL_APK_URL);
        assert_eq!(st.releases_url, OFFICIAL_RELEASES_URL);
        assert!(st.pair_qr_svg.starts_with("<svg "));
        assert!(st.apk_qr_svg.starts_with("<svg "));
        assert_eq!(st.players.len(), 2);
        assert_eq!(st.players[0].slot, 0);
        assert_eq!(st.players[0].name, "Pixel 8");
        assert_eq!(st.players[0].model, "Pixel 8");
        assert_eq!(st.players[0].battery_pct, 87);
        assert_eq!(st.players[0].rtt_ms, Some(12.5));
        assert_eq!(st.players[0].role, "wiimote");
        assert!(st.players[0].own_nunchuk);
        assert_eq!(st.players[1].slot, 1);
        assert_eq!(st.players[1].rtt_ms, None);
        assert!(!st.players[1].own_nunchuk);

        let empty = parse_status_value(&serde_json::json!({"status": "ok"}), false);
        assert!(!empty.installed);
        assert!(empty.pair_qr_svg.is_empty());
        assert_eq!(empty.apk_url, OFFICIAL_APK_URL);
        assert_eq!(empty.releases_url, OFFICIAL_RELEASES_URL);
        assert!(empty.apk_qr_svg.starts_with("<svg "));
    }

    #[test]
    fn prefs_roundtrip_and_validation_in_temp_dir() {
        let dir = temp_test_dir("prefs");
        let path = dir.join("pepomote-prefs.json");

        assert!(load_game_prefs_from(&path).is_empty());
        let saved = set_game_pref_at(&path, "game-1", "always").unwrap();
        assert_eq!(saved.get("game-1").map(String::as_str), Some("always"));
        assert_eq!(load_game_prefs_from(&path), saved);

        set_game_pref_at(&path, "game-2", "physical").unwrap();
        set_game_pref_at(&path, "game-1", "auto").unwrap();
        let loaded = load_game_prefs_from(&path);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.get("game-1").map(String::as_str), Some("auto"));
        assert_eq!(loaded.get("game-2").map(String::as_str), Some("physical"));
        assert!(!tmp_path(&path).exists());

        assert!(set_game_pref_at(&path, "game-1", "invalid").is_err());
        let still = load_game_prefs_from(&path);
        assert_eq!(still.get("game-1").map(String::as_str), Some("auto"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gcpad_configure_and_restore_in_temp_dir() {
        let dir = temp_test_dir("gcpad");
        let ini = dir.join("GCPadNew.ini");
        let bak = dir.join("GCPadNew.ini.pepomote.bak");
        let original = "[GCPad1]\nDevice = evdev/0/Old Pad\n\n[GCPad2]\nDevice = evdev/1/Other\n";
        fs::write(&ini, original).unwrap();

        configure_gcpad_for_pepomote(&dir).unwrap();
        assert_eq!(fs::read_to_string(&bak).unwrap(), original);
        let configured = fs::read_to_string(&ini).unwrap();
        assert!(configured.contains(GCPAD_PEPOMOTE_SECTION));
        assert!(configured.contains("[GCPad2]\nDevice = evdev/1/Other"));
        assert!(!configured.contains("Old Pad"));
        assert_eq!(configured.matches("[GCPad1]").count(), 1);
        assert!(!tmp_path(&ini).exists());

        configure_gcpad_for_pepomote(&dir).unwrap();
        assert_eq!(fs::read_to_string(&bak).unwrap(), original);
        let configured_again = fs::read_to_string(&ini).unwrap();
        assert_eq!(configured_again.matches("[GCPad1]").count(), 1);

        restore_gcpad(&dir).unwrap();
        assert_eq!(fs::read_to_string(&ini).unwrap(), original);
        assert!(!bak.exists());
        restore_gcpad(&dir).unwrap();

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn format_player_role_es_cases() {
        let player = |slot, role: &str, own_nunchuk| PepoMotePlayer {
            slot,
            name: "Movil".to_string(),
            model: "Movil".to_string(),
            battery_pct: 100,
            rtt_ms: None,
            role: role.to_string(),
            own_nunchuk,
        };

        let gamepad_players = vec![
            player(0, "wiimote", false),
            player(1, "wiimote", false),
            player(3, "nunchuk", false),
        ];
        assert_eq!(
            format_player_role_es(&gamepad_players[0], "gamepad", &gamepad_players),
            ("M1".to_string(), "Mando universal".to_string())
        );
        assert_eq!(
            format_player_role_es(&gamepad_players[1], "gamepad", &gamepad_players),
            ("M2".to_string(), "Mando universal".to_string())
        );
        assert_eq!(
            format_player_role_es(&gamepad_players[2], "gamepad", &gamepad_players),
            ("NC".to_string(), "Nunchuk (solo Wii)".to_string())
        );

        let dolphin_pair = vec![player(0, "wiimote", false), player(3, "nunchuk", false)];
        assert_eq!(
            format_player_role_es(&dolphin_pair[0], "dolphin", &dolphin_pair),
            ("J1".to_string(), "Wiimote (con Nunchuk móvil)".to_string())
        );
        assert_eq!(
            format_player_role_es(&dolphin_pair[1], "dolphin", &dolphin_pair),
            ("NC1".to_string(), "Nunchuk de J1".to_string())
        );

        let own_nunchuk = vec![player(0, "wiimote", true)];
        assert_eq!(
            format_player_role_es(&own_nunchuk[0], "dolphin", &own_nunchuk),
            ("J1".to_string(), "Wiimote + Nunchuk".to_string())
        );

        let orphan_nunchuk = vec![player(3, "nunchuk", false)];
        assert_eq!(
            format_player_role_es(&orphan_nunchuk[0], "dolphin", &orphan_nunchuk),
            ("NC".to_string(), "Nunchuk (esperando Wiimote)".to_string())
        );
    }

    #[tokio::test]
    async fn set_mode_validation() {
        for bad in ["", "xbox", "wii", "gamepad ", "GAMEPAD", "invalid"] {
            let err = set_mode("", bad).await.unwrap_err();
            assert!(err.contains("no soportado"), "{err}");
        }
    }
}
