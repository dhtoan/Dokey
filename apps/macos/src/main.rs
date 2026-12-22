// Dokey for macOS - menu bar application.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

// The modules below hold everything that does not need AppKit, so their
// unit tests run on any system. On other systems nothing uses them but the
// tests, which is not worth a warning per function.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

mod apps;
mod delivery;
mod engine;
mod json;
mod keys;
mod l10n;
mod launch_agent;
mod prefs;
mod release;
mod self_checks;
mod tap_logic;
mod text_box;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
fn main() {
    std::process::exit(mac::run());
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Dokey for macOS builds on macOS only (Dokey Core {}).", dokey_core::VERSION);
    std::process::exit(1);
}
