use crate::types::{
    AppConfig, CustomGameConfig, GamescopeConfig, GamingProfile, Mode, MonitorsConfig, PathsConfig,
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

/// Configuración real por defecto del sistema de sane.
pub fn default_config() -> AppConfig {
    AppConfig {
        default_mode: Mode::Gaming,
        default_profile: GamingProfile::Pc,
        monitors: MonitorsConfig {
            primary: "DVI-D-1".to_string(),
            secondary: "HDMI-A-1".to_string(),
            disable_secondary_on_tv_mobile: false,
        },
        paths: PathsConfig {
            niri_active_mode: "~/.config/niri/active-mode.kdl".to_string(),
            steam_libraries: vec![
                "~/.local/share/Steam".to_string(),
                "/mnt/BigCabezon/SteamLibrary".to_string(),
            ],
            dolphin_ini: "~/.config/dolphin-emu/Dolphin.ini".to_string(),
            epic_appimage: "~/Applications/EpicGamesLauncher-x86_64.AppImage".to_string(),
            epic_games_dir: "~/Games".to_string(),
            pepomote_bin: "~/.local/bin/PepoMote".to_string(),
            spotifast_bin: "/usr/bin/spotifast".to_string(),
            sanerec_bin: "sane-rec".to_string(),
            vesktop_bin: "/usr/bin/vesktop".to_string(),
            web_browser_bin: "/usr/bin/zen-browser".to_string(),
            vacuumtube_cmd: vec![
                "flatpak".to_string(),
                "run".to_string(),
                "rocks.shy.VacuumTube".to_string(),
            ],
            netflix_cmd: vec![],
            crunchyroll_cmd: vec![],
        },
        gamescope: GamescopeConfig {
            default_width: 1360,
            default_height: 768,
            refresh_hz: 60,
            extra_args: vec!["-f".to_string(), "--force-grab-cursor".to_string()],
        },
        custom_games: vec![
            CustomGameConfig {
                id: "custom:sonic-dream-team".to_string(),
                title: "Sonic Dream Team".to_string(),
                exec: "/home/sane/.local/bin/sonic-dream-team".to_string(),
                args: vec![],
                cover: None,
                use_gamescope: false,
            },
            CustomGameConfig {
                id: "custom:modrinth".to_string(),
                title: "Modrinth (Minecraft)".to_string(),
                exec: "/usr/bin/modrinth-app".to_string(),
                args: vec![],
                cover: Some("./assets/modrinth-cover.png".to_string()),
                use_gamescope: false,
            },
            CustomGameConfig {
                id: "custom:nexus-launcher".to_string(),
                title: "Nexus Launcher".to_string(),
                exec: "/home/sane/.local/bin/nexus_launcher".to_string(),
                args: vec![],
                cover: Some("./assets/nexus-cover.png".to_string()),
                use_gamescope: false,
            },
        ],
        app_overrides: HashMap::new(),
        ..AppConfig::default()
    }
}

fn parse_config(raw: &str) -> Result<AppConfig, String> {
    toml::from_str(raw).map_err(|e| e.to_string())
}

/// Lee `config_path()` si existe; si falta o falla, avisa por stderr y usa los defaults.
/// Nunca crea ni escribe nada en `~/.config/`.
pub fn load_config() -> AppConfig {
    let path = config_path();
    if !path.exists() {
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
    fn defaults_match_real_system() {
        let cfg = default_config();
        assert_eq!(cfg.default_mode, Mode::Gaming);
        assert_eq!(cfg.default_profile, GamingProfile::Pc);
        assert_eq!(cfg.monitors.primary, "DVI-D-1");
        assert_eq!(cfg.monitors.secondary, "HDMI-A-1");
        assert!(!cfg.monitors.disable_secondary_on_tv_mobile);
        assert_eq!(cfg.paths.niri_active_mode, "~/.config/niri/active-mode.kdl");
        assert_eq!(
            cfg.paths.steam_libraries,
            vec!["~/.local/share/Steam", "/mnt/BigCabezon/SteamLibrary"]
        );
        assert_eq!(cfg.paths.dolphin_ini, "~/.config/dolphin-emu/Dolphin.ini");
        assert_eq!(
            cfg.paths.epic_appimage,
            "~/Applications/EpicGamesLauncher-x86_64.AppImage"
        );
        assert_eq!(cfg.paths.epic_games_dir, "~/Games");
        assert_eq!(cfg.paths.pepomote_bin, "~/.local/bin/PepoMote");
        assert_eq!(cfg.paths.spotifast_bin, "/usr/bin/spotifast");
        assert_eq!(cfg.paths.sanerec_bin, "sane-rec");
        assert_eq!(cfg.paths.vesktop_bin, "/usr/bin/vesktop");
        assert_eq!(cfg.paths.web_browser_bin, "/usr/bin/zen-browser");
        assert_eq!(
            cfg.paths.vacuumtube_cmd,
            vec!["flatpak", "run", "rocks.shy.VacuumTube"]
        );
        assert_eq!(cfg.gamescope.default_width, 1360);
        assert_eq!(cfg.gamescope.default_height, 768);
        assert_eq!(cfg.gamescope.refresh_hz, 60);
        assert_eq!(
            cfg.gamescope.extra_args,
            vec!["-f", "--force-grab-cursor"]
        );
        assert_eq!(cfg.custom_games.len(), 3);
        let game = &cfg.custom_games[0];
        assert_eq!(game.id, "custom:sonic-dream-team");
        assert_eq!(game.title, "Sonic Dream Team");
        assert_eq!(game.exec, "/home/sane/.local/bin/sonic-dream-team");
        assert!(game.args.is_empty());
        assert!(!game.use_gamescope);
        assert_eq!(cfg.custom_games[1].id, "custom:modrinth");
        assert_eq!(cfg.custom_games[2].id, "custom:nexus-launcher");
        assert!(cfg.app_overrides.is_empty());
    }

    #[test]
    fn parses_example_config() {
        let cfg = parse_config(include_str!("../../config.example.toml"))
            .expect("config.example.toml debe parsear");
        let defaults = default_config();
        assert_eq!(cfg.default_mode, defaults.default_mode);
        assert_eq!(cfg.default_profile, defaults.default_profile);
        assert_eq!(cfg.monitors.primary, defaults.monitors.primary);
        assert_eq!(cfg.monitors.secondary, defaults.monitors.secondary);
        assert_eq!(
            cfg.monitors.disable_secondary_on_tv_mobile,
            defaults.monitors.disable_secondary_on_tv_mobile
        );
        assert_eq!(cfg.paths.niri_active_mode, defaults.paths.niri_active_mode);
        assert_eq!(cfg.paths.steam_libraries, defaults.paths.steam_libraries);
        assert_eq!(cfg.paths.dolphin_ini, defaults.paths.dolphin_ini);
        assert_eq!(cfg.paths.epic_appimage, defaults.paths.epic_appimage);
        assert_eq!(cfg.paths.epic_games_dir, defaults.paths.epic_games_dir);
        assert_eq!(cfg.paths.pepomote_bin, defaults.paths.pepomote_bin);
        assert_eq!(cfg.paths.spotifast_bin, defaults.paths.spotifast_bin);
        assert_eq!(cfg.paths.sanerec_bin, defaults.paths.sanerec_bin);
        assert_eq!(cfg.paths.vesktop_bin, defaults.paths.vesktop_bin);
        assert_eq!(cfg.paths.web_browser_bin, defaults.paths.web_browser_bin);
        assert_eq!(cfg.paths.vacuumtube_cmd, defaults.paths.vacuumtube_cmd);
        assert_eq!(
            cfg.gamescope.default_width,
            defaults.gamescope.default_width
        );
        assert_eq!(
            cfg.gamescope.default_height,
            defaults.gamescope.default_height
        );
        assert_eq!(cfg.gamescope.refresh_hz, defaults.gamescope.refresh_hz);
        assert_eq!(cfg.gamescope.extra_args, defaults.gamescope.extra_args);
        assert_eq!(cfg.custom_games.len(), 3);
        assert_eq!(cfg.custom_games[0].id, defaults.custom_games[0].id);
        assert_eq!(cfg.custom_games[0].exec, defaults.custom_games[0].exec);
        assert_eq!(cfg.custom_games[1].id, defaults.custom_games[1].id);
        assert_eq!(cfg.custom_games[2].id, defaults.custom_games[2].id);
        assert!(cfg.app_overrides.is_empty());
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
