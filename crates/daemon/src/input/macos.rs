use anyhow::Result;
use common::config::PeripheralsConfig;
use common::ipc::{InputDeviceInfo, InputDeviceKind};
use common::protocol::WireInputEvent;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tracing::{info, warn};

use super::*;
use crate::state::{AppState, InputCommand, OutboundFrame};

// --- macOS CoreGraphics / CoreFoundation FFI ---

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;
type CFMachPortRef = *mut c_void;
type CFRunLoopSourceRef = *mut c_void;
type CFRunLoopRef = *mut c_void;
type CFStringRef = *mut c_void;
type CGKeyCode = u16;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

pub const kCGHIDEventTap: u32 = 0;
pub const kCGSessionEventTap: u32 = 1;
pub const kCGHeadInsertEventTap: u32 = 0;
pub const kCGEventTapOptionDefault: u32 = 0;

pub const kCGEventNull: u32 = 0;
pub const kCGEventLeftMouseDown: u32 = 1;
pub const kCGEventLeftMouseUp: u32 = 2;
pub const kCGEventRightMouseDown: u32 = 3;
pub const kCGEventRightMouseUp: u32 = 4;
pub const kCGEventMouseMoved: u32 = 5;
pub const kCGEventLeftMouseDragged: u32 = 6;
pub const kCGEventRightMouseDragged: u32 = 7;
pub const kCGEventKeyDown: u32 = 10;
pub const kCGEventKeyUp: u32 = 11;
pub const kCGEventFlagsChanged: u32 = 12;
pub const kCGEventScrollWheel: u32 = 22;
pub const kCGEventOtherMouseDown: u32 = 25;
pub const kCGEventOtherMouseUp: u32 = 26;
pub const kCGEventOtherMouseDragged: u32 = 27;

pub const kCGEventTapDisabledByTimeout: u32 = 0xFFFFFFFE;
pub const kCGEventTapDisabledByUserInput: u32 = 0xFFFFFFFF;

pub const kCGMouseButtonLeft: u32 = 0;
pub const kCGMouseButtonRight: u32 = 1;
pub const kCGMouseButtonCenter: u32 = 2;

pub const kCGScrollEventUnitLine: u32 = 0;

pub const kCGMouseEventDeltaX: u32 = 4;
pub const kCGMouseEventDeltaY: u32 = 5;
pub const kCGScrollWheelEventDeltaAxis1: u32 = 11;
pub const kCGScrollWheelEventDeltaAxis2: u32 = 12;
pub const kCGKeyboardEventKeycode: u32 = 9;

pub const kCGEventFlagMaskCommand: u64 = 0x00100000;
pub const kCGEventFlagMaskControl: u64 = 0x00040000;
pub const kCGEventFlagMaskAlternate: u64 = 0x00080000;
pub const kCGEventFlagMaskShift: u64 = 0x00020000;
pub const kCGEventFlagMaskAlphaShift: u64 = 0x00010000;

#[link(name = "CoreGraphics", kind = "framework")]
#[link(name = "CoreFoundation", kind = "framework")]
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn CGEventCreate(source: CGEventSourceRef) -> CGEventRef;
    fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouseType: u32,
        mouseCursorPosition: CGPoint,
        mouseButton: u32,
    ) -> CGEventRef;
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtualKey: CGKeyCode,
        keyDown: bool,
    ) -> CGEventRef;
    fn CGEventCreateScrollWheelEvent(
        source: CGEventSourceRef,
        units: u32,
        wheelCount: u32,
        wheel1: i32,
        ...
    ) -> CGEventRef;
    fn CGEventPost(tap: u32, event: CGEventRef);
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventGetType(event: CGEventRef) -> u32;
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        eventsOfInterest: u64,
        callback: extern "C" fn(
            proxy: *mut c_void,
            event_type: u32,
            event: CGEventRef,
            refcon: *mut c_void,
        ) -> CGEventRef,
        refcon: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CFMachPortCreateRunLoopSource(
        allocator: *mut c_void,
        port: CFMachPortRef,
        order: i64,
    ) -> CFRunLoopSourceRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
    fn CFRunLoopRun();
    fn CFRelease(cf: *mut c_void);
    fn AXIsProcessTrusted() -> bool;

    fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
    fn CGWarpMouseCursorPosition(new_position: CGPoint) -> i32;
    fn CFStringCreateWithCString(
        alloc: *mut c_void,
        c_str: *const std::os::raw::c_char,
        encoding: u32,
    ) -> CFStringRef;
    fn CFPreferencesAppSynchronize(app_id: CFStringRef) -> u8;
    fn CFPreferencesGetAppBooleanValue(
        key: CFStringRef,
        app_id: CFStringRef,
        key_exists_and_has_valid_format: *mut u8,
    ) -> u8;

    static kCFRunLoopCommonModes: CFStringRef;
    static kCFPreferencesAnyApplication: CFStringRef;
}

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

