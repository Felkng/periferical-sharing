use anyhow::{Context, Result};
use common::config::{PeripheralsConfig, ShortcutConfig};
use common::ipc::{InputDeviceInfo, InputDeviceKind};
use common::protocol::WireInputEvent;
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, Device, EventType, InputEvent, Key, RelativeAxisType};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::state::{AppState, InputCommand, OutboundFrame};

pub const VIRTUAL_DEVICE_NAME: &str = "periferical-sharing-virtual-input";

/// Virtual keyboard + mouse created via `/dev/uinput` to inject events received over LAN.
pub struct VirtualOutput {
    device: Mutex<Option<VirtualDevice>>,
}

impl VirtualOutput {
    pub fn new() -> Arc<Self> {
        match create_virtual_device() {
            Ok(dev) => {
                info!("Created virtual uinput device '{}'", VIRTUAL_DEVICE_NAME);
                Arc::new(Self {
                    device: Mutex::new(Some(dev)),
                })
            }
            Err(e) => {
                warn!(
                    "Could not create /dev/uinput device (receiving remote input disabled): {}",
                    e
                );
                Arc::new(Self {
                    device: Mutex::new(None),
                })
            }
        }
    }

    pub fn emit(&self, ev: WireInputEvent) -> Result<()> {
        let mut guard = self.device.lock().unwrap();
        if let Some(dev) = guard.as_mut() {
            let input_ev = InputEvent::new(EventType(ev.ev_type), ev.code, ev.value);
            dev.emit(&[input_ev])?;
        }
        Ok(())
    }

    pub fn release_all_modifiers(&self) {
        let mods = [
            Key::KEY_LEFTMETA,
            Key::KEY_RIGHTMETA,
            Key::KEY_LEFTCTRL,
            Key::KEY_RIGHTCTRL,
            Key::KEY_LEFTALT,
            Key::KEY_RIGHTALT,
            Key::KEY_LEFTSHIFT,
            Key::KEY_RIGHTSHIFT,
            Key::KEY_P,
        ];
        let mut guard = self.device.lock().unwrap();
        if let Some(dev) = guard.as_mut() {
            let mut events: Vec<InputEvent> = mods
                .iter()
                .map(|k| InputEvent::new(EventType::KEY, k.code(), 0))
                .collect();
            events.push(InputEvent::new(EventType::SYNCHRONIZATION, 0, 0));
            let _ = dev.emit(&events);
        }
    }
}

fn create_virtual_device() -> Result<VirtualDevice> {
    let mut keys = AttributeSet::<Key>::new();
    // Standard keyboard keys (1..=248)
    for code in 1u16..=248u16 {
        keys.insert(Key::new(code));
    }
    // Mouse buttons
    for btn in [
        Key::BTN_LEFT,
        Key::BTN_RIGHT,
        Key::BTN_MIDDLE,
        Key::BTN_SIDE,
        Key::BTN_EXTRA,
        Key::BTN_FORWARD,
        Key::BTN_BACK,
    ] {
        keys.insert(btn);
    }

    let mut rel_axes = AttributeSet::<RelativeAxisType>::new();
    rel_axes.insert(RelativeAxisType::REL_X);
    rel_axes.insert(RelativeAxisType::REL_Y);
    rel_axes.insert(RelativeAxisType::REL_WHEEL);
    rel_axes.insert(RelativeAxisType::REL_HWHEEL);
    rel_axes.insert(RelativeAxisType::REL_WHEEL_HI_RES);
    rel_axes.insert(RelativeAxisType::REL_HWHEEL_HI_RES);

    let dev = VirtualDeviceBuilder::new()
        .context("failed opening /dev/uinput")?
        .name(VIRTUAL_DEVICE_NAME)
        .with_keys(&keys)?
        .with_relative_axes(&rel_axes)?
        .build()
        .context("failed building uinput virtual device")?;

    Ok(dev)
}

