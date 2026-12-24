use crate::types::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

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

/// Herramientas de Steam (runtimes, Proton, redistribuibles, bandas sonoras).
pub fn is_steam_tool(name: &str, app_id: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    app_id == "228980"
        || lower.contains("steam linux runtime")
        || lower.starts_with("proton ")
        || lower.contains("steamworks common redistributables")
        || lower.contains("soundtrack")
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
        let Some(index) = key
            .trim()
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
    found.into_iter().map(|(_, path)| path).collect()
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
                "rvz" | "iso" | "wbfs" | "gcm" | "ciso"
            )
        })
        .unwrap_or(false)
}

/// Escanea los ISOs configurados en `Dolphin.ini`.
pub fn scan_dolphin(cfg: &AppConfig) -> Vec<GameEntry> {
    let ini_path = expand_tilde(&cfg.paths.dolphin_ini);
    let Ok(ini_content) = fs::read_to_string(ini_path) else {
        return Vec::new();
    };

    let mut games = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    for raw_path in parse_dolphin_iso_paths(&ini_content) {
        let path = PathBuf::from(expand_tilde(&raw_path));
        let files: Vec<PathBuf> = if path.is_file() {
            if has_rom_extension(&path) {
                vec![path]
            } else {
                Vec::new()
            }
        } else if let Ok(entries) = fs::read_dir(&path) {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && has_rom_extension(p))
                .collect()
        } else {
            continue;
        };

        for file in files {
            let Some(filename) = file.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let id = format!("dolphin:{}", filename);
            if !seen.insert(id.clone()) {
                continue;
            }
            let Some(title) = file.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let rom_path = file.to_string_lossy().into_owned();
            games.push(GameEntry {
                id,
                title: title.to_string(),
                source: GameSource::Dolphin,
                exec: "dolphin-emu".to_string(),
                args: vec!["-b".to_string(), "-e".to_string(), rom_path.clone()],
                cover: None,
                hero: None,
                installed: true,
                use_gamescope: false,
                app_id: None,
                rom_path: Some(rom_path),
            });
        }
    }

    games.sort_by(|a, b| {
        a.title
            .to_ascii_lowercase()
            .cmp(&b.title.to_ascii_lowercase())
    });
    games
}

/// Escanea Epic: el AppImage lanzador y cada subcarpeta de juegos.
pub fn scan_epic(cfg: &AppConfig) -> Vec<GameEntry> {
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
        cover: None,
        hero: None,
        installed: true,
        use_gamescope: false,
        app_id: None,
        rom_path: None,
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
            for name in names {
                games.push(GameEntry {
                    id: format!("epic:{}", name),
                    title: name,
                    source: GameSource::Epic,
                    exec: appimage.clone(),
                    args: Vec::new(),
                    cover: None,
                    hero: None,
                    installed: true,
                    use_gamescope: false,
                    app_id: None,
                    rom_path: None,
                });
            }
        }
    }

    games
}

/// Convierte los juegos personalizados de la config en entradas de biblioteca.
pub fn scan_custom(cfg: &AppConfig) -> Vec<GameEntry> {
    cfg.custom_games
        .iter()
        .map(|game| {
            let exec = expand_tilde(&game.exec);
            GameEntry {
                id: game.id.clone(),
                title: game.title.clone(),
                source: GameSource::Custom,
                installed: !exec.is_empty() && Path::new(&exec).exists(),
                exec,
                args: game.args.clone(),
                cover: game.cover.clone(),
                hero: None,
                use_gamescope: game.use_gamescope,
                app_id: None,
                rom_path: None,
            }
        })
        .collect()
}

fn source_rank(source: &GameSource) -> u8 {
    match source {
        GameSource::Steam => 0,
        GameSource::Dolphin => 1,
        GameSource::Epic => 2,
        GameSource::Custom => 3,
    }
}