fn current_cursor_location() -> Option<CGPoint> {
    unsafe {
        let ev = CGEventCreate(null_mut());
        if ev.is_null() {
            return None;
        }
        let loc = CGEventGetLocation(ev);
        CFRelease(ev as *mut c_void);
        Some(loc)
    }
}

/// Keeps the local cursor still while the mouse drives a remote peer.
/// macOS moves the cursor before the event tap runs, so swallowing the
/// move events alone does not stop it.
fn park_cursor() -> Option<CGPoint> {
    let parked = current_cursor_location();
    unsafe { CGAssociateMouseAndMouseCursorPosition(0) };
    parked
}

fn unpark_cursor(parked: Option<CGPoint>) {
    unsafe {
        if let Some(pos) = parked {
            CGWarpMouseCursorPosition(pos);
        }
        CGAssociateMouseAndMouseCursorPosition(1);
    }
}

/// Reads the "natural scrolling" preference, which macOS applies to scroll
/// deltas before they reach the event tap. The key is absent until the user
/// changes the setting, and the system default is natural scrolling on.
fn natural_scrolling_enabled() -> bool {
    unsafe {
        let key = CFStringCreateWithCString(
            null_mut(),
            c"com.apple.swipescrolldirection".as_ptr(),
            K_CF_STRING_ENCODING_UTF8,
        );
        if key.is_null() {
            return true;
        }
        CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
        let mut exists: u8 = 0;
        let value = CFPreferencesGetAppBooleanValue(key, kCFPreferencesAnyApplication, &mut exists);
        CFRelease(key as *mut c_void);
        exists == 0 || value != 0
    }
}

/// Virtual keyboard + mouse controller using macOS CoreGraphics event synthesis.
pub struct VirtualOutput;

impl VirtualOutput {
    pub fn new() -> Arc<Self> {
        info!("Initialized macOS VirtualOutput using CoreGraphics CGEventPost");
        Arc::new(Self)
    }

