// Dokey for macOS - the control panel window shown when the app is opened.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAnimatablePropertyContainer, NSAnimationContext, NSClickGestureRecognizer, NSColor, NSControl,
    NSFocusRingType, NSImage, NSImageScaling, NSImageView, NSLayoutAttribute, NSLayoutConstraint,
    NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired, NSLineBreakMode,
    NSPopUpButton, NSStackView, NSStackViewDistribution, NSTextAlignment, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSInteger, NSNotification, NSRect, NSTimer};

use super::controls::{
    label, palette, AccentButton, BadgeShape, BadgeSymbol, GlassCard, GlossyBadge, GradientView, LabelStyle, OrbButton,
    PillPicker, SidebarButton, SidebarIcon, ToggleSwitch,
};
use super::macro_editor::MacroEditor;
use super::util::{
    activate, activate_app, add_subviews, app, bundle_version, connect, fill, make_dark, new_window, ns, open_url,
    repeating_timer, rgb, system_font, white, Weight,
};
use super::{login_item, permission, settings, updater};
use crate::apps::AppKind;
use crate::keys::SwitchHotkey;
use crate::l10n::{grouped, tr};
use crate::prefs::{ENCODING_COMBINING, ENCODING_UNICODE, METHOD_TELEX, METHOD_VNI};

/// The app the user is typing in, as the dashboard shows it.
pub struct FrontApp {
    pub name: String,
    pub kind: AppKind,
    pub icon: Option<Retained<NSImage>>,
}

pub trait PanelDelegate {
    fn toggle_mode(&self);
    /// Settings changed in the panel: apply them to the engine and the tap.
    fn settings_changed(&self);
    fn show_permission(&self);
    fn front_app(&self) -> Option<FrontApp>;
    fn tap_running(&self) -> bool;
    fn clear_excluded(&self);
    fn check_updates(&self);
    /// "vi" or "ko".
    fn set_language(&self, code: &str);
    /// Words Dokey has added marks to since it started.
    fn edit_count(&self) -> usize;
}

fn plain_view(mtm: MainThreadMarker) -> Retained<NSView> {
    NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO)
}

fn stack_of(mtm: MainThreadMarker, views: &[&NSView]) -> Retained<NSStackView> {
    NSStackView::stackViewWithViews(&NSArray::from_slice(views), mtm)
}

fn vertical(
    mtm: MainThreadMarker,
    views: &[&NSView],
    spacing: f64,
    alignment: NSLayoutAttribute,
) -> Retained<NSStackView> {
    let stack = stack_of(mtm, views);
    stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    stack.setAlignment(alignment);
    stack.setSpacing(spacing);
    stack
}

fn badge(
    mtm: MainThreadMarker,
    shape: BadgeShape,
    top: [f64; 3],
    bottom: [f64; 3],
    symbol: BadgeSymbol,
) -> Retained<GlossyBadge> {
    GlossyBadge::new(mtm, shape, rgb(top[0], top[1], top[2]), rgb(bottom[0], bottom[1], bottom[2]), symbol)
}

fn dimmed(weight: Weight) -> LabelStyle {
    LabelStyle { weight, ..LabelStyle::secondary() }
}

/// A compact glass card: emblem on the left, then caption, value and status,
/// with an optional button on the right.
struct StatCard {
    card: Retained<GlassCard>,
    value: Retained<NSTextField>,
    status: Retained<NSTextField>,
    badge: Retained<GlossyBadge>,
    accessory: Retained<NSStackView>,
}

impl StatCard {
    fn new(
        mtm: MainThreadMarker,
        caption: &str,
        badge: Retained<GlossyBadge>,
        badge_size: f64,
        value_size: f64,
    ) -> Self {
        let card = GlassCard::new(mtm);
        let caption = label(mtm, caption, 12.0, dimmed(Weight::Medium));
        let value = label(mtm, "", value_size, LabelStyle::weight(Weight::Bold));
        let status =
            label(mtm, "", 12.0, LabelStyle { weight: Weight::Medium, color: palette::success(), wrapping: false });
        let low = NSLayoutPriorityDefaultLow;
        for field in [&value, &status] {
            field.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            field
                .setContentCompressionResistancePriority_forOrientation(low, NSLayoutConstraintOrientation::Horizontal);
        }
        let accessory = stack_of(mtm, &[]);
        accessory.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        let text = vertical(mtm, &[&caption, &value, &status], 2.0, NSLayoutAttribute::Leading);
        text.setCustomSpacing_afterView(4.0, &value);
        let views: [&NSView; 3] = [&badge, &text, &accessory];
        add_subviews(&card, &views);
        activate(&[
            badge.widthAnchor().constraintEqualToConstant(badge_size),
            badge.heightAnchor().constraintEqualToConstant(badge_size),
            badge.leadingAnchor().constraintEqualToAnchor_constant(&card.leadingAnchor(), 10.0),
            badge.centerYAnchor().constraintEqualToAnchor(&card.centerYAnchor()),
            text.leadingAnchor().constraintEqualToAnchor_constant(&badge.trailingAnchor(), 8.0),
            text.centerYAnchor().constraintEqualToAnchor(&card.centerYAnchor()),
            text.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&accessory.leadingAnchor(), -10.0),
            accessory.trailingAnchor().constraintEqualToAnchor_constant(&card.trailingAnchor(), -16.0),
            accessory.centerYAnchor().constraintEqualToAnchor(&card.centerYAnchor()),
        ]);
        StatCard { card, value, status, badge, accessory }
    }

    fn set_value(&self, text: &str) {
        self.value.setStringValue(&ns(text));
    }

    fn set_accessory(&self, view: Option<&NSView>) {
        for old in self.accessory.arrangedSubviews().iter() {
            old.removeFromSuperview();
        }
        if let Some(view) = view {
            self.accessory.addArrangedSubview(view);
        }
    }

    fn set_status(&self, text: &str, ok: bool) {
        let mark = if ok { "✓  " } else { "●  " };
        self.status.setStringValue(&ns(&format!("{mark}{text}")));
        let color = if ok { palette::success() } else { palette::warning() };
        self.status.setTextColor(Some(&color));
    }
}

fn titles() -> [&'static str; 5] {
    [
        tr("Bảng điều khiển", "제어판"),
        tr("Kiểu gõ", "입력 방식"),
        tr("Gõ nhanh", "빠른 입력"),
        tr("Ứng dụng", "앱"),
        tr("Giới thiệu", "정보"),
    ]
}

pub struct PanelIvars {
    window: Retained<NSWindow>,
    delegate: RefCell<Option<Rc<dyn PanelDelegate>>>,
    on_close: RefCell<Option<Rc<dyn Fn()>>>,
    /// Screenshots only: show the panel as if Accessibility were granted.
    assume_ready: Cell<bool>,

    content: Retained<NSView>,
    page_title: Retained<NSTextField>,
    pages: RefCell<Vec<Retained<NSView>>>,
    sidebar_buttons: RefCell<Vec<Retained<SidebarButton>>>,
    orb: Retained<OrbButton>,
    timer: RefCell<Option<Retained<NSTimer>>>,

