use crate::config::expand_tilde;
use crate::types::{AppConfig, GamingProfile, Mode, OutputInfo};
use serde_json::Value;
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::process::{Child, Command};

const QUICKSHELL_PATTERN: &str = "quickshell -c sane-shell";

// ── Inhibición de idle/sleep durante Gaming ──────────────────────────────────

#[derive(Default)]
pub struct InhibitGuard {
    pub child: Option<Child>,
}

impl InhibitGuard {
    pub fn new() -> Self {
        Self { child: None }
    }

    pub fn is_active(&self) -> bool {
        self.child.is_some()
    }

    /// Lanza `systemd-inhibit ... sleep infinity` si no está ya activo.
    pub async fn start(&mut self) -> Result<(), String> {
        if self.child.is_some() {
            return Ok(());
        }
        let child = Command::new("systemd-inhibit")
            .args([
                "--what=idle:sleep",
                "--who=sane-console",
                "--why=Gaming mode",
                "sleep",
                "infinity",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("no se pudo activar systemd-inhibit: {e}"))?;
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
            let _ = child.try_wait();
        }
    }
}

impl Drop for InhibitGuard {
    fn drop(&mut self) {
        self.stop();
    }
}

// ── Generación de active-mode.kdl ────────────────────────────────────────────

fn profile_label(profile: GamingProfile) -> &'static str {
    match profile {
        GamingProfile::Pc => "PC",
        GamingProfile::Tv => "TV",
        GamingProfile::Mobile => "Mobile",
    }
}

fn push_rule(
    out: &mut String,
    comment: &str,
    matches: &[(&str, &str)],
    props: &[&str],
) {
    writeln!(out, "// {comment}").unwrap();
    out.push_str("window-rule {\n");
    for (field, regex) in matches {
        writeln!(out, "    match {field}=r#\"{regex}\"#").unwrap();
    }
    for prop in props {
        writeln!(out, "    {prop}").unwrap();
    }
    out.push_str("}\n\n");
}

/// Resuelve (primary_actual, secondary_apagable) según las salidas reales conectadas en niri.
/// Seguridad: NUNCA devuelve `secondary` si solo hay 1 salida conectada o si `secondary` es la única activa
/// (por ejemplo, si llevas el PC a otra casa y conectas solo una TV por HDMI-A-1).
pub fn resolve_outputs(outputs: &[OutputInfo], cfg: &AppConfig) -> (String, Option<String>) {
    let cfg_primary = cfg.monitors.primary.as_str();
    let cfg_secondary = cfg.monitors.secondary.as_str();

    if outputs.is_empty() {
        return (cfg_primary.to_string(), None);
    }

    let primary = if outputs.iter().any(|o| o.name == cfg_primary) {
        cfg_primary.to_string()
    } else {
        outputs
            .iter()
            .find(|o| o.enabled)
            .or_else(|| outputs.first())
            .map(|o| o.name.clone())
            .unwrap_or_else(|| cfg_primary.to_string())
    };

    let has_other_enabled = outputs.iter().any(|o| o.name != cfg_secondary && o.enabled);
    let secondary = if outputs.len() >= 2
        && cfg_secondary != primary
        && outputs.iter().any(|o| o.name == cfg_secondary)
        && has_other_enabled
    {
        Some(cfg_secondary.to_string())
    } else {
        None
    };

    (primary, secondary)
}

pub fn render_active_mode_kdl_for(
    mode: Mode,
    profile: GamingProfile,
    primary: &str,
    secondary: Option<&str>,
    disable_secondary_on_tv_mobile: bool,
) -> String {
    let primary_out = format!("open-on-output \"{primary}\"");
    let mut out = String::new();

    match mode {
        Mode::All => {
            out.push_str("// sane-console mode: all\n");
            out.push_str("// Sin restricciones forzadas de ventanas, salidas ni perfiles.\n");
        }
        Mode::Trabajo => {
            writeln!(out, "// sane-console mode: trabajo").unwrap();
            if let Some(sec) = secondary {
                writeln!(
                    out,
                    "// Zen Browser en primary ({primary}); T3 Code en secondary ({sec})."
                )
                .unwrap();
            } else {
                writeln!(out, "// Zen Browser y T3 Code en pantalla única ({primary}).").unwrap();
            }
            out.push_str("// Sin forzar esquinas redondeadas en trabajo.\n\n");

            push_rule(
                &mut out,
                "Zen Browser -> primary",
                &[("app-id", "^(zen|zen-browser)$")],
                &[primary_out.as_str()],
            );
            if let Some(sec) = secondary {
                let secondary_out = format!("open-on-output \"{sec}\"");
                push_rule(
                    &mut out,
                    "T3 Code -> secondary",
                    &[("app-id", "(?i)t3code")],
                    &[secondary_out.as_str()],
                );
            }
        }
        Mode::Gaming => {
            writeln!(out, "// sane-console mode: gaming").unwrap();
            writeln!(out, "// Perfil visual: {}\n", profile_label(profile)).unwrap();
            // Evita el deslizamiento de carrusel de niri al abrir juegos/apps en consola.
            out.push_str("animations {\n    off\n}\n\n");

            push_rule(
                &mut out,
                "sane-console: shell fullscreen en primary, Direct Scanout limpio",
                &[
                    ("app-id", r"(^|\.)sane[.-]?console$"),
                    ("title", r"(?i)^sane[ -]?console$"),
                ],
                &[
                    primary_out.as_str(),
                    "open-fullscreen true",
                    "geometry-corner-radius 0",
                    "clip-to-geometry false",
                    "opacity 1.0",
                ],
            );

            let gaming_props = [
                primary_out.as_str(),
                "open-fullscreen true",
                "geometry-corner-radius 0",
                "clip-to-geometry false",
                "opacity 1.0",
            ];
            push_rule(
                &mut out,
                "Steam y juegos de Steam -> primary fullscreen",
                &[("app-id", r"^steam(_app_|$)")],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "Gamescope -> primary fullscreen",
                &[("app-id", r"^gamescope$")],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "Dolphin Emulator -> primary fullscreen",
                &[("app-id", r"^dolphin-emu")],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "ProjectDream -> primary fullscreen",
                &[
                    ("app-id", r"(?i)project.?dream"),
                    ("title", r"(?i)project.?dream"),
                ],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "Fortnite -> primary fullscreen",
                &[
                    ("app-id", r"(?i)fortnite"),
                    ("title", r"(?i)fortnite"),
                ],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "VacuumTube -> primary fullscreen",
                &[
                    ("app-id", r"(?i)vacuumtube"),
                    ("title", r"(?i)vacuumtube"),
                ],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "VacuumFlix (Netflix) -> primary fullscreen",
                &[
                    ("app-id", r"(?i)vacuumflix|netflix"),
                    ("title", r"(?i)vacuumflix|netflix"),
                ],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "Crunchy Deck (Crunchyroll) -> primary fullscreen",
                &[
                    ("app-id", r"(?i)crunchy.?deck|crunchyroll"),
                    ("title", r"(?i)crunchy.?deck|crunchyroll"),
                ],
                &gaming_props,
            );
            push_rule(
                &mut out,
                "sane-rec -> primary sin forzar fullscreen",
                &[("app-id", r"(?i)sane-rec")],
                &[primary_out.as_str()],
            );

            let keep_secondary = profile == GamingProfile::Pc || !disable_secondary_on_tv_mobile;
            if keep_secondary {
                if let Some(sec) = secondary {
                    let secondary_out = format!("open-on-output \"{sec}\"");
                    push_rule(
                        &mut out,
                        "Vesktop (Discord) -> secondary",
                        &[
                            ("app-id", r"^vesktop$"),
                            ("app-id", r"^discord$"),
                        ],
                        &[secondary_out.as_str()],
                    );
                }
            } else {
                writeln!(
                    out,
                    "// Perfil {}: secondary ({}) OFF; sin regla para vesktop.",
                    profile_label(profile),
                    secondary.unwrap_or("ninguna")
                )
                .unwrap();
            }
        }
    }

    out
}

