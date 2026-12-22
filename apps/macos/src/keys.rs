// Dokey for macOS - key codes, modifier flags and the switch shortcuts.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

/// A virtual key code (`CGKeyCode`). Key codes name physical key positions,
/// so they are the same for every keyboard layout.
pub type KeyCode = u16;

pub const KEY_Z: KeyCode = 6;
pub const KEY_RETURN: KeyCode = 36;
pub const KEY_TAB: KeyCode = 48;
pub const KEY_SPACE: KeyCode = 49;
pub const KEY_BACKSPACE: KeyCode = 51;
pub const KEY_ESCAPE: KeyCode = 53;
pub const KEY_KEYPAD_ENTER: KeyCode = 76;
pub const KEY_FORWARD_DELETE: KeyCode = 117;
pub const KEY_LEFT_ARROW: KeyCode = 123;

/// Arrows, Home, End, Page Up, Page Down: the caret moves, so the word ends.
pub const CARET_MOVERS: [KeyCode; 8] = [115, 116, 119, 121, 123, 124, 125, 126];

/// Keys that text events may carry, in order of preference: b, v, n, comma,
/// period, grave, semicolon. They are rarely held while typing Vietnamese.
pub const FREE_TEXT_KEYS: [KeyCode; 7] = [11, 9, 45, 43, 47, 50, 41];

/// The letter each key has on a US/ABC keyboard (kVK_ANSI_A ... kVK_ANSI_M).
const LETTERS: [(KeyCode, char); 26] = [
    (0, 'a'),
    (1, 's'),
    (2, 'd'),
    (3, 'f'),
    (4, 'h'),
    (5, 'g'),
    (6, 'z'),
    (7, 'x'),
    (8, 'c'),
    (9, 'v'),
    (11, 'b'),
    (12, 'q'),
    (13, 'w'),
    (14, 'e'),
    (15, 'r'),
    (16, 'y'),
    (17, 't'),
    (31, 'o'),
    (32, 'u'),
    (34, 'i'),
    (35, 'p'),
    (37, 'l'),
    (38, 'j'),
    (40, 'k'),
    (45, 'n'),
    (46, 'm'),
];

/// Korean 2-beolsik types by key position, so letters are read by key code,
/// whatever the keyboard layout (Dvorak, AZERTY...). Caps Lock is ignored.
pub fn us_letter(key: KeyCode, shift: bool) -> Option<char> {
    let letter = LETTERS.iter().find(|(code, _)| *code == key)?.1;
    Some(if shift { letter.to_ascii_uppercase() } else { letter })
}

/// Modifier bits of `CGEventFlags`.
pub const FLAG_SHIFT: u64 = 1 << 17;
pub const FLAG_CONTROL: u64 = 1 << 18;
pub const FLAG_ALTERNATE: u64 = 1 << 19;
pub const FLAG_COMMAND: u64 = 1 << 20;
pub const FLAG_NUMERIC_PAD: u64 = 1 << 21;
pub const FLAG_SECONDARY_FN: u64 = 1 << 23;

/// The four modifiers a shortcut is made of.
pub const MODIFIER_MASK: u64 = FLAG_SHIFT | FLAG_CONTROL | FLAG_ALTERNATE | FLAG_COMMAND;

/// Written into every event Dokey posts, so the tap never processes its own output.
pub const DOKEY_EVENT_TAG: i64 = 0x444F_4B45; // "DOKE"

/// Shortcut that switches between Vietnamese and English.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SwitchHotkey {
    /// Press and release ⌃⇧ with no other key.
    #[default]
    ControlShift,
    OptionZ,
    ControlSpace,
    CommandShiftSpace,
}

impl SwitchHotkey {
    pub const ALL: [SwitchHotkey; 4] = [
        SwitchHotkey::ControlShift,
        SwitchHotkey::OptionZ,
        SwitchHotkey::ControlSpace,
        SwitchHotkey::CommandShiftSpace,
    ];

