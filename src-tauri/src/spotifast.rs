use crate::types::{MusicConfig, NowPlaying};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Mutex as StdMutex;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::Mutex;
use zbus::zvariant::OwnedValue;

const MPRIS_SERVICE: &str = "org.mpris.MediaPlayer2.spotifast";
const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const MPRIS_INTERFACE: &str = "org.mpris.MediaPlayer2.Player";
const MPRIS_ROOT_INTERFACE: &str = "org.mpris.MediaPlayer2";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MprisCandidate {
    pub bus_name: String,
    pub identity: String,
    pub playing: bool,
}

fn is_spotifast(bus: &str) -> bool {
    bus == MPRIS_SERVICE || bus.starts_with("org.mpris.MediaPlayer2.spotifast.")
}

fn is_browser_candidate(candidate: &MprisCandidate) -> bool {
    let bus = candidate.bus_name.to_lowercase();
    let identity = candidate.identity.to_lowercase();
    ["chromium", "firefox", "zen", "brave", "chrome", "edge", "vivaldi", "librewolf"]
        .iter()
        .any(|marker| bus.contains(marker) || identity.contains(marker))
}

fn derived_player_name(bus: &str) -> String {
    let suffix = bus.strip_prefix(MPRIS_PREFIX).unwrap_or(bus);
    let first = suffix.split('.').next().unwrap_or("").trim();
    if first.is_empty() {
        return "MPRIS".to_string();
    }
    let mut chars = first.chars();
    match chars.next() {
        Some(head) => head.to_uppercase().collect::<String>() + chars.as_str(),
        None => "MPRIS".to_string(),
    }
}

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

fn bin_exists(bin: &str) -> bool {
    let trimmed = bin.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('/') {
        crate::config::expand_tilde(trimmed).is_file()
    } else {
        has_bin(trimmed)
    }
}

pub fn choose_mpris_service(
    candidates: &[MprisCandidate],
    music: &MusicConfig,
) -> Option<String> {
    let filtered: Vec<MprisCandidate> = candidates
        .iter()
        .filter(|c| {
            let bus = c.bus_name.to_lowercase();
            let id = c.identity.to_lowercase();
            !bus.contains("sane-console")
                && !bus.contains("sane_console")
                && !id.contains("sane-console")
                && !id.contains("sane_console")
        })
        .cloned()
        .collect();
    let candidates = filtered.as_slice();
    if candidates.is_empty() {
        return None;
    }

    let preferred = music.preferred_player.trim();
    if !preferred.is_empty() {
        let pref = preferred.to_lowercase();
        let exact = |c: &MprisCandidate| {
            let suffix = c.bus_name.strip_prefix(MPRIS_PREFIX).unwrap_or(&c.bus_name);
            c.bus_name.to_lowercase() == pref
                || suffix.to_lowercase() == pref
                || c.identity.to_lowercase() == pref
        };
        let contains = |c: &MprisCandidate| {
            c.bus_name.to_lowercase().contains(&pref)
                || c.identity.to_lowercase().contains(&pref)
        };
        for use_exact in [true, false] {
            let matches = |c: &MprisCandidate| {
                if use_exact {
                    exact(c)
                } else {
                    contains(c)
                }
            };
            if let Some(c) = candidates.iter().find(|c| c.playing && matches(c)) {
                return Some(c.bus_name.clone());
            }
            if let Some(c) = candidates.iter().find(|c| matches(c)) {
                return Some(c.bus_name.clone());
            }
        }
        // Sin coincidencia con lo preferido, se sigue con la prioridad del backend.
    }

    if music.backend.eq_ignore_ascii_case("spotifast") {
        if let Some(c) = candidates
            .iter()
            .find(|c| c.playing && is_spotifast(&c.bus_name))
        {
            return Some(c.bus_name.clone());
        }
        return candidates
            .iter()
            .find(|c| is_spotifast(&c.bus_name))
            .map(|c| c.bus_name.clone());
    }

    if music.backend.eq_ignore_ascii_case("mpris") {
        // Excluir Spotifast salvo que sea el único candidato.
        let pool: Vec<&MprisCandidate> = if candidates.len() == 1 {
            candidates.iter().collect()
        } else {
            candidates
                .iter()
                .filter(|c| !is_spotifast(&c.bus_name))
                .collect()
        };
        let pool: Vec<&MprisCandidate> = if pool.is_empty() {
            candidates.iter().collect()
        } else {
            pool
        };
        let pick = |playing: bool, browser: bool| {
            pool.iter()
                .copied()
                .find(|c| c.playing == playing && is_browser_candidate(c) == browser)
                .map(|c| c.bus_name.clone())
        };
        return pick(true, false)
            .or_else(|| pick(true, true))
            .or_else(|| pick(false, false))
            .or_else(|| pick(false, true));
    }

    // auto u otro backend: reproduciendo manda sobre pausado.
    let rank = |c: &MprisCandidate| {
        let browser = is_browser_candidate(c);
        match (is_spotifast(&c.bus_name), browser, c.playing) {
            (true, _, true) => 0,
            (false, false, true) => 1,
            (false, true, true) => 2,
            (true, _, false) => 3,
            (false, false, false) => 4,
            (false, true, false) => 5,
        }
    };
    candidates
        .iter()
        .min_by_key(|c| rank(c))
        .map(|c| c.bus_name.clone())
}

/// Lista blanca estricta de acciones que se pueden enviar al CLI de Spotifast.
const ALLOWED_ACTIONS: &[&str] = &[
    "play-pause",
    "play",
    "pause",
    "next",
    "previous",
    "volume-up",
    "volume-down",
    "volume",
    "seek",
    "shuffle",
    "repeat",
    "like",
    "mute",
    "show",
    "transfer",
];

/// Resultado mostrable en la lista de selección antes de reproducir.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TrackCandidate {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
    pub duration_sec: f64,
    pub uri: Option<String>,
    pub source: String,
}

const VALID_URI_PREFIXES: &[&str] = &[
    "spotify:track:",
    "spotify:album:",
    "spotify:playlist:",
    "spotify:artist:",
    "spotify:show:",
];