#[cfg(test)]
pub fn render_active_mode_kdl(mode: Mode, profile: GamingProfile, cfg: &AppConfig) -> String {
    render_active_mode_kdl_for(
        mode,
        profile,
        cfg.monitors.primary.as_str(),
        Some(cfg.monitors.secondary.as_str()),
        cfg.monitors.disable_secondary_on_tv_mobile,
    )
}

pub async fn write_active_mode_kdl(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("no se pudo crear {}: {e}", parent.display()))?;
    }
    let mut tmp_name = path.as_os_str().to_os_string();
    tmp_name.push(".tmp");
    let tmp = PathBuf::from(tmp_name);

    tokio::fs::write(&tmp, content)
        .await
        .map_err(|e| format!("no se pudo escribir {}: {e}", tmp.display()))?;
    if let Err(e) = tokio::fs::rename(&tmp, path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(format!(
            "no se pudo reemplazar {}: {e}",
            path.display()
        ));
    }
    Ok(())
}

// ── Consultas y acciones sobre niri ──────────────────────────────────────────

/// Consulta directa por socket Unix a `$NIRI_SOCKET` (0 fork/exec).
async fn niri_socket_query(request_line: &str) -> Option<Value> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixStream;

    let path = std::env::var_os("NIRI_SOCKET").filter(|s| !s.is_empty())?;
    let mut stream = tokio::time::timeout(
        Duration::from_millis(800),
        UnixStream::connect(path),
    )
    .await
    .ok()?
    .ok()?;
    tokio::time::timeout(Duration::from_millis(800), async {
        stream.write_all(request_line.as_bytes()).await.ok()?;
        stream.write_all(b"\n").await.ok()?;
        stream.flush().await.ok()?;
        let mut line = String::new();
        let mut reader = BufReader::new(stream);
        let n = reader.read_line(&mut line).await.ok()?;
        if n == 0 {
            return None;
        }
        let val: Value = serde_json::from_str(line.trim()).ok()?;
        unwrap_niri_ok(val)
    })
    .await
    .ok()
    .flatten()
}

fn unwrap_niri_ok(val: Value) -> Option<Value> {
    val.get("Ok").cloned()
}

async fn query_niri_windows() -> Option<Vec<Value>> {
    if let Some(ok) = niri_socket_query("\"Windows\"").await {
        if let Some(arr) = ok.get("Windows").and_then(Value::as_array) {
            return Some(arr.clone());
        }
    }
    let raw = run("niri", &["msg", "-j", "windows"]).await.ok()?;
    serde_json::from_str::<Vec<Value>>(&raw).ok()
}

async fn query_niri_outputs_raw() -> Option<Value> {
    if let Some(ok) = niri_socket_query("\"Outputs\"").await {
        if let Some(obj) = ok.get("Outputs") {
            return Some(obj.clone());
        }
    }
    let raw = run("niri", &["msg", "-j", "outputs"]).await.ok()?;
    serde_json::from_str::<Value>(&raw).ok()
}

fn transform_to_string(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        return Some(s.to_string());
    }
    value
        .as_object()
        .and_then(|obj| obj.keys().next())
        .cloned()
}

fn parse_outputs_value(val: &Value) -> Vec<OutputInfo> {
    let Some(map) = val.as_object() else {
        return vec![];
    };
    let mut outputs: Vec<OutputInfo> = map
        .iter()
        .map(|(key, output)| {
            let logical = output.get("logical").filter(|v| !v.is_null());
            let int_field = |field: &str| -> i32 {
                logical
                    .and_then(|l| l.get(field))
                    .and_then(Value::as_i64)
                    .unwrap_or(0) as i32
            };
            let enabled = output
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(logical.is_some());
            let transform = logical
                .and_then(|l| l.get("transform"))
                .and_then(transform_to_string)
                .unwrap_or_else(|| "Normal".to_string());
            OutputInfo {
                name: output
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(key)
                    .to_string(),
                width: int_field("width"),
                height: int_field("height"),
                x: int_field("x"),
                y: int_field("y"),
                transform,
                enabled,
            }
        })
        .collect();
    outputs.sort_by(|a, b| a.name.cmp(&b.name));
    outputs
}

#[cfg(test)]
fn parse_outputs(raw: &str) -> Vec<OutputInfo> {
    serde_json::from_str::<Value>(raw)
        .map(|v| parse_outputs_value(&v))
        .unwrap_or_default()
}

pub async fn get_niri_outputs() -> Vec<OutputInfo> {
    match query_niri_outputs_raw().await {
        Some(val) => parse_outputs_value(&val),
        None => {
            eprintln!("sane-console: no se pudieron obtener salidas de niri");
            vec![]
        }
    }
}

pub async fn set_output_enabled(output: &str, enabled: bool) -> Result<(), String> {
    let action = if enabled { "on" } else { "off" };
    run("niri", &["msg", "output", output, action])
        .await
        .map(|_| ())
}

