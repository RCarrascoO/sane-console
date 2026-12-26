use crate::config::expand_tilde;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;

static UPDATE_RUNNING: AtomicBool = AtomicBool::new(false);

struct RunningGuard;
impl Drop for RunningGuard {
    fn drop(&mut self) {
        UPDATE_RUNNING.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingPackage {
    pub name: String,
    pub old_ver: String,
    pub new_ver: String,
    pub source: String, // "pacman" | "aur" | "flatpak"
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct UpdatesStatus {
    pub total: usize,
    pub pacman_count: usize,
    pub aur_count: usize,
    pub flatpak_count: usize,
    pub last_checked: String,
    pub last_run: String,
    pub checking: bool,
    pub packages: Vec<PendingPackage>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub line: String,
    pub done: bool,
    pub ok: bool,
    pub needs_reboot: bool,
    pub invalid_password: bool,
    pub error: Option<String>,
}

fn state_dir() -> PathBuf {
    expand_tilde("~/.local/state/arch-update")
}

/// Parsea líneas de salida de `arch-update` / `cachy-update` (`pkg old -> new`).
pub fn parse_updates_lines(raw: &str, source: &str) -> Vec<PendingPackage> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() >= 4 && tokens[2] == "->" {
            out.push(PendingPackage {
                name: tokens[0].to_string(),
                old_ver: tokens[1].to_string(),
                new_ver: tokens[3].to_string(),
                source: source.to_string(),
            });
        } else if tokens.len() >= 2 && tokens.contains(&"->") {
            if let Some(arrow) = tokens.iter().position(|t| *t == "->") {
                let name = tokens[0].to_string();
                let old_ver = tokens
                    .get(arrow.saturating_sub(1))
                    .copied()
                    .unwrap_or("")
                    .to_string();
                let new_ver = tokens.get(arrow + 1).copied().unwrap_or("").to_string();
                out.push(PendingPackage {
                    name,
                    old_ver,
                    new_ver,
                    source: source.to_string(),
                });
            }
        } else {
            out.push(PendingPackage {
                name: tokens[0].to_string(),
                old_ver: String::new(),
                new_ver: tokens.get(1).copied().unwrap_or("actualización").to_string(),
                source: source.to_string(),
            });
        }
    }
    out
}

/// Determina si la lista de paquetes incluye kernel, systemd o drivers base que recomiendan reinicio.
pub fn packages_require_reboot(pkgs: &[PendingPackage]) -> bool {
    pkgs.iter().any(|p| {
        let n = p.name.to_ascii_lowercase();
        n == "linux"
            || n.starts_with("linux-cachyos")
            || n.starts_with("linux-zen")
            || n.starts_with("linux-lts")
            || n.starts_with("linux-hardened")
            || n == "systemd"
            || n.starts_with("systemd-boot")
            || n == "glibc"
            || n == "mesa"
            || n == "amd-ucode"
            || n == "intel-ucode"
    })
}

/// Elimina secuencias ANSI básicas de salida de terminal para mostrar texto limpio en la UI.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            if matches!(chars.peek(), Some('[')) {
                chars.next();
                while let Some(nc) = chars.next() {
                    if ('@'..='~').contains(&nc) {
                        break;
                    }
                }
            }
            continue;
        }
        if c == '\r' {
            continue;
        }
        out.push(c);
    }
    out
}