    pub fn emit(&self, ev: WireInputEvent) -> Result<()> {
        unsafe {
            if ev.ev_type == 2 {
                // RELATIVE mouse motion or scroll
                match ev.code {
                    REL_X | REL_Y => {
                        let cur_ev = CGEventCreate(null_mut());
                        if !cur_ev.is_null() {
                            let mut loc = CGEventGetLocation(cur_ev);
                            CFRelease(cur_ev);
                            if ev.code == REL_X {
                                loc.x += ev.value as f64;
                            } else {
                                loc.y += ev.value as f64;
                            }
                            let mouse_ev = CGEventCreateMouseEvent(
                                null_mut(),
                                kCGEventMouseMoved,
                                loc,
                                kCGMouseButtonLeft,
                            );
                            if !mouse_ev.is_null() {
                                CGEventPost(kCGHIDEventTap, mouse_ev);
                                CFRelease(mouse_ev);
                            }
                        }
                    }
                    REL_WHEEL => {
                        let scroll_ev = CGEventCreateScrollWheelEvent(
                            null_mut(),
                            kCGScrollEventUnitLine,
                            1,
                            ev.value,
                        );
                        if !scroll_ev.is_null() {
                            CGEventPost(kCGHIDEventTap, scroll_ev);
                            CFRelease(scroll_ev);
                        }
                    }
                    REL_HWHEEL => {
                        let scroll_ev = CGEventCreateScrollWheelEvent(
                            null_mut(),
                            kCGScrollEventUnitLine,
                            2,
                            0,
                            ev.value,
                        );
                        if !scroll_ev.is_null() {
                            CGEventPost(kCGHIDEventTap, scroll_ev);
                            CFRelease(scroll_ev);
                        }
                    }
                    _ => {}
                }
            } else if ev.ev_type == 1 {
                // KEY or MOUSE BUTTON
                if ev.code >= BTN_LEFT && ev.code <= BTN_EXTRA {
                    let cur_ev = CGEventCreate(null_mut());
                    let loc = if !cur_ev.is_null() {
                        let l = CGEventGetLocation(cur_ev);
                        CFRelease(cur_ev);
                        l
                    } else {
                        CGPoint { x: 0.0, y: 0.0 }
                    };

                    let is_down = ev.value > 0;
                    let (mouse_type, button) = match ev.code {
                        BTN_LEFT => (
                            if is_down {
                                kCGEventLeftMouseDown
                            } else {
                                kCGEventLeftMouseUp
                            },
                            kCGMouseButtonLeft,
                        ),
                        BTN_RIGHT => (
                            if is_down {
                                kCGEventRightMouseDown
                            } else {
                                kCGEventRightMouseUp
                            },
                            kCGMouseButtonRight,
                        ),
                        _ => (
                            if is_down {
                                kCGEventOtherMouseDown
                            } else {
                                kCGEventOtherMouseUp
                            },
                            kCGMouseButtonCenter,
                        ),
                    };

                    let mouse_ev = CGEventCreateMouseEvent(null_mut(), mouse_type, loc, button);
                    if !mouse_ev.is_null() {
                        CGEventPost(kCGHIDEventTap, mouse_ev);
                        CFRelease(mouse_ev);
                    }
                } else if let Some(mac_code) = evdev_to_mac_keycode(ev.code) {
                    let is_down = ev.value > 0;
                    let kb_ev = CGEventCreateKeyboardEvent(null_mut(), mac_code, is_down);
                    if !kb_ev.is_null() {
                        CGEventPost(kCGHIDEventTap, kb_ev);
                        CFRelease(kb_ev);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn release_all_modifiers(&self) {
        unsafe {
            for &mac_code in &[55, 54, 59, 62, 58, 61, 56, 60, 35] {
                let kb_ev = CGEventCreateKeyboardEvent(null_mut(), mac_code, false);
                if !kb_ev.is_null() {
                    CGEventPost(kCGHIDEventTap, kb_ev);
                    CFRelease(kb_ev);
                }
            }
        }
    }
}

struct SharedGrabState {
    remote_tx: Option<mpsc::Sender<OutboundFrame>>,
    matcher: ShortcutMatcher,
    peripherals: PeripheralsConfig,
    state: Arc<AppState>,
    runtime: tokio::runtime::Handle,
    natural_scrolling: bool,
    parked_cursor: Option<CGPoint>,
    tap_port: Option<CFMachPortRef>,
}

unsafe impl Send for SharedGrabState {}
unsafe impl Sync for SharedGrabState {}

static GLOBAL_GRAB: Mutex<Option<Arc<Mutex<SharedGrabState>>>> = Mutex::new(None);

pub fn is_mouse_button(code: u16) -> bool {
    (0x110..=0x117).contains(&code)
}

extern "C" fn event_tap_callback(
    _proxy: *mut c_void,
    event_type: u32,
    event: CGEventRef,
    _refcon: *mut c_void,
) -> CGEventRef {
    if event.is_null() {
        return event;
    }

    if event_type == kCGEventTapDisabledByTimeout || event_type == kCGEventTapDisabledByUserInput {
        let guard = GLOBAL_GRAB.lock().unwrap();
        if let Some(shared_arc) = &*guard {
            let s = shared_arc.lock().unwrap();
            if let Some(port) = s.tap_port {
                unsafe { CGEventTapEnable(port, true) };
            }
        }
        return event;
    }

    let guard = GLOBAL_GRAB.lock().unwrap();
    let Some(shared_arc) = &*guard else {
        return event;
    };
    let mut shared = shared_arc.lock().unwrap();

    let is_key_event = event_type == kCGEventKeyDown
        || event_type == kCGEventKeyUp
        || event_type == kCGEventFlagsChanged;

    if is_key_event {
        let raw_keycode = unsafe { CGEventGetIntegerValueField(event, kCGKeyboardEventKeycode) } as u16;
        let flags = unsafe { CGEventGetFlags(event) };

        let (evdev_code, val) = if event_type == kCGEventFlagsChanged {
            let pressed = match raw_keycode {
                55 | 54 => (flags & kCGEventFlagMaskCommand) != 0,
                59 | 62 => (flags & kCGEventFlagMaskControl) != 0,
                58 | 61 => (flags & kCGEventFlagMaskAlternate) != 0,
                56 | 60 => (flags & kCGEventFlagMaskShift) != 0,
                57 => (flags & kCGEventFlagMaskAlphaShift) != 0,
                _ => false,
            };
            (mac_to_evdev_keycode(raw_keycode), if pressed { 1 } else { 0 })
        } else {
            (
                mac_to_evdev_keycode(raw_keycode),
                if event_type == kCGEventKeyDown { 1 } else { 0 },
            )
        };

        if let Some(code) = evdev_code {
            if shared.matcher.on_key(code, val) {
                let st = shared.state.clone();
                shared.runtime.spawn(async move {
                    if let Err(e) = st.toggle_control(None).await {
                        warn!("macOS Shortcut toggle failed: {}", e);
                    }
                });
                return null_mut();
            }

            if let Some(ref tx) = shared.remote_tx {
                if shared.peripherals.share_keyboard {
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: 1,
                        code,
                        value: val,
                    }));
                }
                return null_mut();
            }
        } else if shared.remote_tx.is_some() && shared.peripherals.share_keyboard {
            // A key with no Linux equivalent must not leak to the Mac while
            // the keyboard drives the peer.
            if event_type == kCGEventKeyDown {
                info!("Dropping unmapped macOS keycode 0x{:02X} while control is remote", raw_keycode);
            }
            return null_mut();
        }
    }

    if let Some(ref tx) = shared.remote_tx {
        match event_type {
            kCGEventMouseMoved
            | kCGEventLeftMouseDragged
            | kCGEventRightMouseDragged
            | kCGEventOtherMouseDragged => {
                if shared.peripherals.share_mouse {
                    if let Some(pos) = shared.parked_cursor {
                        unsafe { CGWarpMouseCursorPosition(pos) };
                    }
                    let dx = unsafe { CGEventGetIntegerValueField(event, kCGMouseEventDeltaX) } as i32;
                    let dy = unsafe { CGEventGetIntegerValueField(event, kCGMouseEventDeltaY) } as i32;
                    if dx != 0 {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: 2,
                            code: REL_X,
                            value: dx,
                        }));
                    }
                    if dy != 0 {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: 2,
                            code: REL_Y,
                            value: dy,
                        }));
                    }
                }
                return null_mut();
            }
            kCGEventLeftMouseDown | kCGEventLeftMouseUp => {
                if shared.peripherals.share_mouse {
                    let val = if event_type == kCGEventLeftMouseDown { 1 } else { 0 };
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: 1,
                        code: BTN_LEFT,
                        value: val,
                    }));
                }
                return null_mut();
            }
            kCGEventRightMouseDown | kCGEventRightMouseUp => {
                if shared.peripherals.share_mouse {
                    let val = if event_type == kCGEventRightMouseDown { 1 } else { 0 };
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: 1,
                        code: BTN_RIGHT,
                        value: val,
                    }));
                }
                return null_mut();
            }
            kCGEventOtherMouseDown | kCGEventOtherMouseUp => {
                if shared.peripherals.share_mouse {
                    let val = if event_type == kCGEventOtherMouseDown { 1 } else { 0 };
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: 1,
                        code: BTN_MIDDLE,
                        value: val,
                    }));
                }
                return null_mut();
            }
            kCGEventScrollWheel => {
                if shared.peripherals.share_mouse {
                    // Send the physical direction so the target applies its own
                    // scrolling preference, as it would for a local device.
                    let direction = if shared.natural_scrolling { -1 } else { 1 };
                    let dy = direction
                        * unsafe { CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis1) } as i32;
                    let dx = direction
                        * unsafe { CGEventGetIntegerValueField(event, kCGScrollWheelEventDeltaAxis2) } as i32;
                    if dy != 0 {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: 2,
                            code: REL_WHEEL,
                            value: dy,
                        }));
                    }
                    if dx != 0 {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: 2,
                            code: REL_HWHEEL,
                            value: dx,
                        }));
                    }
                }
                return null_mut();
            }
            _ => {}
        }
    }

    event
}

