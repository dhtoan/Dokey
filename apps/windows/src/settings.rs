// Dokey for Windows - user settings.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The values live in HKCU\Software\Dokey (see `registry.rs`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use dokey_core::{Encoding, InputMethod, Language, Options};
/// The key that switches typing on and off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hotkey {
    #[default]
    CtrlShift = 0,
    AltZ = 1,
}

/// Typed before deletions so a selected inline completion is replaced, not
/// deleted in place of the letter (see `inject.rs`).
pub const SELECTION_GUARD: u16 = 0x00B7; // MIDDLE DOT
/// `selection_guard` value: press the Delete key instead of typing a guard.
pub const GUARD_DELETE: u16 = 0xFFFF;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Typing on (Vietnamese or Korean); off: the keys go through.
    pub vietnamese: bool,
    pub language: Language,
    pub method: InputMethod,
    pub check_spelling: bool,
    /// hoà, khoẻ, thuý
    pub modern_tone: bool,
    pub hotkey: Hotkey,
    pub chromium_pause_ms: u32,
    /// Registry only: writes %TEMP%\dokey-debug.log.
    pub debug_log: bool,
    /// Registry only: character typed before deletions ([`SELECTION_GUARD`]),
    /// [`GUARD_DELETE`] for the Delete key, 0 for none.
    pub selection_guard: u16,
    /// cc gg kk nn pp qq tt -> ch gi kh ng ph qu th at a word start.
    pub quick_telex: bool,
    /// Esc turns the current word back into its keys.
    pub esc_undo: bool,
    pub macros_enabled: bool,
    /// "shortcut = text" lines, # for comments.
    pub macros: String,
    /// Lower-case exe names, always English.
    pub excluded_apps: Vec<String>,
    /// Look for a new release in the background and say so.
    pub auto_check_updates: bool,
    /// A release the user chose to skip.
    pub skipped_version: String,
    /// Seconds since 1970 of the last successful check.
    pub last_update_check: u64,
}

pub const DEFAULT_MACROS: &str = "\
# Gõ tắt: mỗi dòng \"từ tắt = nội dung\". Gõ từ tắt rồi dấu cách để thay.\n\
# Viết hoa từ tắt để viết hoa nội dung: vn -> Việt Nam, Vn, VN -> VIỆT NAM.\n\
vn = Việt Nam\n\
ko = không\n\
dc = được\n\
btw = by the way\n";

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            vietnamese: true,
            language: Language::Vietnamese,
            method: InputMethod::Telex,
            check_spelling: true,
            modern_tone: true,
            hotkey: Hotkey::CtrlShift,
            chromium_pause_ms: 12,
            debug_log: false,
            selection_guard: SELECTION_GUARD,
            quick_telex: false,
            esc_undo: false,
            macros_enabled: true,
            macros: DEFAULT_MACROS.to_string(),
            excluded_apps: Vec::new(),
            auto_check_updates: true,
            skipped_version: String::new(),
            last_update_check: 0,
        }
    }
}

impl Settings {
    /// What the engine needs to know.
    pub fn engine_options(&self) -> Options {
        Options {
            method: self.method,
            encoding: Encoding::Unicode,
            modern_tone_style: self.modern_tone,
            check_spelling: self.check_spelling,
            quick_telex: self.quick_telex,
        }
    }

    pub fn is_excluded(&self, exe: &str) -> bool {
        !exe.is_empty() && self.excluded_apps.iter().any(|app| app == exe)
    }

    pub fn set_excluded(&mut self, exe: &str, excluded: bool) {
        self.excluded_apps.retain(|app| app != exe);
        if excluded && !exe.is_empty() {
            self.excluded_apps.push(exe.to_string());
        }
    }
}

// ---- the settings shared by the tray, the panel and the tests ---------------

static CURRENT: Mutex<Option<Settings>> = Mutex::new(None);

fn current() -> MutexGuard<'static, Option<Settings>> {
    CURRENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A copy of the settings the user interface works on.
pub fn get() -> Settings {
    current().get_or_insert_with(Settings::default).clone()
}

/// Changes the shared settings. The closure must not call back into this
/// module. The caller then saves and applies them (see `main.rs`).
pub fn update<R>(change: impl FnOnce(&mut Settings) -> R) -> R {
    change(current().get_or_insert_with(Settings::default))
}

/// Replaces the shared settings.
pub fn set(settings: Settings) {
    *current() = Some(settings);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_apps() {
        let mut s = Settings::default();
        assert!(!s.is_excluded("chrome.exe"));
        s.set_excluded("chrome.exe", true);
        s.set_excluded("chrome.exe", true);
        s.set_excluded("", true);
        assert_eq!(s.excluded_apps, ["chrome.exe"]);
        assert!(s.is_excluded("chrome.exe") && !s.is_excluded(""));
        s.set_excluded("chrome.exe", false);
        assert!(s.excluded_apps.is_empty());
    }

    #[test]
    fn engine_options_follow_the_settings() {
        let s = Settings { method: InputMethod::Vni, modern_tone: false, quick_telex: true, ..Settings::default() };
        let o = s.engine_options();
        assert_eq!(
            (o.method, o.modern_tone_style, o.check_spelling, o.quick_telex),
            (InputMethod::Vni, false, true, true)
        );
    }
}
