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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonitorsConfig {
    pub primary: String,
    pub secondary: String,
    #[serde(default)]
    pub disable_secondary_on_tv_mobile: bool,
}

fn default_sanerec_bin() -> String {
    "sane-rec".to_string()
}

fn default_vesktop_bin() -> String {
    "/usr/bin/vesktop".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamescopeConfig {
    pub default_width: u32,
    pub default_height: u32,
    pub refresh_hz: u32,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub default_mode: Mode,
    pub default_profile: GamingProfile,
    pub monitors: MonitorsConfig,
    pub paths: PathsConfig,
    pub gamescope: GamescopeConfig,
    #[serde(default)]
    pub custom_games: Vec<CustomGameConfig>,
    #[serde(default)]
    pub app_overrides: HashMap<String, bool>,
}
