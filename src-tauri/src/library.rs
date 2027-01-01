use crate::types::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Expande un `~` inicial usando `$HOME`.
pub fn expand_tilde(path: &str) -> String {
    if path == "~" {
        return std::env::var("HOME").unwrap_or_else(|_| path.to_string());
    }
    if let Some(rest) = path.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return format!("{}/{}", home.trim_end_matches('/'), rest);
        }
    }
    path.to_string()
}

fn vdf_tokens(content: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next() {
                    Some('"') => token.push('"'),
                    Some('\\') => token.push('\\'),
                    Some(other) => {
                        token.push('\\');
                        token.push(other);
                    }
                    None => token.push('\\'),
                },
                '"' => break,
                _ => token.push(ch),
            }
        }
        tokens.push(token);
    }
    tokens
}

/// Devuelve el valor del primer par `"key" "value"` del VDF.
pub fn parse_vdf_value(content: &str, key: &str) -> Option<String> {
    let tokens = vdf_tokens(content);
    tokens
        .windows(2)
        .find(|pair| pair[0].eq_ignore_ascii_case(key))
        .map(|pair| pair[1].clone())
}

/// Extrae todos los `"path"` de `libraryfolders.vdf`.
pub fn parse_steam_library_paths(vdf_content: &str) -> Vec<String> {
    let tokens = vdf_tokens(vdf_content);
    tokens
        .windows(2)
        .filter(|pair| pair[0].eq_ignore_ascii_case("path"))
        .map(|pair| pair[1].clone())
        .collect()
}

/// Herramientas de Steam (runtimes, Proton, redistribuibles, bandas sonoras, SDKs).
pub fn is_steam_tool(name: &str, app_id: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    app_id == "228980"
        || lower.contains("steam linux runtime")
        || lower.starts_with("proton ")
        || lower == "proton"
        || lower.contains("steamworks")
        || lower.contains("dedicated server")
        || lower.contains("soundtrack")
        || lower == "lepton"
        || lower.ends_with(" sdk")
        || lower.contains("redistributable")
}

/// Busca portada y hero en la caché de carátulas de Steam.
/// Soporta el formato clásico (`<appid>/library_600x900.jpg`) y el de
/// subcarpetas hash (`<appid>/<hash>/library_capsule.jpg`).
pub fn find_steam_cover(steam_root: &Path, app_id: &str) -> (Option<String>, Option<String>) {
    let dir = steam_root
        .join("appcache")
        .join("librarycache")
        .join(app_id);
    let mut cover: Option<PathBuf> = None;
    let mut hero: Option<PathBuf> = None;

    for name in ["library_600x900.jpg", "header.jpg"] {
        let candidate = dir.join(name);
        if candidate.is_file() {
            cover = Some(candidate);
            break;
        }
    }
    let candidate = dir.join("library_hero.jpg");
    if candidate.is_file() {
        hero = Some(candidate);
    }

    let mut subdirs: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    subdirs.sort();

    if cover.is_none() {
        for sub in &subdirs {
            let candidate = sub.join("library_capsule.jpg");
            if candidate.is_file() {
                cover = Some(candidate);
                break;
            }
        }
    }
    if cover.is_none() {
        for sub in &subdirs {
            let candidate = sub.join("library_header.jpg");
            if candidate.is_file() {
                cover = Some(candidate);
                break;
            }
        }
    }
    if hero.is_none() {
        for sub in &subdirs {
            let candidate = sub.join("library_hero.jpg");
            if candidate.is_file() {
                hero = Some(candidate);
                break;
            }
        }
    }

    let to_string = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().into_owned());
    (to_string(cover), to_string(hero))
}

/// Extrae los `ISOPathN` de la sección `[General]` de `Dolphin.ini`, ordenados por N.
pub fn parse_dolphin_iso_paths(ini_content: &str) -> Vec<String> {
    let mut in_general = false;
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut iso_paths_limit: Option<usize> = None;

    for raw_line in ini_content.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_general = line.eq_ignore_ascii_case("[General]");
            continue;
        }
        if !in_general {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.eq_ignore_ascii_case("ISOPaths") {
            if let Ok(limit) = value.trim().parse::<usize>() {
                iso_paths_limit = Some(limit);
            }
            continue;
        }
        let Some(index) = key
            .strip_prefix("ISOPath")
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let mut value = value.trim().to_string();
        if value.len() >= 2
            && ((value.starts_with('"') && value.ends_with('"'))
                || (value.starts_with('\'') && value.ends_with('\'')))
        {
            value = value[1..value.len() - 1].to_string();
        }
        if !value.is_empty() {
            found.push((index, value));
        }
    }

    found.sort_by_key(|(index, _)| *index);
    found
        .into_iter()
        .filter(|(index, _)| iso_paths_limit.map_or(true, |limit| *index < limit))
        .map(|(_, path)| path)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DolphinRomMeta {
    pub platform: &'static str,
    pub game_id: Option<String>,
    pub internal_title: Option<String>,
}

fn valid_game_id(raw: &[u8]) -> Option<String> {
    let bytes = raw.get(..6)?;
    if bytes
        .iter()
        .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        Some(String::from_utf8_lossy(bytes).into_owned())
    } else {
        None
    }
}

fn clean_cstr(raw: &[u8]) -> Option<String> {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let text = String::from_utf8_lossy(&raw[..end]).trim().to_string();
    if text.is_empty() || text.chars().all(|c| c.is_control()) {
        None
    } else {
        Some(text)
    }
}

pub fn extract_dolphin_rom_meta(path: &Path) -> DolphinRomMeta {
    use std::io::Read;

    let mut buf = [0u8; 0x1080];
    let mut len = 0usize;
    if let Ok(mut file) = fs::File::open(path) {
        while len < buf.len() {
            match file.read(&mut buf[len..]) {
                Ok(0) => break,
                Ok(n) => len += n,
                Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    }
    let buf = &buf[..len];

    if len >= 0x20 {
        let wii_magic = buf[0x18..0x1C] == [0x5D, 0x1C, 0x9E, 0xA3];
        let gc_magic = buf[0x1C..0x20] == [0xC2, 0x33, 0x9F, 0x3D];
        if wii_magic || gc_magic {
            return DolphinRomMeta {
                platform: if wii_magic { "wii" } else { "gc" },
                game_id: valid_game_id(&buf[0..6]),
                internal_title: if len >= 0x60 {
                    clean_cstr(&buf[0x20..0x60])
                } else {
                    None
                },
            };
        }
    }

    if len >= 0x4C && (&buf[0..4] == b"RVZ\x01" || &buf[0..4] == b"WIA\x01") {
        let format_type = u32::from_be_bytes([buf[0x48], buf[0x49], buf[0x4A], buf[0x4B]]);
        let mut platform = match format_type {
            1 => Some("gc"),
            2 => Some("wii"),
            _ => None,
        };
        if platform.is_none() && len >= 0x78 {
            if buf[0x70..0x74] == [0x5D, 0x1C, 0x9E, 0xA3] {
                platform = Some("wii");
            } else if buf[0x74..0x78] == [0xC2, 0x33, 0x9F, 0x3D] {
                platform = Some("gc");
            }
        }
        if let Some(platform) = platform {
            return DolphinRomMeta {
                platform,
                game_id: if len >= 0x5E {
                    valid_game_id(&buf[0x58..0x5E])
                } else {
                    None
                },
                internal_title: if len > 0x78 {
                    clean_cstr(&buf[0x78..len.min(0xB8)])
                } else {
                    None
                },
            };
        }
    }

    if len >= 0x260 && &buf[0..4] == b"WBFS" {
        let hd_sector_shift = buf[8];
        if (9..=12).contains(&hd_sector_shift) {
            let off = 1usize << hd_sector_shift;
            if off + 0x60 <= len {
                return DolphinRomMeta {
                    platform: "wii",
                    game_id: valid_game_id(&buf[off..off + 6]),
                    internal_title: clean_cstr(&buf[off + 0x20..off + 0x60]),
                };
            }
        }
    }

    if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
        match ext.to_ascii_lowercase().as_str() {
            "wbfs" | "wad" => {
                return DolphinRomMeta {
                    platform: "wii",
                    game_id: None,
                    internal_title: None,
                };
            }
            "gcm" => {
                return DolphinRomMeta {
                    platform: "gc",
                    game_id: None,
                    internal_title: None,
                };
            }
            _ => {}
        }
    }

    let lower = path.to_string_lossy().to_ascii_lowercase();
    let platform = if lower.contains("gamecube")
        || lower.contains("/gc/")
        || lower.contains("(gc)")
        || lower.contains("[gc]")
    {
        "gc"
    } else {
        "wii"
    };
    DolphinRomMeta {
        platform,
        game_id: None,
        internal_title: None,
    }
}

#[cfg(test)]
pub fn classify_dolphin_rom(path: &Path) -> &'static str {
    extract_dolphin_rom_meta(path).platform
}

fn is_game_id_title(value: &str) -> bool {
    value.len() == 6
        && value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
}

pub fn clean_rom_title(stem: &str, internal_title: Option<&str>) -> String {
    let mut cleaned = String::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    for ch in stem.chars() {
        match ch {
            '(' => {
                paren_depth += 1;
                continue;
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                continue;
            }
            '[' => {
                bracket_depth += 1;
                continue;
            }
            ']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                continue;
            }
            _ => {}
        }
        if paren_depth == 0 && bracket_depth == 0 {
            cleaned.push(if ch == '_' { ' ' } else { ch });
        }
    }
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if !cleaned.is_empty() && !is_game_id_title(&cleaned) {
        return cleaned;
    }
    if let Some(title) = internal_title {
        let normalized = title
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>();
        let normalized = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
        if !normalized.is_empty() {
            return normalized;
        }
    }
    stem.to_string()
}

pub fn parse_dolphin_recursive_mode(ini: &str) -> Option<bool> {
    let mut in_general = false;
    for raw_line in ini.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_general = line.eq_ignore_ascii_case("[General]");
            continue;
        }
        if !in_general {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("RecursiveISOPaths") {
            return Some(value.trim().eq_ignore_ascii_case("true"));
        }
    }
    None
}

#[cfg(test)]
pub fn parse_dolphin_recursive(ini: &str) -> bool {
    parse_dolphin_recursive_mode(ini) == Some(true)
}