/// Estima etapa y porcentaje desde una línea de salida de `pacman`.
pub fn parse_pacman_progress(line: &str) -> Option<(String, u8)> {
    let l = line.trim();
    if l.is_empty() {
        return None;
    }
    let lower = l.to_ascii_lowercase();
    if lower.starts_with(":: synchronizing package databases") {
        return Some(("Sincronizando repositorios…".to_string(), 10));
    }
    if lower.starts_with(":: starting full system upgrade") {
        return Some(("Analizando actualización del sistema…".to_string(), 18));
    }
    if lower.starts_with(":: retrieving packages") {
        return Some(("Descargando paquetes…".to_string(), 25));
    }
    if lower.starts_with("downloading ") || lower.contains(" downloading...") {
        return Some(("Descargando paquetes…".to_string(), 38));
    }
    if lower.contains("checking keyring") || lower.contains("checking package integrity") {
        return Some(("Verificando integridad de paquetes…".to_string(), 52));
    }
    if lower.starts_with('(') {
        if let Some((head, tail)) = l[1..].split_once(')') {
            if let Some((k_s, n_s)) = head.split_once('/') {
                if let (Ok(k), Ok(n)) = (k_s.trim().parse::<u32>(), n_s.trim().parse::<u32>()) {
                    if n > 0 {
                        let tail_l = tail.trim().to_ascii_lowercase();
                        if tail_l.starts_with("upgrading ")
                            || tail_l.starts_with("installing ")
                            || tail_l.starts_with("reinstalling ")
                            || tail_l.starts_with("removing ")
                        {
                            let frac = (k.min(n) as f64) / (n as f64);
                            let pct = (55.0 + frac * 33.0).round() as u8;
                            let pkg = tail
                                .split_whitespace()
                                .nth(1)
                                .unwrap_or("paquete");
                            return Some((format!("Instalando ({k}/{n}): {pkg}"), pct.min(88)));
                        }
                    }
                }
            }
        }
    }
    if lower.starts_with(":: running post-transaction hooks") {
        return Some(("Ejecutando hooks del sistema…".to_string(), 92));
    }
    if lower.contains("there is nothing to do") {
        return Some(("El sistema ya está actualizado.".to_string(), 95));
    }
    None
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

pub fn read_updates_status_from(dir: &Path) -> UpdatesStatus {
    let pacman = parse_updates_lines(&read_text(&dir.join("last_updates_check_packages")), "pacman");
    let aur = parse_updates_lines(&read_text(&dir.join("last_updates_check_aur")), "aur");
    let flatpak = parse_updates_lines(&read_text(&dir.join("last_updates_check_flatpak")), "flatpak");

    let pacman_count = pacman.len();
    let aur_count = aur.len();
    let flatpak_count = flatpak.len();
    let total = pacman_count + aur_count + flatpak_count;

    let mut packages = Vec::with_capacity(total);
    packages.extend(pacman);
    packages.extend(aur);
    packages.extend(flatpak);

    let time_raw = read_text(&dir.join("last_updates_check_time"));
    let last_checked = time_raw
        .lines()
        .nth(1)
        .or_else(|| time_raw.lines().next())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let last_run = read_text(&dir.join("last_update_run")).trim().to_string();

    UpdatesStatus {
        total,
        pacman_count,
        aur_count,
        flatpak_count,
        last_checked,
        last_run,
        checking: false,
        packages,
    }
}

pub fn read_updates_status() -> UpdatesStatus {
    read_updates_status_from(&state_dir())
}

pub async fn check_updates_now() -> Result<UpdatesStatus, String> {
    let bin = if Path::new("/usr/bin/cachy-update").exists() {
        "cachy-update"
    } else {
        "arch-update"
    };
    let mut cmd = Command::new(bin);
    cmd.arg("--check")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match tokio::time::timeout(Duration::from_secs(45), cmd.status()).await {
        Ok(Ok(_)) => Ok(read_updates_status()),
        Ok(Err(e)) => Err(format!("No se pudo ejecutar {bin} --check: {e}")),
        Err(_) => Err("La comprobación de actualizaciones tardó demasiado.".to_string()),
    }
}

pub async fn needs_sudo_password() -> bool {
    let status = Command::new("sudo")
        .args(["-n", "true"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
    !matches!(status, Ok(s) if s.success())
}

async fn validate_sudo_password(pw: &str) -> bool {
    let Ok(mut child) = Command::new("sudo")
        .args(["-S", "-p", "", "-v"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let mut buf = Vec::with_capacity(pw.len() + 1);
        buf.extend_from_slice(pw.as_bytes());
        buf.push(b'\n');
        let _ = stdin.write_all(&buf).await;
        let _ = stdin.flush().await;
        drop(stdin);
        for b in &mut buf {
            *b = 0;
        }
    }
    matches!(
        tokio::time::timeout(Duration::from_secs(10), child.wait()).await,
        Ok(Ok(s)) if s.success()
    )
}

async fn run_streaming_command<F>(
    mut cmd: Command,
    stdin_password: Option<&str>,
    default_stage: &str,
    default_pct: u8,
    parse_pacman: bool,
    emit: Arc<F>,
) -> Result<(), String>
where
    F: Fn(UpdateProgressEvent) + Send + Sync + 'static,
{
    if stdin_password.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("No se pudo iniciar comando de actualización: {e}"))?;

    if let Some(pw) = stdin_password {
        if let Some(mut stdin) = child.stdin.take() {
            let mut buf = Vec::with_capacity(pw.len() + 1);
            buf.extend_from_slice(pw.as_bytes());
            buf.push(b'\n');
            let _ = stdin.write_all(&buf).await;
            let _ = stdin.flush().await;
            drop(stdin);
            for b in &mut buf {
                *b = 0;
            }
        }
    }

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    if let Some(stdout) = child.stdout.take() {
        let tx_out = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx_out.send(line);
            }
        });
    }
    if let Some(stderr) = child.stderr.take() {
        let tx_err = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx_err.send(line);
            }
        });
    }
    drop(tx);

    let mut cur_stage = default_stage.to_string();
    let mut cur_pct = default_pct;
    while let Some(raw_line) = rx.recv().await {
        let clean = strip_ansi(&raw_line);
        let trimmed = clean.trim();
        if trimmed.is_empty() {
            continue;
        }
        if parse_pacman {
            if let Some((st, pct)) = parse_pacman_progress(trimmed) {
                cur_stage = st;
                cur_pct = pct.max(cur_pct);
            }
        }
        emit(UpdateProgressEvent {
            stage: cur_stage.clone(),
            percent: cur_pct,
            line: trimmed.to_string(),
            done: false,
            ok: true,
            needs_reboot: false,
            invalid_password: false,
            error: None,
        });
    }

    let status = child
        .wait()
        .await
        .map_err(|e| format!("Error esperando proceso de actualización: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("El proceso salió con código {:?}", status.code()))
    }
}

