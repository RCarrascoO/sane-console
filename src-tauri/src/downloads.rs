use crate::config::expand_tilde;
use crate::types::AppConfig;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

#[derive(Clone, Debug, Serialize)]
pub struct SteamDownload {
    pub app_id: String,
    pub name: String,
    pub state_flags: u32,
    pub bytes_downloaded: u64,
    pub bytes_to_download: u64,
    pub progress_pct: f64,
    pub active: bool,
    pub library_path: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DiskInfo {
    pub path: String,
    pub label: String,
    pub free_gb: f64,
    pub total_gb: f64,
}

#[derive(Clone, Debug, Serialize)]
pub struct DownloadsSnapshot {
    pub downloads: Vec<SteamDownload>,
    pub disks: Vec<DiskInfo>,
}

fn parse_acf_field(content: &str, key: &str) -> Option<String> {
    let mut tokens = Vec::new();
    let mut chars = content.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => break,
                _ => token.push(ch),
            }
        }
        tokens.push(token);
    }
    if let Some(val) = tokens
        .windows(2)
        .find(|pair| pair[0].eq_ignore_ascii_case(key))
        .map(|pair| pair[1].clone())
    {
        return Some(val);
    }

    for line in content.lines() {
        let line = line.trim();
        if let Some((k, v)) = line.split_once('\t').or_else(|| line.split_once(' ')) {
            let k = k.trim().trim_matches('"');
            if k.eq_ignore_ascii_case(key) {
                return Some(v.trim().trim_matches('"').to_string());
            }
        }
    }
    None
}

fn get_disk_info(path: &str) -> DiskInfo {
    let expanded = expand_tilde(path);
    let path_str = expanded.to_string_lossy().into_owned();

    let mut free_gb = 0.0;
    let mut total_gb = 0.0;

    if let Ok(output) = std::process::Command::new("df").arg("-B1").arg(&path_str).output() {
        if output.status.success() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let mut lines = stdout.lines();
            if let Some(_header) = lines.next() {
                if let Some(line) = lines.next() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 4 {
                        if let (Ok(total), Ok(free)) = (parts[1].parse::<u64>(), parts[3].parse::<u64>()) {
                            total_gb = (total as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
                            free_gb = (free as f64 / 1_073_741_824.0 * 10.0).round() / 10.0;
                        }
                    }
                }
            }
        }
    }

    let home_path = expand_tilde("~").to_string_lossy().into_owned();
    let label = if path_str == "/home" || path_str == home_path || path_str.starts_with("/home/") {
        "SSD (/home)".to_string()
    } else {
        Path::new(&path_str)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&path_str)
            .to_string()
    };

    DiskInfo {
        path: path_str,
        label,
        free_gb,
        total_gb,
    }
}

