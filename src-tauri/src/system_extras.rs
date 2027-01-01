use crate::config;
use crate::modes;
use crate::spotifast;
use crate::types::{
    AppConfig, CustomGameConfig, DolphinEasyStatus, EnvironmentBackendInfo, OutputInfo,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntegrationItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub installed: bool,
    pub detail: String,
    pub hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentReport {
    pub backend: EnvironmentBackendInfo,
    pub outputs: Vec<OutputInfo>,
    pub browsers: Vec<String>,
    pub music_players: Vec<String>,
    pub integrations: Vec<IntegrationItem>,
    pub needs_wizard: bool,
    pub config_path: String,
    pub config: AppConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WizardConfigPatch {
    pub primary_monitor: Option<String>,
    pub secondary_monitor: Option<String>,
    pub disable_secondary_on_tv_mobile: Option<bool>,
    pub music_backend: Option<String>,
    pub preferred_player: Option<String>,
    pub web_browser_bin: Option<String>,
    pub steam_libraries: Option<Vec<String>>,
    pub wizard_completed: Option<bool>,
    #[serde(default)]
    pub default_profile: Option<crate::types::GamingProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SunshineStatus {
    pub installed: bool,
    pub running: bool,
    pub via_systemd: bool,
    pub unit_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TailscaleStatus {
    pub installed: bool,
    pub running: bool,
    pub online: bool,
    pub ipv4: String,
    pub hostname: String,
    pub dns_name: String,
    pub backend_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCandidate {
    pub id: String,
    pub title: String,
    pub exec: String,
    pub source: String,
    pub cover: Option<String>,
}

fn is_executable_file(path: &Path) -> bool {
    match std::fs::metadata(path) {
        Ok(meta) => meta.is_file() && (meta.permissions().mode() & 0o111 != 0),
        Err(_) => false,
    }
}

/// Comprueba si un binario está en PATH sin lanzar `which` ni el propio binario.
pub fn has_bin(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() {
        return false;
    }
    if name.contains('/') {
        return is_executable_file(&config::expand_tilde(name));
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| is_executable_file(&dir.join(name)))
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn path_or_bin_exists(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let expanded = config::expand_tilde(trimmed);
    if expanded.is_file() || expanded.is_dir() {
        return true;
    }
    if !trimmed.contains('/') {
        return has_bin(trimmed);
    }
    false
}

fn appimage_contains(needle: &str) -> bool {
    let Some(home) = home_dir() else {
        return false;
    };
    let dir = home.join("Applications");
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    let needle = needle.to_lowercase();
    entries.flatten().any(|entry| {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        name.ends_with(".appimage") && name.contains(&needle)
    })
}

fn flatpak_has(needle: &str) -> bool {
    let needle = needle.to_lowercase();
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(home) = home_dir() {
        roots.push(home.join(".local/share/flatpak"));
    }
    roots.push(PathBuf::from("/var/lib/flatpak"));
    for root in roots {
        let apps_dir = root.join("app");
        let Ok(entries) = std::fs::read_dir(apps_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.contains(&needle) {
                return true;
            }
        }
    }
    false
}

fn find_dolphin_appimage() -> Option<PathBuf> {
    let home = home_dir()?;
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in [home.join("Applications"), home.join(".local/bin")] {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for path in entries.flatten().map(|entry| entry.path()) {
            if !path.is_file() {
                continue;
            }
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_lowercase();
            if name.ends_with(".appimage") && name.contains("dolphin") {
                found.push(path);
            }
        }
    }
    found.sort();
    found.into_iter().next()
}

pub fn discover_dolphin_ini_paths_with(
    cfg: &AppConfig,
    home: Option<&Path>,
    xdg_config: Option<&Path>,
    dolphin_userpath: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(userpath) = dolphin_userpath.filter(|p| !p.as_os_str().is_empty()) {
        candidates.push(userpath.join("Config").join("Dolphin.ini"));
    }
    if !cfg.paths.dolphin_ini.trim().is_empty() {
        candidates.push(config::expand_tilde(&cfg.paths.dolphin_ini));
    }
    if let Some(home) = home {
        let xdg_base = xdg_config
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.join(".config"));
        candidates.push(xdg_base.join("dolphin-emu").join("Dolphin.ini"));
    } else if let Some(xdg) = xdg_config {
        candidates.push(xdg.join("dolphin-emu").join("Dolphin.ini"));
    }
    if let Some(home) = home {
        candidates.push(home.join(".dolphin-emu/Config/Dolphin.ini"));
        candidates.push(
            home.join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu/Dolphin.ini"),
        );
        candidates.push(
            home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Config/Dolphin.ini"),
        );
    }

    let mut out = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    for path in candidates {
        if !path.is_file() {
            continue;
        }
        let key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            out.push(path);
        }
    }
    out
}

pub fn discover_dolphin_ini_paths(cfg: &AppConfig) -> Vec<PathBuf> {
    let home = home_dir();
    let xdg = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let userpath = std::env::var_os("DOLPHIN_EMU_USERPATH")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    discover_dolphin_ini_paths_with(
        cfg,
        home.as_deref(),
        xdg.as_deref(),
        userpath.as_deref(),
    )
}

pub fn resolve_dolphin_install(cfg: &AppConfig) -> (String, String, PathBuf) {
    let home = home_dir();
    let xdg_base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|h| h.join(".config")));
    let userpath = std::env::var_os("DOLPHIN_EMU_USERPATH")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let expanded_ini = PathBuf::from(config::expand_tilde(&cfg.paths.dolphin_ini));
    let fallback = home
        .as_ref()
        .map(|h| h.join(".config/dolphin-emu"))
        .unwrap_or_else(|| PathBuf::from("~/.config/dolphin-emu"));
    let cfg_dir = expanded_ini
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| fallback.clone());

    let mut native_candidates: Vec<PathBuf> = Vec::new();
    if let Some(userpath) = &userpath {
        native_candidates.push(userpath.join("Config"));
    }
    if let Some(parent) = expanded_ini
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        native_candidates.push(parent.to_path_buf());
    }
    if let Some(xdg) = &xdg_base {
        native_candidates.push(xdg.join("dolphin-emu"));
    }
    if let Some(home) = &home {
        native_candidates.push(home.join(".dolphin-emu/Config"));
    }
    let native_cfg_dir = native_candidates
        .iter()
        .find(|path| path.is_dir())
        .cloned()
        .unwrap_or_else(|| {
            if cfg_dir.is_dir() {
                cfg_dir.clone()
            } else {
                fallback.clone()
            }
        });

    if has_bin("dolphin-emu") {
        return ("native".to_string(), "dolphin-emu".to_string(), native_cfg_dir);
    }
    if has_bin("dolphin-emu-nogui") {
        return (
            "native".to_string(),
            "dolphin-emu-nogui".to_string(),
            native_cfg_dir,
        );
    }
    if let Some(appimage) = find_dolphin_appimage() {
        return (
            "appimage".to_string(),
            appimage.to_string_lossy().into_owned(),
            native_cfg_dir,
        );
    }
    if flatpak_has("org.DolphinEmu.dolphin-emu") {
        let mut flatpak_candidates: Vec<PathBuf> = Vec::new();
        if let Some(home) = &home {
            flatpak_candidates.push(
                home.join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu"),
            );
            flatpak_candidates.push(
                home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Config"),
            );
        }
        let xdg_fallback = xdg_base
            .as_ref()
            .map(|xdg| xdg.join("dolphin-emu"))
            .unwrap_or_else(|| fallback.clone());
        let config_dir = flatpak_candidates
            .iter()
            .find(|path| path.is_dir())
            .cloned()
            .unwrap_or_else(|| flatpak_candidates.into_iter().next().unwrap_or(xdg_fallback));
        return ("flatpak".to_string(), "flatpak".to_string(), config_dir);
    }
    ("none".to_string(), String::new(), cfg_dir)
}

