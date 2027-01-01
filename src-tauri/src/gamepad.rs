use crate::controllers;
use crate::cursor::{self, CursorController};
use crate::types::GamepadInfo;
use gilrs::ff::{BaseEffect, BaseEffectType, Effect, EffectBuilder, Replay, Ticks};
use gilrs::{Axis, Button, Event, EventType, GamepadId, Gilrs};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const BATTERY_REFRESH_INTERVAL: Duration = Duration::from_secs(15);

/// Zona muerta del stick izquierdo para navegación por direcciones.
pub const STICK_DEADZONE: f32 = 0.35;

const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(120);
const OVERLAY_COOLDOWN: Duration = Duration::from_millis(450);
const CAPTURE_COOLDOWN: Duration = Duration::from_millis(1500);
const POLL_INTERVAL: Duration = Duration::from_millis(8);

/// Detecta el layout del mando por su nombre.
pub fn detect_layout(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if [
        "nintendo",
        "switch",
        "pro controller",
        "joy-con",
        "joycon",
        "horipad",
        "snes controller",
    ]
    .iter()
    .any(|key| lower.contains(key))
    {
        "switch"
    } else if [
        "dualshock",
        "dualsense",
        "playstation",
        "sony",
        "ps4",
        "ps5",
    ]
    .iter()
    .any(|key| lower.contains(key))
    {
        "ps"
    } else if lower.contains("pepomote") {
        "pepomote"
    } else if ["xbox", "xinput", "microsoft", "8bitdo", "generic x-box"]
        .iter()
        .any(|key| lower.contains(key))
    {
        "xbox"
    } else {
        "generic"
    }
}

pub fn should_hide_controller(name: &str, rumble_only: bool) -> bool {
    rumble_only && name.to_ascii_lowercase().contains("pepomote")
}

/// Dirección dominante del stick izquierdo (Y positivo = arriba en gilrs/Linux).
pub fn stick_direction(x: f32, y: f32, deadzone: f32) -> Option<&'static str> {
    if x.abs() < deadzone && y.abs() < deadzone {
        return None;
    }
    if y.abs() >= x.abs() {
        Some(if y > 0.0 { "up" } else { "down" })
    } else {
        Some(if x > 0.0 { "right" } else { "left" })
    }
}

pub fn effective_cursor_active(cursor_enabled: bool, qam_open: bool) -> bool {
    cursor_enabled && !qam_open
}

fn cursor_axis(value: f32) -> i32 {
    (value.clamp(-1.0, 1.0) * 1000.0).round() as i32
}

fn input_mode(cursor_active: bool) -> &'static str {
    if cursor_active {
        "cursor"
    } else {
        "game"
    }
}

fn button_action(button: Button, cursor_active: bool) -> Option<&'static str> {
    match (cursor_active, button) {
        // En modo cursor solo se conservan Y (abrir OSK) y el combo overlay.
        (true, Button::North) => Some("y"),
        (_, Button::Mode) => Some("overlay"),
        (false, Button::South) => Some("confirm"),
        (false, Button::East) => Some("back"),
        (false, Button::West) => Some("x"),
        (false, Button::North) => Some("y"),
        (false, Button::LeftTrigger) => Some("lb"),
        (false, Button::RightTrigger) => Some("rb"),
        (false, Button::Start) => Some("start"),
        (false, Button::Select) => Some("select"),
        _ => None,
    }
}

/// Repetición con retardo inicial para navegación direccional.
struct DirectionRepeat {
    dir: Option<&'static str>,
    next_repeat: Instant,
}

impl DirectionRepeat {
    fn new(now: Instant) -> Self {
        Self {
            dir: None,
            next_repeat: now,
        }
    }

    /// Cambia de dirección sin emitir nada (p. ej. al entrar en modo cursor).
    fn reset_silent(&mut self) {
        self.dir = None;
    }

