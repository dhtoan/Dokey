// Dokey for macOS - the names, defaults and meaning of the stored preferences.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use dokey_core::{parse_macros, Encoding, InputMethod, Language, Options};

/// Keys in the user defaults of `com.dhtoan.dokey.mac`. They are the ones the
/// Swift versions of Dokey used, so an update keeps every setting.
pub mod key {
    pub const VIETNAMESE: &str = "vietnamese";
    pub const METHOD: &str = "inputMethod";
    pub const ENCODING: &str = "encoding";
    pub const MODERN_TONE: &str = "modernToneStyle";
    pub const SPELLING: &str = "checkSpelling";
    pub const HOTKEY: &str = "switchHotkey";
    pub const REMEMBER_PER_APP: &str = "rememberModePerApp";
    pub const PER_APP_MODES: &str = "perAppModes";
    pub const SLOW_MACHINE: &str = "slowMachineMode";
    pub const QUICK_TELEX: &str = "quickTelex";
    pub const UNDO_WITH_ESC: &str = "undoWithEsc";
    pub const MACROS_ON: &str = "macrosEnabled";
    pub const MACRO_TEXT: &str = "macroText";
    pub const EXCLUDED: &str = "excludedApps";
    pub const LAST_UPDATE_CHECK: &str = "lastUpdateCheck";
    pub const AUTO_UPDATE: &str = "autoCheckUpdates";
    pub const SKIPPED_VERSION: &str = "skippedVersion";
    pub const UPDATED_FROM: &str = "updatedFrom";
    /// Advanced, set with `defaults write`: see `AppKind::profile`.
    pub const TUNING: &str = "tuning";
    pub const DEBUG_LOG: &str = "debugLog";
    /// Typing language: "vi" or "ko".
    pub const LANGUAGE: &str = "language";
    /// Interface language: "vi" or "ko"; follows the system when absent.
    pub const UI_LANGUAGE: &str = "uiLanguage";
}

/// The bundle identifier, which is also the name of the preferences domain.
pub const BUNDLE_ID: &str = "com.dhtoan.dokey.mac";

/// What a new user starts with in the shortcut editor.
pub const SAMPLE_MACROS: &str = "\
# Gõ tắt: mỗi dòng \"từ tắt = nội dung\". Gõ từ tắt rồi dấu cách để thay.
# Viết hoa từ tắt để viết hoa nội dung: vn -> Việt Nam, Vn, VN -> VIỆT NAM.
vn = Việt Nam
ko = không
dc = được
btw = by the way";

/// Stored numbers of the input methods (the values of the old C API).
pub const METHOD_TELEX: isize = 0;
pub const METHOD_VNI: isize = 1;
/// Stored numbers of the encodings.
pub const ENCODING_UNICODE: isize = 0;
pub const ENCODING_COMBINING: isize = 1;

/// Anything that is not VNI types Telex, so a damaged preference still types.
pub fn method_from_raw(raw: isize) -> InputMethod {
    if raw == METHOD_VNI {
        InputMethod::Vni
    } else {
        InputMethod::Telex
    }
}

pub fn encoding_from_raw(raw: isize) -> Encoding {
    if raw == ENCODING_COMBINING {
        Encoding::UnicodeCombining
    } else {
        Encoding::Unicode
    }
}

/// "vi" (default) or "ko" (Korean 2-beolsik). `forced` is the DOKEY_LANG
/// environment variable (screenshots), `stored` the `language` preference.
pub fn language_code(forced: Option<&str>, stored: Option<&str>) -> &'static str {
    match forced.or(stored) {
        Some("ko") => "ko",
        _ => "vi",
    }
}

pub fn language_from_code(code: &str) -> Language {
    if code == "ko" {
        Language::Korean
    } else {
        Language::Vietnamese
    }
}

pub fn engine_options(method: isize, encoding: isize, modern_tone: bool, spelling: bool, quick_telex: bool) -> Options {
    Options {
        method: method_from_raw(method),
        encoding: encoding_from_raw(encoding),
        modern_tone_style: modern_tone,
        check_spelling: spelling,
        quick_telex,
    }
}

