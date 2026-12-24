use crate::config::expand_tilde;
use crate::types::AppConfig;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::collections::{HashMap, HashSet};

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
pub struct SteamCatalogItem {
    pub app_id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub installed: bool,
    pub in_library: bool,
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

async fn focus_steam_window() {
    for _ in 0..8 {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        let Ok(out) = tokio::process::Command::new("niri")
            .args(["msg", "-j", "windows"])
            .output()
            .await
        else {
            continue;
        };
        if !out.status.success() {
            continue;
        }
        let Ok(windows) = serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout) else {
            continue;
        };
        if let Some(id) = windows.iter().find_map(|w| {
            let aid = w.get("app_id").and_then(|v| v.as_str()).unwrap_or("");
            if aid.eq_ignore_ascii_case("steam") {
                w.get("id").and_then(|v| v.as_u64())
            } else {
                None
            }
        }) {
            let _ = tokio::process::Command::new("niri")
                .args(["msg", "action", "focus-window", "--id", &id.to_string()])
                .status()
                .await;
            return;
        }
    }
}

pub async fn open_steam_downloads() -> Result<(), String> {
    tokio::process::Command::new("steam")
        .arg("steam://open/downloads")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    tokio::spawn(focus_steam_window());
    Ok(())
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
        .map_err(|e| e.to_string())?;
    tokio::spawn(focus_steam_window());
    Ok(())
}

fn get_installed_app_ids(cfg: &AppConfig) -> HashSet<String> {
    let snapshot = scan_steam_downloads(cfg);
    snapshot.downloads.into_iter().map(|d| d.app_id).collect()
}

fn parse_localconfig_vdf_entries(content: &str) -> Vec<(String, u64)> {
    // Extrae app_id numéricos seguidos de '{' que contengan LastPlayed o Playtime o cloud
    // Analizamos el contenido buscando bloques tipo: "app_id" { ... } o id { ... }
    let mut results = Vec::new();
    let bytes = content.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    // Helper to find token/key before '{'
    while i < len {
        // Look for something like "12345" or 12345 followed by optional whitespace and '{'
        // Or scan line by line / token by token.
        // Let's implement a robust scanner for VDF:
        // Find '{'
        if bytes[i] == b'{' {
            // Find what precedes '{'. Scan backwards for token / number / quoted string.
            let mut j = i;
            while j > 0 && (bytes[j - 1] == b' ' || bytes[j - 1] == b'\t' || bytes[j - 1] == b'\r' || bytes[j - 1] == b'\n' || bytes[j - 1] == b'"') {
                j -= 1;
            }
            let end_token = j;
            while j > 0 && (bytes[j - 1].is_ascii_digit() || bytes[j - 1] == b'"') {
                j -= 1;
            }
            let start_token = j;
            if end_token > start_token {
                let candidate = String::from_utf8_lossy(&bytes[start_token..end_token])
                    .trim_matches('"')
                    .to_string();
                if !candidate.is_empty() && candidate.chars().all(|c| c.is_ascii_digit()) {
                    // Extract block content up to matching '}'
                    let block_start = i;
                    let mut depth = 1;
                    let mut k = i + 1;
                    while k < len && depth > 0 {
                        if bytes[k] == b'{' {
                            depth += 1;
                        } else if bytes[k] == b'}' {
                            depth -= 1;
                        }
                        k += 1;
                    }
                    let block_content = &content[block_start..k];
                    let upper = block_content.to_ascii_lowercase();
                    if upper.contains("lastplayed") || upper.contains("playtime") || upper.contains("cloud") || upper.contains("clienticont") || upper.contains("appinstall") {
                        // Extract LastPlayed value if present
                        let mut last_played = 0u64;
                        if let Some(lp_str) = parse_acf_field(block_content, "LastPlayed")
                            .or_else(|| parse_acf_field(block_content, "lastplayed")) {
                            last_played = lp_str.parse::<u64>().unwrap_or(0);
                        }
                        results.push((candidate, last_played));
                    }
                }
            }
        }
        i += 1;
    }
    results
}

