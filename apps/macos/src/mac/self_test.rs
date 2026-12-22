// Dokey for macOS - `Dokey --self-test`: checks the bundled engine and app
// classification without a window, keyboard or Accessibility permission (used by CI).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use objc2::MainThreadMarker;
use objc2_app_kit::NSApplicationActivationPolicy;

use objc2_foundation::NSBundle;

use super::bitmap::{cached, write_png};
use super::control_panel::ControlPanel;
use super::util::app;
use super::{status_icon, updater};
use crate::prefs::BUNDLE_ID;
use crate::self_checks::{self, Check};

/// Returns the exit code of the process.
pub fn run() -> i32 {
    let mut checks = self_checks::run();

    let icon = status_icon::image(true, false);
    checks.push(Check::of("status icon", icon.isTemplate() && icon.size().width > 0.0));
    checks.push(Check::new(
        "sha-256",
        digest_of_abc(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    ));
    // Inside Dokey.app: the preferences domain, so settings survive an update.
    if let Some(identifier) = NSBundle::mainBundle().bundleIdentifier() {
        checks.push(Check::new("bundle identifier", identifier.to_string(), BUNDLE_ID));
    }

    for check in &checks {
        println!("{}", check.line());
    }
    let failures = checks.iter().filter(|check| !check.passed()).count();
    println!("{}", self_checks::summary(failures));
    i32::from(failures != 0)
}

/// The digest the updater computes for a file holding "abc" (the standard
/// test vector), so that a download is never compared with a wrong one.
fn digest_of_abc() -> String {
    let path = std::env::temp_dir().join(format!("dokey-self-test-{}.txt", std::process::id()));
    if std::fs::write(&path, "abc").is_err() {
        return "cannot write a temporary file".to_string();
    }
    let digest = updater::sha256_of(&path.to_string_lossy());
    // Nothing depends on the file being gone.
    let _ = std::fs::remove_file(&path);
    digest.unwrap_or_else(|| "nil".to_string())
}

/// Draws every control panel page into PNG files (for design review): <prefix>-1.png …
pub fn render_panel(mtm: MainThreadMarker, prefix: &str) -> i32 {
    app(mtm).setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    let panel = ControlPanel::new(mtm);
    panel.refresh();
    let Some(view) = panel.content_view() else { return 1 };
    for page in 0..5 {
        panel.show_page(page);
        view.layoutSubtreeIfNeeded();
        let written = cached(&view).is_some_and(|rep| write_png(&rep, &format!("{prefix}-{}.png", page + 1)));
        if !written {
            return 1;
        }
    }
    0
}