async fn record_last_update_run() {
    let dir = state_dir();
    if !dir.is_dir() {
        return;
    }
    if let Ok(out) = Command::new("date").arg("+%Y-%m-%d").output().await {
        if out.status.success() {
            let today = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !today.is_empty() {
                let _ = fs::write(dir.join("last_update_run"), format!("{today}\n"));
            }
        }
    }
}

pub async fn run_native_update<F>(password: Option<String>, emit: F) -> Result<UpdatesStatus, String>
where
    F: Fn(UpdateProgressEvent) + Send + Sync + 'static,
{
    if UPDATE_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Ya hay una actualización en curso.".to_string());
    }
    let _guard = RunningGuard;
    let emit = Arc::new(emit);

    let initial = read_updates_status();
    let needs_reboot = packages_require_reboot(&initial.packages);
    let run_pacman = initial.pacman_count > 0 || (initial.aur_count == 0 && initial.flatpak_count == 0);
    let run_aur = initial.aur_count > 0;
    let run_flatpak = initial.flatpak_count > 0;

    let mut validated_pw: Option<String> = None;
    if (run_pacman || run_aur) && needs_sudo_password().await {
        let Some(pw) = password.filter(|s| !s.is_empty()) else {
            let msg = "Se requiere tu contraseña de administrador para actualizar.".to_string();
            emit(UpdateProgressEvent {
                stage: "Autenticación requerida".to_string(),
                percent: 0,
                line: msg.clone(),
                done: true,
                ok: false,
                needs_reboot,
                invalid_password: true,
                error: Some(msg.clone()),
            });
            return Err(msg);
        };

        emit(UpdateProgressEvent {
            stage: "Verificando permisos…".to_string(),
            percent: 4,
            line: "Comprobando autenticación sudo…".to_string(),
            done: false,
            ok: true,
            needs_reboot,
            invalid_password: false,
            error: None,
        });

        if !validate_sudo_password(&pw).await {
            let msg = "Contraseña incorrecta. Intenta de nuevo.".to_string();
            emit(UpdateProgressEvent {
                stage: "Contraseña incorrecta".to_string(),
                percent: 0,
                line: msg.clone(),
                done: true,
                ok: false,
                needs_reboot,
                invalid_password: true,
                error: Some(msg.clone()),
            });
            return Err(msg);
        }
        validated_pw = Some(pw);
    }

    if run_pacman {
        emit(UpdateProgressEvent {
            stage: "Iniciando pacman -Syu…".to_string(),
            percent: 8,
            line: "Ejecutando actualización del sistema (pacman -Syu)…".to_string(),
            done: false,
            ok: true,
            needs_reboot,
            invalid_password: false,
            error: None,
        });
        let mut cmd = Command::new("sudo");
        cmd.args([
            "-S",
            "-p",
            "",
            "pacman",
            "--noconfirm",
            "--color",
            "never",
            "--noprogressbar",
            "-Syu",
        ]);
        if let Err(err) = run_streaming_command(
            cmd,
            validated_pw.as_deref(),
            "Actualizando paquetes…",
            12,
            true,
            Arc::clone(&emit),
        )
        .await
        {
            let msg = format!("Error en pacman -Syu: {err}");
            emit(UpdateProgressEvent {
                stage: "Actualización fallida".to_string(),
                percent: 0,
                line: msg.clone(),
                done: true,
                ok: false,
                needs_reboot,
                invalid_password: false,
                error: Some(msg.clone()),
            });
            return Err(msg);
        }
    }

    if run_aur {
        let helper = if Path::new("/usr/bin/paru").exists() {
            Some("/usr/bin/paru")
        } else if Path::new("/usr/bin/yay").exists() {
            Some("/usr/bin/yay")
        } else {
            None
        };
        if let Some(helper_bin) = helper {
            emit(UpdateProgressEvent {
                stage: "Actualizando paquetes AUR…".to_string(),
                percent: 90,
                line: format!("Ejecutando {} -Sua…", helper_bin),
                done: false,
                ok: true,
                needs_reboot,
                invalid_password: false,
                error: None,
            });
            let mut cmd = Command::new(helper_bin);
            cmd.args(["--noconfirm", "--skipreview", "--color", "never", "-Sua"]);
            if let Err(err) = run_streaming_command(
                cmd,
                None,
                "Actualizando paquetes AUR…",
                90,
                false,
                Arc::clone(&emit),
            )
            .await
            {
                emit(UpdateProgressEvent {
                    stage: "Aviso en AUR".to_string(),
                    percent: 93,
                    line: format!(
                        "No se pudo completar AUR automáticamente ({err}). Usa «Abrir en terminal» si requiere revisión."
                    ),
                    done: false,
                    ok: true,
                    needs_reboot,
                    invalid_password: false,
                    error: None,
                });
            }
        }
    }

    if run_flatpak {
        emit(UpdateProgressEvent {
            stage: "Actualizando Flatpak…".to_string(),
            percent: 94,
            line: "Ejecutando flatpak update -y --noninteractive…".to_string(),
            done: false,
            ok: true,
            needs_reboot,
            invalid_password: false,
            error: None,
        });
        let mut cmd = Command::new("flatpak");
        cmd.args(["update", "-y", "--noninteractive"]);
        if let Err(err) = run_streaming_command(
            cmd,
            None,
            "Actualizando Flatpak…",
            94,
            false,
            Arc::clone(&emit),
        )
        .await
        {
            emit(UpdateProgressEvent {
                stage: "Aviso en Flatpak".to_string(),
                percent: 96,
                line: format!("Flatpak devolvió un aviso: {err}"),
                done: false,
                ok: true,
                needs_reboot,
                invalid_password: false,
                error: None,
            });
        }
    }

    record_last_update_run().await;

    emit(UpdateProgressEvent {
        stage: "Refrescando estado…".to_string(),
        percent: 98,
        line: "Comprobando si quedan paquetes pendientes…".to_string(),
        done: false,
        ok: true,
        needs_reboot,
        invalid_password: false,
        error: None,
    });

    let updated = check_updates_now().await.unwrap_or_else(|_| read_updates_status());
    emit(UpdateProgressEvent {
        stage: if needs_reboot {
            "Listo · reinicio recomendado".to_string()
        } else {
            "Sistema actualizado".to_string()
        },
        percent: 100,
        line: if needs_reboot {
            "Actualización completada. Se actualizaron componentes base; se recomienda reiniciar.".to_string()
        } else {
            "Actualización completada correctamente.".to_string()
        },
        done: true,
        ok: true,
        needs_reboot,
        invalid_password: false,
        error: None,
    });
    Ok(updated)
}