pub fn standard_dolphin_rom_dirs(home: &Path) -> Vec<PathBuf> {
    const RELATIVE: [&str; 16] = [
        "Emulation/roms/wii",
        "Emulation/roms/gc",
        "Emulation/roms/gamecube",
        "retrodeck/roms/wii",
        "retrodeck/roms/gc",
        "retrodeck/roms/gamecube",
        "ROMs/Wii",
        "ROMs/GameCube",
        "ROMs/wii",
        "ROMs/gc",
        "Games/Wii",
        "Games/GameCube",
        "Games/Dolphin",
        "Juegos/Wii",
        "Juegos/GameCube",
        "Juegos/Dolphin",
    ];
    RELATIVE
        .iter()
        .map(|rel| home.join(rel))
        .filter(|path| path.is_dir())
        .collect()
}

fn is_steam_manifest(name: &str) -> bool {
    name.starts_with("appmanifest_") && name.ends_with(".acf")
}

/// Escanea Steam: `cfg.paths.steam_libraries`, los `libraryfolders.vdf` de cada
/// una y los `appmanifest_*.acf` de cada `steamapps`.
pub fn scan_steam(cfg: &AppConfig) -> Vec<GameEntry> {
    let configured: Vec<PathBuf> = cfg
        .paths
        .steam_libraries
        .iter()
        .map(|p| PathBuf::from(expand_tilde(p)))
        .collect();

    let mut libraries: Vec<PathBuf> = Vec::new();
    let push_library = |path: PathBuf, list: &mut Vec<PathBuf>| {
        if !path.as_os_str().is_empty() && !list.contains(&path) {
            list.push(path);
        }
    };

    for root in &configured {
        push_library(root.clone(), &mut libraries);
        for relative in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            if let Ok(content) = fs::read_to_string(root.join(relative)) {
                for path in parse_steam_library_paths(&content) {
                    push_library(PathBuf::from(expand_tilde(&path)), &mut libraries);
                }
            }
        }
    }

    // Las carátulas suelen vivir en la instalación principal de Steam.
    let cover_root = configured
        .iter()
        .find(|p| p.is_dir())
        .or_else(|| libraries.iter().find(|p| p.is_dir()))
        .cloned()
        .unwrap_or_default();

    let mut games = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for library in &libraries {
        let Ok(entries) = fs::read_dir(library.join("steamapps")) else {
            continue;
        };
        let mut manifests: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.file_name()
                    .and_then(|n| n.to_str())
                    .map(is_steam_manifest)
                    .unwrap_or(false)
            })
            .collect();
        manifests.sort();

        for manifest in manifests {
            let Ok(content) = fs::read_to_string(&manifest) else {
                continue;
            };
            let (Some(app_id), Some(title)) = (
                parse_vdf_value(&content, "appid"),
                parse_vdf_value(&content, "name"),
            ) else {
                continue;
            };
            if title.trim().is_empty()
                || is_steam_tool(&title, &app_id)
                || !seen.insert(app_id.clone())
            {
                continue;
            }

            let (mut cover, mut hero) = find_steam_cover(library, &app_id);
            if cover.is_none() || hero.is_none() {
                let (fallback_cover, fallback_hero) = find_steam_cover(&cover_root, &app_id);
                if cover.is_none() {
                    cover = fallback_cover;
                }
                if hero.is_none() {
                    hero = fallback_hero;
                }
            }

            games.push(GameEntry {
                id: format!("steam:{}", app_id),
                title,
                source: GameSource::Steam,
                exec: "steam".to_string(),
                args: vec!["-silent".to_string(), "-applaunch".to_string(), app_id.clone()],
                cover,
                hero,
                installed: true,
                use_gamescope: false,
                app_id: Some(app_id),
                rom_path: None,
                last_played: None,
                favorite: false,
                platform: None,
            });
        }
    }

    games.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
    games
}

fn has_rom_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "rvz" | "iso" | "wbfs" | "gcm" | "ciso" | "wad" | "wia"
            )
        })
        .unwrap_or(false)
}

fn scan_dolphin_directory(
    dir: &Path,
    recursive: bool,
    max_depth: usize,
    depth: usize,
    visited: &mut HashSet<PathBuf>,
) -> Vec<PathBuf> {
    let Ok(canonical) = dir.canonicalize() else {
        return Vec::new();
    };
    if !canonical.is_dir() || !visited.insert(canonical.clone()) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(&canonical) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && has_rom_extension(&path) {
            files.push(path);
        } else if recursive && depth < max_depth && path.is_dir() {
            files.extend(scan_dolphin_directory(
                &path,
                true,
                max_depth,
                depth + 1,
                visited,
            ));
        }
    }
    files
}

pub fn scan_dolphin_with_roots(
    ini_paths: &[PathBuf],
    extra_dirs: &[PathBuf],
    install_kind: &str,
    exec_cmd: &str,
) -> Vec<GameEntry> {
    let window_tracking = crate::modes::supports_window_tracking();
    let mut files_to_scan: Vec<PathBuf> = Vec::new();

    for ini_path in ini_paths {
        let Ok(ini_content) = fs::read_to_string(ini_path) else {
            continue;
        };
        let max_depth = match parse_dolphin_recursive_mode(&ini_content) {
            Some(true) => 4,
            None => 2,
            Some(false) => 0,
        };
        for raw_path in parse_dolphin_iso_paths(&ini_content) {
            let path = PathBuf::from(expand_tilde(&raw_path));
            if path.is_file() {
                if has_rom_extension(&path) {
                    files_to_scan.push(path);
                }
            } else {
                let mut visited: HashSet<PathBuf> = HashSet::new();
                files_to_scan.extend(scan_dolphin_directory(
                    &path,
                    max_depth > 0,
                    max_depth,
                    0,
                    &mut visited,
                ));
            }
        }
    }

    if install_kind != "none" {
        for dir in extra_dirs {
            let mut visited: HashSet<PathBuf> = HashSet::new();
            files_to_scan.extend(scan_dolphin_directory(dir, true, 3, 0, &mut visited));
        }
    }

    let mut games = Vec::new();
    let mut seen_canonical: HashSet<PathBuf> = HashSet::new();
    let mut seen_ids: HashSet<String> = HashSet::new();

    for file in files_to_scan {
        let canonical = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !seen_canonical.insert(canonical) {
            continue;
        }
        let Some(filename) = file.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let id = format!("dolphin:{}", filename);
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let meta = extract_dolphin_rom_meta(&file);
        let title = clean_rom_title(stem, meta.internal_title.as_deref());
        let rom_path = file.to_string_lossy().into_owned();
        let (exec, mut args) = match install_kind {
            "flatpak" => (
                "flatpak".to_string(),
                vec![
                    "run".to_string(),
                    "org.DolphinEmu.dolphin-emu".to_string(),
                    "-b".to_string(),
                    "-e".to_string(),
                ],
            ),
            "appimage" => (exec_cmd.to_string(), vec!["-b".to_string(), "-e".to_string()]),
            _ => (
                if exec_cmd.is_empty() {
                    "dolphin-emu"
                } else {
                    exec_cmd
                }
                .to_string(),
                vec!["-b".to_string(), "-e".to_string()],
            ),
        };
        args.extend(dolphin_fullscreen_args(&rom_path, window_tracking));
        games.push(GameEntry {
            id,
            title,
            source: GameSource::Dolphin,
            exec,
            args,
            cover: None,
            hero: None,
            installed: true,
            use_gamescope: false,
            app_id: meta.game_id,
            rom_path: Some(rom_path),
            last_played: None,
            favorite: false,
            platform: Some(meta.platform.to_string()),
        });
    }

    games.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
    });
    games
}

fn dolphin_fullscreen_args(rom_path: &str, window_tracking: bool) -> Vec<String> {
    vec![
        rom_path.to_string(),
        "-C".to_string(),
        if window_tracking {
            "Dolphin.Display.Fullscreen=False".to_string()
        } else {
            "Dolphin.Display.Fullscreen=True".to_string()
        },
        "-C".to_string(),
        "Graphics.Settings.BorderlessFullscreen=True".to_string(),
        "-C".to_string(),
        "Dolphin.Interface.ConfirmStop=False".to_string(),
    ]
}

/// Escanea los ISOs configurados en `Dolphin.ini`.
pub fn scan_dolphin(cfg: &AppConfig) -> Vec<GameEntry> {
    let (install_kind, exec_cmd, _config_dir) =
        crate::system_extras::resolve_dolphin_install(cfg);
    let ini_paths = crate::system_extras::discover_dolphin_ini_paths(cfg);
    let extra_dirs = std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .map(|home| standard_dolphin_rom_dirs(&home))
        .unwrap_or_default();
    scan_dolphin_with_roots(&ini_paths, &extra_dirs, &install_kind, &exec_cmd)
}

fn first_existing_image(base: &Path, stem: &str) -> Option<String> {
    for ext in ["jpg", "jpeg", "png", "webp"] {
        let p = base.join(format!("{stem}.{ext}"));
        if p.is_file() {
            return Some(p.to_string_lossy().into_owned());
        }
    }
    None
}

struct Eglv2Install {
    namespace: Option<String>,
    item_id: String,
    artifact_id: Option<String>,
}

fn is_safe_epic_id_part(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

impl Eglv2Install {
    fn launch_app_id(&self) -> Option<String> {
        let ns = self.namespace.as_deref()?;
        let art = self.artifact_id.as_deref()?;
        if is_safe_epic_id_part(ns)
            && is_safe_epic_id_part(&self.item_id)
            && is_safe_epic_id_part(art)
        {
            Some(format!("{ns}:{}:{art}", self.item_id))
        } else {
            None
        }
    }

    fn launch_uri(&self) -> Option<String> {
        self.launch_app_id()
            .map(|id| format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"))
    }
}

fn find_eglv2_install(
    eglv2_dir: &Path,
    game_name: &str,
    game_dir: Option<&Path>,
) -> Option<Eglv2Install> {
    let raw = fs::read_to_string(eglv2_dir.join("installations.jsonl")).ok()?;
    let target_dir = game_dir.map(|d| d.to_string_lossy().into_owned());
    let target_name = game_name.to_ascii_lowercase();
    let mut matched: Option<Eglv2Install> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) else {
            continue;
        };
        let Some(item_id) = val
            .get("itemId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let dir_match = match (&target_dir, val.get("dir").and_then(|v| v.as_str())) {
            (Some(t), Some(d)) => d.trim_end_matches('/') == t.trim_end_matches('/'),
            _ => false,
        };
        let art_match = val
            .get("artifactId")
            .and_then(|v| v.as_str())
            .map(|a| a.eq_ignore_ascii_case(&target_name))
            .unwrap_or(false);
        if dir_match || art_match {
            matched = Some(Eglv2Install {
                namespace: val
                    .get("namespace")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                item_id: item_id.to_string(),
                artifact_id: val
                    .get("artifactId")
                    .and_then(|v| v.as_str())
                    .map(String::from),
            });
        }
    }
    matched
}

