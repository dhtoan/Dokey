// Dokey for macOS - what the event tap does with each key, apart from the
// system calls: this part runs (and is tested) on any platform.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::apps::{AppKind, DeliveryProfile};
use crate::engine::{EngineEdit, SharedEngine};
use crate::keys::{
    modifier_hotkey_released, us_letter, KeyCode, SwitchHotkey, CARET_MOVERS, DOKEY_EVENT_TAG, FLAG_ALTERNATE,
    FLAG_COMMAND, FLAG_CONTROL, FLAG_SHIFT, KEY_BACKSPACE, KEY_ESCAPE, KEY_FORWARD_DELETE, KEY_KEYPAD_ENTER,
    KEY_RETURN, KEY_TAB, MODIFIER_MASK,
};

/// What the tap thread needs to know; changed on the main thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TapState {
    /// Typing is on and the front app is not excluded.
    pub vietnamese: bool,
    pub app_kind: AppKind,
    pub profile: DeliveryProfile,
    pub debug_log: bool,
    pub hotkey: SwitchHotkey,
    /// The output uses combining tone marks (`Encoding::UnicodeCombining`).
    pub combining: bool,
    pub undo_with_esc: bool,
    /// Replaces the app's profile, e.g. for Google Docs (set from the window title).
    pub site_profile: Option<DeliveryProfile>,
    /// Korean (2-beolsik) instead of Vietnamese.
    pub korean: bool,
    /// The front app is VS Code or a fork (see `apps::is_vs_code`).
    pub vs_code: bool,
}

impl Default for TapState {
    fn default() -> Self {
        TapState {
            vietnamese: true,
            app_kind: AppKind::Normal,
            profile: DeliveryProfile::default(),
            debug_log: false,
            hotkey: SwitchHotkey::ControlShift,
            combining: false,
            undo_with_esc: false,
            site_profile: None,
            korean: false,
            vs_code: false,
        }
    }
}

/// The fields of a key-down event the tap looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyDown {
    pub key_code: KeyCode,
    /// `CGEventFlags`.
    pub flags: u64,
    pub autorepeat: bool,
    /// `eventSourceUserData`: `DOKEY_EVENT_TAG` on events Dokey posted itself.
    pub user_data: i64,
}

/// What happens to the key the user pressed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The key goes through unchanged.
    Pass,
    /// The key is swallowed and nothing is typed (the switch shortcut).
    Swallow,
    /// The key is swallowed and `edit` is replayed instead; for Return and
    /// Tab a copy of the key follows the edit.
    Deliver { edit: EngineEdit, repost_original: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub outcome: Outcome,
    /// The user pressed the switch shortcut: tell the main thread.
    pub toggle: bool,
}

impl Decision {
    fn pass() -> Decision {
        Decision { outcome: Outcome::Pass, toggle: false }
    }

    fn deliver(edit: EngineEdit, repost_original: bool) -> Decision {
        Decision { outcome: Outcome::Deliver { edit, repost_original }, toggle: false }
    }
}

/// The tap's own memory between events. The tap thread is the only writer,
/// except for `new_word`, which the main thread's watchdog also calls.
#[derive(Debug, Default)]
pub struct TapLogic {
    /// ⌃⇧ was pressed with nothing else; toggles when released.
    modifier_hotkey_armed: AtomicBool,
    /// The current word is already in `edited_words`.
    word_counted: AtomicBool,
    edited_words: AtomicUsize,
}

impl TapLogic {
    pub fn new() -> TapLogic {
        TapLogic::default()
    }

    /// Words Dokey has changed (added marks to) since it started.
    pub fn edited_words(&self) -> usize {
        self.edited_words.load(Ordering::Relaxed)
    }

    pub fn new_word(&self, engine: &SharedEngine) {
        self.word_counted.store(false, Ordering::Relaxed);
        engine.reset();
    }

    /// A mouse button went down: the caret may have moved.
    pub fn mouse_down(&self, engine: &SharedEngine) {
        self.modifier_hotkey_armed.store(false, Ordering::Relaxed);
        self.new_word(engine);
    }

    /// A modifier key went down or up. Returns true when that switches the mode.
    pub fn flags_changed(&self, hotkey: SwitchHotkey, flags: u64, engine: &SharedEngine) -> bool {
        let mut armed = self.modifier_hotkey_armed.load(Ordering::Relaxed);
        let released = modifier_hotkey_released(&mut armed, hotkey, flags);
        self.modifier_hotkey_armed.store(armed, Ordering::Relaxed);
        if released {
            self.new_word(engine);
        }
        released
    }

