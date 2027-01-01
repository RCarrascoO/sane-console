use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const ACTION_PREFIX: &str = "SANE_QAM_ACTION:";
const SFX_PREFIX: &str = "SANE_QAM_SFX:";
const STATE_OPEN: &str = "SANE_QAM_STATE:OPEN";
const STATE_CLOSED: &str = "SANE_QAM_STATE:CLOSED";

static GILRS_EPOLL_FD: AtomicI32 = AtomicI32::new(-1);

/// Controla el panel flotante `wlr-layer-shell` (Quickshell) que flota sobre los juegos
/// y pausa el driver HID de Proton (`winedevice.exe`) mientras el panel está abierto.
#[derive(Clone)]
pub struct QamOverlay {
    open: Arc<AtomicBool>,
    pid: Arc<AtomicU32>,
    paused_input_pids: Arc<StdMutex<Vec<u32>>>,
    grabbed_input_fds: Arc<StdMutex<Vec<i32>>>,
    qml_path: PathBuf,
}

fn is_evdev_path(path: &std::path::Path) -> bool {
    path.to_str().is_some_and(|s| s.starts_with("/dev/input/event"))
}

fn parse_epoll_tfds(fdinfo: &str) -> Vec<i32> {
    fdinfo
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = line.strip_prefix("tfd:")?.trim_start();
            rest.split_whitespace().next()?.parse::<i32>().ok()
        })
        .collect()
}

fn find_new_fd<T: Copy + PartialEq>(
    before: &[T],
    after: &[T],
    mut accept: impl FnMut(T) -> bool,
) -> Option<T> {
    after
        .iter()
        .copied()
        .find(|fd| !before.contains(fd) && accept(*fd))
}

pub fn find_new_epoll_fd(before: &[i32], after: &[i32]) -> Option<i32> {
    find_new_fd(before, after, |fd| !evdev_tfds_for_epoll(fd).is_empty())
}

#[cfg(target_os = "linux")]
pub fn snapshot_epoll_fds() -> Vec<i32> {
    let Ok(entries) = std::fs::read_dir("/proc/self/fd") else {
        return Vec::new();
    };
    let mut fds = Vec::new();
    for entry in entries.flatten() {
        let Ok(fd) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        if std::fs::read_link(entry.path()).ok().as_deref()
            == Some(std::path::Path::new("anon_inode:[eventpoll]"))
        {
            fds.push(fd);
        }
    }
    fds.sort_unstable();
    fds
}

#[cfg(not(target_os = "linux"))]
pub fn snapshot_epoll_fds() -> Vec<i32> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn evdev_tfds_for_epoll(epoll_fd: i32) -> Vec<i32> {
    let Ok(fdinfo) = std::fs::read_to_string(format!("/proc/self/fdinfo/{epoll_fd}")) else {
        return Vec::new();
    };
    let mut fds = Vec::new();
    for fd in parse_epoll_tfds(&fdinfo) {
        if std::fs::read_link(format!("/proc/self/fd/{fd}"))
            .ok()
            .is_some_and(|link| is_evdev_path(&link))
        {
            fds.push(fd);
        }
    }
    fds.sort_unstable();
    fds.dedup();
    fds
}

#[cfg(not(target_os = "linux"))]
fn evdev_tfds_for_epoll(_epoll_fd: i32) -> Vec<i32> {
    Vec::new()
}

