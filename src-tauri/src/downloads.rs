use crate::config::expand_tilde;
use crate::library::is_steam_tool;
use crate::types::AppConfig;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const FLAG_UPDATE_REQUIRED: u32 = 2;
const FLAG_FULLY_INSTALLED: u32 = 4;
const FLAG_STAGING: u32 = 256;
const FLAG_UPDATE_PAUSED: u32 = 512;
const FLAG_UPDATE_RUNNING: u32 = 1024;
const FLAG_PREALLOCATING: u32 = 2048;
const FLAG_VALIDATING: u32 = 65536;

#[derive(Clone, Debug, Serialize)]
pub struct SteamDownload {
    pub app_id: String,
    pub name: String,
    pub state_flags: u32,
    pub bytes_downloaded: u64,
    pub bytes_to_download: u64,
    pub size_on_disk: u64,
    pub progress_pct: f64,
    pub active: bool,
    pub status: String, // "downloading" | "update_pending" | "installed"
    pub library_path: String,
    #[serde(default)]
    pub cover_url: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct EpicCatalogItem {
    pub item_id: String,
    pub app_name: String,
    pub title: String,
    pub cover_url: Option<String>,
    pub installed: bool,
    pub install_dir: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct CachedSteamMeta {
    name: String,
    cover_url: Option<String>,
    app_type: String,
    ok: bool,
}

fn classify_steam_state(
    state_flags: u32,
    bytes_downloaded: u64,
    bytes_to_download: u64,
) -> (bool, &'static str, f64) {
    if state_flags == FLAG_FULLY_INSTALLED {
        return (false, "installed", 100.0);
    }
    let is_downloading = (state_flags
        & (FLAG_UPDATE_RUNNING | FLAG_STAGING | FLAG_PREALLOCATING | FLAG_VALIDATING))
        != 0;
    let is_update_pending =
        !is_downloading && (state_flags & (FLAG_UPDATE_REQUIRED | FLAG_UPDATE_PAUSED)) != 0;
    let active = is_downloading || is_update_pending;
    let status = if is_downloading {
        "downloading"
    } else if is_update_pending {
        "update_pending"
    } else {
        "installed"
    };
    let progress_pct = if !active && (state_flags & FLAG_FULLY_INSTALLED) != 0 {
        100.0
    } else if bytes_to_download > 0 {
        (bytes_downloaded as f64 / bytes_to_download as f64 * 100.0).clamp(0.0, 100.0)
    } else if (state_flags & FLAG_FULLY_INSTALLED) != 0 {
        100.0
    } else {
        0.0
    };
    (active, status, progress_pct)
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

    let cover_root = configured
        .iter()
        .find(|p| p.is_dir())
        .or_else(|| libraries.iter().find(|p| p.is_dir()))
        .cloned()
        .unwrap_or_default();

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
                if is_steam_tool(&name, &app_id) {
                    continue;
                }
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
                let size_on_disk = parse_acf_field(&content, "sizeondisk")
                    .or_else(|| parse_acf_field(&content, "SizeOnDisk"))
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);

                let (active, status, progress_pct) =
                    classify_steam_state(state_flags, bytes_downloaded, bytes_to_download);

                let (mut cover_url, _) = crate::library::find_steam_cover(library, &app_id);
                if cover_url.is_none() && !cover_root.as_os_str().is_empty() {
                    cover_url = crate::library::find_steam_cover(&cover_root, &app_id).0;
                }

                downloads.push(SteamDownload {
                    app_id,
                    name,
                    state_flags,
                    bytes_downloaded,
                    bytes_to_download,
                    size_on_disk,
                    progress_pct,
                    active,
                    status: status.to_string(),
                    library_path: lib_path_str.clone(),
                    cover_url,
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

pub async fn trigger_steam_uninstall(app_id: &str) -> Result<(), String> {
    if app_id.trim().is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("app_id inválido: '{}'", app_id));
    }
    let url = format!("steam://uninstall/{}", app_id);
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

pub async fn trigger_steam_validate(app_id: &str) -> Result<(), String> {
    if app_id.trim().is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("app_id inválido: '{}'", app_id));
    }
    let url = format!("steam://validate/{}", app_id);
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

fn pick_epic_cover(key_images: &[serde_json::Value]) -> Option<String> {
    for want in [
        "DieselGameBox",
        "OfferImageWide",
        "DieselStoreFrontWide",
        "DieselGameBoxTall",
        "OfferImageTall",
        "Featured",
        "Thumbnail",
    ] {
        for img in key_images {
            if img.get("type").and_then(|v| v.as_str()) == Some(want) {
                if let Some(url) = img
                    .get("url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                {
                    return Some(url.to_string());
                }
            }
        }
    }
    None
}

/// Lee los juegos propios de Epic Games desde el caché local de EGLv2 (sin red ni CLI externo).
pub fn list_epic_catalog_from(eglv2_dir: &Path, query: &str) -> Vec<EpicCatalogItem> {
    let mut installed_map: HashMap<String, (bool, Option<String>)> = HashMap::new();
    if let Ok(raw) = fs::read_to_string(eglv2_dir.join("installations.jsonl")) {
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
            let complete = val.get("complete").and_then(|v| v.as_bool()).unwrap_or(false);
            let dir_opt = val
                .get("dir")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(String::from);
            let dir_exists = dir_opt
                .as_deref()
                .map(|d| Path::new(d).is_dir())
                .unwrap_or(false);
            installed_map.insert(item_id.to_string(), (complete || dir_exists, dir_opt));
        }
    }

    let mut catalog_meta: HashMap<String, (String, Option<String>)> = HashMap::new();
    if let Ok(raw) = fs::read_to_string(eglv2_dir.join("cache/prod/catalog-cache.json")) {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(items) = val.get("items").and_then(|v| v.as_object()) {
                for (item_id, entry) in items {
                    let Some(item) = entry.get("item") else {
                        continue;
                    };
                    let title = item
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let cover = item
                        .get("keyImages")
                        .and_then(|v| v.as_array())
                        .and_then(|arr| pick_epic_cover(arr));
                    catalog_meta.insert(item_id.clone(), (title, cover));
                }
            }
        }
    }

