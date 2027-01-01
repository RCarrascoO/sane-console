use crate::types::{
    AppConfig, GamescopeConfig, GamingProfile, Mode, MonitorsConfig, MusicConfig, PathsConfig,
};
use std::collections::HashMap;
use std::path::PathBuf;

/// Expande `~` o `~/...` usando `$HOME`; cualquier otra ruta queda intacta.
pub fn expand_tilde(path: &str) -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        if path == "~" {
            return PathBuf::from(home);
        }
        if let Some(rest) = path.strip_prefix("~/") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(path)
}

/// Ruta del archivo de configuración del usuario.
pub fn config_path() -> PathBuf {
    expand_tilde("~/.config/sane-console/config.toml")
}

pub fn config_exists() -> bool {
    config_path().is_file()
}

/// Guarda con escritura atómica `.tmp` + `rename`.
pub fn save_config(cfg: &AppConfig) -> Result<(), String> {
    let raw = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    let path = config_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear {}: {e}", parent.display()))?;
    }
    let tmp = path
        .parent()
        .map(|p| p.join("config.toml.tmp"))
        .unwrap_or_else(|| PathBuf::from("config.toml.tmp"));
    std::fs::write(&tmp, raw).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))?;
    Ok(())
}

fn has_bin_in_path(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(name).is_file())
}

/// Primer navegador disponible en `PATH`, con fallback `xdg-open`.
pub fn detect_browser() -> String {
    for name in [
        "zen-browser",
        "firefox",
        "chromium",
        "google-chrome",
        "brave",
        "vivaldi",
        "xdg-open",
    ] {
        if has_bin_in_path(name) {
            return name.to_string();
        }
    }
    "xdg-open".to_string()
}

fn to_portable(raw: &str) -> String {
    // Las rutas bajo $HOME se guardan con `~` para no fijar el usuario actual.
    let expanded = expand_tilde(raw);
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        if let Ok(rest) = expanded.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "~".to_string();
            }
            return format!("~/{}", rest.to_string_lossy().replace('\\', "/"));
        }
    }
    raw.to_string()
}

/// Librerías Steam autodetectadas: raíces conocidas + extras de `libraryfolders.vdf`.
pub fn auto_steam_libraries() -> Vec<String> {
    let steam_roots = [
        "~/.local/share/Steam",
        "~/.steam/steam",
        "~/.var/app/com.valvesoftware.Steam/.local/share/Steam",
    ];
    let mut out: Vec<String> = Vec::new();
    let push = |candidate: &str, out: &mut Vec<String>| {
        let portable = to_portable(candidate);
        let expanded = expand_tilde(&portable);
        if !out.iter().any(|existing| expand_tilde(existing) == expanded) {
            out.push(portable);
        }
    };

    for root in steam_roots {
        let path = expand_tilde(root);
        if !path.is_dir() {
            continue;
        }
        push(root, &mut out);
        if let Ok(content) = std::fs::read_to_string(path.join("steamapps/libraryfolders.vdf")) {
            for extra in crate::library::parse_steam_library_paths(&content) {
                push(&extra, &mut out);
            }
        }
    }

    if out.is_empty() {
        vec!["~/.local/share/Steam".to_string()]
    } else {
        out
    }
}

/// Configuración por defecto portable, sin rutas ni monitores de una máquina concreta.
pub fn default_config() -> AppConfig {
    AppConfig {
        default_mode: Mode::Gaming,
        default_profile: GamingProfile::Pc,
        monitors: MonitorsConfig {
            primary: String::new(),
            secondary: String::new(),
            disable_secondary_on_tv_mobile: false,
        },
        music: MusicConfig::default(),
        paths: PathsConfig {
            niri_active_mode: "~/.config/niri/active-mode.kdl".to_string(),
            steam_libraries: auto_steam_libraries(),
            dolphin_ini: "~/.config/dolphin-emu/Dolphin.ini".to_string(),
            epic_appimage: "~/Applications/EpicGamesLauncher-x86_64.AppImage".to_string(),
            epic_games_dir: "~/Games".to_string(),
            pepomote_bin: "~/.local/bin/PepoMote".to_string(),
            spotifast_bin: "spotifast".to_string(),
            sanerec_bin: "sane-rec".to_string(),
            vesktop_bin: "vesktop".to_string(),
            web_browser_bin: detect_browser(),
            vacuumtube_cmd: vec![],
            netflix_cmd: vec![],
            crunchyroll_cmd: vec![],
        },
        gamescope: GamescopeConfig {
            default_width: 1920,
            default_height: 1080,
            refresh_hz: 60,
            extra_args: vec!["-f".to_string(), "--force-grab-cursor".to_string()],
        },
        custom_games: vec![],
        app_overrides: HashMap::new(),
        steamgriddb_api_key: String::new(),
        wizard_completed: false,
    }
}

