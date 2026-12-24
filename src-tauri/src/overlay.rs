use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

const ACTION_PREFIX: &str = "SANE_QAM_ACTION:";
const STATE_OPEN: &str = "SANE_QAM_STATE:OPEN";
const STATE_CLOSED: &str = "SANE_QAM_STATE:CLOSED";

/// Controla el panel flotante `wlr-layer-shell` (Quickshell) que flota sobre los juegos.
#[derive(Clone)]
pub struct QamOverlay {
    open: Arc<AtomicBool>,
    pid: Arc<AtomicU32>,
    qml_path: PathBuf,
}

fn default_qml_path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../overlay/shell.qml"))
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

impl QamOverlay {
    pub fn new() -> Self {
        Self {
            open: Arc::new(AtomicBool::new(false)),
            pid: Arc::new(AtomicU32::new(0)),
            qml_path: default_qml_path(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::SeqCst)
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
        let qml = self.qml_path.clone();
        let pid_slot = Arc::clone(&self.pid);
        let open_flag = Arc::clone(&self.open);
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
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stdout).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.contains(STATE_OPEN) {
                            of.store(true, Ordering::SeqCst);
                        } else if line.contains(STATE_CLOSED) {
                            of.store(false, Ordering::SeqCst);
                        } else if let Some(action) = parse_action_line(&line) {
                            cb(action.to_string());
                        }
                    }
                });
            }

            if let Some(stderr) = child.stderr.take() {
                let cb = Arc::clone(&on_action);
                let of = Arc::clone(&open_flag);
                tokio::spawn(async move {
                    let mut lines = BufReader::new(stderr).lines();
                    while let Ok(Some(line)) = lines.next_line().await {
                        if line.contains(STATE_OPEN) {
                            of.store(true, Ordering::SeqCst);
                        } else if line.contains(STATE_CLOSED) {
                            of.store(false, Ordering::SeqCst);
                        } else if let Some(action) = parse_action_line(&line) {
                            cb(action.to_string());
                        }
                    }
                });
            }

            let _ = child.wait().await;
            pid_slot.store(0, Ordering::SeqCst);
            open_flag.store(false, Ordering::SeqCst);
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
        let _ = self.ipc(&["closePanel"]).await;
    }

    pub async fn nav(&self, action: &str) {
        if self.is_open() {
            let _ = self.ipc(&["nav", action]).await;
        }
    }

    pub fn stop(&self) {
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
}