fn pick_key_image(key_images: &[serde_json::Value], priority: &[&str]) -> Option<String> {
    for want in priority {
        for img in key_images {
            if img.get("type").and_then(|v| v.as_str()) == Some(*want) {
                if let Some(url) = img.get("url").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

/// Busca carátula y hero para juegos de Epic Games usando EGLv2, Heroic o la carpeta local.
pub fn find_epic_art_in(
    eglv2_dir: &Path,
    heroic_dir: &Path,
    game_name: &str,
    game_dir: Option<&Path>,
) -> (Option<String>, Option<String>) {
    let mut cover: Option<String> = None;
    let mut hero: Option<String> = None;

    // 1) EGLv2 installations.jsonl -> catalog-cache.json
    if let Some(item_id) =
        find_eglv2_install(eglv2_dir, game_name, game_dir).map(|i| i.item_id)
    {
        if let Ok(raw) = fs::read_to_string(eglv2_dir.join("cache/prod/catalog-cache.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(imgs) = val
                    .get("items")
                    .and_then(|it| it.get(&item_id))
                    .and_then(|entry| entry.get("item"))
                    .and_then(|item| item.get("keyImages"))
                    .and_then(|arr| arr.as_array())
                {
                    cover = pick_key_image(
                        imgs,
                        &[
                            "DieselGameBoxTall",
                            "OfferImageTall",
                            "Featured",
                            "Thumbnail",
                            "DieselGameBox",
                        ],
                    );
                    hero = pick_key_image(
                        imgs,
                        &[
                            "DieselGameBox",
                            "OfferImageWide",
                            "DieselStoreFrontWide",
                            "Featured",
                        ],
                    );
                }
            }
        }
    }

    // 2) EGLv2 product-art-cache.json
    if cover.is_none() || hero.is_none() {
        let slug_target = game_name.to_ascii_lowercase().replace(' ', "-");
        if let Ok(raw) = fs::read_to_string(eglv2_dir.join("cache/prod/product-art-cache.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                if let Some(entries) = val.get("entries").and_then(|v| v.as_object()) {
                    for (key, entry) in entries {
                        let art = entry.get("art");
                        let slug = art
                            .and_then(|a| a.get("slug"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        if slug == slug_target || key.to_ascii_lowercase().ends_with(&format!(":{slug_target}")) {
                            if cover.is_none() {
                                cover = art
                                    .and_then(|a| a.get("portraitUrl").or_else(|| a.get("landscapeUrl")))
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(String::from);
                            }
                            if hero.is_none() {
                                hero = art
                                    .and_then(|a| a.get("landscapeUrl"))
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(String::from);
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    // 3) Fallback Heroic local icons & legendary_library.json
    if cover.is_none() {
        cover = first_existing_image(&heroic_dir.join("icons"), game_name);
    }
    if cover.is_none() || hero.is_none() {
        if let Ok(raw) = fs::read_to_string(heroic_dir.join("store_cache/legendary_library.json")) {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let lib = val
                    .get("library")
                    .and_then(|v| v.as_array())
                    .or_else(|| val.as_array());
                if let Some(items) = lib {
                    for item in items {
                        let title = item.get("title").and_then(|v| v.as_str()).unwrap_or("");
                        let app_name = item.get("app_name").and_then(|v| v.as_str()).unwrap_or("");
                        if title.eq_ignore_ascii_case(game_name) || app_name.eq_ignore_ascii_case(game_name) {
                            if cover.is_none() {
                                cover = item
                                    .get("art_square")
                                    .or_else(|| item.get("art_cover"))
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(String::from);
                            }
                            if hero.is_none() {
                                hero = item
                                    .get("art_cover")
                                    .and_then(|v| v.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(String::from);
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    // 4) Fallback cover local en la carpeta del juego
    if cover.is_none() {
        if let Some(dir) = game_dir {
            cover = first_existing_image(dir, "cover");
        }
    }

    (cover, hero)
}

/// Escanea Epic: el AppImage lanzador y cada subcarpeta de juegos.
pub fn scan_epic(cfg: &AppConfig) -> Vec<GameEntry> {
    let eglv2_dir = PathBuf::from(expand_tilde("~/.local/share/com.epicgames.eglv2"));
    let heroic_dir = PathBuf::from(expand_tilde("~/.config/heroic"));
    scan_epic_in(cfg, &eglv2_dir, &heroic_dir)
}

fn scan_epic_in(cfg: &AppConfig, eglv2_dir: &Path, heroic_dir: &Path) -> Vec<GameEntry> {
    let appimage = expand_tilde(&cfg.paths.epic_appimage);
    if appimage.is_empty() || !Path::new(&appimage).is_file() {
        return Vec::new();
    }

    let mut games = vec![GameEntry {
        id: "epic:launcher".to_string(),
        title: "Epic Games Launcher".to_string(),
        source: GameSource::Epic,
        exec: appimage.clone(),
        args: Vec::new(),
        cover: Some("./assets/epic-launcher.svg".to_string()),
        hero: Some("./assets/epic-hero.svg".to_string()),
        installed: true,
        use_gamescope: false,
        app_id: None,
        rom_path: None,
        last_played: None,
        favorite: false,
        platform: None,
    }];

    let games_dir = expand_tilde(&cfg.paths.epic_games_dir);
    if !games_dir.is_empty() {
        if let Ok(entries) = fs::read_dir(&games_dir) {
            let mut names: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|name| !name.starts_with('.'))
                .collect();
            names.sort_by_key(|n| n.to_ascii_lowercase());
            let base = Path::new(&games_dir);
            for name in names {
                let folder = base.join(&name);
                let install = find_eglv2_install(eglv2_dir, &name, Some(&folder));
                let app_id = install.as_ref().and_then(Eglv2Install::launch_app_id);
                let args = install
                    .as_ref()
                    .and_then(Eglv2Install::launch_uri)
                    .into_iter()
                    .collect();
                let (cover, hero) = find_epic_art_in(eglv2_dir, heroic_dir, &name, Some(&folder));
                games.push(GameEntry {
                    id: format!("epic:{}", name),
                    title: name,
                    source: GameSource::Epic,
                    exec: appimage.clone(),
                    args,
                    cover,
                    hero,
                    installed: true,
                    use_gamescope: false,
                    app_id,
                    rom_path: None,
                    last_played: None,
                    favorite: false,
                    platform: None,
                });
            }
        }
    }

    games
}

fn find_custom_cover(game_id: &str, exec_path: &str) -> Option<String> {
    let cache_covers = PathBuf::from(expand_tilde("~/.cache/sane-console/covers"));
    let sanitized = game_id.replace(':', "_").replace('/', "_");
    if let Some(found) = first_existing_image(&cache_covers, &sanitized) {
        return Some(found);
    }
    if let Some(parent) = Path::new(exec_path).parent() {
        if let Some(found) = first_existing_image(parent, "cover") {
            return Some(found);
        }
    }
    None
}

fn hero_for_custom_cover(cover: Option<&str>) -> Option<String> {
    match cover {
        Some("./assets/modrinth-cover.png") => Some("./assets/modrinth-hero.png".to_string()),
        Some("./assets/nexus-cover.png") => Some("./assets/nexus-hero.png".to_string()),
        Some("./assets/minecraft-cover.svg") => Some("./assets/minecraft-hero.svg".to_string()),
        _ => None,
    }
}

/// Convierte los juegos personalizados de la config en entradas de biblioteca
/// y auto-detecta launchers oficiales de Minecraft si están instalados.
pub fn scan_custom(cfg: &AppConfig) -> Vec<GameEntry> {
    let mut games: Vec<GameEntry> = cfg
        .custom_games
        .iter()
        .map(|game| {
            let exec = expand_tilde(&game.exec);
            let cover = game
                .cover
                .clone()
                .or_else(|| find_custom_cover(&game.id, &exec));
            let hero = hero_for_custom_cover(cover.as_deref());
            GameEntry {
                id: game.id.clone(),
                title: game.title.clone(),
                source: GameSource::Custom,
                installed: !exec.is_empty() && (Path::new(&exec).exists() || (!exec.contains('/') && crate::system_extras::has_bin(&exec))),
                exec,
                args: game.args.clone(),
                cover,
                hero,
                use_gamescope: game.use_gamescope,
                app_id: None,
                rom_path: None,
                last_played: None,
                favorite: false,
                platform: None,
            }
        })
        .collect();

    for (id, title, bin) in [
        ("custom:minecraft-launcher", "Minecraft Launcher", "/usr/bin/minecraft-launcher"),
        ("custom:prismlauncher", "Prism Launcher", "/usr/bin/prismlauncher"),
    ] {
        if Path::new(bin).is_file() && !games.iter().any(|g| g.id == id || g.exec == bin) {
            games.push(GameEntry {
                id: id.to_string(),
                title: title.to_string(),
                source: GameSource::Custom,
                installed: true,
                exec: bin.to_string(),
                args: Vec::new(),
                cover: Some("./assets/minecraft-cover.svg".to_string()),
                hero: Some("./assets/minecraft-hero.svg".to_string()),
                use_gamescope: false,
                app_id: None,
                rom_path: None,
                last_played: None,
                favorite: false,
                platform: None,
            });
        }
    }

    games
}

fn recent_games_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        return PathBuf::from(xdg)
            .join("sane-console")
            .join("recent-games.json");
    }
    PathBuf::from(expand_tilde("~/.local/share/sane-console/recent-games.json"))
}

/// Carga el historial de juegos recientes (`game_id -> unix_timestamp`) desde `path`.
pub fn load_recent_games_from(path: &Path) -> HashMap<String, u64> {
    let Ok(raw) = fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Carga el historial de juegos recientes del usuario.
pub fn load_recent_games() -> HashMap<String, u64> {
    load_recent_games_from(&recent_games_path())
}

/// Registra de forma atómica el lanzamiento de `game_id` en `path`.
/// Garantiza orden estricto aunque se lancen dos juegos dentro del mismo segundo.
pub fn record_game_played_in(path: &Path, game_id: &str) -> Result<u64, String> {
    let mut map = load_recent_games_from(path);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let max_existing = map.values().copied().max().unwrap_or(0);
    let ts = now.max(max_existing.saturating_add(1));
    map.insert(game_id.to_string(), ts);

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&map)
        .map_err(|e| format!("No se pudo serializar recientes: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))?;
    Ok(ts)
}

/// Registra el lanzamiento de `game_id` en el archivo XDG del usuario.
pub fn record_game_played(game_id: &str) -> Result<u64, String> {
    record_game_played_in(&recent_games_path(), game_id)
}

fn favorites_path() -> PathBuf {
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|s| !s.is_empty()) {
        return PathBuf::from(xdg)
            .join("sane-console")
            .join("favorites.json");
    }
    PathBuf::from(expand_tilde("~/.local/share/sane-console/favorites.json"))
}

/// Carga los juegos favoritos desde `path` (vacío si no existe o JSON inválido).
pub fn load_favorites_from(path: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

/// Carga los juegos favoritos del usuario.
pub fn load_favorites() -> Vec<String> {
    load_favorites_from(&favorites_path())
}

/// Alterna `game_id` en favoritos de `path` de forma atómica y devuelve la lista resultante.
pub fn toggle_favorite_in(path: &Path, game_id: &str) -> Result<Vec<String>, String> {
    let mut favorites = load_favorites_from(path);
    if let Some(pos) = favorites.iter().position(|id| id == game_id) {
        favorites.remove(pos);
    } else if !favorites.iter().any(|id| id == game_id) {
        favorites.push(game_id.to_string());
    }

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("No se pudo crear {}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&favorites)
        .map_err(|e| format!("No se pudo serializar favoritos: {e}"))?;
    fs::write(&tmp, json).map_err(|e| format!("No se pudo escribir {}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| format!("No se pudo guardar {}: {e}", path.display()))?;
    Ok(favorites)
}

/// Alterna `game_id` en favoritos en el archivo XDG del usuario.
pub fn toggle_favorite(game_id: &str) -> Result<Vec<String>, String> {
    toggle_favorite_in(&favorites_path(), game_id)
}

/// Ordena juegos poniendo primero los jugados más recientemente y luego A–Z global.
pub fn sort_games(games: &mut [GameEntry]) {
    games.sort_by(|a, b| {
        b.last_played
            .unwrap_or(0)
            .cmp(&a.last_played.unwrap_or(0))
            .then_with(|| {
                a.title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// Une todas las fuentes, aplica `app_overrides`, `recent` y `favorites`, y ordena reciente primero + A–Z.
pub fn scan_all_with_meta(
    cfg: &AppConfig,
    recent: &HashMap<String, u64>,
    favorites: &[String],
) -> Vec<GameEntry> {
    let mut games = Vec::new();
    games.extend(scan_steam(cfg));
    games.extend(scan_dolphin(cfg));
    games.extend(scan_epic(cfg));
    games.extend(scan_custom(cfg));

    for game in &mut games {
        if let Some(use_gamescope) = cfg.app_overrides.get(&game.id) {
            game.use_gamescope = *use_gamescope;
        }
        game.last_played = recent.get(&game.id).copied();
        game.favorite = favorites.iter().any(|id| id == &game.id);
        if game.cover.is_none() || game.hero.is_none() {
            let (cached_cover, cached_hero) = crate::artwork::cached_art_for(&game.id);
            if game.cover.is_none() {
                game.cover = cached_cover;
            }
            if game.hero.is_none() {
                game.hero = cached_hero;
            }
        }
    }

    sort_games(&mut games);
    games
}

/// Une todas las fuentes, aplica `app_overrides` y `recent`, y ordena reciente primero + A–Z.
#[cfg(test)]
pub fn scan_all_with_recent(cfg: &AppConfig, recent: &HashMap<String, u64>) -> Vec<GameEntry> {
    scan_all_with_meta(cfg, recent, &[])
}

/// Une todas las fuentes, aplica `app_overrides` y recientes del usuario, y ordena.
pub fn scan_all(cfg: &AppConfig) -> Vec<GameEntry> {
    scan_all_with_meta(cfg, &load_recent_games(), &load_favorites())
}

fn detect_native_media_in(
    configured: &[String],
    flatpak_desktops: &[PathBuf],
    apps_dir: &Path,
    appimage_needles: &[&str],
    bin_candidates: &[PathBuf],
) -> Option<(String, Vec<String>)> {
    if let Some((exec, args)) = configured.split_first() {
        return Some((expand_tilde(exec), args.to_vec()));
    }

    for desktop in flatpak_desktops {
        if !desktop.is_file() {
            continue;
        }
        if let Some(app_id) = desktop.file_stem().and_then(|s| s.to_str()) {
            return Some((
                "flatpak".to_string(),
                vec!["run".to_string(), app_id.to_string()],
            ));
        }
    }

    if apps_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(apps_dir) {
            let mut files: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file())
                .collect();
            files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
            for path in files {
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                let lower = name.to_ascii_lowercase();
                if lower.ends_with(".appimage")
                    && appimage_needles.iter().any(|needle| lower.contains(needle))
                {
                    return Some((path.to_string_lossy().into_owned(), Vec::new()));
                }
            }
        }
    }

    for candidate in bin_candidates {
        if candidate.is_file() {
            return Some((candidate.to_string_lossy().into_owned(), Vec::new()));
        }
    }

    None
}

/// Apps de medios disponibles: YouTube nativo, Crunchyroll y Netflix con
/// autodetección de clientes nativos y fallback a kiosco web.
pub fn list_media_apps_in(
    cfg: &AppConfig,
    apps_dir: &Path,
    flatpak_dirs: &[PathBuf],
    bin_dirs: &[PathBuf],
) -> Vec<MediaApp> {
    let mut apps = Vec::new();

    let web = cfg.paths.web_browser_bin.clone();
    let bin_candidates = |names: &[&str]| -> Vec<PathBuf> {
        let mut out = Vec::new();
        for name in names {
            for dir in bin_dirs {
                out.push(dir.join(name));
            }
        }
        out
    };

    // YouTube: VacuumTube (override/Flatpak/AppImage/binario) con fallback web kiosco.
    let youtube_cfg = &cfg.paths.vacuumtube_cmd;
    let youtube_desktops: Vec<PathBuf> = flatpak_dirs
        .iter()
        .map(|dir| dir.join("rocks.shy.VacuumTube.desktop"))
        .collect();
    let youtube_bins = bin_candidates(&["vacuumtube"]);
    if let Some((exec, args)) = detect_native_media_in(
        youtube_cfg,
        &youtube_desktops,
        apps_dir,
        &["vacuumtube"],
        &youtube_bins,
    ) {
        apps.push(MediaApp {
            id: "youtube".to_string(),
            title: "YouTube (VacuumTube)".to_string(),
            kind: "native".to_string(),
            exec,
            args,
            url: None,
        });
    } else {
        apps.push(MediaApp {
            id: "youtube".to_string(),
            title: "YouTube".to_string(),
            kind: "web".to_string(),
            exec: web.clone(),
            args: vec!["--kiosk".to_string(), "https://www.youtube.com/tv".to_string()],
            url: Some("https://www.youtube.com/tv".to_string()),
        });
    }

    // Crunchyroll: Crunchy Deck / crunchyroll-linux con fallback web.
    let crunchy_cfg = &cfg.paths.crunchyroll_cmd;
    let crunchy_bins = bin_candidates(&["crunchy-deck", "crunchyroll-linux"]);
    if let Some((exec, args)) = detect_native_media_in(
        crunchy_cfg,
        &[],
        apps_dir,
        &["crunchy-deck", "crunchydeck", "crunchyroll"],
        &crunchy_bins,
    ) {
        let lower = exec.to_ascii_lowercase();
        let title = if lower.contains("crunchy-deck") || lower.contains("crunchydeck") {
            "Crunchyroll (Crunchy Deck)"
        } else {
            "Crunchyroll (TV)"
        };
        apps.push(MediaApp {
            id: "crunchyroll".to_string(),
            title: title.to_string(),
            kind: "native".to_string(),
            exec,
            args,
            url: None,
        });
    } else {
        apps.push(MediaApp {
            id: "crunchyroll".to_string(),
            title: "Crunchyroll".to_string(),
            kind: "web".to_string(),
            exec: web.clone(),
            args: vec![
                "--kiosk".to_string(),
                "https://www.crunchyroll.com".to_string(),
            ],
            url: Some("https://www.crunchyroll.com".to_string()),
        });
    }

    // Netflix: VacuumFlix (Flatpak/AppImage/bin) con fallback web.
    let netflix_cfg = &cfg.paths.netflix_cmd;
    let netflix_desktops: Vec<PathBuf> = flatpak_dirs
        .iter()
        .map(|dir| dir.join("io.vacuumflix.Vacuumflix.desktop"))
        .collect();
    let netflix_bins = bin_candidates(&["vacuumflix"]);
    if let Some((exec, args)) = detect_native_media_in(
        netflix_cfg,
        &netflix_desktops,
        apps_dir,
        &["vacuumflix", "netflix-tv"],
        &netflix_bins,
    ) {
        apps.push(MediaApp {
            id: "netflix".to_string(),
            title: "Netflix (VacuumFlix)".to_string(),
            kind: "native".to_string(),
            exec,
            args,
            url: None,
        });
    } else {
        apps.push(MediaApp {
            id: "netflix".to_string(),
            title: "Netflix".to_string(),
            kind: "web".to_string(),
            exec: web,
            args: vec!["--kiosk".to_string(), "https://www.netflix.com".to_string()],
            url: Some("https://www.netflix.com".to_string()),
        });
    }

    apps
}

/// Apps de medios disponibles usando las rutas reales del sistema.
pub fn list_media_apps(cfg: &AppConfig) -> Vec<MediaApp> {
    let apps_dir = PathBuf::from(expand_tilde("~/Applications"));
    let flatpak_dirs = vec![
        PathBuf::from(expand_tilde(
            "~/.local/share/flatpak/exports/share/applications",
        )),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    let bin_dirs = vec![
        PathBuf::from(expand_tilde("~/.local/bin")),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
    ];
    list_media_apps_in(cfg, &apps_dir, &flatpak_dirs, &bin_dirs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn dolphin_fullscreen_args_follow_window_tracking() {
        let tracked = dolphin_fullscreen_args("/games/Mario.iso", true);
        assert_eq!(tracked[1], "-C");
        assert_eq!(tracked[2], "Dolphin.Display.Fullscreen=False");
        assert_eq!(tracked[4], "Graphics.Settings.BorderlessFullscreen=True");
        assert_eq!(tracked[6], "Dolphin.Interface.ConfirmStop=False");

        let standalone = dolphin_fullscreen_args("/games/Mario.iso", false);
        assert_eq!(standalone[2], "Dolphin.Display.Fullscreen=True");
        assert_eq!(standalone[4], "Graphics.Settings.BorderlessFullscreen=True");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "sane-console-{}-{}-{}",
            tag,
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"x").unwrap();
    }

    fn base_config() -> AppConfig {
        AppConfig {
            paths: PathsConfig {
                web_browser_bin: "zen".to_string(),
                vacuumtube_cmd: vec![
                    "flatpak".to_string(),
                    "run".to_string(),
                    "rocks.shy.VacuumTube".to_string(),
                ],
                ..PathsConfig::default()
            },
            gamescope: GamescopeConfig {
                default_width: 1360,
                default_height: 768,
                refresh_hz: 60,
                extra_args: Vec::new(),
            },
            ..AppConfig::default()
        }
    }

    #[test]
    fn vdf_parser_reads_pairs_and_ignores_missing_keys() {
        let vdf = r#"
"AppState"
{
    "appid"        "1091500"
    "name"         "Cyberpunk 2077"
    "installdir"   "Cyberpunk 2077"
}
"#;
        assert_eq!(parse_vdf_value(vdf, "appid").as_deref(), Some("1091500"));
        assert_eq!(
            parse_vdf_value(vdf, "name").as_deref(),
            Some("Cyberpunk 2077")
        );
        assert_eq!(parse_vdf_value(vdf, "missing"), None);
    }

    #[test]
    fn steam_library_paths_are_all_extracted() {
        let vdf = r#"
"libraryfolders"
{
    "0"
    {
        "path"        "/home/sane/.local/share/Steam"
        "apps"
        {
            "228980"      "237230777"
            "1070560"     "223012461"
        }
    }
    "1"
    {
        "path"        "/mnt/BigCabezon/SteamLibrary"
        "apps"
        {
            "71250"       "1953701331"
        }
    }
}
"#;
        assert_eq!(
            parse_steam_library_paths(vdf),
            vec![
                "/home/sane/.local/share/Steam".to_string(),
                "/mnt/BigCabezon/SteamLibrary".to_string()
            ]
        );
    }

    #[test]
    fn steam_tools_are_filtered() {
        assert!(is_steam_tool("Cualquier cosa", "228980"));
        assert!(is_steam_tool("Steam Linux Runtime 3.0 (sniper)", "1628350"));
        assert!(is_steam_tool("Steam Linux Runtime 1.0 (scout)", "1070560"));
        assert!(is_steam_tool("Proton 9.0 (Beta)", "2805730"));
        assert!(is_steam_tool("Proton Experimental", "2180100"));
        assert!(is_steam_tool(
            "Steamworks Common Redistributables",
            "228980"
        ));
        assert!(is_steam_tool("Cyberpunk 2077 Soundtrack", "999999"));
        assert!(!is_steam_tool("Cyberpunk 2077", "1091500"));
        assert!(!is_steam_tool("Counter-Strike 2", "730"));
    }

    #[test]
    fn steam_cover_classic_and_hashed_formats() {
        let root = temp_dir("covers");

        // Formato clásico completo.
        touch(&root.join("appcache/librarycache/10/library_600x900.jpg"));
        touch(&root.join("appcache/librarycache/10/library_hero.jpg"));
        let (cover, hero) = find_steam_cover(&root, "10");
        assert!(cover
            .unwrap()
            .ends_with("appcache/librarycache/10/library_600x900.jpg"));
        assert!(hero
            .unwrap()
            .ends_with("appcache/librarycache/10/library_hero.jpg"));

        // Clásico sin 600x900: fallback a header.jpg.
        touch(&root.join("appcache/librarycache/11/header.jpg"));
        let (cover, hero) = find_steam_cover(&root, "11");
        assert!(cover.unwrap().ends_with("librarycache/11/header.jpg"));
        assert!(hero.is_none());

        // Formato nuevo con subcarpeta hash.
        touch(&root.join("appcache/librarycache/570/abcdef123/library_capsule.jpg"));
        touch(&root.join("appcache/librarycache/570/abcdef123/library_hero.jpg"));
        let (cover, hero) = find_steam_cover(&root, "570");
        assert!(cover.unwrap().ends_with("abcdef123/library_capsule.jpg"));
        assert!(hero.unwrap().ends_with("abcdef123/library_hero.jpg"));

        // Nuevo sin capsule: fallback a library_header.jpg.
        touch(&root.join("appcache/librarycache/620/aabbcc/library_header.jpg"));
        let (cover, hero) = find_steam_cover(&root, "620");
        assert!(cover.unwrap().ends_with("aabbcc/library_header.jpg"));
        assert!(hero.is_none());

        // Sin caché.
        assert_eq!(find_steam_cover(&root, "999999999"), (None, None));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn dolphin_iso_paths_from_general_section() {
        let ini = r#"
[General]
ISOPath1 = /home/sane/ISOs/Segunda carpeta
ISOPaths = 2
ISOPath0 = "/home/sane/Descargas/Wii Sports"
WirelessMac = 00:17:ab:2f:31:3c
Other = algo

[NetPlay]
ISOPath5 = /no/debe/salir
"#;
        assert_eq!(
            parse_dolphin_iso_paths(ini),
            vec![
                "/home/sane/Descargas/Wii Sports".to_string(),
                "/home/sane/ISOs/Segunda carpeta".to_string()
            ]
        );
        assert!(parse_dolphin_iso_paths("").is_empty());
        assert!(parse_dolphin_iso_paths("[General]\nISOPaths = 0\n").is_empty());
    }

    #[test]
    fn classify_dolphin_rom_formats_and_heuristics() {
        let root = temp_dir("dolphin-classify");

        let iso_wii = root.join("wii.iso");
        let mut buf = vec![0u8; 128];
        buf[0x18..0x1C].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
        fs::write(&iso_wii, &buf).unwrap();
        assert_eq!(classify_dolphin_rom(&iso_wii), "wii");

        let iso_gc = root.join("gc.iso");
        let mut buf = vec![0u8; 128];
        buf[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        fs::write(&iso_gc, &buf).unwrap();
        assert_eq!(classify_dolphin_rom(&iso_gc), "gc");

        let rvz_gc = root.join("gc.rvz");
        let mut buf = vec![0u8; 128];
        buf[0..4].copy_from_slice(b"RVZ\x01");
        buf[0x48..0x4C].copy_from_slice(&1u32.to_be_bytes());
        fs::write(&rvz_gc, &buf).unwrap();
        assert_eq!(classify_dolphin_rom(&rvz_gc), "gc");

        let rvz_wii = root.join("wii.rvz");
        let mut buf = vec![0u8; 128];
        buf[0..4].copy_from_slice(b"RVZ\x01");
        buf[0x48..0x4C].copy_from_slice(&2u32.to_be_bytes());
        fs::write(&rvz_wii, &buf).unwrap();
        assert_eq!(classify_dolphin_rom(&rvz_wii), "wii");

        assert_eq!(classify_dolphin_rom(&root.join("game.wbfs")), "wii");
        assert_eq!(classify_dolphin_rom(&root.join("game.gcm")), "gc");
        assert_eq!(classify_dolphin_rom(&root.join("games/GameCube/game.iso")), "gc");
        assert_eq!(classify_dolphin_rom(&root.join("games/gc/game.iso")), "gc");
        assert_eq!(classify_dolphin_rom(&root.join("game (gc).iso")), "gc");
        assert_eq!(classify_dolphin_rom(&root.join("game [GC].iso")), "gc");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn parse_dolphin_recursive_case_insensitive_general() {
        assert!(parse_dolphin_recursive("[General]\nRecursiveISOPaths = TrUe\n"));
        assert!(!parse_dolphin_recursive("[Core]\nRecursiveISOPaths = True\n"));
        assert!(!parse_dolphin_recursive("[General]\nRecursiveISOPaths = False\n"));
    }

    #[test]
    fn parse_dolphin_iso_paths_respects_iso_paths_limit() {
        let ini = "[General]\nISOPath0 = /a\nISOPath1 = /b\nISOPath2 = /orphan\nISOPaths = 2\n";
        assert_eq!(
            parse_dolphin_iso_paths(ini),
            vec!["/a".to_string(), "/b".to_string()]
        );
        let ini_without_limit = "[General]\nISOPath2 = /c\nISOPath0 = /a\nISOPath1 = /b\n";
        assert_eq!(
            parse_dolphin_iso_paths(ini_without_limit),
            vec!["/a".to_string(), "/b".to_string(), "/c".to_string()]
        );
    }

    #[test]
    fn parse_dolphin_recursive_mode_tristate() {
        assert_eq!(
            parse_dolphin_recursive_mode("[General]\nRecursiveISOPaths = True\n"),
            Some(true)
        );
        assert_eq!(
            parse_dolphin_recursive_mode("[General]\nRecursiveISOPaths = false\n"),
            Some(false)
        );
        assert_eq!(
            parse_dolphin_recursive_mode("[Core]\nRecursiveISOPaths = True\n"),
            None
        );
        assert_eq!(
            parse_dolphin_recursive_mode("[General]\nISOPath0 = /x\n"),
            None
        );
    }

    #[test]
    fn extract_dolphin_rom_meta_rvz_iso_wbfs() {
        let root = temp_dir("dolphin-meta");
        let write = |name: &str, data: &[u8]| -> PathBuf {
            let path = root.join(name);
            fs::write(&path, data).unwrap();
            path
        };

        let mut rvz_wii = vec![0u8; 0xC0];
        rvz_wii[0..4].copy_from_slice(b"RVZ\x01");
        rvz_wii[0x48..0x4C].copy_from_slice(&2u32.to_be_bytes());
        rvz_wii[0x58..0x5E].copy_from_slice(b"SP2E01");
        rvz_wii[0x78..0x78 + 17].copy_from_slice(b"Wii Sports Resort");
        let path = write("wii_sports.rvz", &rvz_wii);
        assert_eq!(
            extract_dolphin_rom_meta(&path),
            DolphinRomMeta {
                platform: "wii",
                game_id: Some("SP2E01".to_string()),
                internal_title: Some("Wii Sports Resort".to_string()),
            }
        );

        let mut wia_gc = vec![0u8; 0xC0];
        wia_gc[0..4].copy_from_slice(b"WIA\x01");
        wia_gc[0x48..0x4C].copy_from_slice(&1u32.to_be_bytes());
        wia_gc[0x58..0x5E].copy_from_slice(b"RZTP01");
        wia_gc[0x78..0x78 + 17].copy_from_slice(b"Twilight Princess");
        let path = write("twilight.wia", &wia_gc);
        assert_eq!(
            extract_dolphin_rom_meta(&path),
            DolphinRomMeta {
                platform: "gc",
                game_id: Some("RZTP01".to_string()),
                internal_title: Some("Twilight Princess".to_string()),
            }
        );

        let mut iso_gc = vec![0u8; 0x100];
        iso_gc[0..6].copy_from_slice(b"GZLE01");
        iso_gc[0x1C..0x20].copy_from_slice(&[0xC2, 0x33, 0x9F, 0x3D]);
        iso_gc[0x20..0x20 + 10].copy_from_slice(b"Wind Waker");
        let path = write("wind_waker.iso", &iso_gc);
        assert_eq!(
            extract_dolphin_rom_meta(&path),
            DolphinRomMeta {
                platform: "gc",
                game_id: Some("GZLE01".to_string()),
                internal_title: Some("Wind Waker".to_string()),
            }
        );

        let mut iso_wii = vec![0u8; 0x100];
        iso_wii[0..6].copy_from_slice(b"RMGE01");
        iso_wii[0x18..0x1C].copy_from_slice(&[0x5D, 0x1C, 0x9E, 0xA3]);
        iso_wii[0x20..0x20 + 18].copy_from_slice(b"Super Mario Galaxy");
        let path = write("galaxy.iso", &iso_wii);
        assert_eq!(
            extract_dolphin_rom_meta(&path),
            DolphinRomMeta {
                platform: "wii",
                game_id: Some("RMGE01".to_string()),
                internal_title: Some("Super Mario Galaxy".to_string()),
            }
        );

        let mut wbfs = vec![0u8; 0x300];
        wbfs[0..4].copy_from_slice(b"WBFS");
        wbfs[8] = 9;
        let off = 1usize << 9;
        wbfs[off..off + 6].copy_from_slice(b"RSPE01");
        wbfs[off + 0x20..off + 0x20 + 10].copy_from_slice(b"Wii Sports");
        let path = write("sports.wbfs", &wbfs);
        assert_eq!(
            extract_dolphin_rom_meta(&path),
            DolphinRomMeta {
                platform: "wii",
                game_id: Some("RSPE01".to_string()),
                internal_title: Some("Wii Sports".to_string()),
            }
        );
        assert_eq!(classify_dolphin_rom(&path), "wii");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn clean_rom_title_groups_game_id_and_underscores() {
        assert_eq!(
            clean_rom_title("Super_Mario_Galaxy_(USA)_(Rev_1)", None),
            "Super Mario Galaxy"
        );
        assert_eq!(
            clean_rom_title("Wii Sports [RSPE01] (En,Fr,De,Es,It)", Some("Wii Sports")),
            "Wii Sports"
        );
        assert_eq!(
            clean_rom_title("SP2E01", Some("Wii Sports Resort")),
            "Wii Sports Resort"
        );
        assert_eq!(clean_rom_title("SP2E01", None), "SP2E01");
        assert_eq!(
            clean_rom_title("Game (Europe) (v1.02)", None),
            "Game"
        );
        assert_eq!(
            clean_rom_title("[RZTP01]", Some("Twilight Princess")),
            "Twilight Princess"
        );
    }

    #[test]
    fn scan_dolphin_with_roots_dedups_ini_and_extra_dirs() {
        let root = temp_dir("dolphin-roots");
        let roms = root.join("roms");
        let dup = root.join("dup");
        let extra = root.join("extra");
        fs::create_dir_all(&roms).unwrap();
        fs::create_dir_all(&dup).unwrap();
        fs::create_dir_all(&extra).unwrap();

        let mut rvz = vec![0u8; 0xC0];
        rvz[0..4].copy_from_slice(b"RVZ\x01");
        rvz[0x48..0x4C].copy_from_slice(&2u32.to_be_bytes());
        rvz[0x58..0x5E].copy_from_slice(b"RMKE01");
        rvz[0x78..0x78 + 14].copy_from_slice(b"Mario Kart Wii");
        let mario_name = "Mario Kart (USA).rvz";
        fs::write(roms.join(mario_name), &rvz).unwrap();
        touch(&dup.join(mario_name));
        touch(&extra.join("Extra Game (Europe).iso"));

        let ini1 = root.join("cfg1/Dolphin.ini");
        fs::create_dir_all(ini1.parent().unwrap()).unwrap();
        fs::write(
            &ini1,
            format!(
                "[General]\nISOPath0 = {}\nISOPaths = 1\nRecursiveISOPaths = True\n",
                roms.to_string_lossy()
            ),
        )
        .unwrap();
        let ini2 = root.join("cfg2/Dolphin.ini");
        fs::create_dir_all(ini2.parent().unwrap()).unwrap();
        fs::write(
            &ini2,
            format!(
                "[General]\nISOPath0 = {}\nISOPath1 = {}\nISOPaths = 2\nRecursiveISOPaths = True\n",
                roms.to_string_lossy(),
                dup.to_string_lossy()
            ),
        )
        .unwrap();

        let games = scan_dolphin_with_roots(
            &[ini1.clone(), ini2.clone()],
            &[roms.clone(), extra.clone()],
            "native",
            "dolphin-emu",
        );
        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["Extra Game", "Mario Kart"]);
        let mario = games.iter().find(|g| g.title == "Mario Kart").unwrap();
        assert_eq!(mario.id, "dolphin:Mario Kart (USA).rvz");
        assert_eq!(mario.app_id.as_deref(), Some("RMKE01"));
        assert_eq!(mario.platform.as_deref(), Some("wii"));
        assert_eq!(mario.exec, "dolphin-emu");

        let appimage = scan_dolphin_with_roots(
            &[ini1.clone()],
            &[],
            "appimage",
            "/opt/Dolphin.AppImage",
        );
        assert_eq!(appimage.len(), 1);
        assert_eq!(appimage[0].exec, "/opt/Dolphin.AppImage");

        let flatpak = scan_dolphin_with_roots(&[ini1.clone()], &[], "flatpak", "flatpak");
        assert_eq!(flatpak.len(), 1);
        assert_eq!(flatpak[0].exec, "flatpak");
        assert_eq!(
            flatpak[0].args[0..4],
            [
                "run".to_string(),
                "org.DolphinEmu.dolphin-emu".to_string(),
                "-b".to_string(),
                "-e".to_string()
            ]
        );

        let no_extra =
            scan_dolphin_with_roots(&[ini1], &[extra], "none", "");
        assert_eq!(no_extra.len(), 1);
        assert_eq!(no_extra[0].title, "Mario Kart");

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_dolphin_recursive_depth_limit_and_fullscreen_args() {
        let root = temp_dir("dolphin-recursive");
        let isos = root.join("isos");
        let mut dir = isos.clone();
        fs::create_dir_all(&dir).unwrap();
        for _ in 0..4 {
            dir = dir.join("level");
            fs::create_dir_all(&dir).unwrap();
        }
        touch(&dir.join("DepthGame.iso"));
        touch(&isos.join("RootGame.iso"));

        let ini = root.join("Dolphin.ini");
        fs::write(
            &ini,
            format!(
                "[General]\nISOPath0 = {}\nRecursiveISOPaths = True\n",
                isos.to_string_lossy()
            ),
        )
        .unwrap();

        let games = scan_dolphin_with_roots(&[ini], &[], "native", "dolphin-emu");
        assert!(games.iter().any(|game| game.title == "DepthGame"));
        assert!(games.iter().any(|game| game.title == "RootGame"));
        assert_eq!(games[0].args[0], "-b");
        assert_eq!(games[0].args[1], "-e");
        assert_eq!(games[0].args[games[0].args.len() - 6], "-C");
        assert_eq!(
            games[0].args[games[0].args.len() - 5],
            if crate::modes::supports_window_tracking() {
                "Dolphin.Display.Fullscreen=False"
            } else {
                "Dolphin.Display.Fullscreen=True"
            }
        );
        assert_eq!(games[0].args[games[0].args.len() - 4], "-C");
        assert_eq!(
            games[0].args[games[0].args.len() - 3],
            "Graphics.Settings.BorderlessFullscreen=True"
        );
        assert_eq!(games[0].args[games[0].args.len() - 2], "-C");
        assert_eq!(
            games[0].args[games[0].args.len() - 1],
            "Dolphin.Interface.ConfirmStop=False"
        );

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_steam_combines_libraries_and_skips_runtimes() {
        let root = temp_dir("steam-root");
        let second = temp_dir("steam-second");
        let r = root.to_string_lossy().replace('\\', "/");
        let s = second.to_string_lossy().replace('\\', "/");

        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::create_dir_all(second.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\"\n{{\n  \"0\"\n  {{\n    \"path\" \"{}\"\n    \"apps\"\n    {{\n      \"10\" \"1\"\n      \"20\" \"1\"\n      \"228980\" \"1\"\n    }}\n  }}\n  \"1\"\n  {{\n    \"path\" \"{}\"\n    \"apps\"\n    {{\n      \"30\" \"1\"\n    }}\n  }}\n}}\n",
                r, s
            ),
        )
        .unwrap();

        let write_acf = |dir: &Path, appid: &str, name: &str| {
            fs::write(
                dir.join(format!("steamapps/appmanifest_{}.acf", appid)),
                format!(
                    "\"AppState\"\n{{\n  \"appid\" \"{}\"\n  \"name\" \"{}\"\n}}\n",
                    appid, name
                ),
            )
            .unwrap();
        };
        write_acf(&root, "10", "Zeta Quest");
        write_acf(&root, "20", "Proton 9.0 (Beta)");
        write_acf(&root, "228980", "Steamworks Common Redistributables");
        write_acf(&second, "30", "Alpha Odyssey");

        touch(&root.join("appcache/librarycache/10/library_600x900.jpg"));
        touch(&root.join("appcache/librarycache/10/library_hero.jpg"));
        touch(&root.join("appcache/librarycache/30/0123abcd/library_capsule.jpg"));
        touch(&root.join("appcache/librarycache/30/0123abcd/library_hero.jpg"));

        let mut cfg = base_config();
        cfg.paths.steam_libraries = vec![root.to_string_lossy().into_owned()];

        let games = scan_steam(&cfg);
        let ids: Vec<&str> = games.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, vec!["steam:30", "steam:10"]);

        let alpha = &games[0];
        assert_eq!(alpha.title, "Alpha Odyssey");
        assert_eq!(alpha.source, GameSource::Steam);
        assert_eq!(alpha.exec, "steam");
        assert_eq!(
            alpha.args,
            vec!["-silent".to_string(), "-applaunch".to_string(), "30".to_string()]
        );
        assert_eq!(alpha.app_id.as_deref(), Some("30"));
        assert!(alpha.installed);
        assert!(alpha
            .cover
            .as_deref()
            .unwrap()
            .ends_with("0123abcd/library_capsule.jpg"));
        assert!(alpha
            .hero
            .as_deref()
            .unwrap()
            .ends_with("0123abcd/library_hero.jpg"));

        let zeta = &games[1];
        assert_eq!(zeta.id, "steam:10");
        assert!(zeta
            .cover
            .as_deref()
            .unwrap()
            .ends_with("library_600x900.jpg"));

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&second);
    }

    #[test]
    fn scan_dolphin_ignores_missing_folders_and_other_files() {
        let root = temp_dir("dolphin");
        let isos = root.join("isos");
        touch(&isos.join("Zelda Wind Waker.rvz"));
        touch(&isos.join("Mario.iso"));
        touch(&isos.join("Metroid.ISO"));
        touch(&isos.join("leeme.txt"));
        fs::create_dir_all(isos.join("subcarpeta")).unwrap();

        let empty = root.join("vacia");
        fs::create_dir_all(&empty).unwrap();

        fs::write(
            root.join("Dolphin.ini"),
            format!(
                "[General]\nISOPath0 = {}\nISOPath1 = {}\nISOPath2 = {}\n",
                isos.to_string_lossy(),
                empty.to_string_lossy(),
                root.join("no-existe").to_string_lossy()
            ),
        )
        .unwrap();

        let ini = root.join("Dolphin.ini");
        let games = scan_dolphin_with_roots(&[ini.clone()], &[], "none", "");
        let titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, vec!["Mario", "Metroid", "Zelda Wind Waker"]);
        assert_eq!(games[0].id, "dolphin:Mario.iso");
        assert_eq!(games[0].exec, "dolphin-emu");
        assert_eq!(games[0].args[0..2], ["-b".to_string(), "-e".to_string()]);
        assert_eq!(games[0].args[2], isos.join("Mario.iso").to_string_lossy());
        assert_eq!(games[0].source, GameSource::Dolphin);
        assert_eq!(
            games[0].rom_path.as_deref(),
            Some(games[0].args[2].as_str())
        );

        // INI inexistente: vacío, sin pánico.
        assert!(scan_dolphin_with_roots(&[root.join("no-existe.ini")], &[], "none", "").is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_epic_and_custom_and_overrides() {
        let root = temp_dir("epic-custom");
        let appimage = root.join("EpicGamesLauncher-x86_64.AppImage");
        touch(&appimage);
        let games_dir = root.join("Games");
        fs::create_dir_all(games_dir.join("Alan Wake 2")).unwrap();
        touch(&games_dir.join("archivo.txt"));
        let custom_bin = root.join("mi-juego.sh");
        touch(&custom_bin);

        let mut cfg = base_config();
        cfg.paths.epic_appimage = appimage.to_string_lossy().into_owned();
        cfg.paths.epic_games_dir = games_dir.to_string_lossy().into_owned();
        cfg.custom_games = vec![
            CustomGameConfig {
                id: "custom:ok".to_string(),
                title: "Juego Custom".to_string(),
                exec: custom_bin.to_string_lossy().into_owned(),
                args: vec!["--fullscreen".to_string()],
                cover: None,
                use_gamescope: false,
            },
            CustomGameConfig {
                id: "custom:missing".to_string(),
                title: "No Instalado".to_string(),
                exec: root.join("no-existe").to_string_lossy().into_owned(),
                args: Vec::new(),
                cover: None,
                use_gamescope: false,
            },
        ];

        let epic = scan_epic(&cfg);
        let ids: Vec<&str> = epic.iter().map(|g| g.id.as_str()).collect();
        assert_eq!(ids, vec!["epic:launcher", "epic:Alan Wake 2"]);
        assert!(epic
            .iter()
            .all(|g| g.exec == appimage.to_string_lossy() && g.source == GameSource::Epic));

        let custom = scan_custom(&cfg);
        assert!(custom[0].installed);
        assert!(!custom[1].installed);
        assert_eq!(custom[0].args, vec!["--fullscreen".to_string()]);

        cfg.app_overrides
            .insert("epic:Alan Wake 2".to_string(), true);
        cfg.app_overrides.insert("custom:missing".to_string(), true);
        let all = scan_all_with_recent(&cfg, &HashMap::new());
        let by_id = |id: &str| all.iter().find(|g| g.id == id).unwrap();
        assert!(by_id("epic:Alan Wake 2").use_gamescope);
        assert!(!by_id("epic:launcher").use_gamescope);
        assert!(by_id("custom:missing").use_gamescope);
        // Orden alfabético por defecto mezclando fuentes.
        let ordered_ids: Vec<&str> = all
            .iter()
            .filter(|g| g.source != GameSource::Dolphin)
            .map(|g| g.id.as_str())
            .collect();
        assert_eq!(
            ordered_ids,
            vec!["epic:Alan Wake 2", "epic:launcher", "custom:ok", "custom:missing"]
        );

        // Sin AppImage no hay entradas Epic.
        cfg.paths.epic_appimage = root.join("ausente.AppImage").to_string_lossy().into_owned();
        assert!(scan_epic(&cfg).is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn media_apps_are_listed() {
        let cfg = base_config();
        let empty_apps = temp_dir("media-empty");
        let apps = list_media_apps_in(&cfg, &empty_apps, &[], &[]);
        assert_eq!(apps.len(), 3);
        assert_eq!(apps[0].id, "youtube");
        assert_eq!(apps[0].title, "YouTube (VacuumTube)");
        assert_eq!(apps[0].kind, "native");
        assert_eq!(apps[0].exec, "flatpak");
        assert_eq!(
            apps[0].args,
            vec!["run".to_string(), "rocks.shy.VacuumTube".to_string()]
        );
        assert_eq!(apps[0].url, None);

        assert_eq!(apps[1].id, "crunchyroll");
        assert_eq!(apps[1].kind, "web");
        assert_eq!(apps[1].exec, "zen");
        assert_eq!(
            apps[1].args,
            vec![
                "--kiosk".to_string(),
                "https://www.crunchyroll.com".to_string()
            ]
        );
        assert_eq!(apps[1].url.as_deref(), Some("https://www.crunchyroll.com"));

        assert_eq!(apps[2].id, "netflix");
        assert_eq!(apps[2].url.as_deref(), Some("https://www.netflix.com"));
        assert_eq!(apps[2].args[0], "--kiosk");
        let _ = fs::remove_dir_all(&empty_apps);
    }

    #[test]
    fn youtube_falls_back_to_web_kiosk_when_missing() {
        let mut cfg = base_config();
        cfg.paths.vacuumtube_cmd = vec![];
        let empty_apps = temp_dir("media-youtube-web");
        let apps = list_media_apps_in(&cfg, &empty_apps, &[], &[]);
        let youtube = apps.iter().find(|a| a.id == "youtube").unwrap();
        assert_eq!(youtube.kind, "web");
        assert_eq!(youtube.exec, "zen");
        assert_eq!(
            youtube.args,
            vec!["--kiosk".to_string(), "https://www.youtube.com/tv".to_string()]
        );
        assert_eq!(youtube.url.as_deref(), Some("https://www.youtube.com/tv"));
        let _ = fs::remove_dir_all(&empty_apps);
    }

    #[test]
    fn media_apps_autodetect_native_clients() {
        let root = temp_dir("media-native");
        let apps_dir = root.join("Applications");
        let flatpak_dir = root.join("flatpak");
        fs::create_dir_all(&apps_dir).unwrap();
        touch(&apps_dir.join("CrunchyDeck-1.0.AppImage"));
        touch(&apps_dir.join("CrunchyDeck-2.0.AppImage"));
        touch(&apps_dir.join("otra-cosa.AppImage"));
        touch(&flatpak_dir.join("io.vacuumflix.Vacuumflix.desktop"));

        let cfg = base_config();
        let apps = list_media_apps_in(&cfg, &apps_dir, &[flatpak_dir.clone()], &[]);
        assert_eq!(apps.len(), 3);

        let crunchy = &apps[1];
        assert_eq!(crunchy.id, "crunchyroll");
        assert_eq!(crunchy.title, "Crunchyroll (Crunchy Deck)");
        assert_eq!(crunchy.kind, "native");
        assert!(crunchy.exec.ends_with("CrunchyDeck-2.0.AppImage"));
        assert!(crunchy.args.is_empty());
        assert_eq!(crunchy.url, None);

        let netflix = &apps[2];
        assert_eq!(netflix.id, "netflix");
        assert_eq!(netflix.title, "Netflix (VacuumFlix)");
        assert_eq!(netflix.kind, "native");
        assert_eq!(netflix.exec, "flatpak");
        assert_eq!(
            netflix.args,
            vec!["run".to_string(), "io.vacuumflix.Vacuumflix".to_string()]
        );
        assert_eq!(netflix.url, None);

        // Override explícito por config tiene prioridad.
        let mut cfg = base_config();
        cfg.paths.crunchyroll_cmd = vec!["crunchy-deck".to_string(), "--tv".to_string()];
        cfg.paths.netflix_cmd = vec!["~/bin/vacuumflix".to_string(), "--fullscreen".to_string()];
        let apps = list_media_apps_in(&cfg, &apps_dir, &[flatpak_dir.clone()], &[]);
        let crunchy = &apps[1];
        assert_eq!(crunchy.title, "Crunchyroll (Crunchy Deck)");
        assert_eq!(crunchy.kind, "native");
        assert_eq!(crunchy.exec, "crunchy-deck");
        assert_eq!(crunchy.args, vec!["--tv".to_string()]);
        let netflix = &apps[2];
        assert_eq!(netflix.title, "Netflix (VacuumFlix)");
        assert_eq!(netflix.kind, "native");
        assert_eq!(netflix.exec, expand_tilde("~/bin/vacuumflix"));
        assert_eq!(netflix.args, vec!["--fullscreen".to_string()]);
        assert_eq!(netflix.url, None);

        // Binario en PATH de usuario sin AppImage -> título TV nativo.
        let bin_dir = root.join("bin");
        touch(&bin_dir.join("crunchyroll-linux"));
        let cfg = base_config();
        let apps = list_media_apps_in(&cfg, &empty_dir(&root), &[], &[bin_dir]);
        assert_eq!(apps[1].title, "Crunchyroll (TV)");
        assert_eq!(apps[1].kind, "native");
        assert_eq!(
            apps[1].exec,
            root.join("bin/crunchyroll-linux").to_string_lossy()
        );

        let _ = fs::remove_dir_all(&root);
    }

    fn empty_dir(root: &Path) -> PathBuf {
        let dir = root.join("vacia");
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn finds_epic_art_from_eglv2_catalog() {
        let root = temp_dir("epic-art");
        let eglv2 = root.join("eglv2");
        let heroic = root.join("heroic");
        let game_dir = root.join("Games/Fortnite");
        fs::create_dir_all(eglv2.join("cache/prod")).unwrap();
        fs::create_dir_all(&heroic).unwrap();
        fs::create_dir_all(&game_dir).unwrap();

        fs::write(
            eglv2.join("installations.jsonl"),
            format!(
                "{{\"version\":1}}\n{{\"itemId\":\"fn123\",\"artifactId\":\"Fortnite\",\"dir\":\"{}\"}}\n",
                game_dir.to_string_lossy()
            ),
        )
        .unwrap();
        fs::write(
            eglv2.join("cache/prod/catalog-cache.json"),
            r#"{"items":{"fn123":{"item":{"keyImages":[{"type":"DieselGameBoxTall","url":"https://cdn.example/tall.jpg"},{"type":"DieselGameBox","url":"https://cdn.example/wide.jpg"}]}}}}"#,
        )
        .unwrap();

        let (cover, hero) = find_epic_art_in(&eglv2, &heroic, "Fortnite", Some(&game_dir));
        assert_eq!(cover.as_deref(), Some("https://cdn.example/tall.jpg"));
        assert_eq!(hero.as_deref(), Some("https://cdn.example/wide.jpg"));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_epic_builds_direct_silent_uri_from_installations_jsonl() {
        let root = temp_dir("epic-direct-uri");
        let appimage = root.join("EpicGamesLauncher-x86_64.AppImage");
        touch(&appimage);
        let games_dir = root.join("Games");
        let fortnite_dir = games_dir.join("Fortnite");
        let bad_dir = games_dir.join("BadGame");
        let unregistered_dir = games_dir.join("Unregistered");
        fs::create_dir_all(&fortnite_dir).unwrap();
        fs::create_dir_all(&bad_dir).unwrap();
        fs::create_dir_all(&unregistered_dir).unwrap();
        let eglv2 = root.join("eglv2");
        let heroic = root.join("heroic");
        fs::create_dir_all(&eglv2).unwrap();
        fs::create_dir_all(&heroic).unwrap();

        fs::write(
            eglv2.join("installations.jsonl"),
            format!(
                concat!(
                    "{{\"version\":1}}\n",
                    "{{\"namespace\":\"old\",\"itemId\":\"111\",\"artifactId\":\"Fortnite\",\"dir\":\"{}\"}}\n",
                    "{{\"namespace\":\"fn\",\"itemId\":\"4fe75bbc5a674f4f9b356b5c90567da5\",\"artifactId\":\"Fortnite\",\"dir\":\"{}\"}}\n",
                    "{{\"namespace\":\"bad?\",\"itemId\":\"222\",\"artifactId\":\"Bad Game\",\"dir\":\"{}\"}}\n"
                ),
                fortnite_dir.to_string_lossy(),
                fortnite_dir.to_string_lossy(),
                bad_dir.to_string_lossy()
            ),
        )
        .unwrap();

        let mut cfg = base_config();
        cfg.paths.epic_appimage = appimage.to_string_lossy().into_owned();
        cfg.paths.epic_games_dir = games_dir.to_string_lossy().into_owned();

        let epic = scan_epic_in(&cfg, &eglv2, &heroic);
        let by_id = |id: &str| epic.iter().find(|g| g.id == id).unwrap();

        let launcher = by_id("epic:launcher");
        assert!(launcher.args.is_empty());
        assert_eq!(launcher.app_id, None);

        let fn_game = by_id("epic:Fortnite");
        assert_eq!(
            fn_game.app_id.as_deref(),
            Some("fn:4fe75bbc5a674f4f9b356b5c90567da5:Fortnite")
        );
        assert_eq!(
            fn_game.args,
            vec![
                "com.epicgames.launcher://apps/fn:4fe75bbc5a674f4f9b356b5c90567da5:Fortnite?action=launch&silent=true"
                    .to_string()
            ]
        );

        let bad_game = by_id("epic:BadGame");
        assert!(bad_game.args.is_empty());
        assert_eq!(bad_game.app_id, None);

        let unreg = by_id("epic:Unregistered");
        assert!(unreg.args.is_empty());
        assert_eq!(unreg.app_id, None);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn sorts_recent_first_then_alphabetical_across_sources() {
        let make = |id: &str, title: &str, source: GameSource| GameEntry {
            id: id.to_string(),
            title: title.to_string(),
            source,
            exec: "true".to_string(),
            args: Vec::new(),
            cover: None,
            hero: None,
            installed: true,
            use_gamescope: false,
            app_id: None,
            rom_path: None,
            last_played: None,
            favorite: false,
            platform: None,
        };

        let mut games = vec![
            make("steam:1", "Zelda", GameSource::Steam),
            make("custom:1", "Apex", GameSource::Custom),
            make("epic:1", "Cyberpunk", GameSource::Epic),
            make("steam:2", "Batman", GameSource::Steam),
        ];

        sort_games(&mut games);
        let default_titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(default_titles, vec!["Apex", "Batman", "Cyberpunk", "Zelda"]);

        let root = temp_dir("recent-games");
        let recent_file = root.join("recent-games.json");
        record_game_played_in(&recent_file, "steam:1").unwrap();
        record_game_played_in(&recent_file, "epic:1").unwrap();
        let recent = load_recent_games_from(&recent_file);

        for g in &mut games {
            g.last_played = recent.get(&g.id).copied();
        }
        sort_games(&mut games);
        let recent_titles: Vec<&str> = games.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(recent_titles, vec!["Cyberpunk", "Zelda", "Apex", "Batman"]);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn custom_game_checks_path_env_for_bare_command() {
        let mut cfg = base_config();
        cfg.custom_games.push(crate::types::CustomGameConfig {
            id: "custom:sh-test".to_string(),
            title: "Shell Test".to_string(),
            exec: "sh".to_string(),
            args: Vec::new(),
            cover: None,
            use_gamescope: false,
        });
        let games = scan_custom(&cfg);
        let entry = games.iter().find(|g| g.id == "custom:sh-test").unwrap();
        assert!(entry.installed);
    }

    #[test]
    fn load_favorites_from_missing_path_is_empty() {
        let root = temp_dir("favorites-missing");
        let path = root.join("no-existe/favorites.json");
        assert!(load_favorites_from(&path).is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn toggle_favorite_in_adds_persists_and_removes() {
        let root = temp_dir("favorites-toggle");
        let path = root.join("nested/favorites.json");

        let favorites = toggle_favorite_in(&path, "custom:ok").unwrap();
        assert_eq!(favorites, vec!["custom:ok".to_string()]);
        assert_eq!(load_favorites_from(&path), favorites);
        assert_eq!(
            load_favorites_from(&path)
                .iter()
                .filter(|id| *id == "custom:ok")
                .count(),
            1
        );

        let favorites = toggle_favorite_in(&path, "custom:ok").unwrap();
        assert!(favorites.is_empty());
        assert!(load_favorites_from(&path).is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_all_with_meta_marks_only_listed_favorite() {
        let root = temp_dir("favorites-meta");
        let bin = root.join("juego.sh");
        touch(&bin);

        let mut cfg = base_config();
        cfg.custom_games = vec![
            CustomGameConfig {
                id: "custom:fav".to_string(),
                title: "Favorito".to_string(),
                exec: bin.to_string_lossy().into_owned(),
                args: Vec::new(),
                cover: None,
                use_gamescope: false,
            },
            CustomGameConfig {
                id: "custom:other".to_string(),
                title: "Otro".to_string(),
                exec: bin.to_string_lossy().into_owned(),
                args: Vec::new(),
                cover: None,
                use_gamescope: false,
            },
        ];

        let favorites = vec!["custom:fav".to_string()];
        let games = scan_all_with_meta(&cfg, &HashMap::new(), &favorites);
        let fav = games.iter().find(|g| g.id == "custom:fav").unwrap();
        let other = games.iter().find(|g| g.id == "custom:other").unwrap();
        assert!(fav.favorite);
        assert!(!other.favorite);
        assert!(games
            .iter()
            .all(|g| g.favorite == (g.id == "custom:fav")));

        let _ = fs::remove_dir_all(&root);
    }
}
