#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_updater;
mod artwork;
mod audio;
mod bluetooth;
mod config;
mod controllers;
mod cursor;
mod downloads;
mod gamepad;
mod launcher;
mod library;
mod modes;
mod network;
mod overlay;
mod pepomote;
mod proton;
mod sanerec;
mod sfx;
mod spotifast;
mod system_extras;
mod types;
mod updates;
mod vesktop;

use std::collections::HashMap;
use std::io::{Read as _, Write as _};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{Mutex, RwLock};

use crate::cursor::CursorController;
use crate::gamepad::{GamepadHandle, GamepadService};
use crate::launcher::SessionManager;
use crate::modes::InhibitGuard;
use crate::overlay::QamOverlay;
use crate::types::{
    ActiveSession, AppConfig, ArtworkStatus, ArtworkUpdate, ConsoleState, DolphinEasyStatus,
    GameEntry, GamepadInfo, GamingProfile, MediaApp, Mode, NowPlaying, OutputInfo, PepoMoteStatus,
};

struct AppState {
    cfg: RwLock<AppConfig>,
    mode: Mutex<Mode>,
    profile: Mutex<GamingProfile>,
    inhibit: Mutex<InhibitGuard>,
    sessions: SessionManager,
    cursor: Arc<CursorController>,
    controllers: Arc<StdMutex<Vec<GamepadInfo>>>,
    gamepad_handle: GamepadHandle,
    /// Cuando true, gilrs ignora botones normales para no controlar la UI detrás del juego.
    gamepad_muted: Arc<AtomicBool>,
    /// Cuando true, el usuario abrió el Menú rápido y el watcher de lanzamiento no roba foco.
    overlay_active: Arc<AtomicBool>,
    /// Generación del último lanzamiento para cancelar watchers anteriores.
    launch_gen: Arc<AtomicU64>,
    /// Panel flotante layer-shell (Quickshell) sobre el juego.
    qam: QamOverlay,
}

#[derive(Clone, Serialize)]
struct CaptureToastPayload<'a> {
    title: &'a str,
    subtitle: &'a str,
    tone: &'a str,
}

fn profile_label(p: GamingProfile) -> &'static str {
    match p {
        GamingProfile::Pc => "Monitor",
        GamingProfile::Tv => "TV",
        GamingProfile::Mobile => "Portátil",
    }
}

fn clamp_brightness_step(current: u8, delta: i16) -> u8 {
    (current as i16 + delta).clamp(5, 100) as u8
}

fn parse_identify_action(action: &str) -> Option<usize> {
    let rest = action.strip_prefix("identify-p")?;
    if rest.len() != 1 || !rest.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let idx = rest.parse::<usize>().ok()?;
    (idx < 4).then_some(idx)
}

async fn cfg_snapshot(state: &AppState) -> AppConfig {
    state.cfg.read().await.clone()
}

async fn build_qam_json(state: &AppState, game_title: Option<String>) -> String {
    let cfg = cfg_snapshot(state).await;
    let current_session = state.sessions.current().await;
    let live_session = if current_session.is_some() {
        None
    } else {
        modes::detect_live_game_session().await
    };
    let has_active_session = current_session.is_some() || live_session.is_some();
    let title = match game_title {
        Some(t) => t,
        None => match current_session {
            Some(s) => s.title,
            None => live_session
                .map(|s| s.title)
                .unwrap_or_else(|| "Juego".to_string()),
        },
    };
    let profile = *state.profile.lock().await;
    let ctrl_list: Vec<GamepadInfo> = state
        .controllers
        .lock()
        .map(|c| c.clone())
        .unwrap_or_default();
    let (pm_mode, pm_players) = pepomote::quick_status_sync();
    let pepomote_players: Vec<serde_json::Value> = pm_players
        .iter()
        .map(|p| {
            let (badge, role_label) = pepomote::format_player_role_es(p, &pm_mode, &pm_players);
            serde_json::json!({
                "slot": p.slot,
                "badge": badge,
                "name": p.name,
                "roleLabel": role_label,
                "batteryPct": p.battery_pct,
                "rttMs": p.rtt_ms.map(|r| r.round() as i64),
                "role": p.role,
                "ownNunchuk": p.own_nunchuk,
            })
        })
        .collect();
    let controllers: Vec<serde_json::Value> = ctrl_list
        .iter()
        .take(4)
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "layout": c.layout,
                "connection": c.connection,
                "batteryPct": c.battery_pct,
                "charging": c.charging,
            })
        })
        .collect();
    let ind = network::read_system_indicators();
    let (np, rec, vs, sys_audio) = tokio::join!(
        spotifast::get_status_mpris_with_config(&cfg.music),
        sanerec::get_status(&cfg.paths.sanerec_bin),
        vesktop::get_state(),
        audio::get_state(),
    );
    let music_label = if np.player_name.is_empty() {
        "Música".to_string()
    } else {
        format!("Música · {}", np.player_name)
    };
    let desktop_mode_label = if modes::backend_info().supports_modes {
        "Cambiar a Escritorio"
    } else {
        "Salir al escritorio"
    };
    let sf_track = if np.available && !np.title.is_empty() {
        if np.artist.is_empty() {
            np.title
        } else {
            format!("{} · {}", np.title, np.artist)
        }
    } else {
        String::new()
    };
    let sf_vol_pct = (np.volume.clamp(0.0, 1.0) * 100.0).round() as i32;
    serde_json::json!({
        "gameTitle": title,
        "primaryOutput": cfg.monitors.primary,
        "profileLabel": profile_label(profile),
        "musicLabel": music_label,
        "desktopModeLabel": desktop_mode_label,
        "cursorOn": state.cursor.is_enabled(),
        "sfPlaying": np.playing,
        "sfTrack": sf_track,
        "sfVolPct": sf_vol_pct,
        "recAvailable": rec.available,
        "recRunning": rec.is_running,
        "recRecording": rec.is_recording,
        "recDurationSecs": rec.duration_secs,
        "recBufferSecs": rec.current_buffer_secs,
        "recMaxMemoryMb": rec.max_memory_mb,
        "recRamMb": rec.ram_usage_mb,
        "recElapsedSecs": rec.recording_elapsed_secs,
        "recCaptureDesktop": rec.capture_desktop,
        "recCaptureMic": rec.capture_mic,
        "sysAudioAvailable": sys_audio.available,
        "sysVolPct": sys_audio.volume_pct,
        "sysMuted": sys_audio.muted,
        "sysSinkLabel": sys_audio.default_sink_label,
        "sysSinkCount": sys_audio.sinks.len(),
        "vesktopConnected": vs.bridge_connected,
        "vesktopInVoice": vs.in_voice,
        "vesktopChannel": vs.channel_name,
        "vesktopMute": vs.self_mute,
        "vesktopDeaf": vs.self_deaf,
        "controllers": controllers,
        "pepomoteMode": pm_mode,
        "pepomotePlayers": pepomote_players,
        "batteryAvailable": ind.battery_available,
        "batteryPct": ind.battery_pct.unwrap_or(0),
        "batteryCharging": ind.battery_charging,
        "brightnessAvailable": ind.brightness_available,
        "brightnessPct": ind.brightness_pct.unwrap_or(50),
        "sfxMuted": crate::sfx::is_muted(),
        "hasActiveSession": has_active_session,
    })
    .to_string()
}

async fn run_capture_clip_flow(app: AppHandle) {
    let state = app.state::<AppState>();
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    state
        .qam
        .show_toast("Guardando clip…", "sane-rec", "saving")
        .await;
    let _ = app.emit(
        "capture-toast",
        CaptureToastPayload {
            title: "Guardando clip…",
            subtitle: "sane-rec",
            tone: "saving",
        },
    );

    match sanerec::save_clip(&bin).await {
        Ok(res) => {
            let file_name = res
                .path
                .as_deref()
                .and_then(|p| std::path::Path::new(p).file_name())
                .and_then(|s| s.to_str())
                .unwrap_or("Replay guardado");
            let toast_title = match res.saved_duration_sec {
                Some(d) if d.is_finite() && d > 0.0 => {
                    format!("Clip guardado ({} s)", d.round() as u32)
                }
                _ => "Clip guardado".to_string(),
            };
            state.qam.show_toast(&toast_title, file_name, "saved").await;
            let _ = app.emit(
                "capture-toast",
                CaptureToastPayload {
                    title: &toast_title,
                    subtitle: file_name,
                    tone: "saved",
                },
            );
            let _ = app.emit("sanerec-changed", &res.status);
        }
        Err(err) => {
            state
                .qam
                .show_toast("Error al guardar clip", &err, "error")
                .await;
            let _ = app.emit(
                "capture-toast",
                CaptureToastPayload {
                    title: "Error al guardar clip",
                    subtitle: &err,
                    tone: "error",
                },
            );
        }
    }
}

