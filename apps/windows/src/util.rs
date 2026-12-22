// Dokey for Windows - small helpers shared by the modules.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::sync::atomic::{AtomicI8, Ordering};

#[cfg(windows)]
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

/// The version shown in the panel, the updater and the file properties.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Resource id of the application icon (see `build.rs`).
pub const IDI_DOKEY: u16 = 1;

/// UTF-16 with a terminating NUL, for the `W` functions of Win32.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Text from a UTF-16 buffer, up to the first NUL (or the whole buffer).
pub fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&unit| unit == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

/// `MAKEINTRESOURCEW`: a resource id as the pointer the API expects.
pub fn int_resource(id: u16) -> *const u16 {
    id as usize as *const u16
}

const LANG_KOREAN: u16 = 0x12;

static UI_KOREAN: AtomicI8 = AtomicI8::new(-1); // -1: follow Windows

/// The user interface follows Windows: Korean when the display language is
/// Korean, Vietnamese otherwise. `--ui-lang ko|vi` overrides it (CI renders
/// both).
pub fn ui_korean() -> bool {
    match UI_KOREAN.load(Ordering::Relaxed) {
        -1 => {
            // SAFETY: no arguments, no side effects.
            #[cfg(windows)]
            let primary = unsafe { GetUserDefaultUILanguage() } & 0x3FF;
            #[cfg(not(windows))]
            let primary = 0;
            let korean = primary == LANG_KOREAN;
            UI_KOREAN.store(korean as i8, Ordering::Relaxed);
            korean
        }
        value => value == 1,
    }
}

pub fn set_ui_korean(korean: bool) {
    UI_KOREAN.store(korean as i8, Ordering::Relaxed);
}

/// Picks the Vietnamese or the Korean text for the user interface.
pub fn tr<'a>(vi: &'a str, ko: &'a str) -> &'a str {
    if ui_korean() {
        ko
    } else {
        vi
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_strings_round_trip() {
        let buffer = wide("Tiếng Việt 한국어");
        assert_eq!(buffer.last(), Some(&0));
        assert_eq!(from_wide(&buffer), "Tiếng Việt 한국어");
        assert_eq!(from_wide(&[0x61, 0x62]), "ab");
    }

    #[test]
    fn ui_language_override() {
        set_ui_korean(true);
        assert_eq!(tr("Thoát", "종료"), "종료");
        set_ui_korean(false);
        assert_eq!(tr("Thoát", "종료"), "Thoát");
    }
}