    // Dashboard
    mode_card: StatCard,
    permission_card: StatCard,
    method_card: StatCard,
    app_card: StatCard,
    count_card: StatCard,
    permission_button: Retained<AccentButton>,
    try_field: Retained<NSTextField>,

    // Typing
    language_picker: Retained<PillPicker>,
    method_picker: Retained<PillPicker>,
    encoding_picker: Retained<PillPicker>,
    spelling_switch: Retained<ToggleSwitch>,
    tone_switch: Retained<ToggleSwitch>,
    hotkey_popup: Retained<NSPopUpButton>,
    examples: Retained<NSTextField>,

    // Quick typing
    quick_telex_switch: Retained<ToggleSwitch>,
    esc_switch: Retained<ToggleSwitch>,
    macro_switch: Retained<ToggleSwitch>,
    macro_summary: Retained<NSTextField>,
    macro_editor: RefCell<Option<Retained<MacroEditor>>>,

    // Apps
    excluded_value: Retained<NSTextField>,
    per_app_switch: Retained<ToggleSwitch>,
    slow_switch: Retained<ToggleSwitch>,
    login_switch: Retained<ToggleSwitch>,
    update_switch: Retained<ToggleSwitch>,
    update_button: Retained<AccentButton>,
    current_app_line: Retained<NSTextField>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyControlPanelController"]
    #[ivars = PanelIvars]
    pub struct ControlPanel;

    unsafe impl NSObjectProtocol for ControlPanel {}

    unsafe impl NSWindowDelegate for ControlPanel {
        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.stop_timer();
            let on_close = self.ivars().on_close.borrow().clone();
            if let Some(on_close) = on_close {
                on_close();
            }
        }
    }

    impl ControlPanel {
        #[unsafe(method(sidebarClicked:))]
        fn sidebar_clicked(&self, sender: &NSControl) {
            self.select(usize::try_from(sender.tag()).unwrap_or(0), true);
        }

        #[unsafe(method(orbClicked:))]
        fn orb_clicked(&self, _sender: Option<&AnyObject>) {
            if let Some(delegate) = self.delegate() {
                delegate.toggle_mode();
            }
            self.refresh();
        }

        #[unsafe(method(permissionClicked:))]
        fn permission_clicked(&self, _sender: Option<&AnyObject>) {
            if let Some(delegate) = self.delegate() {
                delegate.show_permission();
            }
        }

        #[unsafe(method(languageChanged:))]
        fn language_changed(&self, _sender: Option<&AnyObject>) {
            if let Some(delegate) = self.delegate() {
                delegate.set_language(if self.ivars().language_picker.selected_index() == 1 { "ko" } else { "vi" });
            }
            self.refresh();
        }

        #[unsafe(method(methodChanged:))]
        fn method_changed(&self, _sender: Option<&AnyObject>) {
            let vni = self.ivars().method_picker.selected_index() == 1;
            settings::set_method(if vni { METHOD_VNI } else { METHOD_TELEX });
            self.changed();
        }

        #[unsafe(method(encodingChanged:))]
        fn encoding_changed(&self, _sender: Option<&AnyObject>) {
            let combining = self.ivars().encoding_picker.selected_index() == 1;
            settings::set_encoding(if combining { ENCODING_COMBINING } else { ENCODING_UNICODE });
            self.changed();
        }

        #[unsafe(method(spellingChanged:))]
        fn spelling_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_check_spelling(self.ivars().spelling_switch.is_on());
            self.changed();
        }

        #[unsafe(method(toneChanged:))]
        fn tone_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_modern_tone_style(self.ivars().tone_switch.is_on());
            self.changed();
        }

        #[unsafe(method(hotkeyChanged:))]
        fn hotkey_changed(&self, _sender: Option<&AnyObject>) {
            let chosen = SwitchHotkey::from_raw(self.ivars().hotkey_popup.indexOfSelectedItem());
            settings::set_hotkey(chosen.unwrap_or(SwitchHotkey::ControlShift));
            self.changed();
        }

        #[unsafe(method(quickTelexChanged:))]
        fn quick_telex_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_quick_telex(self.ivars().quick_telex_switch.is_on());
            self.changed();
        }

        #[unsafe(method(escChanged:))]
        fn esc_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_undo_with_esc(self.ivars().esc_switch.is_on());
            self.changed();
        }

        #[unsafe(method(macrosChanged:))]
        fn macros_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_macros_enabled(self.ivars().macro_switch.is_on());
            self.changed();
        }

        #[unsafe(method(editMacros:))]
        fn edit_macros(&self, _sender: Option<&AnyObject>) {
            let existing = self.ivars().macro_editor.borrow().clone();
            let editor = existing.unwrap_or_else(|| MacroEditor::new(self.mtm()));
            let weak = Weak::new(self);
            editor.set_on_save(move |text| {
                settings::set_macro_text(&text);
                if let Some(panel) = weak.load() {
                    panel.changed();
                }
            });
            self.ivars().macro_editor.replace(Some(editor.clone()));
            editor.present(&settings::macro_text(), Some(&self.ivars().window));
        }

        #[unsafe(method(clearExcluded:))]
        fn clear_excluded(&self, _sender: Option<&AnyObject>) {
            if let Some(delegate) = self.delegate() {
                delegate.clear_excluded();
            }
            self.refresh();
        }

        #[unsafe(method(checkUpdates:))]
        fn check_updates(&self, _sender: Option<&AnyObject>) {
            if let Some(delegate) = self.delegate() {
                delegate.check_updates();
            }
        }

        #[unsafe(method(updateChanged:))]
        fn update_changed(&self, _sender: Option<&AnyObject>) {
            let on = self.ivars().update_switch.is_on();
            settings::set_auto_check_updates(on);
            if on {
                updater::check(self.mtm(), false);
            }
        }

        #[unsafe(method(perAppChanged:))]
        fn per_app_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_remember_mode_per_app(self.ivars().per_app_switch.is_on());
            self.changed();
        }

        #[unsafe(method(slowChanged:))]
        fn slow_changed(&self, _sender: Option<&AnyObject>) {
            settings::set_slow_machine_mode(self.ivars().slow_switch.is_on());
            self.changed();
        }

        #[unsafe(method(loginChanged:))]
        fn login_changed(&self, _sender: Option<&AnyObject>) {
            if let Some(error) = login_item::set_enabled(self.ivars().login_switch.is_on()) {
                let alert = NSAlert::new(self.mtm());
                alert.setMessageText(&ns(tr(
                    "Không đổi được mục khởi động cùng macOS",
                    "로그인 항목을 변경하지 못했습니다",
                )));
                alert.setInformativeText(&ns(&error));
                alert.beginSheetModalForWindow_completionHandler(&self.ivars().window, None);
            }
            self.refresh();
        }

        #[unsafe(method(openGitHub:))]
        fn open_github(&self, _sender: Option<&AnyObject>) {
            open_url("https://github.com/dhtoan/Dokey");
        }
    }
);

