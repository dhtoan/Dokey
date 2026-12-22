// Dokey for macOS - menu bar app.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSControlStateValueOff, NSControlStateValueOn,
    NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSRunningApplication, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength, NSWorkspace, NSWorkspaceApplicationKey, NSWorkspaceDidActivateApplicationNotification,
};
use objc2_application_services::AXUIElement;
use objc2_core_foundation::CFString;
use objc2_foundation::{NSAppleEventDescriptor, NSAppleEventManager, NSNotification, NSProcessInfo, NSString, NSTimer};

use super::ax::copy_attribute;
use super::control_panel::{self, ControlPanel, FrontApp, PanelDelegate};
use super::permission::{self, PermissionWindow};
use super::tap::KeyboardTap;
use super::util::{activate_app, alert, app, fill, ns, on_main, repeating_timer};
use super::{login_item, settings, status_icon, updater};
use crate::apps::{self, site_rule, AppKind, DeliveryProfile};
use crate::engine::SharedEngine;
use crate::keys::SwitchHotkey;
use crate::l10n::tr;
use crate::prefs::{ENCODING_COMBINING, ENCODING_UNICODE, METHOD_TELEX, METHOD_VNI};

thread_local! {
    /// The app delegate, for the tap's switch shortcut. NSApplication does
    /// not keep its delegate alive; this does.
    static DELEGATE: OnceCell<Retained<AppDelegate>> = const { OnceCell::new() };
}

/// Creates the app delegate and makes it the delegate of `application`.
pub fn install(application: &NSApplication, mtm: MainThreadMarker) {
    let delegate = DELEGATE.with(|delegate| delegate.get_or_init(|| AppDelegate::new(mtm)).clone());
    application.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
}

/// The user pressed the switch shortcut. Runs on the main thread.
fn toggle_from_tap() {
    DELEGATE.with(|delegate| {
        if let Some(delegate) = delegate.get() {
            delegate.toggle_mode();
        }
    });
}

/// Four-character codes of Apple events.
const fn four_cc(code: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*code)
}
const AE_OPEN_APPLICATION: u32 = four_cc(b"oapp");
const AE_KEY_PROP_DATA: u32 = four_cc(b"prdt");
const AE_LAUNCHED_AS_LOGIN_ITEM: u32 = four_cc(b"lgit");

/// Started by the login item: stay quietly in the menu bar.
fn launched_at_login() -> bool {
    if let Some(event) = NSAppleEventManager::sharedAppleEventManager().currentAppleEvent() {
        // SAFETY: `eventID` returns a four-character code, and
        // `paramDescriptorForKeyword:` takes one and returns a descriptor or nil.
        let (event_id, property): (u32, Option<Retained<NSAppleEventDescriptor>>) =
            unsafe { (msg_send![&*event, eventID], msg_send![&*event, paramDescriptorForKeyword: AE_KEY_PROP_DATA]) };
        if event_id == AE_OPEN_APPLICATION
            && property.is_some_and(|property| property.enumCodeValue() == AE_LAUNCHED_AS_LOGIN_ITEM)
        {
            return true;
        }
    }
    NSProcessInfo::processInfo().systemUptime() < 120.0
}

/// The app the user is typing in.
struct Front {
    bundle_id: String,
    name: String,
    kind: AppKind,
    icon: Option<Retained<NSImage>>,
}

pub struct DelegateIvars {
    engine: Arc<SharedEngine>,
    tap: Arc<KeyboardTap>,
    status_item: RefCell<Option<Retained<NSStatusItem>>>,
    permission_window: RefCell<Option<Retained<PermissionWindow>>>,
    control_panel: RefCell<Option<Retained<ControlPanel>>>,
    watchdog: RefCell<Option<Retained<NSTimer>>>,
    front_app: RefCell<Option<Front>>,
    /// Google Docs and friends, recognised from the front window's title.
    site_profile: Cell<Option<DeliveryProfile>>,
    /// What kind each app seen so far is, by bundle id.
    kinds: RefCell<HashMap<String, AppKind>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyAppDelegate"]
    #[ivars = DelegateIvars]
    pub struct AppDelegate;

