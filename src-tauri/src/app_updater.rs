use crate::config::expand_tilde;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::process::Command;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const MANIFEST_URL: &str =
    "https://github.com/RCarrascoO/sane-console/releases/latest/download/latest.json";
const ALLOWED_URL_PREFIX: &str =
    "https://github.com/RCarrascoO/sane-console/releases/download/";
const RELEASE_TAG_PREFIX: &str = "https://github.com/RCarrascoO/sane-console/releases/tag/";
const UPDATE_PUBKEY: &str = "RWTAFZ7fSEKwezaP+Jya+awc010GqGwWAY5iKdbyyowx4wa9dT0LuCjU";
const CACHE_TTL_SECS: u64 = 6 * 3600;
const MAX_TARBALL_BYTES: u64 = 104_857_600;
const MIN_BINARY_BYTES: u64 = 1_048_576;

static APP_UPDATE_RUNNING: AtomicBool = AtomicBool::new(false);

struct RunningGuard;
impl Drop for RunningGuard {
    fn drop(&mut self) {
        APP_UPDATE_RUNNING.store(false, Ordering::SeqCst);
    }
}

struct StagingGuard(PathBuf);
impl Drop for StagingGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallMode {
    UserLocal,
    DevBuild,
    SystemManaged,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseManifest {
    pub version: String,
    pub tag: String,
    #[serde(default)]
    pub pub_date: String,
    #[serde(default)]
    pub notes: String,
    pub url: String,
    #[serde(default)]
    pub sha256: String,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppUpdateStatus {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub notes: String,
    pub pub_date: String,
    pub release_url: String,
    pub install_mode: InstallMode,
    pub can_self_update: bool,
    pub install_hint: String,
    pub checked_at: u64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateProgressEvent {
    pub stage: String,
    pub percent: u8,
    pub done: bool,
    pub ok: bool,
    pub restarting: bool,
    pub error: Option<String>,
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path() -> PathBuf {
    expand_tilde("~/.local/state/sane-console/app-update-cache.json")
}

fn install_hint(mode: InstallMode) -> String {
    match mode {
        InstallMode::UserLocal => {
            "Instalación de usuario (~/.local): actualización automática disponible.".to_string()
        }
        InstallMode::DevBuild => {
            "Compilación de desarrollo (target/): no se sobrescribe automáticamente.".to_string()
        }
        InstallMode::SystemManaged => {
            "Instalado por paquete del sistema: actualiza con tu gestor de paquetes.".to_string()
        }
    }
}

fn base_status(mode: InstallMode, error: Option<String>) -> AppUpdateStatus {
    AppUpdateStatus {
        current_version: CURRENT_VERSION.to_string(),
        latest_version: CURRENT_VERSION.to_string(),
        update_available: false,
        notes: String::new(),
        pub_date: String::new(),
        release_url: String::new(),
        install_mode: mode,
        can_self_update: mode == InstallMode::UserLocal,
        install_hint: install_hint(mode),
        checked_at: 0,
        error,
    }
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64, Option<String>)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_whitespace) {
        return None;
    }
    let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
    let (core, pre) = match without_v.split_once('-') {
        Some((c, p)) => {
            if p.is_empty() || p.contains('+') {
                return None;
            }
            (c, Some(p.to_string()))
        }
        None => {
            if without_v.contains('+') {
                return None;
            }
            (without_v, None)
        }
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre))
}

fn compare_prerelease(cur: &str, cand: &str) -> std::cmp::Ordering {
    for (a, b) in cur.split('.').zip(cand.split('.')) {
        let ord = match (a.parse::<u64>(), b.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => a.cmp(b),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    cur.split('.').count().cmp(&cand.split('.').count())
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) = (parse_semver(current), parse_semver(candidate)) else {
        return false;
    };
    match (cand.0, cand.1, cand.2).cmp(&(cur.0, cur.1, cur.2)) {
        std::cmp::Ordering::Greater => true,
        std::cmp::Ordering::Less => false,
        std::cmp::Ordering::Equal => match (cur.3.as_deref(), cand.3.as_deref()) {
            (Some(_), None) => true,
            (None, _) => false,
            (Some(a), Some(b)) => compare_prerelease(a, b) == std::cmp::Ordering::Less,
        },
    }
}

pub fn detect_install_mode_from(
    exe_path: &Path,
    home: Option<&Path>,
    dir_writable: bool,
) -> InstallMode {
    let exe_str = exe_path.to_string_lossy();
    if exe_str.contains("/target/release/") || exe_str.contains("/target/debug/") {
        return InstallMode::DevBuild;
    }
    if exe_str.starts_with("/usr/")
        || exe_str.starts_with("/opt/")
        || exe_str.starts_with("/bin/")
        || !dir_writable
    {
        return InstallMode::SystemManaged;
    }
    if let Some(h) = home {
        if exe_path.starts_with(h) && dir_writable {
            return InstallMode::UserLocal;
        }
    }
    InstallMode::UserLocal
}

fn current_exe_resolved() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(fs::canonicalize(&exe).unwrap_or(exe))
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".sane-write-probe-{}", std::process::id()));
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn detect_install_mode() -> InstallMode {
    let Some(exe) = current_exe_resolved() else {
        return InstallMode::SystemManaged;
    };
    let exe_str = exe.to_string_lossy();
    if exe_str.contains("/target/release/") || exe_str.contains("/target/debug/") {
        return InstallMode::DevBuild;
    }
    if exe_str.starts_with("/usr/") || exe_str.starts_with("/opt/") || exe_str.starts_with("/bin/") {
        return InstallMode::SystemManaged;
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let writable = exe.parent().is_some_and(is_dir_writable);
    detect_install_mode_from(&exe, home.as_deref(), writable)
}

pub fn validate_download_url(url: &str, expected_version: &str) -> Result<(), String> {
    let ver = expected_version.trim().strip_prefix('v').unwrap_or(expected_version.trim());
    if ver.is_empty() || parse_semver(ver).is_none() {
        return Err("Versión de release inválida.".to_string());
    }
    if !url.starts_with(ALLOWED_URL_PREFIX) {
        return Err("URL de descarga fuera del repositorio oficial.".to_string());
    }
    if !url.ends_with(".tar.gz") {
        return Err("Formato de paquete de actualización no válido.".to_string());
    }
    if url.contains("..")
        || url.contains('?')
        || url.contains('#')
        || url.contains('@')
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("URL de descarga contiene caracteres no permitidos.".to_string());
    }
    let vtag = format!("v{ver}");
    if !url.contains(&vtag) && !url.contains(ver) {
        return Err("La URL de descarga no coincide con la versión esperada.".to_string());
    }
    Ok(())
}