#[cfg(target_os = "linux")]
fn set_fd_cloexec(fd: i32) {
    const F_GETFD: i32 = 1;
    const F_SETFD: i32 = 2;
    const FD_CLOEXEC: i32 = 1;
    extern "C" {
        fn fcntl(fd: i32, cmd: i32, ...) -> i32;
    }
    unsafe {
        let flags = fcntl(fd, F_GETFD);
        if flags < 0 || fcntl(fd, F_SETFD, flags | FD_CLOEXEC) < 0 {
            eprintln!(
                "[gamepad] no se pudo marcar CLOEXEC en fd {fd}: {}",
                std::io::Error::last_os_error()
            );
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn set_fd_cloexec(_fd: i32) {}

pub fn mark_gilrs_evdev_fds_cloexec() {
    let epoll_fd = GILRS_EPOLL_FD.load(Ordering::SeqCst);
    if epoll_fd >= 0
        && std::fs::read_link(format!("/proc/self/fd/{epoll_fd}"))
            .ok()
            .as_deref()
            == Some(std::path::Path::new("anon_inode:[eventpoll]"))
    {
        set_fd_cloexec(epoll_fd);
        for fd in evdev_tfds_for_epoll(epoll_fd) {
            set_fd_cloexec(fd);
        }
    }

    let Ok(entries) = std::fs::read_dir("/proc/self/fd") else {
        return;
    };
    for entry in entries.flatten() {
        if std::fs::read_link(entry.path())
            .ok()
            .is_some_and(|link| is_evdev_path(&link))
        {
            if let Ok(fd) = entry.file_name().to_string_lossy().parse::<i32>() {
                set_fd_cloexec(fd);
            }
        }
    }
}

pub fn register_gilrs_epoll_fd(fd: i32) {
    GILRS_EPOLL_FD.store(fd, Ordering::SeqCst);
    mark_gilrs_evdev_fds_cloexec();
}

pub fn close_inherited_evdev_fds() {
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/proc/self/fd") else {
            return;
        };
        let mut epoll_fds = Vec::new();
        let mut evdev_fds = Vec::new();
        for entry in entries.flatten() {
            let Ok(fd) = entry.file_name().to_string_lossy().parse::<i32>() else {
                continue;
            };
            if fd <= 2 {
                continue;
            }
            let Ok(link) = std::fs::read_link(entry.path()) else {
                continue;
            };
            if link == std::path::Path::new("anon_inode:[eventpoll]")
                && !evdev_tfds_for_epoll(fd).is_empty()
            {
                epoll_fds.push(fd);
            } else if is_evdev_path(&link) {
                evdev_fds.push(fd);
            }
        }

        extern "C" {
            fn close(fd: i32) -> i32;
        }
        epoll_fds.extend(evdev_fds);
        epoll_fds.sort_unstable();
        epoll_fds.dedup();
        for fd in epoll_fds {
            if unsafe { close(fd) } < 0 {
                eprintln!(
                    "[gamepad] no se pudo cerrar fd evdev heredado {fd}: {}",
                    std::io::Error::last_os_error()
                );
            }
        }
    }
}

fn find_open_evdev_fds() -> Vec<i32> {
    let epoll_fd = GILRS_EPOLL_FD.load(Ordering::SeqCst);
    if epoll_fd >= 0
        && std::fs::read_link(format!("/proc/self/fd/{epoll_fd}"))
            .ok()
            .as_deref()
            == Some(std::path::Path::new("anon_inode:[eventpoll]"))
    {
        return evdev_tfds_for_epoll(epoll_fd);
    }

    let Ok(entries) = std::fs::read_dir("/proc/self/fd") else {
        return Vec::new();
    };
    let mut fds = Vec::new();
    for entry in entries.flatten() {
        let Ok(epoll_fd) = entry.file_name().to_string_lossy().parse::<i32>() else {
            continue;
        };
        let Ok(link) = std::fs::read_link(entry.path()) else {
            continue;
        };
        if link != std::path::Path::new("anon_inode:[eventpoll]") {
            continue;
        }
        fds.extend(evdev_tfds_for_epoll(epoll_fd));
    }
    fds.sort_unstable();
    fds.dedup();
    fds
}

#[cfg(target_os = "linux")]
fn set_evdev_grab(fd: i32, grab: bool) -> bool {
    const EVIOCGRAB: u64 = 0x4004_4590;
    extern "C" {
        fn ioctl(fd: i32, request: u64, ...) -> i32;
    }
    unsafe { ioctl(fd, EVIOCGRAB, if grab { 1_i32 } else { 0_i32 }) == 0 }
}

#[cfg(not(target_os = "linux"))]
fn set_evdev_grab(_fd: i32, _grab: bool) -> bool { false }

fn send_signal(sig: &str, pids: &[u32]) {
    if pids.is_empty() {
        return;
    }
    let args: Vec<String> = std::iter::once(sig.to_string())
        .chain(pids.iter().map(u32::to_string))
        .collect();
    let _ = std::process::Command::new("kill")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

fn find_wine_hid_pids() -> Vec<u32> {
    let Ok(out) = std::process::Command::new("pgrep")
        .args(["-x", "winedevice.exe"])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.trim().parse::<u32>().ok())
        .collect()
}

// Sin spawnear el binario: basta comprobar PATH para saber si existe.
fn has_bin(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(name);
        if !candidate.is_file() {
            return false;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::metadata(&candidate)
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false)
        }
        #[cfg(not(unix))]
        {
            true
        }
    })
}