    unsafe impl NSObjectProtocol for AppDelegate {}

    unsafe impl NSApplicationDelegate for AppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            self.launch();
        }

        /// Opening Dokey.app again (Finder, Launchpad, Spotlight) shows the control panel.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn should_handle_reopen(&self, _sender: &NSApplication, _has_visible_windows: bool) -> bool {
            self.show_control_panel();
            false
        }
    }

    unsafe impl NSMenuDelegate for AppDelegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_needs_update(&self, menu: &NSMenu) {
            self.fill_menu(menu);
        }
    }

    impl AppDelegate {
        #[unsafe(method(appActivated:))]
        fn app_activated(&self, note: &NSNotification) {
            // SAFETY: a constant of AppKit that never changes after the library is loaded.
            let key: &NSString = unsafe { NSWorkspaceApplicationKey };
            let Some(value) = note.userInfo().and_then(|info| info.objectForKey(key)) else { return };
            if let Some(app) = value.downcast_ref::<NSRunningApplication>() {
                self.activate(app);
            }
        }

        #[unsafe(method(menuToggleMode:))]
        fn menu_toggle_mode(&self, _sender: Option<&AnyObject>) {
            self.toggle_mode();
        }

        #[unsafe(method(menuControlPanel:))]
        fn menu_control_panel(&self, _sender: Option<&AnyObject>) {
            self.show_control_panel();
        }

        #[unsafe(method(menuSetLanguage:))]
        fn menu_set_language(&self, sender: &NSMenuItem) {
            let Some(code) = sender.representedObject() else { return };
            if let Some(code) = code.downcast_ref::<NSString>() {
                self.set_language(&code.to_string());
            }
        }

        #[unsafe(method(menuToggleExcluded:))]
        fn menu_toggle_excluded(&self, _sender: Option<&AnyObject>) {
            let Some(id) = self.front_bundle_id() else { return };
            self.set_excluded(!self.is_excluded(Some(&id)), &id);
        }

        #[unsafe(method(menuCheckUpdates:))]
        fn menu_check_updates(&self, _sender: Option<&AnyObject>) {
            updater::check(self.mtm(), true);
        }

        #[unsafe(method(menuInstallUpdate:))]
        fn menu_install_update(&self, _sender: Option<&AnyObject>) {
            updater::show_available(self.mtm());
        }

        #[unsafe(method(menuSetMethod:))]
        fn menu_set_method(&self, sender: &NSMenuItem) {
            settings::set_method(sender.tag());
            self.engine_options_changed();
        }

        #[unsafe(method(menuSetEncoding:))]
        fn menu_set_encoding(&self, sender: &NSMenuItem) {
            settings::set_encoding(sender.tag());
            self.engine_options_changed();
        }

        #[unsafe(method(menuToggleSpelling:))]
        fn menu_toggle_spelling(&self, _sender: Option<&AnyObject>) {
            settings::set_check_spelling(!settings::check_spelling());
            self.engine_options_changed();
        }

        #[unsafe(method(menuToggleTone:))]
        fn menu_toggle_tone(&self, _sender: Option<&AnyObject>) {
            settings::set_modern_tone_style(!settings::modern_tone_style());
            self.engine_options_changed();
        }

        #[unsafe(method(menuSetHotkey:))]
        fn menu_set_hotkey(&self, sender: &NSMenuItem) {
            settings::set_hotkey(SwitchHotkey::from_raw(sender.tag()).unwrap_or(SwitchHotkey::ControlShift));
            self.push_state();
        }

        #[unsafe(method(menuTogglePerApp:))]
        fn menu_toggle_per_app(&self, _sender: Option<&AnyObject>) {
            settings::set_remember_mode_per_app(!settings::remember_mode_per_app());
        }

        #[unsafe(method(menuToggleSlow:))]
        fn menu_toggle_slow(&self, _sender: Option<&AnyObject>) {
            settings::set_slow_machine_mode(!settings::slow_machine_mode());
            self.push_state();
        }

        #[unsafe(method(menuToggleLogin:))]
        fn menu_toggle_login(&self, _sender: Option<&AnyObject>) {
            if let Some(error) = login_item::set_enabled(!login_item::is_enabled()) {
                let mtm = self.mtm();
                let dialog = alert(
                    mtm,
                    tr("Không đổi được mục khởi động cùng macOS", "로그인 항목을 변경하지 못했습니다"),
                    &error,
                    &[],
                );
                activate_app(mtm);
                dialog.runModal();
            }
        }

        #[unsafe(method(menuPermission:))]
        fn menu_permission(&self, _sender: Option<&AnyObject>) {
            self.show_permission_guide();
        }

        #[unsafe(method(menuAbout:))]
        fn menu_about(&self, _sender: Option<&AnyObject>) {
            let mtm = self.mtm();
            let dialog = alert(
                mtm,
                &format!("Dokey {}", control_panel::version()),
                tr(
                    "Bộ gõ tiếng Việt và tiếng Hàn cho macOS, chạy trên lõi Dokey Core.\n\
                     Telex, VNI, 2-beolsik, kiểm tra chính tả, giữ nguyên từ tiếng Anh.\n\
                     \n\
                     © 2026 Do Huy Toan (dhtoan). All rights reserved.\n\
                     Phần mềm độc quyền: cấm sao chép, sửa đổi, phân phối lại.",
                    "Dokey Core 엔진 기반의 macOS용 한국어·베트남어 입력기입니다.\n\
                     두벌식, Telex, VNI, 맞춤법 검사, 영어 단어 유지.\n\
                     \n\
                     © 2026 Do Huy Toan (dhtoan). All rights reserved.\n\
                     독점 소프트웨어: 복제, 수정, 재배포를 금지합니다.",
                ),
                &[],
            );
            if let Some(icon) = app(mtm).applicationIconImage() {
                // SAFETY: a valid image; the alert keeps its own reference.
                unsafe { dialog.setIcon(Some(&icon)) };
            }
            activate_app(mtm);
            dialog.runModal();
        }
    }
);