    /// Fija la dirección deseada; devuelve acción solo si cambió.
    fn set(&mut self, next: Option<&'static str>, now: Instant) -> Option<&'static str> {
        if next != self.dir {
            self.dir = next;
            self.next_repeat = now + REPEAT_DELAY;
            next
        } else {
            None
        }
    }

    /// Devuelve la dirección a repetir cuando vence el temporizador.
    fn tick(&mut self, now: Instant) -> Option<&'static str> {
        let dir = self.dir?;
        if now >= self.next_repeat {
            self.next_repeat = now + REPEAT_INTERVAL;
            Some(dir)
        } else {
            None
        }
    }
}

struct PadState {
    select_held: bool,
    start_held: bool,
    lb_held: bool,
    combo_fired: bool,
    capture_fired: bool,
    last_overlay: Option<Instant>,
    last_capture: Option<Instant>,
    dpad: [bool; 4], // up, down, left, right
    stick_x: f32,
    stick_y: f32,
    repeat: DirectionRepeat,
}

impl PadState {
    fn new(now: Instant) -> Self {
        Self {
            select_held: false,
            start_held: false,
            lb_held: false,
            combo_fired: false,
            capture_fired: false,
            last_overlay: None,
            last_capture: None,
            dpad: [false; 4],
            stick_x: 0.0,
            stick_y: 0.0,
            repeat: DirectionRepeat::new(now),
        }
    }

    /// Dispara Select+Start al instante cuando ambos están pulsados,
    /// con cooldown para evitar doble apertura/cierre al spamear.
    fn try_trigger_combo(&mut self, now: Instant) -> bool {
        if !(self.select_held && self.start_held) || self.combo_fired {
            return false;
        }
        self.combo_fired = true;
        if let Some(last) = self.last_overlay {
            if now.saturating_duration_since(last) < OVERLAY_COOLDOWN {
                return false;
            }
        }
        self.last_overlay = Some(now);
        true
    }

    /// Dispara Select+L1 (Share+LB) al instante para guardar clip estilo Switch,
    /// respetando cooldown de 1500ms para no duplicar guardados.
    fn try_trigger_capture(&mut self, now: Instant) -> bool {
        if !(self.select_held && self.lb_held) || self.capture_fired {
            return false;
        }
        self.capture_fired = true;
        if let Some(last) = self.last_capture {
            if now.saturating_duration_since(last) < CAPTURE_COOLDOWN {
                return false;
            }
        }
        self.last_capture = Some(now);
        true
    }

    fn dpad_slot(button: Button) -> Option<usize> {
        match button {
            Button::DPadUp => Some(0),
            Button::DPadDown => Some(1),
            Button::DPadLeft => Some(2),
            Button::DPadRight => Some(3),
            _ => None,
        }
    }

    fn dpad_dir(&self) -> Option<&'static str> {
        if self.dpad[0] {
            Some("up")
        } else if self.dpad[1] {
            Some("down")
        } else if self.dpad[2] {
            Some("left")
        } else if self.dpad[3] {
            Some("right")
        } else {
            None
        }
    }
}