static SAVED_VOLUME: OnceLock<StdMutex<f64>> = OnceLock::new();

fn saved_volume_cell() -> &'static StdMutex<f64> {
    SAVED_VOLUME.get_or_init(|| StdMutex::new(0.5))
}

static FALLBACK_WATCHER_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static SESSION_CONN: OnceLock<Mutex<Option<zbus::Connection>>> = OnceLock::new();

async fn session_bus() -> Result<zbus::Connection, String> {
    let slot = SESSION_CONN.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().await;
    if let Some(ref conn) = *guard {
        return Ok(conn.clone());
    }
    let conn = tokio::time::timeout(MPRIS_TIMEOUT, zbus::Connection::session())
        .await
        .map_err(|_| "tiempo de espera agotado conectando a D-Bus".to_string())?
        .map_err(|err| format!("sin bus de sesión: {}", err))?;
    *guard = Some(conn.clone());
    Ok(conn)
}

async fn reset_session_bus() {
    if let Some(slot) = SESSION_CONN.get() {
        *slot.lock().await = None;
    }
}

const SEARCH_KINDS: &[&str] = &["track", "artist", "album", "playlist", "show"];

const MPRIS_TIMEOUT: Duration = Duration::from_millis(1500);
const CLI_TIMEOUT: Duration = Duration::from_secs(8);

fn owned_string(value: &OwnedValue) -> Option<String> {
    String::try_from(value.try_clone().ok()?).ok()
}

fn owned_bool(value: &OwnedValue) -> Option<bool> {
    bool::try_from(value.try_clone().ok()?).ok()
}

fn owned_i64(value: &OwnedValue) -> Option<i64> {
    let clone = value.try_clone().ok()?;
    if let Ok(number) = i64::try_from(clone.try_clone().ok()?) {
        return Some(number);
    }
    if let Ok(number) = u64::try_from(clone.try_clone().ok()?) {
        return Some(number as i64);
    }
    f64::try_from(clone).ok().map(|number| number as i64)
}

fn owned_f64(value: &OwnedValue) -> Option<f64> {
    let clone = value.try_clone().ok()?;
    if let Ok(number) = f64::try_from(clone.try_clone().ok()?) {
        return Some(number);
    }
    if let Ok(number) = i64::try_from(clone.try_clone().ok()?) {
        return Some(number as f64);
    }
    u64::try_from(clone).ok().map(|number| number as f64)
}

fn prop_string(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    props.get(key).and_then(owned_string)
}

fn prop_bool(props: &HashMap<String, OwnedValue>, key: &str) -> Option<bool> {
    props.get(key).and_then(owned_bool)
}

fn prop_i64(props: &HashMap<String, OwnedValue>, key: &str) -> Option<i64> {
    props.get(key).and_then(owned_i64)
}

fn prop_f64(props: &HashMap<String, OwnedValue>, key: &str) -> Option<f64> {
    props.get(key).and_then(owned_f64)
}

fn normalize_repeat(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "none" | "off" => "off".to_string(),
        "track" => "track".to_string(),
        "playlist" | "context" => "context".to_string(),
        other => other.to_string(),
    }
}

fn metadata_map(value: &OwnedValue) -> Option<HashMap<String, OwnedValue>> {
    HashMap::<String, OwnedValue>::try_from(value.try_clone().ok()?).ok()
}

fn metadata_string(metadata: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    metadata.get(key).and_then(owned_string)
}

fn metadata_artists(metadata: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let value = metadata.get(key)?;
    if let Ok(artists) = Vec::<String>::try_from(value.try_clone().ok()?) {
        if !artists.is_empty() {
            return Some(artists.join(", "));
        }
    }
    owned_string(value)
}

#[cfg(test)]
fn status_from_mpris(props: &HashMap<String, OwnedValue>) -> Result<NowPlaying, String> {
    status_from_mpris_for(props, MPRIS_SERVICE, "Spotifast")
}

fn status_from_mpris_for(
    props: &HashMap<String, OwnedValue>,
    bus_name: &str,
    player_name: &str,
) -> Result<NowPlaying, String> {
    let playback_status = prop_string(props, "PlaybackStatus")
        .ok_or_else(|| "MPRIS sin PlaybackStatus".to_string())?;
    let metadata = props
        .get("Metadata")
        .and_then(metadata_map)
        .unwrap_or_default();

    let position_us = prop_i64(props, "Position").unwrap_or(0).max(0) as f64;
    let duration_us = metadata
        .get("mpris:length")
        .and_then(owned_i64)
        .unwrap_or(0)
        .max(0) as f64;

    Ok(NowPlaying {
        available: true,
        playing: playback_status.eq_ignore_ascii_case("Playing"),
        title: metadata_string(&metadata, "xesam:title").unwrap_or_default(),
        artist: metadata_artists(&metadata, "xesam:artist").unwrap_or_default(),
        album: metadata_string(&metadata, "xesam:album").unwrap_or_default(),
        art_url: metadata_string(&metadata, "mpris:artUrl").filter(|url| !url.trim().is_empty()),
        position_sec: position_us / 1_000_000.0,
        duration_sec: duration_us / 1_000_000.0,
        volume: prop_f64(props, "Volume").unwrap_or(0.0).max(0.0),
        shuffle: prop_bool(props, "Shuffle").unwrap_or(false),
        repeat: normalize_repeat(&prop_string(props, "LoopStatus").unwrap_or_default()),
        player_name: if player_name.trim().is_empty() {
            derived_player_name(bus_name)
        } else {
            player_name.to_string()
        },
        supports_search: is_spotifast(bus_name),
        supports_like: is_spotifast(bus_name),
    })
}

async fn mpris_get_all(
    connection: &zbus::Connection,
    bus_name: &str,
    interface: &str,
) -> Option<HashMap<String, OwnedValue>> {
    let proxy = zbus::fdo::PropertiesProxy::builder(connection)
        .destination(bus_name)
        .ok()?
        .path(MPRIS_PATH)
        .ok()?
        .build()
        .await
        .ok()?;
    let interface = zbus::names::InterfaceName::try_from(interface).ok()?;
    match tokio::time::timeout(MPRIS_TIMEOUT, proxy.get_all(interface)).await {
        Ok(Ok(p)) => Some(p),
        Ok(Err(err)) => {
            if matches!(err, zbus::fdo::Error::ZBus(zbus::Error::InputOutput(_))) {
                reset_session_bus().await;
            }
            None
        }
        Err(_) => None,
    }
}