fn find_console_window_in(windows: &[Value]) -> Option<i64> {
    windows
        .iter()
        .find(|w| {
            let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
            let title = w.get("title").and_then(Value::as_str).unwrap_or("");
            app_id == "sane-console" || title == "sane-console" || app_id == "dev.sane.console"
        })
        .and_then(|w| w.get("id"))
        .and_then(Value::as_i64)
}

#[cfg(test)]
fn find_console_window(raw: &str) -> Option<i64> {
    let windows: Vec<Value> = serde_json::from_str(raw).ok()?;
    find_console_window_in(&windows)
}

pub async fn focus_console() -> Result<(), String> {
    let windows = query_niri_windows()
        .await
        .ok_or_else(|| "no se pudieron consultar ventanas de niri".to_string())?;
    let id = find_console_window_in(&windows)
        .ok_or_else(|| "ventana de sane-console no encontrada".to_string())?;
    let id = id.to_string();
    run("niri", &["msg", "action", "focus-window", "--id", &id])
        .await
        .map(|_| ())
}

fn is_console_focused_in(windows: &[Value]) -> bool {
    windows.iter().any(|w| {
        let focused = w.get("is_focused").and_then(Value::as_bool).unwrap_or(false);
        if !focused {
            return false;
        }
        let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
        let title = w.get("title").and_then(Value::as_str).unwrap_or("");
        app_id == "sane-console" || title == "sane-console" || app_id == "dev.sane.console"
    })
}

fn detect_live_game_session_from(windows: &[Value]) -> Option<crate::types::ActiveSession> {
    let w = windows.iter().find(|w| {
        let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("");
        is_target_game_app_id(aid)
    })?;
    let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("game");
    let raw_title = w.get("title").and_then(Value::as_str).unwrap_or(aid);
    let short_title = raw_title
        .split(" (")
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(raw_title)
        .to_string();
    Some(crate::types::ActiveSession {
        id: aid.to_string(),
        title: short_title,
        kind: "game".to_string(),
        pid: None,
        cursor_active: false,
    })
}

/// Una sola lectura a `$NIRI_SOCKET` devolviendo `(sesión_juego_viva, consola_en_foco)`.
pub async fn query_window_state() -> (Option<crate::types::ActiveSession>, bool) {
    let Some(windows) = query_niri_windows().await else {
        return (None, false);
    };
    (
        detect_live_game_session_from(&windows),
        is_console_focused_in(&windows),
    )
}

fn is_window_fullscreen(w: &Value, primary_size: Option<(i64, i64)>) -> bool {
    if let Some(fs) = w.get("is_fullscreen").and_then(Value::as_bool) {
        return fs;
    }
    if let (Some((pw, ph)), Some(size)) = (
        primary_size,
        w.get("layout")
            .and_then(|l| l.get("window_size"))
            .and_then(Value::as_array),
    ) {
        let ww = size.first().and_then(Value::as_i64);
        let wh = size.get(1).and_then(Value::as_i64);
        return ww == Some(pw) && wh == Some(ph);
    }
    false
}

/// Devuelve el foco a la ventana del juego/app activa (prioriza fullscreen/juego).
pub async fn focus_game_window() -> Result<(), String> {
    let windows = query_niri_windows()
        .await
        .ok_or_else(|| "no se pudieron consultar ventanas de niri".to_string())?;
    let primary_size = get_niri_outputs()
        .await
        .into_iter()
        .find(|o| o.enabled && o.width >= o.height)
        .map(|o| (o.width as i64, o.height as i64));
    let candidates: Vec<(bool, u64)> = windows
        .iter()
        .filter_map(|w| {
            let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
            if app_id == "sane-console" || is_epic_launcher_app_id(app_id) {
                return None;
            }
            let id = w.get("id").and_then(Value::as_u64)?;
            let is_game = is_target_game_app_id(app_id) || is_window_fullscreen(w, primary_size);
            Some((is_game, id))
        })
        .collect();
    let id = candidates
        .iter()
        .find(|(is_game, _)| *is_game)
        .or_else(|| candidates.first())
        .map(|(_, id)| *id)
        .ok_or_else(|| "no hay ventana de juego abierta".to_string())?;
    run(
        "niri",
        &["msg", "action", "focus-window", "--id", &id.to_string()],
    )
    .await
    .map(|_| ())
}

/// IDs de ventanas abiertas en niri (para detectar una ventana recién lanzada).
pub async fn list_window_ids() -> Vec<u64> {
    query_niri_windows()
        .await
        .map(|arr| {
            arr.iter()
                .filter_map(|w| w.get("id").and_then(Value::as_u64))
                .collect()
        })
        .unwrap_or_default()
}

fn is_epic_launcher_app_id(app_id: &str) -> bool {
    let lower = app_id.to_ascii_lowercase();
    lower == "epicgameslauncher"
        || lower == "epic-games-launcher"
        || lower == "com.epicgames.eglv2"
        || lower == "eglv2"
}

fn is_target_game_app_id(app_id: &str) -> bool {
    let lower = app_id.to_lowercase();
    lower.starts_with("steam_app_")
        || lower == "steam_proton"
        || lower == "gamescope"
        || lower.starts_with("dolphin-emu")
        || lower.contains("vacuumtube")
        || lower.contains("projectdream")
        || lower.contains("project-dream")
        || lower.contains("fortnite")
        || lower.contains("vacuumflix")
        || lower.contains("netflix")
        || lower.contains("crunchy-deck")
        || lower.contains("crunchydeck")
        || lower.contains("crunchyroll")
}

