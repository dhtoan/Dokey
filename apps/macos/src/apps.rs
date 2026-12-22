// Dokey for macOS - sorts apps by how carefully synthetic keys must be sent.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use crate::l10n::tr;

/// Chromium browsers and Electron apps handle key events in a separate
/// renderer process. When Backspace and the replacement text arrive back to
/// back, a busy renderer can apply them out of order, so letters get jumbled,
/// doubled or lost. Those apps get select-then-type and short pauses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AppKind {
    Browser,
    Electron,
    #[default]
    Normal,
}

impl AppKind {
    /// The name used in the `tuning` preference and in the debug log.
    pub fn raw_value(self) -> &'static str {
        match self {
            AppKind::Browser => "browser",
            AppKind::Electron => "electron",
            AppKind::Normal => "normal",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            AppKind::Browser => tr("trình duyệt", "브라우저"),
            AppKind::Electron => "Electron/IDE",
            AppKind::Normal => tr("thường", "일반"),
        }
    }

    /// How synthetic keys are sent to this kind of app. `tuning` overrides
    /// the defaults without a rebuild, e.g.
    /// `defaults write com.dhtoan.dokey.mac tuning -dict electron.settle -int 20000`
    /// (keys: <kind>.step, <kind>.settle, <kind>.tail in microseconds, <kind>.units,
    /// <kind>.select, <kind>.textKey: virtual key for text events, -2 = automatic,
    /// -1 = the key just typed, <kind>.textUp: 0 to send text as key-down only).
    pub fn profile(self, slow_machine: bool, tuning: &Tuning) -> DeliveryProfile {
        let mut p = match self {
            // Select-then-type: rich editors (ProseMirror in Claude, Notion) can ignore
            // synthetic Backspaces, and address bars spend one on the inline suggestion.
            // No pauses: the events are posted at the tap's own position, so they are
            // already ahead of the next key, and sleeping inside the tap only delays
            // the user's next key (other Vietnamese IMEs found the same).
            AppKind::Browser | AppKind::Electron => DeliveryProfile {
                select: true,
                // Address bars and search boxes select an inline completion after the
                // caret; Shift+← then only shrinks that selection ("dd" gave "dđ").
                clear_selection: self == AppKind::Browser,
                ..DeliveryProfile::BASE
            },
            // Shift+← is an escape sequence in Terminal, so normal apps get Backspace.
            AppKind::Normal => DeliveryProfile::BASE,
        };
        if slow_machine && self != AppKind::Normal {
            // A short breather for old Macs (the "Tương thích máy chậm" switch).
            p.settle = 2_000;
        }
        let number = |key: &str| tuning.get(self.raw_value(), key);
        if let Some(v) = number("step") {
            p.step = clamp_micros(v, 100_000);
        }
        if let Some(v) = number("settle") {
            p.settle = clamp_micros(v, 200_000);
        }
        if let Some(v) = number("units") {
            p.units_per_event = usize::try_from(v.clamp(1, 20)).unwrap_or(1);
        }
        if let Some(v) = number("select") {
            p.select = v != 0;
        }
        if let Some(v) = number("tail") {
            p.tail = clamp_micros(v, 200_000);
        }
        if let Some(v) = number("textKey") {
            p.text_key = i32::try_from(v.clamp(-2, 127)).unwrap_or(-2);
        }
        if let Some(v) = number("textUp") {
            p.text_up = v != 0;
        }
        p
    }
}

fn clamp_micros(value: i64, max: i64) -> u32 {
    u32::try_from(value.clamp(0, max)).unwrap_or(0)
}

/// The `tuning` preference: numbers by "<kind>.<setting>".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tuning(pub Vec<(String, i64)>);

impl Tuning {
    fn get(&self, kind: &str, setting: &str) -> Option<i64> {
        self.0.iter().find_map(|(key, value)| {
            let rest = key.strip_prefix(kind)?.strip_prefix('.')?;
            (rest == setting).then_some(*value)
        })
    }
}

/// Web apps that need gentler handling, recognised from the window title.
pub mod site_rule {
    use super::DeliveryProfile;

    const GOOGLE_DOCS: [&str; 6] = [
        "Google Docs",
        "Google Tài liệu",
        "Google Sheets",
        "Google Trang tính",
        "Google Slides",
        "Google Trang trình bày",
    ];

