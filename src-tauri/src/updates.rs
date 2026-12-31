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
    #[serde(default)]
    pub available: bool,
    #[serde(default)]
    pub backend: String,
    #[serde(default)]
    pub backend_label: String,
    #[serde(default)]
    pub system_count: usize,
    #[serde(default)]
    pub needs_sudo: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateBackend {
    ArchUpdate,
    Pacman,
    Apt,
    Dnf,
    FlatpakOnly,
    Unsupported,
}

impl UpdateBackend {
    fn id(self) -> &'static str {
        match self {
            Self::ArchUpdate => "arch-update",
            Self::Pacman => "pacman",
            Self::Apt => "apt",
            Self::Dnf => "dnf",
            Self::FlatpakOnly => "flatpak",
            Self::Unsupported => "unsupported",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::ArchUpdate => "Arch / CachyOS",
            Self::Pacman => "Pacman",
            Self::Apt => "APT (Debian/Ubuntu)",
            Self::Dnf => "DNF (Fedora)",
            Self::FlatpakOnly => "Flatpak",
            Self::Unsupported => "No soportado",
        }
    }
}

/// Backend según qué gestores existen; orden de prioridad fijo y testeable.
pub fn detect_update_backend_from(
    has_cachy_update: bool,
    has_arch_update: bool,
    has_pacman: bool,
    has_apt: bool,
    has_dnf: bool,
    has_flatpak: bool,
) -> UpdateBackend {
    if has_cachy_update || has_arch_update {
        UpdateBackend::ArchUpdate
    } else if has_pacman {
        UpdateBackend::Pacman
    } else if has_apt {
        UpdateBackend::Apt
    } else if has_dnf {
        UpdateBackend::Dnf
    } else if has_flatpak {
        UpdateBackend::FlatpakOnly
    } else {
        UpdateBackend::Unsupported
    }
}

fn has_bin(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(name).is_file())
}

pub fn detect_update_backend() -> UpdateBackend {
    detect_update_backend_from(
        has_bin("cachy-update"),
        has_bin("arch-update"),
        has_bin("pacman"),
        has_bin("apt"),
        has_bin("dnf5") || has_bin("dnf"),
        has_bin("flatpak"),
    )
}

fn empty_status(backend: UpdateBackend) -> UpdatesStatus {
    UpdatesStatus {
        available: backend != UpdateBackend::Unsupported,
        backend: backend.id().to_string(),
        backend_label: backend.label().to_string(),
        ..Default::default()
    }
}