fn get_user_library_app_ids() -> Vec<(String, u64)> {
    let mut map: HashMap<String, u64> = HashMap::new();
    let base = expand_tilde("~/.local/share/Steam/userdata");
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let user_cfg = entry.path().join("config");
            // 1) Todos los juegos de la cuenta presentes en userdata/<uid>/config/librarycache/<appid>.json
            if let Ok(lc_entries) = fs::read_dir(user_cfg.join("librarycache")) {
                for lc in lc_entries.filter_map(|e| e.ok()) {
                    if let Some(stem) = lc
                        .path()
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .filter(|s| !s.is_empty() && *s != "0" && s.chars().all(|c| c.is_ascii_digit()))
                    {
                        map.entry(stem.to_string()).or_insert(0);
                    }
                }
            }
            // 2) Enriquecer con LastPlayed desde localconfig.vdf
            let localconfig = user_cfg.join("localconfig.vdf");
            if let Ok(content) = fs::read_to_string(localconfig) {
                for (id, lp) in parse_localconfig_vdf_entries(&content) {
                    let entry_lp = map.entry(id).or_insert(0);
                    if lp > *entry_lp {
                        *entry_lp = lp;
                    }
                }
            }
        }
    }
    let mut vec: Vec<(String, u64)> = map.into_iter().collect();
    vec.sort_by(|a, b| b.1.cmp(&a.1));
    vec
}

async fn fetch_single_steam_name(id: String) -> Option<(String, (String, Option<String>))> {
    let url = format!(
        "https://store.steampowered.com/api/appdetails?appids={}&filters=basic",
        id
    );
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(4),
        tokio::process::Command::new("curl")
            .args(["-fsS", "--max-time", "4", &url])
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let json_val: serde_json::Value = serde_json::from_str(&stdout).ok()?;
    let app_obj = json_val.get(&id)?;
    if !app_obj.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let data = app_obj.get("data")?;
    let name = data
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?
        .to_string();
    let cover_url = data
        .get("header_image")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    Some((id, (name, cover_url)))
}

async fn get_cached_steam_names(app_ids: &[String]) -> HashMap<String, (String, Option<String>)> {
    let mut result = HashMap::new();
    if app_ids.is_empty() {
        return result;
    }

    let cache_dir = expand_tilde("~/.cache/sane-console");
    let cache_file = cache_dir.join("steam-names.json");
    let mut cache_map: HashMap<String, (String, Option<String>)> = HashMap::new();
    if let Ok(content) = fs::read_to_string(&cache_file) {
        if let Ok(parsed) = serde_json::from_str::<HashMap<String, (String, Option<String>)>>(&content) {
            cache_map = parsed;
        }
    }

    let mut missing = Vec::new();
    for id in app_ids {
        if let Some(val) = cache_map.get(id) {
            result.insert(id.clone(), val.clone());
        } else {
            missing.push(id.clone());
        }
    }

    if !missing.is_empty() {
        let mut handles = Vec::new();
        for id in missing {
            handles.push(tokio::spawn(fetch_single_steam_name(id)));
        }
        for h in handles {
            if let Ok(Some((id, tuple))) = h.await {
                cache_map.insert(id.clone(), tuple.clone());
                result.insert(id, tuple);
            }
        }
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::write(&cache_file, serde_json::to_string(&cache_map).unwrap_or_default());
    }

    // Fallback for any still missing (offline / failed API)
    for id in app_ids {
        if !result.contains_key(id) {
            let local_cover_dir = expand_tilde(&format!("~/.local/share/Steam/appcache/librarycache/{}", id));
            let mut cover_url = None;
            if let Ok(entries) = fs::read_dir(local_cover_dir) {
                for entry in entries.filter_map(|e| e.ok()) {
                    let p = entry.path();
                    if let Some(s) = p.to_str() {
                        if s.ends_with("_library_600x900.jpg") || s.ends_with("_header.jpg") {
                            cover_url = Some(s.to_string());
                            break;
                        }
                    }
                }
            }
            let tuple = (format!("Steam App {}", id), cover_url);
            result.insert(id.clone(), tuple);
        }
    }

    result
}

