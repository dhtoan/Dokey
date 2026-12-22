// Dokey for macOS - thread-safe wrapper around Dokey Core.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::sync::{Mutex, MutexGuard, PoisonError};

use dokey_core::{parse_macros, Dokey, Edit, Language, Options};

/// The result of one key press: delete `backspaces` characters, then insert
/// `text` (UTF-16, the unit key events carry).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EngineEdit {
    pub backspaces: usize,
    pub text: Vec<u16>,
}

/// The longest text one edit may carry, in UTF-16 units: the limit of the C
/// API (`DOKEY_MAX_EDIT`) that Dokey for macOS has always had. A longer one
/// (a very long shortcut) is dropped and the key goes through. It also bounds
/// the time one key can keep the event tap busy.
pub const MAX_EDIT_UNITS: usize = 256;

/// The engine is driven from the event-tap thread, while settings change on
/// the main thread, so every call goes through one lock.
#[derive(Debug)]
pub struct SharedEngine {
    dokey: Mutex<Dokey>,
}

impl SharedEngine {
    pub fn new(options: Options) -> SharedEngine {
        SharedEngine { dokey: Mutex::new(Dokey::new(options)) }
    }

    /// The engine holds plain data, so a panic elsewhere while the lock was
    /// held cannot leave it half-updated in a way that matters: keep typing.
    fn lock(&self) -> MutexGuard<'_, Dokey> {
        self.dokey.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_options(&self, options: Options) {
        self.lock().set_options(options);
    }

    /// Only a change starts a new word, so calling it again with the same
    /// language (every 2 s) is harmless.
    pub fn set_language(&self, language: Language) {
        let mut dokey = self.lock();
        if dokey.language() != language {
            dokey.set_language(language);
        }
    }

    /// Runs one engine call and turns its answer into what the tap replays.
    fn edit(&self, action: impl FnOnce(&mut Dokey) -> Edit) -> Option<EngineEdit> {
        let mut dokey = self.lock();
        let edit = action(&mut dokey);
        if !edit.handled {
            return None;
        }
        let text: Vec<u16> = edit.insert.encode_utf16().collect();
        if text.len() > MAX_EDIT_UNITS {
            dokey.reset(); // cannot be replayed: give up on this word
            return None;
        }
        Some(EngineEdit { backspaces: edit.backspaces, text })
    }

    /// Returns `None` when the original key should go through unchanged.
    pub fn key(&self, ch: char) -> Option<EngineEdit> {
        self.edit(|dokey| dokey.key(ch))
    }

    /// Backspace: `None` lets it through; an edit replaces it (the tone moved back).
    pub fn backspace_edit(&self) -> Option<EngineEdit> {
        self.edit(Dokey::backspace_edit)
    }

    /// Esc: the current word as typed (tiếng -> tieesng), or `None` if it has no marks.
    pub fn undo(&self) -> Option<EngineEdit> {
        self.edit(Dokey::undo)
    }

    /// Lines of `shortcut = expansion`; an empty string turns shortcuts off.
    pub fn set_macros(&self, lines: &str) {
        self.lock().set_macros(&parse_macros(lines));
    }

    pub fn reset(&self) {
        self.lock().reset();
    }