impl ControlPanel {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::FullSizeContentView;
        let window = new_window(mtm, 860.0, 520.0, style);
        window.setTitlebarAppearsTransparent(true);
        window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
        window.setMovableByWindowBackground(true);
        window.setTitle(&ns("Dokey"));
        make_dark(&window);

        let pink = [0.98, 0.45, 0.86];
        let orange = ([1.0, 0.68, 0.40], [0.85, 0.30, 0.20]);
        let blue = ([0.42, 0.62, 1.0], [0.18, 0.25, 0.85]);
        let teal = ([0.35, 0.95, 0.90], [0.05, 0.55, 0.70]);
        let mode_badge = badge(mtm, BadgeShape::Squircle, pink, [0.62, 0.16, 0.80], BadgeSymbol::Text("V".to_string()));
        let permission_badge =
            badge(mtm, BadgeShape::Shield, [0.40, 0.92, 0.62], [0.05, 0.55, 0.40], BadgeSymbol::Check);
        let method_badge = badge(mtm, BadgeShape::Hexagon, orange.0, orange.1, BadgeSymbol::Keycap);
        let app_badge = badge(mtm, BadgeShape::Hexagon, blue.0, blue.1, BadgeSymbol::Grid);
        let count_badge = badge(mtm, BadgeShape::Circle, teal.0, teal.1, BadgeSymbol::Bolt);
        let note = || label(mtm, "", 12.0, LabelStyle::note());