/// Une todas las fuentes, aplica `app_overrides` y ordena por fuente y título.
pub fn scan_all(cfg: &AppConfig) -> Vec<GameEntry> {
    let mut games = Vec::new();
    games.extend(scan_steam(cfg));
    games.extend(scan_dolphin(cfg));
    games.extend(scan_epic(cfg));
    games.extend(scan_custom(cfg));

    for game in &mut games {
        if let Some(use_gamescope) = cfg.app_overrides.get(&game.id) {
            game.use_gamescope = *use_gamescope;
        }
    }

    games.sort_by(|a, b| {
        source_rank(&a.source)
            .cmp(&source_rank(&b.source))
            .then_with(|| {
                a.title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase())
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    games
}

/// Apps de medios disponibles: YouTube nativo, Crunchyroll y Netflix en kiosco web.
pub fn list_media_apps(cfg: &AppConfig) -> Vec<MediaApp> {
    let mut apps = Vec::new();

    if let Some((exec, args)) = cfg.paths.vacuumtube_cmd.split_first() {
        apps.push(MediaApp {
            id: "youtube".to_string(),
            title: "YouTube (VacuumTube)".to_string(),
            kind: "native".to_string(),
            exec: exec.clone(),
            args: args.to_vec(),
            url: None,
        });
    }

    let web = cfg.paths.web_browser_bin.clone();
    for (id, title, url) in [
        ("crunchyroll", "Crunchyroll", "https://www.crunchyroll.com"),
        ("netflix", "Netflix", "https://www.netflix.com"),
    ] {
        apps.push(MediaApp {
            id: id.to_string(),
            title: title.to_string(),
            kind: "web".to_string(),
            exec: web.clone(),
            args: vec!["--kiosk".to_string(), url.to_string()],
            url: Some(url.to_string()),
        });
    }

    apps
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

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
            default_mode: Mode::Gaming,
            default_profile: GamingProfile::Pc,
            monitors: MonitorsConfig {
                primary: String::new(),
                secondary: String::new(),
            },
            paths: PathsConfig {
                niri_active_mode: String::new(),
                steam_libraries: Vec::new(),
                dolphin_ini: String::new(),
                epic_appimage: String::new(),
                epic_games_dir: String::new(),
                pepomote_bin: String::new(),
                spotifast_bin: String::new(),
                web_browser_bin: "zen".to_string(),
                vacuumtube_cmd: vec![
                    "flatpak".to_string(),
                    "run".to_string(),
                    "rocks.shy.VacuumTube".to_string(),
                ],
            },
            gamescope: GamescopeConfig {
                default_width: 1360,
                default_height: 768,
                refresh_hz: 60,
                extra_args: Vec::new(),
            },
            custom_games: Vec::new(),
            app_overrides: HashMap::new(),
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

        let mut cfg = base_config();
        cfg.paths.dolphin_ini = root.join("Dolphin.ini").to_string_lossy().into_owned();
        let games = scan_dolphin(&cfg);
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
        cfg.paths.dolphin_ini = root.join("no-existe.ini").to_string_lossy().into_owned();
        assert!(scan_dolphin(&cfg).is_empty());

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
        let all = scan_all(&cfg);
        let by_id = |id: &str| all.iter().find(|g| g.id == id).unwrap();
        assert!(by_id("epic:Alan Wake 2").use_gamescope);
        assert!(!by_id("epic:launcher").use_gamescope);
        assert!(by_id("custom:missing").use_gamescope);
        // Orden por fuente: Epic antes que Custom.
        let first_custom = all
            .iter()
            .position(|g| g.source == GameSource::Custom)
            .unwrap();
        let last_epic = all
            .iter()
            .rposition(|g| g.source == GameSource::Epic)
            .unwrap();
        assert!(last_epic < first_custom);

        // Sin AppImage no hay entradas Epic.
        cfg.paths.epic_appimage = root.join("ausente.AppImage").to_string_lossy().into_owned();
        assert!(scan_epic(&cfg).is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn media_apps_are_listed() {
        let cfg = base_config();
        let apps = list_media_apps(&cfg);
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
    }
}