    let mut items: Vec<EpicCatalogItem> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let q = query.trim().to_ascii_lowercase();

    let account_dir = eglv2_dir.join("cache/prod/account");
    if let Ok(entries) = fs::read_dir(&account_dir) {
        for entry in entries.filter_map(Result::ok) {
            let lib_path = entry.path().join("library-cache.json");
            let Ok(raw) = fs::read_to_string(&lib_path) else {
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let Some(arr) = val.get("items").and_then(|v| v.as_array()) else {
                continue;
            };
            for rec in arr {
                let rec_type = rec.get("recordType").and_then(|v| v.as_str()).unwrap_or("");
                if !rec_type.eq_ignore_ascii_case("APPLICATION") {
                    continue;
                }
                let Some(app_id) = rec.get("appId") else {
                    continue;
                };
                let Some(item_id) = app_id
                    .get("itemId")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                if !seen.insert(item_id.to_string()) {
                    continue;
                }
                let app_name = app_id
                    .get("appName")
                    .and_then(|v| v.as_str())
                    .unwrap_or(item_id)
                    .to_string();
                let (cat_title, cover_url) = catalog_meta
                    .get(item_id)
                    .cloned()
                    .unwrap_or((String::new(), None));
                let title = if cat_title.is_empty() {
                    app_name.clone()
                } else {
                    cat_title
                };
                if !q.is_empty()
                    && !title.to_ascii_lowercase().contains(&q)
                    && !app_name.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                let (installed, install_dir) = installed_map
                    .get(item_id)
                    .cloned()
                    .unwrap_or((false, None));
                items.push(EpicCatalogItem {
                    item_id: item_id.to_string(),
                    app_name,
                    title,
                    cover_url,
                    installed,
                    install_dir,
                });
            }
        }
    }

    items.sort_by(|a, b| {
        b.installed
            .cmp(&a.installed)
            .then_with(|| a.title.to_ascii_lowercase().cmp(&b.title.to_ascii_lowercase()))
    });
    if q.is_empty() {
        items.truncate(24);
    }
    items
}

pub fn list_epic_catalog(query: &str, _cfg: &AppConfig) -> Vec<EpicCatalogItem> {
    let dir = expand_tilde("~/.local/share/com.epicgames.eglv2");
    list_epic_catalog_from(&dir, query)
}

fn get_installed_app_ids(cfg: &AppConfig) -> HashSet<String> {
    let snapshot = scan_steam_downloads(cfg);
    snapshot.downloads.into_iter().map(|d| d.app_id).collect()
}

fn parse_localconfig_vdf_entries(content: &str) -> Vec<(String, u64, u64)> {
    // Extrae (app_id, LastPlayed, Playtime) desde los bloques numéricos de localconfig.vdf.
    let mut results = Vec::new();
    let bytes = content.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'{' {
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
                    if upper.contains("lastplayed") || upper.contains("playtime") || upper.contains("cloud") {
                        let last_played = parse_acf_field(block_content, "LastPlayed")
                            .or_else(|| parse_acf_field(block_content, "lastplayed"))
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                        let playtime = parse_acf_field(block_content, "Playtime")
                            .or_else(|| parse_acf_field(block_content, "playtime"))
                            .and_then(|s| s.parse::<u64>().ok())
                            .unwrap_or(0);
                        results.push((candidate, last_played, playtime));
                    }
                }
            }
        }
        i += 1;
    }
    results
}

