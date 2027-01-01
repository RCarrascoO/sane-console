use crate::config;
use crate::types::{AppConfig, ArtworkStatus, ArtworkUpdate, GameEntry, GameSource};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};
use tokio::process::Command;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "webp"];
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const MISS_TTL: Duration = Duration::from_secs(86_400);

pub fn cache_dir() -> PathBuf {
    if let Some(cache_home) = std::env::var_os("XDG_CACHE_HOME") {
        if !cache_home.is_empty() {
            return PathBuf::from(cache_home).join("sane-console/covers");
        }
    }
    config::expand_tilde("~/.cache/sane-console/covers")
}

pub fn cache_key(game_id: &str) -> String {
    let prefix: String = game_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(40)
        .collect();
    let hash = game_id
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        });
    format!("{prefix}_{hash:016x}")
}

pub fn cached_art_for_in(dir: &Path, game_id: &str) -> (Option<String>, Option<String>) {
    let key = cache_key(game_id);
    let find = |kind: &str| {
        IMAGE_EXTENSIONS.iter().find_map(|ext| {
            let path = dir.join(format!("{key}_{kind}.{ext}"));
            path.is_file().then(|| path.to_string_lossy().into_owned())
        })
    };
    (find("cover"), find("hero"))
}

pub fn cached_art_for(game_id: &str) -> (Option<String>, Option<String>) {
    cached_art_for_in(&cache_dir(), game_id)
}

pub fn gametdb_urls_for_id(game_id: &str) -> Vec<String> {
    let bytes = game_id.as_bytes();
    if bytes.len() != 6
        || !bytes
            .iter()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit())
    {
        return Vec::new();
    }
    let languages: &[&str] = match bytes[3] {
        b'E' => &["US", "EN", "ES"],
        b'J' => &["JA", "EN", "ES", "US"],
        b'K' => &["KO", "EN", "US"],
        _ => &["ES", "EN", "US"],
    };
    languages
        .iter()
        .map(|lang| format!("https://art.gametdb.com/wii/cover/{lang}/{game_id}.png"))
        .collect()
}

pub fn is_allowed_art_url(url: &str) -> bool {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let authority = url[8..].split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    [
        "art.gametdb.com",
        "cdn2.steamgriddb.com",
        "cdn.steamgriddb.com",
        "shared.akamai.steamstatic.com",
        "shared.fastly.steamstatic.com",
        "steamcdn-a.akamaihd.net",
    ]
    .iter()
    .any(|host| authority.eq_ignore_ascii_case(host))
}

pub fn detect_image_ext(bytes: &[u8]) -> Option<&'static str> {
    if !(512..=MAX_IMAGE_BYTES).contains(&bytes.len()) {
        return None;
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if bytes.get(0..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}

fn title_tokens(text: &str) -> HashSet<String> {
    let mut tokens = HashSet::new();
    let mut token = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                token.push(lower);
            }
        } else if !token.is_empty() {
            tokens.insert(std::mem::take(&mut token));
        }
    }
    if !token.is_empty() {
        tokens.insert(token);
    }
    tokens
}

pub fn title_similarity(query: &str, candidate: &str) -> f64 {
    let query_tokens = title_tokens(query);
    let candidate_tokens = title_tokens(candidate);
    if query_tokens.is_empty() || candidate_tokens.is_empty() {
        return 0.0;
    }
    let intersection = query_tokens.intersection(&candidate_tokens).count();
    let union = query_tokens.union(&candidate_tokens).count();
    let similarity = intersection as f64 / union as f64;
    if query_tokens.len() >= 2
        && query_tokens.is_subset(&candidate_tokens)
        && candidate_tokens.len() <= query_tokens.len() + 1
    {
        similarity.max(0.85)
    } else {
        similarity
    }
}