async fn read_mpris_identity(connection: &zbus::Connection, bus_name: &str) -> Option<String> {
    let props = mpris_get_all(connection, bus_name, MPRIS_ROOT_INTERFACE).await?;
    prop_string(&props, "Identity")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Consulta un servicio MPRIS concreto por D-Bus de sesión reutilizando una sola conexión.
async fn mpris_status_for_service(bus_name: &str) -> Result<NowPlaying, String> {
    let connection = session_bus().await?;
    let props = mpris_get_all(&connection, bus_name, MPRIS_INTERFACE)
        .await
        .ok_or_else(|| "MPRIS no disponible".to_string())?;
    let player_name = read_mpris_identity(&connection, bus_name)
        .await
        .unwrap_or_else(|| derived_player_name(bus_name));
    status_from_mpris_for(&props, bus_name, &player_name)
}

/// Consulta el reproductor por MPRIS (D-Bus de sesión) reutilizando una sola conexión.
#[allow(dead_code)]
async fn mpris_status() -> Result<NowPlaying, String> {
    mpris_status_for_service(MPRIS_SERVICE).await
}

async fn discover_mpris_candidates() -> Vec<MprisCandidate> {
    let Ok(connection) = session_bus().await else {
        return Vec::new();
    };
    let Ok(proxy) = zbus::fdo::DBusProxy::new(&connection).await else {
        return Vec::new();
    };
    let Ok(names) = proxy.list_names().await else {
        return Vec::new();
    };
    let mut buses: Vec<String> = names
        .iter()
        .map(|n| n.as_str().to_string())
        .filter(|n| n.starts_with(MPRIS_PREFIX) && n != "org.mpris.MediaPlayer2.playerctld")
        .collect();
    buses.sort();
    buses.dedup();

    let mut out = Vec::new();
    for bus in buses {
        let props = mpris_get_all(&connection, &bus, MPRIS_INTERFACE).await;
        let playing = props
            .as_ref()
            .and_then(|p| prop_string(p, "PlaybackStatus"))
            .is_some_and(|s| s.eq_ignore_ascii_case("Playing"));
        let identity = read_mpris_identity(&connection, &bus)
            .await
            .unwrap_or_else(|| derived_player_name(&bus));
        out.push(MprisCandidate {
            bus_name: bus,
            identity,
            playing,
        });
    }
    out
}

pub async fn discover_and_choose_service(music: &MusicConfig) -> Option<String> {
    let candidates = discover_mpris_candidates().await;
    choose_mpris_service(&candidates, music)
}

pub async fn list_mpris_players() -> Vec<String> {
    let Ok(connection) = session_bus().await else {
        return Vec::new();
    };
    let Ok(proxy) = zbus::fdo::DBusProxy::new(&connection).await else {
        return Vec::new();
    };
    let Ok(names) = proxy.list_names().await else {
        return Vec::new();
    };
    let mut out: Vec<String> = names
        .iter()
        .map(|n| n.as_str())
        .filter(|n| n.starts_with(MPRIS_PREFIX) && *n != "org.mpris.MediaPlayer2.playerctld")
        .filter_map(|n| n.strip_prefix(MPRIS_PREFIX))
        .map(|s| s.to_string())
        .collect();
    out.sort();
    out.dedup();
    out
}

pub async fn get_status_mpris_with_config(music: &MusicConfig) -> NowPlaying {
    let candidates = discover_mpris_candidates().await;
    let Some(service) = choose_mpris_service(&candidates, music) else {
        return NowPlaying::default();
    };
    mpris_status_for_service(&service)
        .await
        .unwrap_or_default()
}

async fn run_cli(bin: &str, args: &[String]) -> Result<String, String> {
    let output = tokio::time::timeout(CLI_TIMEOUT, Command::new(bin).args(args).output())
        .await
        .map_err(|_| format!("tiempo de espera agotado ejecutando {}", bin))?
        .map_err(|err| format!("no se pudo ejecutar {}: {}", bin, err))?;

    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(if !stderr.is_empty() {
            stderr
        } else if !stdout.is_empty() {
            stdout
        } else {
            format!("{} terminó con error ({})", bin, output.status)
        })
    }
}

/// Parsea la salida de `spotifast now-playing --raw` (campos separados por tabuladores).
fn parse_cli_raw(raw: &str) -> Option<NowPlaying> {
    let line = raw.lines().next()?.trim_end_matches('\r');
    if line.trim().is_empty() {
        return None;
    }
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() < 9 {
        return None;
    }
    let state = fields[0].trim().to_ascii_lowercase();
    if !matches!(state.as_str(), "playing" | "paused" | "stopped") {
        return None;
    }

    let parse_number = |value: &str| value.trim().parse::<f64>().unwrap_or(0.0).max(0.0);
    let position_ms = parse_number(fields[4]);
    let duration_ms = parse_number(fields[5]);
    let volume_pct = parse_number(fields[6]);
    let shuffle = matches!(
        fields[7].trim().to_ascii_lowercase().as_str(),
        "on" | "true" | "1" | "yes"
    );
    let repeat = normalize_repeat(fields[8]);
    let art_url = fields
        .get(9)
        .map(|value| value.trim())
        .filter(|value| {
            !value.is_empty()
                && !matches!(value.to_ascii_lowercase().as_str(), "none" | "null" | "-")
        })
        .map(str::to_string);

    Some(NowPlaying {
        available: true,
        playing: state == "playing",
        title: fields[1].trim().to_string(),
        artist: fields[2].trim().to_string(),
        album: fields[3].trim().to_string(),
        art_url,
        position_sec: position_ms / 1000.0,
        duration_sec: duration_ms / 1000.0,
        volume: (volume_pct / 100.0).clamp(0.0, 1.0),
        shuffle,
        repeat,
        player_name: "Spotifast".to_string(),
        supports_search: true,
        supports_like: true,
    })
}