/// Espera hasta ~90s (120s en Epic) a que arranque el juego/app (ignorando Steam y opcionalmente EGLv2)
/// y mantiene el foco aunque Proton/Wine cierre una ventana splash (id=42) y abra
/// la ventana real del juego (id=43).
pub async fn fullscreen_new_window<F>(
    existing_ids: Vec<u64>,
    overlay_active: Arc<AtomicBool>,
    launch_gen: Arc<AtomicU64>,
    my_gen: u64,
    ignore_epic_launcher: bool,
    on_phase: F,
) where
    F: Fn(&str, &str) + Send + 'static,
{
    let primary_size = get_niri_outputs()
        .await
        .into_iter()
        .find(|o| o.enabled && o.width >= o.height)
        .map(|o| (o.width as i64, o.height as i64));

    let mut focused_ids: HashSet<u64> = HashSet::new();
    let mut last_focused_at: Option<Instant> = None;
    let started = Instant::now();
    let max_wait = Duration::from_secs(if ignore_epic_launcher { 120 } else { 90 });
    let settle_after = Duration::from_secs(18);
    let mut last_focused_app = String::new();

    on_phase("waiting", "");

    loop {
        tokio::time::sleep(Duration::from_millis(250)).await;
        if launch_gen.load(Ordering::SeqCst) != my_gen {
            return;
        }
        if overlay_active.load(Ordering::SeqCst) {
            continue;
        }
        if let Some(t) = last_focused_at {
            if t.elapsed() >= settle_after {
                on_phase("ready", &last_focused_app);
                return;
            }
        } else if started.elapsed() >= max_wait {
            on_phase("timeout", "");
            return;
        }

        let Some(windows) = query_niri_windows().await else {
            continue;
        };

        let console_focused = is_console_focused_in(&windows);

        // 1) Preferir cualquier ventana nueva de juego/app que aún no hayamos enfocado.
        let new_best = windows
            .iter()
            .filter_map(|w| {
                let id = w.get("id").and_then(Value::as_u64)?;
                let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
                if app_id == "sane-console"
                    || app_id == "steam"
                    || app_id == "sane-rec"
                    || (ignore_epic_launcher && is_epic_launcher_app_id(app_id))
                    || existing_ids.contains(&id)
                    || focused_ids.contains(&id)
                {
                    return None;
                }
                Some((is_target_game_app_id(app_id), id, w.clone()))
            })
            .max_by_key(|(is_target, _, _)| *is_target);

        if let Some((is_target, id, w)) = new_best {
            let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
            let is_fullscreen = is_window_fullscreen(&w, primary_size);
            let id_str = id.to_string();
            let _ = run("niri", &["msg", "action", "focus-window", "--id", &id_str]).await;
            if !is_fullscreen {
                let _ = run("niri", &["msg", "action", "fullscreen-window"]).await;
            }
            focused_ids.insert(id);
            last_focused_at = Some(Instant::now());
            last_focused_app = app_id.to_string();
            eprintln!(
                "[niri] focused new window id={id} app_id={app_id} target={is_target} was_fullscreen={is_fullscreen}"
            );
            on_phase("focused", app_id);
            continue;
        }

        // 2) Si el foco cayó de vuelta a sane-console (ej. splash cerrado y juego real abierto),
        //    recupera la ventana de juego viva.
        if last_focused_at.is_some() && console_focused {
            if let Some(w) = windows.iter().find(|w| {
                let Some(id) = w.get("id").and_then(Value::as_u64) else {
                    return false;
                };
                let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
                !(ignore_epic_launcher && is_epic_launcher_app_id(app_id))
                    && !existing_ids.contains(&id)
                    && is_target_game_app_id(app_id)
            }) {
                let id = w.get("id").and_then(Value::as_u64).unwrap_or(0);
                let app_id = w.get("app_id").and_then(Value::as_str).unwrap_or("");
                let is_fullscreen = is_window_fullscreen(w, primary_size);
                let id_str = id.to_string();
                let _ = run("niri", &["msg", "action", "focus-window", "--id", &id_str]).await;
                if !is_fullscreen {
                    let _ = run("niri", &["msg", "action", "fullscreen-window"]).await;
                }
                last_focused_at = Some(Instant::now());
                last_focused_app = app_id.to_string();
                eprintln!("[niri] refocused live game window id={id} app_id={app_id}");
                on_phase("focused", app_id);
            }
        }
    }
}

/// Detecta una ventana de juego/app viva en niri (útil tras reiniciar sane-console
/// o si el juego se lanzó desde Steam directamente).
pub async fn detect_live_game_session() -> Option<crate::types::ActiveSession> {
    let windows = query_niri_windows().await?;
    detect_live_game_session_from(&windows)
}

/// Cierra la ventana del juego/app activa en niri sin matar el cliente de Steam.
pub async fn close_game_window() -> Result<(), String> {
    let windows = query_niri_windows()
        .await
        .ok_or_else(|| "no se pudieron consultar ventanas de niri".to_string())?;
    let target = windows.iter().find_map(|w| {
        let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("");
        if is_target_game_app_id(aid) {
            w.get("id").and_then(Value::as_u64)
        } else {
            None
        }
    });
    if let Some(id) = target {
        let _ = run(
            "niri",
            &["msg", "action", "close-window", "--id", &id.to_string()],
        )
        .await;
    }
    Ok(())
}

/// Espera a que aparezcan y luego se cierren todas las ventanas del juego Steam/gamescope.
/// Incluye una ventana de gracia de 4s para no confundir el cierre de un splash con el fin del juego.
pub async fn wait_steam_game_exit(app_id: String, overlay_active: Arc<AtomicBool>) {
    let target_prefix = format!("steam_app_{app_id}");
    let find_matching = |windows: &[Value]| -> Option<u64> {
        windows
            .iter()
            .find_map(|w| {
                let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("");
                if aid == target_prefix {
                    w.get("id").and_then(Value::as_u64)
                } else {
                    None
                }
            })
            .or_else(|| {
                windows.iter().find_map(|w| {
                    let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("");
                    if aid.starts_with("steam_app_") || aid == "gamescope" {
                        w.get("id").and_then(Value::as_u64)
                    } else {
                        None
                    }
                })
            })
    };

    let mut seen_any = false;
    // Esperar hasta ~90s a que arranque el juego.
    for _ in 0..180 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let Some(windows) = query_niri_windows().await else {
            continue;
        };
        if find_matching(&windows).is_some() {
            seen_any = true;
            break;
        }
    }

    if !seen_any {
        return;
    }

    let mut absent_since: Option<Instant> = None;
    let grace = Duration::from_secs(4);
    let mut last_id: Option<u64> = None;

    loop {
        tokio::time::sleep(Duration::from_millis(1000)).await;
        let Some(windows) = query_niri_windows().await else {
            continue;
        };
        if let Some(id) = find_matching(&windows) {
            // Si reemplazó el ID de ventana (splash -> juego real), asegúrate de enfocarla.
            if last_id.is_some() && last_id != Some(id) && !overlay_active.load(Ordering::SeqCst) {
                let id_str = id.to_string();
                let _ = run("niri", &["msg", "action", "focus-window", "--id", &id_str]).await;
                eprintln!("[niri] game window replaced {last_id:?} -> {id}, refocused");
            }
            last_id = Some(id);
            absent_since = None;
        } else {
            let since = *absent_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= grace {
                return;
            }
        }
    }
}

