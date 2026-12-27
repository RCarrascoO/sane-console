use crate::cursor::CursorController;
use crate::library::expand_tilde;
use crate::types::*;
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::{Child, Command};

const SCOPE_UNIT: &str = "sane-mode-game";
const SCOPE_UNIT_FULL: &str = "sane-mode-game.scope";
const EXIT_POLL_INTERVAL: Duration = Duration::from_millis(150);
const KILL_TIMEOUT: Duration = Duration::from_secs(2);

pub fn is_epic_direct_game(game: &GameEntry) -> bool {
    game.source == GameSource::Epic && game.id != "epic:launcher" && !game.args.is_empty()
}

/// Gestiona la sesión activa (juego o app de medios) y su proceso hijo.
pub struct SessionManager {
    active: Arc<Mutex<Option<ActiveSession>>>,
    child: Arc<Mutex<Option<Child>>>,
    /// Se incrementa al reemplazar/cerrar una sesión para invalidar monitores viejos.
    generation: Arc<AtomicU64>,
    /// Serializa lanzamientos y cierres concurrentes.
    launch_lock: tokio::sync::Mutex<()>,
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            active: Arc::new(Mutex::new(None)),
            child: Arc::new(Mutex::new(None)),
            generation: Arc::new(AtomicU64::new(0)),
            launch_lock: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn current(&self) -> Option<ActiveSession> {
        self.active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn clear_active_if_id(&self, id: &str) {
        let mut slot = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.as_ref().map(|s| s.id.as_str()) == Some(id) {
            slot.take();
        }
    }

    /// Lanza un juego (con gamescope opcional) dentro de `systemd-run --user --scope`.
    pub async fn launch_game<F>(
        &self,
        game: &GameEntry,
        cfg: &AppConfig,
        force_gamescope: Option<bool>,
        on_exit: F,
    ) -> Result<ActiveSession, String>
    where
        F: FnOnce() + Send + 'static,
    {
        let _guard = self.launch_lock.lock().await;
        self.abort_current().await;

        if game.exec.trim().is_empty() {
            return Err("el juego no tiene ejecutable".to_string());
        }
        let use_gamescope = force_gamescope.unwrap_or(game.use_gamescope);
        let (exec, args) = game_command(game, cfg, use_gamescope);
        // No meter Steam ni Epic dentro de sane-mode-game.scope:
        // cerrarlo/reemplazarlo mataría el cliente entero con SIGKILL.
        let use_scope = !matches!(game.source, GameSource::Steam | GameSource::Epic);
        let mut child = spawn_process(&exec, &args, use_scope).await?;

        let session = ActiveSession {
            id: game.id.clone(),
            title: game.title.clone(),
            kind: "game".to_string(),
            pid: child.id(),
            cursor_active: false,
        };
        let generation = self.generation.load(Ordering::SeqCst);
        if is_epic_direct_game(game) {
            // EGLv2 queda en tray en frío o sale al instante en caliente; el cierre se vigila por ventana.
            tokio::spawn(async move {
                let _ = child.wait().await;
            });
            *self
                .active
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());
            return Ok(session);
        }

        *self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(child);
        *self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());