pub fn verify_tarball_signature(
    data: &[u8],
    signature_str: &str,
    expected_version: &str,
    pubkey_b64: &str,
) -> Result<(), String> {
    let ver = expected_version.trim().strip_prefix('v').unwrap_or(expected_version.trim());
    let pk = PublicKey::from_base64(pubkey_b64)
        .map_err(|e| format!("Clave pública de actualización inválida: {e}"))?;
    let sig = Signature::decode(signature_str)
        .map_err(|e| format!("Firma de actualización inválida: {e}"))?;
    pk.verify(data, &sig, false)
        .map_err(|e| format!("La firma criptográfica no es válida: {e}"))?;
    let expected_comment = format!("sane-console v{ver} linux-x86_64");
    if !sig.trusted_comment().contains(&expected_comment) {
        return Err("El comentario firmado no coincide con la versión esperada.".to_string());
    }
    Ok(())
}

pub fn validate_tar_entries(listing: &str) -> Result<(), String> {
    for raw_line in listing.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.contains('\0') {
            return Err("El archivo de actualización contiene una ruta nula.".to_string());
        }
        if trimmed.starts_with('/') {
            return Err(format!("Ruta absoluta no permitida en tarball: {trimmed}"));
        }
        let norm = trimmed.strip_prefix("./").unwrap_or(trimmed);
        if norm.is_empty() || norm == "." {
            continue;
        }
        if norm.split('/').any(|part| part == "..") {
            return Err(format!("Path traversal detectado en tarball: {trimmed}"));
        }
        let allowed = norm == "bin"
            || norm == "bin/"
            || norm == "bin/sane-console"
            || norm == "share"
            || norm == "share/"
            || norm.starts_with("share/");
        if !allowed {
            return Err(format!("Entrada inesperada en tarball: {trimmed}"));
        }
    }
    Ok(())
}