fn get_user_library_app_ids(include_librarycache: bool) -> Vec<(String, u64, u64)> {
    let mut map: HashMap<String, (u64, u64)> = HashMap::new();
    let base = expand_tilde("~/.local/share/Steam/userdata");
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.filter_map(|e| e.ok()) {
            let user_cfg = entry.path().join("config");
            if include_librarycache {
                if let Ok(lc_entries) = fs::read_dir(user_cfg.join("librarycache")) {
                    for lc in lc_entries.filter_map(|e| e.ok()) {
                        if let Some(stem) = lc
                            .path()
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .filter(|s| !s.is_empty() && *s != "0" && s.chars().all(|c| c.is_ascii_digit()))
                        {
                            map.entry(stem.to_string()).or_insert((0, 0));
                        }
                    }
                }
            }
            let localconfig = user_cfg.join("localconfig.vdf");
            if let Ok(content) = fs::read_to_string(localconfig) {
                for (id, lp, pt) in parse_localconfig_vdf_entries(&content) {
                    let entry = map.entry(id).or_insert((0, 0));
                    if lp > entry.0 {
                        entry.0 = lp;
                    }
                    if pt > entry.1 {
                        entry.1 = pt;
                    }
                }
            }
        }
    }
    let mut vec: Vec<(String, u64, u64)> = map
        .into_iter()
        .map(|(id, (lp, pt))| (id, lp, pt))
        .collect();
    vec.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
    vec
}

async fn fetch_single_steam_name(id: String) -> (String, CachedSteamMeta) {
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
    .await;
    if let Ok(Ok(out)) = output {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(&stdout) {
                if let Some(app_obj) = json_val.get(&id) {
                    if app_obj.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
                        if let Some(data) = app_obj.get("data") {
                            let name = data
                                .get("name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let app_type = data
                                .get("type")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_ascii_lowercase();
                            let cover_url = data
                                .get("header_image")
                                .and_then(|v| v.as_str())
                                .map(|s| s.to_string());
                            if !name.is_empty() {
                                return (
                                    id,
                                    CachedSteamMeta {
                                        name,
                                        cover_url,
                                        app_type,
                                        ok: true,
                                    },
                                );
                            }
                        }
                    }
                    // La API respondió explícitamente success=false (app retirada / no válida).
                    return (
                        id,
                        CachedSteamMeta {
                            name: String::new(),
                            cover_url: None,
                            app_type: String::new(),
                            ok: false,
                        },
                    );
                }
            }
        }
    }
    (
        id,
        CachedSteamMeta {
            name: String::new(),
            cover_url: None,
            app_type: String::new(),
            ok: false,
        },
    )
}

async fn get_cached_steam_names(app_ids: &[String]) -> HashMap<String, CachedSteamMeta> {
    let mut result = HashMap::new();
    if app_ids.is_empty() {
        return result;
    }

    let cache_dir = expand_tilde("~/.cache/sane-console");
    let cache_file = cache_dir.join("steam-names-v2.json");
    let mut cache_map: HashMap<String, CachedSteamMeta> = HashMap::new();
    if let Ok(content) = fs::read_to_string(&cache_file) {
        if let Ok(parsed) = serde_json::from_str::<HashMap<String, CachedSteamMeta>>(&content) {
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
            if let Ok((id, meta)) = h.await {
                cache_map.insert(id.clone(), meta.clone());
                result.insert(id, meta);
            }
        }
        let _ = fs::create_dir_all(&cache_dir);
        let _ = fs::write(&cache_file, serde_json::to_string(&cache_map).unwrap_or_default());
    }

    result
}