        self.spawn_exit_monitor(generation, on_exit);
        Ok(session)
    }

    /// Lanza una app de medios; si es web activa el cursor y lo desactiva al salir.
    pub async fn launch_media<F>(
        &self,
        app: &MediaApp,
        cursor: Arc<CursorController>,
        on_exit: F,
    ) -> Result<ActiveSession, String>
    where
        F: FnOnce() + Send + 'static,
    {
        let _guard = self.launch_lock.lock().await;
        self.abort_current().await;

        let exec = expand_tilde(&app.exec);
        if exec.trim().is_empty() {
            return Err("la app de medios no tiene ejecutable".to_string());
        }
        let is_web = app.kind == "web";
        cursor.set_enabled(is_web);

        let child = match spawn_silent(&exec, &app.args) {
            Ok(child) => child,
            Err(err) => {
                cursor.set_enabled(false);
                return Err(format!("no se pudo lanzar {}: {}", app.title, err));
            }
        };

        let session = ActiveSession {
            id: app.id.clone(),
            title: app.title.clone(),
            kind: if is_web { "web" } else { "media" }.to_string(),
            pid: child.id(),
            cursor_active: is_web,
        };
        let generation = self.generation.load(Ordering::SeqCst);
        *self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(child);
        *self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(session.clone());

        let cursor_on_exit = cursor.clone();
        self.spawn_exit_monitor(generation, move || {
            cursor_on_exit.set_enabled(false);
            on_exit();
        });
        Ok(session)
    }

    /// Lanza PepoMote en segundo plano, desacoplado de la sesión activa.
    pub async fn launch_pepomote(&self, bin: &str) -> Result<(), String> {
        let path = expand_tilde(bin);
        if path.trim().is_empty() || (!Path::new(&path).is_file() && !in_path(&path)) {
            return Err(format!("PepoMote no encontrado: {}", bin));
        }
        let mut child = spawn_silent(&path, &[])
            .map_err(|err| format!("no se pudo lanzar PepoMote: {}", err))?;
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        Ok(())
    }

    /// Cierra la sesión activa: desactiva cursor, mata el hijo y limpia el scope.
    pub async fn close_active(&self, cursor: Arc<CursorController>) -> Result<(), String> {
        let _guard = self.launch_lock.lock().await;
        cursor.set_enabled(false);
        let old_session = self.bump_and_take_active();
        let old_child = self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();

        if let Some(mut child) = old_child {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_TIMEOUT, child.wait()).await;
        }
        if old_session.map(|s| s.kind == "game").unwrap_or(false) {
            stop_scope().await;
        }
        Ok(())
    }

    /// Muestra la sesión actual y suelta su hijo (si queda alguno) sin tocar el cursor.
    async fn abort_current(&self) {
        let old_session = self.bump_and_take_active();
        let old_child = self
            .child
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take();

        if let Some(mut child) = old_child {
            let _ = child.start_kill();
            let _ = tokio::time::timeout(KILL_TIMEOUT, child.wait()).await;
        }
        if old_session.map(|s| s.kind == "game").unwrap_or(false) {
            stop_scope().await;
        }
    }

    /// Incrementa la generación y toma la sesión activa bajo el mismo lock.
    fn bump_and_take_active(&self) -> Option<ActiveSession> {
        let mut slot = self
            .active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.generation.fetch_add(1, Ordering::SeqCst);
        slot.take()
    }

    /// Vigila al hijo en un `tokio::spawn`; al terminar limpia la sesión y llama `on_exit`.
    fn spawn_exit_monitor<F>(&self, generation: u64, on_exit: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let active = self.active.clone();
        let child = self.child.clone();
        let generation_counter = self.generation.clone();

        tokio::spawn(async move {
            loop {
                tokio::time::sleep(EXIT_POLL_INTERVAL).await;
                if generation_counter.load(Ordering::SeqCst) != generation {
                    return;
                }

                let exited = {
                    let mut guard = child
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match guard.as_mut() {
                        Some(proc) => match proc.try_wait() {
                            Ok(Some(_status)) => {
                                guard.take();
                                true
                            }
                            Ok(None) => false,
                            Err(_) => {
                                guard.take();
                                true
                            }
                        },
                        // Cerrada o reemplazada por fuera: el monitor viejo ya no manda.
                        None => return,
                    }
                };
                if !exited {
                    continue;
                }

                // El lock se mantiene durante `on_exit` para que un lanzamiento o cierre
                // concurrente no se cruce con el aviso de fin de sesión.
                let mut slot = active
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                if generation_counter.load(Ordering::SeqCst) != generation {
                    return;
                }
                *slot = None;
                on_exit();
                return;
            }
        });
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

fn silent_command(program: &str, args: &[String]) -> Command {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd
}

fn is_appimage_path(program: &str) -> bool {
    program.to_ascii_lowercase().ends_with(".appimage")
}

fn has_libfuse2() -> bool {
    [
        "/usr/lib/libfuse.so.2",
        "/usr/lib64/libfuse.so.2",
        "/lib/x86_64-linux-gnu/libfuse.so.2",
        "/usr/lib/x86_64-linux-gnu/libfuse.so.2",
    ]
    .iter()
    .any(|p| Path::new(p).exists())
}

fn appimage_needs_extract_and_run(program: &str, fuse2_present: bool) -> bool {
    is_appimage_path(program) && !fuse2_present
}

fn extra_appimage_args(program: &str, args: &[String], extract_and_run: bool) -> Vec<String> {
    if !extract_and_run {
        return vec![];
    }
    let lower = program.to_lowercase();
    let is_crunchy = lower.contains("crunchy-deck")
        || lower.contains("crunchydeck")
        || lower.contains("crunchyroll");
    if is_crunchy && !args.iter().any(|a| a == "--no-sandbox") {
        vec!["--no-sandbox".to_string()]
    } else {
        vec![]
    }
}

fn spawn_silent(program: &str, args: &[String]) -> Result<Child, std::io::Error> {
    let extract_and_run = appimage_needs_extract_and_run(program, has_libfuse2());
    let mut cmd = silent_command(program, args);
    if extract_and_run {
        cmd.env("APPIMAGE_EXTRACT_AND_RUN", "1");
        let extra = extra_appimage_args(program, args, extract_and_run);
        cmd.args(extra);
    }
    cmd.spawn()
}

fn in_path(bin: &str) -> bool {
    if bin.is_empty() {
        return false;
    }
    if bin.contains('/') {
        return Path::new(bin).is_file();
    }
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(bin).is_file()))
        .unwrap_or(false)
}