fn strip_parentheticals(text: &str) -> String {
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut cleaned = String::new();
    let mut previous_space = true;

    for ch in text.chars() {
        if ch == '(' {
            paren_depth = paren_depth.saturating_add(1);
        } else if ch == '[' {
            bracket_depth = bracket_depth.saturating_add(1);
        } else if ch == ')' {
            paren_depth = paren_depth.saturating_sub(1);
        } else if ch == ']' {
            bracket_depth = bracket_depth.saturating_sub(1);
        } else if paren_depth == 0 && bracket_depth == 0 {
            if ch.is_whitespace() {
                if !previous_space {
                    cleaned.push(' ');
                    previous_space = true;
                }
            } else {
                cleaned.push(ch);
                previous_space = false;
            }
        }
    }

    cleaned.trim().to_string()
}

fn best_title_similarity(query: &str, candidate: &str) -> f64 {
    title_similarity(query, candidate).max(title_similarity(query, &strip_parentheticals(candidate)))
}

pub fn parse_steamgriddb_first_id(json: &str) -> Option<u64> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()?
        .get("data")?
        .as_array()?
        .first()?
        .get("id")?
        .as_u64()
}

pub fn parse_steamgriddb_first_url(json: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(json).ok()?;
    let url = value
        .get("data")?
        .as_array()?
        .first()?
        .get("url")?
        .as_str()?;
    is_allowed_art_url(url).then(|| url.to_string())
}

pub fn parse_steamgriddb_public_best_url(json: &str, query: &str, want_portrait: bool) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(json).ok()?;
    let games = value.get("data")?.get("games")?.as_array()?;
    let mut best_game: Option<(f64, String)> = None;

    for game in games {
        let Some(name) = game
            .get("game")
            .and_then(|meta| meta.get("name"))
            .and_then(|name| name.as_str())
        else {
            continue;
        };
        let similarity = best_title_similarity(query, name);
        if similarity < 0.6 {
            continue;
        }
        let assets = match game.get("assets").and_then(|assets| assets.as_array()) {
            Some(assets) => assets,
            None => continue,
        };
        let mut best_asset: Option<(u64, u64, u64, String)> = None;

        for asset in assets {
            if asset.get("nsfw").and_then(|v| v.as_bool()) == Some(true)
                || asset.get("is_deleted").and_then(|v| v.as_bool()) == Some(true)
                || asset.get("is_animated").and_then(|v| v.as_bool()) == Some(true)
            {
                continue;
            }
            let Some(url) = asset.get("url").and_then(|v| v.as_str()) else {
                continue;
            };
            if !is_allowed_art_url(url) {
                continue;
            }
            let width = asset.get("width").and_then(|v| v.as_u64()).unwrap_or(0);
            let height = asset.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
            let tier = if want_portrait {
                if width == 600 && height == 900 {
                    3
                } else if height > width && height * 10 >= width * 13 {
                    2
                } else if width == height && width > 0 {
                    1
                } else {
                    0
                }
            } else if width > height {
                1
            } else {
                0
            };
            let hearts = asset.get("hearts").and_then(|v| v.as_u64()).unwrap_or(0);
            let upvotes = asset.get("upvotes").and_then(|v| v.as_u64()).unwrap_or(0);
            let downloads = asset.get("downloads").and_then(|v| v.as_u64()).unwrap_or(0);
            let score = (tier, hearts.saturating_mul(2).saturating_add(upvotes), downloads);
            let replace = match &best_asset {
                Some((best_tier, best_engagement, best_downloads, _)) => {
                    score > (*best_tier, *best_engagement, *best_downloads)
                }
                None => true,
            };
            if replace {
                best_asset = Some((tier, hearts.saturating_mul(2).saturating_add(upvotes), downloads, url.to_string()));
            }
        }

        if let Some((_, _, _, url)) = best_asset {
            match &best_game {
                Some((best_similarity, _)) if similarity <= *best_similarity => {}
                _ => best_game = Some((similarity, url)),
            }
        }
    }

    best_game.map(|(_, url)| url)
}