pub async fn run_input_manager(
    state: Arc<AppState>,
    mut cmd_rx: mpsc::Receiver<InputCommand>,
) {
    let has_access = unsafe { AXIsProcessTrusted() };
    if !has_access {
        warn!(
            "⚠️ Permissão de Acessibilidade não concedida ao peripherical-sharingd. \
             Vá em: Preferências do Sistema -> Privacidade e Segurança -> Acessibilidade e habilite este app."
        );
    } else {
        info!("macOS Accessibility permissions verified.");
    }

    // Populate initial macOS input device list for UI/status
    {
        let mut guard = state.input_devices.write().await;
        *guard = vec![
            InputDeviceInfo {
                id: "macos-keyboard".to_string(),
                name: "Teclado do Mac (CoreGraphics)".to_string(),
                path: "CoreGraphics/Keyboard".to_string(),
                kind: InputDeviceKind::Keyboard,
                enabled: true,
            },
            InputDeviceInfo {
                id: "macos-mouse".to_string(),
                name: "Trackpad / Mouse do Mac (CoreGraphics)".to_string(),
                path: "CoreGraphics/Mouse".to_string(),
                kind: InputDeviceKind::Mouse,
                enabled: true,
            },
        ];
        drop(guard);
        state.emit_state_changed().await;
    }

    let (initial_shortcut, initial_peripherals) = {
        let cfg = state.config.read().await;
        (cfg.shortcut.clone(), cfg.peripherals.clone())
    };

    let shared = Arc::new(Mutex::new(SharedGrabState {
        remote_tx: None,
        matcher: ShortcutMatcher::new(&initial_shortcut),
        peripherals: initial_peripherals,
        state: state.clone(),
        runtime: tokio::runtime::Handle::current(),
        natural_scrolling: natural_scrolling_enabled(),
        parked_cursor: None,
        tap_port: None,
    }));

    {
        let mut global = GLOBAL_GRAB.lock().unwrap();
        *global = Some(shared.clone());
    }

    // Spawn native CoreGraphics Event Tap thread
    let shared_tap = shared.clone();
    std::thread::spawn(move || unsafe {
        let mask = (1 << kCGEventKeyDown)
            | (1 << kCGEventKeyUp)
            | (1 << kCGEventFlagsChanged)
            | (1 << kCGEventLeftMouseDown)
            | (1 << kCGEventLeftMouseUp)
            | (1 << kCGEventRightMouseDown)
            | (1 << kCGEventRightMouseUp)
            | (1 << kCGEventOtherMouseDown)
            | (1 << kCGEventOtherMouseUp)
            | (1 << kCGEventMouseMoved)
            | (1 << kCGEventLeftMouseDragged)
            | (1 << kCGEventRightMouseDragged)
            | (1 << kCGEventOtherMouseDragged)
            | (1 << kCGEventScrollWheel);

        let port = CGEventTapCreate(
            kCGHIDEventTap,
            kCGHeadInsertEventTap,
            kCGEventTapOptionDefault,
            mask,
            event_tap_callback,
            null_mut(),
        );

        if port.is_null() {
            warn!("Failed creating CGEventTap on macOS (check Accessibility permissions).");
            return;
        }

        shared_tap.lock().unwrap().tap_port = Some(port);
        let src = CFMachPortCreateRunLoopSource(null_mut(), port, 0);
        if src.is_null() {
            warn!("Failed creating CFMachPort RunLoopSource");
            return;
        }

        let run_loop = CFRunLoopGetCurrent();
        CFRunLoopAddSource(run_loop, src, kCFRunLoopCommonModes);
        CGEventTapEnable(port, true);
        info!("macOS CGEventTap active, intercepting keyboard and mouse events");
        CFRunLoopRun();
    });

    while let Some(cmd) = cmd_rx.recv().await {
        match cmd {
            InputCommand::GrabAndForward { tx } => {
                let held_keys = {
                    let mut guard = shared.lock().unwrap();
                    guard.remote_tx = Some(tx.clone());
                    guard.natural_scrolling = natural_scrolling_enabled();
                    if guard.peripherals.share_mouse && guard.parked_cursor.is_none() {
                        guard.parked_cursor = park_cursor();
                    }
                    guard.matcher.pressed_codes()
                };
                for code in held_keys {
                    let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                        ev_type: 1,
                        code,
                        value: 0,
                    }));
                }
                info!("macOS input grab activated -> forwarding to remote");
            }
            InputCommand::Release => {
                let prev_tx = {
                    let mut guard = shared.lock().unwrap();
                    if let Some(pos) = guard.parked_cursor.take() {
                        unpark_cursor(Some(pos));
                    }
                    guard.remote_tx.take()
                };
                if let Some(tx) = prev_tx {
                    for &k in &[
                        KEY_LEFTMETA,
                        KEY_RIGHTMETA,
                        KEY_LEFTCTRL,
                        KEY_RIGHTCTRL,
                        KEY_LEFTALT,
                        KEY_RIGHTALT,
                        KEY_LEFTSHIFT,
                        KEY_RIGHTSHIFT,
                        KEY_P,
                    ] {
                        let _ = tx.try_send(OutboundFrame::Input(WireInputEvent {
                            ev_type: 1,
                            code: k,
                            value: 0,
                        }));
                    }
                }
                info!("macOS input grab released -> local control restored");
            }
            InputCommand::UpdateShortcut(sc) => {
                shared.lock().unwrap().matcher.update_shortcut(&sc);
                info!("Updated macOS switch shortcut to {}", sc.display_label());
            }
            InputCommand::UpdatePeripherals(peripherals) => {
                shared.lock().unwrap().peripherals = peripherals;
                info!("Updated macOS peripherals sharing filter");
            }
        }
    }
}