/// Construye el comando final envolviendo con `gamescope` si se pidió.
/// En Steam y Epic nunca envolvemos el cliente lanzador en `gamescope`.
fn game_command(game: &GameEntry, cfg: &AppConfig, use_gamescope: bool) -> (String, Vec<String>) {
    let exec = expand_tilde(&game.exec);
    if matches!(game.source, GameSource::Steam | GameSource::Epic)
        || !(use_gamescope && in_path("gamescope"))
    {
        return (exec, game.args.clone());
    }

    let mut args: Vec<String> = vec![
        "-W".to_string(),
        cfg.gamescope.default_width.to_string(),
        "-H".to_string(),
        cfg.gamescope.default_height.to_string(),
        "-r".to_string(),
        cfg.gamescope.refresh_hz.to_string(),
    ];
    args.extend(cfg.gamescope.extra_args.iter().cloned());
    args.push("--".to_string());
    args.push(exec);
    args.extend(game.args.iter().cloned());
    ("gamescope".to_string(), args)
}

/// Lanza dentro de `systemd-run --user --scope --unit=sane-mode-game`.
/// Si `systemd-run` no está o falla al arrancar, lanza el proceso directamente.
async fn spawn_process(exec: &str, args: &[String], allow_scope: bool) -> Result<Child, String> {
    if allow_scope && in_path("systemd-run") {
        let mut scoped: Vec<String> = vec![
            "--user".to_string(),
            "--scope".to_string(),
            format!("--unit={}", SCOPE_UNIT),
            "--".to_string(),
            exec.to_string(),
        ];
        scoped.extend(args.iter().cloned());
        if let Ok(mut child) = spawn_silent("systemd-run", &scoped) {
            // `systemd-run --scope` reemplaza su proceso por el comando; si falla al
            // crear el scope (sin bus de usuario, unidad ocupada...) sale con error.
            tokio::time::sleep(Duration::from_millis(120)).await;
            match child.try_wait() {
                Ok(Some(status)) if !status.success() => {}
                _ => return Ok(child),
            }
        }
    }

    spawn_silent(exec, args).map_err(|err| format!("no se pudo lanzar {}: {}", exec, err))
}