fn parse_clock(value: &str) -> Option<f64> {
    let mut seconds = 0.0;
    let mut parts = 0;
    for part in value.trim().split(':') {
        let number: f64 = part.trim().parse().ok()?;
        seconds = seconds * 60.0 + number;
        parts += 1;
    }
    if parts == 0 {
        None
    } else {
        Some(seconds)
    }
}

/// Parsea la salida de texto: `⏸ Título — Artista  [0:28 / 1:50]`.
fn parse_cli_text(text: &str) -> Option<NowPlaying> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let (body, times) = match line.rsplit_once('[') {
        Some((body, rest)) => (body.trim(), Some(rest.trim_end_matches(']').trim())),
        None => (line, None),
    };
    let symbol = body.chars().next()?;
    let playing = matches!(symbol, '▶' | '►' | '▸' | '⏵');
    let body = body.trim_start_matches(|c: char| {
        c.is_whitespace() || matches!(c, '▶' | '►' | '▸' | '⏵' | '⏸' | '⏹' | '⏯' | '■' | '□')
    });
    let (title, artist) = body
        .split_once(" — ")
        .or_else(|| body.split_once(" – "))
        .or_else(|| body.split_once(" - "))
        .map(|(title, artist)| (title.trim(), artist.trim()))
        .unwrap_or((body.trim(), ""));
    if title.is_empty() {
        return None;
    }

    let (mut position_sec, mut duration_sec) = (0.0, 0.0);
    if let Some((position, duration)) = times.and_then(|t| t.split_once('/')) {
        position_sec = parse_clock(position).unwrap_or(0.0);
        duration_sec = parse_clock(duration).unwrap_or(0.0);
    }

    Some(NowPlaying {
        available: true,
        playing,
        title: title.to_string(),
        artist: artist.to_string(),
        album: String::new(),
        art_url: None,
        position_sec,
        duration_sec,
        volume: 0.0,
        shuffle: false,
        repeat: "off".to_string(),
        player_name: "Spotifast".to_string(),
        supports_search: true,
        supports_like: true,
    })
}

async fn cli_status(bin: &str) -> NowPlaying {
    if let Ok(raw) = run_cli(bin, &["now-playing".to_string(), "--raw".to_string()]).await {
        if let Some(status) = parse_cli_raw(&raw) {
            return status;
        }
    }
    if let Ok(text) = run_cli(bin, &["now-playing".to_string()]).await {
        if let Some(status) = parse_cli_text(&text) {
            return status;
        }
    }
    NowPlaying::default()
}

async fn is_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "spotifast"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

fn spawn_spotifast(bin: &str, hidden: bool) -> Result<(), String> {
    let mut cmd = std::process::Command::new(bin);
    if hidden {
        cmd.arg("--start-hidden");
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("no se pudo iniciar spotifast: {e}"))
}

async fn has_tray_watcher() -> bool {
    let Ok(conn) = session_bus().await else {
        return false;
    };
    let Ok(proxy) = zbus::fdo::DBusProxy::new(&conn).await else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from("org.kde.StatusNotifierWatcher") else {
        return false;
    };
    proxy.name_has_owner(name).await.unwrap_or(false)
}

struct FallbackTrayWatcher {
    items: Vec<String>,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl FallbackTrayWatcher {
    fn register_status_notifier_item(&mut self, service: &str) {
        if !service.is_empty() && !self.items.iter().any(|x| x == service) {
            self.items.push(service.to_string());
        }
    }

    fn register_status_notifier_host(&self, _service: &str) {}

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.clone()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }
}

/// Si no hay StatusNotifierWatcher (p. ej. sane-shell detenido en Gaming),
/// sane-console expone uno mínimo para que spotifast siga oculto en segundo plano.
pub async fn ensure_fallback_watcher() -> bool {
    if has_tray_watcher().await {
        return true;
    }
    if FALLBACK_WATCHER_STARTED.load(std::sync::atomic::Ordering::SeqCst) {
        return has_tray_watcher().await;
    }
    let builder = match zbus::connection::Builder::session()
        .and_then(|b| b.name("org.kde.StatusNotifierWatcher"))
        .and_then(|b| {
            b.serve_at(
                "/StatusNotifierWatcher",
                FallbackTrayWatcher { items: Vec::new() },
            )
        }) {
        Ok(b) => b,
        Err(_) => return has_tray_watcher().await,
    };
    let conn = match tokio::time::timeout(MPRIS_TIMEOUT, builder.build()).await {
        Ok(Ok(conn)) => conn,
        _ => return has_tray_watcher().await,
    };
    FALLBACK_WATCHER_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
    // Mantener la conexión viva mientras viva sane-console.
    tokio::spawn(async move {
        let _keep_alive = conn;
        std::future::pending::<()>().await;
    });
    true
}

/// Arranca spotifast oculto en segundo plano/tray (creando tray watcher mínimo si falta).
pub async fn ensure_background_with_config(bin: &str, music: &MusicConfig) {
    if music.backend.eq_ignore_ascii_case("mpris") || !bin_exists(bin) {
        return;
    }
    let watcher_ok = ensure_fallback_watcher().await;
    if is_running().await || !watcher_ok {
        return;
    }
    if let Err(err) = spawn_spotifast(bin, true) {
        eprintln!("[spotifast] {err}");
    }
}

/// Estado actual: MPRIS primero; solo usa CLI `now-playing` si spotifast ya corre.
pub async fn get_status(bin: &str) -> NowPlaying {
    get_status_with_config(bin, &MusicConfig::default()).await
}

pub async fn get_status_with_config(bin: &str, music: &MusicConfig) -> NowPlaying {
    let status = get_status_mpris_with_config(music).await;
    if status.available {
        return status;
    }
    if music.backend.eq_ignore_ascii_case("mpris") || !is_running().await {
        return status;
    }
    cli_status(bin).await
}