        let this = Self::alloc(mtm).set_ivars(PanelIvars {
            window,
            delegate: RefCell::new(None),
            on_close: RefCell::new(None),
            assume_ready: Cell::new(false),
            content: plain_view(mtm),
            page_title: label(
                mtm,
                "",
                13.0,
                LabelStyle { weight: Weight::Semibold, color: white(1.0, 0.85), wrapping: false },
            ),
            pages: RefCell::new(Vec::new()),
            sidebar_buttons: RefCell::new(Vec::new()),
            orb: OrbButton::new(mtm),
            timer: RefCell::new(None),
            mode_card: StatCard::new(mtm, tr("Chế độ gõ", "입력 모드"), mode_badge, 96.0, 28.0),
            permission_card: StatCard::new(mtm, tr("Quyền Trợ năng", "손쉬운 사용 권한"), permission_badge, 80.0, 22.0),
            method_card: StatCard::new(mtm, tr("Kiểu gõ", "입력 방식"), method_badge, 60.0, 19.0),
            app_card: StatCard::new(mtm, tr("Ứng dụng", "앱"), app_badge, 60.0, 19.0),
            count_card: StatCard::new(mtm, tr("Đã thêm dấu", "변환한 단어"), count_badge, 60.0, 19.0),
            permission_button: AccentButton::new(mtm, tr("Cấp quyền", "권한 허용")),
            try_field: NSTextField::textFieldWithString(&ns(""), mtm),
            language_picker: PillPicker::new(mtm, &["Tiếng Việt", "한국어"]),
            method_picker: PillPicker::new(mtm, &["Telex", "VNI"]),
            encoding_picker: PillPicker::new(mtm, &[tr("Dựng sẵn", "완성형"), tr("Tổ hợp", "조합형")]),
            spelling_switch: ToggleSwitch::new(mtm),
            tone_switch: ToggleSwitch::new(mtm),
            hotkey_popup: NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(mtm), NSRect::ZERO, false),
            examples: note(),
            quick_telex_switch: ToggleSwitch::new(mtm),
            esc_switch: ToggleSwitch::new(mtm),
            macro_switch: ToggleSwitch::new(mtm),
            macro_summary: note(),
            macro_editor: RefCell::new(None),
            excluded_value: label(mtm, "", 12.0, dimmed(Weight::Medium)),
            per_app_switch: ToggleSwitch::new(mtm),
            slow_switch: ToggleSwitch::new(mtm),
            login_switch: ToggleSwitch::new(mtm),
            update_switch: ToggleSwitch::new(mtm),
            update_button: AccentButton::new(mtm, tr("Kiểm tra cập nhật", "업데이트 확인")),
            current_app_line: note(),
        });
        // SAFETY: `init` is the designated initialiser of NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.ivars().window.setDelegate(Some(ProtocolObject::from_ref(&*this)));
        this.build(mtm);
        this
    }

    pub fn set_delegate(&self, delegate: Rc<dyn PanelDelegate>) {
        self.ivars().delegate.replace(Some(delegate));
    }

    pub fn set_on_close(&self, on_close: impl Fn() + 'static) {
        self.ivars().on_close.replace(Some(Rc::new(on_close)));
    }

    pub fn set_assume_ready(&self, ready: bool) {
        self.ivars().assume_ready.set(ready);
    }

    pub fn content_view(&self) -> Option<Retained<NSView>> {
        self.ivars().window.contentView()
    }

    /// The delegate, cloned out so that no borrow is held while it runs: it
    /// may show a dialog, during which the panel refreshes itself.
    fn delegate(&self) -> Option<Rc<dyn PanelDelegate>> {
        self.ivars().delegate.borrow().clone()
    }

    fn target(&self) -> &AnyObject {
        self.as_ref()
    }

    // --- Layout ---

    fn build(&self, mtm: MainThreadMarker) {
        let ivars = self.ivars();
        let background = GradientView::background(mtm);
        background.setWantsLayer(true);
        ivars.window.setContentView(Some(&background));

        let sidebar = GradientView::new(mtm, vec![white(0.0, 0.22), white(0.0, 0.10)], -90.0, false);

        connect(&ivars.orb, self.target(), sel!(orbClicked:));

        let content = &ivars.content;
        let views: [&NSView; 4] = [&sidebar, content, &ivars.page_title, &ivars.orb];
        add_subviews(&background, &views);
        activate(&[
            sidebar.leadingAnchor().constraintEqualToAnchor(&background.leadingAnchor()),
            sidebar.topAnchor().constraintEqualToAnchor(&background.topAnchor()),
            sidebar.bottomAnchor().constraintEqualToAnchor(&background.bottomAnchor()),
            sidebar.widthAnchor().constraintEqualToConstant(68.0),
            ivars.page_title.centerXAnchor().constraintEqualToAnchor(&background.centerXAnchor()),
            ivars.page_title.topAnchor().constraintEqualToAnchor_constant(&background.topAnchor(), 7.0),
            content.leadingAnchor().constraintEqualToAnchor_constant(&sidebar.trailingAnchor(), 22.0),
            content.trailingAnchor().constraintEqualToAnchor_constant(&background.trailingAnchor(), -24.0),
            content.topAnchor().constraintEqualToAnchor_constant(&background.topAnchor(), 44.0),
            content.bottomAnchor().constraintEqualToAnchor_constant(&background.bottomAnchor(), -16.0),
            ivars.orb.centerXAnchor().constraintEqualToAnchor(&content.centerXAnchor()),
            ivars.orb.bottomAnchor().constraintEqualToAnchor_constant(&background.bottomAnchor(), -22.0),
            ivars.orb.widthAnchor().constraintEqualToConstant(100.0),
            ivars.orb.heightAnchor().constraintEqualToConstant(100.0),
        ]);
        self.build_sidebar(mtm, &sidebar);

        let pages = [
            self.dashboard_page(mtm),
            self.typing_page(mtm),
            self.quick_page(mtm),
            self.apps_page(mtm),
            self.about_page(mtm),
        ];
        let required = NSLayoutPriorityRequired;
        for page in &pages {
            page.setTranslatesAutoresizingMaskIntoConstraints(false);
            // Every page starts at the same top edge and is only as tall as its
            // content, so switching pages never shifts the cards up or down.
            page.setHuggingPriority_forOrientation(required, NSLayoutConstraintOrientation::Vertical);
            page.setDistribution(NSStackViewDistribution::Fill);
            content.addSubview(page);
            activate(&[
                page.leadingAnchor().constraintEqualToAnchor(&content.leadingAnchor()),
                page.trailingAnchor().constraintEqualToAnchor(&content.trailingAnchor()),
                page.topAnchor().constraintEqualToAnchor(&content.topAnchor()),
                page.bottomAnchor().constraintLessThanOrEqualToAnchor(&content.bottomAnchor()),
            ]);
        }
        ivars.pages.replace(pages.into_iter().map(Retained::into_super).collect());
        self.select(0, false);
    }

    fn build_sidebar(&self, mtm: MainThreadMarker, sidebar: &NSView) {
        let icon = NSImageView::imageViewWithImage(&app_icon(mtm), mtm);
        icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
        let stack = stack_of(mtm, &[]);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(8.0);
        let icons =
            [SidebarIcon::Dashboard, SidebarIcon::Keyboard, SidebarIcon::Bolt, SidebarIcon::Apps, SidebarIcon::Info];
        let mut buttons = Vec::with_capacity(icons.len());
        for (index, (kind, title)) in icons.into_iter().zip(titles()).enumerate() {
            let button = SidebarButton::new(mtm, kind, title);
            button.setTag(NSInteger::try_from(index).unwrap_or(0));
            connect(&button, self.target(), sel!(sidebarClicked:));
            stack.addArrangedSubview(&button);
            buttons.push(button);
        }
        self.ivars().sidebar_buttons.replace(buttons);
        let views: [&NSView; 2] = [&icon, &stack];
        add_subviews(sidebar, &views);
        activate(&[
            icon.topAnchor().constraintEqualToAnchor_constant(&sidebar.topAnchor(), 40.0),
            icon.centerXAnchor().constraintEqualToAnchor(&sidebar.centerXAnchor()),
            icon.widthAnchor().constraintEqualToConstant(38.0),
            icon.heightAnchor().constraintEqualToConstant(38.0),
            stack.topAnchor().constraintEqualToAnchor_constant(&icon.bottomAnchor(), 22.0),
            stack.centerXAnchor().constraintEqualToAnchor(&sidebar.centerXAnchor()),
        ]);
    }

    // --- Pages ---

    fn dashboard_page(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let ivars = self.ivars();
        connect(&ivars.permission_button, self.target(), sel!(permissionClicked:));
        // SAFETY: the panel implements `orbClicked:` with the action signature.
        let click = unsafe {
            NSClickGestureRecognizer::initWithTarget_action(
                NSClickGestureRecognizer::alloc(mtm),
                Some(self.target()),
                Some(sel!(orbClicked:)),
            )
        };
        ivars.mode_card.card.addGestureRecognizer(&click);
        ivars.mode_card.card.setToolTip(Some(&ns(tr("Bấm để chuyển Anh/Việt", "클릭하여 입력 언어 전환"))));

        let top = card_row(mtm, &[&ivars.mode_card.card, &ivars.permission_card.card], 112.0, Some(&[1.25, 1.0]));
        let bottom =
            card_row(mtm, &[&ivars.method_card.card, &ivars.app_card.card, &ivars.count_card.card], 92.0, None);
        let try_card = self.try_card(mtm);
        let views: [&NSView; 3] = [&top, &bottom, &try_card];
        let page = vertical(mtm, &views, 12.0, NSLayoutAttribute::Leading);
        full_width(&views, &page);
        page
    }

    /// A place to try typing without leaving the panel.
    fn try_card(&self, mtm: MainThreadMarker) -> Retained<GlassCard> {
        let try_field = &self.ivars().try_field;
        let card = GlassCard::new(mtm);
        let caption = label(mtm, tr("Gõ thử", "입력해 보기"), 12.0, dimmed(Weight::Medium));
        self.update_placeholder();
        try_field.setFont(Some(&system_font(17.0, Weight::Medium)));
        try_field.setTextColor(Some(&NSColor::whiteColor()));
        try_field.setBordered(false);
        try_field.setDrawsBackground(false);
        try_field.setFocusRingType(NSFocusRingType::None);
        let well = plain_view(mtm);
        well.setWantsLayer(true);
        if let Some(layer) = well.layer() {
            layer.setBackgroundColor(Some(&white(0.0, 0.18).CGColor()));
            layer.setCornerRadius(10.0);
        }
        let views: [&NSView; 3] = [&caption, &well, try_field];
        add_subviews(&card, &views);
        activate(&[
            card.heightAnchor().constraintEqualToConstant(92.0),
            caption.leadingAnchor().constraintEqualToAnchor_constant(&card.leadingAnchor(), 18.0),
            caption.topAnchor().constraintEqualToAnchor_constant(&card.topAnchor(), 12.0),
            well.leadingAnchor().constraintEqualToAnchor_constant(&card.leadingAnchor(), 12.0),
            well.trailingAnchor().constraintEqualToAnchor_constant(&card.trailingAnchor(), -12.0),
            well.topAnchor().constraintEqualToAnchor_constant(&caption.bottomAnchor(), 8.0),
            well.bottomAnchor().constraintEqualToAnchor_constant(&card.bottomAnchor(), -12.0),
            try_field.leadingAnchor().constraintEqualToAnchor_constant(&well.leadingAnchor(), 10.0),
            try_field.trailingAnchor().constraintEqualToAnchor_constant(&well.trailingAnchor(), -10.0),
            try_field.centerYAnchor().constraintEqualToAnchor(&well.centerYAnchor()),
        ]);
        card
    }

    fn typing_page(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let ivars = self.ivars();
        let target = self.target();
        connect(&ivars.language_picker, target, sel!(languageChanged:));
        connect(&ivars.method_picker, target, sel!(methodChanged:));
        connect(&ivars.encoding_picker, target, sel!(encodingChanged:));
        ivars.encoding_picker.widthAnchor().constraintEqualToConstant(170.0).setActive(true);
        connect(&ivars.spelling_switch, target, sel!(spellingChanged:));
        connect(&ivars.tone_switch, target, sel!(toneChanged:));
        ivars.hotkey_popup.removeAllItems();
        for hotkey in SwitchHotkey::ALL {
            ivars.hotkey_popup.addItemWithTitle(&ns(hotkey.title()));
        }
        connect(&ivars.hotkey_popup, target, sel!(hotkeyChanged:));
        ivars.hotkey_popup.widthAnchor().constraintEqualToConstant(240.0).setActive(true);

        let hero = hero_card(
            mtm,
            tr("Kiểu gõ", "입력 방식"),
            tr("Chọn cách gõ dấu và cách Dokey xử lý chữ.", "입력 언어와 입력 방식을 고르세요."),
            &badge(mtm, BadgeShape::Hexagon, [1.0, 0.68, 0.40], [0.85, 0.30, 0.20], BadgeSymbol::Keycap),
        );
        let card = settings_card(
            mtm,
            &[
                (
                    tr("Ngôn ngữ gõ", "입력 언어"),
                    tr("Tiếng Hàn dùng bàn phím 2-beolsik (두벌식)", "한국어는 두벌식 자판, 베트남어는 Telex·VNI"),
                    &ivars.language_picker,
                ),
                (
                    tr("Kiểu gõ", "입력 방식"),
                    tr(
                        "Gõ dấu bằng chữ cái (Telex) hoặc chữ số (VNI)",
                        "베트남어 성조를 글자(Telex) 또는 숫자(VNI)로 입력",
                    ),
                    &ivars.method_picker,
                ),
                (
                    tr("Bảng mã", "인코딩"),
                    tr(
                        "Dựng sẵn hợp với mọi ứng dụng; tổ hợp tách riêng dấu thanh",
                        "완성형은 모든 앱과 호환, 조합형은 성조 부호를 분리",
                    ),
                    &ivars.encoding_picker,
                ),
                (
                    tr("Kiểm tra chính tả", "맞춤법 검사"),
                    tr(
                        "Giữ nguyên từ không phải tiếng Việt: windows, chrome…",
                        "베트남어가 아닌 단어는 그대로: windows, chrome…",
                    ),
                    &ivars.spelling_switch,
                ),
                (
                    tr("Đặt dấu kiểu mới", "새 성조 위치"),
                    tr("Bật: hoà, khoẻ, thuý · Tắt: hòa, khỏe, thúy", "켜기: hoà, khoẻ, thuý · 끄기: hòa, khỏe, thúy"),
                    &ivars.tone_switch,
                ),
                (
                    tr("Phím chuyển Anh/Việt", "입력 전환 단축키"),
                    tr("Dùng được ở mọi ứng dụng", "모든 앱에서 사용"),
                    &ivars.hotkey_popup,
                ),
            ],
        );
        let views: [&NSView; 3] = [&hero, &card, &ivars.examples];
        let page = vertical(mtm, &views, 12.0, NSLayoutAttribute::Leading);
        full_width(&views, &page);
        page
    }

    fn quick_page(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let ivars = self.ivars();
        let target = self.target();
        connect(&ivars.quick_telex_switch, target, sel!(quickTelexChanged:));
        connect(&ivars.esc_switch, target, sel!(escChanged:));
        connect(&ivars.macro_switch, target, sel!(macrosChanged:));
        let edit = AccentButton::new(mtm, tr("Sửa danh sách…", "목록 편집…"));
        connect(&edit, target, sel!(editMacros:));
        let macro_controls = stack_of(mtm, &[&edit, &ivars.macro_switch]);
        macro_controls.setSpacing(12.0);

        let hero = hero_card(
            mtm,
            tr("Gõ nhanh", "빠른 입력"),
            tr("Gõ tắt, Quick Telex và hoàn tác bằng Esc.", "단축어, Quick Telex, Esc로 되돌리기 (베트남어)."),
            &badge(mtm, BadgeShape::Circle, [0.35, 0.95, 0.90], [0.05, 0.55, 0.70], BadgeSymbol::Bolt),
        );
        let card = settings_card(
            mtm,
            &[
                (
                    tr("Gõ tắt", "단축어"),
                    tr(
                        "Gõ từ tắt rồi dấu cách: vn → Việt Nam, ko → không",
                        "단축어를 입력하고 스페이스: vn → Việt Nam, ko → không",
                    ),
                    &macro_controls,
                ),
                (
                    "Quick Telex",
                    tr(
                        "cc → ch, gg → gi, kk → kh, nn → ng, pp → ph, qq → qu, tt → th (đầu từ)",
                        "단어 첫머리에서 cc → ch, gg → gi, kk → kh, nn → ng, pp → ph, qq → qu, tt → th",
                    ),
                    &ivars.quick_telex_switch,
                ),
                (
                    tr("Hoàn tác bằng Esc", "Esc로 되돌리기"),
                    tr(
                        "Bấm Esc khi đang gõ để trả từ về đúng phím đã gõ: tiếng → tieesng",
                        "입력 중 Esc를 누르면 입력한 키 그대로 되돌립니다: tiếng → tieesng",
                    ),
                    &ivars.esc_switch,
                ),
            ],
        );
        let tips = label(
            mtm,
            tr(
                "Mẹo: gõ \"xin\", dấu cách rồi Backspace là quay lại sửa dấu từ đó (\"f\" ra \"xìn\"). \
                 Xoá phụ âm cuối thì dấu thanh tự về đúng chỗ.",
                "단축어, Quick Telex, Esc 되돌리기는 베트남어 입력에 적용됩니다. \
                 한국어는 Backspace로 자모 단위로 지웁니다 (한 ⌫ → 하).",
            ),
            12.0,
            LabelStyle::note(),
        );
        let views: [&NSView; 4] = [&hero, &card, &ivars.macro_summary, &tips];
        let page = vertical(mtm, &views, 12.0, NSLayoutAttribute::Leading);
        full_width(&views, &page);
        page
    }

    fn apps_page(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let ivars = self.ivars();
        let target = self.target();
        connect(&ivars.per_app_switch, target, sel!(perAppChanged:));
        connect(&ivars.slow_switch, target, sel!(slowChanged:));
        connect(&ivars.login_switch, target, sel!(loginChanged:));
        connect(&ivars.update_switch, target, sel!(updateChanged:));

        let hero = hero_card(
            mtm,
            tr("Ứng dụng", "앱"),
            tr(
                "Dokey tự nhận biết trình duyệt, Electron và ứng dụng thường.",
                "Dokey가 브라우저, Electron 앱, 일반 앱을 자동으로 구분합니다.",
            ),
            &badge(mtm, BadgeShape::Hexagon, [0.42, 0.62, 1.0], [0.18, 0.25, 0.85], BadgeSymbol::Grid),
        );
        let excluded_row = self.excluded_row(mtm);
        let card = settings_card(
            mtm,
            &[
                (
                    tr("Nhớ chế độ theo ứng dụng", "앱별 모드 기억"),
                    tr("Mỗi ứng dụng giữ chế độ Anh/Việt của riêng nó", "앱마다 입력 모드를 따로 기억합니다"),
                    &ivars.per_app_switch,
                ),
                (
                    tr("Tương thích máy chậm", "느린 Mac 호환 모드"),
                    tr(
                        "Thêm 2 ms nghỉ trong Chrome, Edge, Claude, VS Code…",
                        "Chrome, Edge, Claude, VS Code 등에서 2ms 간격 추가",
                    ),
                    &ivars.slow_switch,
                ),
                (
                    tr("Khởi động cùng macOS", "로그인 시 자동 실행"),
                    tr("Tự chạy Dokey khi đăng nhập", "로그인할 때 Dokey 자동 실행"),
                    &ivars.login_switch,
                ),
                (
                    tr("Tự kiểm tra bản mới", "새 버전 자동 확인"),
                    tr(
                        "Báo khi có bản phát hành mới, cập nhật ngay trên máy",
                        "새 버전이 나오면 알리고 바로 업데이트합니다",
                    ),
                    &ivars.update_switch,
                ),
                (
                    tr("Ứng dụng loại trừ", "제외할 앱"),
                    tr("Thêm từ thanh menu: \"Tắt bộ gõ trong …\"", "메뉴 막대에서 추가: \"…에서는 입력기 끄기\""),
                    &excluded_row,
                ),
            ],
        );
        let note = label(
            mtm,
            tr(
                "Trình duyệt và ứng dụng Electron/IDE (Claude, VS Code, Slack, Zalo…): Dokey bôi đen chữ cũ rồi \
                 gõ đè cả cụm chữ mới. Ứng dụng thường (TextEdit, Notes, Terminal…): Dokey dùng Backspace.",
                "브라우저와 Electron/IDE 앱(Claude, VS Code, Slack, KakaoTalk 등): 이전 글자를 선택한 뒤 새 글자로 \
                 덮어씁니다. 일반 앱(TextEdit, 메모, 터미널 등): Backspace로 지웁니다.",
            ),
            12.0,
            LabelStyle::note(),
        );
        let views: [&NSView; 4] = [&hero, &card, &note, &ivars.current_app_line];
        let page = vertical(mtm, &views, 12.0, NSLayoutAttribute::Leading);
        full_width(&views, &page);
        page
    }

    fn excluded_row(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let clear = AccentButton::new(mtm, tr("Bỏ hết", "모두 해제"));
        connect(&clear, self.target(), sel!(clearExcluded:));
        let row = stack_of(mtm, &[&self.ivars().excluded_value, &clear]);
        row.setSpacing(10.0);
        row
    }

    fn about_page(&self, mtm: MainThreadMarker) -> Retained<NSStackView> {
        let update_button = &self.ivars().update_button;
        let emblem = badge(
            mtm,
            BadgeShape::Squircle,
            [0.98, 0.45, 0.86],
            [0.45, 0.20, 0.95],
            BadgeSymbol::Text("đ".to_string()),
        );
        emblem.widthAnchor().constraintEqualToConstant(112.0).setActive(true);
        emblem.heightAnchor().constraintEqualToConstant(112.0).setActive(true);
        let text = label(
            mtm,
            tr(
                "Bộ gõ tiếng Việt và tiếng Hàn cho macOS, chạy trên lõi Dokey Core.\n\
                 Mỗi phím, Dokey dựng lại cả từ, nên chữ trên màn hình luôn khớp với phím đã gõ:\n\
                 không nhảy chữ, không mất chữ, kể cả trong Chrome và Claude.",
                "Dokey Core 엔진 기반의 macOS용 한국어·베트남어 입력기입니다.\n\
                 키를 누를 때마다 글자 전체를 다시 조합하므로, Chrome이나 Claude에서도\n\
                 글자가 뒤섞이거나 사라지지 않습니다.",
            ),
            13.0,
            LabelStyle::note(),
        );
        text.setAlignment(NSTextAlignment::Center);
        let github = AccentButton::new(mtm, tr("Trang dự án trên GitHub", "GitHub 프로젝트 페이지"));
        connect(&github, self.target(), sel!(openGitHub:));
        connect(update_button, self.target(), sel!(checkUpdates:));
        let link = stack_of(mtm, &[update_button, &github]);
        link.setSpacing(10.0);
        let legal = label(
            mtm,
            &format!(
                "© 2026 Do Huy Toan (dhtoan). All rights reserved.\n{}",
                tr(
                    "Phần mềm độc quyền: cấm sao chép, sửa đổi, phân phối lại.",
                    "독점 소프트웨어: 복제, 수정, 재배포를 금지합니다."
                )
            ),
            11.0,
            LabelStyle { color: white(1.0, 0.45), ..LabelStyle::default() },
        );
        legal.setAlignment(NSTextAlignment::Center);
        let name = label(mtm, "Dokey", 32.0, LabelStyle::weight(Weight::Bold));
        let version = label(mtm, &format!("{}{}", tr("Phiên bản ", "버전 "), version()), 13.0, LabelStyle::secondary());
        let views: [&NSView; 6] = [&emblem, &name, &version, &text, &link, &legal];
        let page = vertical(mtm, &views, 8.0, NSLayoutAttribute::CenterX);
        page.setCustomSpacing_afterView(16.0, &text);
        text.widthAnchor().constraintEqualToAnchor_multiplier(&page.widthAnchor(), 0.8).setActive(true);
        page
    }

    // --- State ---

    fn update_placeholder(&self) {
        let placeholder = if settings::korean() {
            tr("Gõ thử ở đây, ví dụ: dkssudgktpdy → 안녕하세요", "여기에 입력해 보세요. 예: dkssudgktpdy → 안녕하세요")
        } else {
            tr("Gõ thử ở đây, ví dụ: Vieetj Nam, dduowngf, Haxy…", "여기에 입력해 보세요. 예: Vieetj Nam → Việt Nam")
        };
        self.ivars().try_field.setPlaceholderString(Some(&ns(placeholder)));
    }

    pub fn refresh(&self) {
        let ivars = self.ivars();
        let delegate = self.delegate();
        let vietnamese = settings::vietnamese(); // typing on (in the chosen language)
        let korean = settings::korean();
        let language_name = if korean { tr("Tiếng Hàn", "한국어") } else { tr("Tiếng Việt", "베트남어") };
        ivars.orb.set_lit(vietnamese);
        ivars.orb.set_title(if vietnamese { tr("Tắt", "끄기") } else { tr("Bật", "켜기") });
        ivars.orb.setToolTip(Some(&ns(if vietnamese {
            tr("Chuyển sang gõ tiếng Anh", "영문 입력으로 전환")
        } else {
            tr("Bật lại bộ gõ", "입력기 다시 켜기")
        })));
        ivars.mode_card.set_value(if vietnamese { language_name } else { tr("Tiếng Anh", "영어") });
        let letter = match (vietnamese, korean) {
            (true, true) => "한",
            (true, false) => "V",
            (false, _) => "E",
        };
        ivars.mode_card.badge.set_symbol(BadgeSymbol::Text(letter.to_string()));
        let key = settings::hotkey().short_title();
        let mode_status = if vietnamese {
            tr("Đang bật · %@ để chuyển", "켜짐 · %@로 전환")
        } else {
            tr("Đang tắt · %@ để bật", "꺼짐 · %@로 켜기")
        };
        ivars.mode_card.set_status(&fill(mode_status, key), vietnamese);
        ivars.language_picker.set_selected_index(usize::from(korean));
        self.update_placeholder();

        let ready = ivars.assume_ready.get()
            || (permission::is_trusted() && delegate.as_ref().is_some_and(|delegate| delegate.tap_running()));
        ivars.permission_card.set_value(if ready {
            tr("Sẵn sàng", "준비됨")
        } else {
            tr("Chưa cấp", "권한 없음")
        });
        ivars.permission_card.set_status(
            if ready {
                tr("Dokey đang nghe bàn phím", "Dokey가 키보드를 받고 있습니다")
            } else {
                tr("Cần quyền để gõ", "입력하려면 권한이 필요합니다")
            },
            ready,
        );
        ivars.permission_card.set_accessory(if ready { None } else { Some(&ivars.permission_button) });
        let permission_badge = &ivars.permission_card.badge;
        if ready {
            permission_badge.set_symbol(BadgeSymbol::Check);
            permission_badge.set_top(rgb(0.40, 0.92, 0.62));
            permission_badge.set_bottom(rgb(0.05, 0.55, 0.40));
        } else {
            permission_badge.set_symbol(BadgeSymbol::Text("!".to_string()));
            permission_badge.set_top(rgb(1.0, 0.78, 0.40));
            permission_badge.set_bottom(rgb(0.90, 0.40, 0.10));
        }

        let vni = settings::method() == METHOD_VNI;
        let combining = settings::encoding() == ENCODING_COMBINING;
        if korean {
            ivars.method_card.set_value(tr("2-beolsik", "두벌식"));
            ivars.method_card.set_status(tr("Bàn phím tiếng Hàn chuẩn", "표준 한국어 자판"), true);
        } else {
            ivars.method_card.set_value(if vni { "VNI" } else { "Telex" });
            ivars.method_card.set_status(
                if combining {
                    tr("Unicode tổ hợp", "유니코드 조합형")
                } else {
                    tr("Unicode dựng sẵn", "유니코드 완성형")
                },
                true,
            );
        }

        match delegate.as_ref().and_then(|delegate| delegate.front_app()) {
            Some(front) => {
                let kind = front.kind.title();
                ivars.app_card.set_value(&front.name);
                ivars.app_card.set_status(&format!("{}{kind}", tr("Nhóm: ", "유형: ")), true);
                ivars.app_card.badge.set_symbol(front.icon.map_or(BadgeSymbol::Grid, BadgeSymbol::Image));
                let line = format!("{}{} ({kind}).", tr("Ứng dụng vừa dùng: ", "최근 사용한 앱: "), front.name);
                ivars.current_app_line.setStringValue(&ns(&line));
            }
            None => {
                ivars.app_card.set_value("—");
                ivars.app_card.set_status(tr("Chưa có", "없음"), false);
                ivars.app_card.badge.set_symbol(BadgeSymbol::Grid);
                ivars.current_app_line.setStringValue(&ns(""));
            }
        }

        let count = delegate.as_ref().map_or(0, |delegate| delegate.edit_count());
        ivars.count_card.set_value(&format!("{}{}", grouped(count), tr(" từ", " 단어")));
        ivars.count_card.set_status(tr("từ lúc mở Dokey", "Dokey 실행 이후"), true);

        ivars.method_picker.set_selected_index(usize::from(vni));
        ivars.encoding_picker.set_selected_index(usize::from(combining));
        ivars.spelling_switch.set_on(settings::check_spelling());
        ivars.tone_switch.set_on(settings::modern_tone_style());
        ivars.hotkey_popup.selectItemAtIndex(settings::hotkey().raw_value());
        let examples = if korean {
            tr(
                "Ví dụ tiếng Hàn:  dkssudgktpdy → 안녕하세요   ·   rkatkgkqslek → 감사합니다   ·   \
                 Shift + q w e r t → ㅃ ㅉ ㄸ ㄲ ㅆ",
                "예:  dkssudgktpdy → 안녕하세요   ·   rkatkgkqslek → 감사합니다   ·   Shift + q w e r t → ㅃ ㅉ ㄸ ㄲ ㅆ",
            )
        } else if vni {
            "Ví dụ VNI:  Vie65t Nam → Việt Nam   ·   d9u7o7ng2 → đường   ·   \
             1–5 = sắc huyền hỏi ngã nặng, 6 = mũ, 7 = móc, 8 = trăng, 9 = đ"
        } else {
            "Ví dụ Telex:  Vieetj Nam → Việt Nam   ·   dduowngf → đường   ·   \
             s f r x j = sắc huyền hỏi ngã nặng, aa ee oo = â ê ô, aw ow uw = ă ơ ư, dd = đ"
        };
        ivars.examples.setStringValue(&ns(examples));

        ivars.per_app_switch.set_on(settings::remember_mode_per_app());
        ivars.quick_telex_switch.set_on(settings::quick_telex());
        ivars.esc_switch.set_on(settings::undo_with_esc());
        ivars.macro_switch.set_on(settings::macros_enabled());
        let summary = if settings::macros_enabled() {
            fill(
                tr(
                    "Đang có %d từ tắt. Viết hoa từ tắt để viết hoa nội dung (Vn → Việt Nam, VN → VIỆT NAM).",
                    "단축어 %d개. 단축어를 대문자로 쓰면 내용도 대문자가 됩니다 (Vn → Việt Nam, VN → VIỆT NAM).",
                ),
                &settings::macro_count().to_string(),
            )
        } else {
            tr("Gõ tắt đang tắt.", "단축어가 꺼져 있습니다.").to_string()
        };
        ivars.macro_summary.setStringValue(&ns(&summary));
        let excluded = settings::excluded_apps();
        let excluded_text = if excluded.is_empty() {
            tr("Chưa có", "없음").to_string()
        } else {
            format!("{}{}", excluded.len(), tr(" ứng dụng", "개 앱"))
        };
        ivars.excluded_value.setStringValue(&ns(&excluded_text));
        ivars.slow_switch.set_on(settings::slow_machine_mode());
        ivars.login_switch.set_on(login_item::is_enabled());
        ivars.update_switch.set_on(settings::auto_check_updates());
        let update_title = match updater::available_version(self.mtm()) {
            Some(version) => format!("{}{version}", tr("Cập nhật lên ", "업데이트: ")),
            None => tr("Kiểm tra cập nhật", "업데이트 확인").to_string(),
        };
        ivars.update_button.set_title(&update_title);
    }

    pub fn present(&self) {
        let window = &self.ivars().window;
        self.refresh();
        if !window.isVisible() {
            window.center();
        }
        activate_app(self.mtm());
        window.makeKeyAndOrderFront(None);
        self.ivars().mode_card.badge.start_floating();
        self.stop_timer();
        let weak = Weak::new(self);
        let timer = repeating_timer(1.5, move || {
            if let Some(panel) = weak.load() {
                panel.refresh();
            }
        });
        self.ivars().timer.replace(Some(timer));
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.ivars().timer.take() {
            timer.invalidate();
        }
    }

    pub fn show_page(&self, index: usize) {
        self.select(index, false);
    }

    fn select(&self, index: usize, animated: bool) {
        let ivars = self.ivars();
        let pages = ivars.pages.borrow();
        for (i, page) in pages.iter().enumerate() {
            page.setHidden(i != index);
        }
        for (i, button) in ivars.sidebar_buttons.borrow().iter().enumerate() {
            button.set_selected(i == index);
        }
        if let Some(title) = titles().get(index) {
            ivars.page_title.setStringValue(&ns(title));
        }
        ivars.orb.setHidden(index != 0);
        let Some(page) = pages.get(index) else { return };
        if !animated {
            page.setAlphaValue(1.0);
            return;
        }
        page.setAlphaValue(0.0);
        let page = page.clone();
        let changes = RcBlock::new(move |context: NonNull<NSAnimationContext>| {
            // SAFETY: AppKit passes the current animation context, which is
            // valid for the duration of the block.
            unsafe { context.as_ref() }.setDuration(0.22);
            page.animator().setAlphaValue(1.0);
        });
        NSAnimationContext::runAnimationGroup_completionHandler(&changes, None);
    }

    fn changed(&self) {
        if let Some(delegate) = self.delegate() {
            delegate.settings_changed();
        }
        self.refresh();
    }
}