fn find_epic_game_window(windows: &[Value], existing_ids: &[u64]) -> Option<(u64, String)> {
    windows
        .iter()
        .filter_map(|w| {
            let id = w.get("id").and_then(Value::as_u64)?;
            let aid = w.get("app_id").and_then(Value::as_str).unwrap_or("");
            if existing_ids.contains(&id)
                || matches!(
                    aid,
                    "sane-console"
                        | "dev.sane.console"
                        | "steam"
                        | "sane-rec"
                        | "vesktop"
                        | "com.t3tools.T3Code"
                )
                || is_epic_launcher_app_id(aid)
            {
                return None;
            }
            Some((is_target_game_app_id(aid), id, aid.to_string()))
        })
        .max_by_key(|(is_target, _, _)| *is_target)
        .map(|(_, id, aid)| (id, aid))
}

/// Espera a que aparezca y se cierre la ventana de un juego Epic lanzado por deep-link silencioso.
/// Devuelve `true` si la sesión debe liberarse (fin o timeout), `false` si fue reemplazada por `launch_gen`.
pub async fn wait_epic_game_exit(
    existing_ids: Vec<u64>,
    overlay_active: Arc<AtomicBool>,
    launch_gen: Arc<AtomicU64>,
    my_gen: u64,
) -> bool {
    let mut seen_any = false;
    for _ in 0..240 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        if launch_gen.load(Ordering::SeqCst) != my_gen {
            return false;
        }
        let Some(windows) = query_niri_windows().await else {
            continue;
        };
        if find_epic_game_window(&windows, &existing_ids).is_some() {
            seen_any = true;
            break;
        }
    }

    if !seen_any {
        return launch_gen.load(Ordering::SeqCst) == my_gen;
    }

    let primary_size = get_niri_outputs()
        .await
        .into_iter()
        .find(|o| o.enabled && o.width >= o.height)
        .map(|o| (o.width as i64, o.height as i64));
    let mut absent_since: Option<Instant> = None;
    let grace = Duration::from_secs(10);
    let mut last_id: Option<u64> = None;

    loop {
        tokio::time::sleep(Duration::from_millis(1000)).await;
        if launch_gen.load(Ordering::SeqCst) != my_gen {
            return false;
        }
        let Some(windows) = query_niri_windows().await else {
            continue;
        };
        if let Some((id, _)) = find_epic_game_window(&windows, &existing_ids) {
            if last_id.is_some() && last_id != Some(id) && !overlay_active.load(Ordering::SeqCst) {
                let id_str = id.to_string();
                let _ = run("niri", &["msg", "action", "focus-window", "--id", &id_str]).await;
                if let Some(w) = windows
                    .iter()
                    .find(|w| w.get("id").and_then(Value::as_u64) == Some(id))
                {
                    if !is_window_fullscreen(w, primary_size) {
                        let _ = run("niri", &["msg", "action", "fullscreen-window"]).await;
                    }
                }
                eprintln!("[niri] epic game window replaced {last_id:?} -> {id}, refocused");
            }
            last_id = Some(id);
            absent_since = None;
        } else {
            let since = *absent_since.get_or_insert_with(Instant::now);
            if since.elapsed() >= grace {
                return launch_gen.load(Ordering::SeqCst) == my_gen;
            }
        }
    }
}

// ── Scopes systemd de modo (sane-mode-*) ─────────────────────────────────────

pub async fn stop_mode_scopes() -> Result<(), String> {
    let listing = run(
        "systemctl",
        &[
            "--user",
            "list-units",
            "--type=scope",
            "--state=active",
            "--no-legend",
            "--plain",
        ],
    )
    .await?;
    let mut first_error = None;
    for line in listing.lines() {
        let Some(unit) = line.split_whitespace().next() else {
            continue;
        };
        if !unit.starts_with("sane-mode-") {
            continue;
        }
        if let Err(e) = run("systemctl", &["--user", "stop", unit]).await {
            eprintln!("sane-console: {e}");
            first_error.get_or_insert(e);
        }
    }
    match first_error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn valid_unit_name(unit: &str) -> bool {
    !unit.is_empty()
        && unit.len() <= 200
        && unit
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Lanza un comando desacoplado dentro de un scope `systemd-run --user --scope`.
pub async fn spawn_in_scope(unit: &str, cmd: &str, args: &[&str]) -> Result<(), String> {
    if !valid_unit_name(unit) {
        return Err(format!("nombre de unit inválido: {unit}"));
    }
    if cmd.is_empty() {
        return Err("comando vacío".to_string());
    }
    let unit_arg = format!("--unit={unit}");
    let mut child = Command::new("setsid")
        .args([
            "systemd-run",
            "--user",
            "--scope",
            "--quiet",
            "--collect",
            &unit_arg,
            cmd,
        ])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo lanzar {cmd} en {unit}: {e}"))?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

// ── Aplicación de modos ──────────────────────────────────────────────────────

async fn run(cmd: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(cmd)
        .args(args)
        .output()
        .await
        .map_err(|e| format!("no se pudo ejecutar {cmd}: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!(
            "{cmd} {} falló ({}): {}",
            args.join(" "),
            output.status,
            stderr.trim()
        ))
    }
}

async fn pgrep(args: &[&str]) -> bool {
    Command::new("pgrep")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|status| status.success())
        .unwrap_or(false)
}

/// `pkill -f "quickshell -c sane-shell"`; exit 1 (sin coincidencias) se tolera.
async fn stop_quickshell() -> Result<(), String> {
    let status = Command::new("pkill")
        .args(["-f", QUICKSHELL_PATTERN])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|e| format!("no se pudo ejecutar pkill: {e}"))?;
    match status.code() {
        Some(0) | Some(1) => Ok(()),
        _ => Err(format!("pkill quickshell falló con {status}")),
    }
}