async fn handle_qam_action(app: AppHandle, action: String) {
    let state = app.state::<AppState>();
    let cfg = cfg_snapshot(&state).await;
    match action.as_str() {
        "resume" => {
            state.qam.close_panel().await;
            state.overlay_active.store(false, Ordering::SeqCst);
        }
        "rec-save" => {
            state.qam.close_panel().await;
            state.overlay_active.store(false, Ordering::SeqCst);
            let ah = app.clone();
            tauri::async_runtime::spawn(async move {
                run_capture_clip_flow(ah).await;
            });
        }
        "rec-toggle" => {
            match sanerec::toggle_record(&cfg.paths.sanerec_bin).await {
                Ok(res) => {
                    let (t, tone) = if res.status.is_recording {
                        ("Grabación iniciada", "recording")
                    } else {
                        ("Grabación guardada", "saved")
                    };
                    state.qam.show_toast(t, "sane-rec", tone).await;
                    let _ = app.emit("sanerec-changed", &res.status);
                }
                Err(err) => {
                    state.qam.show_toast("Error grabación", &err, "error").await;
                }
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "rec-replay-toggle" => {
            match sanerec::toggle_replay(&cfg.paths.sanerec_bin).await {
                Ok(res) => {
                    let msg = if res.status.is_running {
                        "Búfer de clips activado"
                    } else {
                        "Búfer de clips detenido"
                    };
                    state.qam.show_toast(msg, "sane-rec", "saved").await;
                    let _ = app.emit("sanerec-changed", &res.status);
                }
                Err(err) => {
                    state.qam.show_toast("Error sane-rec", &err, "error").await;
                }
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "rec-toggle-desktop" | "rec-toggle-mic" => {
            let bin = &cfg.paths.sanerec_bin;
            let cur = sanerec::get_status(bin).await;
            let res = if action == "rec-toggle-desktop" {
                sanerec::set_capture_desktop(bin, !cur.capture_desktop).await
            } else {
                sanerec::set_capture_mic(bin, !cur.capture_mic).await
            };
            match res {
                Ok(res) => {
                    let _ = app.emit("sanerec-changed", &res.status);
                }
                Err(err) => {
                    state.qam.show_toast("sane-rec", &err, "error").await;
                }
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sys-vol-down" | "sys-vol-up" => {
            let delta = if action == "sys-vol-down" { -5 } else { 5 };
            if let Err(err) = audio::change_volume(delta).await {
                state.qam.show_toast("Audio", &err, "error").await;
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sys-mute" => {
            if let Err(err) = audio::toggle_mute().await {
                state.qam.show_toast("Audio", &err, "error").await;
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sys-sink-next" => {
            if let Err(err) = audio::cycle_sink().await {
                state.qam.show_toast("Audio", &err, "error").await;
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "vesktop-mute" | "vesktop-deaf" | "vesktop-disconnect" => {
            let v_act = match action.as_str() {
                "vesktop-mute" => "toggle_mute",
                "vesktop-deaf" => "toggle_deafen",
                _ => "disconnect",
            };
            match vesktop::run_action(&cfg.paths.vesktop_bin, v_act, None, None, None).await {
                Ok(vs) => {
                    let _ = app.emit("vesktop-changed", &vs);
                }
                Err(err) => {
                    state.qam.show_toast("Vesktop", &err, "error").await;
                }
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "vesktop-focus" => {
            state.qam.close_panel().await;
            state.overlay_active.store(false, Ordering::SeqCst);
            let _ = vesktop::run_action(&cfg.paths.vesktop_bin, "focus_vesktop", None, None, None)
                .await;
        }
        "sf-toggle" => {
            if let Ok(np) = spotifast::run_command_with_config(
                &cfg.paths.spotifast_bin,
                &cfg.music,
                "play-pause",
                None,
            )
            .await
            {
                let _ = app.emit("spotifast-changed", &np);
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sf-next" => {
            if let Ok(np) = spotifast::run_command_with_config(
                &cfg.paths.spotifast_bin,
                &cfg.music,
                "next",
                None,
            )
            .await
            {
                let _ = app.emit("spotifast-changed", &np);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sf-prev" => {
            if let Ok(np) = spotifast::run_command_with_config(
                &cfg.paths.spotifast_bin,
                &cfg.music,
                "previous",
                None,
            )
            .await
            {
                let _ = app.emit("spotifast-changed", &np);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "bright-down" | "bright-up" => {
            let ind = network::read_system_indicators();
            let delta = if action == "bright-down" { -10 } else { 10 };
            let next = clamp_brightness_step(ind.brightness_pct.unwrap_or(50), delta);
            if let Err(err) = network::set_brightness(next) {
                state.qam.show_toast("Pantalla", &err, "error").await;
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sfx-toggle" => {
            let next = !crate::sfx::is_muted();
            crate::sfx::set_muted(next);
            let _ = app.emit("sfx-changed", next);
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "sf-vol-down" | "sf-vol-up" => {
            let cmd = if action == "sf-vol-down" {
                "volume-down"
            } else {
                "volume-up"
            };
            if let Ok(np) = spotifast::run_command_with_config(
                &cfg.paths.spotifast_bin,
                &cfg.music,
                cmd,
                Some("5"),
            )
            .await
            {
                let _ = app.emit("spotifast-changed", &np);
            }
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "profile" => {
            let next = {
                let mut p = state.profile.lock().await;
                *p = match *p {
                    GamingProfile::Pc => GamingProfile::Tv,
                    GamingProfile::Tv => GamingProfile::Mobile,
                    GamingProfile::Mobile => GamingProfile::Pc,
                };
                *p
            };
            if *state.mode.lock().await == Mode::Gaming {
                let mut inhibit = state.inhibit.lock().await;
                let _ = modes::apply_mode(Mode::Gaming, next, &cfg, &mut inhibit).await;
            }
            let _ = app.emit(
                "mode-changed",
                ModeChangedPayload {
                    mode: *state.mode.lock().await,
                    profile: next,
                },
            );
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "cursor" => {
            let next = !state.cursor.is_enabled();
            state.cursor.set_enabled(next);
            let json = build_qam_json(&state, None).await;
            state.qam.set_state(&json).await;
        }
        "pepomote" => {
            state.qam.close_panel().await;
            state.overlay_active.store(false, Ordering::SeqCst);
            let _ = modes::focus_console().await;
            let _ = app.emit("open-pepomote-modal", ());
        }
        "close-session" => {
            state.qam.close_panel().await;
            state.launch_gen.fetch_add(1, Ordering::SeqCst);
            state.overlay_active.store(false, Ordering::SeqCst);
            state.gamepad_muted.store(false, Ordering::SeqCst);
            let _ = modes::close_game_window().await;
            let _ = state.sessions.close_active(Arc::clone(&state.cursor)).await;
            let pm_bin = cfg.paths.pepomote_bin.clone();
            if pepomote::get_status(&pm_bin).await.running {
                let _ = pepomote::set_mode(&pm_bin, "gamepad").await;
            }
            let _ = app.emit("session-changed", Option::<ActiveSession>::None);
            let _ = app.emit(
                "launch-status",
                LaunchStatusPayload {
                    phase: "closed",
                    app_id: "",
                },
            );
            let _ = modes::focus_console().await;
        }
        "mode-trabajo" | "mode-all" => {
            let target = if action == "mode-trabajo" {
                Mode::Trabajo
            } else {
                Mode::All
            };
            state.qam.stop();
            state.cursor.set_enabled(false);
            let profile = *state.profile.lock().await;
            let mut inhibit = state.inhibit.lock().await;
            let _ = modes::apply_mode(target, profile, &cfg, &mut inhibit).await;
            app.exit(0);
        }
        "suspend" => {
            state.qam.close_panel().await;
            state.overlay_active.store(false, Ordering::SeqCst);
            let _ = modes::power_action("suspend").await;
        }
        "reboot" | "poweroff" | "quit" => {
            state.qam.stop();
            state.cursor.set_enabled(false);
            state.inhibit.lock().await.stop();
            if action == "quit" {
                app.exit(0);
            } else {
                let _ = modes::power_action(&action).await;
            }
        }
        _ => {
            if let Some(idx) = parse_identify_action(&action) {
                match state.gamepad_handle.identify(idx) {
                    Ok(()) => {
                        state
                            .qam
                            .show_toast(&format!("Identificando P{}", idx + 1), "Mando", "saved")
                            .await;
                    }
                    Err(err) => {
                        state.qam.show_toast("Mandos", &err, "error").await;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Serialize)]
struct LaunchStatusPayload<'a> {
    phase: &'a str,
    app_id: &'a str,
}

#[derive(Clone, Serialize)]
struct GamepadActionPayload<'a> {
    player: usize,
    action: &'a str,
    layout: &'a str,
}

#[derive(Clone, Serialize)]
struct InputDevicePayload<'a> {
    mode: &'a str,
    layout: &'a str,
}

#[derive(Clone, Serialize)]
struct ModeChangedPayload {
    mode: Mode,
    profile: GamingProfile,
}

impl AppState {
    async fn snapshot(&self) -> ConsoleState {
        let mode = *self.mode.lock().await;
        let profile = *self.profile.lock().await;
        let inhibit_active = self.inhibit.lock().await.is_active();
        let controllers: Vec<GamepadInfo> = self
            .controllers
            .lock()
            .map(|c| c.clone())
            .unwrap_or_default();
        let active_session = match self.sessions.current().await {
            Some(s) => Some(s),
            None => modes::detect_live_game_session().await,
        };
        let outputs = modes::get_niri_outputs().await;

        ConsoleState {
            mode,
            profile,
            controllers,
            active_session,
            outputs,
            inhibit_active,
        }
    }
}

#[tauri::command]
async fn get_state(state: State<'_, AppState>) -> Result<ConsoleState, String> {
    Ok(state.snapshot().await)
}

#[tauri::command]
async fn get_config(state: State<'_, AppState>) -> Result<AppConfig, String> {
    Ok(cfg_snapshot(&state).await)
}

#[tauri::command]
async fn get_niri_outputs() -> Result<Vec<OutputInfo>, String> {
    Ok(modes::get_niri_outputs().await)
}

#[tauri::command]
async fn switch_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: Mode,
    profile: Option<GamingProfile>,
) -> Result<ConsoleState, String> {
    let target_profile = match profile {
        Some(p) => p,
        None => *state.profile.lock().await,
    };

    if mode != Mode::Gaming {
        state.cursor.set_enabled(false);
    }

    {
        let cfg = cfg_snapshot(&state).await;
        let mut inhibit = state.inhibit.lock().await;
        modes::apply_mode(mode, target_profile, &cfg, &mut inhibit).await?;
    }

    *state.mode.lock().await = mode;
    *state.profile.lock().await = target_profile;

    let _ = app.emit(
        "mode-changed",
        ModeChangedPayload {
            mode,
            profile: target_profile,
        },
    );

    let snapshot = state.snapshot().await;

    // En Trabajo y ALL, sane-console se cierra limpio hasta su próxima activación.
    if mode != Mode::Gaming {
        state.qam.stop();
        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(180)).await;
            app_exit.exit(0);
        });
    }

    Ok(snapshot)
}

#[tauri::command]
async fn set_gaming_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    profile: GamingProfile,
) -> Result<ConsoleState, String> {
    *state.profile.lock().await = profile;
    let current_mode = *state.mode.lock().await;

    if current_mode == Mode::Gaming {
        let cfg = cfg_snapshot(&state).await;
        let mut inhibit = state.inhibit.lock().await;
        modes::apply_mode(Mode::Gaming, profile, &cfg, &mut inhibit).await?;
    }

    let _ = app.emit(
        "mode-changed",
        ModeChangedPayload {
            mode: current_mode,
            profile,
        },
    );

    Ok(state.snapshot().await)
}

#[tauri::command]
async fn list_games(state: State<'_, AppState>) -> Result<Vec<GameEntry>, String> {
    Ok(library::scan_all(&cfg_snapshot(&state).await))
}

#[tauri::command]
async fn toggle_favorite_game(id: String) -> Result<Vec<String>, String> {
    library::toggle_favorite(&id)
}

#[tauri::command]
async fn list_steam_downloads(
    state: State<'_, AppState>,
) -> Result<downloads::DownloadsSnapshot, String> {
    Ok(downloads::scan_steam_downloads(&cfg_snapshot(&state).await))
}

#[tauri::command]
async fn open_steam_downloads() -> Result<(), String> {
    downloads::open_steam_downloads().await
}

#[tauri::command]
async fn trigger_steam_install(state: State<'_, AppState>, app_id: String) -> Result<(), String> {
    let profile = *state.profile.lock().await;
    if matches!(profile, GamingProfile::Tv | GamingProfile::Mobile) {
        state.cursor.set_enabled(true);
    }
    downloads::trigger_steam_install(&app_id).await
}

#[tauri::command]
async fn trigger_steam_uninstall(state: State<'_, AppState>, app_id: String) -> Result<(), String> {
    let profile = *state.profile.lock().await;
    if matches!(profile, GamingProfile::Tv | GamingProfile::Mobile) {
        state.cursor.set_enabled(true);
    }
    downloads::trigger_steam_uninstall(&app_id).await
}

#[tauri::command]
async fn trigger_steam_validate(state: State<'_, AppState>, app_id: String) -> Result<(), String> {
    let profile = *state.profile.lock().await;
    if matches!(profile, GamingProfile::Tv | GamingProfile::Mobile) {
        state.cursor.set_enabled(true);
    }
    downloads::trigger_steam_validate(&app_id).await
}

#[tauri::command]
async fn list_epic_catalog(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<downloads::EpicCatalogItem>, String> {
    Ok(downloads::list_epic_catalog(
        &query,
        &cfg_snapshot(&state).await,
    ))
}

#[tauri::command]
async fn sfx_set_muted(muted: bool) -> Result<(), String> {
    sfx::set_muted(muted);
    Ok(())
}

#[tauri::command]
async fn search_steam_catalog(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<downloads::SteamCatalogItem>, String> {
    Ok(downloads::search_steam_catalog(&query, &cfg_snapshot(&state).await).await)
}

#[tauri::command]
async fn list_proton_tools() -> Result<Vec<proton::ProtonTool>, String> {
    Ok(proton::list_proton_tools())
}

#[tauri::command]
async fn get_app_proton(app_id: String) -> Result<String, String> {
    Ok(proton::get_app_proton(&app_id))
}

#[tauri::command]
async fn set_app_proton(app_id: String, tool_id: String) -> Result<String, String> {
    proton::set_app_proton(&app_id, &tool_id).await
}

#[tauri::command]
async fn get_app_gamescope(app_id: String) -> Result<bool, String> {
    Ok(proton::get_app_gamescope(&app_id))
}

#[tauri::command]
async fn set_app_gamescope(
    state: State<'_, AppState>,
    app_id: String,
    enable: bool,
) -> Result<bool, String> {
    let cfg = cfg_snapshot(&state).await;
    proton::set_app_gamescope(&app_id, &cfg.gamescope, enable).await
}

#[tauri::command]
async fn sanerec_status(state: State<'_, AppState>) -> Result<sanerec::SaneRecStatus, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    Ok(sanerec::get_status(&bin).await)
}

#[tauri::command]
async fn sanerec_save_clip(app: AppHandle) -> Result<(), String> {
    let ah = app.clone();
    run_capture_clip_flow(ah).await;
    Ok(())
}

#[tauri::command]
async fn sanerec_toggle_record(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::toggle_record(&bin).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    let (t, tone) = if res.status.is_recording {
        ("Grabación iniciada", "recording")
    } else {
        ("Grabación guardada", "saved")
    };
    state.qam.show_toast(t, "sane-rec", tone).await;
    Ok(res)
}

#[tauri::command]
async fn sanerec_toggle_replay(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::toggle_replay(&bin).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    Ok(res)
}

#[tauri::command]
async fn sanerec_set_duration(
    app: AppHandle,
    state: State<'_, AppState>,
    secs: u32,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::set_duration(&bin, secs).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    Ok(res)
}

#[tauri::command]
async fn sanerec_set_max_memory(
    app: AppHandle,
    state: State<'_, AppState>,
    mb: u32,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::set_max_memory(&bin, mb).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    Ok(res)
}

#[tauri::command]
async fn sanerec_set_capture_desktop(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::set_capture_desktop(&bin, enabled).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    Ok(res)
}

#[tauri::command]
async fn sanerec_set_capture_mic(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<sanerec::SaneRecActionResult, String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    let res = sanerec::set_capture_mic(&bin, enabled).await?;
    let _ = app.emit("sanerec-changed", &res.status);
    Ok(res)
}

#[tauri::command]
async fn audio_status() -> Result<audio::SystemAudioState, String> {
    Ok(audio::get_state().await)
}

#[tauri::command]
async fn audio_change_volume(delta_pct: i32) -> Result<audio::SystemAudioState, String> {
    audio::change_volume(delta_pct).await
}

#[tauri::command]
async fn audio_toggle_mute() -> Result<audio::SystemAudioState, String> {
    audio::toggle_mute().await
}

#[tauri::command]
async fn audio_cycle_sink() -> Result<audio::SystemAudioState, String> {
    audio::cycle_sink().await
}

#[tauri::command]
async fn sanerec_list_clips(limit: Option<usize>) -> Result<Vec<sanerec::ClipItem>, String> {
    Ok(sanerec::list_clips(limit.unwrap_or(96)).await)
}

#[tauri::command]
async fn sanerec_delete_clip(path: String) -> Result<(), String> {
    sanerec::delete_clip(&path).await
}

#[tauri::command]
async fn sanerec_copy_clip(path: String) -> Result<String, String> {
    sanerec::copy_clip_to_clipboard(&path).await
}

#[tauri::command]
async fn sanerec_open_app(state: State<'_, AppState>) -> Result<(), String> {
    let bin = cfg_snapshot(&state).await.paths.sanerec_bin;
    sanerec::open_app(&bin).await
}

#[tauri::command]
async fn sanerec_clip_stream_url(path: String) -> Result<String, String> {
    sanerec::clip_stream_url(&path)
}

#[tauri::command]
async fn sanerec_open_external(path: String) -> Result<(), String> {
    sanerec::open_clip_external(&path).await
}

#[tauri::command]
async fn updates_status() -> Result<updates::UpdatesStatus, String> {
    Ok(updates::read_updates_status())
}

#[tauri::command]
async fn updates_check_now(app: AppHandle) -> Result<updates::UpdatesStatus, String> {
    let st = updates::check_updates_now().await?;
    let _ = app.emit("updates-changed", &st);
    Ok(st)
}

#[tauri::command]
async fn updates_launch_terminal() -> Result<(), String> {
    updates::launch_cachy_update().await
}

#[tauri::command]
async fn updates_needs_sudo() -> Result<bool, String> {
    Ok(updates::needs_sudo_password().await)
}

#[tauri::command]
async fn updates_run_native(
    app: AppHandle,
    password: Option<String>,
) -> Result<updates::UpdatesStatus, String> {
    let app_ev = app.clone();
    let res = updates::run_native_update(password, move |ev| {
        let _ = app_ev.emit("update-progress", &ev);
    })
    .await?;
    let _ = app.emit("updates-changed", &res);
    Ok(res)
}

#[tauri::command]
async fn vesktop_status() -> Result<vesktop::VesktopState, String> {
    Ok(vesktop::get_state().await)
}

#[tauri::command]
async fn vesktop_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    channel_id: Option<String>,
    user_id: Option<String>,
    volume: Option<f64>,
) -> Result<vesktop::VesktopState, String> {
    let bin = cfg_snapshot(&state).await.paths.vesktop_bin;
    let vs = vesktop::run_action(
        &bin,
        &action,
        channel_id.as_deref(),
        user_id.as_deref(),
        volume,
    )
    .await?;
    let _ = app.emit("vesktop-changed", &vs);
    Ok(vs)
}

#[tauri::command]
async fn vesktop_prepare_bridge() -> Result<String, String> {
    let path = vesktop::prepare_bridge_bundle()?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
async fn vesktop_activate_bridge(app: AppHandle) -> Result<String, String> {
    let msg = vesktop::activate_bridge_in_vesktop_config()?;
    let vs = vesktop::get_state().await;
    let _ = app.emit("vesktop-changed", &vs);
    Ok(msg)
}

#[tauri::command]
async fn vesktop_deactivate_bridge(app: AppHandle) -> Result<String, String> {
    let msg = vesktop::deactivate_bridge_in_vesktop_config()?;
    let vs = vesktop::get_state().await;
    let _ = app.emit("vesktop-changed", &vs);
    Ok(msg)
}

#[tauri::command]
async fn vesktop_share_clip(state: State<'_, AppState>, path: String) -> Result<String, String> {
    let bin = cfg_snapshot(&state).await.paths.vesktop_bin;
    vesktop::share_clip_to_vesktop(&path, &bin).await
}

#[tauri::command]
async fn vesktop_restart(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let bin = cfg_snapshot(&state).await.paths.vesktop_bin;
    let msg = vesktop::restart_vesktop(&bin).await?;
    let vs = vesktop::get_state().await;
    let _ = app.emit("vesktop-changed", &vs);
    Ok(msg)
}

#[tauri::command]
async fn list_media_apps(state: State<'_, AppState>) -> Result<Vec<MediaApp>, String> {
    Ok(library::list_media_apps(&cfg_snapshot(&state).await))
}

#[tauri::command]
async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    gamescope: Option<bool>,
    pepomote_override: Option<String>,
) -> Result<ActiveSession, String> {
    let cfg = cfg_snapshot(&state).await;
    let game = library::scan_all(&cfg)
        .into_iter()
        .find(|g| g.id == id)
        .ok_or_else(|| format!("Juego no encontrado: {id}"))?;

    // Blindaje: nunca lanzar un segundo juego encima de otro ya abierto.
    if let Some(live) = modes::detect_live_game_session().await {
        return Err(format!(
            "Ya hay un juego abierto: {} (ciérralo desde el Menú rápido primero)",
            live.title
        ));
    }
    eprintln!("[launch] launch_game id={} title={}", game.id, game.title);

    let is_dolphin = game.source == crate::types::GameSource::Dolphin;
    let pm_bin = cfg.paths.pepomote_bin.clone();
    if is_dolphin {
        let prefs = pepomote::load_game_prefs();
        let effective = pepomote_override
            .as_deref()
            .or_else(|| prefs.get(&game.id).map(String::as_str))
            .unwrap_or("auto");
        let pm_status = pepomote::get_status(&pm_bin).await;
        let use_pepomote = match effective {
            "physical" => false,
            "always" | "use" => true,
            _ => !pm_status.players.is_empty(),
        };
        let (_, _, dolphin_cfg_dir) = system_extras::resolve_dolphin_install(&cfg);
        if use_pepomote {
            pepomote::ensure_running(&pm_bin).await?;
            if game.platform.as_deref() == Some("gc") {
                pepomote::set_mode(&pm_bin, "gamepad").await?;
                pepomote::configure_gcpad_for_pepomote(&dolphin_cfg_dir)?;
            } else {
                pepomote::set_mode(&pm_bin, "dolphin").await?;
                pepomote::prepare_dolphin(&pm_bin).await?;
            }
        } else {
            let _ = pepomote::restore_dolphin().await;
            let _ = pepomote::restore_gcpad(&dolphin_cfg_dir);
        }
    }

    let existing_ids = modes::list_window_ids().await;
    let existing_ids_exit = existing_ids.clone();
    let is_steam = game.source == crate::types::GameSource::Steam;
    let is_epic_direct = launcher::is_epic_direct_game(&game);
    let game_id = game.id.clone();
    let steam_app_id = game.app_id.clone().unwrap_or_default();
    let my_gen = state.launch_gen.fetch_add(1, Ordering::SeqCst) + 1;
    state.overlay_active.store(false, Ordering::SeqCst);
    state.gamepad_muted.store(true, Ordering::SeqCst);
    let muted_exit = Arc::clone(&state.gamepad_muted);
    let overlay_exit = Arc::clone(&state.overlay_active);
    let gen_exit = Arc::clone(&state.launch_gen);
    let app_exit = app.clone();
    let pm_bin_exit = pm_bin.clone();
    let session = match state
        .sessions
        .launch_game(&game, &cfg, gamescope, move || {
            if is_steam {
                // El launcher CLI `steam -silent -applaunch` puede salir al instante
                // cuando Steam ya corre: vigilamos la ventana real del juego.
                tauri::async_runtime::spawn(async move {
                    modes::wait_steam_game_exit(steam_app_id, overlay_exit).await;
                    muted_exit.store(false, Ordering::SeqCst);
                    let _ = app_exit.emit("session-changed", Option::<ActiveSession>::None);
                    let _ = modes::focus_console().await;
                });
            } else {
                muted_exit.store(false, Ordering::SeqCst);
                let _ = app_exit.emit("session-changed", Option::<ActiveSession>::None);
                tauri::async_runtime::spawn(async move {
                    if is_dolphin && pepomote::get_status(&pm_bin_exit).await.running {
                        if let Ok(st) = pepomote::set_mode(&pm_bin_exit, "gamepad").await {
                            let _ = app_exit.emit("pepomote-changed", &st);
                        }
                    }
                    let _ = modes::focus_console().await;
                });
            }
        })
        .await
    {
        Ok(s) => s,
        Err(e) => {
            state.gamepad_muted.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };

    if is_epic_direct {
        let muted_epic = Arc::clone(&state.gamepad_muted);
        let overlay_epic = Arc::clone(&state.overlay_active);
        let app_epic = app.clone();
        tauri::async_runtime::spawn(async move {
            let should_clear = modes::wait_epic_game_exit(
                existing_ids_exit,
                overlay_epic,
                Arc::clone(&gen_exit),
                my_gen,
            )
            .await;
            if should_clear && gen_exit.load(Ordering::SeqCst) == my_gen {
                app_epic
                    .state::<AppState>()
                    .sessions
                    .clear_active_if_id(&game_id);
                muted_epic.store(false, Ordering::SeqCst);
                let _ = app_epic.emit("session-changed", Option::<ActiveSession>::None);
                let _ = modes::focus_console().await;
            }
        });
    }

    let app_status = app.clone();
    tauri::async_runtime::spawn(modes::fullscreen_new_window(
        existing_ids,
        Arc::clone(&state.overlay_active),
        Arc::clone(&state.launch_gen),
        my_gen,
        is_epic_direct,
        move |phase, app_id| {
            let _ = app_status.emit("launch-status", LaunchStatusPayload { phase, app_id });
        },
    ));
    if let Err(e) = library::record_game_played(&game.id) {
        eprintln!(
            "[library] no se pudo guardar juego reciente {}: {e}",
            game.id
        );
    }
    let _ = app.emit("session-changed", Some(&session));
    Ok(session)
}

#[tauri::command]
async fn launch_media(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<ActiveSession, String> {
    let cfg = cfg_snapshot(&state).await;
    let media = library::list_media_apps(&cfg)
        .into_iter()
        .find(|m| m.id == id)
        .ok_or_else(|| format!("App media no encontrada: {id}"))?;

    let existing_ids = modes::list_window_ids().await;
    let my_gen = state.launch_gen.fetch_add(1, Ordering::SeqCst) + 1;
    state.overlay_active.store(false, Ordering::SeqCst);
    state.gamepad_muted.store(true, Ordering::SeqCst);
    let muted_exit = Arc::clone(&state.gamepad_muted);
    let app_exit = app.clone();
    let session = match state
        .sessions
        .launch_media(&media, Arc::clone(&state.cursor), move || {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(350)).await;
                if modes::detect_live_game_session().await.is_some() {
                    muted_exit.store(true, Ordering::SeqCst);
                } else {
                    muted_exit.store(false, Ordering::SeqCst);
                    let _ = app_exit.emit("session-changed", Option::<ActiveSession>::None);
                    let _ = modes::focus_console().await;
                }
            });
        })
        .await
    {
        Ok(s) => s,
        Err(e) => {
            state.gamepad_muted.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };

    let app_status = app.clone();
    tauri::async_runtime::spawn(modes::fullscreen_new_window(
        existing_ids,
        Arc::clone(&state.overlay_active),
        Arc::clone(&state.launch_gen),
        my_gen,
        false,
        move |phase, app_id| {
            let _ = app_status.emit("launch-status", LaunchStatusPayload { phase, app_id });
        },
    ));
    let _ = app.emit("session-changed", Some(&session));
    Ok(session)
}

#[tauri::command]
async fn launch_pepomote(state: State<'_, AppState>) -> Result<PepoMoteStatus, String> {
    let bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    pepomote::ensure_running(&bin).await?;
    Ok(pepomote::get_status(&bin).await)
}

#[tauri::command]
async fn pepomote_status(state: State<'_, AppState>) -> Result<PepoMoteStatus, String> {
    let bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    Ok(pepomote::get_status(&bin).await)
}

#[tauri::command]
async fn pepomote_start(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PepoMoteStatus, String> {
    let bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    pepomote::ensure_running(&bin).await?;
    let st = pepomote::get_status(&bin).await;
    let _ = app.emit("pepomote-changed", &st);
    Ok(st)
}

#[tauri::command]
async fn pepomote_stop(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    pepomote::stop_sidecar().await?;
    let bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    let st = pepomote::get_status(&bin).await;
    let _ = app.emit("pepomote-changed", &st);
    Ok(())
}

#[tauri::command]
async fn pepomote_set_mode(
    app: AppHandle,
    state: State<'_, AppState>,
    mode: String,
) -> Result<PepoMoteStatus, String> {
    let bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    let st = pepomote::set_mode(&bin, &mode).await?;
    let _ = app.emit("pepomote-changed", &st);
    Ok(st)
}

#[tauri::command]
fn pepomote_get_game_prefs() -> Result<HashMap<String, String>, String> {
    Ok(pepomote::load_game_prefs())
}

#[tauri::command]
fn pepomote_set_game_pref(
    game_id: String,
    pref: String,
) -> Result<HashMap<String, String>, String> {
    pepomote::set_game_pref(&game_id, &pref)
}

#[tauri::command]
async fn dolphin_easy_status(state: State<'_, AppState>) -> Result<DolphinEasyStatus, String> {
    let cfg = cfg_snapshot(&state).await;
    Ok(system_extras::dolphin_easy_status(&cfg))
}

#[tauri::command]
async fn dolphin_easy_install(state: State<'_, AppState>) -> Result<DolphinEasyStatus, String> {
    let cfg = cfg_snapshot(&state).await;
    system_extras::dolphin_easy_install(&cfg).await
}

#[tauri::command]
async fn dolphin_add_rom_dir(
    state: State<'_, AppState>,
    dir_path: String,
) -> Result<DolphinEasyStatus, String> {
    let cfg = cfg_snapshot(&state).await;
    system_extras::dolphin_add_rom_dir(&cfg, &dir_path).await
}

#[tauri::command]
async fn artwork_status(state: State<'_, AppState>) -> Result<ArtworkStatus, String> {
    Ok(artwork::get_status(&cfg_snapshot(&state).await))
}

#[tauri::command]
async fn artwork_set_sgdb_key(
    state: State<'_, AppState>,
    api_key: String,
) -> Result<ArtworkStatus, String> {
    let trimmed = api_key.trim();
    if trimmed.len() > 256 || trimmed.chars().any(|c| c.is_control()) {
        return Err("Clave de SteamGridDB inválida".to_string());
    }
    let mut next = cfg_snapshot(&state).await;
    next.steamgriddb_api_key = trimmed.to_string();
    config::save_config(&next)?;
    {
        let mut guard = state.cfg.write().await;
        *guard = next.clone();
    }
    if !trimmed.is_empty() {
        artwork::clear_all_misses();
    }
    Ok(artwork::get_status(&next))
}

#[tauri::command]
async fn artwork_fetch_missing(
    app: AppHandle,
    state: State<'_, AppState>,
    force: bool,
    retry_misses: Option<bool>,
) -> Result<usize, String> {
    let cfg = cfg_snapshot(&state).await;
    let api_key = config::effective_steamgriddb_key(&cfg);
    let games = tokio::task::spawn_blocking(move || library::scan_all(&cfg))
        .await
        .map_err(|e| e.to_string())?;
    if force || retry_misses.unwrap_or(false) {
        artwork::clear_all_misses();
    }
    let count = artwork::fetch_missing(games, api_key, force, move |upd| {
        let _ = app.emit("artwork-updated", &upd);
    })
    .await;
    Ok(count)
}

#[tauri::command]
async fn artwork_fetch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    force: bool,
) -> Result<Option<ArtworkUpdate>, String> {
    let cfg = cfg_snapshot(&state).await;
    let api_key = config::effective_steamgriddb_key(&cfg);
    let target_id = id.clone();
    let game = tokio::task::spawn_blocking(move || {
        library::scan_all(&cfg)
            .into_iter()
            .find(|g| g.id == target_id)
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(game) = game else {
        return Ok(None);
    };
    let result = artwork::fetch_for_game(&game, &api_key, force).await;
    if let Some(ref upd) = result {
        let _ = app.emit("artwork-updated", upd);
    }
    Ok(result)
}

#[tauri::command]
async fn close_active_session(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state.launch_gen.fetch_add(1, Ordering::SeqCst);
    state.overlay_active.store(false, Ordering::SeqCst);
    state.gamepad_muted.store(false, Ordering::SeqCst);
    let _ = modes::close_game_window().await;
    state
        .sessions
        .close_active(Arc::clone(&state.cursor))
        .await?;
    let pm_bin = cfg_snapshot(&state).await.paths.pepomote_bin;
    if pepomote::get_status(&pm_bin).await.running {
        if let Ok(st) = pepomote::set_mode(&pm_bin, "gamepad").await {
            let _ = app.emit("pepomote-changed", &st);
        }
    }
    let _ = app.emit("session-changed", Option::<ActiveSession>::None);
    let _ = app.emit(
        "launch-status",
        LaunchStatusPayload {
            phase: "closed",
            app_id: "",
        },
    );
    let _ = modes::focus_console().await;
    Ok(())
}

#[tauri::command]
async fn set_overlay_open(
    app: AppHandle,
    state: State<'_, AppState>,
    open: bool,
) -> Result<(), String> {
    state.overlay_active.store(open, Ordering::SeqCst);
    let active = match state.sessions.current().await {
        Some(s) => Some(s),
        None => modes::detect_live_game_session().await,
    };
    if open {
        state.gamepad_muted.store(false, Ordering::SeqCst);
        if active.is_some() && !state.qam.is_open() {
            state.qam.pause_game_input();
        }
        let _ = app.emit("session-changed", &active);
    } else {
        if !state.qam.is_open() {
            state.qam.resume_game_input();
        }
        if active.is_some() {
            state.gamepad_muted.store(true, Ordering::SeqCst);
        }
    }
    Ok(())
}

#[tauri::command]
async fn focus_console() -> Result<(), String> {
    modes::focus_console().await
}

#[tauri::command]
async fn focus_game() -> Result<(), String> {
    modes::focus_game_window().await
}

#[tauri::command]
async fn spotifast_status(state: State<'_, AppState>) -> Result<NowPlaying, String> {
    let cfg = cfg_snapshot(&state).await;
    Ok(spotifast::get_status_with_config(&cfg.paths.spotifast_bin, &cfg.music).await)
}

#[tauri::command]
async fn spotifast_cmd(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
    value: Option<String>,
) -> Result<NowPlaying, String> {
    let cfg = cfg_snapshot(&state).await;
    let np = spotifast::run_command_with_config(
        &cfg.paths.spotifast_bin,
        &cfg.music,
        &action,
        value.as_deref(),
    )
    .await?;
    let _ = app.emit("spotifast-changed", &np);
    Ok(np)
}

#[tauri::command]
async fn spotifast_play_search(
    app: AppHandle,
    state: State<'_, AppState>,
    query: String,
    kind: Option<String>,
) -> Result<NowPlaying, String> {
    let bin = cfg_snapshot(&state).await.paths.spotifast_bin;
    let np = spotifast::play_search(&bin, &query, kind.as_deref()).await?;
    let _ = app.emit("spotifast-changed", &np);
    Ok(np)
}

#[tauri::command]
async fn spotifast_search(
    query: String,
    limit: Option<usize>,
) -> Result<Vec<spotifast::TrackCandidate>, String> {
    Ok(spotifast::search_tracks(&query, limit.unwrap_or(8)).await)
}

#[tauri::command]
async fn spotifast_play_uri(
    app: AppHandle,
    state: State<'_, AppState>,
    uri: String,
) -> Result<NowPlaying, String> {
    let bin = cfg_snapshot(&state).await.paths.spotifast_bin;
    let np = spotifast::play_uri(&bin, &uri).await?;
    let _ = app.emit("spotifast-changed", &np);
    Ok(np)
}

#[tauri::command]
async fn spotifast_devices(state: State<'_, AppState>) -> Result<String, String> {
    let bin = cfg_snapshot(&state).await.paths.spotifast_bin;
    spotifast::devices(&bin).await
}

#[tauri::command]
async fn identify_controller(state: State<'_, AppState>, player_id: usize) -> Result<(), String> {
    state.gamepad_handle.identify(player_id)
}

#[tauri::command]
async fn bt_get_state() -> bluetooth::BluetoothState {
    bluetooth::get_state().await
}

#[tauri::command]
async fn bt_set_powered(on: bool) -> Result<bluetooth::BluetoothState, String> {
    bluetooth::set_powered(on).await
}

#[tauri::command]
async fn bt_set_discovery(on: bool) -> Result<bluetooth::BluetoothState, String> {
    bluetooth::set_discovery(on).await
}

#[tauri::command]
async fn bt_connect(address: String) -> Result<bluetooth::BluetoothState, String> {
    bluetooth::connect_device(address).await
}

#[tauri::command]
async fn bt_disconnect(address: String) -> Result<bluetooth::BluetoothState, String> {
    bluetooth::disconnect_device(address).await
}

#[tauri::command]
async fn bt_remove(address: String) -> Result<bluetooth::BluetoothState, String> {
    bluetooth::remove_device(address).await
}

#[tauri::command]
async fn wifi_get_state() -> network::NetworkState {
    network::get_wifi_state(false).await
}

#[tauri::command]
async fn wifi_set_enabled(on: bool) -> Result<network::NetworkState, String> {
    network::set_wifi_enabled(on).await
}

#[tauri::command]
async fn wifi_scan() -> network::NetworkState {
    network::get_wifi_state(true).await
}

#[tauri::command]
async fn wifi_connect(
    ssid: String,
    password: Option<String>,
) -> Result<network::NetworkState, String> {
    network::wifi_connect(ssid, password).await
}

#[tauri::command]
async fn wifi_disconnect() -> Result<network::NetworkState, String> {
    network::wifi_disconnect().await
}

#[tauri::command]
async fn wifi_forget(ssid: String) -> Result<network::NetworkState, String> {
    network::wifi_forget(ssid).await
}

#[tauri::command]
async fn system_indicators() -> network::SystemIndicators {
    network::read_system_indicators()
}

#[tauri::command]
async fn set_brightness(pct: u8) -> Result<u8, String> {
    network::set_brightness(pct)
}

#[tauri::command]
async fn set_cursor_mode(state: State<'_, AppState>, enabled: bool) -> Result<bool, String> {
    state.cursor.set_enabled(enabled);
    Ok(state.cursor.is_enabled())
}

#[tauri::command]
async fn detect_environment(
    state: State<'_, AppState>,
) -> Result<system_extras::EnvironmentReport, String> {
    let cfg = cfg_snapshot(&state).await;
    Ok(system_extras::detect_environment(&cfg).await)
}

#[tauri::command]
async fn save_wizard_config(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: system_extras::WizardConfigPatch,
) -> Result<system_extras::EnvironmentReport, String> {
    let current = cfg_snapshot(&state).await;
    let has_profile = patch.default_profile.is_some();
    let next = system_extras::apply_wizard_patch(&current, patch)?;
    config::save_config(&next)?;
    {
        let mut guard = state.cfg.write().await;
        *guard = next.clone();
    }
    if has_profile {
        *state.profile.lock().await = next.default_profile;
        let _ = app.emit(
            "mode-changed",
            ModeChangedPayload {
                mode: *state.mode.lock().await,
                profile: next.default_profile,
            },
        );
    }
    Ok(system_extras::detect_environment(&next).await)
}

#[tauri::command]
async fn sunshine_status() -> Result<system_extras::SunshineStatus, String> {
    Ok(system_extras::sunshine_status().await)
}

#[tauri::command]
async fn sunshine_toggle(enable: bool) -> Result<system_extras::SunshineStatus, String> {
    system_extras::sunshine_toggle(enable).await
}

#[tauri::command]
async fn tailscale_status() -> Result<system_extras::TailscaleStatus, String> {
    Ok(system_extras::tailscale_status().await)
}

#[tauri::command]
async fn copy_text(text: String) -> Result<(), String> {
    sanerec::copy_text_to_clipboard(&text).await
}

#[tauri::command]
async fn scan_addable_apps(
    state: State<'_, AppState>,
) -> Result<Vec<system_extras::AppCandidate>, String> {
    let cfg = cfg_snapshot(&state).await;
    Ok(system_extras::scan_addable_apps(&cfg))
}

#[tauri::command]
async fn add_custom_game(
    state: State<'_, AppState>,
    game: crate::types::CustomGameConfig,
) -> Result<AppConfig, String> {
    let current = cfg_snapshot(&state).await;
    let next = system_extras::validate_and_add_custom_game(&current, game)?;
    config::save_config(&next)?;
    {
        let mut guard = state.cfg.write().await;
        *guard = next.clone();
    }
    Ok(next)
}

#[tauri::command]
async fn remove_custom_game(state: State<'_, AppState>, id: String) -> Result<AppConfig, String> {
    let current = cfg_snapshot(&state).await;
    let next = system_extras::remove_custom_game(&current, &id)?;
    config::save_config(&next)?;
    {
        let mut guard = state.cfg.write().await;
        *guard = next.clone();
    }
    Ok(next)
}

#[tauri::command]
async fn app_update_status() -> Result<app_updater::AppUpdateStatus, String> {
    Ok(app_updater::read_cached_status())
}

#[tauri::command]
async fn app_update_check(
    app: AppHandle,
    force: Option<bool>,
) -> Result<app_updater::AppUpdateStatus, String> {
    let status = app_updater::check_app_update(force.unwrap_or(false)).await;
    let _ = app.emit("app-update-changed", &status);
    Ok(status)
}

#[tauri::command]
async fn app_update_install(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let emit_app = app.clone();
    let (new_version, exe_path) = app_updater::install_app_update(move |ev| {
        let _ = emit_app.emit("app-update-progress", &ev);
    })
    .await?;

    state.cursor.set_enabled(false);
    state.qam.stop();
    state.inhibit.lock().await.stop();
    let _ = std::fs::remove_file(instance_sock_path());

    let exe_str = exe_path.to_string_lossy().into_owned();
    let spawned = std::process::Command::new("setsid")
        .args([
            "-f",
            "/bin/sh",
            "-c",
            "sleep 0.6; exec \"$1\"",
            "_",
            &exe_str,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    if spawned.is_err() {
        let _ = std::process::Command::new("/bin/sh")
            .args(["-c", "sleep 0.6; exec \"$1\"", "_", &exe_str])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }

    let app_exit = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        app_exit.exit(0);
    });
    Ok(new_version)
}

#[tauri::command]
async fn power_action(
    app: AppHandle,
    state: State<'_, AppState>,
    action: String,
) -> Result<(), String> {
    state.cursor.set_enabled(false);
    state.qam.stop();
    state.inhibit.lock().await.stop();
    if action == "quit" {
        app.exit(0);
        return Ok(());
    }
    modes::power_action(&action).await
}

fn instance_sock_path() -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    dir.join("sane-console.sock")
}

/// Garantiza una única instancia de sane-console. Si ya hay una viva, le pide foco y retorna None.
fn acquire_single_instance() -> Option<UnixListener> {
    let path = instance_sock_path();
    if let Ok(mut stream) = UnixStream::connect(&path) {
        let _ = stream.write_all(b"FOCUS\n");
        eprintln!("sane-console: ya hay una instancia activa; enfocando ventana existente.");
        return None;
    }
    let _ = std::fs::remove_file(&path);
    match UnixListener::bind(&path) {
        Ok(listener) => Some(listener),
        Err(err) => {
            eprintln!("sane-console: aviso al crear socket de instancia única: {err}");
            None
        }
    }
}

fn main() {
    overlay::close_inherited_evdev_fds();
    let Some(instance_listener) = acquire_single_instance() else {
        return;
    };

    let cfg = config::load_config();
    let default_mode = cfg.default_mode;
    let default_profile = cfg.default_profile;

    let cursor = Arc::new(CursorController::new());
    cursor.spawn_loop();
    let gamepad_muted = Arc::new(AtomicBool::new(false));
    let muted_cb = Arc::clone(&gamepad_muted);
    let overlay_active = Arc::new(AtomicBool::new(false));
    let overlay_cb = Arc::clone(&overlay_active);
    let launch_gen = Arc::new(AtomicU64::new(0));
    let qam = QamOverlay::new();
    let qam_start = qam.clone();
    let qam_cb = qam.clone();
    let qam_open_gp = qam.open_flag();
    let muted_gp = Arc::clone(&gamepad_muted);

    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            let focus_handle = handle.clone();
            std::thread::spawn(move || {
                for mut stream in instance_listener.incoming().flatten() {
                    let mut buf = [0u8; 32];
                    let _ = stream.read(&mut buf);
                    let fh = focus_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        let _ = modes::focus_console().await;
                        if let Some(w) = fh.get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.set_focus();
                        }
                    });
                }
            });
            let action_handle = handle.clone();
            let input_handle = handle.clone();
            let ctrl_handle = handle.clone();
            let qam_action_handle = handle.clone();

            qam_start.start(move |action| {
                let ah = qam_action_handle.clone();
                tauri::async_runtime::spawn(async move {
                    handle_qam_action(ah, action).await;
                });
            });

            let gamepad_handle = GamepadService::start(
                Arc::clone(&cursor),
                muted_gp,
                qam_open_gp,
                move |player, action, layout| {
                    // Si el panel flotante layer-shell está abierto, redirige todo el mando a él.
                    if qam_cb.is_open() {
                        let q = qam_cb.clone();
                        if action == "overlay" {
                            let ov = Arc::clone(&overlay_cb);
                            tauri::async_runtime::spawn(async move {
                                q.close_panel().await;
                                ov.store(false, Ordering::SeqCst);
                            });
                        } else if matches!(
                            action,
                            "up" | "down" | "left" | "right" | "confirm" | "back" | "lb" | "rb"
                        ) {
                            let act = action.to_string();
                            tauri::async_runtime::spawn(async move {
                                q.nav(&act).await;
                            });
                        }
                        return;
                    }

                    // Select+L1 (Share+LB): captura instantánea estilo Nintendo Switch,
                    // funciona incluso con un juego activo (gamepad_muted == true).
                    if action == "capture_clip" {
                        let ah = action_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            run_capture_clip_flow(ah).await;
                        });
                        return;
                    }

                    // Select+Start / PS: con juego vivo abre el panel flotante sobre el juego
                    // sin cambiar de ventana ni ocultar el juego.
                    if action == "overlay" {
                        let ah = action_handle.clone();
                        let q = qam_cb.clone();
                        let ov = Arc::clone(&overlay_cb);
                        let mu = Arc::clone(&muted_cb);
                        let layout_owned = layout.to_string();
                        // Bloquear inmediatamente botones normales hasta saber si abrió el QAM flotante.
                        mu.store(true, Ordering::SeqCst);
                        tauri::async_runtime::spawn(async move {
                            let tracking = modes::supports_window_tracking();
                            let live = if tracking {
                                modes::detect_live_game_session().await
                            } else {
                                ah.state::<AppState>().sessions.current().await
                            };
                            if let Some(live) = live {
                                let state = ah.state::<AppState>();
                                if q.is_available() {
                                    let json =
                                        build_qam_json(&state, Some(live.title.clone())).await;
                                    if q.open_panel(&json).await {
                                        ov.store(true, Ordering::SeqCst);
                                        mu.store(true, Ordering::SeqCst);
                                        let _ = ah.emit("session-changed", Some(live));
                                        return;
                                    }
                                }
                                // Fallback al overlay integrado si quickshell no está disponible.
                                let _ = ah.emit("session-changed", Some(live));
                            } else if tracking
                                && mu.load(Ordering::SeqCst)
                                && ah.state::<AppState>().sessions.current().await.is_some()
                            {
                                // Ventana splash temporal cerrada entre id=48 -> id=49: no desmutear juego vivo.
                                return;
                            }
                            ov.store(true, Ordering::SeqCst);
                            mu.store(false, Ordering::SeqCst);
                            let _ = modes::focus_console().await;
                            let _ = ah.emit(
                                "gamepad-action",
                                GamepadActionPayload {
                                    player,
                                    action: "overlay",
                                    layout: &layout_owned,
                                },
                            );
                        });
                        return;
                    } else if muted_cb.load(Ordering::SeqCst) {
                        // Mientras hay juego activo, nunca mandar botones al WebView detrás.
                        return;
                    }
                    let _ = action_handle.emit(
                        "gamepad-action",
                        GamepadActionPayload {
                            player,
                            action,
                            layout,
                        },
                    );
                },
                move |_mode, layout| {
                    let _ = input_handle.emit(
                        "input-device",
                        InputDevicePayload {
                            mode: "gamepad",
                            layout,
                        },
                    );
                },
                move |list| {
                    let _ = ctrl_handle.emit("controllers-changed", list);
                },
            );

            let controllers = gamepad_handle.controllers.clone();
            app.manage(AppState {
                cfg: RwLock::new(cfg),
                mode: Mutex::new(default_mode),
                profile: Mutex::new(default_profile),
                inhibit: Mutex::new(InhibitGuard::new()),
                sessions: SessionManager::new(),
                cursor,
                controllers,
                gamepad_handle,
                gamepad_muted,
                overlay_active,
                launch_gen,
                qam,
            });

            // Arranca música y sane-rec en segundo plano/tray (búfer OFF), sincroniza Vesktop
            // y suspende todo polling/emisión al WebView cuando un juego está en foco.
            let sf_handle = handle.clone();
            let upd_check_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(5)).await;
                let st = app_updater::check_app_update(false).await;
                let _ = upd_check_handle.emit("app-update-changed", &st);
            });
            tauri::async_runtime::spawn(async move {
                vesktop::sync_bridge_if_active();
                bluetooth::ensure_agent().await;
                let init_cfg = cfg_snapshot(&sf_handle.state::<AppState>()).await;
                spotifast::ensure_background_with_config(
                    &init_cfg.paths.spotifast_bin,
                    &init_cfg.music,
                )
                .await;
                sanerec::ensure_background(&init_cfg.paths.sanerec_bin).await;
                let mut last_live_id: Option<String> = None;
                let mut last_np_json = String::new();
                let mut last_rec_json = String::new();
                let mut last_vs_json = String::new();
                let mut last_qam_json = String::new();
                let mut last_upd_json = String::new();
                let mut was_suspended = false;
                let mut upd_ticks: u32 = 0;
                loop {
                    let win_focused = sf_handle
                        .get_webview_window("main")
                        .and_then(|w| w.is_focused().ok())
                        .unwrap_or(true);
                    let (live, console_focused) =
                        modes::query_window_state_with_focus(win_focused).await;
                    let state = sf_handle.state::<AppState>();
                    let loop_cfg = cfg_snapshot(&state).await;
                    let qam_open = state.qam.is_open();
                    let overlay_open = state.overlay_active.load(Ordering::SeqCst);

                    let live_id = live.as_ref().map(|s| s.id.clone());
                    if live.is_some() {
                        // Solo auto-mutear si no está usando el overlay integrado (fallback sin QAM flotante).
                        if qam_open || !overlay_open {
                            state.gamepad_muted.store(true, Ordering::SeqCst);
                        }
                    } else if !overlay_open && !qam_open && state.sessions.current().await.is_none()
                    {
                        state.gamepad_muted.store(false, Ordering::SeqCst);
                    }
                    if live_id != last_live_id {
                        last_live_id = live_id;
                        if live.is_some() || state.sessions.current().await.is_none() {
                            let _ = sf_handle.emit("session-changed", &live);
                        }
                    }

                    if !console_focused && !qam_open && !overlay_open {
                        if !was_suspended {
                            was_suspended = true;
                            let _ = sf_handle.emit("console-suspended", true);
                        }
                        tokio::time::sleep(Duration::from_millis(2500)).await;
                        continue;
                    }

                    if qam_open {
                        if !console_focused && !was_suspended {
                            was_suspended = true;
                            let _ = sf_handle.emit("console-suspended", true);
                        }
                        let qam_json =
                            build_qam_json(&state, live.as_ref().map(|s| s.title.clone())).await;
                        if qam_json != last_qam_json {
                            last_qam_json = qam_json.clone();
                            state.qam.set_state(&qam_json).await;
                        }
                        tokio::time::sleep(Duration::from_millis(1000)).await;
                        continue;
                    }

                    if was_suspended {
                        was_suspended = false;
                        last_np_json.clear();
                        last_rec_json.clear();
                        last_vs_json.clear();
                        let _ = sf_handle.emit("console-suspended", false);
                    }

                    let (np, rec, vs) = tokio::join!(
                        spotifast::get_status_mpris_with_config(&loop_cfg.music),
                        sanerec::get_status(&loop_cfg.paths.sanerec_bin),
                        vesktop::get_state(),
                    );
                    if let Ok(np_json) = serde_json::to_string(&np) {
                        if np_json != last_np_json {
                            last_np_json = np_json;
                            let _ = sf_handle.emit("spotifast-changed", &np);
                        }
                    }
                    if let Ok(rec_json) = serde_json::to_string(&rec) {
                        if rec_json != last_rec_json {
                            last_rec_json = rec_json;
                            let _ = sf_handle.emit("sanerec-changed", &rec);
                        }
                    }
                    if let Ok(vs_json) = serde_json::to_string(&vs) {
                        if vs_json != last_vs_json {
                            last_vs_json = vs_json;
                            let _ = sf_handle.emit("vesktop-changed", &vs);
                        }
                    }

                    if upd_ticks % 12 == 0 {
                        let upd = updates::read_updates_status();
                        if let Ok(upd_json) = serde_json::to_string(&upd) {
                            if upd_json != last_upd_json {
                                last_upd_json = upd_json;
                                let _ = sf_handle.emit("updates-changed", &upd);
                            }
                        }
                    }
                    upd_ticks = upd_ticks.wrapping_add(1);

                    tokio::time::sleep(Duration::from_millis(1200)).await;
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_config,
            get_niri_outputs,
            switch_mode,
            set_gaming_profile,
            list_games,
            toggle_favorite_game,
            list_steam_downloads,
            open_steam_downloads,
            trigger_steam_install,
            trigger_steam_uninstall,
            trigger_steam_validate,
            list_epic_catalog,
            search_steam_catalog,
            sfx_set_muted,
            list_proton_tools,
            get_app_proton,
            set_app_proton,
            get_app_gamescope,
            set_app_gamescope,
            sanerec_status,
            sanerec_save_clip,
            sanerec_toggle_record,
            sanerec_toggle_replay,
            sanerec_set_duration,
            sanerec_set_max_memory,
            sanerec_set_capture_desktop,
            sanerec_set_capture_mic,
            audio_status,
            audio_change_volume,
            audio_toggle_mute,
            audio_cycle_sink,
            sanerec_list_clips,
            sanerec_delete_clip,
            sanerec_copy_clip,
            sanerec_open_app,
            sanerec_clip_stream_url,
            sanerec_open_external,
            updates_status,
            updates_check_now,
            updates_launch_terminal,
            updates_needs_sudo,
            updates_run_native,
            app_update_status,
            app_update_check,
            app_update_install,
            vesktop_status,
            vesktop_action,
            vesktop_prepare_bridge,
            vesktop_activate_bridge,
            vesktop_deactivate_bridge,
            vesktop_share_clip,
            vesktop_restart,
            list_media_apps,
            launch_game,
            launch_media,
            launch_pepomote,
            pepomote_status,
            pepomote_start,
            pepomote_stop,
            pepomote_set_mode,
            pepomote_get_game_prefs,
            pepomote_set_game_pref,
            dolphin_easy_status,
            dolphin_easy_install,
            dolphin_add_rom_dir,
            artwork_status,
            artwork_set_sgdb_key,
            artwork_fetch_missing,
            artwork_fetch_game,
            close_active_session,
            set_overlay_open,
            focus_console,
            focus_game,
            spotifast_status,
            spotifast_cmd,
            spotifast_play_search,
            spotifast_search,
            spotifast_play_uri,
            spotifast_devices,
            set_cursor_mode,
            power_action,
            identify_controller,
            bt_get_state,
            bt_set_powered,
            bt_set_discovery,
            bt_connect,
            bt_disconnect,
            bt_remove,
            wifi_get_state,
            wifi_set_enabled,
            wifi_scan,
            wifi_connect,
            wifi_disconnect,
            wifi_forget,
            system_indicators,
            set_brightness,
            detect_environment,
            save_wizard_config,
            sunshine_status,
            sunshine_toggle,
            tailscale_status,
            copy_text,
            scan_addable_apps,
            add_custom_game,
            remove_custom_game,
        ])
        .build(tauri::generate_context!())
        .expect("error building sane-console")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app_handle.state::<AppState>();
                state.cursor.set_enabled(false);
                state.qam.stop();
                state.inhibit.blocking_lock().stop();
                let _ = std::fs::remove_file(instance_sock_path());
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brightness_step_clamps_between_5_and_100() {
        assert_eq!(clamp_brightness_step(50, 10), 60);
        assert_eq!(clamp_brightness_step(50, -10), 40);
        assert_eq!(clamp_brightness_step(95, 10), 100);
        assert_eq!(clamp_brightness_step(10, -10), 5);
        assert_eq!(clamp_brightness_step(0, 0), 5);
    }

    #[test]
    fn identify_action_parses_only_player_0_to_3() {
        assert_eq!(parse_identify_action("identify-p0"), Some(0));
        assert_eq!(parse_identify_action("identify-p1"), Some(1));
        assert_eq!(parse_identify_action("identify-p2"), Some(2));
        assert_eq!(parse_identify_action("identify-p3"), Some(3));
        assert_eq!(parse_identify_action("identify-p4"), None);
        assert_eq!(parse_identify_action("identify-p-1"), None);
        assert_eq!(parse_identify_action("identify-p+1"), None);
        assert_eq!(parse_identify_action("identify-p 1"), None);
        assert_eq!(parse_identify_action("identify-p01"), None);
        assert_eq!(parse_identify_action("other"), None);
    }
}