pub fn resolve_qml_path() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../share/sane-console/overlay/shell.qml"));
        }
    }
    candidates.push(PathBuf::from(
        "/usr/share/sane-console/overlay/shell.qml",
    ));
    candidates.push(crate::config::expand_tilde(
        "~/.local/share/sane-console/overlay/shell.qml",
    ));
    candidates.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../overlay/shell.qml"
    )));
    candidates
        .iter()
        .find(|p| p.is_file())
        .cloned()
        .unwrap_or_else(|| candidates.into_iter().last().unwrap())
}

pub fn can_use_quickshell_layer_shell(
    wayland_display: Option<&str>,
    xdg_desktop: Option<&str>,
    has_quickshell_bin: bool,
) -> bool {
    let Some(display) = wayland_display else {
        return false;
    };
    if display.trim().is_empty() || !has_quickshell_bin {
        return false;
    }
    // GNOME no expone wlr-layer-shell de forma fiable.
    if let Some(desktop) = xdg_desktop {
        if desktop.to_lowercase().contains("gnome") {
            return false;
        }
    }
    true
}

pub fn parse_action_line(line: &str) -> Option<&str> {
    let idx = line.find(ACTION_PREFIX)?;
    let action = line[idx + ACTION_PREFIX.len()..].trim();
    if action.is_empty() {
        None
    } else {
        Some(action)
    }
}

pub fn parse_sfx_line(line: &str) -> Option<&str> {
    let idx = line.find(SFX_PREFIX)?;
    let kind = line[idx + SFX_PREFIX.len()..].trim();
    if kind.is_empty() {
        None
    } else {
        Some(kind)
    }
}

impl QamOverlay {
    pub fn new() -> Self {
        Self {
            open: Arc::new(AtomicBool::new(false)),
            pid: Arc::new(AtomicU32::new(0)),
            paused_input_pids: Arc::new(StdMutex::new(Vec::new())),
            grabbed_input_fds: Arc::new(StdMutex::new(Vec::new())),
            qml_path: resolve_qml_path(),
        }
    }

    pub fn pause_game_input(&self) {
        let pids = find_wine_hid_pids();
        if !pids.is_empty() {
            send_signal("-STOP", &pids);
            eprintln!("[qam] paused Wine HID driver (winedevice.exe): {:?}", pids);
            let mut guard = self.paused_input_pids.lock().unwrap_or_else(|p| p.into_inner());
            for pid in pids {
                if !guard.contains(&pid) {
                    guard.push(pid);
                }
            }
        }
        let mut grabbed = self.grabbed_input_fds.lock().unwrap_or_else(|p| p.into_inner());
        for fd in find_open_evdev_fds() {
            if !grabbed.contains(&fd) && set_evdev_grab(fd, true) {
                grabbed.push(fd);
                eprintln!("[qam] grabbed evdev input fd {fd}");
            }
        }
    }

    pub fn resume_game_input(&self) {
        let pids: Vec<u32> = {
            let mut guard = self
                .paused_input_pids
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            std::mem::take(&mut *guard)
        };
        if !pids.is_empty() {
            send_signal("-CONT", &pids);
            eprintln!("[qam] resumed Wine HID driver: {:?}", pids);
        }
        let fds: Vec<i32> = std::mem::take(
            &mut *self.grabbed_input_fds.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for fd in fds {
            let path = std::fs::read_link(format!("/proc/self/fd/{fd}")).ok();
            if path.as_deref().is_some_and(is_evdev_path) {
                set_evdev_grab(fd, false);
            }
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
    }

    pub fn is_available(&self) -> bool {
        self.pid.load(Ordering::SeqCst) != 0
    }

    pub fn open_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.open)
    }

