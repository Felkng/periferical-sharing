#![allow(dead_code)]

pub const VIRTUAL_DEVICE_NAME: &str = "peripherical-sharing-virtual-input";

// Canonical key constants (matching standard Linux evdev codes)
pub const KEY_ESC: u16 = 1;
pub const KEY_1: u16 = 2;
pub const KEY_2: u16 = 3;
pub const KEY_3: u16 = 4;
pub const KEY_4: u16 = 5;
pub const KEY_5: u16 = 6;
pub const KEY_6: u16 = 7;
pub const KEY_7: u16 = 8;
pub const KEY_8: u16 = 9;
pub const KEY_9: u16 = 10;
pub const KEY_0: u16 = 11;
pub const KEY_MINUS: u16 = 12;
pub const KEY_EQUAL: u16 = 13;
pub const KEY_BACKSPACE: u16 = 14;
pub const KEY_TAB: u16 = 15;
pub const KEY_Q: u16 = 16;
pub const KEY_W: u16 = 17;
pub const KEY_E: u16 = 18;
pub const KEY_R: u16 = 19;
pub const KEY_T: u16 = 20;
pub const KEY_Y: u16 = 21;
pub const KEY_U: u16 = 22;
pub const KEY_I: u16 = 23;
pub const KEY_O: u16 = 24;
pub const KEY_P: u16 = 25;
pub const KEY_LEFTBRACE: u16 = 26;
pub const KEY_RIGHTBRACE: u16 = 27;
pub const KEY_ENTER: u16 = 28;
pub const KEY_LEFTCTRL: u16 = 29;
pub const KEY_A: u16 = 30;
pub const KEY_S: u16 = 31;
pub const KEY_D: u16 = 32;
pub const KEY_F: u16 = 33;
pub const KEY_G: u16 = 34;
pub const KEY_H: u16 = 35;
pub const KEY_J: u16 = 36;
pub const KEY_K: u16 = 37;
pub const KEY_L: u16 = 38;
pub const KEY_SEMICOLON: u16 = 39;
pub const KEY_APOSTROPHE: u16 = 40;
pub const KEY_GRAVE: u16 = 41;
pub const KEY_LEFTSHIFT: u16 = 42;
pub const KEY_BACKSLASH: u16 = 43;
pub const KEY_Z: u16 = 44;
pub const KEY_X: u16 = 45;
pub const KEY_C: u16 = 46;
pub const KEY_V: u16 = 47;
pub const KEY_B: u16 = 48;
pub const KEY_N: u16 = 49;
pub const KEY_M: u16 = 50;
pub const KEY_COMMA: u16 = 51;
pub const KEY_DOT: u16 = 52;
pub const KEY_SLASH: u16 = 53;
pub const KEY_RIGHTSHIFT: u16 = 54;
pub const KEY_KPASTERISK: u16 = 55;
pub const KEY_LEFTALT: u16 = 56;
pub const KEY_SPACE: u16 = 57;
pub const KEY_CAPSLOCK: u16 = 58;
pub const KEY_F1: u16 = 59;
pub const KEY_F2: u16 = 60;
pub const KEY_F3: u16 = 61;
pub const KEY_F4: u16 = 62;
pub const KEY_F5: u16 = 63;
pub const KEY_F6: u16 = 64;
pub const KEY_F7: u16 = 65;
pub const KEY_F8: u16 = 66;
pub const KEY_F9: u16 = 67;
pub const KEY_F10: u16 = 68;
pub const KEY_SCROLLLOCK: u16 = 70;
pub const KEY_F11: u16 = 87;
pub const KEY_F12: u16 = 88;
pub const KEY_RIGHTCTRL: u16 = 97;
pub const KEY_RIGHTALT: u16 = 100;
pub const KEY_PAUSE: u16 = 119;
pub const KEY_INSERT: u16 = 110;
pub const KEY_UP: u16 = 103;
pub const KEY_LEFT: u16 = 105;
pub const KEY_RIGHT: u16 = 106;
pub const KEY_DOWN: u16 = 108;
pub const KEY_LEFTMETA: u16 = 125;
pub const KEY_RIGHTMETA: u16 = 126;
pub const KEY_COMPOSE: u16 = 127;
pub const KEY_NUMLOCK: u16 = 69;
pub const KEY_KP7: u16 = 71;
pub const KEY_KP8: u16 = 72;
pub const KEY_KP9: u16 = 73;
pub const KEY_KPMINUS: u16 = 74;
pub const KEY_KP4: u16 = 75;
pub const KEY_KP5: u16 = 76;
pub const KEY_KP6: u16 = 77;
pub const KEY_KPPLUS: u16 = 78;
pub const KEY_KP1: u16 = 79;
pub const KEY_KP2: u16 = 80;
pub const KEY_KP3: u16 = 81;
pub const KEY_KP0: u16 = 82;
pub const KEY_KPDOT: u16 = 83;
pub const KEY_102ND: u16 = 86;
pub const KEY_RO: u16 = 89;
pub const KEY_KPENTER: u16 = 96;
pub const KEY_KPSLASH: u16 = 98;
pub const KEY_HOME: u16 = 102;
pub const KEY_PAGEUP: u16 = 104;
pub const KEY_END: u16 = 107;
pub const KEY_PAGEDOWN: u16 = 109;
pub const KEY_DELETE: u16 = 111;
pub const KEY_MUTE: u16 = 113;
pub const KEY_VOLUMEDOWN: u16 = 114;
pub const KEY_VOLUMEUP: u16 = 115;
pub const KEY_KPEQUAL: u16 = 117;
pub const KEY_KPCOMMA: u16 = 121;
pub const KEY_YEN: u16 = 124;
pub const KEY_F13: u16 = 183;
pub const KEY_F14: u16 = 184;
pub const KEY_F15: u16 = 185;
pub const KEY_F16: u16 = 186;
pub const KEY_F17: u16 = 187;
pub const KEY_F18: u16 = 188;
pub const KEY_F19: u16 = 189;
pub const KEY_F20: u16 = 190;