pub fn upsert_dolphin_iso_path(ini: &str, dir: &str) -> String {
    let dir = dir.trim();
    let mut lines: Vec<String> = ini.lines().map(str::to_string).collect();
    let mut general_start = None;
    let mut general_end = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if general_start.is_some() && general_end.is_none() {
                general_end = Some(idx);
                break;
            }
            if trimmed.eq_ignore_ascii_case("[General]") {
                general_start = Some(idx);
            }
        }
    }
    let general_end = general_end.unwrap_or(lines.len());

    if let Some(start) = general_start {
        let mut existing: Vec<String> = Vec::new();
        let mut max_index = 0usize;
        for line in &lines[start + 1..general_end] {
            let trimmed = line.trim();
            let Some((key, value)) = trimmed.split_once('=') else {
                continue;
            };
            if let Some(index) = key
                .trim()
                .strip_prefix("ISOPath")
                .and_then(|n| n.parse::<usize>().ok())
            {
                max_index = max_index.max(index);
                let mut value = value.trim().to_string();
                if value.len() >= 2
                    && ((value.starts_with('"') && value.ends_with('"'))
                        || (value.starts_with('\'') && value.ends_with('\'')))
                {
                    value = value[1..value.len() - 1].to_string();
                }
                if !value.is_empty() && !existing.iter().any(|v| v == &value) {
                    existing.push(value);
                }
            }
        }

        let already_present = existing.iter().any(|value| value == dir);
        if !already_present {
            existing.push(dir.to_string());
        }

        let mut recursive_seen = false;
        for line in &mut lines[start + 1..general_end] {
            let trimmed = line.trim();
            let Some((key, _)) = trimmed.split_once('=') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case("RecursiveISOPaths") {
                *line = "RecursiveISOPaths = True".to_string();
                recursive_seen = true;
            }
        }

        let mut iso_paths_seen = false;
        for line in &mut lines[start + 1..general_end] {
            let trimmed = line.trim();
            let Some((key, _)) = trimmed.split_once('=') else {
                continue;
            };
            if key.trim().eq_ignore_ascii_case("ISOPaths") {
                *line = format!("ISOPaths = {}", existing.len());
                iso_paths_seen = true;
            }
        }

        let mut inserts = Vec::new();
        if !already_present {
            inserts.push(format!("ISOPath{} = {}", max_index + 1, dir));
        }
        if !iso_paths_seen {
            inserts.push(format!("ISOPaths = {}", existing.len()));
        }
        if !recursive_seen {
            inserts.push("RecursiveISOPaths = True".to_string());
        }
        for (offset, line) in inserts.into_iter().enumerate() {
            lines.insert(general_end + offset, line);
        }
    } else {
        if !lines.is_empty() && !lines.last().is_some_and(|line| line.is_empty()) {
            lines.push(String::new());
        }
        lines.push("[General]".to_string());
        lines.push(format!("ISOPath0 = {}", dir));
        lines.push("ISOPaths = 1".to_string());
        lines.push("RecursiveISOPaths = True".to_string());
    }

    let mut out = lines.join("\n");
    if ini.ends_with('\n') || !out.is_empty() {
        out.push('\n');
    }
    out
}

#[allow(dead_code)]
pub fn dolphin_easy_status(cfg: &AppConfig) -> DolphinEasyStatus {
    let (install_kind, exec_cmd, config_dir) = resolve_dolphin_install(cfg);
    let mut rom_dirs: Vec<String> = Vec::new();
    for ini_path in discover_dolphin_ini_paths(cfg) {
        let Ok(ini) = fs::read_to_string(ini_path) else {
            continue;
        };
        for dir in crate::library::parse_dolphin_iso_paths(&ini) {
            if !rom_dirs.iter().any(|existing| existing == &dir) {
                rom_dirs.push(dir);
            }
        }
    }
    DolphinEasyStatus {
        installed: matches!(install_kind.as_str(), "native" | "appimage" | "flatpak"),
        install_kind,
        exec_cmd,
        config_dir: config_dir.to_string_lossy().into_owned(),
        rom_dirs,
        flatpak_available: has_bin("flatpak"),
        game_count: crate::library::scan_dolphin(cfg).len(),
    }
}

#[allow(dead_code)]
pub async fn dolphin_easy_install(cfg: &AppConfig) -> Result<DolphinEasyStatus, String> {
    let (install_kind, _, _) = resolve_dolphin_install(cfg);
    if matches!(install_kind.as_str(), "native" | "appimage" | "flatpak") {
        return Ok(dolphin_easy_status(cfg));
    }
    if !has_bin("flatpak") {
        return Err("Flatpak no está disponible. Instala el paquete nativo 'dolphin-emu' desde tu gestor de paquetes.".to_string());
    }

    let remote = run_output("flatpak", &[
        "remote-add", "--user", "--if-not-exists", "flathub",
        "https://dl.flathub.org/repo/flathub.flatpakrepo",
    ], 60_000).await;
    let Some(remote) = remote else {
        return Err("No se pudo ejecutar flatpak remote-add (tiempo agotado)".to_string());
    };
    if !remote.status.success() {
        return Err(format!("flatpak remote-add falló: {}", String::from_utf8_lossy(&remote.stderr).trim()));
    }

    let install = run_output("flatpak", &[
        "install", "-y", "--user", "flathub", "org.DolphinEmu.dolphin-emu",
    ], 300_000).await;
    let Some(install) = install else {
        return Err("No se pudo ejecutar flatpak install (tiempo agotado)".to_string());
    };
    if !install.status.success() {
        return Err(format!("flatpak install falló: {}", String::from_utf8_lossy(&install.stderr).trim()));
    }
    Ok(dolphin_easy_status(cfg))
}