    /// The number stored in the preferences.
    pub fn raw_value(self) -> isize {
        match self {
            SwitchHotkey::ControlShift => 0,
            SwitchHotkey::OptionZ => 1,
            SwitchHotkey::ControlSpace => 2,
            SwitchHotkey::CommandShiftSpace => 3,
        }
    }

    pub fn from_raw(raw: isize) -> Option<SwitchHotkey> {
        SwitchHotkey::ALL.into_iter().find(|hotkey| hotkey.raw_value() == raw)
    }

    pub fn title(self) -> &'static str {
        match self {
            SwitchHotkey::ControlShift => "⌃⇧  (Control + Shift)",
            SwitchHotkey::OptionZ => "⌥Z  (Option + Z)",
            SwitchHotkey::ControlSpace => "⌃Space  (Control + Space)",
            SwitchHotkey::CommandShiftSpace => "⌘⇧Space  (Command + Shift + Space)",
        }
    }

    pub fn short_title(self) -> &'static str {
        match self {
            SwitchHotkey::ControlShift => "⌃⇧",
            SwitchHotkey::OptionZ => "⌥Z",
            SwitchHotkey::ControlSpace => "⌃Space",
            SwitchHotkey::CommandShiftSpace => "⌘⇧Space",
        }
    }

    /// Key combination (key, modifier flags) for the non modifier-only shortcuts.
    pub fn combo(self) -> Option<(KeyCode, u64)> {
        match self {
            SwitchHotkey::ControlShift => None,
            SwitchHotkey::OptionZ => Some((KEY_Z, FLAG_ALTERNATE)),
            SwitchHotkey::ControlSpace => Some((KEY_SPACE, FLAG_CONTROL)),
            SwitchHotkey::CommandShiftSpace => Some((KEY_SPACE, FLAG_COMMAND | FLAG_SHIFT)),
        }
    }
}

/// Follows the modifier keys for the ⌃⇧ shortcut. `armed` is set while ⌃⇧ is
/// held with nothing else; the function returns true when both are released
/// while armed, which is when the mode switches.
pub fn modifier_hotkey_released(armed: &mut bool, hotkey: SwitchHotkey, flags: u64) -> bool {
    if hotkey != SwitchHotkey::ControlShift {
        return false;
    }
    let held = flags & MODIFIER_MASK;
    if held == FLAG_CONTROL | FLAG_SHIFT {
        *armed = true;
    } else if held == 0 {
        return std::mem::replace(armed, false);
    } else if held & !(FLAG_CONTROL | FLAG_SHIFT) != 0 {
        *armed = false;
    }
    false
}

