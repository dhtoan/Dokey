// Dokey for macOS - interface language (Vietnamese or Korean).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::sync::OnceLock;

static KOREAN: OnceLock<bool> = OnceLock::new();

/// The interface follows the system language: Korean on a Korean Mac,
/// Vietnamese otherwise. `defaults write com.dhtoan.dokey.mac uiLanguage -string ko`
/// (or `vi`) overrides it; DOKEY_UI=ko does the same for screenshots.
///
/// `forced` is the DOKEY_UI environment variable, `chosen` the `uiLanguage`
/// default and `preferred` the first of the user's preferred languages.
pub fn decide_korean(forced: Option<&str>, chosen: Option<&str>, preferred: Option<&str>) -> bool {
    if let Some(forced) = forced {
        return forced == "ko";
    }
    if let Some(chosen) = chosen {
        return chosen == "ko";
    }
    preferred.is_some_and(|language| language.starts_with("ko"))
}

/// Whether the interface is Korean. Decided once, on first use.
pub fn korean() -> bool {
    *KOREAN.get_or_init(detect)
}

#[cfg(target_os = "macos")]
fn detect() -> bool {
    crate::mac::settings::interface_is_korean()
}

#[cfg(not(target_os = "macos"))]
fn detect() -> bool {
    decide_korean(std::env::var("DOKEY_UI").ok().as_deref(), None, None)
}

/// The Vietnamese text, or its Korean translation on a Korean interface.
/// Both live side by side at each call site so they never drift apart.
pub fn tr<'a>(vietnamese: &'a str, korean_text: &'a str) -> &'a str {
    if korean() {
        korean_text
    } else {
        vietnamese
    }
}

/// A count with dots between the thousands, as Vietnamese writes numbers: 1.284.
pub fn grouped(count: usize) -> String {
    let digits = count.to_string();
    let mut text = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_separated_by_dots() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1284), "1.284");
        assert_eq!(grouped(100000), "100.000");
        assert_eq!(grouped(1234567), "1.234.567");
    }

    #[test]
    fn environment_wins_over_the_stored_choice() {
        assert!(decide_korean(Some("ko"), Some("vi"), Some("vi-VN")));
        assert!(!decide_korean(Some("vi"), Some("ko"), Some("ko-KR")));
        assert!(!decide_korean(Some("en"), Some("ko"), Some("ko-KR")));
    }

    #[test]
    fn stored_choice_wins_over_the_system_language() {
        assert!(decide_korean(None, Some("ko"), Some("vi-VN")));
        assert!(!decide_korean(None, Some("vi"), Some("ko-KR")));
    }

    #[test]
    fn system_language_decides_otherwise() {
        assert!(decide_korean(None, None, Some("ko-KR")));
        assert!(decide_korean(None, None, Some("ko")));
        assert!(!decide_korean(None, None, Some("vi-VN")));
        assert!(!decide_korean(None, None, Some("en-US")));
        assert!(!decide_korean(None, None, None));
    }
}