pub async fn search_steam_catalog(query: &str, cfg: &AppConfig) -> Vec<SteamCatalogItem> {
    let installed_set = get_installed_app_ids(cfg);

    let trimmed = query.trim();
    if !trimmed.is_empty() {
        let library_pairs = get_user_library_app_ids(true);
        let library_set: HashSet<String> = library_pairs.into_iter().map(|(id, _, _)| id).collect();
        let mut items = Vec::new();
        let client = reqwest_or_curl_search(trimmed).await;
        for raw in client {
            let app_id = raw.id;
            if is_steam_tool(&raw.name, &app_id) {
                continue;
            }
            let installed = installed_set.contains(&app_id);
            let in_library = library_set.contains(&app_id) || installed;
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
        items.sort_by(|a, b| {
            a.installed
                .cmp(&b.installed)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
        });
        items
    } else {
        // Solo apps reales jugadas/con tiempo en localconfig.vdf (sin ruido de librarycache).
        let mut not_installed: Vec<(String, u64, u64)> = get_user_library_app_ids(false)
            .into_iter()
            .filter(|(id, lp, pt)| !installed_set.contains(id) && (*lp > 0 || *pt > 0))
            .collect();
        not_installed.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| b.2.cmp(&a.2)));
        not_installed.truncate(24);

        let ids: Vec<String> = not_installed.into_iter().map(|(id, _, _)| id).collect();
        let meta_map = get_cached_steam_names(&ids).await;

        let mut items = Vec::new();
        for id in ids {
            let Some(meta) = meta_map.get(&id) else {
                continue;
            };
            if !meta.ok || meta.app_type != "game" {
                continue;
            }
            if is_steam_tool(&meta.name, &id) || meta.name.to_ascii_lowercase().contains("playtest") {
                continue;
            }
            items.push(SteamCatalogItem {
                app_id: id,
                name: meta.name.clone(),
                cover_url: meta.cover_url.clone(),
                installed: false,
                in_library: true,
            });
            if items.len() >= 8 {
                break;
            }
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
            monitors: MonitorsConfig {
                primary: String::new(),
                secondary: String::new(),
                disable_secondary_on_tv_mobile: false,
            },
            paths: PathsConfig {
                niri_active_mode: String::new(),
                steam_libraries: vec![root.to_string_lossy().into_owned()],
                dolphin_ini: String::new(),
                epic_appimage: String::new(),
                epic_games_dir: String::new(),
                pepomote_bin: String::new(),
                spotifast_bin: String::new(),
                sanerec_bin: String::new(),
                vesktop_bin: String::new(),
                web_browser_bin: String::new(),
                vacuumtube_cmd: Vec::new(),
                netflix_cmd: Vec::new(),
                crunchyroll_cmd: Vec::new(),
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
        let ids: HashSet<String> = entries.into_iter().map(|(id, _, _)| id).collect();
        assert!(ids.contains("730") || ids.contains("10"));
    }

    #[test]
    fn installed_flag_4_ignores_stale_bytes_and_excludes_tools() {
        let (active, status, pct) = classify_steam_state(4, 0, 5_357_488);
        assert!(!active);
        assert_eq!(status, "installed");
        assert_eq!(pct, 100.0);

        let (dl_active, dl_status, dl_pct) = classify_steam_state(1024, 500, 1000);
        assert!(dl_active);
        assert_eq!(dl_status, "downloading");
        assert_eq!(dl_pct, 50.0);

        let root = temp_dir("steam-filter-tools");
        fs::create_dir_all(root.join("steamapps")).unwrap();
        fs::write(
            root.join("steamapps/appmanifest_1628350.acf"),
            "\"AppState\"\n{\n  \"appid\" \"1628350\"\n  \"name\" \"Steam Linux Runtime 3.0 (sniper)\"\n  \"StateFlags\" \"4\"\n  \"BytesToDownload\" \"5357488\"\n  \"BytesDownloaded\" \"0\"\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("steamapps/appmanifest_228980.acf"),
            "\"AppState\"\n{\n  \"appid\" \"228980\"\n  \"name\" \"Steamworks Common Redistributables\"\n  \"StateFlags\" \"4\"\n}\n",
        )
        .unwrap();
        fs::write(
            root.join("steamapps/appmanifest_1091500.acf"),
            "\"AppState\"\n{\n  \"appid\" \"1091500\"\n  \"name\" \"Cyberpunk 2077\"\n  \"StateFlags\" \"4\"\n  \"SizeOnDisk\" \"72409757261\"\n  \"BytesToDownload\" \"68816643840\"\n  \"BytesDownloaded\" \"0\"\n}\n",
        )
        .unwrap();

        let cfg = AppConfig {
            default_mode: Mode::Gaming,
            default_profile: GamingProfile::Pc,
            monitors: MonitorsConfig {
                primary: String::new(),
                secondary: String::new(),
                disable_secondary_on_tv_mobile: false,
            },
            paths: PathsConfig {
                niri_active_mode: String::new(),
                steam_libraries: vec![root.to_string_lossy().into_owned()],
                dolphin_ini: String::new(),
                epic_appimage: String::new(),
                epic_games_dir: String::new(),
                pepomote_bin: String::new(),
                spotifast_bin: String::new(),
                sanerec_bin: String::new(),
                vesktop_bin: String::new(),
                web_browser_bin: String::new(),
                vacuumtube_cmd: Vec::new(),
                netflix_cmd: Vec::new(),
                crunchyroll_cmd: Vec::new(),
            },
            gamescope: GamescopeConfig { default_width: 0, default_height: 0, refresh_hz: 0, extra_args: Vec::new() },
            custom_games: Vec::new(),
            app_overrides: HashMap::new(),
        };

        let snapshot = scan_steam_downloads(&cfg);
        assert_eq!(snapshot.downloads.len(), 1);
        assert_eq!(snapshot.downloads[0].app_id, "1091500");
        assert!(!snapshot.downloads[0].active);
        assert_eq!(snapshot.downloads[0].status, "installed");
        assert_eq!(snapshot.downloads[0].progress_pct, 100.0);
        assert_eq!(snapshot.downloads[0].size_on_disk, 72_409_757_261);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn reads_epic_catalog_from_eglv2_cache() {
        let root = temp_dir("epic-cat");
        let acc = root.join("cache/prod/account/u1");
        let fn_dir = root.join("Fortnite");
        fs::create_dir_all(&acc).unwrap();
        fs::create_dir_all(&fn_dir).unwrap();

        fs::write(
            root.join("installations.jsonl"),
            format!(
                "{{\"itemId\":\"fn1\",\"complete\":true,\"dir\":\"{}\"}}\n",
                fn_dir.to_string_lossy()
            ),
        )
        .unwrap();
        fs::write(
            root.join("cache/prod/catalog-cache.json"),
            r#"{"items":{"fn1":{"item":{"title":"Fortnite","keyImages":[{"type":"DieselGameBox","url":"https://cdn.example/fn.jpg"}]}},"aw1":{"item":{"title":"Alan Wake","keyImages":[{"type":"DieselGameBoxTall","url":"https://cdn.example/aw.jpg"}]}}}}"#,
        )
        .unwrap();
        fs::write(
            acc.join("library-cache.json"),
            r#"{"items":[{"recordType":"APPLICATION","appId":{"itemId":"aw1","appName":"Heron"}},{"recordType":"APPLICATION","appId":{"itemId":"fn1","appName":"Fortnite"}},{"recordType":"DLC","appId":{"itemId":"dlc1","appName":"Extra"}}]}"#,
        )
        .unwrap();

        let all = list_epic_catalog_from(&root, "");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].title, "Fortnite");
        assert!(all[0].installed);
        assert_eq!(all[0].cover_url.as_deref(), Some("https://cdn.example/fn.jpg"));
        assert_eq!(all[1].title, "Alan Wake");
        assert!(!all[1].installed);

        let filtered = list_epic_catalog_from(&root, "wake");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].item_id, "aw1");

        let _ = fs::remove_dir_all(&root);
    }
}