    /// Google Docs, Sheets and Slides type into a hidden editing surface that
    /// keeps up best with one character per event and short pauses.
    pub fn profile_for_window_title(title: &str, slow_machine: bool) -> Option<DeliveryProfile> {
        if !GOOGLE_DOCS.iter().any(|name| title.contains(name)) {
            return None;
        }
        Some(DeliveryProfile {
            select: true,
            units_per_event: 1,
            step: if slow_machine { 4_000 } else { 2_000 },
            settle: if slow_machine { 10_000 } else { 6_000 },
            ..DeliveryProfile::BASE
        })
    }
}

/// How one edit is replayed: delete by Backspace or by selecting with Shift+←,
/// how many UTF-16 units per key event, pauses in microseconds (after each
/// event, before the first new letter, after the last one), and which virtual
/// key the text events carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeliveryProfile {
    pub select: bool,
    pub units_per_event: usize,
    pub step: u32,
    pub settle: u32,
    pub tail: u32,
    /// -2 = automatic, -1 = the key just typed, otherwise a virtual key code.
    pub text_key: i32,
    pub text_up: bool,
    /// Type `delivery::SELECTION_GUARD` first, replacing any selected inline
    /// completion, and delete it with the old letters.
    pub clear_selection: bool,
}

impl DeliveryProfile {
    /// Backspace, up to 20 units per event, no pauses: what a normal app gets.
    const BASE: DeliveryProfile = DeliveryProfile {
        select: false,
        units_per_event: 20,
        step: 0,
        settle: 0,
        tail: 0,
        text_key: -2,
        text_up: true,
        clear_selection: false,
    };
}

impl Default for DeliveryProfile {
    fn default() -> Self {
        AppKind::Normal.profile(false, &Tuning::default())
    }
}

const BROWSER_PREFIXES: [&str; 15] = [
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.brave.Browser",
    "com.operasoftware.Opera",
    "com.vivaldi.Vivaldi",
    "org.chromium.Chromium",
    "company.thebrowser.Browser", // Arc
    "com.coccoc.Coccoc",
    "com.naver.Whale",
    "ru.yandex.desktop.yandex-browser",
    "org.mozilla.firefox",
    "org.mozilla.nightly",
    "app.zen-browser.zen",
    // Launchers with an inline completion in their search field.
    "com.raycast.macos",
    "com.runningwithcrayons.Alfred",
];

const ELECTRON_PREFIXES: [&str; 21] = [
    "com.anthropic.claudefordesktop",
    "com.openai.chat",
    "com.microsoft.VSCode",
    "com.visualstudio.code",
    "com.todesktop.", // Cursor and other ToDesktop apps
    "com.exafunction.windsurf",
    "com.tinyspeck.slackmacgap",
    "com.hnc.Discord",
    "notion.id",
    "com.figma.Desktop",
    "md.obsidian",
    "com.microsoft.teams",
    "com.github.GitHubClient",
    "com.postmanlabs.mac",
    "com.jetbrains.",
    "com.google.android.studio",
    "ru.keepcoder.Telegram",
    "net.whatsapp.WhatsApp",
    "com.facebook.archon", // Messenger
    "com.vng.zalo",
    "com.skype.skype",
];

/// VS Code and its forks. Their integrated terminal (xterm.js, where Claude Code
/// often runs) reads Shift+← as an escape sequence instead of selecting text.
const VS_CODE_PREFIXES: [&str; 5] = [
    "com.microsoft.VSCode",
    "com.visualstudio.code",
    "com.vscodium",
    "com.todesktop.230313mzl4w4u92", // Cursor
    "com.exafunction.windsurf",
];

pub fn is_vs_code(bundle_id: &str) -> bool {
    VS_CODE_PREFIXES.iter().any(|prefix| bundle_id.starts_with(prefix))
}

/// The kind of a known app, or `None` when the bundle id says nothing and
/// the app's frameworks have to be looked at.
pub fn classify_bundle_id(bundle_id: &str) -> Option<AppKind> {
    if BROWSER_PREFIXES.iter().any(|prefix| bundle_id.starts_with(prefix)) {
        return Some(AppKind::Browser);
    }
    if ELECTRON_PREFIXES.iter().any(|prefix| bundle_id.starts_with(prefix)) {
        return Some(AppKind::Electron);
    }
    None
}