// Mouse buttons
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_RIGHT: u16 = 0x111;
pub const BTN_MIDDLE: u16 = 0x112;
pub const BTN_SIDE: u16 = 0x113;
pub const BTN_EXTRA: u16 = 0x114;
pub const BTN_FORWARD: u16 = 0x115;
pub const BTN_BACK: u16 = 0x116;

// Relative axes
pub const REL_X: u16 = 0;
pub const REL_Y: u16 = 1;
pub const REL_HWHEEL: u16 = 6;
pub const REL_WHEEL: u16 = 8;
pub const REL_HWHEEL_HI_RES: u16 = 11;
pub const REL_WHEEL_HI_RES: u16 = 12;

use common::config::ShortcutConfig;
use std::collections::HashSet;

/// Maps canonical shortcut key strings (e.g. "LEFTMETA", "SUPER", "CTRL", "P") to canonical key codes.
pub fn parse_key_name(name: &str) -> Option<u16> {
    let upper = name.trim().to_ascii_uppercase();
    match upper.as_str() {
        "LEFTMETA" | "SUPER" | "META" | "CMD" | "COMMAND" => Some(KEY_LEFTMETA),
        "RIGHTMETA" => Some(KEY_RIGHTMETA),
        "LEFTCTRL" | "CTRL" | "CONTROL" => Some(KEY_LEFTCTRL),
        "RIGHTCTRL" => Some(KEY_RIGHTCTRL),
        "LEFTALT" | "ALT" | "OPTION" | "OPT" => Some(KEY_LEFTALT),
        "RIGHTALT" => Some(KEY_RIGHTALT),
        "LEFTSHIFT" | "SHIFT" => Some(KEY_LEFTSHIFT),
        "RIGHTSHIFT" => Some(KEY_RIGHTSHIFT),
        "A" => Some(KEY_A),
        "B" => Some(KEY_B),
        "C" => Some(KEY_C),
        "D" => Some(KEY_D),
        "E" => Some(KEY_E),
        "F" => Some(KEY_F),
        "G" => Some(KEY_G),
        "H" => Some(KEY_H),
        "I" => Some(KEY_I),
        "J" => Some(KEY_J),
        "K" => Some(KEY_K),
        "L" => Some(KEY_L),
        "M" => Some(KEY_M),
        "N" => Some(KEY_N),
        "O" => Some(KEY_O),
        "P" => Some(KEY_P),
        "Q" => Some(KEY_Q),
        "R" => Some(KEY_R),
        "S" => Some(KEY_S),
        "T" => Some(KEY_T),
        "U" => Some(KEY_U),
        "V" => Some(KEY_V),
        "W" => Some(KEY_W),
        "X" => Some(KEY_X),
        "Y" => Some(KEY_Y),
        "Z" => Some(KEY_Z),
        "F1" => Some(KEY_F1),
        "F2" => Some(KEY_F2),
        "F3" => Some(KEY_F3),
        "F4" => Some(KEY_F4),
        "F5" => Some(KEY_F5),
        "F6" => Some(KEY_F6),
        "F7" => Some(KEY_F7),
        "F8" => Some(KEY_F8),
        "F9" => Some(KEY_F9),
        "F10" => Some(KEY_F10),
        "F11" => Some(KEY_F11),
        "F12" => Some(KEY_F12),
        "SCROLLLOCK" => Some(KEY_SCROLLLOCK),
        "PAUSE" => Some(KEY_PAUSE),
        "INSERT" => Some(KEY_INSERT),
        "TAB" => Some(KEY_TAB),
        "SPACE" => Some(KEY_SPACE),
        _ => None,
    }
}

pub fn normalize_modifier(code: u16) -> u16 {
    if code == KEY_RIGHTMETA {
        KEY_LEFTMETA
    } else if code == KEY_RIGHTCTRL {
        KEY_LEFTCTRL
    } else if code == KEY_RIGHTALT {
        KEY_LEFTALT
    } else if code == KEY_RIGHTSHIFT {
        KEY_LEFTSHIFT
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
            .map(normalize_modifier)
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
            .map(normalize_modifier)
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

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_super_ctrl_p_triggers_once_and_rearms() {
        let mut matcher = ShortcutMatcher::new(&ShortcutConfig::default());
        assert!(!matcher.on_key(KEY_LEFTMETA, 1));
        assert!(!matcher.on_key(KEY_LEFTCTRL, 1));
        assert!(matcher.on_key(KEY_P, 1));
        // Repeat should not retrigger
        assert!(!matcher.on_key(KEY_P, 2));
        // Release P and press again should retrigger
        assert!(!matcher.on_key(KEY_P, 0));
        assert!(matcher.on_key(KEY_P, 1));
    }

    #[test]
    fn right_modifiers_also_match_shortcut() {
        let mut matcher = ShortcutMatcher::new(&ShortcutConfig::default());
        assert!(!matcher.on_key(KEY_RIGHTMETA, 1));
        assert!(!matcher.on_key(KEY_RIGHTCTRL, 1));
        assert!(matcher.on_key(KEY_P, 1));
    }
}