pub async fn launch_cachy_update() -> Result<(), String> {
    let bin = if Path::new("/usr/bin/cachy-update").exists() {
        "cachy-update"
    } else {
        "arch-update"
    };
    std::process::Command::new("setsid")
        .args(["-f", "kitty", "--title", "cachy-update", "-e", bin])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir kitty con {bin}: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_arch_update_lines() {
        let raw = "\nantigravity 2.42.0-2 -> 2.43.1-1\nboost-libs 1.92.0-2.1 -> 1.93.0-1.1\n";
        let pkgs = parse_updates_lines(raw, "pacman");
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].name, "antigravity");
        assert_eq!(pkgs[0].old_ver, "2.42.0-2");
        assert_eq!(pkgs[0].new_ver, "2.43.1-1");
        assert_eq!(pkgs[0].source, "pacman");
    }

    #[test]
    fn reads_updates_status_from_temp_dir() {
        let dir = std::env::temp_dir().join(format!("sane-updates-test-{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        fs::write(
            dir.join("last_updates_check_packages"),
            "linux-cachyos 6.18.1-1 -> 6.18.2-1\n",
        )
        .unwrap();
        fs::write(dir.join("last_updates_check_aur"), "vesktop-git 1.0 -> 1.1\n").unwrap();
        fs::write(dir.join("last_updates_check_flatpak"), "").unwrap();
        fs::write(
            dir.join("last_updates_check_time"),
            "1798185601\n2026-12-25 05:00:01\n",
        )
        .unwrap();
        fs::write(dir.join("last_update_run"), "2026-12-23\n").unwrap();

        let st = read_updates_status_from(&dir);
        assert_eq!(st.total, 2);
        assert_eq!(st.pacman_count, 1);
        assert_eq!(st.aur_count, 1);
        assert_eq!(st.flatpak_count, 0);
        assert_eq!(st.last_checked, "2026-12-25 05:00:01");
        assert_eq!(st.last_run, "2026-12-23");
        assert_eq!(st.packages[0].source, "pacman");
        assert_eq!(st.packages[1].source, "aur");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_packages_requiring_reboot() {
        let normal = vec![PendingPackage {
            name: "brave-bin".into(),
            old_ver: "1".into(),
            new_ver: "2".into(),
            source: "pacman".into(),
        }];
        assert!(!packages_require_reboot(&normal));

        for critical in ["linux-cachyos", "systemd", "glibc", "mesa", "amd-ucode"] {
            let pkgs = vec![PendingPackage {
                name: critical.into(),
                old_ver: "1".into(),
                new_ver: "2".into(),
                source: "pacman".into(),
            }];
            assert!(packages_require_reboot(&pkgs), "expected reboot for {critical}");
        }
    }

    #[test]
    fn parses_pacman_progress_and_strips_ansi() {
        assert_eq!(
            parse_pacman_progress(":: Synchronizing package databases...").map(|x| x.1),
            Some(10)
        );
        assert_eq!(
            parse_pacman_progress("(10/20) upgrading systemd").map(|x| x.1),
            Some(72)
        );
        assert_eq!(
            parse_pacman_progress(":: Running post-transaction hooks...").map(|x| x.1),
            Some(92)
        );
        assert_eq!(strip_ansi("\x1b[1;32mhello\x1b[0m\r"), "hello");
    }
}