/// Unknown apps: look at the frameworks they ship (the names of the entries
/// in `Contents/Frameworks`).
pub fn classify_frameworks<'a>(names: impl IntoIterator<Item = &'a str>) -> AppKind {
    const BROWSER_ENGINES: [&str; 6] = ["Chrome", "Chromium", "Edge", "Brave", "Opera", "Vivaldi"];
    for name in names {
        if name == "Electron Framework.framework" || name == "Chromium Embedded Framework.framework" {
            return AppKind::Electron;
        }
        if name.ends_with(" Framework.framework") && BROWSER_ENGINES.iter().any(|engine| name.contains(engine)) {
            return AppKind::Browser;
        }
    }
    AppKind::Normal
}

/// `framework_names` lists `Contents/Frameworks` of the app; it is only
/// called for apps the bundle id does not settle. `None`: no bundle to look at.
pub fn classify(bundle_id: &str, framework_names: impl FnOnce() -> Option<Vec<String>>) -> AppKind {
    if let Some(kind) = classify_bundle_id(bundle_id) {
        return kind;
    }
    match framework_names() {
        Some(names) => classify_frameworks(names.iter().map(String::as_str)),
        None => AppKind::Normal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning(pairs: &[(&str, i64)]) -> Tuning {
        Tuning(pairs.iter().map(|(key, value)| (key.to_string(), *value)).collect())
    }

    #[test]
    fn known_bundle_ids() {
        // Ported from SelfTest.swift.
        let kinds = [
            ("com.google.Chrome", AppKind::Browser),
            ("com.microsoft.edgemac", AppKind::Browser),
            ("com.anthropic.claudefordesktop", AppKind::Electron),
            ("com.microsoft.VSCode", AppKind::Electron),
            ("com.apple.TextEdit", AppKind::Normal),
        ];
        for (id, kind) in kinds {
            assert_eq!(classify(id, || None), kind, "{id}");
        }
    }

    #[test]
    fn prefixes_cover_variants() {
        assert_eq!(classify_bundle_id("com.google.Chrome.canary"), Some(AppKind::Browser));
        assert_eq!(classify_bundle_id("com.microsoft.edgemac.Beta"), Some(AppKind::Browser));
        assert_eq!(classify_bundle_id("com.jetbrains.intellij"), Some(AppKind::Electron));
        assert_eq!(classify_bundle_id("com.todesktop.230313mzl4w4u92"), Some(AppKind::Electron));
        assert_eq!(classify_bundle_id("com.raycast.macos"), Some(AppKind::Browser));
        assert_eq!(classify_bundle_id("com.apple.Safari"), None);
        assert_eq!(classify_bundle_id(""), None);
        // Prefixes are case-sensitive, like bundle ids.
        assert_eq!(classify_bundle_id("com.google.chrome"), None);
    }

    #[test]
    fn vs_code_and_forks() {
        assert!(is_vs_code("com.microsoft.VSCode"));
        assert!(is_vs_code("com.microsoft.VSCodeInsiders"));
        assert!(is_vs_code("com.vscodium"));
        assert!(is_vs_code("com.todesktop.230313mzl4w4u92"));
        assert!(is_vs_code("com.exafunction.windsurf"));
        assert!(!is_vs_code("com.google.Chrome"));
        assert!(!is_vs_code("com.todesktop.other"));
        assert!(!is_vs_code(""));
    }

    #[test]
    fn unknown_apps_by_framework() {
        assert_eq!(classify_frameworks(["Electron Framework.framework", "Squirrel.framework"]), AppKind::Electron);
        assert_eq!(classify_frameworks(["Chromium Embedded Framework.framework"]), AppKind::Electron);
        assert_eq!(classify_frameworks(["Google Chrome Framework.framework"]), AppKind::Browser);
        assert_eq!(classify_frameworks(["Microsoft Edge Framework.framework"]), AppKind::Browser);
        assert_eq!(classify_frameworks(["Brave Browser Framework.framework"]), AppKind::Browser);
        assert_eq!(classify_frameworks(["Sparkle.framework", "Chrome.framework"]), AppKind::Normal);
        assert_eq!(classify_frameworks([]), AppKind::Normal);
        // The first match in directory order wins.
        assert_eq!(
            classify_frameworks(["Vivaldi Framework.framework", "Electron Framework.framework"]),
            AppKind::Browser
        );
    }

    #[test]
    fn frameworks_are_only_listed_for_unknown_apps() {
        let kind = classify("com.google.Chrome", || panic!("a known app needs no directory listing"));
        assert_eq!(kind, AppKind::Browser);
        let kind = classify("com.example.app", || Some(vec!["Electron Framework.framework".to_string()]));
        assert_eq!(kind, AppKind::Electron);
        assert_eq!(classify("com.example.app", || Some(Vec::new())), AppKind::Normal);
        assert_eq!(classify("com.example.app", || None), AppKind::Normal);
    }

    #[test]
    fn default_profiles() {
        let none = Tuning::default();
        let browser = AppKind::Browser.profile(false, &none);
        assert_eq!(
            browser,
            DeliveryProfile {
                select: true,
                units_per_event: 20,
                step: 0,
                settle: 0,
                tail: 0,
                text_key: -2,
                text_up: true,
                clear_selection: true
            }
        );
        let electron = AppKind::Electron.profile(false, &none);
        assert_eq!(electron, DeliveryProfile { clear_selection: false, ..browser });
        let normal = AppKind::Normal.profile(false, &none);
        assert_eq!(normal, DeliveryProfile { select: false, clear_selection: false, ..browser });
        assert_eq!(DeliveryProfile::default(), normal);
    }

    #[test]
    fn slow_machine_adds_a_pause_outside_normal_apps() {
        let none = Tuning::default();
        assert_eq!(AppKind::Browser.profile(true, &none).settle, 2_000);
        assert_eq!(AppKind::Electron.profile(true, &none).settle, 2_000);
        assert_eq!(AppKind::Normal.profile(true, &none).settle, 0);
    }

    #[test]
    fn tuning_overrides_and_clamps() {
        let t = tuning(&[
            ("electron.step", 250_000),
            ("electron.settle", 20_000),
            ("electron.tail", -5),
            ("electron.units", 0),
            ("electron.select", 0),
            ("electron.textKey", 500),
            ("electron.textUp", 0),
            ("browser.units", 99),
            ("browser.textKey", -9),
            ("normal.select", 7),
        ]);
        let electron = AppKind::Electron.profile(true, &t);
        assert_eq!(electron.step, 100_000);
        assert_eq!(electron.settle, 20_000); // tuning wins over the slow-machine pause
        assert_eq!(electron.tail, 0);
        assert_eq!(electron.units_per_event, 1);
        assert!(!electron.select);
        assert_eq!(electron.text_key, 127);
        assert!(!electron.text_up);
        let browser = AppKind::Browser.profile(false, &t);
        assert_eq!(browser.units_per_event, 20);
        assert_eq!(browser.text_key, -2);
        assert!(browser.select && browser.clear_selection);
        assert!(AppKind::Normal.profile(false, &t).select);
    }

    #[test]
    fn tuning_ignores_other_kinds_and_unknown_keys() {
        let t = tuning(&[("browser.step", 1_000), ("electron", 5), ("electron.unknown", 5), (".step", 9)]);
        assert_eq!(AppKind::Electron.profile(false, &t), AppKind::Electron.profile(false, &Tuning::default()));
        assert_eq!(AppKind::Browser.profile(false, &t).step, 1_000);
    }

    #[test]
    fn google_docs_titles() {
        let fast = site_rule::profile_for_window_title("Báo cáo - Google Docs - Google Chrome", false);
        assert_eq!(
            fast,
            Some(DeliveryProfile {
                select: true,
                units_per_event: 1,
                step: 2_000,
                settle: 6_000,
                tail: 0,
                text_key: -2,
                text_up: true,
                clear_selection: false
            })
        );
        let slow = site_rule::profile_for_window_title("Bảng tính - Google Trang tính", true);
        assert_eq!(slow.map(|p| (p.step, p.settle)), Some((4_000, 10_000)));
        assert!(site_rule::profile_for_window_title("Google Trang trình bày", false).is_some());
        assert!(site_rule::profile_for_window_title("Google Tài liệu", false).is_some());
        assert!(site_rule::profile_for_window_title("Google Slides", false).is_some());
        assert_eq!(site_rule::profile_for_window_title("Google Search", false), None);
        assert_eq!(site_rule::profile_for_window_title("", false), None);
    }
}