async fn run_command_cli(
    bin: &str,
    music: &MusicConfig,
    action: &str,
    value: Option<&str>,
) -> Result<NowPlaying, String> {
    if action == "show" && !is_running().await {
        spawn_spotifast(bin, false)?;
        tokio::time::sleep(Duration::from_millis(600)).await;
        return Ok(get_status_mpris_with_config(music).await);
    }

    let mut args: Vec<String> = vec![action.to_string()];
    if let Some(value) = value {
        args.push(value.to_string());
    }
    match run_cli(bin, &args).await {
        Ok(_) => Ok(get_status_with_config(bin, music).await),
        Err(err) if action == "show" && err.contains("Connection refused") => {
            spawn_spotifast(bin, false)?;
            tokio::time::sleep(Duration::from_millis(600)).await;
            Ok(get_status_mpris_with_config(music).await)
        }
        Err(err) => Err(err),
    }
}

async fn mpris_proxy<'a>(
    connection: &'a zbus::Connection,
    service: &'a str,
    interface: &'static str,
) -> Result<zbus::Proxy<'a>, String> {
    zbus::Proxy::new(connection, service, MPRIS_PATH, interface)
        .await
        .map_err(|err| format!("MPRIS no disponible: {err}"))
}

async fn call_mpris_method(proxy: &zbus::Proxy<'_>, method: &str) -> Result<(), String> {
    proxy
        .call_method(method, &())
        .await
        .map(|_| ())
        .map_err(|err| format!("MPRIS {method} falló: {err}"))
}

fn parse_f64_value(value: Option<&str>, what: &str) -> Result<f64, String> {
    value
        .and_then(|v| v.trim().parse::<f64>().ok())
        .ok_or_else(|| format!("valor de {what} inválido"))
}

async fn run_command_mpris(
    music: &MusicConfig,
    service: &str,
    action: &str,
    value: Option<&str>,
) -> Result<NowPlaying, String> {
    if matches!(action, "like" | "transfer") {
        return Err("Solo disponible en Spotifast".to_string());
    }
    let connection = session_bus().await?;
    let proxy = mpris_proxy(&connection, service, MPRIS_INTERFACE).await?;

    match action {
        "play-pause" => call_mpris_method(&proxy, "PlayPause").await?,
        "play" => call_mpris_method(&proxy, "Play").await?,
        "pause" => call_mpris_method(&proxy, "Pause").await?,
        "next" => call_mpris_method(&proxy, "Next").await?,
        "previous" => call_mpris_method(&proxy, "Previous").await?,
        "volume-up" | "volume-down" => {
            let current: f64 = proxy.get_property("Volume").await.unwrap_or(0.0);
            let delta = if action == "volume-up" { 0.05 } else { -0.05 };
            let next = (current + delta).clamp(0.0, 1.0);
            proxy
                .set_property("Volume", next)
                .await
                .map_err(|err| format!("MPRIS Volume falló: {err}"))?;
        }
        "volume" => {
            let raw = parse_f64_value(value, "volumen")?;
            let next = if raw > 1.0 { raw / 100.0 } else { raw }.clamp(0.0, 1.0);
            proxy
                .set_property("Volume", next)
                .await
                .map_err(|err| format!("MPRIS Volume falló: {err}"))?;
        }
        "mute" => {
            let current: f64 = proxy.get_property("Volume").await.unwrap_or(0.0);
            let next = if current > 0.001 {
                let cell = saved_volume_cell();
                let mut guard = cell.lock().unwrap_or_else(|p| p.into_inner());
                *guard = current;
                0.0
            } else {
                let cell = saved_volume_cell();
                let guard = cell.lock().unwrap_or_else(|p| p.into_inner());
                (*guard).clamp(0.0, 1.0)
            };
            proxy
                .set_property("Volume", next)
                .await
                .map_err(|err| format!("MPRIS Volume falló: {err}"))?;
        }
        "shuffle" => {
            let current: bool = proxy.get_property("Shuffle").await.unwrap_or(false);
            proxy
                .set_property("Shuffle", !current)
                .await
                .map_err(|err| format!("MPRIS Shuffle falló: {err}"))?;
        }
        "repeat" => {
            let current: String = proxy.get_property("LoopStatus").await.unwrap_or_default();
            let next = match current.trim().to_ascii_lowercase().as_str() {
                "playlist" | "context" => "Track",
                "track" => "None",
                _ => "Playlist",
            };
            proxy
                .set_property("LoopStatus", next)
                .await
                .map_err(|err| format!("MPRIS LoopStatus falló: {err}"))?;
        }
        "show" => {
            let root = mpris_proxy(&connection, service, MPRIS_ROOT_INTERFACE).await?;
            call_mpris_method(&root, "Raise").await?;
        }
        "seek" => {
            let secs = parse_f64_value(value, "seek")?;
            let micros = (secs * 1_000_000.0) as i64;
            proxy
                .call_method("Seek", &(micros,))
                .await
                .map_err(|err| format!("MPRIS Seek falló: {err}"))?;
        }
        _ => return Err(format!("acción no permitida: {action}")),
    }

    Ok(get_status_mpris_with_config(music).await)
}

/// Ejecuta una acción de la lista blanca contra el CLI y devuelve el estado nuevo.
#[cfg(test)]
pub async fn run_command(
    bin: &str,
    action: &str,
    value: Option<&str>,
) -> Result<NowPlaying, String> {
    run_command_with_config(bin, &MusicConfig::default(), action, value).await
}

pub async fn run_command_with_config(
    bin: &str,
    music: &MusicConfig,
    action: &str,
    value: Option<&str>,
) -> Result<NowPlaying, String> {
    if !ALLOWED_ACTIONS.contains(&action) {
        return Err(format!("acción no permitida: {}", action));
    }

    let service = discover_and_choose_service(music).await;
    let backend_mpris = music.backend.eq_ignore_ascii_case("mpris");
    let use_cli = music.backend.eq_ignore_ascii_case("spotifast")
        || service.as_deref().is_some_and(is_spotifast)
        || (service.is_none() && !backend_mpris && bin_exists(bin));
    if use_cli {
        return run_command_cli(bin, music, action, value).await;
    }

    let Some(service) = service else {
        return Err("No hay ningún reproductor MPRIS activo".to_string());
    };
    run_command_mpris(music, &service, action, value).await
}