/// Maps canonical shortcut key strings (e.g. "LEFTMETA", "LEFTCTRL", "P") to evdev Key codes.
pub fn parse_key_name(name: &str) -> Option<Key> {
    let upper = name.trim().to_ascii_uppercase();
    match upper.as_str() {
        "LEFTMETA" | "SUPER" | "META" => Some(Key::KEY_LEFTMETA),
        "RIGHTMETA" => Some(Key::KEY_RIGHTMETA),
        "LEFTCTRL" | "CTRL" => Some(Key::KEY_LEFTCTRL),
        "RIGHTCTRL" => Some(Key::KEY_RIGHTCTRL),
        "LEFTALT" | "ALT" => Some(Key::KEY_LEFTALT),
        "RIGHTALT" => Some(Key::KEY_RIGHTALT),
        "LEFTSHIFT" | "SHIFT" => Some(Key::KEY_LEFTSHIFT),
        "RIGHTSHIFT" => Some(Key::KEY_RIGHTSHIFT),
        "A" => Some(Key::KEY_A),
        "B" => Some(Key::KEY_B),
        "C" => Some(Key::KEY_C),
        "D" => Some(Key::KEY_D),
        "E" => Some(Key::KEY_E),
        "F" => Some(Key::KEY_F),
        "G" => Some(Key::KEY_G),
        "H" => Some(Key::KEY_H),
        "I" => Some(Key::KEY_I),
        "J" => Some(Key::KEY_J),
        "K" => Some(Key::KEY_K),
        "L" => Some(Key::KEY_L),
        "M" => Some(Key::KEY_M),
        "N" => Some(Key::KEY_N),
        "O" => Some(Key::KEY_O),
        "P" => Some(Key::KEY_P),
        "Q" => Some(Key::KEY_Q),
        "R" => Some(Key::KEY_R),
        "S" => Some(Key::KEY_S),
        "T" => Some(Key::KEY_T),
        "U" => Some(Key::KEY_U),
        "V" => Some(Key::KEY_V),
        "W" => Some(Key::KEY_W),
        "X" => Some(Key::KEY_X),
        "Y" => Some(Key::KEY_Y),
        "Z" => Some(Key::KEY_Z),
        "F1" => Some(Key::KEY_F1),
        "F2" => Some(Key::KEY_F2),
        "F3" => Some(Key::KEY_F3),
        "F4" => Some(Key::KEY_F4),
        "F5" => Some(Key::KEY_F5),
        "F6" => Some(Key::KEY_F6),
        "F7" => Some(Key::KEY_F7),
        "F8" => Some(Key::KEY_F8),
        "F9" => Some(Key::KEY_F9),
        "F10" => Some(Key::KEY_F10),
        "F11" => Some(Key::KEY_F11),
        "F12" => Some(Key::KEY_F12),
        "SCROLLLOCK" => Some(Key::KEY_SCROLLLOCK),
        "PAUSE" => Some(Key::KEY_PAUSE),
        "INSERT" => Some(Key::KEY_INSERT),
        "TAB" => Some(Key::KEY_TAB),
        "SPACE" => Some(Key::KEY_SPACE),
        _ => None,
    }
}

fn normalize_modifier(code: u16) -> u16 {
    if code == Key::KEY_RIGHTMETA.code() {
        Key::KEY_LEFTMETA.code()
    } else if code == Key::KEY_RIGHTCTRL.code() {
        Key::KEY_LEFTCTRL.code()
    } else if code == Key::KEY_RIGHTALT.code() {
        Key::KEY_LEFTALT.code()
    } else if code == Key::KEY_RIGHTSHIFT.code() {
        Key::KEY_LEFTSHIFT.code()
    } else {
        code
    }
}

#[derive(Debug)]
pub struct ShortcutMatcher {
    required: HashSet<u16>,
    pressed: HashSet<u16>,
    armed: bool,
}

impl ShortcutMatcher {
    pub fn new(cfg: &ShortcutConfig) -> Self {
        let required = cfg
            .keys
            .iter()
            .filter_map(|k| parse_key_name(k))
            .map(|k| normalize_modifier(k.code()))
            .collect();
        Self {
            required,
            pressed: HashSet::new(),
            armed: true,
        }
    }