    /// Types `keys` into an in-memory buffer the way the event tap would
    /// (used by `--self-test` and the unit tests).
    pub fn simulate(&self, keys: &str) -> String {
        self.reset();
        let mut buffer: Vec<u16> = Vec::new();
        for ch in keys.chars() {
            match self.key(ch) {
                Some(edit) => {
                    buffer.truncate(buffer.len().saturating_sub(edit.backspaces));
                    buffer.extend_from_slice(&edit.text);
                }
                None => buffer.extend(ch.encode_utf16(&mut [0; 2]).iter()),
            }
        }
        self.reset();
        String::from_utf16_lossy(&buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dokey_core::{Encoding, InputMethod};

    fn telex() -> SharedEngine {
        SharedEngine::new(Options::default())
    }

    #[test]
    fn an_edit_longer_than_the_limit_is_dropped() {
        let engine = telex();
        // The edit carries the expansion and the space that ends the word.
        let fits = "a".repeat(MAX_EDIT_UNITS - 1);
        engine.set_macros(&format!("ok = {fits}\nlong = {fits}a"));
        assert_eq!(engine.simulate("ok "), format!("{fits} "));
        // The space goes through and the shortcut stays as typed.
        assert_eq!(engine.simulate("long "), "long ");
        // The word was given up, not left half-typed in the engine.
        assert_eq!(engine.simulate("vieetj "), "việt ");
    }

    // The engine checks of SelfTest.swift.

    #[test]
    fn telex_typing() {
        let engine = telex();
        assert_eq!(engine.simulate("Xin chaof cacs banj "), "Xin chào các bạn ");
        assert_eq!(engine.simulate("dduowngf "), "đường ");
        assert_eq!(engine.simulate("windows chrome "), "windows chrome ");
        assert_eq!(engine.simulate("thuowr "), "thuở ");
        assert_eq!(engine.simulate("aaa "), "aa ");
    }

    #[test]
    fn vni_typing_with_the_old_tone_style() {
        let engine =
            SharedEngine::new(Options { method: InputMethod::Vni, modern_tone_style: false, ..Options::default() });
        assert_eq!(engine.simulate("Vie65t Nam "), "Việt Nam ");
        assert_eq!(engine.simulate("hoa2 "), "hòa ");
    }

    #[test]
    fn macros_quick_telex_and_undo() {
        let engine = SharedEngine::new(Options { quick_telex: true, ..Options::default() });
        engine.set_macros("vn = Việt Nam");
        assert_eq!(engine.simulate("vn "), "Việt Nam ");
        assert_eq!(engine.simulate("ccaof "), "chào ");
        assert_eq!(engine.simulate("DDawks Lawks "), "Đắk Lắk ");

        engine.reset();
        for ch in "tieengs".chars() {
            engine.key(ch);
        }
        let edit = engine.undo().expect("a word with marks can be undone");
        assert_eq!((edit.backspaces, String::from_utf16_lossy(&edit.text)), (3, "eengs".to_string()));

        // Turning shortcuts off: an empty list.
        engine.set_macros("");
        assert_eq!(engine.simulate("vn "), "vn ");
    }

    #[test]
    fn korean() {
        let engine = telex();
        engine.set_language(Language::Korean);
        assert_eq!(engine.simulate("dkssudgktpdy gksrnr"), "안녕하세요 한국");
        assert_eq!(engine.simulate("rkqtdl dlTdj"), "값이 있어");
        assert!(engine.undo().is_none());
    }

    #[test]
    fn setting_the_same_language_keeps_the_word() {
        let engine = telex();
        assert!(engine.key('a').is_none());
        engine.set_language(Language::Vietnamese); // what the 2 s timer does
        let edit = engine.key('a').expect("aa -> â");
        assert_eq!((edit.backspaces, String::from_utf16_lossy(&edit.text)), (1, "â".to_string()));

        // A real change starts a new word.
        engine.set_language(Language::Korean);
        engine.set_language(Language::Vietnamese);
        assert!(engine.key('a').is_none());
    }

    #[test]
    fn edits_are_utf16() {
        let engine = SharedEngine::new(Options { encoding: Encoding::UnicodeCombining, ..Options::default() });
        assert!(engine.key('a').is_none());
        let edit = engine.key('s').expect("as -> a + combining acute");
        assert_eq!(edit.text.last(), Some(&0x0301));
    }

    #[test]
    fn a_poisoned_lock_keeps_working() {
        let engine = std::sync::Arc::new(telex());
        let other = std::sync::Arc::clone(&engine);
        let result = std::thread::spawn(move || {
            let _guard = other.dokey.lock();
            panic!("poison the lock");
        })
        .join();
        assert!(result.is_err());
        assert_eq!(engine.simulate("vieetj "), "việt ");
    }
}