fn layout_of_gamepad(gp: &gilrs::Gamepad<'_>) -> &'static str {
    let mut layout = detect_layout(gp.os_name());
    if layout == "generic" {
        layout = detect_layout(gp.name());
    }
    if layout == "generic" {
        layout = detect_layout(gp.map_name().unwrap_or(""));
    }
    layout
}

fn is_pepomote_gamepad(gp: &gilrs::Gamepad<'_>) -> bool {
    layout_of_gamepad(gp) == "pepomote"
        || should_hide_controller(gp.os_name(), true)
        || should_hide_controller(gp.name(), true)
        || should_hide_controller(gp.map_name().unwrap_or(""), true)
}

fn collect_controllers(gilrs: &Gilrs) -> Vec<GamepadInfo> {
    let mut list: Vec<(usize, GamepadInfo)> = gilrs
        .gamepads()
        .filter_map(|(id, gp)| {
            if is_pepomote_gamepad(&gp) {
                return None;
            }
            let raw = usize::from(id);
            let os_name = gp.os_name();
            let product_name = gp.name();
            let name = if os_name.is_empty() {
                product_name.to_string()
            } else {
                os_name.to_string()
            };
            Some((
                raw,
                GamepadInfo {
                    id: raw,
                    name,
                    layout: layout_of_gamepad(&gp).to_string(),
                    connection: String::new(),
                    battery_pct: None,
                    charging: false,
                    address: None,
                },
            ))
        })
        .collect();
    list.sort_by_key(|(raw, _)| *raw);
    let mut out: Vec<GamepadInfo> = list
        .into_iter()
        .enumerate()
        .map(|(player, (_, mut info))| {
            info.id = player;
            info
        })
        .collect();
    controllers::enrich_controllers(&mut out);
    out
}

/// Índice de jugador (0..n, en orden estable de IDs de gilrs) y layout.
fn player_layout(gilrs: &Gilrs, id: GamepadId) -> (usize, &'static str) {
    let mut ids: Vec<usize> = gilrs.gamepads().map(|(gid, _)| usize::from(gid)).collect();
    ids.sort_unstable();
    let player = ids
        .iter()
        .position(|&raw| raw == usize::from(id))
        .unwrap_or(0);
    let layout = gilrs
        .connected_gamepad(id)
        .map(|gp| layout_of_gamepad(&gp))
        .unwrap_or("generic");
    (player, layout)
}

struct IdentifyReq {
    player_id: usize,
    reply: mpsc::SyncSender<Result<(), String>>,
}

pub struct GamepadHandle {
    pub controllers: Arc<Mutex<Vec<GamepadInfo>>>,
    identify_tx: Sender<IdentifyReq>,
}

impl GamepadHandle {
    pub fn identify(&self, player_id: usize) -> Result<(), String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.identify_tx
            .send(IdentifyReq {
                player_id,
                reply: tx,
            })
            .map_err(|_| "Servicio de mandos no disponible".to_string())?;
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "Tiempo de espera agotado al identificar mando".to_string())?
    }
}

struct Runtime<F, G, H> {
    gilrs: Gilrs,
    cursor: Arc<CursorController>,
    muted: Arc<AtomicBool>,
    qam_open: Arc<AtomicBool>,
    on_action: F,
    on_input: G,
    on_controllers: H,
    controllers: Arc<Mutex<Vec<GamepadInfo>>>,
    identify_rx: Receiver<IdentifyReq>,
    active_effects: Vec<(Instant, Effect)>,
    last_battery_refresh: Instant,
    pads: HashMap<GamepadId, PadState>,
    ids_buf: Vec<GamepadId>,
    cursor_was_enabled: bool,
    last_input: Option<(&'static str, &'static str)>,
}