/// Busca en Spotify y reproduce el mejor resultado.
pub async fn play_search(bin: &str, query: &str, kind: Option<&str>) -> Result<NowPlaying, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("la búsqueda está vacía".to_string());
    }

    let mut args: Vec<String> = vec!["play-search".to_string()];
    if let Some(kind) = kind {
        let kind = kind.trim();
        if SEARCH_KINDS.contains(&kind) {
            args.push("--kind".to_string());
            args.push(kind.to_string());
        }
    }
    args.push(query.to_string());

    run_cli(bin, &args).await?;
    Ok(get_status(bin).await)
}

/// Reproduce una URI exacta de Spotify (`spotify:track:...`).
pub async fn play_uri(bin: &str, uri: &str) -> Result<NowPlaying, String> {
    let uri = uri.trim();
    if uri.is_empty()
        || uri.chars().any(char::is_whitespace)
        || !VALID_URI_PREFIXES.iter().any(|p| uri.starts_with(p))
    {
        return Err(format!("URI de Spotify inválida: {uri}"));
    }
    run_cli(bin, &["play-uri".to_string(), uri.to_string()]).await?;
    Ok(get_status(bin).await)
}

fn history_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/state/spotifast/history.json"))
}

fn parse_history_tracks(raw: &str, query: &str, limit: usize) -> Vec<TrackCandidate> {
    let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(raw) else {
        return Vec::new();
    };
    let q = query.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        let Some(track) = item.get("track") else {
            continue;
        };
        let title = track
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let uri = track
            .get("uri")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if title.is_empty() || uri.is_empty() {
            continue;
        }
        let artist = track
            .get("artists")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|a| a.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        let album = track
            .get("album")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if !q.is_empty() {
            let hay = format!("{title} {artist} {album}").to_lowercase();
            if !hay.contains(&q) {
                continue;
            }
        }
        let dedup_key = format!("{}::{}", title.to_lowercase(), artist.to_lowercase());
        if !seen.insert(dedup_key) {
            continue;
        }
        let art_url = track
            .get("album")
            .and_then(|a| a.get("images"))
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|img| img.get("url"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let duration_sec = track
            .get("duration_ms")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0)
            / 1000.0;
        out.push(TrackCandidate {
            title: title.to_string(),
            artist,
            album,
            art_url,
            duration_sec,
            uri: Some(uri.to_string()),
            source: "historial".to_string(),
        });
        if out.len() >= limit {
            break;
        }
    }
    out
}

#[derive(Deserialize)]
struct DeezerResp {
    #[serde(default)]
    data: Vec<DeezerTrack>,
}

#[derive(Deserialize)]
struct DeezerTrack {
    title: String,
    duration: Option<f64>,
    artist: Option<DeezerName>,
    album: Option<DeezerAlbum>,
}

#[derive(Deserialize)]
struct DeezerName {
    name: String,
}

#[derive(Deserialize)]
struct DeezerAlbum {
    title: Option<String>,
    cover_medium: Option<String>,
}

fn parse_deezer_tracks(raw: &str, limit: usize) -> Vec<TrackCandidate> {
    let Ok(resp) = serde_json::from_str::<DeezerResp>(raw) else {
        return Vec::new();
    };
    resp.data
        .into_iter()
        .take(limit)
        .filter(|t| !t.title.trim().is_empty())
        .map(|t| TrackCandidate {
            title: t.title.trim().to_string(),
            artist: t.artist.map(|a| a.name.trim().to_string()).unwrap_or_default(),
            album: t
                .album
                .as_ref()
                .and_then(|a| a.title.clone())
                .unwrap_or_default(),
            art_url: t
                .album
                .and_then(|a| a.cover_medium)
                .filter(|s| !s.is_empty()),
            duration_sec: t.duration.unwrap_or(0.0).max(0.0),
            uri: None,
            source: "catálogo".to_string(),
        })
        .collect()
}