pub fn parse_steam_store_best_appid(json: &str, title: &str) -> Option<u64> {
    let value = serde_json::from_str::<serde_json::Value>(json).ok()?;
    let items = value.get("items")?.as_array()?;
    items
        .iter()
        .filter_map(|item| {
            let id = item.get("id")?.as_u64().or_else(|| {
                item.get("id")?
                    .as_str()
                    .and_then(|raw| raw.parse::<u64>().ok())
            })?;
            let name = item.get("name")?.as_str()?;
            let similarity = title_similarity(title, name);
            (similarity >= 0.6).then_some((id, similarity))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id)
}

async fn curl_get_bytes(url: &str, bearer: Option<&str>, max_bytes: usize) -> Option<Vec<u8>> {
    let mut command = Command::new("curl");
    command
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "6",
            "--max-filesize",
        ])
        .arg(max_bytes.to_string());
    if let Some(key) = bearer {
        if key.chars().any(|c| c.is_control()) {
            return None;
        }
        command.args(["-H", &format!("Authorization: Bearer {key}")]);
    }
    command.arg(url);
    let output = tokio::time::timeout(Duration::from_secs(8), command.output())
        .await
        .ok()?
        .ok()?;
    (output.status.success() && output.stdout.len() <= max_bytes).then_some(output.stdout)
}

async fn curl_post_json(url: &str, json_body: &str, max_bytes: usize) -> Option<String> {
    let mut command = Command::new("curl");
    command
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--max-time",
            "6",
            "--max-filesize",
            &max_bytes.to_string(),
            "-A",
            "sane-console",
            "-H",
            "Content-Type: application/json",
            "--data-raw",
            json_body,
            url,
        ]);
    let output = tokio::time::timeout(Duration::from_secs(8), command.output())
        .await
        .ok()?
        .ok()?;
    if output.status.success() && output.stdout.len() <= max_bytes {
        String::from_utf8(output.stdout).ok()
    } else {
        None
    }
}

async fn download_image_to(dir: &Path, key: &str, kind: &str, url: &str) -> Option<String> {
    if !is_allowed_art_url(url) {
        return None;
    }
    let bytes = curl_get_bytes(url, None, MAX_IMAGE_BYTES).await?;
    let ext = detect_image_ext(&bytes)?;
    std::fs::create_dir_all(dir).ok()?;
    let destination = dir.join(format!("{key}_{kind}.{ext}"));
    let temporary = dir.join(format!("{key}_{kind}.tmp"));
    std::fs::write(&temporary, bytes).ok()?;
    for old_ext in IMAGE_EXTENSIONS {
        let _ = std::fs::remove_file(dir.join(format!("{key}_{kind}.{old_ext}")));
    }
    std::fs::rename(&temporary, &destination).ok()?;
    Some(destination.to_string_lossy().into_owned())
}

fn is_miss_fresh_in(dir: &Path, key: &str) -> bool {
    let miss_path = dir.join(format!("{key}.miss"));
    let Ok(metadata) = std::fs::metadata(&miss_path) else {
        return false;
    };
    if std::fs::read(&miss_path).ok().as_deref() != Some(b"v2") {
        return false;
    }
    metadata
        .modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age < MISS_TTL)
}

fn write_miss_in(dir: &Path, key: &str) {
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(dir.join(format!("{key}.miss")), b"v2");
    }
}

fn clear_miss_in(dir: &Path, key: &str) {
    let _ = std::fs::remove_file(dir.join(format!("{key}.miss")));
}