/// The app's version as the About page shows it.
pub fn version() -> String {
    bundle_version().unwrap_or_else(|| "?".to_string())
}

/// The app icon, or an empty image when the program runs outside its bundle.
pub fn app_icon(mtm: MainThreadMarker) -> Retained<NSImage> {
    app(mtm).applicationIconImage().unwrap_or_else(|| NSImage::initWithSize(NSImage::alloc(), Default::default()))
}

/// A page header card: big title and subtitle with a glossy emblem.
fn hero_card(mtm: MainThreadMarker, title: &str, subtitle: &str, badge: &GlossyBadge) -> Retained<GlassCard> {
    let card = GlassCard::new(mtm);
    let title = label(mtm, title, 22.0, LabelStyle::weight(Weight::Bold));
    let subtitle = label(mtm, subtitle, 13.0, LabelStyle::secondary());
    let text = vertical(mtm, &[&title, &subtitle], 4.0, NSLayoutAttribute::Leading);
    let views: [&NSView; 2] = [badge, &text];
    add_subviews(&card, &views);
    activate(&[
        card.heightAnchor().constraintEqualToConstant(88.0),
        badge.widthAnchor().constraintEqualToConstant(80.0),
        badge.heightAnchor().constraintEqualToConstant(80.0),
        badge.leadingAnchor().constraintEqualToAnchor_constant(&card.leadingAnchor(), 8.0),
        badge.centerYAnchor().constraintEqualToAnchor(&card.centerYAnchor()),
        text.leadingAnchor().constraintEqualToAnchor_constant(&badge.trailingAnchor(), 6.0),
        text.centerYAnchor().constraintEqualToAnchor(&card.centerYAnchor()),
    ]);
    card
}