    /// Arranca el proceso Quickshell oculto en segundo plano y escucha sus acciones.
    pub fn start<F>(&self, on_action: F)
    where
        F: Fn(String) + Send + Sync + 'static,
    {
        if !self.qml_path.is_file() {
            eprintln!("[qam] no se encontró {}", self.qml_path.display());
            return;
        }
        let wayland_display = std::env::var("WAYLAND_DISPLAY").ok();
        let xdg_desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        if !can_use_quickshell_layer_shell(
            wayland_display.as_deref(),
            xdg_desktop.as_deref(),
            has_bin("quickshell"),
        ) {
            eprintln!("[qam] quickshell/layer-shell no disponible en este escritorio; QAM desactivado");
            return;
        }
        let qml = self.qml_path.clone();
        let pid_slot = Arc::clone(&self.pid);
        let open_flag = Arc::clone(&self.open);
        let this_for_watch = self.clone();
        let on_action = Arc::new(on_action);

        tauri::async_runtime::spawn(async move {
            let mut child = match Command::new("quickshell")
                .arg("-p")
                .arg(&qml)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .kill_on_drop(true)
                .spawn()
            {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("[qam] no se pudo iniciar quickshell: {e}");
                    return;
                }
            };
            if let Some(pid) = child.id() {
                pid_slot.store(pid, Ordering::SeqCst);
            }

            if let Some(stdout) = child.stdout.take() {
                let cb = Arc::clone(&on_action);
                let of = Arc::clone(&open_flag);
                let qam = this_for_watch.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.contains(STATE_OPEN) {
                            of.store(true, Ordering::SeqCst);
                            crate::sfx::play("open");
                        } else if line.contains(STATE_CLOSED) {
                            of.store(false, Ordering::SeqCst);
                            crate::sfx::play("close");
                            qam.resume_game_input();
                        } else if let Some(kind) = parse_sfx_line(&line) {
                            crate::sfx::play(kind);
                        } else if let Some(action) = parse_action_line(&line) {
                            cb(action.to_string());
                        }
                    }
                });
            }

            if let Some(stderr) = child.stderr.take() {
                let cb = Arc::clone(&on_action);
                let of = Arc::clone(&open_flag);
                let qam = this_for_watch.clone();
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.contains(STATE_OPEN) {
                            of.store(true, Ordering::SeqCst);
                            crate::sfx::play("open");
                        } else if line.contains(STATE_CLOSED) {
                            of.store(false, Ordering::SeqCst);
                            crate::sfx::play("close");
                            qam.resume_game_input();
                        } else if let Some(kind) = parse_sfx_line(&line) {
                            crate::sfx::play(kind);
                        } else if let Some(action) = parse_action_line(&line) {
                            cb(action.to_string());
                        }
                    }
                });
            }

            let _ = child.wait().await;
            pid_slot.store(0, Ordering::SeqCst);
            open_flag.store(false, Ordering::SeqCst);
            this_for_watch.resume_game_input();
        });
    }

    async fn ipc(&self, args: &[&str]) -> bool {
        let pid = self.pid.load(Ordering::SeqCst);
        if pid == 0 {
            return false;
        }
        let pid_str = pid.to_string();
        let mut cmd = Command::new("quickshell");
        cmd.args(["ipc", "--pid", &pid_str, "call", "qam"])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        tokio::time::timeout(std::time::Duration::from_secs(2), cmd.status())
            .await
            .ok()
            .and_then(Result::ok)
            .map(|s| s.success())
            .unwrap_or(false)
    }

    pub async fn open_panel(&self, state_json: &str) -> bool {
        let ok = self.ipc(&["openPanel", state_json]).await;
        if ok {
            self.open.store(true, Ordering::SeqCst);
            self.pause_game_input();
        }
        ok
    }

    pub async fn set_state(&self, state_json: &str) {
        if self.is_open() {
            let _ = self.ipc(&["setState", state_json]).await;
        }
    }

    pub async fn close_panel(&self) {
        self.open.store(false, Ordering::SeqCst);
        self.resume_game_input();
        let _ = self.ipc(&["closePanel"]).await;
    }

    pub async fn nav(&self, action: &str) {
        if self.is_open() {
            let _ = self.ipc(&["nav", action]).await;
        }
    }

    pub async fn show_toast(&self, title: &str, subtitle: &str, tone: &str) {
        if self.ipc(&["showToast", title, subtitle, tone]).await {
            return;
        }
        if !has_bin("notify-send") {
            return;
        }
        let title = title.to_string();
        let subtitle = subtitle.to_string();
        // En spawn + wait para no bloquear ni dejar zombis si el QAM no está.
        tokio::spawn(async move {
            let mut child = match Command::new("notify-send")
                .arg("-a")
                .arg("sane-console")
                .arg("-t")
                .arg("3000")
                .arg("--")
                .arg(&title)
                .arg(&subtitle)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            {
                Ok(c) => c,
                Err(_) => return,
            };
            let _ = child.wait().await;
        });
    }

    pub fn stop(&self) {
        self.resume_game_input();
        let pid = self.pid.swap(0, Ordering::SeqCst);
        self.open.store(false, Ordering::SeqCst);
        if pid != 0 {
            let _ = std::process::Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_epoll_tfd_lines() {
        let fdinfo = "\
pos:\t0
flags:\t02000002
tfd:        42 events: 80000019 data: 42 pos:0 ino:1234 sdev:12
tfd:        7 events: 80000019 data: 7 pos:0 ino:5678 sdev:13
";
        assert_eq!(parse_epoll_tfds(fdinfo), vec![42, 7]);
    }

    #[test]
    fn finds_new_epoll_fd_that_tracks_evdev() {
        assert_eq!(
            find_new_fd(&[42, 47, 52], &[42, 47, 52, 59, 61], |fd| fd == 61),
            Some(61)
        );
        assert_eq!(find_new_fd(&[42, 47], &[42, 47, 59], |_| false), None);
    }

    #[test]
    fn parses_quickshell_action_lines() {
        assert_eq!(
            parse_action_line(" DEBUG qml: SANE_QAM_ACTION:sf-toggle"),
            Some("sf-toggle")
        );
        assert_eq!(
            parse_action_line("SANE_QAM_ACTION:close-session\n"),
            Some("close-session")
        );
        assert_eq!(parse_action_line("INFO: Configuration Loaded"), None);
        assert_eq!(parse_action_line("SANE_QAM_ACTION:   "), None);
    }

    #[test]
    fn parses_quickshell_sfx_lines() {
        assert_eq!(
            parse_sfx_line(" DEBUG qml: SANE_QAM_SFX:move"),
            Some("move")
        );
        assert_eq!(parse_sfx_line("SANE_QAM_SFX:confirm\n"), Some("confirm"));
        assert_eq!(parse_sfx_line("SANE_QAM_SFX:   "), None);
        assert_eq!(parse_sfx_line("SANE_QAM_ACTION:resume"), None);
    }

    #[test]
    fn quickshell_layer_shell_gate() {
        // Niri/KDE con binario: sí.
        assert!(can_use_quickshell_layer_shell(
            Some("wayland-1"),
            Some("niri"),
            true
        ));
        assert!(can_use_quickshell_layer_shell(
            Some("wayland-1"),
            Some("KDE"),
            true
        ));
        assert!(can_use_quickshell_layer_shell(
            Some("wayland-1"),
            None,
            true
        ));
        // GNOME (incl. Ubuntu:GNOME): no.
        assert!(!can_use_quickshell_layer_shell(
            Some("wayland-1"),
            Some("GNOME"),
            true
        ));
        assert!(!can_use_quickshell_layer_shell(
            Some("wayland-1"),
            Some("Ubuntu:GNOME"),
            true
        ));
        // X11 / sin WAYLAND_DISPLAY: no.
        assert!(!can_use_quickshell_layer_shell(None, Some("niri"), true));
        assert!(!can_use_quickshell_layer_shell(
            Some(""),
            Some("niri"),
            true
        ));
        assert!(!can_use_quickshell_layer_shell(
            Some("   "),
            Some("niri"),
            true
        ));
        // Sin binario quickshell: no.
        assert!(!can_use_quickshell_layer_shell(
            Some("wayland-1"),
            Some("niri"),
            false
        ));
    }

    #[test]
    fn detects_evdev_paths() {
        let p = std::path::Path::new;
        assert!(is_evdev_path(p("/dev/input/event4")));
        assert!(!is_evdev_path(p("/dev/input/mice")) && !is_evdev_path(p("/dev/null")));
    }
}