#[allow(dead_code)]
pub async fn dolphin_add_rom_dir(cfg: &AppConfig, dir_path: &str) -> Result<DolphinEasyStatus, String> {
    let expanded = config::expand_tilde(dir_path);
    let canonical = fs::canonicalize(expanded)
        .map_err(|e| format!("No se pudo acceder al directorio ROM: {e}"))?;
    if !canonical.is_dir() {
        return Err("La ruta ROM no es un directorio".to_string());
    }

    let (_, _, config_dir) = resolve_dolphin_install(cfg);
    fs::create_dir_all(&config_dir)
        .map_err(|e| format!("No se pudo crear el directorio de configuración: {e}"))?;
    let ini_path = config_dir.join("Dolphin.ini");
    let ini = fs::read_to_string(&ini_path).unwrap_or_default();
    let updated = upsert_dolphin_iso_path(&ini, &canonical.to_string_lossy());

    if ini_path.is_file() {
        let backup = config_dir.join("Dolphin.ini.bak-sane");
        if !backup.exists() {
            fs::copy(&ini_path, &backup)
                .map_err(|e| format!("No se pudo crear el backup: {e}"))?;
        }
    }

    let tmp_path = config_dir.join("Dolphin.ini.tmp");
    fs::write(&tmp_path, updated)
        .map_err(|e| format!("No se pudo escribir Dolphin.ini: {e}"))?;
    if let Err(e) = fs::rename(&tmp_path, &ini_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("No se pudo guardar Dolphin.ini: {e}"));
    }

    let (install_kind, _, _) = resolve_dolphin_install(cfg);
    if install_kind == "flatpak" {
        let filesystem = format!("--filesystem={}:ro", canonical.to_string_lossy());
        let override_result = run_output("flatpak", &[
            "override", "--user", filesystem.as_str(), "org.DolphinEmu.dolphin-emu",
        ], 15_000).await;
        let Some(override_result) = override_result else {
            return Err("No se pudo ejecutar flatpak override (tiempo agotado)".to_string());
        };
        if !override_result.status.success() {
            return Err(format!("flatpak override falló: {}", String::from_utf8_lossy(&override_result.stderr).trim()));
        }
    }
    Ok(dolphin_easy_status(cfg))
}

fn cmd_exists(cmd: &[String]) -> bool {
    let Some(first) = cmd.iter().find(|part| !part.trim().is_empty()) else {
        return false;
    };
    path_or_bin_exists(first)
}