    pub fn update_shortcut(&mut self, cfg: &ShortcutConfig) {
        self.required = cfg
            .keys
            .iter()
            .filter_map(|k| parse_key_name(k))
            .map(|k| normalize_modifier(k.code()))
            .collect();
        self.pressed.clear();
        self.armed = true;
    }

    /// Processes a KEY event (value: 0=up, 1=down, 2=repeat).
    /// Returns true exactly once when all required keys are pressed simultaneously.
    pub fn on_key(&mut self, code: u16, value: i32) -> bool {
        let norm = normalize_modifier(code);
        match value {
            1 => {
                self.pressed.insert(norm);
                if self.armed
                    && !self.required.is_empty()
                    && self.required.is_subset(&self.pressed)
                {
                    self.armed = false;
                    return true;
                }
            }
            0 => {
                self.pressed.remove(&norm);
                if !self.required.is_subset(&self.pressed) {
                    self.armed = true;
                }
            }
            _ => {}
        }
        false
    }

    pub fn pressed_codes(&self) -> Vec<u16> {
        self.pressed.iter().copied().collect()
    }
}

struct SharedGrabState {
    remote_tx: Option<mpsc::Sender<OutboundFrame>>,
    matcher: ShortcutMatcher,
    peripherals: PeripheralsConfig,
}

enum DeviceControl {
    SyncGrab,
    Ungrab,
}

fn device_is_enabled_for_sharing(
    cfg: &PeripheralsConfig,
    device_id: &str,
    kind: &InputDeviceKind,
) -> bool {
    if cfg.disabled_devices.iter().any(|d| d == device_id) {
        return false;
    }
    match kind {
        InputDeviceKind::Keyboard => cfg.share_keyboard,
        InputDeviceKind::Mouse => cfg.share_mouse,
        InputDeviceKind::Combo => cfg.share_keyboard || cfg.share_mouse,
    }
}

fn is_mouse_button(code: u16) -> bool {
    (0x110..=0x117).contains(&code)
}

fn should_forward_event(cfg: &PeripheralsConfig, ev_type: EventType, code: u16) -> bool {
    match ev_type {
        EventType::RELATIVE => cfg.share_mouse,
        EventType::KEY => {
            if is_mouse_button(code) {
                cfg.share_mouse
            } else {
                cfg.share_keyboard
            }
        }
        EventType::SYNCHRONIZATION => true,
        _ => cfg.share_keyboard || cfg.share_mouse,
    }
}

pub async fn run_input_manager(
    state: Arc<AppState>,
    mut cmd_rx: mpsc::Receiver<InputCommand>,
) {
    let (initial_shortcut, initial_peripherals) = {
        let cfg = state.config.read().await;
        (cfg.shortcut.clone(), cfg.peripherals.clone())
    };
    let shared = Arc::new(Mutex::new(SharedGrabState {
        remote_tx: None,
        matcher: ShortcutMatcher::new(&initial_shortcut),
        peripherals: initial_peripherals,
    }));

    let active_devices: Arc<Mutex<HashMap<PathBuf, mpsc::Sender<DeviceControl>>>> =
        Arc::new(Mutex::new(HashMap::new()));

    // Periodic device scanner (handles initial attach + USB/BT hotplug)
    let state_scan = state.clone();
    let shared_scan = shared.clone();
    let devs_scan = active_devices.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(4));
        loop {
            interval.tick().await;
            scan_and_spawn_devices(state_scan.clone(), shared_scan.clone(), devs_scan.clone())
                .await;
        }
    });

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            InputCommand::GrabAndForward { tx } => {
                let held_keys = {
                    let mut guard = shared.lock().unwrap();
                    guard.remote_tx = Some(tx.clone());
                    guard.matcher.pressed_codes()
                };
                for code in held_keys {
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: EventType::KEY.0,
                        code,
                        value: 0,
                    }));
                }
                let senders: Vec<_> = active_devices.lock().unwrap().values().cloned().collect();
                for s in senders {
                    let _ = s.try_send(DeviceControl::SyncGrab);
                }
            }
            InputCommand::Release => {
                let prev_tx = {
                    let mut guard = shared.lock().unwrap();
                    guard.remote_tx.take()
                };
                if let Some(tx) = prev_tx {
                    for k in [
                        Key::KEY_LEFTMETA,
                        Key::KEY_RIGHTMETA,
                        Key::KEY_LEFTCTRL,
                        Key::KEY_RIGHTCTRL,
                        Key::KEY_LEFTALT,
                        Key::KEY_LEFTSHIFT,
                        Key::KEY_P,
                    ] {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: EventType::KEY.0,
                            code: k.code(),
                            value: 0,
                        }));
                    }
                }
                let senders: Vec<_> = active_devices.lock().unwrap().values().cloned().collect();
                for s in senders {
                    let _ = s.try_send(DeviceControl::Ungrab);
                }
            }
            InputCommand::UpdateShortcut(sc) => {
                shared.lock().unwrap().matcher.update_shortcut(&sc);
                info!("Updated switch shortcut to {}", sc.display_label());
            }
            InputCommand::UpdatePeripherals(peripherals) => {
                shared.lock().unwrap().peripherals = peripherals;
                let senders: Vec<_> = active_devices.lock().unwrap().values().cloned().collect();
                for s in senders {
                    let _ = s.try_send(DeviceControl::SyncGrab);
                }
                info!("Updated peripherals sharing filter");
            }
        }
    }
}