fn write_cache(status: &AppUpdateStatus) {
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
    let tmp = parent.join("app-update-cache.json.tmp");
    if fs::write(&tmp, json).is_ok() {
        let _ = fs::rename(&tmp, &path);
    }
}

pub fn read_cached_status() -> AppUpdateStatus {
    let mode = detect_install_mode();
    if let Ok(raw) = fs::read_to_string(cache_path()) {
        if let Ok(mut st) = serde_json::from_str::<AppUpdateStatus>(&raw) {
            if st.current_version == CURRENT_VERSION {
                st.install_mode = mode;
                st.can_self_update = mode == InstallMode::UserLocal;
                st.install_hint = install_hint(mode);
                return st;
            }
        }
    }
    base_status(mode, None)
}

async fn fetch_manifest() -> Result<ReleaseManifest, String> {
    let ua = format!("sane-console/{CURRENT_VERSION}");
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "10",
            "--connect-timeout",
            "5",
            "-A",
            &ua,
            MANIFEST_URL,
        ])
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !out.status.success() {
        return Err("No se pudo consultar la última versión en GitHub.".to_string());
    }
    serde_json::from_slice::<ReleaseManifest>(&out.stdout)
        .map_err(|e| format!("Manifiesto de release inválido: {e}"))
}

pub async fn check_app_update(force: bool) -> AppUpdateStatus {
    let mode = detect_install_mode();
    let cached = read_cached_status();
    let now = now_unix();
    if !force
        && cached.checked_at > 0
        && cached.error.is_none()
        && now.saturating_sub(cached.checked_at) < CACHE_TTL_SECS
    {
        return cached;
    }

    match fetch_manifest().await {
        Ok(manifest) => {
            let ver = manifest
                .version
                .trim()
                .strip_prefix('v')
                .unwrap_or(manifest.version.trim())
                .to_string();
            let update_available = is_newer_version(CURRENT_VERSION, &ver);
            let status = AppUpdateStatus {
                current_version: CURRENT_VERSION.to_string(),
                latest_version: if ver.is_empty() {
                    CURRENT_VERSION.to_string()
                } else {
                    ver
                },
                update_available,
                notes: manifest.notes,
                pub_date: manifest.pub_date,
                release_url: format!("{RELEASE_TAG_PREFIX}{}", manifest.tag),
                install_mode: mode,
                can_self_update: mode == InstallMode::UserLocal,
                install_hint: install_hint(mode),
                checked_at: now,
                error: None,
            };
            write_cache(&status);
            status
        }
        Err(err) => {
            let mut st = base_status(mode, Some(err));
            st.checked_at = now;
            st
        }
    }
}

fn atomic_install_file(src: &Path, dest: &Path, unix_mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let parent = dest
        .parent()
        .ok_or_else(|| format!("Destino inválido: {}", dest.display()))?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("No se pudo crear {}: {e}", parent.display()))?;
    let name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("Nombre de archivo inválido: {}", dest.display()))?;
    let tmp = parent.join(format!("{name}.new.{}", std::process::id()));
    if let Err(e) = fs::copy(src, &tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("No se pudo copiar hacia {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::set_permissions(&tmp, fs::Permissions::from_mode(unix_mode)) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("No se pudo ajustar permisos de {}: {e}", tmp.display()));
    }
    if let Err(e) = fs::rename(&tmp, dest) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("No se pudo reemplazar {}: {e}", dest.display()));
    }
    Ok(())
}

