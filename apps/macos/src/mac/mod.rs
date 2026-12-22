// Dokey for macOS - entry point: everything that talks to AppKit and the system.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

mod app_delegate;
mod app_icon;
mod ax;
mod bitmap;
mod control_panel;
mod controls;
mod login_item;
mod macro_editor;
mod marketing;
mod permission;
mod self_test;
pub mod settings;
mod status_icon;
mod tap;
mod updater;
mod util;

use objc2::MainThreadMarker;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};

/// The argument after `flag` on the command line, if both are there.
fn value_after(arguments: &[String], flag: &str) -> Option<String> {
    let index = arguments.iter().position(|argument| argument == flag)?;
    arguments.get(index + 1).cloned()
}

/// Runs the mode the command line asks for, or the menu bar app, and
/// returns the exit code of the process.
pub fn run() -> i32 {
    let arguments: Vec<String> = std::env::args().collect();
    if arguments.iter().any(|argument| argument == "--self-test") {
        return self_test::run();
    }
    let Some(mtm) = MainThreadMarker::new() else {
        eprintln!("Dokey must be started on the main thread.");
        return 1;
    };
    if let Some(directory) = value_after(&arguments, "--render-marketing") {
        return marketing::render(mtm, &directory);
    }
    if let Some(prefix) = value_after(&arguments, "--render-panel") {
        return self_test::render_panel(mtm, &prefix);
    }
    if arguments.iter().any(|argument| argument == "--make-iconset") {
        // Used by build.sh only.
        return match value_after(&arguments, "--make-iconset") {
            Some(directory) => app_icon::make_iconset(&directory),
            None => {
                eprintln!("usage: Dokey --make-iconset <output.iconset>");
                2
            }
        };
    }

    let application = NSApplication::sharedApplication(mtm);
    app_delegate::install(&application, mtm);
    application.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    application.run();
    0
}