fn classify_input_device(dev: &Device) -> Option<InputDeviceKind> {
    if let Some(name) = dev.name() {
        if name == VIRTUAL_DEVICE_NAME {
            return None;
        }
    }
    let has_keyboard = dev
        .supported_keys()
        .map(|keys| keys.contains(Key::KEY_A) && keys.contains(Key::KEY_ENTER))
        .unwrap_or(false);
    let has_mouse = dev
        .supported_relative_axes()
        .map(|axes| axes.contains(RelativeAxisType::REL_X) && axes.contains(RelativeAxisType::REL_Y))
        .unwrap_or(false)
        && dev
            .supported_keys()
            .map(|keys| keys.contains(Key::BTN_LEFT))
            .unwrap_or(false);

    match (has_keyboard, has_mouse) {
        (true, true) => Some(InputDeviceKind::Combo),
        (true, false) => Some(InputDeviceKind::Keyboard),
        (false, true) => Some(InputDeviceKind::Mouse),
        (false, false) => None,
    }
}

async fn scan_and_spawn_devices(
    state: Arc<AppState>,
    shared: Arc<Mutex<SharedGrabState>>,
    active_devices: Arc<Mutex<HashMap<PathBuf, mpsc::Sender<DeviceControl>>>>,
) {
    let mut found_infos = Vec::new();
    let disabled_list = state.config.read().await.peripherals.disabled_devices.clone();

    for (path, dev) in evdev::enumerate() {
        let Some(kind) = classify_input_device(&dev) else {
            continue;
        };
        let path_str = path.to_string_lossy().to_string();
        let dev_name = dev.name().unwrap_or("Dispositivo desconhecido").to_string();
        found_infos.push(InputDeviceInfo {
            id: path_str.clone(),
            name: dev_name.clone(),
            path: path_str.clone(),
            kind: kind.clone(),
            enabled: !disabled_list.contains(&path_str),
        });

        if active_devices.lock().unwrap().contains_key(&path) {
            continue;
        }

        let (ctl_tx, mut ctl_rx) = mpsc::channel::<DeviceControl>(16);
        active_devices.lock().unwrap().insert(path.clone(), ctl_tx);

        let state_t = state.clone();
        let shared_t = shared.clone();
        let active_t = active_devices.clone();
        let path_t = path.clone();
        let dev_id_t = path_str;
        let kind_t = kind;

        tokio::spawn(async move {
            let mut stream = match dev.into_event_stream() {
                Ok(s) => s,
                Err(e) => {
                    warn!("Failed opening event stream for {}: {}", dev_name, e);
                    active_t.lock().unwrap().remove(&path_t);
                    return;
                }
            };
            info!(
                "Monitoring physical input device: {} ({})",
                dev_name,
                path_t.display()
            );

            let mut grabbed = false;
            let sync_grab = |stream: &mut evdev::EventStream,
                             grabbed: &mut bool,
                             shared_lock: &Mutex<SharedGrabState>| {
                let want_grab = {
                    let g = shared_lock.lock().unwrap();
                    g.remote_tx.is_some()
                        && device_is_enabled_for_sharing(&g.peripherals, &dev_id_t, &kind_t)
                };
                if want_grab && !*grabbed {
                    if stream.device_mut().grab().is_ok() {
                        *grabbed = true;
                    }
                } else if !want_grab && *grabbed {
                    let _ = stream.device_mut().ungrab();
                    *grabbed = false;
                }
            };

            sync_grab(&mut stream, &mut grabbed, &shared_t);

            loop {
                tokio::select! {
                    Some(ctl) = ctl_rx.recv() => {
                        match ctl {
                            DeviceControl::SyncGrab => {
                                sync_grab(&mut stream, &mut grabbed, &shared_t);
                            }
                            DeviceControl::Ungrab => {
                                if grabbed {
                                    let _ = stream.device_mut().ungrab();
                                    grabbed = false;
                                }
                            }
                        }
                    }
                    ev_res = stream.next_event() => {
                        match ev_res {
                            Ok(ev) => {
                                let mut triggered = false;
                                let forward_tx = {
                                    let mut guard = shared_t.lock().unwrap();
                                    if ev.event_type() == EventType::KEY {
                                        triggered = guard.matcher.on_key(ev.code(), ev.value());
                                    }
                                    if let Some(ref tx) = guard.remote_tx {
                                        if device_is_enabled_for_sharing(&guard.peripherals, &dev_id_t, &kind_t)
                                            && should_forward_event(&guard.peripherals, ev.event_type(), ev.code())
                                        {
                                            Some(tx.clone())
                                        } else {
                                            None
                                        }
                                    } else {
                                        None
                                    }
                                };

                                if triggered {
                                    let st = state_t.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = st.toggle_control(None).await {
                                            warn!("Shortcut toggle failed: {}", e);
                                        }
                                    });
                                    continue;
                                }

                                if let Some(tx) = forward_tx {
                                    let wire = WireInputEvent {
                                        ev_type: ev.event_type().0,
                                        code: ev.code(),
                                        value: ev.value(),
                                    };
                                    let _ = tx.try_send(OutboundFrame::Input(wire));
                                }
                            }
                            Err(e) => {
                                debug!("Input device {} disconnected: {}", dev_name, e);
                                break;
                            }
                        }
                    }
                }
            }

            if grabbed {
                let _ = stream.device_mut().ungrab();
            }
            active_t.lock().unwrap().remove(&path_t);
        });
    }

    let mut guard = state.input_devices.write().await;
    if *guard != found_infos {
        *guard = found_infos;
        drop(guard);
        state.emit_state_changed().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_super_ctrl_p_triggers_once_and_rearms() {
        let mut matcher = ShortcutMatcher::new(&ShortcutConfig::default());
        assert!(!matcher.on_key(Key::KEY_LEFTMETA.code(), 1));
        assert!(!matcher.on_key(Key::KEY_LEFTCTRL.code(), 1));
        assert!(matcher.on_key(Key::KEY_P.code(), 1));
        // Repeat should not retrigger
        assert!(!matcher.on_key(Key::KEY_P.code(), 2));
        // Release P and press again should retrigger
        assert!(!matcher.on_key(Key::KEY_P.code(), 0));
        assert!(matcher.on_key(Key::KEY_P.code(), 1));
    }

    #[test]
    fn right_modifiers_also_match_shortcut() {
        let mut matcher = ShortcutMatcher::new(&ShortcutConfig::default());
        assert!(!matcher.on_key(Key::KEY_RIGHTMETA.code(), 1));
        assert!(!matcher.on_key(Key::KEY_RIGHTCTRL.code(), 1));
        assert!(matcher.on_key(Key::KEY_P.code(), 1));
    }
}