async fn stop_scope() {
    if !in_path("systemctl") {
        return;
    }
    let mut cmd = Command::new("systemctl");
    cmd.args(["--user", "stop", SCOPE_UNIT_FULL])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let _ = tokio::time::timeout(Duration::from_millis(1500), cmd.status()).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(exec: &str, args: &[&str], use_gamescope: bool) -> GameEntry {
        GameEntry {
            id: "test:game".to_string(),
            title: "Test Game".to_string(),
            source: GameSource::Custom,
            exec: exec.to_string(),
            args: args.iter().map(|s| s.to_string()).collect(),
            cover: None,
            hero: None,
            installed: true,
            use_gamescope,
            app_id: None,
            rom_path: None,
            last_played: None,
        }
    }

    fn config() -> AppConfig {
        AppConfig {
            default_mode: Mode::Gaming,
            default_profile: GamingProfile::Pc,
            monitors: MonitorsConfig {
                primary: String::new(),
                secondary: String::new(),
                disable_secondary_on_tv_mobile: false,
            },
            paths: PathsConfig {
                niri_active_mode: String::new(),
                steam_libraries: Vec::new(),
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
            gamescope: GamescopeConfig {
                default_width: 1360,
                default_height: 768,
                refresh_hz: 60,
                extra_args: vec!["-f".to_string(), "--force-grab-cursor".to_string()],
            },
            custom_games: Vec::new(),
            app_overrides: Default::default(),
        }
    }

    #[test]
    fn game_command_wraps_with_gamescope_when_requested() {
        let (exec, args) = game_command(&game("/bin/true", &["-a", "-b"], true), &config(), true);
        assert_eq!(exec, "gamescope");
        assert_eq!(
            args,
            vec![
                "-W",
                "1360",
                "-H",
                "768",
                "-r",
                "60",
                "-f",
                "--force-grab-cursor",
                "--",
                "/bin/true",
                "-a",
                "-b"
            ]
            .into_iter()
            .map(String::from)
            .collect::<Vec<_>>()
        );

        // Sin gamescope forzado se lanza el ejecutable tal cual.
        let (exec, args) = game_command(&game("/bin/true", &["-a"], true), &config(), false);
        assert_eq!(exec, "/bin/true");
        assert_eq!(args, vec!["-a".to_string()]);

        // Juegos de Steam y Epic nunca se envuelven en gamescope desde launcher.rs.
        let mut steam_game = game("steam", &["-silent", "-applaunch", "584400"], true);
        steam_game.source = GameSource::Steam;
        let (exec, args) = game_command(&steam_game, &config(), true);
        assert_eq!(exec, "steam");
        assert_eq!(
            args,
            vec!["-silent".to_string(), "-applaunch".to_string(), "584400".to_string()]
        );

        let mut epic_game = game(
            "/opt/EpicGamesLauncher.AppImage",
            &["com.epicgames.launcher://apps/fn:1:Fortnite?action=launch&silent=true"],
            true,
        );
        epic_game.source = GameSource::Epic;
        epic_game.id = "epic:Fortnite".to_string();
        assert!(is_epic_direct_game(&epic_game));
        let (exec, args) = game_command(&epic_game, &config(), true);
        assert_eq!(exec, "/opt/EpicGamesLauncher.AppImage");
        assert_eq!(
            args,
            vec!["com.epicgames.launcher://apps/fn:1:Fortnite?action=launch&silent=true".to_string()]
        );
    }

    #[tokio::test]
    async fn new_manager_has_no_active_session() {
        let manager = SessionManager::new();
        assert!(manager.current().await.is_none());
        manager
            .close_active(Arc::new(CursorController::new()))
            .await
            .unwrap();
        assert!(manager.current().await.is_none());
    }

    #[test]
    fn pepomote_and_scope_helpers_do_not_panic() {
        assert!(in_path("sh") || in_path("/bin/sh"));
        assert!(!in_path("binario-que-no-existe-sane-console"));
    }

    #[test]
    fn appimage_extract_and_run_detection() {
        assert!(is_appimage_path("/opt/crunchy-deck.AppImage"));
        assert!(is_appimage_path("/opt/foo.appimage"));
        assert!(!is_appimage_path("/usr/bin/netflix"));

        assert!(appimage_needs_extract_and_run("/opt/crunchy-deck.AppImage", false));
        assert!(!appimage_needs_extract_and_run("/opt/crunchy-deck.AppImage", true));
        assert!(!appimage_needs_extract_and_run("/usr/bin/netflix", false));
    }

    #[test]
    fn crunchy_appimage_without_fuse_gets_no_sandbox() {
        let empty: Vec<String> = vec![];
        assert_eq!(
            extra_appimage_args("/opt/crunchy-deck.AppImage", &empty, true),
            vec!["--no-sandbox".to_string()]
        );
        assert_eq!(
            extra_appimage_args("/opt/CrunchyDeck.AppImage", &empty, true),
            vec!["--no-sandbox".to_string()]
        );
        assert_eq!(
            extra_appimage_args("/opt/crunchyroll.AppImage", &empty, true),
            vec!["--no-sandbox".to_string()]
        );
        let with_flag = vec!["--no-sandbox".to_string()];
        assert!(extra_appimage_args("/opt/crunchy-deck.AppImage", &with_flag, true).is_empty());
        assert!(extra_appimage_args("/opt/crunchy-deck.AppImage", &empty, false).is_empty());
        assert!(extra_appimage_args("/opt/otra.AppImage", &empty, true).is_empty());
    }
}