pub fn mac_to_evdev_keycode(mac: u16) -> Option<u16> {
    match mac {
        0x00 => Some(KEY_A),
        0x01 => Some(KEY_S),
        0x02 => Some(KEY_D),
        0x03 => Some(KEY_F),
        0x04 => Some(KEY_H),
        0x05 => Some(KEY_G),
        0x06 => Some(KEY_Z),
        0x07 => Some(KEY_X),
        0x08 => Some(KEY_C),
        0x09 => Some(KEY_V),
        0x0B => Some(KEY_B),
        0x0C => Some(KEY_Q),
        0x0D => Some(KEY_W),
        0x0E => Some(KEY_E),
        0x0F => Some(KEY_R),
        0x10 => Some(KEY_Y),
        0x11 => Some(KEY_T),
        0x12 => Some(KEY_1),
        0x13 => Some(KEY_2),
        0x14 => Some(KEY_3),
        0x15 => Some(KEY_4),
        0x16 => Some(KEY_6),
        0x17 => Some(KEY_5),
        0x18 => Some(KEY_EQUAL),
        0x19 => Some(KEY_9),
        0x1A => Some(KEY_7),
        0x1B => Some(KEY_MINUS),
        0x1C => Some(KEY_8),
        0x1D => Some(KEY_0),
        0x1E => Some(KEY_RIGHTBRACE),
        0x1F => Some(KEY_O),
        0x20 => Some(KEY_U),
        0x21 => Some(KEY_LEFTBRACE),
        0x22 => Some(KEY_I),
        0x23 => Some(KEY_P),
        0x24 => Some(KEY_ENTER),
        0x25 => Some(KEY_L),
        0x26 => Some(KEY_J),
        0x27 => Some(KEY_APOSTROPHE),
        0x28 => Some(KEY_K),
        0x29 => Some(KEY_SEMICOLON),
        0x2A => Some(KEY_BACKSLASH),
        0x2B => Some(KEY_COMMA),
        0x2C => Some(KEY_SLASH),
        0x2D => Some(KEY_N),
        0x2E => Some(KEY_M),
        0x2F => Some(KEY_DOT),
        0x30 => Some(KEY_TAB),
        0x31 => Some(KEY_SPACE),
        0x32 => Some(KEY_GRAVE),
        0x33 => Some(KEY_BACKSPACE),
        0x35 => Some(KEY_ESC),
        0x36 => Some(KEY_RIGHTMETA),
        0x37 => Some(KEY_LEFTMETA),
        0x38 => Some(KEY_LEFTSHIFT),
        0x39 => Some(KEY_CAPSLOCK),
        0x3A => Some(KEY_LEFTALT),
        0x3B => Some(KEY_LEFTCTRL),
        0x3C => Some(KEY_RIGHTSHIFT),
        0x3D => Some(KEY_RIGHTALT),
        0x3E => Some(KEY_RIGHTCTRL),
        0x7A => Some(KEY_F1),
        0x78 => Some(KEY_F2),
        0x63 => Some(KEY_F3),
        0x76 => Some(KEY_F4),
        0x60 => Some(KEY_F5),
        0x61 => Some(KEY_F6),
        0x62 => Some(KEY_F7),
        0x64 => Some(KEY_F8),
        0x65 => Some(KEY_F9),
        0x6D => Some(KEY_F10),
        0x67 => Some(KEY_F11),
        0x6F => Some(KEY_F12),
        0x7B => Some(KEY_LEFT),
        0x7C => Some(KEY_RIGHT),
        0x7D => Some(KEY_DOWN),
        0x7E => Some(KEY_UP),
        0x0A => Some(KEY_102ND),
        0x40 => Some(KEY_F17),
        0x41 => Some(KEY_KPDOT),
        0x43 => Some(KEY_KPASTERISK),
        0x45 => Some(KEY_KPPLUS),
        0x47 => Some(KEY_NUMLOCK),
        0x48 => Some(KEY_VOLUMEUP),
        0x49 => Some(KEY_VOLUMEDOWN),
        0x4A => Some(KEY_MUTE),
        0x4B => Some(KEY_KPSLASH),
        0x4C => Some(KEY_KPENTER),
        0x4E => Some(KEY_KPMINUS),
        0x4F => Some(KEY_F18),
        0x50 => Some(KEY_F19),
        0x51 => Some(KEY_KPEQUAL),
        0x52 => Some(KEY_KP0),
        0x53 => Some(KEY_KP1),
        0x54 => Some(KEY_KP2),
        0x55 => Some(KEY_KP3),
        0x56 => Some(KEY_KP4),
        0x57 => Some(KEY_KP5),
        0x58 => Some(KEY_KP6),
        0x59 => Some(KEY_KP7),
        0x5A => Some(KEY_F20),
        0x5B => Some(KEY_KP8),
        0x5C => Some(KEY_KP9),
        0x5D => Some(KEY_YEN),
        0x5E => Some(KEY_RO),
        0x5F => Some(KEY_KPCOMMA),
        0x69 => Some(KEY_F13),
        0x6A => Some(KEY_F16),
        0x6B => Some(KEY_F14),
        0x6E => Some(KEY_COMPOSE),
        0x71 => Some(KEY_F15),
        0x72 => Some(KEY_INSERT),
        0x73 => Some(KEY_HOME),
        0x74 => Some(KEY_PAGEUP),
        0x75 => Some(KEY_DELETE),
        0x77 => Some(KEY_END),
        0x79 => Some(KEY_PAGEDOWN),
        _ => None,
    }
}