pub async fn search_steam_catalog(query: &str, cfg: &AppConfig) -> Vec<SteamCatalogItem> {
    let installed_set = get_installed_app_ids(cfg);
    let library_pairs = get_user_library_app_ids();
    let library_map: HashMap<String, u64> = library_pairs.into_iter().collect();

    let trimmed = query.trim();
    if !trimmed.is_empty() {
        // Solo mostrar juegos que pertenecen a la biblioteca del usuario (cero catálogo de tienda).
        let mut items = Vec::new();
        let client = reqwest_or_curl_search(trimmed).await;
        for raw in client {
            let app_id = raw.id;
            let installed = installed_set.contains(&app_id);
            let in_library = library_map.contains_key(&app_id) || installed;
            if !in_library {
                continue;
            }
            items.push(SteamCatalogItem {
                app_id,
                name: raw.name,
                cover_url: raw.tiny_image,
                installed,
                in_library: true,
            });
        }
        // Priorizar no instalados primero, luego alfabético.
        items.sort_by(|a, b| {
            a.installed
                .cmp(&b.installed)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        items
    } else {
        // Query empty: up to 8 app_id from localconfig.vdf not installed, highest LastPlayed
        let mut not_installed: Vec<(String, u64)> = library_map
            .into_iter()
            .filter(|(id, _)| !installed_set.contains(id))
            .collect();
        not_installed.sort_by(|a, b| b.1.cmp(&a.1));
        not_installed.truncate(8);

        let ids: Vec<String> = not_installed.into_iter().map(|(id, _)| id).collect();
        let names_covers = get_cached_steam_names(&ids).await;

        let mut items = Vec::new();
        for id in ids {
            let (name, cover_url) = names_covers.get(&id).cloned().unwrap_or((format!("Steam App {}", id), None));
            items.push(SteamCatalogItem {
                app_id: id,
                name,
                cover_url,
                installed: false,
                in_library: true,
            });
        }
        items
    }
}

#[derive(Clone, Debug)]
struct RawSearchItem {
    id: String,
    name: String,
    tiny_image: Option<String>,
}

async fn reqwest_or_curl_search(query: &str) -> Vec<RawSearchItem> {
    let mut results = Vec::new();
    // Use tokio::process::Command with curl as specified in Doctrine
    let output = tokio::process::Command::new("curl")
        .arg("-fsS")
        .arg("--max-time")
        .arg("4")
        .arg("--get")
        .arg("--data-urlencode")
        .arg(format!("term={}", query))
        .arg("--data-urlencode")
        .arg("l=spanish")
        .arg("--data-urlencode")
        .arg("cc=cl")
        .arg("https://store.steampowered.com/api/storesearch/")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    if let Ok(out) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&stdout) {
                if let Some(items_arr) = val.get("items").and_then(|v| v.as_array()) {
                    for item in items_arr.iter().take(10) {
                        let id = item.get("id")
                            .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
                            .unwrap_or_default();
                        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("Unknown").to_string();
                        let tiny_image = item.get("tiny_image").and_then(|v| v.as_str()).map(|s| s.to_string());
                        if !id.is_empty() {
                            results.push(RawSearchItem { id, name, tiny_image });
                        }
                    }
                }
            }
        }
    }
    results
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

    #[test]
    fn test_parse_storesearch_json() {
        let json_data = r#"{
            "total": 1,
            "items": [
                {
                    "id": 730,
                    "name": "Counter-Strike 2",
                    "tiny_image": "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/730/capsule_sm_120.jpg"
                }
            ]
        }"#;
        let val: serde_json::Value = serde_json::from_str(json_data).unwrap();
        let items_arr = val.get("items").unwrap().as_array().unwrap();
        assert_eq!(items_arr.len(), 1);
        let id = items_arr[0].get("id").unwrap().as_i64().unwrap().to_string();
        let name = items_arr[0].get("name").unwrap().as_str().unwrap();
        assert_eq!(id, "730");
        assert_eq!(name, "Counter-Strike 2");
    }

    #[test]
    fn test_parse_localconfig_vdf() {
        let vdf_data = r#"
        "AppState"
        {
            "730"
            {
                "LastPlayed" "1710000000"
                "Playtime" "120"
            }
            "10"
            {
                "cloud" "1"
            }
        }
        "#;
        let entries = parse_localconfig_vdf_entries(vdf_data);
        assert!(!entries.is_empty());
        let ids: HashSet<String> = entries.into_iter().map(|(id, _)| id).collect();
        assert!(ids.contains("730") || ids.contains("10"));
    }
}