/// A glass card holding rows of "title + explanation ... control".
fn settings_card(mtm: MainThreadMarker, rows: &[(&str, &str, &NSView)]) -> Retained<GlassCard> {
    let card = GlassCard::new(mtm);
    let stack = vertical(mtm, &[], 0.0, NSLayoutAttribute::Leading);
    let low = NSLayoutPriorityDefaultLow;
    for (index, (title, explanation, control)) in rows.iter().enumerate() {
        if index > 0 {
            let line = plain_view(mtm);
            line.setWantsLayer(true);
            if let Some(layer) = line.layer() {
                layer.setBackgroundColor(Some(&white(1.0, 0.07).CGColor()));
            }
            line.heightAnchor().constraintEqualToConstant(1.0).setActive(true);
            stack.addArrangedSubview(&line);
            line.widthAnchor().constraintEqualToAnchor(&stack.widthAnchor()).setActive(true);
        }
        let title = label(mtm, title, 13.0, LabelStyle::weight(Weight::Semibold));
        let explanation = label(mtm, explanation, 11.0, LabelStyle::secondary());
        let text = vertical(mtm, &[&title, &explanation], 2.0, NSLayoutAttribute::Leading);
        let spacer = plain_view(mtm);
        spacer.setContentHuggingPriority_forOrientation(low, NSLayoutConstraintOrientation::Horizontal);
        let line = stack_of(mtm, &[&text, &spacer, control]);
        line.setOrientation(NSUserInterfaceLayoutOrientation::Horizontal);
        line.setAlignment(NSLayoutAttribute::CenterY);
        line.setEdgeInsets(NSEdgeInsets { top: 0.0, left: 18.0, bottom: 0.0, right: 18.0 });
        stack.addArrangedSubview(&line);
        line.widthAnchor().constraintEqualToAnchor(&stack.widthAnchor()).setActive(true);
        // A fixed row height keeps the card's height exact, so pages never stretch or shift.
        line.heightAnchor().constraintEqualToConstant(50.0).setActive(true);
    }
    let views: [&NSView; 1] = [&stack];
    add_subviews(&card, &views);
    activate(&[
        stack.leadingAnchor().constraintEqualToAnchor(&card.leadingAnchor()),
        stack.trailingAnchor().constraintEqualToAnchor(&card.trailingAnchor()),
        stack.topAnchor().constraintEqualToAnchor_constant(&card.topAnchor(), 3.0),
        stack.bottomAnchor().constraintEqualToAnchor_constant(&card.bottomAnchor(), -3.0),
    ]);
    card
}