    /// `typed` gives the single printable character the key produces with the
    /// current layout (see `keys::typed_character`); it is only asked when the
    /// key reaches the engine.
    pub fn key_down(
        &self,
        event: &KeyDown,
        typed: impl FnOnce() -> Option<char>,
        state: &TapState,
        engine: &SharedEngine,
    ) -> Decision {
        if event.user_data == DOKEY_EVENT_TAG {
            return Decision::pass();
        }
        self.modifier_hotkey_armed.store(false, Ordering::Relaxed);

        if let Some((key, flags)) = state.hotkey.combo() {
            if event.key_code == key && event.flags & MODIFIER_MASK == flags {
                let toggle = !event.autorepeat;
                if toggle {
                    self.new_word(engine);
                }
                return Decision { outcome: Outcome::Swallow, toggle };
            }
        }
        if !state.vietnamese {
            return Decision::pass();
        }

        // Holding a key down: treat what follows as a new word.
        if event.autorepeat {
            self.new_word(engine);
            return Decision::pass();
        }
        // Shortcuts (⌘, ⌃, ⌥ layers) never go to the engine.
        if event.flags & (FLAG_COMMAND | FLAG_CONTROL | FLAG_ALTERNATE) != 0 {
            self.new_word(engine);
            return Decision::pass();
        }

        match event.key_code {
            KEY_BACKSPACE => {
                // Usually goes through; the engine may instead correct the word
                // (the tone moves back: "hoàn" -> "hòa").
                return match engine.backspace_edit() {
                    Some(edit) => Decision::deliver(edit, false),
                    None => Decision::pass(),
                };
            }
            KEY_RETURN | KEY_KEYPAD_ENTER | KEY_TAB => {
                // Ends the word: the engine may finish it (thuowr → thuở) before
                // the key itself goes through.
                let ch = if event.key_code == KEY_TAB { '\t' } else { '\r' };
                let Some(mut edit) = engine.key(ch) else { return Decision::pass() };
                if edit.text.last() == Some(&(ch as u16)) {
                    edit.text.pop();
                }
                return Decision::deliver(edit, true);
            }
            KEY_ESCAPE => {
                // Esc shows the current word as typed (tiếng -> tieesng) when it has marks.
                if state.undo_with_esc {
                    if let Some(edit) = engine.undo() {
                        return Decision::deliver(edit, false);
                    }
                }
                self.new_word(engine);
                return Decision::pass();
            }
            KEY_FORWARD_DELETE => {
                self.new_word(engine);
                return Decision::pass();
            }
            key if CARET_MOVERS.contains(&key) => {
                self.new_word(engine);
                return Decision::pass();
            }
            _ => {}
        }

        let letter = if state.korean { us_letter(event.key_code, event.flags & FLAG_SHIFT != 0) } else { None };
        let Some(ch) = letter.or_else(typed) else {
            self.new_word(engine);
            return Decision::pass();
        };
        if !ch.is_ascii_alphabetic() {
            self.word_counted.store(false, Ordering::Relaxed);
        }
        let Some(edit) = engine.key(ch) else { return Decision::pass() };
        if !edit.text.is_empty() && !self.word_counted.swap(true, Ordering::Relaxed) {
            self.edited_words.fetch_add(1, Ordering::Relaxed);
        }
        Decision::deliver(edit, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::{typed_character, KEY_LEFT_ARROW, KEY_SPACE, KEY_Z};
    use dokey_core::{Language, Options};

    /// US key codes for the characters the tests type.
    fn key_code(ch: char) -> KeyCode {
        let codes = [
            ('a', 0),
            ('s', 1),
            ('d', 2),
            ('f', 3),
            ('h', 4),
            ('g', 5),
            ('z', 6),
            ('x', 7),
            ('c', 8),
            ('v', 9),
            ('b', 11),
            ('q', 12),
            ('w', 13),
            ('e', 14),
            ('r', 15),
            ('y', 16),
            ('t', 17),
            ('o', 31),
            ('u', 32),
            ('i', 34),
            ('p', 35),
            ('l', 37),
            ('j', 38),
            ('k', 40),
            ('n', 45),
            ('m', 46),
            (' ', KEY_SPACE),
        ];
        codes.iter().find(|(c, _)| *c == ch.to_ascii_lowercase()).map_or(50, |(_, code)| *code)
    }

    /// A key press as the tap sees it: the event fields and the text the key
    /// produces with the current layout (UTF-16).
    #[derive(Clone, Copy, Debug, Default)]
    struct Press {
        key_code: KeyCode,
        flags: u64,
        autorepeat: bool,
        user_data: i64,
        units: [u16; 4],
        unit_count: usize,
    }

    impl Press {
        fn text(&self) -> &[u16] {
            self.units.get(..self.unit_count).unwrap_or(&[])
        }

        fn down(&self) -> KeyDown {
            KeyDown {
                key_code: self.key_code,
                flags: self.flags,
                autorepeat: self.autorepeat,
                user_data: self.user_data,
            }
        }
    }

    fn press(ch: char) -> Press {
        let mut units = [0u16; 4];
        let unit_count = ch.encode_utf16(&mut units).len();
        let flags = if ch.is_ascii_uppercase() { FLAG_SHIFT } else { 0 };
        Press { key_code: key_code(ch), flags, autorepeat: false, user_data: 0, units, unit_count }
    }

    fn special(key_code: KeyCode, unit: u16) -> Press {
        Press { key_code, units: [unit, 0, 0, 0], unit_count: 1, ..Press::default() }
    }

    struct Rig {
        logic: TapLogic,
        engine: SharedEngine,
        state: TapState,
        screen: Vec<u16>,
    }

    impl Rig {
        fn new() -> Rig {
            Rig {
                logic: TapLogic::new(),
                engine: SharedEngine::new(Options::default()),
                state: TapState::default(),
                screen: Vec::new(),
            }
        }

        fn send(&mut self, event: Press) -> Decision {
            let typed = || typed_character(event.text());
            let decision = self.logic.key_down(&event.down(), typed, &self.state, &self.engine);
            match &decision.outcome {
                Outcome::Pass => match event.key_code {
                    KEY_BACKSPACE => {
                        self.screen.pop();
                    }
                    KEY_RETURN | KEY_KEYPAD_ENTER => self.screen.push(0x0A),
                    KEY_TAB => self.screen.push(0x09),
                    _ => {
                        if typed_character(event.text()).is_some() && event.flags & !FLAG_SHIFT == 0 {
                            self.screen.extend_from_slice(event.text());
                        }
                    }
                },
                Outcome::Swallow => {}
                Outcome::Deliver { edit, repost_original } => {
                    self.screen.truncate(self.screen.len().saturating_sub(edit.backspaces));
                    self.screen.extend_from_slice(&edit.text);
                    if *repost_original {
                        self.screen.push(if event.key_code == KEY_TAB { 0x09 } else { 0x0A });
                    }
                }
            }
            decision
        }

        fn type_text(&mut self, text: &str) {
            for ch in text.chars() {
                self.send(press(ch));
            }
        }

        fn text(&self) -> String {
            String::from_utf16_lossy(&self.screen)
        }
    }

    #[test]
    fn typing_vietnamese() {
        let mut rig = Rig::new();
        rig.type_text("Xin chaof cacs banj ");
        assert_eq!(rig.text(), "Xin chào các bạn ");
    }

    #[test]
    fn dokeys_own_events_pass_untouched() {
        let mut rig = Rig::new();
        rig.type_text("a");
        let own = Press { user_data: DOKEY_EVENT_TAG, ..press('a') };
        let decision = rig.logic.key_down(&own.down(), || typed_character(own.text()), &rig.state, &rig.engine);
        assert_eq!(decision, Decision::pass());
        // The engine did not see it: the next "a" still makes "â".
        rig.type_text("a");
        assert_eq!(rig.text(), "â");
    }

    #[test]
    fn english_mode_passes_everything() {
        let mut rig = Rig::new();
        rig.state.vietnamese = false;
        rig.type_text("vieetj ");
        assert_eq!(rig.text(), "vieetj ");
        assert_eq!(rig.logic.edited_words(), 0);
    }

    #[test]
    fn key_combo_toggles_once_and_is_swallowed() {
        let mut rig = Rig::new();
        rig.state.hotkey = SwitchHotkey::OptionZ;
        let combo = Press { key_code: KEY_Z, flags: FLAG_ALTERNATE, ..special(KEY_Z, 0x3A9) };
        assert_eq!(rig.send(combo), Decision { outcome: Outcome::Swallow, toggle: true });
        // Held down: still swallowed, but it toggles only once.
        let repeat = Press { autorepeat: true, ..combo };
        assert_eq!(rig.send(repeat), Decision { outcome: Outcome::Swallow, toggle: false });
        // The shortcut works in English mode too.
        rig.state.vietnamese = false;
        assert!(rig.send(combo).toggle);
        // Another modifier on top is a different shortcut.
        let other = Press { flags: FLAG_ALTERNATE | FLAG_COMMAND, ..combo };
        assert_eq!(rig.send(other), Decision::pass());
        assert_eq!(rig.text(), "");
    }

    #[test]
    fn caps_lock_does_not_break_the_key_combo() {
        let mut rig = Rig::new();
        rig.state.hotkey = SwitchHotkey::ControlSpace;
        let combo = Press { flags: FLAG_CONTROL | (1 << 16), ..special(KEY_SPACE, 0x20) };
        assert!(rig.send(combo).toggle);
    }

    #[test]
    fn the_switch_shortcut_starts_a_new_word() {
        let mut rig = Rig::new();
        rig.state.hotkey = SwitchHotkey::ControlSpace;
        rig.type_text("a");
        rig.send(Press { flags: FLAG_CONTROL, ..special(KEY_SPACE, 0x20) });
        rig.type_text("a");
        assert_eq!(rig.text(), "aa");
    }

    #[test]
    fn control_shift_release_toggles() {
        let rig = Rig::new();
        let hotkey = SwitchHotkey::ControlShift;
        assert!(!rig.logic.flags_changed(hotkey, FLAG_CONTROL | FLAG_SHIFT, &rig.engine));
        assert!(rig.logic.flags_changed(hotkey, 0, &rig.engine));
        assert!(!rig.logic.flags_changed(hotkey, 0, &rig.engine));
    }

    #[test]
    fn a_key_or_click_while_control_shift_is_held_cancels_the_toggle() {
        let mut rig = Rig::new();
        let hotkey = SwitchHotkey::ControlShift;
        // ⌃⇧T is a shortcut of the app, not the switch.
        rig.logic.flags_changed(hotkey, FLAG_CONTROL | FLAG_SHIFT, &rig.engine);
        rig.send(Press { flags: FLAG_CONTROL | FLAG_SHIFT, ..press('t') });
        assert!(!rig.logic.flags_changed(hotkey, 0, &rig.engine));
        // ⌃⇧-click.
        rig.logic.flags_changed(hotkey, FLAG_CONTROL | FLAG_SHIFT, &rig.engine);
        rig.logic.mouse_down(&rig.engine);
        assert!(!rig.logic.flags_changed(hotkey, 0, &rig.engine));
    }

    #[test]
    fn shortcuts_and_held_keys_start_a_new_word() {
        let mut rig = Rig::new();
        rig.type_text("a");
        assert_eq!(rig.send(Press { flags: FLAG_COMMAND, ..press('a') }), Decision::pass());
        rig.type_text("a");
        assert_eq!(rig.text(), "aa");

        let mut rig = Rig::new();
        rig.type_text("a");
        assert_eq!(rig.send(Press { autorepeat: true, ..press('a') }), Decision::pass());
        rig.type_text("a");
        assert_eq!(rig.text(), "aaa");
    }

    #[test]
    fn caret_movers_escape_and_forward_delete_start_a_new_word() {
        for key in CARET_MOVERS.into_iter().chain([KEY_ESCAPE, KEY_FORWARD_DELETE]) {
            let mut rig = Rig::new();
            rig.type_text("a");
            assert_eq!(rig.send(special(key, 0xF702)), Decision::pass(), "key {key}");
            rig.type_text("a");
            assert_eq!(rig.text(), "aa", "key {key}");
        }
        assert!(CARET_MOVERS.contains(&KEY_LEFT_ARROW));
    }

    #[test]
    fn keys_without_text_start_a_new_word() {
        let mut rig = Rig::new();
        rig.type_text("a");
        // F5: a function-key code, not a character.
        assert_eq!(rig.send(special(96, 0xF708)), Decision::pass());
        rig.type_text("a");
        assert_eq!(rig.text(), "aa");

        // A dead key produces no text at all.
        let mut rig = Rig::new();
        rig.type_text("a");
        assert_eq!(rig.send(Press { key_code: 14, ..Press::default() }), Decision::pass());
        rig.type_text("a");
        assert_eq!(rig.text(), "aa");
    }

    #[test]
    fn return_and_tab_finish_the_word_then_go_through() {
        let mut rig = Rig::new();
        rig.type_text("thuow");
        rig.send(press('r'));
        let decision = rig.send(special(KEY_RETURN, 0x0D));
        if let Outcome::Deliver { edit, repost_original } = &decision.outcome {
            assert!(*repost_original);
            assert_ne!(edit.text.last(), Some(&0x0D), "the break character is not typed twice");
        }
        assert_eq!(rig.text(), "thuở\n");

        let mut rig = Rig::new();
        rig.type_text("thuowr");
        rig.send(special(KEY_TAB, 0x09));
        assert_eq!(rig.text(), "thuở\t");

        let mut rig = Rig::new();
        rig.type_text("thuowr");
        rig.send(special(KEY_KEYPAD_ENTER, 0x03));
        assert_eq!(rig.text(), "thuở\n");

        // Nothing to fix: the key simply passes.
        let mut rig = Rig::new();
        rig.type_text("ba");
        assert_eq!(rig.send(special(KEY_RETURN, 0x0D)), Decision::pass());
    }

    #[test]
    fn backspace_moves_the_tone_back() {
        let mut rig = Rig::new();
        rig.engine.set_options(Options { modern_tone_style: false, ..Options::default() });
        rig.type_text("hoanf");
        assert_eq!(rig.text(), "hoàn");
        let decision = rig.send(special(KEY_BACKSPACE, 0x7F));
        assert!(matches!(decision.outcome, Outcome::Deliver { repost_original: false, .. }));
        assert_eq!(rig.text(), "hòa");
        // A plain deletion passes through.
        assert_eq!(rig.send(special(KEY_BACKSPACE, 0x7F)), Decision::pass());
        assert_eq!(rig.text(), "hò");
    }

    #[test]
    fn backspace_reopens_the_last_word() {
        let mut rig = Rig::new();
        rig.type_text("xin ");
        rig.send(special(KEY_BACKSPACE, 0x7F));
        rig.type_text("f");
        assert_eq!(rig.text(), "xìn");
    }

    #[test]
    fn escape_undoes_only_when_enabled() {
        let mut rig = Rig::new();
        rig.type_text("tieengs");
        assert_eq!(rig.send(special(KEY_ESCAPE, 0x1B)), Decision::pass());
        assert_eq!(rig.text(), "tiếng");

        let mut rig = Rig::new();
        rig.state.undo_with_esc = true;
        rig.type_text("tieengs");
        let decision = rig.send(special(KEY_ESCAPE, 0x1B));
        assert!(matches!(decision.outcome, Outcome::Deliver { repost_original: false, .. }));
        assert_eq!(rig.text(), "tieengs");
        // Nothing left to undo: Esc reaches the app.
        assert_eq!(rig.send(special(KEY_ESCAPE, 0x1B)), Decision::pass());
    }

    #[test]
    fn counts_each_changed_word_once() {
        let mut rig = Rig::new();
        rig.type_text("vieetj ");
        assert_eq!(rig.logic.edited_words(), 1, "two edits in one word count once");
        rig.type_text("nam ");
        assert_eq!(rig.logic.edited_words(), 1, "a word without marks is not counted");
        rig.type_text("dduowcj khoong ");
        assert_eq!(rig.logic.edited_words(), 3);
    }

    #[test]
    fn korean_reads_letters_by_key_position() {
        let mut rig = Rig::new();
        rig.engine.set_language(Language::Korean);
        rig.state.korean = true;
        // A Dvorak layout would report other characters; the key codes decide.
        for ch in "gksrnr".chars() {
            let event = Press { units: [u16::from(b'x'), 0, 0, 0], unit_count: 1, ..press(ch) };
            rig.send(event);
        }
        assert_eq!(rig.text(), "한국");
        // Shift picks the double consonant: T -> ㅆ.
        let mut rig = Rig::new();
        rig.engine.set_language(Language::Korean);
        rig.state.korean = true;
        rig.type_text("dlTdj");
        assert_eq!(rig.text(), "있어");
    }

    #[test]
    fn the_layout_is_only_asked_for_keys_that_reach_the_engine() {
        let rig = Rig::new();
        let never = || -> Option<char> { panic!("the layout was asked") };
        let own = KeyDown { user_data: DOKEY_EVENT_TAG, ..press('a').down() };
        rig.logic.key_down(&own, never, &rig.state, &rig.engine);
        rig.logic.key_down(&special(KEY_BACKSPACE, 0x7F).down(), never, &rig.state, &rig.engine);
        rig.logic.key_down(&special(KEY_LEFT_ARROW, 0xF702).down(), never, &rig.state, &rig.engine);
        rig.logic.key_down(&KeyDown { flags: FLAG_COMMAND, ..press('a').down() }, never, &rig.state, &rig.engine);
        rig.logic.key_down(&KeyDown { autorepeat: true, ..press('a').down() }, never, &rig.state, &rig.engine);
        let english = TapState { vietnamese: false, ..rig.state };
        rig.logic.key_down(&press('a').down(), never, &english, &rig.engine);
        // Korean reads letters by key position and falls back to the layout otherwise.
        let korean = TapState { korean: true, ..rig.state };
        rig.logic.key_down(&press('a').down(), never, &korean, &rig.engine);
    }
}