impl<F, G, H> Runtime<F, G, H>
where
    F: Fn(usize, &str, &str),
    G: Fn(&str, &str),
    H: Fn(Vec<GamepadInfo>),
{
    fn emit_input_if_changed(&mut self, mode: &'static str, layout: &'static str) {
        let key = (mode, layout);
        if self.last_input != Some(key) {
            self.last_input = Some(key);
            (self.on_input)(mode, layout);
        }
    }

    fn is_game_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed) && !self.qam_open.load(Ordering::Relaxed)
    }

    fn is_cursor_active(&self) -> bool {
        effective_cursor_active(
            self.cursor.is_enabled(),
            self.qam_open.load(Ordering::Relaxed),
        )
    }

    fn refresh_controllers(&mut self) {
        let list = collect_controllers(&self.gilrs);
        let mut guard = self
            .controllers
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let changed = guard.len() != list.len()
            || guard.iter().zip(&list).any(|(a, b)| {
                a.id != b.id
                    || a.name != b.name
                    || a.layout != b.layout
                    || a.connection != b.connection
                    || a.battery_pct != b.battery_pct
                    || a.charging != b.charging
                    || a.address != b.address
            });
        *guard = list.clone();
        drop(guard);
        if changed {
            (self.on_controllers)(list);
        }
    }

    fn process_identify_requests(&mut self, now: Instant) {
        self.active_effects.retain(|(expires, _)| now < *expires);
        while let Ok(req) = self.identify_rx.try_recv() {
            let mut ids: Vec<GamepadId> = self
                .gilrs
                .gamepads()
                .filter(|(_, gp)| !is_pepomote_gamepad(gp))
                .map(|(gid, _)| gid)
                .collect();
            ids.sort_by_key(|gid| usize::from(*gid));
            let res = match ids.get(req.player_id).copied() {
                None => Err(format!("Mando P{} no conectado", req.player_id + 1)),
                Some(gid) => {
                    let supported = self
                        .gilrs
                        .connected_gamepad(gid)
                        .map(|gp| gp.is_ff_supported())
                        .unwrap_or(false);
                    if !supported {
                        Err("Este mando no soporta vibración".to_string())
                    } else {
                        match EffectBuilder::new()
                            .add_effect(BaseEffect {
                                kind: BaseEffectType::Strong { magnitude: 45_000 },
                                scheduling: Replay {
                                    play_for: Ticks::from_ms(220),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .gamepads(&[gid])
                            .finish(&mut self.gilrs)
                        {
                            Ok(effect) => {
                                crate::overlay::mark_gilrs_evdev_fds_cloexec();
                                match effect.play() {
                                    Ok(()) => {
                                        self.active_effects
                                            .push((now + Duration::from_millis(350), effect));
                                        Ok(())
                                    }
                                    Err(err) => Err(format!("Error al vibrar: {}", err)),
                                }
                            }
                            Err(err) => Err(format!("Vibración no soportada: {}", err)),
                        }
                    }
                }
            };
            let _ = req.reply.send(res);
        }
    }

    fn reset_cursor_axes(&self) {
        self.cursor.left_x.store(0, Ordering::Relaxed);
        self.cursor.left_y.store(0, Ordering::Relaxed);
        self.cursor.right_y.store(0, Ordering::Relaxed);
    }

    fn check_cursor_transition(&mut self) {
        let enabled = self.is_cursor_active();
        if enabled == self.cursor_was_enabled {
            return;
        }
        self.cursor_was_enabled = enabled;
        self.reset_cursor_axes();
        for pad in self.pads.values_mut() {
            pad.repeat.reset_silent();
        }
    }

    fn is_hidden_pad(&self, id: GamepadId) -> bool {
        if !crate::pepomote::is_rumble_only_mode() {
            return false;
        }
        self.gilrs.connected_gamepad(id).is_some_and(|gp| {
            should_hide_controller(gp.os_name(), true)
                || should_hide_controller(gp.name(), true)
                || should_hide_controller(gp.map_name().unwrap_or(""), true)
        })
    }

    fn handle_event(&mut self, ev: Event) {
        let now = Instant::now();
        if !matches!(&ev.event, EventType::Connected | EventType::Disconnected)
            && self.is_hidden_pad(ev.id)
        {
            return;
        }
        match ev.event {
            EventType::Connected => {
                crate::overlay::mark_gilrs_evdev_fds_cloexec();
                self.refresh_controllers();
            }
            EventType::Disconnected => {
                self.pads.remove(&ev.id);
                self.reset_cursor_axes();
                self.refresh_controllers();
            }
            EventType::ButtonPressed(button, _) => {
                let (player, layout) = player_layout(&self.gilrs, ev.id);
                let cursor_active = self.is_cursor_active();
                let game_muted = self.is_game_muted();
                let mut combo_overlay = false;
                let mut combo_capture = false;
                {
                    let pad = self.pads.entry(ev.id).or_insert_with(|| PadState::new(now));
                    match button {
                        Button::Select => {
                            pad.select_held = true;
                            combo_overlay = pad.try_trigger_combo(now);
                            if !combo_overlay {
                                combo_capture = pad.try_trigger_capture(now);
                            }
                        }
                        Button::Start => {
                            pad.start_held = true;
                            combo_overlay = pad.try_trigger_combo(now);
                        }
                        Button::LeftTrigger => {
                            pad.lb_held = true;
                            combo_capture = pad.try_trigger_capture(now);
                        }
                        _ => {}
                    }
                    if let Some(slot) = PadState::dpad_slot(button) {
                        pad.dpad[slot] = true;
                    }
                }

                if game_muted {
                    if combo_overlay {
                        eprintln!("[gamepad] overlay triggered (select+start)");
                        (self.on_action)(player, "overlay", layout);
                    } else if combo_capture {
                        eprintln!("[gamepad] capture_clip triggered (select+l1)");
                        (self.on_action)(player, "capture_clip", layout);
                    } else if button == Button::Mode {
                        eprintln!("[gamepad] overlay triggered (mode)");
                        (self.on_action)(player, "overlay", layout);
                    }
                    return;
                }

                if cursor_active {
                    match button {
                        Button::South => cursor::click_left(),
                        Button::East => cursor::send_esc(),
                        Button::West => cursor::send_space(),
                        _ => {}
                    }
                }

                self.emit_input_if_changed(input_mode(cursor_active), layout);
                if combo_overlay {
                    eprintln!("[gamepad] overlay triggered (select+start)");
                    (self.on_action)(player, "overlay", layout);
                } else if combo_capture {
                    eprintln!("[gamepad] capture_clip triggered (select+l1)");
                    (self.on_action)(player, "capture_clip", layout);
                } else if let Some(action) = button_action(button, cursor_active) {
                    if action == "overlay" {
                        eprintln!("[gamepad] overlay triggered (mode)");
                    }
                    (self.on_action)(player, action, layout);
                }
                self.sync_direction(ev.id, now);
            }
            EventType::ButtonReleased(button, _) => {
                let cursor_active = self.is_cursor_active();
                if let Some(pad) = self.pads.get_mut(&ev.id) {
                    match button {
                        Button::Select => {
                            pad.select_held = false;
                            pad.combo_fired = false;
                            pad.capture_fired = false;
                        }
                        Button::Start => {
                            pad.start_held = false;
                            pad.combo_fired = false;
                        }
                        Button::LeftTrigger => {
                            pad.lb_held = false;
                            pad.capture_fired = false;
                        }
                        _ => {}
                    }
                    if let Some(slot) = PadState::dpad_slot(button) {
                        pad.dpad[slot] = false;
                    }
                }
                if !cursor_active && !self.is_game_muted() {
                    self.sync_direction(ev.id, now);
                }
            }
            EventType::AxisChanged(axis, value, _) => {
                if self.is_game_muted() {
                    return;
                }
                let cursor_active = self.is_cursor_active();
                match axis {
                    Axis::LeftStickX => {
                        self.pads
                            .entry(ev.id)
                            .or_insert_with(|| PadState::new(now))
                            .stick_x = value;
                        if cursor_active {
                            self.cursor
                                .left_x
                                .store(cursor_axis(value), Ordering::Relaxed);
                        }
                    }
                    Axis::LeftStickY => {
                        self.pads
                            .entry(ev.id)
                            .or_insert_with(|| PadState::new(now))
                            .stick_y = value;
                        if cursor_active {
                            self.cursor
                                .left_y
                                .store(cursor_axis(value), Ordering::Relaxed);
                        }
                    }
                    Axis::RightStickY if cursor_active => {
                        self.cursor
                            .right_y
                            .store(cursor_axis(value), Ordering::Relaxed);
                    }
                    _ => {}
                }

                let (_, layout) = player_layout(&self.gilrs, ev.id);
                self.emit_input_if_changed(input_mode(cursor_active), layout);
                if !cursor_active {
                    self.sync_direction(ev.id, now);
                }
            }
            _ => {}
        }
    }

    fn sync_direction(&mut self, id: GamepadId, now: Instant) {
        let cursor_active = self.is_cursor_active();
        let next = match self.pads.get(&id) {
            Some(pad) if !cursor_active => pad
                .dpad_dir()
                .or_else(|| stick_direction(pad.stick_x, pad.stick_y, STICK_DEADZONE)),
            _ => None,
        };
        let action = self
            .pads
            .get_mut(&id)
            .and_then(|pad| pad.repeat.set(next, now));
        if let Some(action) = action {
            let (player, layout) = player_layout(&self.gilrs, id);
            (self.on_action)(player, action, layout);
        }
    }

    /// Temporizador de auto-repetición direccional.
    fn tick(&mut self, now: Instant) {
        if self.is_game_muted() {
            return;
        }
        let cursor_active = self.is_cursor_active();
        self.ids_buf.clear();
        self.ids_buf.extend(self.pads.keys().copied());
        for i in 0..self.ids_buf.len() {
            let id = self.ids_buf[i];
            let direction = {
                let Some(pad) = self.pads.get_mut(&id) else {
                    continue;
                };
                let desired = if cursor_active {
                    None
                } else {
                    pad.dpad_dir()
                        .or_else(|| stick_direction(pad.stick_x, pad.stick_y, STICK_DEADZONE))
                };
                match pad.repeat.set(desired, now) {
                    Some(action) => Some(action),
                    None => pad.repeat.tick(now),
                }
            };
            if let Some(action) = direction {
                let (player, layout) = player_layout(&self.gilrs, id);
                (self.on_action)(player, action, layout);
            }
        }
    }
}

pub struct GamepadService;

impl GamepadService {
    /// Arranca el hilo dedicado de `gilrs`. Devuelve el handle compartido de mandos.
    pub fn start<F, G, H>(
        cursor: Arc<CursorController>,
        muted: Arc<AtomicBool>,
        qam_open: Arc<AtomicBool>,
        on_action: F,
        on_input: G,
        on_controllers: H,
    ) -> GamepadHandle
    where
        F: Fn(usize, &str, &str) + Send + 'static,
        G: Fn(&str, &str) + Send + 'static,
        H: Fn(Vec<GamepadInfo>) + Send + 'static,
    {
        let controllers = Arc::new(Mutex::new(Vec::new()));
        let thread_controllers = controllers.clone();
        let (identify_tx, identify_rx) = mpsc::channel();

        let spawned = thread::Builder::new()
            .name("gamepad-gilrs".to_string())
            .spawn(move || {
                let before_epolls = crate::overlay::snapshot_epoll_fds();
                let gilrs = match Gilrs::new() {
                    Ok(gilrs) => {
                        let after_epolls = crate::overlay::snapshot_epoll_fds();
                        if let Some(epoll_fd) =
                            crate::overlay::find_new_epoll_fd(&before_epolls, &after_epolls)
                        {
                            crate::overlay::register_gilrs_epoll_fd(epoll_fd);
                        } else {
                            crate::overlay::mark_gilrs_evdev_fds_cloexec();
                        }
                        gilrs
                    }
                    Err(err) => {
                        eprintln!("[gamepad] gilrs no disponible: {}", err);
                        (on_controllers)(Vec::new());
                        return;
                    }
                };
                let cursor_was_enabled = cursor.is_enabled();
                let now = Instant::now();
                let mut runtime = Runtime {
                    gilrs,
                    cursor,
                    muted,
                    qam_open,
                    on_action,
                    on_input,
                    on_controllers,
                    controllers: thread_controllers,
                    identify_rx,
                    active_effects: Vec::new(),
                    last_battery_refresh: now,
                    pads: HashMap::new(),
                    ids_buf: Vec::with_capacity(4),
                    cursor_was_enabled,
                    last_input: None,
                };
                runtime.refresh_controllers();

                loop {
                    runtime.check_cursor_transition();
                    if let Some(ev) = runtime.gilrs.next_event_blocking(Some(POLL_INTERVAL)) {
                        runtime.handle_event(ev);
                    }
                    let now = Instant::now();
                    runtime.process_identify_requests(now);
                    if now.saturating_duration_since(runtime.last_battery_refresh)
                        >= BATTERY_REFRESH_INTERVAL
                    {
                        runtime.last_battery_refresh = now;
                        runtime.refresh_controllers();
                    }
                    runtime.tick(now);
                }
            });

        if let Err(err) = spawned {
            eprintln!("[gamepad] no se pudo crear el hilo de mandos: {}", err);
        }
        GamepadHandle {
            controllers,
            identify_tx,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effective_cursor_disabled_while_qam_open() {
        assert!(!effective_cursor_active(false, false));
        assert!(effective_cursor_active(true, false));
        assert!(!effective_cursor_active(false, true));
        assert!(!effective_cursor_active(true, true));
    }

    #[test]
    fn layout_detection_ps_xbox_generic() {
        for name in [
            "DualShock 4",
            "Sony DualSense Wireless Controller",
            "PlayStation 5 Controller",
            "PS4 Controller",
            "PS5 Controller",
            "Wireless Controller (PS4)",
        ] {
            assert_eq!(detect_layout(name), "ps", "nombre: {}", name);
        }
        for name in [
            "Xbox Wireless Controller",
            "Microsoft X-Box 360 pad",
            "XInput Gamepad",
            "8BitDo Ultimate Wireless",
            "Generic X-Box pad",
            "xbox series x controller",
        ] {
            assert_eq!(detect_layout(name), "xbox", "nombre: {}", name);
        }
        for name in [
            "Nintendo Switch Pro Controller",
            "Joy-Con (L/R)",
            "HORIPAD S",
            "SNES Controller",
        ] {
            assert_eq!(detect_layout(name), "switch", "nombre: {}", name);
        }
        assert_eq!(detect_layout("PepoMote Virtual Gamepad"), "pepomote");
        assert_eq!(detect_layout("PepoMote Xbox 360"), "pepomote");
        assert_eq!(detect_layout("PepoMote Wiimote 1"), "pepomote");
        for name in ["Logitech F310", "Vendor 1234 Gamepad", ""] {
            assert_eq!(detect_layout(name), "generic", "nombre: {}", name);
        }
    }

    #[test]
    fn should_hide_controller_only_for_pepomote_in_rumble_only_mode() {
        assert!(should_hide_controller("PepoMote Wiimote 1", true));
        assert!(should_hide_controller("pepomote virtual gamepad", true));
        assert!(!should_hide_controller("PepoMote Wiimote 1", false));
        assert!(!should_hide_controller("Xbox Wireless Controller", true));
    }

    #[test]
    fn stick_direction_respects_deadzone_and_dominant_axis() {
        assert_eq!(stick_direction(0.0, 0.0, STICK_DEADZONE), None);
        assert_eq!(stick_direction(0.30, -0.20, STICK_DEADZONE), None);
        assert_eq!(stick_direction(0.0, 0.80, STICK_DEADZONE), Some("up"));
        assert_eq!(stick_direction(0.0, -0.80, STICK_DEADZONE), Some("down"));
        assert_eq!(stick_direction(-0.80, 0.0, STICK_DEADZONE), Some("left"));
        assert_eq!(stick_direction(0.80, 0.0, STICK_DEADZONE), Some("right"));
        // Eje dominante en diagonales.
        assert_eq!(stick_direction(0.40, 0.90, STICK_DEADZONE), Some("up"));
        assert_eq!(stick_direction(-0.90, 0.40, STICK_DEADZONE), Some("left"));
        assert_eq!(stick_direction(0.90, -0.40, STICK_DEADZONE), Some("right"));
        // Justo en el umbral cuenta como activo.
        assert_eq!(stick_direction(0.0, 0.35, STICK_DEADZONE), Some("up"));
        assert_eq!(stick_direction(0.35, 0.0, STICK_DEADZONE), Some("right"));
    }

    #[test]
    fn direction_repeat_emits_initial_then_repeats() {
        let start = Instant::now();
        let mut repeat = DirectionRepeat::new(start);

        assert_eq!(repeat.set(Some("up"), start), Some("up"));
        assert_eq!(
            repeat.set(Some("up"), start + Duration::from_millis(50)),
            None
        );
        assert_eq!(repeat.tick(start + Duration::from_millis(399)), None);
        assert_eq!(repeat.tick(start + Duration::from_millis(400)), Some("up"));
        assert_eq!(repeat.tick(start + Duration::from_millis(450)), None);
        assert_eq!(repeat.tick(start + Duration::from_millis(520)), Some("up"));
        // Cambio de dirección: emisión inmediata y reinicio del retardo.
        assert_eq!(
            repeat.set(Some("down"), start + Duration::from_millis(530)),
            Some("down")
        );
        assert_eq!(repeat.tick(start + Duration::from_millis(600)), None);
        assert_eq!(
            repeat.tick(start + Duration::from_millis(930)),
            Some("down")
        );
        // Soltar: sin más repeticiones.
        assert_eq!(repeat.set(None, start + Duration::from_millis(940)), None);
        assert_eq!(repeat.tick(start + Duration::from_secs(5)), None);
        // Reset silencioso no emite.
        assert_eq!(
            repeat.set(Some("left"), start + Duration::from_secs(6)),
            Some("left")
        );
        repeat.reset_silent();
        assert_eq!(
            repeat.set(Some("left"), start + Duration::from_secs(7)),
            Some("left")
        );
    }

    #[test]
    fn button_mapping_differs_with_cursor_mode() {
        // Modo normal.
        assert_eq!(button_action(Button::South, false), Some("confirm"));
        assert_eq!(button_action(Button::East, false), Some("back"));
        assert_eq!(button_action(Button::West, false), Some("x"));
        assert_eq!(button_action(Button::North, false), Some("y"));
        assert_eq!(button_action(Button::LeftTrigger, false), Some("lb"));
        assert_eq!(button_action(Button::RightTrigger, false), Some("rb"));
        assert_eq!(button_action(Button::Start, false), Some("start"));
        assert_eq!(button_action(Button::Select, false), Some("select"));
        assert_eq!(button_action(Button::Mode, false), Some("overlay"));
        assert_eq!(button_action(Button::DPadUp, false), None);

        // Modo cursor: solo Y y overlay (gestionado aparte) siguen emitiendo acción.
        assert_eq!(button_action(Button::North, true), Some("y"));
        assert_eq!(button_action(Button::Mode, true), Some("overlay"));
        assert_eq!(button_action(Button::South, true), None);
        assert_eq!(button_action(Button::East, true), None);
        assert_eq!(button_action(Button::West, true), None);
        assert_eq!(button_action(Button::Start, true), None);
        assert_eq!(button_action(Button::Select, true), None);
        assert_eq!(button_action(Button::LeftTrigger, true), None);
    }

    #[test]
    fn cursor_axis_scaling() {
        assert_eq!(cursor_axis(0.0), 0);
        assert_eq!(cursor_axis(1.0), 1000);
        assert_eq!(cursor_axis(-1.0), -1000);
        assert_eq!(cursor_axis(0.5), 500);
        assert_eq!(cursor_axis(-0.2504), -250);
        assert_eq!(cursor_axis(3.0), 1000);
    }

    #[test]
    fn select_start_combo_triggers_immediately_with_cooldown() {
        let t0 = Instant::now();
        let mut pad = PadState::new(t0);

        // Solo un botón no dispara.
        pad.start_held = true;
        assert!(!pad.try_trigger_combo(t0));

        // Segundo botón dispara al instante (sin esperar hold).
        pad.select_held = true;
        assert!(pad.try_trigger_combo(t0 + Duration::from_millis(20)));

        // Mientras sigan pulsados no repite.
        assert!(!pad.try_trigger_combo(t0 + Duration::from_secs(2)));

        // Spam rápido dentro del cooldown se ignora para evitar parpadeo.
        pad.select_held = false;
        pad.combo_fired = false;
        pad.select_held = true;
        assert!(!pad.try_trigger_combo(t0 + Duration::from_millis(200)));

        // Tras el cooldown vuelve a disparar en orden inverso (Select -> Start).
        pad.select_held = false;
        pad.start_held = false;
        pad.combo_fired = false;
        pad.select_held = true;
        assert!(!pad.try_trigger_combo(t0 + Duration::from_millis(500)));
        pad.start_held = true;
        assert!(pad.try_trigger_combo(t0 + Duration::from_millis(510)));
    }

    #[test]
    fn select_l1_capture_combo_respects_cooldown_and_isolation() {
        let t0 = Instant::now();
        let mut pad = PadState::new(t0);

        pad.select_held = true;
        assert!(!pad.try_trigger_capture(t0));
        pad.lb_held = true;
        assert!(pad.try_trigger_capture(t0 + Duration::from_millis(20)));
        assert!(!pad.try_trigger_combo(t0 + Duration::from_millis(25)));

        // Spam dentro de cooldown de 1500ms se ignora.
        pad.lb_held = false;
        pad.capture_fired = false;
        pad.lb_held = true;
        assert!(!pad.try_trigger_capture(t0 + Duration::from_millis(800)));

        // Pasado 1500ms dispara de nuevo.
        pad.lb_held = false;
        pad.capture_fired = false;
        pad.lb_held = true;
        assert!(pad.try_trigger_capture(t0 + Duration::from_millis(1600)));
    }
}
