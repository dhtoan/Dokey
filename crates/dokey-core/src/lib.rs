// Dokey Core - Vietnamese (Telex, VNI) and Korean (2-beolsik) input engine.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

//! Dokey Core turns key presses into text edits.
//!
//! The engine never touches the screen. A platform layer (the macOS and
//! Windows apps, or your own program) feeds it one character per key press and
//! applies the [`Edit`] it gets back: delete `backspaces` characters, then
//! insert `insert`. When `handled` is `false`, the original key simply goes
//! through.
//!
//! ```
//! use dokey_core::{Engine, Options};
//!
//! assert_eq!(Engine::simulate("tieengs Vieetj ", &Options::default()), "tiếng Việt ");
//!
//! let mut engine = Engine::new(Options::default());
//! assert!(!engine.key('a').handled); // "a" passes through
//! let edit = engine.key('a'); // "aa" -> "â"
//! assert_eq!((edit.handled, edit.backspaces, edit.insert.as_str()), (true, 1, "â"));
//! ```
//!
//! The crate has no dependencies and no `unsafe` code.

#![forbid(unsafe_code)]

mod engine;
pub mod hangul;
pub mod vietnamese;

pub use engine::{Edit, Encoding, Engine, InputMethod, Macro, Options, MAX_WORD_KEYS};
pub use hangul::HangulEngine;

/// The version of this crate (and of the Dokey apps built from it).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The language Dokey types while it is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    Vietnamese,
    /// Korean, 2-beolsik: send letter keys by their US/ABC position
    /// ("gksrnr" types 한국). Ignores the Vietnamese options, macros and undo.
    Korean,
}

/// Reads text shortcuts from lines of `shortcut = expansion` (or
/// `shortcut: expansion`). Lines starting with `#` are comments.
pub fn parse_macros(lines: &str) -> Vec<Macro> {
    let blank = |c: char| c == ' ' || c == '\t';
    lines
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let separator = line.find('=').or_else(|| line.find(':'))?;
            let key = line[..separator].trim_matches(blank);
            let text = line[separator + 1..].trim_matches(blank);
            (!key.is_empty() && !text.is_empty()).then(|| Macro { key: key.to_string(), text: text.to_string() })
        })
        .collect()
}

/// Both engines behind one switch: what a platform layer drives.
#[derive(Clone, Debug, Default)]
pub struct Dokey {
    vietnamese: Engine,
    korean: HangulEngine,
    language: Language,
}

impl Dokey {
    pub fn new(options: Options) -> Dokey {
        Dokey { vietnamese: Engine::new(options), korean: HangulEngine::new(), language: Language::Vietnamese }
    }

    pub fn options(&self) -> &Options {
        self.vietnamese.options()
    }

    /// Changes the Vietnamese settings and starts a new word.
    pub fn set_options(&mut self, options: Options) {
        self.vietnamese.set_options(options);
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// Switches language and starts a new word.
    pub fn set_language(&mut self, language: Language) {
        self.language = language;
        self.reset();
    }

    /// See [`Engine::set_macros`].
    pub fn set_macros(&mut self, macros: &[Macro]) {
        self.vietnamese.set_macros(macros);
    }

    /// A printable character typed by the user.
    pub fn key(&mut self, ch: char) -> Edit {
        match self.language {
            Language::Vietnamese => self.vietnamese.key(ch),
            Language::Korean => self.korean.key(ch),
        }
    }

    /// Backspace on a platform that only lets the key through.
    pub fn backspace(&mut self) {
        match self.language {
            Language::Vietnamese => self.vietnamese.backspace(),
            // A plain Backspace removed a whole syllable: start over.
            Language::Korean => self.korean.reset(),
        }
    }

    /// Backspace on a platform that can apply edits. See
    /// [`Engine::backspace_edit`] and [`HangulEngine::backspace_edit`].
    pub fn backspace_edit(&mut self) -> Edit {
        match self.language {
            Language::Vietnamese => self.vietnamese.backspace_edit(),
            Language::Korean => self.korean.backspace_edit(),
        }
    }

    /// Undo the marks of the current word (tiếng -> tieesng), e.g. on Esc.
    pub fn undo(&mut self) -> Edit {
        match self.language {
            Language::Vietnamese => self.vietnamese.undo(),
            Language::Korean => Edit::pass(),
        }
    }

    /// Start a new word.
    pub fn reset(&mut self) {
        self.vietnamese.reset();
        self.korean.reset();
    }

    /// The word currently shown, as the active engine believes it.
    pub fn current_word(&self) -> String {
        match self.language {
            Language::Vietnamese => self.vietnamese.current_word(),
            Language::Korean => self.korean.current_word(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macro_lines() {
        let macros =
            parse_macros("# comment\nbtw = by the way\r\nvn:Việt Nam\n\n =x\nempty=\nurl = https://dokey.app\n");
        let pairs: Vec<(&str, &str)> = macros.iter().map(|m| (m.key.as_str(), m.text.as_str())).collect();
        assert_eq!(pairs, [("btw", "by the way"), ("vn", "Việt Nam"), ("url", "https://dokey.app")]);
    }

    #[test]
    fn language_switch() {
        let mut dokey = Dokey::new(Options::default());
        assert_eq!(dokey.key('a').insert, "");
        assert_eq!(dokey.key('a').insert, "â");
        dokey.set_language(Language::Korean);
        assert_eq!(dokey.current_word(), "");
        let typed: String = "gks".chars().map(|c| dokey.key(c)).last().map(|e| e.insert).unwrap_or_default();
        assert_eq!(typed, "한");
        assert!(!dokey.undo().handled);
    }
}