/// The single printable character a key produced with the current layout,
/// given the UTF-16 units of the key event. Keys that produce no text, more
/// than one unit, a control character or a function-key code are not typed text.
pub fn typed_character(units: &[u16]) -> Option<char> {
    let [unit] = *units else { return None };
    if unit < 0x20 || unit == 0x7F {
        return None; // control characters
    }
    if (0xF700..=0xF8FF).contains(&unit) {
        return None; // function keys
    }
    // Half of a surrogate pair is not a character: `from_u32` refuses it.
    char::from_u32(u32::from(unit))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn korean_key_codes() {
        // Ported from SelfTest.swift: h, k, Shift+r, and a key that is not a letter.
        let typed: String = [(4, false), (40, false), (15, true), (50, false)]
            .iter()
            .map(|&(key, shift)| us_letter(key, shift).unwrap_or('-'))
            .collect();
        assert_eq!(typed, "hkR-");
    }

    #[test]
    fn every_letter_has_one_key() {
        let mut letters: Vec<char> = LETTERS.iter().map(|(_, letter)| *letter).collect();
        letters.sort_unstable();
        assert_eq!(letters.iter().collect::<String>(), "abcdefghijklmnopqrstuvwxyz");
        let mut codes: Vec<KeyCode> = LETTERS.iter().map(|(code, _)| *code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 26);
    }

    #[test]
    fn hotkey_raw_values_are_stable() {
        // These numbers are stored in users' preferences.
        assert_eq!(SwitchHotkey::ALL.map(SwitchHotkey::raw_value), [0, 1, 2, 3]);
        assert_eq!(SwitchHotkey::from_raw(2), Some(SwitchHotkey::ControlSpace));
        assert_eq!(SwitchHotkey::from_raw(4), None);
        assert_eq!(SwitchHotkey::from_raw(-1), None);
    }

    #[test]
    fn hotkey_combos() {
        assert_eq!(SwitchHotkey::ControlShift.combo(), None);
        assert_eq!(SwitchHotkey::OptionZ.combo(), Some((6, 0x80000)));
        assert_eq!(SwitchHotkey::ControlSpace.combo(), Some((49, 0x40000)));
        assert_eq!(SwitchHotkey::CommandShiftSpace.combo(), Some((49, 0x100000 | 0x20000)));
    }

    #[test]
    fn control_shift_toggles_on_release() {
        let hotkey = SwitchHotkey::ControlShift;
        let mut armed = false;
        assert!(!modifier_hotkey_released(&mut armed, hotkey, FLAG_CONTROL));
        assert!(!modifier_hotkey_released(&mut armed, hotkey, FLAG_CONTROL | FLAG_SHIFT));
        assert!(armed);
        // Releasing one of the two keeps it armed; releasing both toggles.
        assert!(!modifier_hotkey_released(&mut armed, hotkey, FLAG_SHIFT));
        assert!(modifier_hotkey_released(&mut armed, hotkey, 0));
        assert!(!armed);
        // Nothing armed: releasing does nothing.
        assert!(!modifier_hotkey_released(&mut armed, hotkey, 0));
    }

    #[test]
    fn control_shift_with_another_modifier_does_not_toggle() {
        let hotkey = SwitchHotkey::ControlShift;
        let mut armed = false;
        modifier_hotkey_released(&mut armed, hotkey, FLAG_CONTROL | FLAG_SHIFT);
        modifier_hotkey_released(&mut armed, hotkey, FLAG_CONTROL | FLAG_SHIFT | FLAG_COMMAND);
        assert!(!armed);
        assert!(!modifier_hotkey_released(&mut armed, hotkey, 0));
    }

    #[test]
    fn other_flags_do_not_disturb_control_shift() {
        // Caps Lock (bit 16) and the device-dependent bits are not modifiers of a shortcut.
        let mut armed = false;
        modifier_hotkey_released(&mut armed, SwitchHotkey::ControlShift, FLAG_CONTROL | FLAG_SHIFT | (1 << 16) | 0x100);
        assert!(armed);
        assert!(modifier_hotkey_released(&mut armed, SwitchHotkey::ControlShift, 0x100));
    }

    #[test]
    fn modifier_shortcut_is_off_for_key_combos() {
        let mut armed = false;
        assert!(!modifier_hotkey_released(&mut armed, SwitchHotkey::OptionZ, FLAG_CONTROL | FLAG_SHIFT));
        assert!(!armed);
        assert!(!modifier_hotkey_released(&mut armed, SwitchHotkey::OptionZ, 0));
    }

    #[test]
    fn typed_characters() {
        assert_eq!(typed_character(&[0x61]), Some('a'));
        assert_eq!(typed_character(&[0x20]), Some(' '));
        assert_eq!(typed_character(&[0x1EC7]), Some('ệ'));
        assert_eq!(typed_character(&[]), None);
        assert_eq!(typed_character(&[0x61, 0x62]), None);
        assert_eq!(typed_character(&[0x0D]), None); // Return
        assert_eq!(typed_character(&[0x1B]), None); // Esc
        assert_eq!(typed_character(&[0x7F]), None); // Delete
        assert_eq!(typed_character(&[0xF700]), None); // up arrow
        assert_eq!(typed_character(&[0xF8FF]), None);
        assert_eq!(typed_character(&[0xD83D]), None); // lead surrogate
        assert_eq!(typed_character(&[0xDE00]), None); // trail surrogate
    }
}