/// What the control panel asks of the app. It holds the delegate weakly, as
/// the panel is owned by the delegate.
struct PanelBridge(Weak<AppDelegate>);

impl PanelBridge {
    fn with<R>(&self, action: impl FnOnce(&AppDelegate) -> R) -> Option<R> {
        self.0.load().map(|delegate| action(&delegate))
    }
}

impl PanelDelegate for PanelBridge {
    fn toggle_mode(&self) {
        self.with(AppDelegate::toggle_mode);
    }

    fn settings_changed(&self) {
        self.with(|delegate| {
            delegate.engine_options_changed();
            delegate.update_icon();
        });
    }

    fn show_permission(&self) {
        self.with(AppDelegate::show_permission_guide);
    }

    fn front_app(&self) -> Option<FrontApp> {
        self.with(|delegate| {
            let front = delegate.ivars().front_app.borrow();
            front.as_ref().map(|front| FrontApp {
                name: front.name.clone(),
                kind: front.kind,
                icon: front.icon.clone(),
            })
        })
        .flatten()
    }

    fn tap_running(&self) -> bool {
        self.with(|delegate| delegate.ivars().tap.is_running()).unwrap_or(false)
    }

    fn clear_excluded(&self) {
        self.with(|delegate| {
            settings::set_excluded_apps(&[]);
            delegate.ivars().engine.reset();
            delegate.push_state();
            delegate.update_icon();
        });
    }

    fn check_updates(&self) {
        self.with(|delegate| updater::show_available(delegate.mtm()));
    }

    fn set_language(&self, code: &str) {
        self.with(|delegate| delegate.set_language(code));
    }

    fn edit_count(&self) -> usize {
        self.with(|delegate| delegate.ivars().tap.edited_words()).unwrap_or(0)
    }
}

