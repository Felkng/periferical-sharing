use anyhow::{Context, Result};
use common::config::PeripheralsConfig;
use common::ipc::{InputDeviceInfo, InputDeviceKind};
use common::protocol::WireInputEvent;
use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
use evdev::{AttributeSet, Device, EventType, InputEvent, Key, RelativeAxisType};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use super::{ShortcutMatcher, VIRTUAL_DEVICE_NAME};
use crate::state::{AppState, InputCommand, OutboundFrame};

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
