use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Trabajo,
    Gaming,
    All,
}

impl Default for Mode {
    fn default() -> Self {
        Self::Gaming
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GamingProfile {
    Pc,
    Tv,
    Mobile,
}

impl Default for GamingProfile {
    fn default() -> Self {
        Self::Pc
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GameSource {
    Steam,
    Dolphin,
    Epic,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameEntry {
    pub id: String,
    pub title: String,
    pub source: GameSource,
    pub exec: String,
    pub args: Vec<String>,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub installed: bool,
    pub use_gamescope: bool,
    pub app_id: Option<String>,
    pub rom_path: Option<String>,
    #[serde(default)]
    pub last_played: Option<u64>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub platform: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkStatus {
    pub gametdb_enabled: bool,
    pub steamgriddb_configured: bool,
    pub cached_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtworkUpdate {
    pub id: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PepoMotePlayer {
    pub slot: u8,
    pub name: String,
    pub model: String,
    pub battery_pct: u8,
    pub rtt_ms: Option<f32>,
    pub role: String,
    pub own_nunchuk: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PepoMoteStatus {
    pub installed: bool,
    pub running: bool,
    pub ipc_supported: bool,
    pub version: String,
    pub mode: String,
    pub host: String,
    pub port: u16,
    pub pair_url: String,
    pub pair_qr_svg: String,
    pub pair_code: String,
    pub pair_code_ttl_secs: u64,
    pub apk_url: String,
    pub apk_qr_svg: String,
    pub releases_url: String,
    pub uinput_denied: bool,
    pub uinput_missing: bool,
    pub players: Vec<PepoMotePlayer>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DolphinEasyStatus {
    pub installed: bool,
    pub install_kind: String,
    pub exec_cmd: String,
    pub config_dir: String,
    pub rom_dirs: Vec<String>,
    pub flatpak_available: bool,
    pub game_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaApp {
    pub id: String,
    pub title: String,
    pub kind: String, // "native" | "web"
    pub exec: String,
    pub args: Vec<String>,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct NowPlaying {
    pub available: bool,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub art_url: Option<String>,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: String,
    #[serde(default)]
    pub player_name: String,
    #[serde(default)]
    pub supports_search: bool,
    #[serde(default)]
    pub supports_like: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnvironmentBackendInfo {
    pub kind: String, // "niri" | "hyprland" | "sway" | "generic-wayland" | "x11"
    pub label: String,
    pub supports_modes: bool,
    pub supports_window_tracking: bool,
    pub supports_output_toggle: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamepadInfo {
    pub id: usize,
    pub name: String,
    pub layout: String, // "xbox" | "ps" | "switch" | "pepomote" | "generic"
    #[serde(default)]
    pub connection: String, // "usb" | "bluetooth" | "virtual" | "unknown"
    #[serde(default)]
    pub battery_pct: Option<u8>,
    #[serde(default)]
    pub charging: bool,
    #[serde(default)]
    pub address: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveSession {
    pub id: String,
    pub title: String,
    pub kind: String, // "game" | "web" | "media"
    pub pid: Option<u32>,
    pub cursor_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputInfo {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    pub transform: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConsoleState {
    pub mode: Mode,
    pub profile: GamingProfile,
    pub controllers: Vec<GamepadInfo>,
    pub active_session: Option<ActiveSession>,
    pub outputs: Vec<OutputInfo>,
    pub inhibit_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomGameConfig {
    pub id: String,
    pub title: String,
    pub exec: String,
    #[serde(default)]
    pub args: Vec<String>,
    pub cover: Option<String>,
    #[serde(default)]
    pub use_gamescope: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MonitorsConfig {
    pub primary: String,
    pub secondary: String,
    pub disable_secondary_on_tv_mobile: bool,
}

fn default_sanerec_bin() -> String {
    "sane-rec".to_string()
}

fn default_vesktop_bin() -> String {
    "vesktop".to_string()
}

fn default_music_backend() -> String {
    "auto".to_string()
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct MusicConfig {
    #[serde(default = "default_music_backend")]
    pub backend: String, // "auto" | "spotifast" | "mpris"
    pub preferred_player: String,
}

impl Default for MusicConfig {
    fn default() -> Self {
        Self {
            backend: default_music_backend(),
            preferred_player: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PathsConfig {
    pub niri_active_mode: String,
    pub steam_libraries: Vec<String>,
    pub dolphin_ini: String,
    pub epic_appimage: String,
    pub epic_games_dir: String,
    pub pepomote_bin: String,
    pub spotifast_bin: String,
    #[serde(default = "default_sanerec_bin")]
    pub sanerec_bin: String,
    #[serde(default = "default_vesktop_bin")]
    pub vesktop_bin: String,
    pub web_browser_bin: String,
    pub vacuumtube_cmd: Vec<String>,
    #[serde(default)]
    pub netflix_cmd: Vec<String>,
    #[serde(default)]
    pub crunchyroll_cmd: Vec<String>,
}

impl Default for PathsConfig {
    fn default() -> Self {
        Self {
            niri_active_mode: String::new(),
            steam_libraries: Vec::new(),
            dolphin_ini: String::new(),
            epic_appimage: String::new(),
            epic_games_dir: String::new(),
            pepomote_bin: String::new(),
            spotifast_bin: String::new(),
            sanerec_bin: default_sanerec_bin(),
            vesktop_bin: default_vesktop_bin(),
            web_browser_bin: String::new(),
            vacuumtube_cmd: Vec::new(),
            netflix_cmd: Vec::new(),
            crunchyroll_cmd: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GamescopeConfig {
    pub default_width: u32,
    pub default_height: u32,
    pub refresh_hz: u32,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub default_mode: Mode,
    pub default_profile: GamingProfile,
    pub monitors: MonitorsConfig,
    pub music: MusicConfig,
    pub paths: PathsConfig,
    pub gamescope: GamescopeConfig,
    pub custom_games: Vec<CustomGameConfig>,
    pub app_overrides: HashMap<String, bool>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub steamgriddb_api_key: String,
    #[serde(default = "default_true")]
    pub wizard_completed: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            default_mode: Mode::default(),
            default_profile: GamingProfile::default(),
            monitors: MonitorsConfig::default(),
            music: MusicConfig::default(),
            paths: PathsConfig::default(),
            gamescope: GamescopeConfig::default(),
            custom_games: Vec::new(),
            app_overrides: HashMap::new(),
            steamgriddb_api_key: String::new(),
            wizard_completed: default_true(),
        }
    }
}
