// Dokey for Windows.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The modules without Win32 calls (`input`, `release`, `settings`, `util`)
// build and are tested on every platform; the rest is Windows only.

#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

mod input;
mod release;
mod settings;
mod util;

#[cfg(test)]
mod input_tests;

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod keyboard;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod updater;

#[cfg(windows)]
fn main() {
    std::process::exit(app::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Dokey for Windows runs on Windows only. On macOS build apps/macos.");
    std::process::exit(1);
}