fn merge_candidates(
    primary: Vec<TrackCandidate>,
    secondary: Vec<TrackCandidate>,
    limit: usize,
) -> Vec<TrackCandidate> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in primary.into_iter().chain(secondary) {
        let key = format!(
            "{}::{}",
            item.title.to_lowercase(),
            item.artist.to_lowercase()
        );
        if seen.insert(key) {
            out.push(item);
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

/// Lista candidatos antes de reproducir: historial local (URIs exactos) + catálogo Deezer.
pub async fn search_tracks(query: &str, limit: usize) -> Vec<TrackCandidate> {
    let limit = limit.clamp(1, 12);
    let q = query.trim();
    let local = match history_path() {
        Some(path) => match tokio::fs::read_to_string(path).await {
            Ok(raw) => parse_history_tracks(&raw, q, limit),
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    };
    if q.is_empty() || local.len() >= limit {
        return local;
    }

    let q_arg = format!("q={q}");
    let limit_arg = format!("limit={limit}");
    let remote = match tokio::time::timeout(
        Duration::from_secs(4),
        Command::new("curl")
            .args([
                "-fsS",
                "--max-time",
                "4",
                "--get",
                "--data-urlencode",
                &q_arg,
                "--data-urlencode",
                &limit_arg,
                "https://api.deezer.com/search",
            ])
            .output(),
    )
    .await
    {
        Ok(Ok(out)) if out.status.success() => {
            parse_deezer_tracks(&String::from_utf8_lossy(&out.stdout), limit)
        }
        _ => Vec::new(),
    };

    merge_candidates(local, remote, limit)
}

/// Lista los dispositivos de Spotify Connect.
pub async fn devices(bin: &str) -> Result<String, String> {
    run_cli(bin, &["devices".to_string()]).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_cli_output_is_parsed() {
        let raw = "paused\tPathos of Shirasagi\tHOYO-MiX\tGenshin Impact - The Shimmering Voyage, Vol. 2 (Original Game Soundtrack)\t28903\t110806\t38\toff\toff\thttps://i.scdn.co/image/abc\tno\tSpotifast Soloist (174e2857)";
        let status = parse_cli_raw(raw).unwrap();
        assert!(status.available);
        assert!(!status.playing);
        assert_eq!(status.title, "Pathos of Shirasagi");
        assert_eq!(status.artist, "HOYO-MiX");
        assert!((status.position_sec - 28.903).abs() < 1e-6);
        assert!((status.duration_sec - 110.806).abs() < 1e-6);
        assert!((status.volume - 0.38).abs() < 1e-6);
        assert!(!status.shuffle);
        assert_eq!(status.repeat, "off");
        assert_eq!(
            status.art_url.as_deref(),
            Some("https://i.scdn.co/image/abc")
        );
    }

    #[test]
    fn raw_cli_output_with_missing_art_and_playing_state() {
        let raw = "playing\tTema\tArtista\tAlbum\t1000\t2000\t100\ton\ttrack\t\tno\tEquipo";
        let status = parse_cli_raw(raw).unwrap();
        assert!(status.playing);
        assert!(status.shuffle);
        assert_eq!(status.repeat, "track");
        assert_eq!(status.art_url, None);
        assert_eq!(status.volume, 1.0);
    }

    #[test]
    fn invalid_raw_output_is_rejected_unless_plain_text_parses() {
        assert!(parse_cli_raw("").is_none());
        assert!(parse_cli_raw("basura sin campos").is_none());
        assert!(parse_cli_raw("error\tno\tes\tvalido").is_none());

        let text = "⏸ Pathos of Shirasagi — HOYO-MiX  [0:28 / 1:50]";
        let status = parse_cli_text(text).unwrap();
        assert!(status.available);
        assert!(!status.playing);
        assert_eq!(status.title, "Pathos of Shirasagi");
        assert_eq!(status.artist, "HOYO-MiX");
        assert!((status.position_sec - 28.0).abs() < 1e-6);
        assert!((status.duration_sec - 110.0).abs() < 1e-6);

        let playing = parse_cli_text("▶ Otra canción — Otro artista  [1:02:03 / 2:00:00]").unwrap();
        assert!(playing.playing);
        assert_eq!(playing.title, "Otra canción");
        assert!((playing.position_sec - 3723.0).abs() < 1e-6);

        assert!(parse_cli_text("   ").is_none());
    }

    #[test]
    fn repeat_status_is_normalized() {
        assert_eq!(normalize_repeat("None"), "off");
        assert_eq!(normalize_repeat("Playlist"), "context");
        assert_eq!(normalize_repeat("Track"), "track");
        assert_eq!(normalize_repeat("off"), "off");
        assert_eq!(normalize_repeat("context"), "context");
    }

    #[test]
    fn mpris_properties_are_parsed() {
        use std::collections::HashMap as Map;
        use zbus::zvariant::{Array, Str, Value};

        let mut metadata: Map<String, Value<'static>> = Map::new();
        metadata.insert("xesam:title".to_string(), Value::from("Tema"));
        metadata.insert(
            "xesam:artist".to_string(),
            Value::from(Array::from(vec![Str::from("Uno"), Str::from("Dos")])),
        );
        metadata.insert("xesam:album".to_string(), Value::from("Álbum"));
        metadata.insert("mpris:length".to_string(), Value::from(110_806_000i64));
        metadata.insert(
            "mpris:artUrl".to_string(),
            Value::from("file:///tmp/art.jpg"),
        );

        let ov = |value: Value<'static>| OwnedValue::try_from(value).unwrap();
        let mut props: Map<String, OwnedValue> = Map::new();
        props.insert("PlaybackStatus".to_string(), ov(Value::from("Playing")));
        props.insert("Volume".to_string(), ov(Value::from(0.38f64)));
        props.insert("Position".to_string(), ov(Value::from(28_903_000i64)));
        props.insert("Shuffle".to_string(), ov(Value::from(true)));
        props.insert("LoopStatus".to_string(), ov(Value::from("Playlist")));
        props.insert("Metadata".to_string(), ov(Value::from(metadata)));

        let status = status_from_mpris(&props).unwrap();
        assert!(status.available);
        assert!(status.playing);
        assert_eq!(status.title, "Tema");
        assert_eq!(status.artist, "Uno, Dos");
        assert_eq!(status.album, "Álbum");
        assert_eq!(status.art_url.as_deref(), Some("file:///tmp/art.jpg"));
        assert!((status.position_sec - 28.903).abs() < 1e-6);
        assert!((status.duration_sec - 110.806).abs() < 1e-6);
        assert!((status.volume - 0.38).abs() < 1e-6);
        assert!(status.shuffle);
        assert_eq!(status.repeat, "context");
    }

    #[tokio::test]
    async fn whitelist_and_empty_search_are_rejected() {
        assert!(run_command("/bin/false", "rm -rf", None).await.is_err());
        assert!(run_command("/bin/false", "play-pause; id", None)
            .await
            .is_err());
        assert!(run_command("/bin/false", "", None).await.is_err());
        assert!(play_search("/bin/false", "   ", None).await.is_err());
        assert!(play_uri("/bin/false", "http://evil").await.is_err());
        assert!(play_uri("/bin/false", "spotify:track:abc def").await.is_err());
        assert!(ALLOWED_ACTIONS.contains(&"mute"));
    }

    fn cand(bus: &str, identity: &str, playing: bool) -> MprisCandidate {
        MprisCandidate {
            bus_name: bus.to_string(),
            identity: identity.to_string(),
            playing,
        }
    }

    fn music(backend: &str, preferred: &str) -> MusicConfig {
        MusicConfig {
            backend: backend.to_string(),
            preferred_player: preferred.to_string(),
        }
    }

    #[test]
    fn choose_mpris_service_priorities() {
        let spotifast = cand("org.mpris.MediaPlayer2.spotifast", "Spotifast", true);
        let vlc_playing = cand("org.mpris.MediaPlayer2.vlc", "VLC", true);
        let firefox_playing = cand("org.mpris.MediaPlayer2.firefox", "Firefox", true);
        let vlc_paused = cand("org.mpris.MediaPlayer2.vlc", "VLC", false);
        let firefox_paused = cand("org.mpris.MediaPlayer2.firefox", "Firefox", false);
        let spotifast_paused = cand("org.mpris.MediaPlayer2.spotifast", "Spotifast", false);

        // auto con Spotifast reproduciendo gana a un dedicado reproduciendo.
        assert_eq!(
            choose_mpris_service(
                &[vlc_playing.clone(), spotifast.clone()],
                &music("auto", "")
            ),
            Some("org.mpris.MediaPlayer2.spotifast".to_string())
        );
        // auto sin nadie reproduciendo: Spotifast gana igualmente.
        assert_eq!(
            choose_mpris_service(
                &[vlc_paused.clone(), spotifast_paused.clone()],
                &music("auto", "")
            ),
            Some("org.mpris.MediaPlayer2.spotifast".to_string())
        );
        // auto con player genérico reproduciendo: dedicado > navegador,
        // y ambos ganan a Spotifast pausado.
        assert_eq!(
            choose_mpris_service(
                &[
                    spotifast_paused.clone(),
                    firefox_playing.clone(),
                    vlc_playing.clone()
                ],
                &music("auto", "")
            ),
            Some("org.mpris.MediaPlayer2.vlc".to_string())
        );
        assert_eq!(
            choose_mpris_service(
                &[spotifast_paused.clone(), firefox_playing.clone()],
                &music("auto", "")
            ),
            Some("org.mpris.MediaPlayer2.firefox".to_string())
        );
        // mpris prioriza dedicado sobre navegador y excluye Spotifast.
        assert_eq!(
            choose_mpris_service(
                &[
                    spotifast.clone(),
                    firefox_playing.clone(),
                    vlc_playing.clone()
                ],
                &music("mpris", "")
            ),
            Some("org.mpris.MediaPlayer2.vlc".to_string())
        );
        assert_eq!(
            choose_mpris_service(
                &[spotifast.clone(), firefox_playing.clone()],
                &music("mpris", "")
            ),
            Some("org.mpris.MediaPlayer2.firefox".to_string())
        );
        // mpris: pausado dedicado > pausado navegador, y Spotifast único vale.
        assert_eq!(
            choose_mpris_service(
                &[firefox_paused.clone(), vlc_paused.clone()],
                &music("mpris", "")
            ),
            Some("org.mpris.MediaPlayer2.vlc".to_string())
        );
        assert_eq!(
            choose_mpris_service(&[spotifast.clone()], &music("mpris", "")),
            Some("org.mpris.MediaPlayer2.spotifast".to_string())
        );
        // spotifast estricto: sin Spotifast en bus no hay servicio.
        assert_eq!(
            choose_mpris_service(
                &[vlc_playing.clone(), firefox_playing.clone()],
                &music("spotifast", "")
            ),
            None
        );
        assert_eq!(
            choose_mpris_service(
                &[vlc_playing.clone(), spotifast_paused.clone()],
                &music("spotifast", "")
            ),
            Some("org.mpris.MediaPlayer2.spotifast".to_string())
        );
        // preferred_player manda aunque esté pausado y otro reproduzca.
        assert_eq!(
            choose_mpris_service(
                &[vlc_playing.clone(), firefox_paused.clone()],
                &music("auto", "firefox")
            ),
            Some("org.mpris.MediaPlayer2.firefox".to_string())
        );
        // preferred_player por identidad (case-insensitive) y por bus completo.
        let by_identity = cand("org.mpris.MediaPlayer2.vlc", "Mi Reproductor", false);
        assert_eq!(
            choose_mpris_service(
                &[firefox_playing.clone(), by_identity],
                &music("auto", "mi reproductor")
            ),
            Some("org.mpris.MediaPlayer2.vlc".to_string())
        );
        assert_eq!(
            choose_mpris_service(
                &[vlc_paused.clone(), firefox_paused.clone()],
                &music("auto", "org.mpris.MediaPlayer2.Firefox")
            ),
            Some("org.mpris.MediaPlayer2.firefox".to_string())
        );
        // Sin candidatos no hay servicio.
        assert_eq!(choose_mpris_service(&[], &music("auto", "")), None);
        // Nunca elegir el propio reproductor WebKitGTK de sane-console (clips).
        let self_player = cand("org.mpris.MediaPlayer2.sane-console", "sane-console", true);
        assert_eq!(
            choose_mpris_service(&[self_player.clone()], &music("auto", "")),
            None
        );
        assert_eq!(
            choose_mpris_service(&[self_player, spotifast_paused], &music("auto", "")),
            Some("org.mpris.MediaPlayer2.spotifast".to_string())
        );
    }

    #[test]
    fn history_and_deezer_candidates_parse_and_deduplicate() {
        let history = r#"[
            {"track":{"name":"Amoeba","uri":"spotify:track:111","duration_ms":222000,"artists":[{"name":"Clairo"}],"album":{"name":"Sling","images":[{"url":"https://i.scdn.co/a"}]}}},
            {"track":{"name":"Amoeba","uri":"spotify:track:111","duration_ms":222000,"artists":[{"name":"Clairo"}],"album":{"name":"Sling","images":[]}}},
            {"track":{"name":"Sofia","uri":"spotify:track:222","duration_ms":188000,"artists":[{"name":"Clairo"}],"album":{"name":"Immunity","images":[]}}}
        ]"#;
        let local = parse_history_tracks(history, "clairo", 8);
        assert_eq!(local.len(), 2);
        assert_eq!(local[0].uri.as_deref(), Some("spotify:track:111"));
        assert_eq!(local[0].source, "historial");

        let deezer = r#"{"data":[
            {"title":"Sofia","duration":188,"artist":{"name":"Clairo"},"album":{"title":"Immunity","cover_medium":"https://dz/sofia"}},
            {"title":"Bags","duration":260,"artist":{"name":"Clairo"},"album":{"title":"Immunity","cover_medium":"https://dz/bags"}}
        ]}"#;
        let remote = parse_deezer_tracks(deezer, 8);
        assert_eq!(remote.len(), 2);
        let merged = merge_candidates(local, remote, 8);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[1].uri.as_deref(), Some("spotify:track:222"));
        assert_eq!(merged[2].title, "Bags");
        assert_eq!(merged[2].source, "catálogo");
    }
}