async fn ensure_quickshell() -> Result<(), String> {
    if pgrep(&["-f", QUICKSHELL_PATTERN]).await {
        return Ok(());
    }
    // Fuera de sane-mode-* scopes para que cambiar ALL <-> Trabajo nunca mate el shell.
    let mut child = Command::new("setsid")
        .args(["quickshell", "-c", "sane-shell"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("no se pudo iniciar quickshell: {e}"))?;
    tokio::spawn(async move {
        let _ = child.wait().await;
    });
    Ok(())
}

pub async fn apply_mode(
    mode: Mode,
    profile: GamingProfile,
    cfg: &AppConfig,
    inhibit: &mut InhibitGuard,
) -> Result<Vec<OutputInfo>, String> {
    let current_outputs = get_niri_outputs().await;
    let (primary, secondary) = resolve_outputs(&current_outputs, cfg);

    let content = render_active_mode_kdl_for(
        mode,
        profile,
        &primary,
        secondary.as_deref(),
        cfg.monitors.disable_secondary_on_tv_mobile,
    );
    let path = expand_tilde(&cfg.paths.niri_active_mode);
    write_active_mode_kdl(&path, &content).await?;

    if let Err(e) = run("niri", &["msg", "action", "load-config-file"]).await {
        eprintln!("sane-console: no se pudo recargar la config de niri: {e}");
    }
    stop_mode_scopes().await?;

    // Para encender el secundario (ALL/Trabajo/PC), sí intentamos reactivar `cfg.monitors.secondary`
    // si está físicamente conectado (aunque estuviera apagado antes).
    let cfg_sec = cfg.monitors.secondary.as_str();
    let cfg_sec_connected = current_outputs.iter().any(|o| o.name == cfg_sec);

    match mode {
        Mode::All => {
            if cfg_sec_connected && cfg_sec != primary {
                let _ = set_output_enabled(cfg_sec, true).await;
            }
            run("systemctl", &["--user", "start", "niri-deck.service"]).await?;
            ensure_quickshell().await?;
            inhibit.stop();
        }
        Mode::Trabajo => {
            if cfg_sec_connected && cfg_sec != primary {
                let _ = set_output_enabled(cfg_sec, true).await;
            }
            run("systemctl", &["--user", "start", "niri-deck.service"]).await?;
            // Mantener sane-shell activo en Trabajo para conservar barra, analíticas y Win+Space.
            ensure_quickshell().await?;
            let browser_running = pgrep(&["-f", &cfg.paths.web_browser_bin]).await
                || pgrep(&["-x", "zen-bin"]).await
                || pgrep(&["-x", "zen-browser"]).await;
            if !browser_running {
                spawn_in_scope(
                    "sane-mode-trabajo-zen",
                    &cfg.paths.web_browser_bin,
                    &[],
                )
                .await?;
            }
            if !pgrep(&["-x", "t3code"]).await {
                spawn_in_scope("sane-mode-trabajo-t3code", "t3code", &[]).await?;
            }
            inhibit.stop();
        }
        Mode::Gaming => {
            run("systemctl", &["--user", "stop", "niri-deck.service"]).await?;
            stop_quickshell().await?;
            let _ = crate::spotifast::ensure_fallback_watcher().await;
            if profile == GamingProfile::Pc {
                if cfg_sec_connected && cfg_sec != primary && cfg.monitors.disable_secondary_on_tv_mobile {
                    let _ = set_output_enabled(cfg_sec, true).await;
                }
            } else if cfg.monitors.disable_secondary_on_tv_mobile {
                if let Some(sec) = secondary.as_deref() {
                    // Solo apaga el monitor secundario si está habilitado explícitamente y hay OTRO monitor activo.
                    let _ = set_output_enabled(sec, false).await;
                }
            }
            inhibit.start().await?;
            if let Err(e) = focus_console().await {
                eprintln!("sane-console: no se pudo enfocar la consola: {e}");
            }
        }
    }

    Ok(get_niri_outputs().await)
}

pub async fn power_action(action: &str) -> Result<(), String> {
    match action {
        "reboot" => run("systemctl", &["reboot"]).await.map(|_| ()),
        "poweroff" => run("systemctl", &["poweroff"]).await.map(|_| ()),
        "suspend" => run("systemctl", &["suspend"]).await.map(|_| ()),
        "quit" => Ok(()),
        other => Err(format!("acción de energía desconocida: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{MonitorsConfig, PathsConfig};

    fn sample_niri_config() -> AppConfig {
        AppConfig {
            monitors: MonitorsConfig {
                primary: "DVI-D-1".to_string(),
                secondary: "HDMI-A-1".to_string(),
                disable_secondary_on_tv_mobile: false,
            },
            paths: PathsConfig {
                web_browser_bin: "/usr/bin/zen-browser".to_string(),
                ..PathsConfig::default()
            },
            ..AppConfig::default()
        }
    }

    fn find<'a>(outputs: &'a [OutputInfo], name: &str) -> &'a OutputInfo {
        outputs
            .iter()
            .find(|o| o.name == name)
            .unwrap_or_else(|| panic!("salida {name} no encontrada"))
    }

    #[test]
    fn gaming_pc_renders_rules_for_primary_and_secondary() {
        let cfg = sample_niri_config();
        let kdl = render_active_mode_kdl(Mode::Gaming, GamingProfile::Pc, &cfg);

        assert!(kdl.contains("// sane-console mode: gaming"));
        assert!(kdl.contains("match app-id=r#\"(^|\\.)sane[.-]?console$\"#"));
        assert!(kdl.contains("match title=r#\"(?i)^sane[ -]?console$\"#"));
        assert!(kdl.contains("open-on-output \"DVI-D-1\""));
        assert!(kdl.contains("open-on-output \"HDMI-A-1\""));
        assert!(kdl.contains("open-fullscreen true"));
        assert!(kdl.contains("geometry-corner-radius 0"));
        assert!(kdl.contains("clip-to-geometry false"));
        assert!(kdl.contains("sane-rec"));
        for app in [
            "steam",
            "gamescope",
            "dolphin-emu",
            "project.?dream",
            "fortnite",
            "vacuumtube",
            "vesktop",
        ] {
            assert!(kdl.contains(app), "falta regla para {app}:\n{kdl}");
        }
        assert!(kdl.contains("match app-id=r#\"^vesktop$\"#"));
        assert!(kdl.contains("match app-id=r#\"^discord$\"#"));
    }

    #[test]
    fn resolve_outputs_never_disables_sole_hdmi_tv() {
        let cfg = sample_niri_config();
        let mk = |name: &str, enabled: bool| OutputInfo {
            name: name.to_string(),
            width: 1920,
            height: 1080,
            x: 0,
            y: 0,
            transform: "Normal".to_string(),
            enabled,
        };

        // Caso 1: 2 monitores (tu escritorio: DVI-D-1 + HDMI-A-1) -> sí puede apagar HDMI-A-1.
        let (p, s) = resolve_outputs(&[mk("DVI-D-1", true), mk("HDMI-A-1", true)], &cfg);
        assert_eq!(p, "DVI-D-1");
        assert_eq!(s.as_deref(), Some("HDMI-A-1"));

        // Caso 2: Llevas el PC a otra casa y conectas SOLO una TV en HDMI-A-1 -> NUNCA apagar HDMI-A-1.
        let (p, s) = resolve_outputs(&[mk("HDMI-A-1", true)], &cfg);
        assert_eq!(p, "HDMI-A-1");
        assert_eq!(s, None);

        // Caso 3: Solo DVI-D-1 conectado -> no hay secundario que apagar.
        let (p, s) = resolve_outputs(&[mk("DVI-D-1", true)], &cfg);
        assert_eq!(p, "DVI-D-1");
        assert_eq!(s, None);
    }

    #[test]
    fn gaming_tv_and_mobile_respect_disable_secondary_flag() {
        let mut cfg = sample_niri_config();
        // Default seguro para Polaris 10: no apaga HDMI-A-1 en TV/Móvil.
        for profile in [GamingProfile::Tv, GamingProfile::Mobile] {
            let kdl = render_active_mode_kdl(Mode::Gaming, profile, &cfg);
            assert!(
                !kdl.contains("OFF; sin regla para vesktop"),
                "con disable_secondary_on_tv_mobile=false no debe apagar HDMI-A-1 en {profile:?}:\n{kdl}"
            );
            assert!(kdl.contains("match app-id=r#\"^vesktop$\"#"));
        }

        // Solo si el usuario lo activa explícitamente.
        cfg.monitors.disable_secondary_on_tv_mobile = true;
        for profile in [GamingProfile::Tv, GamingProfile::Mobile] {
            let kdl = render_active_mode_kdl(Mode::Gaming, profile, &cfg);
            assert!(kdl.contains("OFF"), "perfil {profile:?} debe indicar OFF:\n{kdl}");
            assert!(kdl.contains("HDMI-A-1"));
            assert!(
                !kdl.contains("match app-id=r#\"^vesktop$\"#"),
                "sin regla de vesktop en {profile:?}:\n{kdl}"
            );
        }
        let tv = render_active_mode_kdl(Mode::Gaming, GamingProfile::Tv, &cfg);
        assert!(tv.contains("Perfil TV"));
        let mobile = render_active_mode_kdl(Mode::Gaming, GamingProfile::Mobile, &cfg);
        assert!(mobile.contains("Perfil Mobile"));
    }

    #[test]
    fn trabajo_renders_browser_primary_and_t3code_secondary() {
        let cfg = sample_niri_config();
        let kdl = render_active_mode_kdl(Mode::Trabajo, GamingProfile::Pc, &cfg);

        assert!(kdl.contains("// sane-console mode: trabajo"));
        assert!(kdl.contains("zen-browser"));
        assert!(kdl.contains("t3code"));
        assert!(kdl.contains("open-on-output \"DVI-D-1\""));
        assert!(kdl.contains("open-on-output \"HDMI-A-1\""));
        assert!(!kdl.contains("geometry-corner-radius 0"));
        assert!(!kdl.contains("open-fullscreen true"));
    }

    #[test]
    fn all_renders_only_clean_comment() {
        let cfg = sample_niri_config();
        let kdl = render_active_mode_kdl(Mode::All, GamingProfile::Pc, &cfg);
        assert!(kdl.contains("// sane-console mode: all"));
        assert!(!kdl.contains("window-rule"));
        assert!(!kdl.contains("open-on-output"));
    }

    #[test]
    fn render_uses_configured_monitor_names() {
        let mut cfg = sample_niri_config();
        cfg.monitors.primary = "DP-3".to_string();
        cfg.monitors.secondary = "HDMI-A-2".to_string();

        let gaming = render_active_mode_kdl(Mode::Gaming, GamingProfile::Pc, &cfg);
        assert!(gaming.contains("open-on-output \"DP-3\""));
        assert!(gaming.contains("open-on-output \"HDMI-A-2\""));
        assert!(!gaming.contains("DVI-D-1"));

        let trabajo = render_active_mode_kdl(Mode::Trabajo, GamingProfile::Pc, &cfg);
        assert!(trabajo.contains("open-on-output \"DP-3\""));
        assert!(trabajo.contains("open-on-output \"HDMI-A-2\""));
        assert!(!trabajo.contains("DVI-D-1"));
    }

    #[test]
    fn renders_balanced_braces() {
        let cfg = sample_niri_config();
        for mode in [Mode::Gaming, Mode::Trabajo, Mode::All] {
            for profile in [GamingProfile::Pc, GamingProfile::Tv, GamingProfile::Mobile] {
                let kdl = render_active_mode_kdl(mode, profile, &cfg);
                let opens = kdl.matches('{').count();
                let closes = kdl.matches('}').count();
                assert_eq!(opens, closes, "llaves desbalanceadas en {mode:?}/{profile:?}");
                assert!(kdl.ends_with('\n'));
            }
        }
    }

    #[tokio::test]
    async fn write_active_mode_kdl_writes_atomically_in_temp_dir() {
        let dir = std::env::temp_dir()
            .join(format!("sane-console-modes-test-{}", std::process::id()));
        let path = dir.join("niri").join("active-mode.kdl");
        let _ = tokio::fs::remove_dir_all(&dir).await;

        write_active_mode_kdl(&path, "// primera versión\n")
            .await
            .expect("debe crear directorios y escribir");
        let content = tokio::fs::read_to_string(&path).await.expect("leer kdl");
        assert_eq!(content, "// primera versión\n");

        let tmp = dir.join("niri").join("active-mode.kdl.tmp");
        assert!(!tmp.exists(), "el .tmp debe desaparecer tras el rename");

        write_active_mode_kdl(&path, "// segunda versión\n")
            .await
            .expect("debe sobrescribir");
        let content = tokio::fs::read_to_string(&path).await.expect("leer kdl");
        assert_eq!(content, "// segunda versión\n");
        assert!(!tmp.exists());

        let _ = tokio::fs::remove_dir_all(&dir).await;
    }

    #[test]
    fn parses_niri_outputs_json() {
        let raw = r#"{
            "HDMI-A-1": {
                "name": "HDMI-A-1",
                "modes": [{"width": 1920, "height": 1080}],
                "logical": {"x": 1360, "y": 0, "width": 768, "height": 1366, "scale": 1.0, "transform": "90"}
            },
            "DVI-D-1": {
                "name": "DVI-D-1",
                "logical": {"x": 0, "y": 0, "width": 1360, "height": 768, "scale": 1.0, "transform": "Normal"}
            },
            "DP-1": {
                "name": "DP-1",
                "logical": null
            }
        }"#;
        let outputs = parse_outputs(raw);
        assert_eq!(outputs.len(), 3);

        let dvi = find(&outputs, "DVI-D-1");
        assert_eq!((dvi.width, dvi.height, dvi.x, dvi.y), (1360, 768, 0, 0));
        assert_eq!(dvi.transform, "Normal");
        assert!(dvi.enabled);

        let hdmi = find(&outputs, "HDMI-A-1");
        assert_eq!((hdmi.width, hdmi.height, hdmi.x, hdmi.y), (768, 1366, 1360, 0));
        assert_eq!(hdmi.transform, "90");
        assert!(hdmi.enabled);

        let dp = find(&outputs, "DP-1");
        assert!(!dp.enabled);
        assert_eq!(dp.width, 0);
        assert_eq!(dp.height, 0);
    }

    #[test]
    fn invalid_output_json_returns_empty() {
        assert!(parse_outputs("no es json").is_empty());
        assert!(parse_outputs("[]").is_empty());
        assert!(parse_outputs("{}").is_empty());
    }

    #[test]
    fn finds_console_window_by_app_id_or_title() {
        let by_app = r#"[
            {"id": 2, "title": "Otra", "app_id": "com.t3tools.T3Code"},
            {"id": 7, "title": "cualquier cosa", "app_id": "sane-console"}
        ]"#;
        assert_eq!(find_console_window(by_app), Some(7));

        let by_title = r#"[
            {"id": 3, "title": "zen", "app_id": "zen"},
            {"id": 9, "title": "sane-console", "app_id": "algo"}
        ]"#;
        assert_eq!(find_console_window(by_title), Some(9));

        let by_tauri_id = r#"[
            {"id": 4, "title": "sane-console", "app_id": "dev.sane.console"}
        ]"#;
        assert_eq!(find_console_window(by_tauri_id), Some(4));

        let none = r#"[{"id": 1, "title": "sane-console-otra", "app_id": "otra"}]"#;
        assert_eq!(find_console_window(none), None);
        assert_eq!(find_console_window("basura"), None);
    }

    #[test]
    fn validates_scope_unit_names() {
        assert!(valid_unit_name("sane-mode-all-shell"));
        assert!(valid_unit_name("sane-mode-trabajo_t3code_1"));
        assert!(!valid_unit_name(""));
        assert!(!valid_unit_name("sane mode"));
        assert!(!valid_unit_name("sane-mode;rm -rf /"));
        assert!(!valid_unit_name("sane-mode.scope"));
        assert!(!valid_unit_name("sane-mode/otro"));
    }

    #[tokio::test]
    async fn spawn_in_scope_rejects_invalid_unit_without_spawning() {
        let err = spawn_in_scope("sane-mode;mal", "true", &[]).await.unwrap_err();
        assert!(err.contains("inválido"));
        let err = spawn_in_scope("sane-mode-ok", "", &[]).await.unwrap_err();
        assert!(err.contains("vacío"));
    }

    #[tokio::test]
    async fn quit_power_action_is_ok_and_unknown_is_error() {
        assert!(power_action("quit").await.is_ok());
        assert!(power_action("apagar-todo").await.is_err());
    }

    #[test]
    fn unwraps_niri_socket_reply_and_reads_window_state() {
        let reply = serde_json::json!({
            "Ok": {
                "Windows": [
                    { "id": 1, "app_id": "sane-console", "title": "sane-console", "is_focused": false },
                    { "id": 2, "app_id": "steam_app_584400", "title": "Sonic Mania (Proton)", "is_focused": true }
                ]
            }
        });
        let ok = unwrap_niri_ok(reply).unwrap();
        let wins = ok.get("Windows").and_then(Value::as_array).unwrap();
        assert!(!is_console_focused_in(wins));
        let sess = detect_live_game_session_from(wins).unwrap();
        assert_eq!(sess.id, "steam_app_584400");
        assert_eq!(sess.title, "Sonic Mania");
        assert!(unwrap_niri_ok(serde_json::json!({ "Err": "bad" })).is_none());
    }

    #[test]
    fn epic_launcher_is_ignored_and_epic_game_window_is_detected() {
        assert!(is_epic_launcher_app_id("EpicGamesLauncher"));
        assert!(is_epic_launcher_app_id("epic-games-launcher"));
        assert!(is_epic_launcher_app_id("com.epicgames.eglv2"));
        assert!(is_epic_launcher_app_id("eglv2"));
        assert!(!is_epic_launcher_app_id("FortniteClient-Win64-Shipping.exe"));

        assert!(!is_target_game_app_id("EpicGamesLauncher"));
        assert!(is_target_game_app_id("FortniteClient-Win64-Shipping.exe"));

        let windows = vec![
            serde_json::json!({ "id": 1, "app_id": "sane-console" }),
            serde_json::json!({ "id": 2, "app_id": "vesktop" }),
            serde_json::json!({ "id": 3, "app_id": "com.t3tools.T3Code" }),
            serde_json::json!({ "id": 4, "app_id": "sane-rec" }),
            serde_json::json!({ "id": 5, "app_id": "EpicGamesLauncher" }),
            serde_json::json!({ "id": 6, "app_id": "old-game" }),
        ];
        assert_eq!(find_epic_game_window(&windows, &[6]), None);

        let mut with_generic = windows.clone();
        with_generic.push(serde_json::json!({ "id": 7, "app_id": "other-epic-game" }));
        assert_eq!(
            find_epic_game_window(&with_generic, &[6]),
            Some((7, "other-epic-game".to_string()))
        );

        with_generic.push(serde_json::json!({ "id": 8, "app_id": "FortniteClient-Win64-Shipping.exe" }));
        assert_eq!(
            find_epic_game_window(&with_generic, &[6]),
            Some((8, "FortniteClient-Win64-Shipping.exe".to_string()))
        );
    }

    #[test]
    fn target_game_app_ids_include_vacuumflix_netflix_and_crunchy() {
        assert!(is_target_game_app_id("netflix"));
        assert!(is_target_game_app_id("vacuumflix"));
        assert!(is_target_game_app_id("crunchy-deck"));
    }
}