impl AppDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let engine = Arc::new(SharedEngine::new(settings::engine_options()));
        let tap = KeyboardTap::new(Arc::clone(&engine), toggle_from_tap);
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            engine,
            tap,
            status_item: RefCell::new(None),
            permission_window: RefCell::new(None),
            control_panel: RefCell::new(None),
            watchdog: RefCell::new(None),
            front_app: RefCell::new(None),
            site_profile: Cell::new(None),
            kinds: RefCell::new(HashMap::new()),
        });
        // SAFETY: `init` is the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn target(&self) -> &AnyObject {
        self.as_ref()
    }

    fn launch(&self) {
        let mtm = self.mtm();
        let ivars = self.ivars();
        let status_item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        if let Some(button) = status_item.button(mtm) {
            button.setToolTip(Some(&ns("Dokey")));
        }
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(self)));
        status_item.setMenu(Some(&menu));
        ivars.status_item.replace(Some(status_item));

        ivars.engine.set_macros(&settings::active_macros());
        self.push_state();
        self.update_icon();

        let workspace = NSWorkspace::sharedWorkspace();
        // SAFETY: the delegate implements `appActivated:` taking the
        // notification, and lives as long as the app, so the centre never
        // messages a dead observer.
        unsafe {
            workspace.notificationCenter().addObserver_selector_name_object(
                self.target(),
                sel!(appActivated:),
                Some(NSWorkspaceDidActivateApplicationNotification),
                None,
            );
        }
        if let Some(front) = workspace.frontmostApplication() {
            self.activate(&front);
        }

        self.install_main_menu(mtm);
        let weak = Weak::new(self);
        updater::start(mtm, move || {
            if let Some(delegate) = weak.load() {
                delegate.refresh_panel();
            }
        });
        if !ivars.tap.start() {
            self.show_permission_guide();
        } else if !launched_at_login() {
            self.show_control_panel();
        }
        // Watchdog: start the tap once permission arrives, and switch it back
        // on if macOS disabled it (timeouts, secure input in password fields).
        let weak = Weak::new(self);
        let watchdog = repeating_timer(2.0, move || {
            let Some(delegate) = weak.load() else { return };
            let tap = &delegate.ivars().tap;
            if !tap.is_running() {
                if permission::is_trusted() && tap.start() {
                    delegate.refresh_panel();
                }
            } else {
                tap.ensure_enabled();
            }
            delegate.apply_tuning(); // picks up `defaults write` tuning while running
        });
        ivars.watchdog.replace(Some(watchdog));
    }

    // --- Control panel ---

    /// The panel, cloned out so that no borrow is held while it works.
    fn panel(&self) -> Option<Retained<ControlPanel>> {
        self.ivars().control_panel.borrow().clone()
    }

    fn refresh_panel(&self) {
        if let Some(panel) = self.panel() {
            panel.refresh();
        }
    }

    fn show_control_panel(&self) {
        let mtm = self.mtm();
        let panel = self.panel().unwrap_or_else(|| {
            let panel = ControlPanel::new(mtm);
            panel.set_delegate(Rc::new(PanelBridge(Weak::new(self))));
            panel.set_on_close(|| {
                // Back to a menu-bar-only app once the window is gone.
                on_main(|mtm| {
                    app(mtm).setActivationPolicy(NSApplicationActivationPolicy::Accessory);
                });
            });
            self.ivars().control_panel.replace(Some(panel.clone()));
            panel
        });
        // A Dock icon and ⌘-Tab entry while the window is open, like other apps.
        app(mtm).setActivationPolicy(NSApplicationActivationPolicy::Regular);
        panel.present();
    }

    /// ⌘W, ⌘M and ⌘Q for the control panel.
    fn install_main_menu(&self, mtm: MainThreadMarker) {
        let main = NSMenu::new(mtm);
        let app_item = NSMenuItem::new(mtm);
        let app_menu = NSMenu::new(mtm);
        app_menu.addItem(&self.item(tr("Giới thiệu Dokey", "Dokey 정보"), sel!(menuAbout:)));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&menu_item(mtm, tr("Ẩn Dokey", "Dokey 가리기"), Some(sel!(hide:)), "h"));
        app_menu.addItem(&menu_item(mtm, tr("Thoát Dokey", "Dokey 종료"), Some(sel!(terminate:)), "q"));
        app_item.setSubmenu(Some(&app_menu));
        main.addItem(&app_item);
        let window_item = NSMenuItem::new(mtm);
        let window_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &ns(tr("Cửa sổ", "윈도우")));
        window_menu.addItem(&menu_item(mtm, tr("Đóng", "닫기"), Some(sel!(performClose:)), "w"));
        window_menu.addItem(&menu_item(mtm, tr("Thu nhỏ", "최소화"), Some(sel!(performMiniaturize:)), "m"));
        window_item.setSubmenu(Some(&window_menu));
        main.addItem(&window_item);
        app(mtm).setMainMenu(Some(&main));
    }

    // --- State ---

    fn front_bundle_id(&self) -> Option<String> {
        let front = self.ivars().front_app.borrow();
        front.as_ref().map(|front| front.bundle_id.clone()).filter(|id| !id.is_empty())
    }

    /// Vietnamese is on and the front app is not excluded.
    fn vietnamese_active(&self) -> bool {
        settings::vietnamese() && !self.is_excluded(self.front_bundle_id().as_deref())
    }

    fn is_excluded(&self, bundle_id: Option<&str>) -> bool {
        match bundle_id {
            Some(id) if !id.is_empty() => settings::excluded_apps().iter().any(|excluded| excluded == id),
            _ => false,
        }
    }

    fn front_kind(&self) -> Option<AppKind> {
        self.ivars().front_app.borrow().as_ref().map(|front| front.kind)
    }

    fn refresh_site_rule(&self) {
        self.ivars().site_profile.set(self.site_rule());
    }

    fn site_rule(&self) -> Option<DeliveryProfile> {
        if self.front_kind() != Some(AppKind::Browser) {
            return None;
        }
        let pid = NSWorkspace::sharedWorkspace().frontmostApplication()?.processIdentifier();
        // SAFETY: creates an accessibility object for a process id; a process
        // that is gone merely makes the calls below fail.
        let application = unsafe { AXUIElement::new_application(pid) };
        let window = copy_attribute(&application, "AXFocusedWindow")?;
        let title = copy_attribute(window.downcast_ref::<AXUIElement>()?, "AXTitle")?;
        let title = title.downcast_ref::<CFString>()?.to_string();
        site_rule::profile_for_window_title(&title, settings::slow_machine_mode())
    }

    fn push_state(&self) {
        let ivars = self.ivars();
        let mut state = ivars.tap.state();
        state.vietnamese = self.vietnamese_active();
        state.undo_with_esc = settings::undo_with_esc();
        state.site_profile = ivars.site_profile.get();
        state.hotkey = settings::hotkey();
        state.combining = settings::encoding() == ENCODING_COMBINING;
        state.app_kind = self.front_kind().unwrap_or(AppKind::Normal);
        state.vs_code = apps::is_vs_code(&self.front_bundle_id().unwrap_or_default());
        state.profile = state.app_kind.profile(settings::slow_machine_mode(), &settings::tuning());
        state.debug_log = settings::debug_log();
        state.korean = settings::korean();
        ivars.engine.set_language(settings::language());
        ivars.tap.set_state(state);
        self.refresh_panel();
    }

    fn apply_tuning(&self) {
        let ivars = self.ivars();
        self.refresh_site_rule();
        let mut state = ivars.tap.state();
        state.site_profile = ivars.site_profile.get();
        state.profile = state.app_kind.profile(settings::slow_machine_mode(), &settings::tuning());
        state.debug_log = settings::debug_log();
        state.korean = settings::korean(); // picks up `defaults write ... language` while running
        ivars.engine.set_language(settings::language());
        ivars.tap.set_state(state);
    }

    fn update_icon(&self) {
        let image = status_icon::image(self.vietnamese_active(), settings::korean());
        let status_item = self.ivars().status_item.borrow();
        if let Some(button) = status_item.as_ref().and_then(|item| item.button(self.mtm())) {
            button.setImage(Some(&image));
        }
    }

    fn set_vietnamese(&self, on: bool, remember: bool) {
        settings::set_vietnamese(on);
        if remember && settings::remember_mode_per_app() {
            // As in every version of Dokey, an app without a bundle id is
            // remembered under the empty name.
            let id = self.ivars().front_app.borrow().as_ref().map(|front| front.bundle_id.clone());
            if let Some(id) = id {
                settings::save_mode(on, &id);
            }
        }
        self.ivars().engine.reset();
        self.push_state();
        self.update_icon();
        self.refresh_panel();
    }

    fn toggle_mode(&self) {
        // In an excluded app the shortcut means "type Vietnamese here after all".
        if let Some(id) = self.front_bundle_id().filter(|id| self.is_excluded(Some(id))) {
            self.set_excluded(false, &id);
            if !settings::vietnamese() {
                self.set_vietnamese(true, true);
            }
            return;
        }
        self.set_vietnamese(!settings::vietnamese(), true);
    }

    fn set_excluded(&self, excluded: bool, bundle_id: &str) {
        let mut list: Vec<String> = settings::excluded_apps().into_iter().filter(|id| id != bundle_id).collect();
        if excluded {
            list.push(bundle_id.to_string());
        }
        settings::set_excluded_apps(&list);
        self.ivars().engine.reset();
        self.push_state();
        self.update_icon();
    }

    fn engine_options_changed(&self) {
        let engine = &self.ivars().engine;
        engine.set_options(settings::engine_options());
        engine.set_macros(&settings::active_macros());
        self.push_state();
    }

    /// Whether `app` is a browser, an Electron app or an ordinary one.
    fn classify(&self, app: &NSRunningApplication) -> AppKind {
        let Some(id) = app.bundleIdentifier() else { return AppKind::Normal };
        let id = id.to_string();
        if let Some(known) = self.ivars().kinds.borrow().get(&id) {
            return *known;
        }
        let kind = apps::classify(&id, || {
            let bundle = app.bundleURL()?.path()?.to_string();
            let entries = std::fs::read_dir(format!("{bundle}/Contents/Frameworks")).ok();
            let names = entries.into_iter().flatten().flatten();
            Some(names.filter_map(|entry| entry.file_name().into_string().ok()).collect())
        });
        self.ivars().kinds.borrow_mut().insert(id, kind);
        kind
    }

    fn activate(&self, app: &NSRunningApplication) {
        let ivars = self.ivars();
        ivars.engine.reset();
        if i64::from(app.processIdentifier()) == i64::from(std::process::id()) {
            // Typing in Dokey's own panel (the "Gõ thử" box): a normal Cocoa text field.
            let mut state = ivars.tap.state();
            state.app_kind = AppKind::Normal;
            state.vs_code = false;
            state.profile = AppKind::Normal.profile(settings::slow_machine_mode(), &settings::tuning());
            ivars.tap.set_state(state);
            return;
        }
        let id = app.bundleIdentifier().map(|id| id.to_string()).unwrap_or_default();
        let name = app.localizedName().map_or_else(|| id.clone(), |name| name.to_string());
        let front = Front { bundle_id: id.clone(), name, kind: self.classify(app), icon: app.icon() };
        ivars.front_app.replace(Some(front));
        self.refresh_site_rule();
        let saved = if settings::remember_mode_per_app() && !id.is_empty() { settings::saved_mode(&id) } else { None };
        match saved {
            Some(saved) if saved != settings::vietnamese() => self.set_vietnamese(saved, false),
            _ => self.push_state(),
        }
        self.refresh_panel();
        self.update_icon();
    }

    /// "vi" or "ko". Switching language also turns typing on.
    fn set_language(&self, code: &str) {
        settings::set_language_code(code);
        self.ivars().engine.reset();
        if !settings::vietnamese() {
            settings::set_vietnamese(true);
        }
        self.push_state();
        self.update_icon();
    }

    fn show_permission_guide(&self) {
        let existing = self.ivars().permission_window.borrow().clone();
        let window = existing.unwrap_or_else(|| {
            let window = PermissionWindow::new(self.mtm());
            let weak = Weak::new(self);
            window.set_on_granted(move || {
                let Some(delegate) = weak.load() else { return };
                let tap = &delegate.ivars().tap;
                if !tap.is_running() {
                    tap.start();
                }
                delegate.refresh_panel();
            });
            self.ivars().permission_window.replace(Some(window.clone()));
            window
        });
        window.present();
    }

    // --- Menu ---

    /// A menu item that sends `action` to the delegate.
    fn item(&self, title: &str, action: Sel) -> Retained<NSMenuItem> {
        let item = menu_item(self.mtm(), title, Some(action), "");
        // SAFETY: the delegate implements every action it puts in its menus,
        // and outlives them.
        unsafe { item.setTarget(Some(self.target())) };
        item
    }

    /// Like `item`, with a tag and a tick when `on`.
    fn choice(&self, title: &str, action: Sel, tag: isize, on: bool) -> Retained<NSMenuItem> {
        let item = self.item(title, action);
        item.setTag(tag);
        tick(&item, on);
        item
    }

    fn fill_menu(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        let separator = || NSMenuItem::separatorItem(mtm);
        let korean = settings::korean();
        menu.removeAllItems();

        if let Some(version) = updater::available_version(mtm) {
            let title = format!("{}{version}…", tr("⬆︎ Cập nhật lên Dokey ", "⬆︎ Dokey 업데이트: "));
            menu.addItem(&self.item(&title, sel!(menuInstallUpdate:)));
        }
        menu.addItem(&self.item(tr("Mở bảng điều khiển…", "제어판 열기…"), sel!(menuControlPanel:)));
        menu.addItem(&separator());
        let mode_title = if korean {
            tr("Gõ tiếng Hàn", "한국어 입력")
        } else {
            tr("Gõ tiếng Việt", "베트남어 입력")
        };
        menu.addItem(&self.choice(mode_title, sel!(menuToggleMode:), 0, settings::vietnamese()));
        let hint = fill(tr("Chuyển ngôn ngữ / tiếng Anh: %@", "영문 전환: %@"), settings::hotkey().short_title());
        menu.addItem(&information(mtm, &hint));
        menu.addItem(&separator());

        // Typing language: Vietnamese or Korean (2-beolsik).
        let languages = NSMenu::new(mtm);
        for (title, code) in [("Tiếng Việt", "vi"), ("한국어 (두벌식)", "ko")] {
            let language = self.choice(title, sel!(menuSetLanguage:), 0, settings::language_code() == code);
            // SAFETY: a string is a valid represented object; the item keeps it.
            unsafe { language.setRepresentedObject(Some(&ns(code))) };
            languages.addItem(&language);
        }
        let language_title =
            format!("{}{}", tr("Ngôn ngữ gõ: ", "입력 언어: "), if korean { "한국어" } else { "Tiếng Việt" });
        menu.addItem(&submenu(mtm, &language_title, &languages));

        let method = settings::method();
        let methods = NSMenu::new(mtm);
        for (title, value) in [("Telex", METHOD_TELEX), ("VNI", METHOD_VNI)] {
            methods.addItem(&self.choice(title, sel!(menuSetMethod:), value, method == value));
        }
        let method_title = format!(
            "{}{}",
            tr("Kiểu gõ tiếng Việt: ", "베트남어 입력 방식: "),
            if method == METHOD_VNI { "VNI" } else { "Telex" }
        );
        let method_item = submenu(mtm, &method_title, &methods);
        method_item.setEnabled(!korean);
        menu.addItem(&method_item);

        let encoding = settings::encoding();
        let encodings = NSMenu::new(mtm);
        for (title, value) in [
            (tr("Unicode dựng sẵn", "유니코드 완성형"), ENCODING_UNICODE),
            (tr("Unicode tổ hợp", "유니코드 조합형"), ENCODING_COMBINING),
        ] {
            encodings.addItem(&self.choice(title, sel!(menuSetEncoding:), value, encoding == value));
        }
        menu.addItem(&submenu(mtm, tr("Bảng mã", "인코딩"), &encodings));

        menu.addItem(&self.choice(
            tr("Kiểm tra chính tả", "맞춤법 검사"),
            sel!(menuToggleSpelling:),
            0,
            settings::check_spelling(),
        ));
        menu.addItem(&self.choice(
            tr("Đặt dấu kiểu mới (hoà, khoẻ, thuý)", "새 성조 위치 (hoà, khoẻ, thuý)"),
            sel!(menuToggleTone:),
            0,
            settings::modern_tone_style(),
        ));
        menu.addItem(&separator());

        let current_hotkey = settings::hotkey();
        let hotkeys = NSMenu::new(mtm);
        for hotkey in SwitchHotkey::ALL {
            let on = hotkey == current_hotkey;
            hotkeys.addItem(&self.choice(hotkey.title(), sel!(menuSetHotkey:), hotkey.raw_value(), on));
        }
        menu.addItem(&submenu(mtm, tr("Phím chuyển Anh/Việt", "입력 전환 단축키"), &hotkeys));

        menu.addItem(&self.choice(
            tr("Nhớ chế độ Anh/Việt theo ứng dụng", "앱별 입력 모드 기억"),
            sel!(menuTogglePerApp:),
            0,
            settings::remember_mode_per_app(),
        ));
        let slow = self.choice(
            tr("Tương thích máy chậm", "느린 Mac 호환 모드"),
            sel!(menuToggleSlow:),
            0,
            settings::slow_machine_mode(),
        );
        slow.setToolTip(Some(&ns(tr(
            "Thêm khoảng nghỉ giữa các phím gửi đi trong Chrome, Edge và ứng dụng Electron.",
            "Chrome, Edge, Electron 앱에 보내는 키 사이에 짧은 간격을 둡니다.",
        ))));
        menu.addItem(&slow);
        let front = {
            let front = self.ivars().front_app.borrow();
            front.as_ref().map(|front| (front.bundle_id.clone(), front.name.clone(), front.kind))
        };
        if let Some((id, name, _)) = front.as_ref().filter(|(id, _, _)| !id.is_empty()) {
            let title = fill(tr("Tắt bộ gõ trong %@", "%@에서는 입력기 끄기"), name);
            menu.addItem(&self.choice(&title, sel!(menuToggleExcluded:), 0, self.is_excluded(Some(id))));
        }
        menu.addItem(&self.choice(
            tr("Khởi động cùng macOS", "로그인 시 자동 실행"),
            sel!(menuToggleLogin:),
            0,
            login_item::is_enabled(),
        ));
        menu.addItem(&separator());

        if let Some((_, name, kind)) = &front {
            menu.addItem(&information(mtm, &format!("{}{name} ({})", tr("Ứng dụng: ", "앱: "), kind.title())));
        }
        let permission_title = if !permission::is_trusted() || !self.ivars().tap.is_running() {
            tr("⚠️ Chưa có quyền Trợ năng: bấm để cấp quyền…", "⚠️ 손쉬운 사용 권한 없음: 클릭하여 허용…")
        } else {
            tr("Hướng dẫn cấp quyền Trợ năng…", "손쉬운 사용 권한 안내…")
        };
        menu.addItem(&self.item(permission_title, sel!(menuPermission:)));
        menu.addItem(&self.item(tr("Kiểm tra cập nhật…", "업데이트 확인…"), sel!(menuCheckUpdates:)));
        menu.addItem(&self.item(tr("Giới thiệu Dokey", "Dokey 정보"), sel!(menuAbout:)));
        menu.addItem(&separator());
        let quit = menu_item(mtm, tr("Thoát Dokey", "Dokey 종료"), Some(sel!(terminate:)), "q");
        let application = app(mtm);
        // SAFETY: NSApplication implements `terminate:` and outlives the menu.
        unsafe { quit.setTarget(Some(application.as_ref())) };
        menu.addItem(&quit);
    }
}

/// A menu item without a target: its action goes to the first responder
/// that implements it (the key window, then the application).
fn menu_item(mtm: MainThreadMarker, title: &str, action: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
    // SAFETY: the designated initialiser; every action passed here is a
    // standard one-argument action selector.
    unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &ns(title), action, &ns(key)) }
}

/// A greyed-out line of information.
fn information(mtm: MainThreadMarker, title: &str) -> Retained<NSMenuItem> {
    let item = menu_item(mtm, title, None, "");
    item.setEnabled(false);
    item
}

fn submenu(mtm: MainThreadMarker, title: &str, menu: &NSMenu) -> Retained<NSMenuItem> {
    let item = menu_item(mtm, title, None, "");
    item.setSubmenu(Some(menu));
    item
}

fn tick(item: &NSMenuItem, on: bool) {
    item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
}