pub fn clear_all_misses() {
    let Ok(entries) = std::fs::read_dir(cache_dir()) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) == Some("miss") {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn percent_encode(raw: &str) -> String {
    let mut encoded = String::new();
    for byte in raw.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(*byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

async fn response_text(url: &str, bearer: Option<&str>) -> Option<String> {
    let bytes = curl_get_bytes(url, bearer, 2 * 1024 * 1024).await?;
    String::from_utf8(bytes).ok()
}

async fn try_steamgriddb_image(
    dir: &Path,
    key: &str,
    kind: &str,
    endpoint: &str,
    api_key: &str,
) -> Option<String> {
    let body = response_text(endpoint, Some(api_key)).await?;
    let image_url = parse_steamgriddb_first_url(&body)?;
    download_image_to(dir, key, kind, &image_url).await
}

async fn try_steamgriddb_public_image(
    dir: &Path,
    key: &str,
    kind: &str,
    asset_type: &str,
    title: &str,
    want_portrait: bool,
) -> Option<String> {
    let json_body = serde_json::json!({
        "asset_type": asset_type,
        "term": title
    })
    .to_string();
    let body = curl_post_json(
        "https://www.steamgriddb.com/api/public/search/main/games",
        &json_body,
        2 * 1024 * 1024,
    )
    .await?;
    let image_url = parse_steamgriddb_public_best_url(&body, title, want_portrait)?;
    download_image_to(dir, key, kind, &image_url).await
}

pub async fn fetch_for_game(game: &GameEntry, api_key: &str, force: bool) -> Option<ArtworkUpdate> {
    if game.source == GameSource::Steam && !force {
        return None;
    }
    if !force && game.cover.is_some() && game.hero.is_some() {
        return None;
    }

    let dir = cache_dir();
    let key = cache_key(&game.id);
    if !force && is_miss_fresh_in(&dir, &key) {
        return None;
    }
    let mut cover = game.cover.clone();
    let mut hero = game.hero.clone();
    let mut updated_cover = false;
    let mut updated_hero = false;

    // Tier 1: GameTDB for Dolphin/Wii games.
    if game.source == GameSource::Dolphin && (cover.is_none() || force) {
        if let Some(app_id) = game.app_id.as_deref() {
            for url in gametdb_urls_for_id(app_id) {
                if let Some(path) = download_image_to(&dir, &key, "cover", &url).await {
                    cover = Some(path);
                    updated_cover = true;
                    break;
                }
            }
        }
    }

    // Tier 2a: SteamGridDB v2, when configured.
    let trimmed_key = api_key.trim();
    if !trimmed_key.is_empty() {
        let search_url = format!(
            "https://www.steamgriddb.com/api/v2/search/autocomplete/{}",
            percent_encode(&game.title)
        );
        if let Some(search_body) = response_text(&search_url, Some(trimmed_key)).await {
            if let Some(sgdb_id) = parse_steamgriddb_first_id(&search_body) {
                if cover.is_none() || force {
                    let cover_url = format!(
                        "https://www.steamgriddb.com/api/v2/grids/game/{sgdb_id}?dimensions=600x900&limit=1"
                    );
                    let mut new_cover =
                        try_steamgriddb_image(&dir, &key, "cover", &cover_url, trimmed_key).await;
                    if new_cover.is_none() {
                        let fallback_url = format!(
                            "https://www.steamgriddb.com/api/v2/grids/game/{sgdb_id}?limit=1"
                        );
                        new_cover =
                            try_steamgriddb_image(&dir, &key, "cover", &fallback_url, trimmed_key)
                                .await;
                    }
                    if new_cover.is_some() {
                        cover = new_cover;
                        updated_cover = true;
                    }
                }
                if hero.is_none() || force {
                    let hero_url =
                        format!("https://www.steamgriddb.com/api/v2/heroes/game/{sgdb_id}?limit=1");
                    if let Some(new_hero) =
                        try_steamgriddb_image(&dir, &key, "hero", &hero_url, trimmed_key).await
                    {
                        hero = Some(new_hero);
                        updated_hero = true;
                    }
                }
            }
        }
    }

    // Tier 2b: SteamGridDB public endpoint.
    if cover.is_none() || (force && !updated_cover) {
        if let Some(new_cover) = try_steamgriddb_public_image(
            &dir,
            &key,
            "cover",
            "grid",
            &game.title,
            true,
        )
        .await
        {
            cover = Some(new_cover);
            updated_cover = true;
        }
    }
    if hero.is_none() || (force && !updated_hero) {
        if let Some(new_hero) = try_steamgriddb_public_image(
            &dir,
            &key,
            "hero",
            "hero",
            &game.title,
            false,
        )
        .await
        {
            hero = Some(new_hero);
            updated_hero = true;
        }
    }

    // Tier 3: Steam Store.
    if cover.is_none() || (force && !updated_cover && !updated_hero) {
        let store_url = format!(
            "https://store.steampowered.com/api/storesearch/?term={}&l=english",
            percent_encode(&game.title)
        );
        if let Some(body) = response_text(&store_url, None).await {
            if let Some(app_id) = parse_steam_store_best_appid(&body, &game.title) {
                let cover_url = format!(
                    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
                );
                let mut new_cover = download_image_to(&dir, &key, "cover", &cover_url).await;
                if new_cover.is_none() {
                    let fallback_url = format!(
                        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"
                    );
                    new_cover = download_image_to(&dir, &key, "cover", &fallback_url).await;
                }
                if new_cover.is_some() {
                    cover = new_cover;
                    updated_cover = true;
                }
                if hero.is_none() || force {
                    let hero_url = format!(
                        "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"
                    );
                    if let Some(new_hero) = download_image_to(&dir, &key, "hero", &hero_url).await {
                        hero = Some(new_hero);
                        updated_hero = true;
                    }
                }
            }
        }
    }

    if updated_cover || updated_hero || cover != game.cover || hero != game.hero {
        clear_miss_in(&dir, &key);
        Some(ArtworkUpdate {
            id: game.id.clone(),
            cover,
            hero,
        })
    } else {
        write_miss_in(&dir, &key);
        None
    }
}

static FETCH_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

struct FetchGuard;

impl Drop for FetchGuard {
    fn drop(&mut self) {
        FETCH_IN_FLIGHT.store(false, Ordering::Release);
    }
}

pub async fn fetch_missing(
    games: Vec<GameEntry>,
    api_key: String,
    force: bool,
    on_update: impl Fn(ArtworkUpdate) + Send + 'static,
) -> usize {
    if force {
        FETCH_IN_FLIGHT.store(true, Ordering::Release);
    } else if FETCH_IN_FLIGHT
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return 0;
    }
    let _guard = FetchGuard;
    let mut updated = 0;
    for game in games {
        if let Some(update) = fetch_for_game(&game, &api_key, force).await {
            on_update(update);
            updated += 1;
        }
    }
    updated
}

pub fn get_status(cfg: &AppConfig) -> ArtworkStatus {
    let cached_count = std::fs::read_dir(cache_dir())
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            IMAGE_EXTENSIONS
                .iter()
                .any(|ext| name.ends_with(&format!("_cover.{ext}")))
        })
        .count();
    ArtworkStatus {
        gametdb_enabled: true,
        steamgriddb_configured: !config::effective_steamgriddb_key(cfg).is_empty(),
        cached_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::UNIX_EPOCH;

    fn temp_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sane-console-artwork-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn cache_key_sanitizes_and_hashes() {
        let key = cache_key("GC:ABC/123");
        assert_eq!(
            key,
            format!("GCABC123_{:016x}", {
                "GC:ABC/123"
                    .bytes()
                    .fold(0xcbf29ce484222325_u64, |hash, byte| {
                        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                    })
            })
        );
        assert_eq!(
            cache_key("x".repeat(50).as_str())
                .split('_')
                .next()
                .unwrap()
                .len(),
            40
        );
    }

    #[test]
    fn gametdb_urls_region_priority() {
        assert_eq!(
            gametdb_urls_for_id("ABCEEF"),
            [
                "https://art.gametdb.com/wii/cover/US/ABCEEF.png",
                "https://art.gametdb.com/wii/cover/EN/ABCEEF.png",
                "https://art.gametdb.com/wii/cover/ES/ABCEEF.png"
            ]
        );
        assert_eq!(
            &gametdb_urls_for_id("ABCJEF")[..2],
            [
                "https://art.gametdb.com/wii/cover/JA/ABCJEF.png",
                "https://art.gametdb.com/wii/cover/EN/ABCJEF.png"
            ]
        );
        assert_eq!(gametdb_urls_for_id("abCDEF"), Vec::<String>::new());
        assert_eq!(gametdb_urls_for_id("ABCDEF1"), Vec::<String>::new());
    }

    #[test]
    fn is_allowed_art_url_cases() {
        assert!(is_allowed_art_url(
            "https://art.gametdb.com/wii/cover/US/ABCDEF.png"
        ));
        assert!(is_allowed_art_url(
            "https://CDN2.STEAMGRIDDB.COM/grid/1.jpg"
        ));
        assert!(!is_allowed_art_url("http://art.gametdb.com/a.png"));
        assert!(!is_allowed_art_url(
            "https://art.gametdb.com.evil.test/a.png"
        ));
        assert!(!is_allowed_art_url("https://user@art.gametdb.com/a.png"));
        assert!(!is_allowed_art_url("https://art.gametdb.com:443/a.png"));
        assert!(!is_allowed_art_url("https://art.gametdb.com/a b.png"));
        assert!(!is_allowed_art_url("https://evil.example/a.png"));
    }

    #[test]
    fn detect_image_ext_magic_and_bounds() {
        let mut png = vec![0; 512];
        png[..4].copy_from_slice(&[0x89, b'P', b'N', b'G']);
        assert_eq!(detect_image_ext(&png), Some("png"));
        let mut jpeg = vec![0; 512];
        jpeg[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        assert_eq!(detect_image_ext(&jpeg), Some("jpg"));
        let mut webp = vec![0; 512];
        webp[..4].copy_from_slice(b"RIFF");
        webp[8..12].copy_from_slice(b"WEBP");
        assert_eq!(detect_image_ext(&webp), Some("webp"));
        assert_eq!(detect_image_ext(&vec![0; 511]), None);
        assert_eq!(detect_image_ext(&vec![0; MAX_IMAGE_BYTES + 1]), None);
    }

    #[test]
    fn title_similarity_and_steam_store_match() {
        assert!(title_similarity("The Game 2", "The Game 2 Deluxe") >= 0.85);
        assert!(title_similarity("Dolphin", "Dolphin Quest") < 0.6);
        assert_eq!(title_similarity("Celeste", "Celeste"), 1.0);
        assert_eq!(title_similarity("", "Candidate"), 0.0);
        let json = r#"{"items":[{"id":7,"name":"Other Game"},{"id":42,"name":"The Game 2"}]}"#;
        assert_eq!(parse_steam_store_best_appid(json, "The Game 2"), Some(42));
        assert_eq!(parse_steam_store_best_appid(json, "Unrelated"), None);
    }

    #[test]
    fn steamgriddb_parsers() {
        assert_eq!(
            parse_steamgriddb_first_id(r#"{"data":[{"id":123}]}"#),
            Some(123)
        );
        assert_eq!(
            parse_steamgriddb_first_url(
                r#"{"data":[{"url":"https://cdn.steamgriddb.com/grid/123.jpg"}]}"#
            ),
            Some("https://cdn.steamgriddb.com/grid/123.jpg".to_string())
        );
        assert_eq!(
            parse_steamgriddb_first_url(r#"{"data":[{"url":"https://evil.example/image.jpg"}]}"#),
            None
        );
    }

    #[test]
    fn steamgriddb_public_parser_prefers_600x900_and_filters_nsfw() {
        let portrait = r#"{
            "data":{"games":[
                {"game":{"id":34346,"name":"Dolphin (Emulator)"},"assets":[
                    {"url":"https://cdn.steamgriddb.com/grid/bad-nsfw.jpg","width":600,"height":900,"hearts":100,"nsfw":true},
                    {"url":"https://cdn.steamgriddb.com/grid/bad-animated.jpg","width":600,"height":900,"hearts":100,"is_animated":true},
                    {"url":"https://cdn.steamgriddb.com/grid/bad-deleted.jpg","width":600,"height":900,"hearts":100,"is_deleted":true},
                    {"url":"https://evil.example/grid/bad-host.jpg","width":600,"height":900,"hearts":100},
                    {"url":"https://cdn.steamgriddb.com/grid/square.jpg","width":512,"height":512,"hearts":100},
                    {"url":"https://cdn.steamgriddb.com/grid/portrait.jpg","width":600,"height":900,"hearts":1}
                ]},
                {"game":{"id":5300000,"name":"Modrinth (Program)"},"assets":[
                    {"url":"https://cdn.steamgriddb.com/grid/modrinth.jpg","width":600,"height":900,"hearts":100}
                ]}
            ]}
        }"#;
        assert_eq!(
            parse_steamgriddb_public_best_url(portrait, "Dolphin Emulator", true),
            Some("https://cdn.steamgriddb.com/grid/portrait.jpg".to_string())
        );
        assert_eq!(
            parse_steamgriddb_public_best_url(portrait, "Modrinth", true),
            Some("https://cdn.steamgriddb.com/grid/modrinth.jpg".to_string())
        );

        let hero = r#"{"data":{"games":[
            {"game":{"id":34346,"name":"Dolphin (Emulator)"},"assets":[
                {"url":"https://cdn.steamgriddb.com/hero/square.jpg","width":600,"height":600,"hearts":100},
                {"url":"https://cdn.steamgriddb.com/hero/landscape.jpg","width":1920,"height":1080,"hearts":1}
            ]}
        ]}}"#;
        assert_eq!(
            parse_steamgriddb_public_best_url(hero, "Dolphin Emulator", false),
            Some("https://cdn.steamgriddb.com/hero/landscape.jpg".to_string())
        );
        assert_eq!(
            parse_steamgriddb_public_best_url(hero, "Completely Unrelated", true),
            None
        );
    }

    #[test]
    fn cached_art_and_miss_ttl_in_temp_dir() {
        let dir = temp_dir("cache");
        let key = cache_key("game-id");
        fs::write(dir.join(format!("{key}_cover.jpg")), b"cover").unwrap();
        fs::write(dir.join(format!("{key}_hero.webp")), b"hero").unwrap();
        let (cover, hero) = cached_art_for_in(&dir, "game-id");
        assert_eq!(
            cover,
            Some(
                dir.join(format!("{key}_cover.jpg"))
                    .to_string_lossy()
                    .into()
            )
        );
        assert_eq!(
            hero,
            Some(
                dir.join(format!("{key}_hero.webp"))
                    .to_string_lossy()
                    .into()
            )
        );

        fs::write(dir.join(format!("{key}.miss")), b"").unwrap();
        assert!(!is_miss_fresh_in(&dir, &key));

        write_miss_in(&dir, &key);
        assert!(is_miss_fresh_in(&dir, &key));
        let miss = File::open(dir.join(format!("{key}.miss"))).unwrap();
        miss.set_times(
            std::fs::FileTimes::new()
                .set_modified(SystemTime::now() - MISS_TTL - Duration::from_secs(1)),
        )
        .unwrap();
        assert!(!is_miss_fresh_in(&dir, &key));
        clear_miss_in(&dir, &key);
        assert!(!is_miss_fresh_in(&dir, &key));
        fs::remove_dir_all(dir).unwrap();
    }
}