pub fn evdev_to_mac_keycode(evdev: u16) -> Option<u16> {
    match evdev {
        KEY_A => Some(0x00),
        KEY_S => Some(0x01),
        KEY_D => Some(0x02),
        KEY_F => Some(0x03),
        KEY_H => Some(0x04),
        KEY_G => Some(0x05),
        KEY_Z => Some(0x06),
        KEY_X => Some(0x07),
        KEY_C => Some(0x08),
        KEY_V => Some(0x09),
        KEY_B => Some(0x0B),
        KEY_Q => Some(0x0C),
        KEY_W => Some(0x0D),
        KEY_E => Some(0x0E),
        KEY_R => Some(0x0F),
        KEY_Y => Some(0x10),
        KEY_T => Some(0x11),
        KEY_1 => Some(0x12),
        KEY_2 => Some(0x13),
        KEY_3 => Some(0x14),
        KEY_4 => Some(0x15),
        KEY_6 => Some(0x16),
        KEY_5 => Some(0x17),
        KEY_EQUAL => Some(0x18),
        KEY_9 => Some(0x19),
        KEY_7 => Some(0x1A),
        KEY_MINUS => Some(0x1B),
        KEY_8 => Some(0x1C),
        KEY_0 => Some(0x1D),
        KEY_RIGHTBRACE => Some(0x1E),
        KEY_O => Some(0x1F),
        KEY_U => Some(0x20),
        KEY_LEFTBRACE => Some(0x21),
        KEY_I => Some(0x22),
        KEY_P => Some(0x23),
        KEY_ENTER => Some(0x24),
        KEY_L => Some(0x25),
        KEY_J => Some(0x26),
        KEY_APOSTROPHE => Some(0x27),
        KEY_K => Some(0x28),
        KEY_SEMICOLON => Some(0x29),
        KEY_BACKSLASH => Some(0x2A),
        KEY_COMMA => Some(0x2B),
        KEY_SLASH => Some(0x2C),
        KEY_N => Some(0x2D),
        KEY_M => Some(0x2E),
        KEY_DOT => Some(0x2F),
        KEY_TAB => Some(0x30),
        KEY_SPACE => Some(0x31),
        KEY_GRAVE => Some(0x32),
        KEY_BACKSPACE => Some(0x33),
        KEY_ESC => Some(0x35),
        KEY_RIGHTMETA => Some(0x36),
        KEY_LEFTMETA => Some(0x37),
        KEY_LEFTSHIFT => Some(0x38),
        KEY_CAPSLOCK => Some(0x39),
        KEY_LEFTALT => Some(0x3A),
        KEY_LEFTCTRL => Some(0x3B),
        KEY_RIGHTSHIFT => Some(0x3C),
        KEY_RIGHTALT => Some(0x3D),
        KEY_RIGHTCTRL => Some(0x3E),
        KEY_F1 => Some(0x7A),
        KEY_F2 => Some(0x78),
        KEY_F3 => Some(0x63),
        KEY_F4 => Some(0x76),
        KEY_F5 => Some(0x60),
        KEY_F6 => Some(0x61),
        KEY_F7 => Some(0x62),
        KEY_F8 => Some(0x64),
        KEY_F9 => Some(0x65),
        KEY_F10 => Some(0x6D),
        KEY_F11 => Some(0x67),
        KEY_F12 => Some(0x6F),
        KEY_LEFT => Some(0x7B),
        KEY_RIGHT => Some(0x7C),
        KEY_DOWN => Some(0x7D),
        KEY_UP => Some(0x7E),
        KEY_102ND => Some(0x0A),
        KEY_F17 => Some(0x40),
        KEY_KPDOT => Some(0x41),
        KEY_KPASTERISK => Some(0x43),
        KEY_KPPLUS => Some(0x45),
        KEY_NUMLOCK => Some(0x47),
        KEY_VOLUMEUP => Some(0x48),
        KEY_VOLUMEDOWN => Some(0x49),
        KEY_MUTE => Some(0x4A),
        KEY_KPSLASH => Some(0x4B),
        KEY_KPENTER => Some(0x4C),
        KEY_KPMINUS => Some(0x4E),
        KEY_F18 => Some(0x4F),
        KEY_F19 => Some(0x50),
        KEY_KPEQUAL => Some(0x51),
        KEY_KP0 => Some(0x52),
        KEY_KP1 => Some(0x53),
        KEY_KP2 => Some(0x54),
        KEY_KP3 => Some(0x55),
        KEY_KP4 => Some(0x56),
        KEY_KP5 => Some(0x57),
        KEY_KP6 => Some(0x58),
        KEY_KP7 => Some(0x59),
        KEY_F20 => Some(0x5A),
        KEY_KP8 => Some(0x5B),
        KEY_KP9 => Some(0x5C),
        KEY_YEN => Some(0x5D),
        KEY_RO => Some(0x5E),
        KEY_KPCOMMA => Some(0x5F),
        KEY_F13 => Some(0x69),
        KEY_F16 => Some(0x6A),
        KEY_F14 => Some(0x6B),
        KEY_COMPOSE => Some(0x6E),
        KEY_F15 => Some(0x71),
        KEY_INSERT => Some(0x72),
        KEY_HOME => Some(0x73),
        KEY_PAGEUP => Some(0x74),
        KEY_DELETE => Some(0x75),
        KEY_END => Some(0x77),
        KEY_PAGEDOWN => Some(0x79),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_mac_keycode_round_trips() {
        for mac in 0u16..=0x7F {
            if let Some(evdev) = mac_to_evdev_keycode(mac) {
                assert_eq!(evdev_to_mac_keycode(evdev), Some(mac), "mac keycode 0x{mac:02X}");
            }
        }
    }

    #[test]
    fn abnt2_slash_key_maps_to_linux_ro() {
        assert_eq!(mac_to_evdev_keycode(0x5E), Some(KEY_RO));
    }
}