fn detect_integration_detail(id: &str, cfg: &AppConfig) -> Option<&'static str> {
    match id {
        "steam" => {
            if has_bin("steam") {
                Some("PATH")
            } else if flatpak_has("steam") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "epic" => {
            if path_or_bin_exists(&cfg.paths.epic_appimage)
                || has_bin("epicgameslauncher")
            {
                Some("config")
            } else if appimage_contains("epic") {
                Some("~/Applications")
            } else {
                None
            }
        }
        "heroic" => {
            if has_bin("heroic") {
                Some("PATH")
            } else if appimage_contains("heroic") {
                Some("~/Applications")
            } else if flatpak_has("heroic") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "dolphin" => {
            if has_bin("dolphin-emu") || has_bin("dolphin-emu-nogui") {
                Some("PATH")
            } else if flatpak_has("org.DolphinEmu.dolphin-emu") {
                Some("Flatpak")
            } else if config::expand_tilde(&cfg.paths.dolphin_ini).is_file() {
                Some("config")
            } else {
                None
            }
        }
        "sanerec" => {
            if path_or_bin_exists(&cfg.paths.sanerec_bin) || has_bin("sane-rec") {
                Some("PATH")
            } else {
                None
            }
        }
        "vesktop" => {
            if path_or_bin_exists(&cfg.paths.vesktop_bin) || has_bin("vesktop") {
                Some("PATH")
            } else if flatpak_has("vesktop") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "sunshine" => {
            if has_bin("sunshine") {
                Some("PATH")
            } else if appimage_contains("sunshine") {
                Some("~/Applications")
            } else if flatpak_has("sunshine") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "tailscale" => {
            if has_bin("tailscale") {
                Some("PATH")
            } else {
                None
            }
        }
        "pepomote" => {
            if path_or_bin_exists(&cfg.paths.pepomote_bin)
                || has_bin("PepoMote")
                || has_bin("pepomote")
            {
                Some("config")
            } else if appimage_contains("pepomote") {
                Some("~/Applications")
            } else {
                None
            }
        }
        "vacuumtube" => {
            if has_bin("vacuumtube") || cmd_exists(&cfg.paths.vacuumtube_cmd) {
                Some("PATH")
            } else if appimage_contains("vacuumtube") {
                Some("~/Applications")
            } else if flatpak_has("vacuumtube") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "vacuumflix" => {
            if has_bin("vacuumflix") || cmd_exists(&cfg.paths.netflix_cmd) {
                Some("PATH")
            } else if appimage_contains("vacuumflix") {
                Some("~/Applications")
            } else {
                None
            }
        }
        "crunchy_deck" => {
            if has_bin("crunchy-deck") || has_bin("crunchydeck") || cmd_exists(&cfg.paths.crunchyroll_cmd) {
                Some("PATH")
            } else if appimage_contains("crunchy") {
                Some("~/Applications")
            } else {
                None
            }
        }
        "quickshell" => {
            if has_bin("quickshell") || has_bin("qs") {
                Some("PATH")
            } else {
                None
            }
        }
        "gamescope" => {
            if has_bin("gamescope") {
                Some("PATH")
            } else if flatpak_has("gamescope") {
                Some("Flatpak")
            } else {
                None
            }
        }
        "ydotool" => {
            if has_bin("ydotool") {
                Some("PATH")
            } else {
                None
            }
        }
        _ => None,
    }
}

fn integration_item(id: &str, name: &str, category: &str, hint: &str, cfg: &AppConfig) -> IntegrationItem {
    let found = detect_integration_detail(id, cfg);
    IntegrationItem {
        id: id.to_string(),
        name: name.to_string(),
        category: category.to_string(),
        installed: found.is_some(),
        detail: match found {
            Some(src) => format!("Detectado en {src}"),
            None => "No detectado".to_string(),
        },
        hint: hint.to_string(),
    }
}

pub async fn detect_environment(cfg: &AppConfig) -> EnvironmentReport {
    let backend = modes::backend_info();
    let outputs = modes::get_outputs().await;
    let browsers: Vec<String> = ["zen-browser", "firefox", "chromium", "google-chrome", "brave", "vivaldi"]
        .into_iter()
        .filter(|name| has_bin(name))
        .map(|name| name.to_string())
        .collect();
    let music_players = spotifast::list_mpris_players().await;

    let specs: [(&str, &str, &str, &str); 15] = [
        ("steam", "Steam", "Juegos", "Librería y descargas de juegos de Steam."),
        ("epic", "Epic Games", "Juegos", "Launcher de Epic Games."),
        ("heroic", "Heroic", "Juegos", "Launcher alternativo para Epic y GOG."),
        ("dolphin", "Dolphin", "Emulación", "Emulador de GameCube y Wii."),
        ("sanerec", "sane-rec", "Captura", "Búfer de clips y grabación de partidas."),
        ("vesktop", "Vesktop", "Voz", "Cliente de voz con puente local."),
        ("sunshine", "Sunshine", "Remoto", "Servidor de streaming de juegos."),
        ("tailscale", "Tailscale", "Remoto", "VPN mesh para acceso remoto."),
        ("pepomote", "PepoMote", "Entrada", "Control remoto desde el móvil."),
        ("vacuumtube", "VacuumTube", "Multimedia", "Cliente de YouTube para TV."),
        ("vacuumflix", "VacuumFlix", "Multimedia", "Cliente de streaming para TV."),
        ("crunchy_deck", "Crunchy Deck", "Multimedia", "Cliente de Crunchyroll para TV."),
        ("quickshell", "Quickshell", "Escritorio", "Shell y panel flotante del entorno."),
        ("gamescope", "Gamescope", "Juegos", "Compositor de sesión de juego."),
        ("ydotool", "ydotool", "Sistema", "Inyección de entrada virtual."),
    ];
    let integrations = specs
        .iter()
        .map(|(id, name, category, hint)| integration_item(id, name, category, hint, cfg))
        .collect();

    let needs_wizard = !cfg.wizard_completed || !config::config_exists();
    EnvironmentReport {
        backend,
        outputs,
        browsers,
        music_players,
        integrations,
        needs_wizard,
        config_path: config::config_path().to_string_lossy().into_owned(),
        config: cfg.clone(),
    }
}

fn reject_control_chars(field: &str, value: &str) -> Result<String, String> {
    if value.chars().any(|c| c == '\r' || c == '\n' || c == '\0' || c.is_control()) {
        return Err(format!("Caracteres no permitidos en {field}"));
    }
    Ok(value.trim().to_string())
}

fn sanitize_opt_string(field: &str, value: Option<String>) -> Result<Option<String>, String> {
    match value {
        Some(v) => Ok(Some(reject_control_chars(field, &v)?)),
        None => Ok(None),
    }
}

pub fn apply_wizard_patch(cfg: &AppConfig, patch: WizardConfigPatch) -> Result<AppConfig, String> {
    let music_backend = match patch.music_backend {
        Some(backend) => {
            let backend = reject_control_chars("music_backend", &backend)?;
            if !matches!(backend.as_str(), "auto" | "spotifast" | "mpris") {
                return Err(format!("Backend de música inválido: {backend}"));
            }
            Some(backend)
        }
        None => None,
    };
    let primary = sanitize_opt_string("primary_monitor", patch.primary_monitor)?;
    let secondary = sanitize_opt_string("secondary_monitor", patch.secondary_monitor)?;
    let preferred_player = sanitize_opt_string("preferred_player", patch.preferred_player)?;
    let browser = match sanitize_opt_string("web_browser_bin", patch.web_browser_bin)? {
        Some(v) if v.is_empty() => Some(config::detect_browser()),
        other => other,
    };
    let steam_libraries = match patch.steam_libraries {
        Some(libs) => {
            let mut cleaned = Vec::with_capacity(libs.len());
            for lib in libs {
                cleaned.push(reject_control_chars("steam_libraries", &lib)?);
            }
            Some(cleaned)
        }
        None => None,
    };

    let mut next = cfg.clone();
    if let Some(v) = primary {
        next.monitors.primary = v;
    }
    if let Some(v) = secondary {
        next.monitors.secondary = v;
    }
    if let Some(v) = patch.disable_secondary_on_tv_mobile {
        next.monitors.disable_secondary_on_tv_mobile = v;
    }
    if let Some(v) = music_backend {
        next.music.backend = v;
    }
    if let Some(v) = preferred_player {
        next.music.preferred_player = v;
    }
    if let Some(v) = browser {
        next.paths.web_browser_bin = v;
    }
    if let Some(v) = steam_libraries {
        next.paths.steam_libraries = v;
    }
    if let Some(p) = patch.default_profile {
        next.default_profile = p;
    }
    next.wizard_completed = patch.wizard_completed.unwrap_or(true);
    Ok(next)
}

async fn run_output(bin: &str, args: &[&str], timeout_ms: u64) -> Option<Output> {
    let fut = tokio::process::Command::new(bin)
        .args(args)
        .stdin(Stdio::null())
        .output();
    tokio::time::timeout(Duration::from_millis(timeout_ms), fut)
        .await
        .ok()?
        .ok()
}

async fn sunshine_unit() -> Option<String> {
    for unit in ["app-dev.lizardbyte.app.Sunshine.service", "sunshine.service"] {
        if let Some(out) = run_output("systemctl", &["--user", "cat", unit], 2500).await {
            if out.status.success() {
                return Some(unit.to_string());
            }
        }
    }
    None
}

async fn pgrep_running(name: &str) -> bool {
    match run_output("pgrep", &["-x", name], 1500).await {
        Some(out) => out.status.success() && !out.stdout.is_empty(),
        None => false,
    }
}

pub async fn sunshine_status() -> SunshineStatus {
    if let Some(unit) = sunshine_unit().await {
        let running = run_output("systemctl", &["--user", "is-active", &unit], 2500)
            .await
            .map(|out| String::from_utf8_lossy(&out.stdout).trim() == "active")
            .unwrap_or(false);
        return SunshineStatus {
            installed: true,
            running,
            via_systemd: true,
            unit_name: unit,
        };
    }
    if has_bin("sunshine") {
        let running = pgrep_running("sunshine").await;
        return SunshineStatus {
            installed: true,
            running,
            via_systemd: false,
            unit_name: String::new(),
        };
    }
    SunshineStatus {
        installed: false,
        running: false,
        via_systemd: false,
        unit_name: String::new(),
    }
}

pub async fn sunshine_toggle(enable: bool) -> Result<SunshineStatus, String> {
    if let Some(unit) = sunshine_unit().await {
        let action = if enable { "start" } else { "stop" };
        let out = run_output("systemctl", &["--user", action, &unit], 8000)
            .await
            .ok_or_else(|| format!("No se pudo ejecutar systemctl {action}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("systemctl {action} falló")
            } else {
                err
            });
        }
        return Ok(sunshine_status().await);
    }
    if !has_bin("sunshine") {
        return Err("Sunshine no está instalado".to_string());
    }
    let running = pgrep_running("sunshine").await;
    if enable {
        if !running {
            let out = run_output("setsid", &["-f", "sunshine"], 4000)
                .await
                .ok_or_else(|| "No se pudo iniciar Sunshine".to_string())?;
            if !out.status.success() {
                return Err("No se pudo iniciar Sunshine".to_string());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    } else if running {
        let out = run_output("pkill", &["-TERM", "-x", "sunshine"], 3000)
            .await
            .ok_or_else(|| "No se pudo detener Sunshine".to_string())?;
        if !out.status.success() {
            return Err("No se pudo detener Sunshine".to_string());
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    Ok(sunshine_status().await)
}

pub fn parse_tailscale_status_json(raw: &str) -> TailscaleStatus {
    let mut status = TailscaleStatus {
        installed: true,
        running: false,
        online: false,
        ipv4: String::new(),
        hostname: String::new(),
        dns_name: String::new(),
        backend_state: String::new(),
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) else {
        return status;
    };
    let backend_state = value
        .get("BackendState")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    status.running = backend_state == "Running";
    status.backend_state = backend_state;
    if let Some(me) = value.get("Self") {
        status.online = me.get("Online").and_then(|v| v.as_bool()).unwrap_or(false);
        status.hostname = me
            .get("HostName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        status.dns_name = me
            .get("DNSName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end_matches('.')
            .to_string();
        let self_ips = me.get("TailscaleIPs").and_then(|v| v.as_array());
        let root_ips = value.get("TailscaleIPs").and_then(|v| v.as_array());
        if let Some(ip) = self_ips
            .into_iter()
            .flatten()
            .chain(root_ips.into_iter().flatten())
            .filter_map(|v| v.as_str())
            .find(|ip| ip.contains('.') && !ip.contains(':'))
        {
            status.ipv4 = ip.to_string();
        }
    }
    status
}

pub async fn tailscale_status() -> TailscaleStatus {
    if !has_bin("tailscale") {
        return TailscaleStatus {
            installed: false,
            running: false,
            online: false,
            ipv4: String::new(),
            hostname: String::new(),
            dns_name: String::new(),
            backend_state: String::new(),
        };
    }
    match run_output("tailscale", &["status", "--json"], 4000).await {
        Some(out) if out.status.success() => {
            parse_tailscale_status_json(&String::from_utf8_lossy(&out.stdout))
        }
        _ => TailscaleStatus {
            installed: true,
            running: false,
            online: false,
            ipv4: String::new(),
            hostname: String::new(),
            dns_name: String::new(),
            backend_state: String::new(),
        },
    }
}

fn split_exec_tokens(raw: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let mut has_token = false;
    for ch in raw.chars() {
        if escape {
            cur.push(ch);
            has_token = true;
            escape = false;
            continue;
        }
        match ch {
            '\\' if !in_single => {
                escape = true;
                has_token = true;
            }
            '\'' if !in_double => {
                in_single = !in_single;
                has_token = true;
            }
            '"' if !in_single => {
                in_double = !in_double;
                has_token = true;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if has_token {
                    tokens.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        tokens.push(cur);
    }
    tokens
}

fn clean_exec_token(token: &str) -> String {
    let mut out = token.replace("%%", "%");
    for code in ["%u", "%U", "%f", "%F", "%d", "%D", "%n", "%N", "%i", "%c", "%k", "%v", "%m"] {
        out = out.replace(code, "");
    }
    out
}

fn is_env_assignment(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !key.chars().next().is_some_and(|c| c.is_ascii_digit())
}

fn parse_exec_command(raw: &str) -> Option<String> {
    let tokens = split_exec_tokens(raw);
    let mut idx = 0;
    while idx < tokens.len() {
        let token = tokens[idx].trim();
        if token.is_empty() {
            idx += 1;
            continue;
        }
        if token == "env" || token == "/usr/bin/env" {
            idx += 1;
            while idx < tokens.len() {
                let next = tokens[idx].trim();
                if next.starts_with('-') || is_env_assignment(next) {
                    idx += 1;
                } else {
                    break;
                }
            }
            continue;
        }
        if is_env_assignment(token) {
            idx += 1;
            continue;
        }
        let cleaned = clean_exec_token(token);
        if !cleaned.is_empty() {
            return Some(cleaned);
        }
        idx += 1;
    }
    None
}

pub fn parse_desktop_game_entry(path: &Path, raw: &str) -> Option<AppCandidate> {
    let mut in_entry = false;
    let mut name = String::new();
    let mut exec = String::new();
    let mut icon = String::new();
    let mut categories = String::new();
    let mut entry_type = String::new();
    let mut no_display = false;
    let mut hidden = false;

    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = &line[1..line.len() - 1] == "Desktop Entry";
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        match key {
            "Name" if name.is_empty() => name = value.to_string(),
            "Exec" => exec = value.to_string(),
            "Icon" => icon = value.to_string(),
            "Categories" => categories = value.to_string(),
            "Type" => entry_type = value.to_string(),
            "NoDisplay" => no_display = value.eq_ignore_ascii_case("true"),
            "Hidden" => hidden = value.eq_ignore_ascii_case("true"),
            _ => {}
        }
    }

    if no_display || hidden || entry_type != "Application" || name.is_empty() {
        return None;
    }
    let is_game = categories
        .split(';')
        .map(str::trim)
        .any(|token| token == "Game");
    if !is_game {
        return None;
    }
    let command = parse_exec_command(&exec)?;
    let cover = if !icon.is_empty()
        && (icon.starts_with('/') || icon.starts_with("~/"))
    {
        let resolved = config::expand_tilde(&icon);
        if resolved.is_file() {
            Some(resolved.to_string_lossy().into_owned())
        } else {
            None
        }
    } else {
        None
    };
    let file_id = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&name)
        .to_string();
    Some(AppCandidate {
        id: format!("desktop:{file_id}"),
        title: name,
        exec: command,
        source: "desktop".to_string(),
        cover,
    })
}

fn normalize_path_key(value: &str) -> String {
    let expanded = config::expand_tilde(value.trim());
    expanded.to_string_lossy().trim_end_matches('/').to_string()
}

pub fn scan_addable_apps(cfg: &AppConfig) -> Vec<AppCandidate> {
    let mut out: Vec<AppCandidate> = Vec::new();
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut seen_execs: HashSet<String> = HashSet::new();

    let custom_titles: HashSet<String> = cfg
        .custom_games
        .iter()
        .map(|g| g.title.trim().to_lowercase())
        .collect();
    let custom_execs: HashSet<String> = cfg
        .custom_games
        .iter()
        .map(|g| normalize_path_key(&g.exec).to_lowercase())
        .collect();
    let epic_key = normalize_path_key(&cfg.paths.epic_appimage).to_lowercase();

    let mut consider = |candidate: AppCandidate| {
        if out.len() >= 40 {
            return;
        }
        let title_key = candidate.title.trim().to_lowercase();
        let exec_key = normalize_path_key(&candidate.exec).to_lowercase();
        if title_key.is_empty() || exec_key.is_empty() {
            return;
        }
        if custom_titles.contains(&title_key) || custom_execs.contains(&exec_key) {
            return;
        }
        if !epic_key.is_empty() && exec_key == epic_key {
            return;
        }
        if seen_titles.contains(&title_key) || seen_execs.contains(&exec_key) {
            return;
        }
        seen_titles.insert(title_key);
        seen_execs.insert(exec_key);
        out.push(candidate);
    };

    if let Some(home) = home_dir() {
        let apps_dir = home.join("Applications");
        if let Ok(entries) = std::fs::read_dir(&apps_dir) {
            let mut files: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| path.is_file())
                .collect();
            files.sort();
            for path in files {
                let Some(file_name) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower = file_name.to_lowercase();
                if !lower.ends_with(".appimage") {
                    continue;
                }
                if lower.contains("vacuumflix")
                    || lower.contains("crunchy")
                    || lower.contains("vacuumtube")
                {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(file_name);
                let title = stem.replace(['_', '-'], " ");
                let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
                consider(AppCandidate {
                    id: format!("appimage:{}", lower),
                    title,
                    exec: path.to_string_lossy().into_owned(),
                    source: "appimage".to_string(),
                    cover: None,
                });
            }
        }
    }

    let mut desktop_dirs: Vec<PathBuf> = Vec::new();
    if let Some(home) = home_dir() {
        desktop_dirs.push(home.join(".local/share/applications"));
    }
    desktop_dirs.push(PathBuf::from("/usr/share/applications"));
    for dir in desktop_dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().and_then(|s| s.to_str()) == Some("desktop"))
            .collect();
        files.sort();
        for path in files {
            let Ok(raw) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(candidate) = parse_desktop_game_entry(&path, &raw) {
                consider(candidate);
            }
        }
    }

    out.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.exec.cmp(&b.exec))
    });
    out.truncate(40);
    out
}

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "juego".to_string()
    } else {
        slug
    }
}

pub fn validate_and_add_custom_game(
    cfg: &AppConfig,
    game: CustomGameConfig,
) -> Result<AppConfig, String> {
    let title = reject_control_chars("title", &game.title)?;
    if title.is_empty() {
        return Err("El título no puede estar vacío".to_string());
    }
    let exec = reject_control_chars("exec", &game.exec)?;
    if exec.is_empty() {
        return Err("El comando no puede estar vacío".to_string());
    }
    let raw_id = reject_control_chars("id", &game.id)?;
    let id_body = raw_id.strip_prefix("custom:").unwrap_or(&raw_id).trim();
    let id = if id_body.is_empty() {
        format!("custom:{}", slugify(&title))
    } else {
        format!("custom:{}", slugify(id_body))
    };
    if cfg.custom_games.iter().any(|existing| existing.id == id) {
        return Err(format!("Ya existe un juego personalizado con el id {id}"));
    }
    let mut args = Vec::with_capacity(game.args.len());
    for arg in &game.args {
        args.push(reject_control_chars("args", arg)?);
    }
    let cover = match game.cover {
        Some(c) => {
            let cleaned = reject_control_chars("cover", &c)?;
            if cleaned.is_empty() {
                None
            } else {
                Some(cleaned)
            }
        }
        None => None,
    };
    let mut next = cfg.clone();
    next.custom_games.push(CustomGameConfig {
        id,
        title,
        exec,
        args,
        cover,
        use_gamescope: game.use_gamescope,
    });
    Ok(next)
}

pub fn remove_custom_game(cfg: &AppConfig, id: &str) -> Result<AppConfig, String> {
    if !id.starts_with("custom:") {
        return Err("Juego personalizado no encontrado".to_string());
    }
    let Some(pos) = cfg.custom_games.iter().position(|game| game.id == id) else {
        return Err("Juego personalizado no encontrado".to_string());
    };
    let mut next = cfg.clone();
    next.custom_games.remove(pos);
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{MonitorsConfig, MusicConfig, PathsConfig};

    fn base_cfg() -> AppConfig {
        AppConfig {
            default_mode: Default::default(),
            default_profile: Default::default(),
            monitors: MonitorsConfig::default(),
            music: MusicConfig::default(),
            paths: PathsConfig::default(),
            gamescope: Default::default(),
            custom_games: Vec::new(),
            app_overrides: Default::default(),
            steamgriddb_api_key: String::new(),
            wizard_completed: false,
        }
    }

    #[test]
    fn upsert_dolphin_iso_path_empty_ini() {
        let out = upsert_dolphin_iso_path("", "/tmp/roms");
        assert!(out.contains("[General]"));
        assert!(out.contains("ISOPath0 = /tmp/roms"));
        assert!(out.contains("ISOPaths = 1"));
        assert!(out.contains("RecursiveISOPaths = True"));
    }

    #[test]
    fn upsert_dolphin_iso_path_preserves_core() {
        let out = upsert_dolphin_iso_path("[Core]\nCPUThread = True\n", "/tmp/roms");
        assert!(out.contains("[Core]\nCPUThread = True"));
        assert!(out.contains("[General]"));
        assert!(out.contains("ISOPath0 = /tmp/roms"));
    }

    #[test]
    fn upsert_dolphin_iso_path_does_not_duplicate_existing() {
        let ini = "[General]\nISOPath0 = /tmp/roms\nISOPaths = 1\nRecursiveISOPaths = False\n[Core]\nCPUThread = True\n";
        let out = upsert_dolphin_iso_path(ini, "/tmp/roms");
        assert_eq!(out.matches("ISOPath0 = /tmp/roms").count(), 1);
        assert!(out.contains("RecursiveISOPaths = True"));
        assert!(out.contains("[Core]\nCPUThread = True"));
    }

    #[test]
    fn upsert_dolphin_iso_path_adds_second_path() {
        let ini = "[General]\nISOPath0 = /tmp/roms1\nISOPaths = 1\nRecursiveISOPaths = False\n";
        let out = upsert_dolphin_iso_path(ini, "/tmp/roms2");
        assert!(out.contains("ISOPath0 = /tmp/roms1"));
        assert!(out.contains("ISOPath1 = /tmp/roms2"));
        assert!(out.contains("ISOPaths = 2"));
        assert!(out.contains("RecursiveISOPaths = True"));
    }

    #[test]
    fn tailscale_running_v4_stopped_and_malformed() {
        let raw = r#"{
            "BackendState": "Running",
            "Self": {
                "Online": true,
                "HostName": "consola",
                "DNSName": "consola.tailnet.ts.net.",
                "TailscaleIPs": ["fd7a:115c:a1e0::1", "100.64.0.10"]
            }
        }"#;
        let st = parse_tailscale_status_json(raw);
        assert!(st.installed);
        assert!(st.running);
        assert!(st.online);
        assert_eq!(st.backend_state, "Running");
        assert_eq!(st.ipv4, "100.64.0.10");
        assert_eq!(st.hostname, "consola");
        assert_eq!(st.dns_name, "consola.tailnet.ts.net");

        let stopped = parse_tailscale_status_json(
            r#"{"BackendState":"Stopped","Self":{"Online":false,"HostName":"consola","DNSName":"consola.ts.net.","TailscaleIPs":[]}}"#,
        );
        assert!(!stopped.running);
        assert!(!stopped.online);
        assert_eq!(stopped.backend_state, "Stopped");
        assert!(stopped.ipv4.is_empty());

        let bad = parse_tailscale_status_json("{no es json");
        assert!(!bad.running);
        assert!(!bad.online);
        assert!(bad.ipv4.is_empty());
    }

    #[test]
    fn wizard_patch_valid_invalid_backend_and_newlines() {
        let cfg = base_cfg();
        let next = apply_wizard_patch(
            &cfg,
            WizardConfigPatch {
                primary_monitor: Some("DP-1".to_string()),
                secondary_monitor: Some("HDMI-A-1".to_string()),
                disable_secondary_on_tv_mobile: Some(true),
                music_backend: Some("mpris".to_string()),
                preferred_player: Some("vlc".to_string()),
                web_browser_bin: Some("firefox".to_string()),
                steam_libraries: Some(vec!["~/.local/share/Steam".to_string()]),
                wizard_completed: None,
                default_profile: None,
            },
        )
        .unwrap();
        assert_eq!(next.monitors.primary, "DP-1");
        assert_eq!(next.monitors.secondary, "HDMI-A-1");
        assert!(next.monitors.disable_secondary_on_tv_mobile);
        assert_eq!(next.music.backend, "mpris");
        assert_eq!(next.music.preferred_player, "vlc");
        assert_eq!(next.paths.web_browser_bin, "firefox");
        assert_eq!(next.paths.steam_libraries, vec!["~/.local/share/Steam"]);
        assert!(next.wizard_completed);
        assert_eq!(cfg.monitors.primary, "");

        let bad_backend = apply_wizard_patch(
            &cfg,
            WizardConfigPatch {
                primary_monitor: None,
                secondary_monitor: None,
                disable_secondary_on_tv_mobile: None,
                music_backend: Some("winamp".to_string()),
                preferred_player: None,
                web_browser_bin: None,
                steam_libraries: None,
                wizard_completed: None,
                default_profile: None,
            },
        );
        assert!(bad_backend.is_err());

        let newline = apply_wizard_patch(
            &cfg,
            WizardConfigPatch {
                primary_monitor: None,
                secondary_monitor: None,
                disable_secondary_on_tv_mobile: None,
                music_backend: Some("auto".to_string()),
                preferred_player: Some("vlc\nrm -rf".to_string()),
                web_browser_bin: None,
                steam_libraries: None,
                wizard_completed: Some(true),
                default_profile: None,
            },
        );
        assert!(newline.is_err());
    }

    #[test]
    fn desktop_entry_valid_no_display_non_game_and_field_codes() {
        let valid = "[Desktop Entry]\nType=Application\nName=Juego Demo\nExec=\"/opt/Juegos Demo/run.sh\" --fullscreen %U\nCategories=Game;ActionGame;\nIcon=/no/existe.png\n";
        let cand = parse_desktop_game_entry(Path::new("/tmp/juego-demo.desktop"), valid).unwrap();
        assert_eq!(cand.title, "Juego Demo");
        assert_eq!(cand.exec, "/opt/Juegos Demo/run.sh");
        assert_eq!(cand.source, "desktop");
        assert!(cand.cover.is_none());

        let no_display = "[Desktop Entry]\nType=Application\nName=Oculto\nExec=foo %U\nCategories=Game;\nNoDisplay=true\n";
        assert!(parse_desktop_game_entry(Path::new("/tmp/oculto.desktop"), no_display).is_none());

        let not_game = "[Desktop Entry]\nType=Application\nName=Editor\nExec=editor %f\nCategories=Utility;TextEditor;\n";
        assert!(parse_desktop_game_entry(Path::new("/tmp/editor.desktop"), not_game).is_none());

        let strip = "[Desktop Entry]\nType=Application\nName=Retro\nExec=retroarch %F\nCategories=Game;\n";
        let cand = parse_desktop_game_entry(Path::new("/tmp/retro.desktop"), strip).unwrap();
        assert_eq!(cand.exec, "retroarch");
    }

    #[test]
    fn add_and_remove_custom_game() {
        let cfg = base_cfg();
        let next = validate_and_add_custom_game(
            &cfg,
            CustomGameConfig {
                id: String::new(),
                title: "Mi Juego Favorito".to_string(),
                exec: "/usr/bin/juego".to_string(),
                args: vec!["--fullscreen".to_string()],
                cover: None,
                use_gamescope: false,
            },
        )
        .unwrap();
        assert_eq!(next.custom_games.len(), 1);
        assert_eq!(next.custom_games[0].id, "custom:mi-juego-favorito");

        let duplicate = validate_and_add_custom_game(
            &next,
            CustomGameConfig {
                id: "custom:mi-juego-favorito".to_string(),
                title: "Otro".to_string(),
                exec: "/usr/bin/otro".to_string(),
                args: Vec::new(),
                cover: None,
                use_gamescope: false,
            },
        );
        assert!(duplicate.is_err());

        let empty = validate_and_add_custom_game(
            &cfg,
            CustomGameConfig {
                id: "custom:x".to_string(),
                title: "   ".to_string(),
                exec: "/usr/bin/x".to_string(),
                args: Vec::new(),
                cover: None,
                use_gamescope: false,
            },
        );
        assert!(empty.is_err());

        let removed = remove_custom_game(&next, "custom:mi-juego-favorito").unwrap();
        assert!(removed.custom_games.is_empty());
        assert!(remove_custom_game(&next, "steam:1").is_err());
        assert_eq!(
            remove_custom_game(&next, "custom:no-existe").unwrap_err(),
            "Juego personalizado no encontrado"
        );
    }

    #[test]
    fn wizard_patch_empty_browser_resolves_auto() {
        let cfg = base_cfg();
        let next = apply_wizard_patch(
            &cfg,
            WizardConfigPatch {
                primary_monitor: None,
                secondary_monitor: None,
                disable_secondary_on_tv_mobile: None,
                music_backend: None,
                preferred_player: None,
                web_browser_bin: Some("   ".to_string()),
                steam_libraries: None,
                wizard_completed: Some(true),
                default_profile: None,
            },
        )
        .unwrap();
        assert!(!next.paths.web_browser_bin.is_empty());
        assert_eq!(next.paths.web_browser_bin, config::detect_browser());
    }

    #[test]
    fn wizard_patch_applies_default_profile() {
        let cfg = base_cfg();
        let next = apply_wizard_patch(
            &cfg,
            WizardConfigPatch {
                primary_monitor: None,
                secondary_monitor: None,
                disable_secondary_on_tv_mobile: None,
                music_backend: None,
                preferred_player: None,
                web_browser_bin: None,
                steam_libraries: None,
                wizard_completed: None,
                default_profile: Some(crate::types::GamingProfile::Tv),
            },
        )
        .unwrap();
        assert_eq!(next.default_profile, crate::types::GamingProfile::Tv);
    }

    #[test]
    fn tailscale_falls_back_to_root_ips() {
        let raw = r#"{
            "BackendState": "Running",
            "TailscaleIPs": ["fd7a::1", "100.77.88.99"],
            "Self": {
                "Online": true,
                "HostName": "nodo",
                "DNSName": "nodo.ts.net."
            }
        }"#;
        let st = parse_tailscale_status_json(raw);
        assert_eq!(st.ipv4, "100.77.88.99");
        assert!(st.running && st.online);
    }

    #[test]
    fn custom_game_rejects_control_chars_in_args_and_cover() {
        let cfg = base_cfg();
        assert!(validate_and_add_custom_game(
            &cfg,
            CustomGameConfig {
                id: String::new(),
                title: "Juego".to_string(),
                exec: "/usr/bin/juego".to_string(),
                args: vec!["--ok\nbad".to_string()],
                cover: None,
                use_gamescope: false,
            }
        )
        .is_err());
        assert!(validate_and_add_custom_game(
            &cfg,
            CustomGameConfig {
                id: String::new(),
                title: "Juego".to_string(),
                exec: "/usr/bin/juego".to_string(),
                args: vec![],
                cover: Some("/tmp/a\rb.png".to_string()),
                use_gamescope: false,
            }
        )
        .is_err());
        let ok = validate_and_add_custom_game(
            &cfg,
            CustomGameConfig {
                id: String::new(),
                title: "Juego Limpio".to_string(),
                exec: "/usr/bin/juego".to_string(),
                args: vec!["--flag".to_string()],
                cover: Some("   ".to_string()),
                use_gamescope: false,
            },
        )
        .unwrap();
        assert!(ok.custom_games[0].cover.is_none());
    }

    #[test]
    fn discover_dolphin_ini_paths_finds_and_deduplicates() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "sane-console-dolphin-ini-{}-{}",
            std::process::id(),
            nanos
        ));
        let home = root.join("home");
        let xdg = root.join("xdg");
        let userpath = root.join("userpath");

        let write_ini = |path: &Path| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "[General]\n").unwrap();
        };
        let user_ini = userpath.join("Config/Dolphin.ini");
        let legacy_ini = home.join(".dolphin-emu/Config/Dolphin.ini");
        let xdg_ini = xdg.join("dolphin-emu/Dolphin.ini");
        let flatpak_ini = home
            .join(".var/app/org.DolphinEmu.dolphin-emu/config/dolphin-emu/Dolphin.ini");
        let flatpak_legacy_ini =
            home.join(".var/app/org.DolphinEmu.dolphin-emu/data/dolphin-emu/Config/Dolphin.ini");
        for path in [
            &user_ini,
            &legacy_ini,
            &xdg_ini,
            &flatpak_ini,
            &flatpak_legacy_ini,
        ] {
            write_ini(path);
        }

        let mut cfg = base_cfg();
        cfg.paths.dolphin_ini = legacy_ini.to_string_lossy().into_owned();

        let found =
            discover_dolphin_ini_paths_with(&cfg, Some(&home), Some(&xdg), Some(&userpath));
        assert_eq!(
            found,
            vec![
                user_ini,
                legacy_ini,
                xdg_ini,
                flatpak_ini,
                flatpak_legacy_ini,
            ]
        );

        let _ = fs::remove_dir_all(&root);
    }
}