fn now_string() -> String {
    std::process::Command::new("date")
        .args(["+%Y-%m-%d %H:%M:%S"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

fn build_status(
    backend: UpdateBackend,
    system: Vec<PendingPackage>,
    aur: Vec<PendingPackage>,
    flatpak: Vec<PendingPackage>,
) -> UpdatesStatus {
    let pacman_count = system.len();
    let aur_count = aur.len();
    let flatpak_count = flatpak.len();
    let total = pacman_count + aur_count + flatpak_count;
    let mut packages = system;
    packages.extend(aur);
    packages.extend(flatpak);
    UpdatesStatus {
        total,
        pacman_count,
        aur_count,
        flatpak_count,
        last_checked: now_string(),
        available: backend != UpdateBackend::Unsupported,
        backend: backend.id().to_string(),
        backend_label: backend.label().to_string(),
        system_count: pacman_count,
        needs_sudo: pacman_count > 0 || aur_count > 0,
        packages,
        ..Default::default()
    }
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

/// Parsea `apt list --upgradable` (`pkg/suite version arch [upgradable from: old]`).
pub fn parse_apt_upgradable(raw: &str) -> Vec<PendingPackage> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Listing") {
            continue;
        }
        let mut tokens = trimmed.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        if !first.contains('/') {
            continue;
        }
        let name = first.split('/').next().unwrap_or(first).to_string();
        let new_ver = tokens.next().unwrap_or("").to_string();
        if name.is_empty() || new_ver.is_empty() {
            continue;
        }
        let old_ver = trimmed
            .split("from:")
            .nth(1)
            .and_then(|s| s.split(']').next())
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        out.push(PendingPackage {
            name,
            old_ver,
            new_ver,
            source: "apt".to_string(),
        });
    }
    out
}

/// Parsea `dnf check-update` (`nombre[.arch] version repo`), ignorando cabeceras.
pub fn parse_dnf_check_update(raw: &str) -> Vec<PendingPackage> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("Last metadata") || trimmed.starts_with('[') {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("obsoleting") || lower.starts_with("name") {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if tokens.len() < 3 || tokens[1] == "Arch" || tokens[1] == "Version" {
            continue;
        }
        out.push(PendingPackage {
            name: tokens[0].to_string(),
            old_ver: String::new(),
            new_ver: tokens[1].to_string(),
            source: "dnf".to_string(),
        });
    }
    out
}

/// Parsea la salida tabular `app_id<TAB>version` de `flatpak remote-ls --updates`.
pub fn parse_flatpak_updates(raw: &str) -> Vec<PendingPackage> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tokens: Vec<&str> = if trimmed.contains('\t') {
            trimmed.split('\t').map(str::trim).filter(|s| !s.is_empty()).collect()
        } else {
            trimmed.split_whitespace().collect()
        };
        if tokens.len() < 2 || tokens[0].eq_ignore_ascii_case("application") {
            continue;
        }
        out.push(PendingPackage {
            name: tokens[0].to_string(),
            old_ver: String::new(),
            new_ver: tokens[1].to_string(),
            source: "flatpak".to_string(),
        });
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
            || n.starts_with("linux-image-")
            || n == "libc6"
            || n == "kernel"
            || n.starts_with("kernel-core")
            || n.starts_with("kernel-modules")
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
        available: true,
        backend: "arch-update".to_string(),
        backend_label: "Arch / CachyOS".to_string(),
        system_count: pacman_count,
        needs_sudo: pacman_count > 0 || aur_count > 0,
    }
}

fn cache_path() -> PathBuf {
    expand_tilde("~/.local/state/sane-console/updates-cache.json")
}