pub fn effective_steamgriddb_key(cfg: &AppConfig) -> String {
    let configured = cfg.steamgriddb_api_key.trim();
    if !configured.is_empty() {
        configured.to_string()
    } else {
        std::env::var("STEAMGRIDDB_API_KEY")
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

fn parse_config(raw: &str) -> Result<AppConfig, String> {
    toml::from_str(raw).map_err(|e| e.to_string())
}

/// Lee `config_path()` si existe; si falta o falla, avisa por stderr y usa los defaults.
/// Nunca crea ni escribe nada en `~/.config/`.
pub fn load_config() -> AppConfig {
    let path = config_path();
    if !config_exists() {
        eprintln!(
            "sane-console: {} no existe; usando configuración por defecto",
            path.display()
        );
        return default_config();
    }
    let parsed = std::fs::read_to_string(&path)
        .map_err(|e| e.to_string())
        .and_then(|raw| parse_config(&raw));
    match parsed {
        Ok(cfg) => cfg,
        Err(e) => {
            eprintln!(
                "sane-console: no se pudo leer {}: {e}; usando configuración por defecto",
                path.display()
            );
            default_config()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_portable() {
        let cfg = default_config();
        assert_eq!(cfg.monitors.primary, "");
        assert_eq!(cfg.monitors.secondary, "");
        assert!(!cfg.monitors.disable_secondary_on_tv_mobile);
        assert!(cfg.custom_games.is_empty());
        assert!(!cfg.wizard_completed);
        assert_eq!(cfg.music.backend, "auto");
        assert_eq!(cfg.paths.spotifast_bin, "spotifast");
        assert_eq!(cfg.paths.sanerec_bin, "sane-rec");
        assert_eq!(cfg.paths.vesktop_bin, "vesktop");
        assert!(cfg.paths.vacuumtube_cmd.is_empty());
        assert_eq!(cfg.gamescope.default_width, 1920);
        assert_eq!(cfg.gamescope.default_height, 1080);
        assert_eq!(cfg.gamescope.refresh_hz, 60);
        assert_eq!(cfg.paths.steam_libraries, auto_steam_libraries());
        // Sin hardcodes de la máquina de sane; las librerías Steam se autodetectan en runtime.
        let mut portable = cfg.clone();
        portable.paths.steam_libraries = vec![];
        let raw = toml::to_string_pretty(&portable).unwrap();
        for forbidden in ["DVI-D-1", "HDMI-A-1", "BigCabezon", "/home/sane"] {
            assert!(!raw.contains(forbidden), "default contiene {forbidden}");
        }
    }

    #[test]
    fn parses_example_config() {
        // W5 puede aún no haber actualizado config.example.toml: basta que parsee.
        let cfg = parse_config(include_str!("../../config.example.toml"));
        assert!(cfg.is_ok(), "config.example.toml debe parsear: {cfg:?}");
    }

    #[test]
    fn parses_legacy_config_without_music_or_wizard() {
        let raw = r#"
default_mode = "gaming"
default_profile = "pc"

[monitors]
primary = "DVI-D-1"
secondary = "HDMI-A-1"
disable_secondary_on_tv_mobile = false

[paths]
niri_active_mode = "~/.config/niri/active-mode.kdl"
steam_libraries = ["~/.local/share/Steam"]
dolphin_ini = "~/.config/dolphin-emu/Dolphin.ini"
epic_appimage = "~/Applications/EpicGamesLauncher-x86_64.AppImage"
epic_games_dir = "~/Games"
pepomote_bin = "~/.local/bin/PepoMote"
spotifast_bin = "spotifast"
sanerec_bin = "sane-rec"
vesktop_bin = "vesktop"
web_browser_bin = "firefox"
vacuumtube_cmd = []

[gamescope]
default_width = 1920
default_height = 1080
refresh_hz = 60
extra_args = ["-f"]
"#;
        let cfg = parse_config(raw).expect("config legacy debe parsear");
        assert!(cfg.wizard_completed);
        assert_eq!(cfg.music.backend, "auto");
    }

    #[test]
    fn save_and_reload_roundtrip_in_temp_file() {
        let cfg = default_config();
        let raw = toml::to_string_pretty(&cfg).unwrap();
        let path = std::env::temp_dir().join(format!(
            "sane-console-config-roundtrip-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, &raw).unwrap();
        let loaded_raw = std::fs::read_to_string(&path).unwrap();
        let loaded = parse_config(&loaded_raw).expect("roundtrip debe parsear");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.default_mode, cfg.default_mode);
        assert_eq!(loaded.monitors.primary, cfg.monitors.primary);
        assert_eq!(loaded.paths.steam_libraries, cfg.paths.steam_libraries);
        assert_eq!(loaded.paths.web_browser_bin, cfg.paths.web_browser_bin);
        assert_eq!(loaded.gamescope.default_width, cfg.gamescope.default_width);
        assert_eq!(loaded.wizard_completed, cfg.wizard_completed);
        assert_eq!(loaded.music.backend, cfg.music.backend);
        assert!(loaded.custom_games.is_empty());
    }

    #[test]
    fn parses_partial_overrides_and_default_sections() {
        let raw = r#"
default_mode = "trabajo"
default_profile = "tv"

[monitors]
primary = "DP-1"
secondary = "DP-2"

[paths]
niri_active_mode = "/tmp/active-mode.kdl"
steam_libraries = []
dolphin_ini = "/tmp/Dolphin.ini"
epic_appimage = "/tmp/epic"
epic_games_dir = "/tmp/Games"
pepomote_bin = "/tmp/pepomote"
spotifast_bin = "/tmp/spotifast"
web_browser_bin = "/tmp/zen"
vacuumtube_cmd = ["vacuumtube"]

[gamescope]
default_width = 1280
default_height = 720
refresh_hz = 60
extra_args = []
"#;
        let cfg = parse_config(raw).expect("config parcial con defaults debe parsear");
        assert_eq!(cfg.default_mode, Mode::Trabajo);
        assert_eq!(cfg.default_profile, GamingProfile::Tv);
        assert_eq!(cfg.monitors.primary, "DP-1");
        assert_eq!(cfg.monitors.secondary, "DP-2");
        assert_eq!(cfg.paths.niri_active_mode, "/tmp/active-mode.kdl");
        assert!(cfg.custom_games.is_empty());
        assert!(cfg.app_overrides.is_empty());
        assert!(!cfg.monitors.disable_secondary_on_tv_mobile);
        assert_eq!(cfg.paths.sanerec_bin, "sane-rec");
        assert_eq!(cfg.paths.vesktop_bin, "vesktop");
    }

    #[test]
    fn rejects_invalid_toml() {
        assert!(parse_config("default_mode = ").is_err());
        assert!(parse_config("default_mode = \"invalido\"").is_err());
    }

    #[test]
    fn expands_tilde_with_home() {
        assert_eq!(
            expand_tilde("/usr/bin/spotifast"),
            PathBuf::from("/usr/bin/spotifast")
        );
        assert_eq!(expand_tilde("~otro/x"), PathBuf::from("~otro/x"));
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            assert_eq!(expand_tilde("~"), home);
            assert_eq!(
                expand_tilde("~/.config/sane-console/config.toml"),
                home.join(".config/sane-console/config.toml")
            );
            assert_eq!(expand_tilde("~/Games"), home.join("Games"));
            assert_eq!(config_path(), home.join(".config/sane-console/config.toml"));
        }
    }
}