/// Cards side by side filling the whole width, edges pinned so every row of
/// the dashboard lines up. `weights`: relative widths (default equal).
fn card_row(mtm: MainThreadMarker, views: &[&NSView], height: f64, weights: Option<&[f64]>) -> Retained<NSView> {
    let spacing = 12.0;
    let row = plain_view(mtm);
    let weight = |index: usize| weights.and_then(|weights| weights.get(index)).copied().unwrap_or(1.0);
    let mut constraints: Vec<Retained<NSLayoutConstraint>> = vec![row.heightAnchor().constraintEqualToConstant(height)];
    let mut previous: Option<&NSView> = None;
    for (index, view) in views.iter().enumerate() {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        row.addSubview(view);
        constraints.push(view.topAnchor().constraintEqualToAnchor(&row.topAnchor()));
        constraints.push(view.bottomAnchor().constraintEqualToAnchor(&row.bottomAnchor()));
        match (previous, views.first()) {
            (Some(previous), Some(first)) => {
                constraints
                    .push(view.leadingAnchor().constraintEqualToAnchor_constant(&previous.trailingAnchor(), spacing));
                let ratio = weight(index) / weight(0);
                constraints.push(view.widthAnchor().constraintEqualToAnchor_multiplier(&first.widthAnchor(), ratio));
            }
            _ => constraints.push(view.leadingAnchor().constraintEqualToAnchor(&row.leadingAnchor())),
        }
        previous = Some(view);
    }
    if let Some(last) = views.last() {
        constraints.push(last.trailingAnchor().constraintEqualToAnchor(&row.trailingAnchor()));
    }
    activate(&constraints);
    row
}

fn full_width(views: &[&NSView], stack: &NSStackView) {
    for view in views {
        view.widthAnchor().constraintEqualToAnchor(&stack.widthAnchor()).setActive(true);
    }
}