fn write_updates_cache(status: &UpdatesStatus) {
    let path = cache_path();
    let Some(parent) = path.parent() else {
        return;
    };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(json) = serde_json::to_string_pretty(status) else {
        return;
    };
    let tmp = parent.join("updates-cache.json.tmp");
    if fs::write(&tmp, json).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

pub fn read_updates_status() -> UpdatesStatus {
    let backend = detect_update_backend();
    if backend == UpdateBackend::ArchUpdate {
        return read_updates_status_from(&state_dir());
    }
    if let Ok(raw) = fs::read_to_string(cache_path()) {
        if let Ok(mut st) = serde_json::from_str::<UpdatesStatus>(&raw) {
            if st.backend.is_empty() {
                let empty = empty_status(backend);
                st.available = empty.available;
                st.backend = empty.backend;
                st.backend_label = empty.backend_label;
            }
            if st.backend_label.is_empty() {
                st.backend_label = match st.backend.as_str() {
                    "pacman" => "Pacman".to_string(),
                    "apt" => "APT (Debian/Ubuntu)".to_string(),
                    "dnf" => "DNF (Fedora)".to_string(),
                    "flatpak" => "Flatpak".to_string(),
                    _ => "No soportado".to_string(),
                };
            }
            return st;
        }
    }
    empty_status(backend)
}

async fn run_capture(mut cmd: Command) -> Option<(Option<i32>, String)> {
    cmd.stdin(Stdio::null());
    let out = tokio::time::timeout(Duration::from_secs(60), cmd.output()).await;
    let out = out.ok()?.ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some((out.status.code(), text))
}

async fn flatpak_pending() -> Vec<PendingPackage> {
    if !has_bin("flatpak") {
        return Vec::new();
    }
    let mut cmd = Command::new("flatpak");
    cmd.args(["remote-ls", "--updates", "--columns=application,version"]);
    match run_capture(cmd).await {
        Some((_, text)) => parse_flatpak_updates(&text),
        None => Vec::new(),
    }
}

pub async fn check_updates_now() -> Result<UpdatesStatus, String> {
    let backend = detect_update_backend();
    match backend {
        UpdateBackend::ArchUpdate => {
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
        UpdateBackend::Unsupported => Ok(empty_status(backend)),
        UpdateBackend::Pacman => {
            let mut system = Vec::new();
            if let Some((code, text)) = run_capture(Command::new("checkupdates")).await {
                // `checkupdates` sale con 2 cuando no hay paquetes pendientes.
                if matches!(code, Some(0) | Some(2)) {
                    for line in text.lines() {
                        let tokens: Vec<&str> = line.split_whitespace().collect();
                        if tokens.len() >= 2 {
                            system.push(PendingPackage {
                                name: tokens[0].to_string(),
                                old_ver: String::new(),
                                new_ver: tokens[1].to_string(),
                                source: "pacman".to_string(),
                            });
                        }
                    }
                }
            }
            let mut aur = Vec::new();
            let helper = if has_bin("paru") {
                Some("paru")
            } else if has_bin("yay") {
                Some("yay")
            } else {
                None
            };
            if let Some(helper) = helper {
                if let Some((_, text)) = { let mut c = Command::new(helper); c.arg("-Qua"); run_capture(c) }.await {
                    aur = parse_updates_lines(&text, "aur");
                }
            }
            let flatpak = flatpak_pending().await;
            let status = build_status(backend, system, aur, flatpak);
            write_updates_cache(&status);
            Ok(status)
        }
        UpdateBackend::Apt => {
            let mut system = Vec::new();
            if let Some((_, text)) =
                { let mut c = Command::new("apt"); c.args(["list", "--upgradable"]); run_capture(c) }.await
            {
                system = parse_apt_upgradable(&text);
            }
            let flatpak = flatpak_pending().await;
            let status = build_status(backend, system, Vec::new(), flatpak);
            write_updates_cache(&status);
            Ok(status)
        }
        UpdateBackend::Dnf => {
            let dnf_bin = if has_bin("dnf5") { "dnf5" } else { "dnf" };
            let mut system = Vec::new();
            if let Some((code, text)) =
                { let mut c = Command::new(dnf_bin); c.args(["check-update", "-q"]); run_capture(c) }.await
            {
                // `dnf check-update` sale con 100 cuando sí hay actualizaciones.
                if matches!(code, Some(0) | Some(100)) {
                    system = parse_dnf_check_update(&text);
                }
            }
            let flatpak = flatpak_pending().await;
            let status = build_status(backend, system, Vec::new(), flatpak);
            write_updates_cache(&status);
            Ok(status)
        }
        UpdateBackend::FlatpakOnly => {
            let flatpak = flatpak_pending().await;
            let status = build_status(backend, Vec::new(), Vec::new(), flatpak);
            write_updates_cache(&status);
            Ok(status)
        }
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

    let backend = detect_update_backend();
    if backend == UpdateBackend::Unsupported {
        return Err("Gestor de paquetes no soportado en esta distro".to_string());
    }

    let initial = read_updates_status();
    let needs_reboot = packages_require_reboot(&initial.packages);
    let has_apt = initial.packages.iter().any(|p| p.source == "apt");
    let has_dnf = initial.packages.iter().any(|p| p.source == "dnf");
    let run_pacman = matches!(backend, UpdateBackend::ArchUpdate | UpdateBackend::Pacman)
        && (initial.pacman_count > 0
            || (initial.aur_count == 0 && initial.flatpak_count == 0));
    let run_aur = matches!(backend, UpdateBackend::ArchUpdate | UpdateBackend::Pacman)
        && initial.aur_count > 0;
    let run_apt = backend == UpdateBackend::Apt
        && (has_apt || initial.pacman_count > 0 || initial.total == 0);
    let run_dnf = backend == UpdateBackend::Dnf
        && (has_dnf || initial.pacman_count > 0 || initial.total == 0);
    let run_flatpak = backend == UpdateBackend::FlatpakOnly || initial.flatpak_count > 0;

    let mut validated_pw: Option<String> = None;
    if (run_pacman || run_aur || run_apt || run_dnf) && needs_sudo_password().await {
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

    if run_apt {
        emit(UpdateProgressEvent {
            stage: "Actualizando paquetes (apt)…".to_string(),
            percent: 8,
            line: "Ejecutando apt-get update && apt-get upgrade…".to_string(),
            done: false,
            ok: true,
            needs_reboot,
            invalid_password: false,
            error: None,
        });
        let apt_cmds: Vec<Vec<&str>> = vec![
            vec![
                "-S",
                "-p",
                "",
                "env",
                "DEBIAN_FRONTEND=noninteractive",
                "apt-get",
                "update",
            ],
            vec![
                "-S",
                "-p",
                "",
                "env",
                "DEBIAN_FRONTEND=noninteractive",
                "apt-get",
                "upgrade",
                "-y",
                "-o",
                "Dpkg::Options::=--force-confdef",
                "-o",
                "Dpkg::Options::=--force-confold",
            ],
        ];
        for args in apt_cmds {
            let mut cmd = Command::new("sudo");
            cmd.args(&args);
            if let Err(err) = run_streaming_command(
                cmd,
                validated_pw.as_deref(),
                "Actualizando paquetes…",
                12,
                false,
                Arc::clone(&emit),
            )
            .await
            {
                let msg = format!("Error en apt: {err}");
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
    }

    if run_dnf {
        emit(UpdateProgressEvent {
            stage: "Actualizando paquetes (dnf)…".to_string(),
            percent: 8,
            line: "Ejecutando dnf upgrade…".to_string(),
            done: false,
            ok: true,
            needs_reboot,
            invalid_password: false,
            error: None,
        });
        let dnf_bin = if has_bin("dnf5") { "dnf5" } else { "dnf" };
        let mut cmd = Command::new("sudo");
        cmd.args(["-S", "-p", "", dnf_bin, "upgrade", "-y"]);
        if let Err(err) = run_streaming_command(
            cmd,
            validated_pw.as_deref(),
            "Actualizando paquetes…",
            12,
            false,
            Arc::clone(&emit),
        )
        .await
        {
            let msg = format!("Error en dnf upgrade: {err}");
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

pub async fn launch_terminal_update() -> Result<(), String> {
    let backend = detect_update_backend();
    let shell_cmd = match backend {
        UpdateBackend::ArchUpdate => {
            if Path::new("/usr/bin/cachy-update").exists() {
                "cachy-update".to_string()
            } else {
                "arch-update".to_string()
            }
        }
        UpdateBackend::Pacman => "sudo pacman -Syu".to_string(),
        UpdateBackend::Apt => "sudo apt update && sudo apt upgrade".to_string(),
        UpdateBackend::Dnf => {
            if has_bin("dnf5") {
                "sudo dnf5 upgrade".to_string()
            } else {
                "sudo dnf upgrade".to_string()
            }
        }
        UpdateBackend::FlatpakOnly => "flatpak update".to_string(),
        UpdateBackend::Unsupported => {
            return Err("Gestor de paquetes no soportado en esta distro".to_string())
        }
    };

    let candidates = [
        "kitty",
        "foot",
        "alacritty",
        "ghostty",
        "wezterm",
        "konsole",
        "gnome-terminal",
        "xfce4-terminal",
        "xterm",
    ];
    let terminal = match std::env::var("TERMINAL") {
        Ok(t) if !t.trim().is_empty() => t.trim().to_string(),
        _ => candidates
            .iter()
            .find(|name| has_bin(name))
            .map(|name| name.to_string())
            .ok_or_else(|| "No se encontró una terminal disponible".to_string())?,
    };
    let term_name = Path::new(&terminal)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&terminal)
        .to_string();

    let mut args: Vec<String> = vec!["-f".to_string(), terminal.clone()];
    match term_name.as_str() {
        "gnome-terminal" => {
            args.push("--".to_string());
        }
        "xfce4-terminal" | "xterm" | "kitty" | "alacritty" | "ghostty" | "konsole" => {
            args.push("-e".to_string());
        }
        "foot" => {}
        "wezterm" => {
            args.push("start".to_string());
            args.push("--".to_string());
        }
        _ => {
            args.push("-e".to_string());
        }
    }
    args.push("bash".to_string());
    args.push("-c".to_string());
    args.push(shell_cmd);

    std::process::Command::new("setsid")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("No se pudo abrir {term_name} para actualizar: {e}"))?;
    Ok(())
}

pub async fn launch_cachy_update() -> Result<(), String> {
    launch_terminal_update().await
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

        for (critical, source) in [
            ("linux-image-6.8.0-generic", "apt"),
            ("libc6", "apt"),
            ("kernel", "dnf"),
            ("kernel-core", "dnf"),
            ("kernel-modules-extra", "dnf"),
        ] {
            let pkgs = vec![PendingPackage {
                name: critical.into(),
                old_ver: "1".into(),
                new_ver: "2".into(),
                source: source.into(),
            }];
            assert!(packages_require_reboot(&pkgs), "expected reboot for {critical}");
        }
    }

    #[test]
    fn detect_update_backend_from_priorities() {
        assert_eq!(
            detect_update_backend_from(true, false, true, true, true, true),
            UpdateBackend::ArchUpdate
        );
        assert_eq!(
            detect_update_backend_from(false, true, false, false, false, false),
            UpdateBackend::ArchUpdate
        );
        assert_eq!(
            detect_update_backend_from(false, false, true, true, true, true),
            UpdateBackend::Pacman
        );
        assert_eq!(
            detect_update_backend_from(false, false, false, true, true, true),
            UpdateBackend::Apt
        );
        assert_eq!(
            detect_update_backend_from(false, false, false, false, true, true),
            UpdateBackend::Dnf
        );
        assert_eq!(
            detect_update_backend_from(false, false, false, false, false, true),
            UpdateBackend::FlatpakOnly
        );
        assert_eq!(
            detect_update_backend_from(false, false, false, false, false, false),
            UpdateBackend::Unsupported
        );
    }

    #[test]
    fn parses_apt_upgradable_lines() {
        let raw = "Listing... Done\npkg/jammy-updates 1.2.3 amd64 [upgradable from: 1.2.2]\nlibfoo/stable 2.0 amd64 [upgradable from: 1.0]\n";
        let pkgs = parse_apt_upgradable(raw);
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].name, "pkg");
        assert_eq!(pkgs[0].old_ver, "1.2.2");
        assert_eq!(pkgs[0].new_ver, "1.2.3");
        assert_eq!(pkgs[0].source, "apt");
        assert_eq!(pkgs[1].name, "libfoo");
    }

    #[test]
    fn parses_dnf_check_update_lines() {
        let raw = "\nLast metadata expiration check: 0:10:00 ago.\nkernel-core.x86_64 6.9.3-200.fc40 updates\nvim-enhanced.x86_64 9.1.1234-1.fc40 fedora\nObsoleting Packages\n";
        let pkgs = parse_dnf_check_update(raw);
        assert_eq!(pkgs.len(), 2);
        assert!(pkgs[0].name.starts_with("kernel-core"));
        assert_eq!(pkgs[0].new_ver, "6.9.3-200.fc40");
        assert_eq!(pkgs[0].source, "dnf");
        assert_eq!(pkgs[1].new_ver, "9.1.1234-1.fc40");
    }

    #[test]
    fn parses_flatpak_update_columns() {
        let raw = "org.mozilla.firefox\t128.0.0\ncom.spotify.Client\t1.2.5\n";
        let pkgs = parse_flatpak_updates(raw);
        assert_eq!(pkgs.len(), 2);
        assert_eq!(pkgs[0].name, "org.mozilla.firefox");
        assert_eq!(pkgs[0].new_ver, "128.0.0");
        assert_eq!(pkgs[0].source, "flatpak");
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