/// Number of shortcuts in the shortcut text: the ones the engine will use.
pub fn macro_count(text: &str) -> usize {
    parse_macros(text).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_numbers_match_the_old_c_api() {
        // DOKEY_TELEX = 0, DOKEY_VNI = 1, DOKEY_UNICODE = 0, DOKEY_UNICODE_COMBINING = 1.
        assert_eq!(method_from_raw(0), InputMethod::Telex);
        assert_eq!(method_from_raw(1), InputMethod::Vni);
        assert_eq!(encoding_from_raw(0), Encoding::Unicode);
        assert_eq!(encoding_from_raw(1), Encoding::UnicodeCombining);
    }

    #[test]
    fn unknown_numbers_fall_back_to_the_defaults() {
        assert_eq!(method_from_raw(7), InputMethod::Telex);
        assert_eq!(method_from_raw(-1), InputMethod::Telex);
        assert_eq!(encoding_from_raw(2), Encoding::Unicode);
    }

    #[test]
    fn default_preferences_give_the_default_engine() {
        // The registered defaults: Telex, Unicode, modern tones, spelling on, no Quick Telex.
        assert_eq!(engine_options(METHOD_TELEX, ENCODING_UNICODE, true, true, false), Options::default());
    }

    #[test]
    fn options_follow_the_preferences() {
        let options = engine_options(METHOD_VNI, ENCODING_COMBINING, false, false, true);
        assert_eq!(
            options,
            Options {
                method: InputMethod::Vni,
                encoding: Encoding::UnicodeCombining,
                modern_tone_style: false,
                check_spelling: false,
                quick_telex: true
            }
        );
    }

    #[test]
    fn typing_language() {
        assert_eq!(language_code(None, None), "vi");
        assert_eq!(language_code(None, Some("ko")), "ko");
        assert_eq!(language_code(None, Some("vi")), "vi");
        assert_eq!(language_code(None, Some("fr")), "vi");
        // The environment variable wins, whatever it says.
        assert_eq!(language_code(Some("ko"), Some("vi")), "ko");
        assert_eq!(language_code(Some("vi"), Some("ko")), "vi");
        assert_eq!(language_code(Some(""), Some("ko")), "vi");
        assert_eq!(language_from_code("ko"), Language::Korean);
        assert_eq!(language_from_code("vi"), Language::Vietnamese);
        assert_eq!(language_from_code(""), Language::Vietnamese);
    }

    #[test]
    fn sample_macros() {
        assert_eq!(macro_count(SAMPLE_MACROS), 4);
        assert!(SAMPLE_MACROS.starts_with("# Gõ tắt"));
        assert!(SAMPLE_MACROS.ends_with("btw = by the way"));
        let macros = parse_macros(SAMPLE_MACROS);
        assert_eq!(macros.first().map(|m| (m.key.as_str(), m.text.as_str())), Some(("vn", "Việt Nam")));
    }

    #[test]
    fn macro_counts() {
        assert_eq!(macro_count(""), 0);
        assert_eq!(macro_count("# only a comment\n\n"), 0);
        assert_eq!(macro_count("a = b\nc: d\nno separator\n"), 2);
    }

    #[test]
    fn preference_keys_are_unchanged() {
        // Renaming any of these would lose the settings of existing users.
        let keys = [
            key::VIETNAMESE,
            key::METHOD,
            key::ENCODING,
            key::MODERN_TONE,
            key::SPELLING,
            key::HOTKEY,
            key::REMEMBER_PER_APP,
            key::PER_APP_MODES,
            key::SLOW_MACHINE,
            key::QUICK_TELEX,
            key::UNDO_WITH_ESC,
            key::MACROS_ON,
            key::MACRO_TEXT,
            key::EXCLUDED,
            key::LAST_UPDATE_CHECK,
            key::AUTO_UPDATE,
            key::SKIPPED_VERSION,
            key::UPDATED_FROM,
            key::TUNING,
            key::DEBUG_LOG,
            key::LANGUAGE,
            key::UI_LANGUAGE,
        ];
        let expected = [
            "vietnamese",
            "inputMethod",
            "encoding",
            "modernToneStyle",
            "checkSpelling",
            "switchHotkey",
            "rememberModePerApp",
            "perAppModes",
            "slowMachineMode",
            "quickTelex",
            "undoWithEsc",
            "macrosEnabled",
            "macroText",
            "excludedApps",
            "lastUpdateCheck",
            "autoCheckUpdates",
            "skippedVersion",
            "updatedFrom",
            "tuning",
            "debugLog",
            "language",
            "uiLanguage",
        ];
        assert_eq!(keys, expected);
        assert_eq!(BUNDLE_ID, "com.dhtoan.dokey.mac");
    }
}