async fn verify_sha256_file(path: &Path, expected_hex: &str) -> Result<(), String> {
    let out = Command::new("sha256sum")
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .await
        .map_err(|e| format!("No se pudo ejecutar sha256sum: {e}"))?;
    if !out.status.success() {
        return Err("Error calculando SHA-256 del paquete.".to_string());
    }
    let actual = String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if actual != expected_hex.trim().to_ascii_lowercase() {
        return Err("El hash SHA-256 del paquete no coincide.".to_string());
    }
    Ok(())
}

pub async fn install_app_update<F>(emit: F) -> Result<(String, PathBuf), String>
where
    F: Fn(AppUpdateProgressEvent) + Send + Sync + 'static,
{
    if APP_UPDATE_RUNNING.swap(true, Ordering::SeqCst) {
        return Err("Ya hay una actualización de sane-console en curso.".to_string());
    }
    let _running = RunningGuard;

    let report = |stage: &str, percent: u8| {
        emit(AppUpdateProgressEvent {
            stage: stage.to_string(),
            percent,
            done: false,
            ok: true,
            restarting: false,
            error: None,
        });
    };

    let mode = detect_install_mode();
    if mode != InstallMode::UserLocal {
        let msg = install_hint(mode);
        emit(AppUpdateProgressEvent {
            stage: "Actualización no permitida".to_string(),
            percent: 0,
            done: true,
            ok: false,
            restarting: false,
            error: Some(msg.clone()),
        });
        return Err(msg);
    }

    let result: Result<(String, PathBuf), String> = async {
        report("Consultando última release…", 8);
        let manifest = fetch_manifest().await?;
        let version = manifest
            .version
            .trim()
            .strip_prefix('v')
            .unwrap_or(manifest.version.trim())
            .to_string();
        if !is_newer_version(CURRENT_VERSION, &version) {
            return Err("Ya tienes la versión más reciente instalada.".to_string());
        }
        validate_download_url(&manifest.url, &version)?;

        let exe_path = current_exe_resolved()
            .ok_or_else(|| "No se pudo resolver la ruta del binario actual.".to_string())?;
        let prefix = match exe_path.parent() {
            Some(bin_dir) if bin_dir.file_name().is_some_and(|n| n == "bin") => bin_dir
                .parent()
                .map(PathBuf::from)
                .unwrap_or_else(|| expand_tilde("~/.local")),
            _ => expand_tilde("~/.local"),
        };

        let staging_dir = expand_tilde("~/.local/share/sane-console")
            .join(format!(".update-staging-{}", std::process::id()));
        if staging_dir.exists() {
            let _ = fs::remove_dir_all(&staging_dir);
        }
        fs::create_dir_all(&staging_dir)
            .map_err(|e| format!("No se pudo crear carpeta temporal: {e}"))?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&staging_dir, fs::Permissions::from_mode(0o700));
        }
        let _staging_guard = StagingGuard(staging_dir.clone());

        let tarball = staging_dir.join("release.tar.gz");
        let extract_dir = staging_dir.join("extract");
        fs::create_dir_all(&extract_dir)
            .map_err(|e| format!("No se pudo crear carpeta de extracción: {e}"))?;

        report(&format!("Descargando v{version}…"), 22);
        let max_size = MAX_TARBALL_BYTES.to_string();
        let ua = format!("sane-console/{CURRENT_VERSION}");
        let dl = Command::new("curl")
            .args([
                "-fsSL",
                "--proto",
                "=https",
                "--tlsv1.2",
                "--max-time",
                "120",
                "--max-filesize",
                &max_size,
                "-A",
                &ua,
                "-o",
            ])
            .arg(&tarball)
            .arg(&manifest.url)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|e| format!("Error descargando paquete: {e}"))?;
        if !dl.status.success() {
            return Err("Falló la descarga del paquete de actualización.".to_string());
        }

        report("Verificando firma criptográfica…", 52);
        let meta = fs::metadata(&tarball)
            .map_err(|e| format!("No se pudo leer tamaño del paquete: {e}"))?;
        if meta.len() > MAX_TARBALL_BYTES {
            return Err("El paquete excede el tamaño máximo permitido.".to_string());
        }
        let bytes = fs::read(&tarball)
            .map_err(|e| format!("No se pudo leer el paquete descargado: {e}"))?;
        verify_tarball_signature(&bytes, &manifest.signature, &version, UPDATE_PUBKEY)?;

        if !manifest.sha256.trim().is_empty() {
            verify_sha256_file(&tarball, &manifest.sha256).await?;
        }

        report("Verificando contenido del paquete…", 68);
        let list_out = Command::new("tar")
            .args(["-tzf"])
            .arg(&tarball)
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|e| format!("No se pudo inspeccionar tarball: {e}"))?;
        if !list_out.status.success() {
            return Err("El tarball de actualización está dañado.".to_string());
        }
        validate_tar_entries(&String::from_utf8_lossy(&list_out.stdout))?;

        let ext_out = Command::new("tar")
            .args(["-xzf"])
            .arg(&tarball)
            .arg("-C")
            .arg(&extract_dir)
            .args(["--no-same-owner", "--no-same-permissions"])
            .stdin(Stdio::null())
            .output()
            .await
            .map_err(|e| format!("No se pudo extraer tarball: {e}"))?;
        if !ext_out.status.success() {
            return Err("Falló la extracción del paquete de actualización.".to_string());
        }

        let new_bin = extract_dir.join("bin/sane-console");
        let bin_meta = fs::symlink_metadata(&new_bin)
            .map_err(|_| "El paquete no contiene bin/sane-console.".to_string())?;
        if bin_meta.file_type().is_symlink() || !bin_meta.is_file() || bin_meta.len() < MIN_BINARY_BYTES {
            return Err("El binario de actualización no es válido.".to_string());
        }
        let mut magic = [0u8; 4];
        fs::File::open(&new_bin)
            .and_then(|mut f| f.read_exact(&mut magic))
            .map_err(|e| format!("No se pudo leer cabecera ELF: {e}"))?;
        if &magic != b"\x7fELF" {
            return Err("El archivo descargado no es un binario ELF válido.".to_string());
        }

        report("Instalando actualización…", 86);
        let assets = [
            ("share/sane-console/overlay/shell.qml", 0o644),
            ("share/sane-console/config.example.toml", 0o644),
            ("share/sane-console/scripts/ds4-clone-connect.sh", 0o755),
            ("share/icons/hicolor/scalable/apps/sane-console.svg", 0o644),
        ];
        for (rel, unix_mode) in assets {
            let src = extract_dir.join(rel);
            if src.is_file() {
                let dest = prefix.join(rel);
                atomic_install_file(&src, &dest, unix_mode)?;
            }
        }
        atomic_install_file(&new_bin, &exe_path, 0o755)?;

        let _ = fs::remove_file(cache_path());
        Ok((version, exe_path))
    }
    .await;

    match result {
        Ok((ver, exe)) => {
            emit(AppUpdateProgressEvent {
                stage: "Reiniciando…".to_string(),
                percent: 100,
                done: true,
                ok: true,
                restarting: true,
                error: None,
            });
            Ok((ver, exe))
        }
        Err(err) => {
            emit(AppUpdateProgressEvent {
                stage: "Error al actualizar".to_string(),
                percent: 0,
                done: true,
                ok: false,
                restarting: false,
                error: Some(err.clone()),
            });
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_SIG: &str = "\
untrusted comment: signature from minisign secret key
RUTAFZ7fSEKwezgiAu828DeXitbE2SLsE4OPPAKQT2b5HmRWvj3anF2ogaxhXZx9mo8/T+VtKjwtoCXC7ULdKxHPx3G0RRpkRwo=
trusted comment: sane-console v9.9.9 linux-x86_64
1yGKUVY7nMR5caLBJy1Xiilve44uExLTs7Skli1QKr82sFrwkVskYDAy+sIGy/QzKQtEHtInsUoTS1sdVWGAAg==
";

    #[test]
    fn semver_comparisons() {
        assert!(is_newer_version("2.0.0", "2.0.1"));
        assert!(is_newer_version("2.0.0", "v2.1.0"));
        assert!(is_newer_version("2.0.0-rc.1", "2.0.0"));
        assert!(is_newer_version("2.0.0-rc.1", "2.0.0-rc.2"));
        assert!(!is_newer_version("2.0.0", "2.0.0"));
        assert!(!is_newer_version("2.1.0", "2.0.9"));
        assert!(!is_newer_version("2.0.0", "2.0.0-rc.1"));
        assert!(!is_newer_version("2.0.0", "invalid"));
        assert!(!is_newer_version("2.0.0", "2.0"));
        assert!(!is_newer_version("2.0.0", "2.0 .1"));
        assert!(is_newer_version("2.0.0", " 2.0.1 "));
    }

    #[test]
    fn detect_install_mode_cases() {
        let home = Path::new("/home/tester");
        assert_eq!(
            detect_install_mode_from(
                Path::new("/home/tester/src/sane-console/src-tauri/target/release/sane-console"),
                Some(home),
                true,
            ),
            InstallMode::DevBuild
        );
        assert_eq!(
            detect_install_mode_from(
                Path::new("/home/tester/src/sane-console/src-tauri/target/debug/sane-console"),
                Some(home),
                true,
            ),
            InstallMode::DevBuild
        );
        assert_eq!(
            detect_install_mode_from(
                Path::new("/home/tester/.local/bin/sane-console"),
                Some(home),
                true,
            ),
            InstallMode::UserLocal
        );
        assert_eq!(
            detect_install_mode_from(
                Path::new("/usr/bin/sane-console"),
                Some(home),
                true,
            ),
            InstallMode::SystemManaged
        );
        assert_eq!(
            detect_install_mode_from(
                Path::new("/home/tester/.local/bin/sane-console"),
                Some(home),
                false,
            ),
            InstallMode::SystemManaged
        );
    }

    #[test]
    fn validate_download_url_cases() {
        let ok_url = "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/sane-console-v2.1.0-linux-x86_64.tar.gz";
        assert!(validate_download_url(ok_url, "2.1.0").is_ok());
        assert!(validate_download_url(
            "https://evil.example/RCarrascoO/sane-console/releases/download/v2.1.0/a.tar.gz",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/../evil.tar.gz",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/a.tar.gz?foo=1",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/a.tar.gz#x",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/a@b.tar.gz",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.0.0/sane-console-v2.0.0-linux-x86_64.tar.gz",
            "2.1.0"
        )
        .is_err());
        assert!(validate_download_url(
            "https://github.com/RCarrascoO/sane-console/releases/download/v2.1.0/sane-console.zip",
            "2.1.0"
        )
        .is_err());
    }

    #[test]
    fn validate_tar_entries_cases() {
        let valid = "./\n./bin/\n./bin/sane-console\nshare/sane-console/overlay/shell.qml\nshare/icons/hicolor/scalable/apps/sane-console.svg\n";
        assert!(validate_tar_entries(valid).is_ok());
        assert!(validate_tar_entries("../evil\n").is_err());
        assert!(validate_tar_entries("share/../../etc/passwd\n").is_err());
        assert!(validate_tar_entries("/etc/passwd\n").is_err());
        assert!(validate_tar_entries("foo/bar\n").is_err());
    }

    #[test]
    fn verify_real_minisign_signature() {
        let data = b"sane-console-test-payload\n";
        assert!(verify_tarball_signature(data, TEST_SIG, "9.9.9", UPDATE_PUBKEY).is_ok());
        assert!(verify_tarball_signature(b"tampered-payload\n", TEST_SIG, "9.9.9", UPDATE_PUBKEY).is_err());
        assert!(verify_tarball_signature(data, TEST_SIG, "9.9.8", UPDATE_PUBKEY).is_err());
        assert!(verify_tarball_signature(data, "bad sig", "9.9.9", UPDATE_PUBKEY).is_err());
        let other_pk = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        assert!(verify_tarball_signature(data, TEST_SIG, "9.9.9", other_pk).is_err());
    }
}
