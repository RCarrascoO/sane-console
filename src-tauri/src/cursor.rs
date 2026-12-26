use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::Duration;

/// Estado compartido entre el hilo de `gilrs` y el bucle que mueve el ratón
/// mediante `ydotool`. Los ejes se guardan escalados en `-1000..=1000`.
pub struct CursorController {
    pub active: Arc<AtomicBool>,
    pub left_x: Arc<AtomicI32>,
    pub left_y: Arc<AtomicI32>,
    pub right_y: Arc<AtomicI32>,
    wake: Arc<(Mutex<bool>, Condvar)>,
}

impl CursorController {
    pub fn new() -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
            left_x: Arc::new(AtomicI32::new(0)),
            left_y: Arc::new(AtomicI32::new(0)),
            right_y: Arc::new(AtomicI32::new(0)),
            wake: Arc::new((Mutex::new(false), Condvar::new())),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.active.store(enabled, Ordering::Relaxed);
        if !enabled {
            self.reset_axes();
        }
        let (lock, cvar) = &*self.wake;
        if let Ok(mut guard) = lock.lock() {
            *guard = enabled;
            if enabled {
                cvar.notify_one();
            }
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.active.load(Ordering::Relaxed)
    }

    fn reset_axes(&self) {
        self.left_x.store(0, Ordering::Relaxed);
        self.left_y.store(0, Ordering::Relaxed);
        self.right_y.store(0, Ordering::Relaxed);
    }

    /// Lanza el bucle de cursor virtual: duerme en `Condvar` (0 wakeups/s) mientras
    /// está deshabilitado y arranca `ydotoold` de forma *lazy* solo al habilitarse.
    pub fn spawn_loop(&self) {
        let active = self.active.clone();
        let left_x = self.left_x.clone();
        let left_y = self.left_y.clone();
        let right_y = self.right_y.clone();
        let wake = self.wake.clone();

        let _ = thread::Builder::new()
            .name("cursor-ydotool".to_string())
            .spawn(move || {
                let mut daemon_ready = false;
                loop {
                    if !active.load(Ordering::Relaxed) {
                        left_x.store(0, Ordering::Relaxed);
                        left_y.store(0, Ordering::Relaxed);
                        right_y.store(0, Ordering::Relaxed);
                        let (lock, cvar) = &*wake;
                        if let Ok(guard) = lock.lock() {
                            drop(cvar.wait_while(guard, |on| !*on));
                        }
                        continue;
                    }
                    if !daemon_ready {
                        ensure_ydotoold();
                        daemon_ready = true;
                    }

                    let dx = scale_axis(left_x.load(Ordering::Relaxed), 5);
                    // En gilrs (Linux) el eje Y es positivo hacia arriba; el ratón al revés.
                    let dy = -scale_axis(left_y.load(Ordering::Relaxed), 5);
                    if dx != 0 || dy != 0 {
                        ydotool_wait(&["mousemove", "--", &dx.to_string(), &dy.to_string()]);
                    }

                    let wheel = scale_axis(right_y.load(Ordering::Relaxed), 2);
                    if wheel != 0 {
                        ydotool_wait(&["mousemove", "--wheel", "--", "0", &wheel.to_string()]);
                    }

                    thread::sleep(Duration::from_millis(16));
                }
            });
    }
}

impl Default for CursorController {
    fn default() -> Self {
        Self::new()
    }
}

fn scale_axis(value: i32, max_per_tick: i32) -> i32 {
    let value = value.clamp(-1000, 1000);
    let scaled = (value as f64 * max_per_tick as f64 / 1000.0).round() as i32;
    if scaled == 0 && value != 0 {
        value.signum()
    } else {
        scaled
    }
}

fn ydotool_socket_exists() -> bool {
    let mut candidates: Vec<PathBuf> = vec![PathBuf::from("/tmp/.ydotool_socket")];
    if let Ok(runtime_dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !runtime_dir.is_empty() {
            candidates.push(PathBuf::from(runtime_dir).join(".ydotool_socket"));
        }
    }
    candidates.iter().any(|p| p.exists())
}

fn ensure_ydotoold() {
    if ydotool_socket_exists() {
        return;
    }
    let _ = Command::new("ydotoold")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    // Dale un margen breve para crear el socket.
    for _ in 0..20 {
        if ydotool_socket_exists() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

fn ydotool_wait(args: &[&str]) {
    let _ = Command::new("ydotool")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Ejecuta un comando puntual de `ydotool` en un hilo desacoplado para no
/// bloquear el hilo de eventos de `gilrs`.
fn ydotool_detached(args: &'static [&'static str]) {
    let _ = thread::Builder::new()
        .name("ydotool-key".to_string())
        .spawn(move || ydotool_wait(args));
}

pub fn click_left() {
    ydotool_detached(&["click", "0xC0"]);
}

pub fn send_esc() {
    ydotool_detached(&["key", "1:1", "1:0"]);
}

pub fn send_space() {
    ydotool_detached(&["key", "57:1", "57:0"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_axis_maps_minus_1000_to_1000() {
        assert_eq!(scale_axis(0, 5), 0);
        assert_eq!(scale_axis(1000, 5), 5);
        assert_eq!(scale_axis(-1000, 5), -5);
        assert_eq!(scale_axis(500, 5), 3); // 2.5 redondea a 3
        assert_eq!(scale_axis(-500, 5), -3);
        // Valores diminutos siguen moviendo al menos 1 px.
        assert_eq!(scale_axis(1, 5), 1);
        assert_eq!(scale_axis(-1, 5), -1);
        // Se recorta fuera de rango.
        assert_eq!(scale_axis(5000, 2), 2);
        assert_eq!(scale_axis(-5000, 2), -2);
    }

    #[test]
    fn controller_toggles_and_resets_axes() {
        let cursor = CursorController::new();
        assert!(!cursor.is_enabled());
        cursor.left_x.store(400, Ordering::Relaxed);
        cursor.left_y.store(-300, Ordering::Relaxed);
        cursor.right_y.store(900, Ordering::Relaxed);

        cursor.set_enabled(true);
        assert!(cursor.is_enabled());
        assert_eq!(cursor.left_x.load(Ordering::Relaxed), 400);

        cursor.set_enabled(false);
        assert!(!cursor.is_enabled());
        assert_eq!(cursor.left_x.load(Ordering::Relaxed), 0);
        assert_eq!(cursor.left_y.load(Ordering::Relaxed), 0);
        assert_eq!(cursor.right_y.load(Ordering::Relaxed), 0);
    }
}