pub fn scan_steam_downloads(cfg: &AppConfig) -> DownloadsSnapshot {
    let configured: Vec<PathBuf> = cfg
        .paths
        .steam_libraries
        .iter()
        .map(|p| expand_tilde(p))
        .collect();

    let mut libraries: Vec<PathBuf> = Vec::new();
    let push_lib = |path: PathBuf, list: &mut Vec<PathBuf>| {
        if !path.as_os_str().is_empty() && !list.contains(&path) {
            list.push(path);
        }
    };

    for root in &configured {
        push_lib(root.clone(), &mut libraries);
        for rel in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
            if let Ok(content) = fs::read_to_string(root.join(rel)) {
                let mut tokens = Vec::new();
                let mut chars = content.chars();
                while let Some(c) = chars.next() {
                    if c != '"' { continue; }
                    let mut tok = String::new();
                    while let Some(ch) = chars.next() {
                        match ch {
                            '"' => break,
                            _ => tok.push(ch),
                        }
                    }
                    tokens.push(tok);
                }
                for pair in tokens.windows(2) {
                    if pair[0].eq_ignore_ascii_case("path") {
                        push_lib(expand_tilde(&pair[1]), &mut libraries);
                    }
                }
            }
        }
    }

    let mut downloads = Vec::new();
    for library in &libraries {
        let steamapps = library.join("steamapps");
        let Ok(entries) = fs::read_dir(&steamapps) else {
            continue;
        };
        let lib_path_str = library.to_string_lossy().into_owned();

        for entry in entries.filter_map(|e| e.ok()) {
            let path = entry.path();
            let Some(filename) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if filename.starts_with("appmanifest_") && filename.ends_with(".acf") {
                let Ok(content) = fs::read_to_string(&path) else {
                    continue;
                };
                let app_id = parse_acf_field(&content, "appid").unwrap_or_default();
                if app_id.is_empty() {
                    continue;
                }
                let name = parse_acf_field(&content, "name").unwrap_or_else(|| format!("App {}", app_id));
                let state_flags = parse_acf_field(&content, "stateflags")
                    .or_else(|| parse_acf_field(&content, "StateFlags"))
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);
                let bytes_downloaded = parse_acf_field(&content, "bytesdownloaded")
                    .or_else(|| parse_acf_field(&content, "BytesDownloaded"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let bytes_to_download = parse_acf_field(&content, "bytestodownload")
                    .or_else(|| parse_acf_field(&content, "BytesToDownload"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);

                let active = (state_flags & 1024) != 0
                    || (state_flags & 2) != 0
                    || (bytes_to_download > 0 && bytes_downloaded < bytes_to_download);

                let progress_pct = if bytes_to_download > 0 {
                    (bytes_downloaded as f64 / bytes_to_download as f64 * 100.0).clamp(0.0, 100.0)
                } else if state_flags == 4 {
                    100.0
                } else {
                    0.0
                };

                downloads.push(SteamDownload {
                    app_id,
                    name,
                    state_flags,
                    bytes_downloaded,
                    bytes_to_download,
                    progress_pct,
                    active,
                    library_path: lib_path_str.clone(),
                });
            }
        }
    }

    downloads.sort_by(|a, b| {
        b.active.cmp(&a.active)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    let mut disk_paths = Vec::new();
    for lib in &libraries {
        let s = lib.to_string_lossy().into_owned();
        if !disk_paths.contains(&s) {
            disk_paths.push(s);
        }
    }
    let home_path = expand_tilde("~").to_string_lossy().into_owned();
    if !disk_paths.contains(&home_path) && !disk_paths.contains(&"/home".to_string()) {
        disk_paths.push("/home".to_string());
    }

    let mut disks = Vec::new();
    let mut seen_labels = std::collections::HashSet::new();
    for p in disk_paths {
        let info = get_disk_info(&p);
        if info.total_gb > 0.0 && seen_labels.insert(info.label.clone()) {
            disks.push(info);
        }
    }

    DownloadsSnapshot { downloads, disks }
}

pub async fn open_steam_downloads() -> Result<(), String> {
    tokio::process::Command::new("steam")
        .arg("steam://open/downloads")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

pub async fn trigger_steam_install(app_id: &str) -> Result<(), String> {
    if app_id.trim().is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("app_id inválido: '{}'", app_id));
    }
    let url = format!("steam://install/{}", app_id);
    tokio::process::Command::new("steam")
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{GamingProfile, Mode, MonitorsConfig, PathsConfig, GamescopeConfig};
    use std::collections::HashMap;

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sane-downloads-{}-{}-{}", tag, std::process::id(), nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_parse_acf_and_progress() {
        let acf_active = r#"
        "AppState"
        {
            "appid" "730"
            "name" "Counter-Strike 2"
            "StateFlags" "2"
            "BytesDownloaded" "500"
            "BytesToDownload" "1000"
        }
        "#;
        let app_id = parse_acf_field(acf_active, "appid").unwrap();
        let name = parse_acf_field(acf_active, "name").unwrap();
        let sf = parse_acf_field(acf_active, "stateflags").unwrap().parse::<u32>().unwrap();
        let downloaded = parse_acf_field(acf_active, "bytesdownloaded").unwrap().parse::<u64>().unwrap();
        let to_download = parse_acf_field(acf_active, "bytestodownload").unwrap().parse::<u64>().unwrap();

        assert_eq!(app_id, "730");
        assert_eq!(name, "Counter-Strike 2");
        assert_eq!(sf, 2);
        let active = (sf & 1024) != 0 || (sf & 2) != 0 || (to_download > 0 && downloaded < to_download);
        assert!(active);
        let pct = (downloaded as f64 / to_download as f64 * 100.0).clamp(0.0, 100.0);
        assert_eq!(pct, 50.0);

        let acf_installed = r#"
        "AppState"
        {
            "appid" "10"
            "name" "Installed Game"
            "StateFlags" "4"
            "BytesDownloaded" "0"
            "BytesToDownload" "0"
        }
        "#;
        let sf_inst = parse_acf_field(acf_installed, "stateflags").unwrap().parse::<u32>().unwrap();
        let dt_inst = parse_acf_field(acf_installed, "bytestodownload").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let dl_inst = parse_acf_field(acf_installed, "bytesdownloaded").and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let active_inst = (sf_inst & 1024) != 0 || (sf_inst & 2) != 0 || (dt_inst > 0 && dl_inst < dt_inst);
        assert!(!active_inst);
        let pct_inst = if dt_inst > 0 { (dl_inst as f64 / dt_inst as f64 * 100.0).clamp(0.0, 100.0) } else { if sf_inst == 4 { 100.0 } else { 0.0 } };
        assert_eq!(pct_inst, 100.0);
    }

    #[test]
    fn test_scan_steam_downloads() {
        let root = temp_dir("steam-dl");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/appmanifest_730.acf"),
            "\"AppState\"\n{\n  \"appid\" \"730\"\n  \"name\" \"CS2\"\n  \"StateFlags\" \"2\"\n  \"BytesDownloaded\" \"200\"\n  \"BytesToDownload\" \"1000\"\n}\n"
        ).unwrap();
        fs::write(
            root.join("steamapps/appmanifest_10.acf"),
            "\"AppState\"\n{\n  \"appid\" \"10\"\n  \"name\" \"Zelda\"\n  \"StateFlags\" \"4\"\n}\n"
        ).unwrap();

        let cfg = AppConfig {
            default_mode: Mode::Gaming,
            default_profile: GamingProfile::Pc,
            monitors: MonitorsConfig { primary: String::new(), secondary: String::new() },
            paths: PathsConfig {
                niri_active_mode: String::new(),
                steam_libraries: vec![root.to_string_lossy().into_owned()],
                dolphin_ini: String::new(),
                epic_appimage: String::new(),
                epic_games_dir: String::new(),
                pepomote_bin: String::new(),
                spotifast_bin: String::new(),
                web_browser_bin: String::new(),
                vacuumtube_cmd: Vec::new(),
            },
            gamescope: GamescopeConfig { default_width: 0, default_height: 0, refresh_hz: 0, extra_args: Vec::new() },
            custom_games: Vec::new(),
            app_overrides: HashMap::new(),
        };

        let snapshot = scan_steam_downloads(&cfg);
        assert_eq!(snapshot.downloads.len(), 2);
        assert_eq!(snapshot.downloads[0].app_id, "730");
        assert!(snapshot.downloads[0].active);
        assert_eq!(snapshot.downloads[0].progress_pct, 20.0);

        assert_eq!(snapshot.downloads[1].app_id, "10");
        assert!(!snapshot.downloads[1].active);
        assert_eq!(snapshot.downloads[1].progress_pct, 100.0);

        assert!(!snapshot.disks.is_empty());

        let _ = fs::remove_dir_all(&root);
    }

    #[tokio::test]
    async fn test_trigger_steam_install_validation() {
        assert!(trigger_steam_install("").await.is_err());
        assert!(trigger_steam_install("730x").await.is_err());
        assert!(trigger_steam_install("abc").await.is_err());
        assert!(trigger_steam_install(" 730 ").await.is_err());
    }
}
