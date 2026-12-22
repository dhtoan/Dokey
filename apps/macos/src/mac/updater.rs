// Dokey for macOS - finds a newer release on GitHub, tells the user, and
// installs it in place: download, verify, replace the app, relaunch.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::{c_int, c_void};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;

use block2::{DynBlock, RcBlock};
use objc2::rc::{autoreleasepool, Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    available, class, define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message,
};
use objc2_app_kit::{
    NSAlertFirstButtonReturn, NSAlertStyle, NSAlertThirdButtonReturn, NSButton, NSFont, NSProgressIndicator,
    NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{
    NSArray, NSBundle, NSData, NSError, NSFileManager, NSHTTPURLResponse, NSMutableDictionary, NSMutableURLRequest,
    NSOperationQueue, NSProcessInfo, NSString, NSTemporaryDirectory, NSTimer, NSUInteger, NSURLRequestCachePolicy,
    NSURLResponse, NSURLSession, NSURLSessionConfiguration, NSURLSessionDelegate, NSURLSessionDownloadDelegate,
    NSURLSessionDownloadTask, NSURLSessionTask, NSURLSessionTaskDelegate, NSURL, NSUUID,
};

use super::settings;
use super::util::{
    activate, activate_app, add_subviews, alert, app, bundle_version, new_window, ns, on_main, once_after, open_url,
    push_button, repeating_timer,
};
use crate::l10n::tr;
use crate::release::{self, Release, REPOSITORY};

/// `NSURLErrorCancelled`
const URL_ERROR_CANCELLED: isize = -999;

// UserNotifications, which only exists since macOS 10.14 and is therefore
// loaded at run time and used by name.
const UN_FRAMEWORK: &str = "/System/Library/Frameworks/UserNotifications.framework";
/// No options, for the calls that take a set of them.
const UN_NO_OPTIONS: NSUInteger = 0;
/// `UNNotificationActionOptions.foreground`
const UN_ACTION_FOREGROUND: NSUInteger = 1 << 2;
/// `UNAuthorizationOptions`: `.sound` and `.alert`.
const UN_AUTHORIZE_SOUND_AND_ALERT: NSUInteger = (1 << 1) | (1 << 2);
/// `UNNotificationPresentationOptions`: `.sound` and `.alert`.
const UN_PRESENT_SOUND_AND_ALERT: NSUInteger = (1 << 1) | (1 << 2);

thread_local! {
    static SHARED: OnceCell<Retained<Updater>> = const { OnceCell::new() };
}

/// The one updater of the app.
fn shared(mtm: MainThreadMarker) -> Retained<Updater> {
    SHARED.with(|shared| shared.get_or_init(|| Updater::new(mtm)).clone())
}

/// The version of a newer release than this copy, once a check found one.
pub fn available_version(mtm: MainThreadMarker) -> Option<String> {
    shared(mtm).ivars().available.borrow().as_ref().map(|release| release.version.clone())
}

/// Called once at launch: welcomes a freshly updated copy and starts the
/// background checks (soon after launch, then every few hours).
/// `on_available` runs on the main thread whenever a check finds a newer release.
pub fn start(mtm: MainThreadMarker, on_available: impl Fn() + 'static) {
    let updater = shared(mtm);
    updater.ivars().on_available.replace(Some(Rc::new(on_available)));
    updater.start();
}

/// `interactive`: from the menu or the panel, always answers. Otherwise at
/// most twice a day, and only a notification when there is a new version.
pub fn check(mtm: MainThreadMarker, interactive: bool) {
    shared(mtm).check(interactive);
}

/// Shows the update dialog for the release found by the last check.
pub fn show_available(mtm: MainThreadMarker) {
    shared(mtm).show_available();
}

/// The version of this copy.
pub fn current_version() -> String {
    bundle_version().unwrap_or_else(|| "0".to_string())
}

pub struct UpdaterIvars {
    checking: Cell<bool>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    /// A newer release than this copy, once a check found one.
    available: RefCell<Option<Release>>,
    on_available: RefCell<Option<Rc<dyn Fn()>>>,
    progress_window: RefCell<Option<Retained<ProgressWindow>>>,
    session: RefCell<Option<Retained<NSURLSession>>>,
    downloading: RefCell<Option<Release>>,
    /// Kept alive here: notification centres do not retain their delegate.
    notification_delegate: Retained<NotificationDelegate>,
    legacy_delegate: RefCell<Option<Retained<NSObject>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyUpdater"]
    #[ivars = UpdaterIvars]
    struct Updater;

    unsafe impl NSObjectProtocol for Updater {}
);

impl Updater {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(UpdaterIvars {
            checking: Cell::new(false),
            timer: RefCell::new(None),
            available: RefCell::new(None),
            on_available: RefCell::new(None),
            progress_window: RefCell::new(None),
            session: RefCell::new(None),
            downloading: RefCell::new(None),
            notification_delegate: NotificationDelegate::new(),
            legacy_delegate: RefCell::new(None),
        });
        // SAFETY: `init` is the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn start(&self) {
        let delegate = &self.ivars().notification_delegate;
        if let Some(center) = modern_notification_center() {
            let update = ns("update");
            // SAFETY: the selectors and argument types are those of
            // UNUserNotificationCenter, UNNotificationAction and
            // UNNotificationCategory; the delegate is kept alive by the updater.
            unsafe {
                let delegate: &AnyObject = delegate.as_ref();
                let _: () = msg_send![&*center, setDelegate: delegate];
                if let (Some(action_class), Some(category_class)) =
                    (AnyClass::get(c"UNNotificationAction"), AnyClass::get(c"UNNotificationCategory"))
                {
                    let open: Retained<AnyObject> = msg_send![
                        action_class,
                        actionWithIdentifier: &*update,
                        title: &*ns(tr("Cập nhật", "업데이트")),
                        options: UN_ACTION_FOREGROUND,
                    ];
                    let actions = NSArray::from_retained_slice(&[open]);
                    let intents = NSArray::<NSString>::new();
                    let category: Retained<AnyObject> = msg_send![
                        category_class,
                        categoryWithIdentifier: &*update,
                        actions: &*actions,
                        intentIdentifiers: &*intents,
                        options: UN_NO_OPTIONS,
                    ];
                    let categories: Retained<AnyObject> = msg_send![class!(NSSet), setWithObject: &*category];
                    let _: () = msg_send![&*center, setNotificationCategories: &*categories];
                }
            }
        } else {
            self.ivars().legacy_delegate.replace(Some(legacy::install_delegate()));
        }
        if let Some(from) = settings::updated_from() {
            settings::set_updated_from(None);
            let current = current_version();
            if from != current {
                notify(
                    format!("{}{current}", tr("Đã cập nhật Dokey ", "Dokey 업데이트 완료: ")),
                    tr(
                        "Nếu gõ không ra dấu, hãy cấp lại quyền Trợ năng.",
                        "입력이 되지 않으면 손쉬운 사용 권한을 다시 허용하세요.",
                    )
                    .to_string(),
                    false,
                );
            }
        }
        // `open -a Dokey --args --check-updates`
        let asked =
            NSProcessInfo::processInfo().arguments().iter().any(|argument| argument.to_string() == "--check-updates");
        let weak = Weak::new(self);
        once_after(if asked { 2.0 } else { 20.0 }, move || {
            if let Some(updater) = weak.load() {
                updater.check(asked);
            }
        });
        let weak = Weak::new(self);
        let timer = repeating_timer(3.0 * 3600.0, move || {
            if let Some(updater) = weak.load() {
                updater.check(false);
            }
        });
        self.ivars().timer.replace(Some(timer));
    }

    fn check(&self, interactive: bool) {
        if self.ivars().checking.get() {
            return;
        }
        if !interactive {
            if !settings::auto_check_updates() {
                return;
            }
            if settings::last_update_check().is_some_and(|last| seconds_since_1970() - last < 12.0 * 3600.0) {
                return;
            }
        }
        self.ivars().checking.set(true);
        fetch_latest(move |mtm, release| shared(mtm).checked(release, interactive));
    }

    /// The answer of GitHub arrived (`None`: it could not be reached or read).
    fn checked(&self, release: Option<Release>, interactive: bool) {
        self.ivars().checking.set(false);
        if release.is_some() {
            settings::set_last_update_check_now();
        }
        match release {
            Some(release) if release::is_newer(&release.version, &current_version()) => {
                self.ivars().available.replace(Some(release.clone()));
                let on_available = self.ivars().on_available.borrow().clone();
                if let Some(on_available) = on_available {
                    on_available();
                }
                if interactive {
                    self.offer(&release);
                } else if settings::skipped_version().as_deref() != Some(release.version.as_str()) {
                    notify(
                        format!("{}{}", tr("Đã có Dokey ", "새 버전: Dokey "), release.version),
                        tr(
                            "Bấm để xem có gì mới và cập nhật ngay trên máy.",
                            "클릭하면 새 기능을 보고 바로 업데이트할 수 있습니다.",
                        )
                        .to_string(),
                        true,
                    );
                }
            }
            release => {
                if interactive {
                    self.report_nothing(release.is_none());
                }
            }
        }
    }

    fn show_available(&self) {
        let available = self.ivars().available.borrow().clone();
        match available {
            Some(release) => self.offer(&release),
            None => self.check(true),
        }
    }

    // --- Telling the user ---

    fn offer(&self, release: &Release) {
        let mtm = self.mtm();
        let mut information = format!("{}{}.\n\n", tr("Bạn đang dùng bản ", "현재 버전: "), current_version());
        if !release.notes.is_empty() {
            information.push_str(&release.notes);
            information.push_str("\n\n");
        }
        // A link that is not a URL cannot be downloaded: offer the page instead.
        let downloadable = release.dmg.as_deref().is_some_and(|dmg| NSURL::URLWithString(&ns(dmg)).is_some());
        let can_install = downloadable && install_target().is_some();
        information.push_str(if can_install {
            tr(
                "Dokey sẽ tự tải bản mới, kiểm tra chữ ký, thay bản cũ rồi mở lại. Không cần tải hay cài đè bằng tay.",
                "Dokey가 새 버전을 내려받아 서명을 확인하고, 기존 앱을 바꾼 뒤 다시 엽니다. 직접 내려받거나 설치할 필요가 없습니다.",
            )
        } else {
            tr(
                "Dokey không ghi được vào thư mục của ứng dụng, nên hãy tải bản mới từ trang Releases.",
                "Dokey가 앱 폴더에 쓸 수 없으므로 Releases 페이지에서 새 버전을 내려받으세요.",
            )
        });
        let first = if can_install {
            tr("Cập nhật ngay", "지금 업데이트")
        } else {
            tr("Mở trang Releases", "Releases 페이지 열기")
        };
        let dialog = alert(
            mtm,
            &format!("{}{}", tr("Đã có Dokey ", "새 버전: Dokey "), release.version),
            &information,
            &[first, tr("Để sau", "나중에"), tr("Bỏ qua bản này", "이 버전 건너뛰기")],
        );
        activate_app(mtm);
        let answer = dialog.runModal();
        if answer == NSAlertFirstButtonReturn {
            if can_install {
                self.download(release);
            } else {
                open_url(&release.page);
            }
        } else if answer == NSAlertThirdButtonReturn {
            settings::set_skipped_version(Some(&release.version));
        }
    }

    fn report_nothing(&self, failed: bool) {
        let mtm = self.mtm();
        let dialog = if failed {
            alert(
                mtm,
                tr("Không kiểm tra được bản mới", "새 버전을 확인할 수 없습니다"),
                tr(
                    "Không kết nối được GitHub. Hãy kiểm tra mạng rồi thử lại.",
                    "GitHub에 연결할 수 없습니다. 네트워크를 확인한 뒤 다시 시도하세요.",
                ),
                &["OK"],
            )
        } else {
            alert(
                mtm,
                tr("Bạn đang dùng bản mới nhất", "최신 버전을 사용하고 있습니다"),
                &format!("Dokey {}.", current_version()),
                &["OK"],
            )
        };
        activate_app(mtm);
        dialog.runModal();
    }

    fn fail(&self, message: &str) {
        let mtm = self.mtm();
        if let Some(window) = self.ivars().progress_window.take() {
            window.close();
        }
        self.ivars().downloading.replace(None);
        let dialog = alert(
            mtm,
            tr("Chưa cập nhật được Dokey", "Dokey를 업데이트하지 못했습니다"),
            &format!("{message}\n\n{}", tr("Bản đang dùng vẫn giữ nguyên.", "현재 버전은 그대로 유지됩니다.")),
            &[tr("Mở trang Releases", "Releases 페이지 열기"), tr("Đóng", "닫기")],
        );
        dialog.setAlertStyle(NSAlertStyle::Warning);
        activate_app(mtm);
        if dialog.runModal() == NSAlertFirstButtonReturn {
            open_url(&format!("https://github.com/{REPOSITORY}/releases/latest"));
        }
    }

    // --- Installing ---

    fn download(&self, release: &Release) {
        let mtm = self.mtm();
        let Some(url) = release.dmg.as_deref().and_then(|dmg| NSURL::URLWithString(&ns(dmg))) else { return };
        if self.ivars().downloading.borrow().is_some() {
            return;
        }
        self.ivars().downloading.replace(Some(release.clone()));
        let window = ProgressWindow::new(mtm, &release.version);
        let weak = Weak::new(self);
        window.set_on_cancel(move || {
            let Some(updater) = weak.load() else { return };
            if let Some(session) = updater.ivars().session.take() {
                session.invalidateAndCancel();
            }
            updater.ivars().downloading.replace(None);
            updater.ivars().progress_window.replace(None);
        });
        window.present();
        self.ivars().progress_window.replace(Some(window));
        let delegate = DownloadDelegate::new();
        // SAFETY: the session keeps its delegate until it is invalidated, and
        // calls it on the main queue, where the delegate finds the updater.
        let session = unsafe {
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &NSURLSessionConfiguration::ephemeralSessionConfiguration(),
                Some(ProtocolObject::from_ref(&*delegate)),
                Some(&NSOperationQueue::mainQueue()),
            )
        };
        session.downloadTaskWithURL(&url).resume();
        self.ivars().session.replace(Some(session));
    }

    fn download_progress(&self, total_written: i64, total_expected: i64) {
        let announced = self.ivars().downloading.borrow().as_ref().map_or(0, |release| release.size);
        let total = u64::try_from(total_expected).ok().filter(|total| *total > 0).unwrap_or(announced);
        let window = self.ivars().progress_window.borrow().clone();
        if let Some(window) = window {
            window.show(u64::try_from(total_written).unwrap_or(0), total);
        }
    }

    fn download_completed(&self, session: &NSURLSession, error: Option<&NSError>) {
        session.finishTasksAndInvalidate();
        let is_current = self.ivars().session.borrow().as_deref().is_some_and(|current| std::ptr::eq(current, session));
        if is_current {
            self.ivars().session.replace(None);
        }
        let Some(error) = error else { return };
        if self.ivars().downloading.borrow().is_none() || error.code() == URL_ERROR_CANCELLED {
            return;
        }
        self.fail(&format!(
            "{}{}",
            tr("Không tải được bản mới: ", "새 버전을 내려받지 못했습니다: "),
            error.localizedDescription()
        ));
    }

    /// The disk image is at `location`, but only until this method returns.
    fn downloaded(&self, response: Option<&NSURLResponse>, location: &NSURL) {
        let Some(release) = self.ivars().downloading.borrow().clone() else { return };
        if let Some(http) = response.and_then(|response| response.downcast_ref::<NSHTTPURLResponse>()) {
            if http.statusCode() != 200 {
                return self.fail(&format!("{}{}.", tr("GitHub trả về lỗi ", "GitHub 오류 "), http.statusCode()));
            }
        }
        // The downloaded file is removed when this method returns: keep it.
        let temporary = NSTemporaryDirectory().to_string();
        let work = format!("{}/dokey-update-{}", temporary.trim_end_matches('/'), NSUUID::UUID().UUIDString());
        let dmg = format!("{work}/Dokey.dmg");
        let kept = location.path().is_some_and(|downloaded| {
            let downloaded = downloaded.to_string();
            std::fs::create_dir_all(&work).is_ok()
                // Renaming fails between volumes; copying works everywhere.
                && (std::fs::rename(&downloaded, &dmg).is_ok() || std::fs::copy(&downloaded, &dmg).is_ok())
        });
        if !kept {
            // Nothing useful can be done if the leftovers cannot be removed.
            let _ = std::fs::remove_dir_all(&work);
            return self.fail(tr("Không lưu được tệp tải về.", "내려받은 파일을 저장할 수 없습니다."));
        }
        let Some(target) = install_target() else {
            let _ = std::fs::remove_dir_all(&work);
            return self
                .fail(tr("Dokey không ghi được vào thư mục của ứng dụng.", "Dokey가 앱 폴더에 쓸 수 없습니다."));
        };
        let window = self.ivars().progress_window.borrow().clone();
        if let Some(window) = window {
            window.show_installing();
        }
        let bundle_id = NSBundle::mainBundle().bundleIdentifier().map(|id| id.to_string());
        let job_work = work.clone();
        let job = move || {
            let staged = stage(&dmg, &release, &job_work, bundle_id.as_deref());
            if staged.is_err() {
                // Nothing useful can be done if the leftovers cannot be removed.
                let _ = std::fs::remove_dir_all(&job_work);
            }
            on_main(move |mtm| match staged {
                Ok(staged) => shared(mtm).swap_and_relaunch(&staged, &target, &job_work),
                Err(message) => shared(mtm).fail(&message),
            });
        };
        if std::thread::Builder::new().name("Dokey update".to_string()).spawn(job).is_err() {
            let _ = std::fs::remove_dir_all(&work);
            self.fail(tr("Không chạy được bước thay ứng dụng.", "앱을 교체하는 단계를 실행할 수 없습니다."));
        }
    }

    /// Hands over to a small script that waits for this copy to quit, swaps
    /// the app (restoring the old one if anything fails) and opens the new one.
    fn swap_and_relaunch(&self, staged: &str, target: &str, work: &str) {
        let pid = std::process::id().to_string();
        let started = Command::new("/bin/bash")
            .args(["-c", release::SWAP_SCRIPT, "dokey-update", &pid, staged, target, work])
            .spawn();
        if started.is_err() {
            let _ = std::fs::remove_dir_all(work);
            return self.fail(tr("Không chạy được bước thay ứng dụng.", "앱을 교체하는 단계를 실행할 수 없습니다."));
        }
        settings::set_updated_from(Some(&current_version()));
        app(self.mtm()).terminate(None);
    }
}

fn seconds_since_1970() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |elapsed| elapsed.as_secs_f64())
}

// --- Finding the latest release ---

/// Asks GitHub for the latest release; `done` runs on the main thread.
fn fetch_latest(done: impl FnOnce(MainThreadMarker, Option<Release>) + Send + 'static) {
    let address = format!("https://api.github.com/repos/{REPOSITORY}/releases/latest");
    let Some(url) = NSURL::URLWithString(&ns(&address)) else {
        return on_main(move |mtm| done(mtm, None));
    };
    let request = NSMutableURLRequest::requestWithURL_cachePolicy_timeoutInterval(
        &url,
        NSURLRequestCachePolicy::ReloadIgnoringLocalCacheData,
        20.0,
    );
    request.setValue_forHTTPHeaderField(Some(&ns("application/vnd.github+json")), &ns("Accept"));
    let agent = format!("Dokey/{} (macOS)", current_version());
    request.setValue_forHTTPHeaderField(Some(&ns(&agent)), &ns("User-Agent"));
    // The block is `Fn`, but the session calls it once: `done` is taken out.
    let done = std::sync::Mutex::new(Some(done));
    let handler = RcBlock::new(move |data: *mut NSData, _response: *mut NSURLResponse, _error: *mut NSError| {
        // SAFETY: the session passes a valid NSData or nil, alive for the call.
        let release = unsafe { data.as_ref() }.and_then(|data| release::parse_release(&data.to_vec()));
        let done = done.lock().ok().and_then(|mut done| done.take());
        if let Some(done) = done {
            on_main(move |mtm| done(mtm, release));
        }
    });
    // SAFETY: the handler runs on a background queue of the session; it only
    // touches the data it is given and values that are `Send`.
    let task = unsafe { NSURLSession::sharedSession().dataTaskWithRequest_completionHandler(&request, &handler) };
    task.resume();
}

// --- Notifications ---

/// `UNUserNotificationCenter.current()`, on the systems that have it.
fn modern_notification_center() -> Option<Retained<AnyObject>> {
    if !available!(macos = 10.14) {
        return None;
    }
    // The centre belongs to an app bundle: without one (a bare executable)
    // asking for it raises an exception.
    NSBundle::mainBundle().bundleIdentifier()?;
    if AnyClass::get(c"UNUserNotificationCenter").is_none() {
        let framework = NSBundle::bundleWithPath(&ns(UN_FRAMEWORK))?;
        // SAFETY: loads a system framework, whose initialisers are trusted.
        if !unsafe { framework.load() } {
            return None;
        }
    }
    let class = AnyClass::get(c"UNUserNotificationCenter")?;
    // SAFETY: `+currentNotificationCenter` takes no arguments and returns an
    // object that is never nil for a bundled app.
    Some(unsafe { msg_send![class, currentNotificationCenter] })
}

/// Shows a notification; with `action` it offers the update when clicked.
fn notify(title: String, body: String, action: bool) {
    let Some(center) = modern_notification_center() else {
        return legacy::notify(&title, &body, action);
    };
    let handler_center = center.clone();
    let handler = RcBlock::new(move |granted: Bool, _error: *mut NSError| {
        if !granted.as_bool() {
            // No notifications allowed: fall back to the dialog for a new version.
            if action {
                on_main(show_available);
            }
            return;
        }
        let (Some(content_class), Some(request_class)) =
            (AnyClass::get(c"UNMutableNotificationContent"), AnyClass::get(c"UNNotificationRequest"))
        else {
            if action {
                on_main(show_available);
            }
            return;
        };
        // SAFETY: the selectors and argument types are those of
        // UNMutableNotificationContent, UNNotificationRequest and
        // UNUserNotificationCenter, all of which may be used on any thread.
        unsafe {
            let content: Retained<AnyObject> = msg_send![content_class, new];
            let _: () = msg_send![&*content, setTitle: &*ns(&title)];
            let _: () = msg_send![&*content, setBody: &*ns(&body)];
            if action {
                let _: () = msg_send![&*content, setCategoryIdentifier: &*ns("update")];
            }
            let identifier = ns(if action { "update" } else { "updated" });
            let no_trigger: Option<&AnyObject> = None;
            let request: Retained<AnyObject> = msg_send![
                request_class,
                requestWithIdentifier: &*identifier,
                content: &*content,
                trigger: no_trigger,
            ];
            let no_handler: Option<&DynBlock<dyn Fn(*mut NSError)>> = None;
            let _: () =
                msg_send![&*handler_center, addNotificationRequest: &*request, withCompletionHandler: no_handler];
        }
    });
    // SAFETY: the selector takes the options and a block with these two
    // arguments; the block only uses values that may cross threads.
    let _: () = unsafe {
        msg_send![
            &*center,
            requestAuthorizationWithOptions: UN_AUTHORIZE_SOUND_AND_ALERT,
            completionHandler: &*handler,
        ]
    };
}

/// NSUserNotification, the only notifications there are before macOS 10.14.
#[allow(deprecated)]
mod legacy {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, AnyThread};
    use objc2_foundation::{
        NSDictionary, NSNumber, NSUserNotification, NSUserNotificationCenter, NSUserNotificationCenterDelegate,
    };

    use super::show_available;
    use crate::l10n::tr;
    use crate::mac::util::{ns, on_main};

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
        #[unsafe(super(NSObject))]
        #[name = "DokeyLegacyNotificationDelegate"]
        struct Delegate;

        unsafe impl NSObjectProtocol for Delegate {}

        unsafe impl NSUserNotificationCenterDelegate for Delegate {
            #[unsafe(method(userNotificationCenter:didActivateNotification:))]
            fn did_activate(&self, _center: &NSUserNotificationCenter, notification: &NSUserNotification) {
                let update = notification
                    .userInfo()
                    .and_then(|info| info.objectForKey(&ns("update")))
                    .and_then(|value| value.downcast_ref::<NSNumber>().map(NSNumber::boolValue));
                if update == Some(true) {
                    on_main(show_available);
                }
            }

            #[unsafe(method(userNotificationCenter:shouldPresentNotification:))]
            fn should_present(&self, _center: &NSUserNotificationCenter, _notification: &NSUserNotification) -> bool {
                true
            }
        }
    );

    /// Makes clicks on Dokey's notifications reach the updater. The centre
    /// does not keep its delegate: the caller must.
    pub fn install_delegate() -> Retained<NSObject> {
        let delegate = Delegate::alloc().set_ivars(());
        // SAFETY: `init` is the designated initialiser of NSObject.
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        // SAFETY: the delegate is kept alive by the updater, which lives as
        // long as the app.
        unsafe {
            NSUserNotificationCenter::defaultUserNotificationCenter()
                .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        }
        Retained::into_super(delegate)
    }

    pub fn notify(title: &str, body: &str, action: bool) {
        let note = NSUserNotification::new();
        note.setTitle(Some(&ns(title)));
        note.setInformativeText(Some(&ns(body)));
        note.setHasActionButton(action);
        note.setActionButtonTitle(&ns(tr("Cập nhật", "업데이트")));
        let key = ns("update");
        let value: Retained<AnyObject> = NSNumber::new_bool(action).into();
        let info = NSDictionary::from_retained_objects(&[&*key], &[value]);
        // SAFETY: the dictionary holds a property-list value (a number) under
        // a string key, as user info must.
        unsafe { note.setUserInfo(Some(&info)) };
        NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&note);
    }
}

define_class!(
    /// The delegate of the download session. A session's delegate must be
    /// usable from any thread, which the updater is not; this one holds no
    /// state and passes each event on to the updater. The session is created
    /// with the main queue as its delegate queue, so the events arrive on the
    /// main thread (anywhere else they would be dropped).
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "DokeyDownloadDelegate"]
    struct DownloadDelegate;

    unsafe impl NSObjectProtocol for DownloadDelegate {}

    unsafe impl NSURLSessionDelegate for DownloadDelegate {}

    unsafe impl NSURLSessionTaskDelegate for DownloadDelegate {
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(&self, session: &NSURLSession, _task: &NSURLSessionTask, error: Option<&NSError>) {
            if let Some(mtm) = MainThreadMarker::new() {
                shared(mtm).download_completed(session, error);
            }
        }
    }

    unsafe impl NSURLSessionDownloadDelegate for DownloadDelegate {
        #[unsafe(method(URLSession:downloadTask:didWriteData:totalBytesWritten:totalBytesExpectedToWrite:))]
        fn did_write(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionDownloadTask,
            _bytes_written: i64,
            total_written: i64,
            total_expected: i64,
        ) {
            if let Some(mtm) = MainThreadMarker::new() {
                shared(mtm).download_progress(total_written, total_expected);
            }
        }

        #[unsafe(method(URLSession:downloadTask:didFinishDownloadingToURL:))]
        fn did_finish(&self, _session: &NSURLSession, task: &NSURLSessionDownloadTask, location: &NSURL) {
            if let Some(mtm) = MainThreadMarker::new() {
                shared(mtm).downloaded(task.response().as_deref(), location);
            }
        }
    }
);

impl DownloadDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: `init` is the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    /// Receives clicks on notifications. Notification centres call their
    /// delegate on threads of their choosing, so this object holds no state
    /// and hands everything over to the main thread.
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[name = "DokeyNotificationDelegate"]
    struct NotificationDelegate;

    unsafe impl NSObjectProtocol for NotificationDelegate {}

    // UNUserNotificationCenterDelegate (the protocol is not declared: the
    // framework is only loaded at run time and asks by selector).
    impl NotificationDelegate {
        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn did_receive(&self, _center: &AnyObject, response: &AnyObject, completion: &DynBlock<dyn Fn()>) {
            // SAFETY: the chain response → notification → request → content →
            // categoryIdentifier is all non-nil objects, ending in an NSString.
            let category: Retained<NSString> = unsafe {
                let notification: Retained<AnyObject> = msg_send![response, notification];
                let request: Retained<AnyObject> = msg_send![&*notification, request];
                let content: Retained<AnyObject> = msg_send![&*request, content];
                msg_send![&*content, categoryIdentifier]
            };
            if category.to_string() == "update" {
                on_main(show_available);
            }
            completion.call(());
        }

        /// Dokey is a menu bar app and counts as "in front" more often than not: show banners anyway.
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn will_present(&self, _center: &AnyObject, _notification: &AnyObject, completion: &DynBlock<dyn Fn(NSUInteger)>) {
            completion.call((UN_PRESENT_SOUND_AND_ALERT,));
        }
    }
);

impl NotificationDelegate {
    fn new() -> Retained<Self> {
        let this = Self::alloc().set_ivars(());
        // SAFETY: `init` is the designated initialiser of NSObject.
        unsafe { msg_send![super(this), init] }
    }
}

// --- Checking and unpacking the download ---

/// The app bundle to replace, when its folder is writable and it is not
/// running from a disk image or a translocated copy.
fn install_target() -> Option<String> {
    let path = NSBundle::mainBundle().bundlePath().to_string();
    if !release::is_replaceable_bundle_path(&path) {
        return None;
    }
    let parent = Path::new(&path).parent()?.to_str()?.to_string();
    let files = NSFileManager::defaultManager();
    (files.isWritableFileAtPath(&ns(&parent)) && files.isWritableFileAtPath(&ns(&path))).then_some(path)
}

/// Mounts the downloaded disk image, checks the app inside and copies it
/// next to the download. Runs off the main thread. Returns the copy's path,
/// or what to tell the user.
fn stage(dmg: &str, release: &Release, work: &str, bundle_id: Option<&str>) -> Result<String, String> {
    if let Some(expected) = &release.sha256 {
        if sha256_of(dmg).as_deref() != Some(expected.as_str()) {
            return Err(tr(
                "Tệp tải về không khớp mã SHA-256 của bản phát hành.",
                "내려받은 파일의 SHA-256이 릴리스와 다릅니다.",
            )
            .to_string());
        }
    }
    if release.size > 0 && std::fs::metadata(dmg).is_ok_and(|file| file.len() != release.size) {
        return Err(tr("Tệp tải về không đủ dung lượng.", "내려받은 파일 크기가 맞지 않습니다.").to_string());
    }
    let mount = format!("{work}/mnt");
    std::fs::create_dir_all(&mount).map_err(|error| error.to_string())?;
    if !run("/usr/bin/hdiutil", &["attach", dmg, "-nobrowse", "-readonly", "-noautoopen", "-mountpoint", &mount]) {
        return Err(tr("Không mở được tệp .dmg.", ".dmg 파일을 열 수 없습니다.").to_string());
    }
    let staged = copy_checked_app(&mount, release, work, bundle_id);
    let _ = run("/usr/bin/hdiutil", &["detach", &mount, "-quiet", "-force"]);
    staged
}

/// The part of `stage` that runs while the disk image is mounted.
fn copy_checked_app(mount: &str, release: &Release, work: &str, bundle_id: Option<&str>) -> Result<String, String> {
    let mounted = format!("{mount}/Dokey.app");
    let (identifier, version) = bundle_identity(&format!("{mounted}/Contents/Info.plist"));
    if identifier.as_deref() != bundle_id || version.as_deref() != Some(release.version.as_str()) {
        return Err(format!(
            "{}{}.",
            tr("Trong tệp .dmg không có đúng bản Dokey ", ".dmg 안에 올바른 Dokey가 없습니다: "),
            release.version
        ));
    }
    let staged = format!("{work}/Dokey.app");
    if !run("/usr/bin/ditto", &[&mounted, &staged])
        || !run("/usr/bin/codesign", &["--verify", "--deep", "--strict", &staged])
    {
        return Err(tr("Chữ ký của bản mới không hợp lệ.", "새 버전의 서명이 올바르지 않습니다.").to_string());
    }
    let _ = run("/usr/bin/xattr", &["-dr", "com.apple.quarantine", &staged]);
    Ok(staged)
}

/// CFBundleIdentifier and CFBundleShortVersionString of an Info.plist.
fn bundle_identity(info_plist: &str) -> (Option<String>, Option<String>) {
    // This runs on a thread without an autorelease pool of its own.
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&ns(info_plist));
        // SAFETY: a property list's top-level dictionary has string keys, and
        // the values are only used after their type is checked.
        let info = unsafe { NSMutableDictionary::<NSString, AnyObject>::dictionaryWithContentsOfURL(&url) };
        let text = |key: &str| {
            let value = info.as_ref()?.objectForKey(&ns(key))?;
            Some(value.downcast_ref::<NSString>()?.to_string())
        };
        (text("CFBundleIdentifier"), text("CFBundleShortVersionString"))
    })
}

fn run(tool: &str, arguments: &[&str]) -> bool {
    Command::new(tool)
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// `CC_SHA256_CTX` of CommonCrypto.
#[repr(C)]
struct Sha256Context {
    count: [u32; 2],
    hash: [u32; 8],
    wbuf: [u32; 16],
}

extern "C" {
    fn CC_SHA256_Init(context: *mut Sha256Context) -> c_int;
    fn CC_SHA256_Update(context: *mut Sha256Context, data: *const c_void, length: u32) -> c_int;
    fn CC_SHA256_Final(digest: *mut u8, context: *mut Sha256Context) -> c_int;
}

/// The SHA-256 of a file, in lower-case hex; `None` when it cannot be read.
pub fn sha256_of(path: &str) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let mut context = Sha256Context { count: [0; 2], hash: [0; 8], wbuf: [0; 16] };
    // SAFETY: `context` is a valid CC_SHA256_CTX for the three calls, each
    // chunk pointer is valid for the length passed with it (at most 1 MiB,
    // which fits in 32 bits), and the digest buffer has the 32 bytes that
    // CC_SHA256_Final writes.
    unsafe {
        CC_SHA256_Init(&mut context);
        let mut chunk = vec![0u8; 1 << 20];
        loop {
            let length = match file.read(&mut chunk) {
                Ok(length) => length,
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return None,
            };
            if length == 0 {
                break;
            }
            CC_SHA256_Update(&mut context, chunk.as_ptr().cast(), u32::try_from(length).ok()?);
        }
        let mut digest = [0u8; 32];
        CC_SHA256_Final(digest.as_mut_ptr(), &mut context);
        Some(release::hex(&digest))
    }
}

// --- Download progress ---

struct ProgressIvars {
    window: Retained<NSWindow>,
    status: Retained<NSTextField>,
    bar: Retained<NSProgressIndicator>,
    cancel: RefCell<Option<Retained<NSButton>>>,
    on_cancel: RefCell<Option<Rc<dyn Fn()>>>,
}

define_class!(
    /// A small window with a progress bar while the update downloads and installs.
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyUpdateProgressWindow"]
    #[ivars = ProgressIvars]
    struct ProgressWindow;

    unsafe impl NSObjectProtocol for ProgressWindow {}

    impl ProgressWindow {
        #[unsafe(method(cancelPressed:))]
        fn cancel_pressed(&self, _sender: Option<&AnyObject>) {
            // Cancelling makes the updater let go of this window: stay alive
            // until the method is done.
            let this = self.retain();
            let on_cancel = self.ivars().on_cancel.borrow().clone();
            if let Some(on_cancel) = on_cancel {
                on_cancel();
            }
            this.close();
        }
    }
);

impl ProgressWindow {
    fn new(mtm: MainThreadMarker, version: &str) -> Retained<Self> {
        let window = new_window(mtm, 420.0, 120.0, NSWindowStyleMask::Titled);
        window.setTitle(&ns(&format!("{}{version}", tr("Cập nhật Dokey ", "Dokey 업데이트: "))));
        let status = NSTextField::labelWithString(
            &ns(&format!("{}{version}…", tr("Đang tải Dokey ", "Dokey 내려받는 중: "))),
            mtm,
        );
        status.setFont(Some(&NSFont::systemFontOfSize(13.0)));
        let bar = NSProgressIndicator::new(mtm);
        bar.setIndeterminate(false);
        bar.setMinValue(0.0);
        bar.setMaxValue(1.0);
        let this = Self::alloc(mtm).set_ivars(ProgressIvars {
            window,
            status,
            bar,
            cancel: RefCell::new(None),
            on_cancel: RefCell::new(None),
        });
        // SAFETY: `init` is the designated initialiser of NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.build(mtm);
        this
    }

    fn build(&self, mtm: MainThreadMarker) {
        let ivars = self.ivars();
        let cancel = push_button(mtm, tr("Huỷ", "취소"), self.as_ref(), sel!(cancelPressed:));
        let Some(content) = ivars.window.contentView() else { return };
        let views: [&NSView; 3] = [&ivars.status, &ivars.bar, &cancel];
        add_subviews(&content, &views);
        activate(&[
            ivars.status.topAnchor().constraintEqualToAnchor_constant(&content.topAnchor(), 20.0),
            ivars.status.leadingAnchor().constraintEqualToAnchor_constant(&content.leadingAnchor(), 20.0),
            ivars.status.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            ivars.bar.topAnchor().constraintEqualToAnchor_constant(&ivars.status.bottomAnchor(), 12.0),
            ivars.bar.leadingAnchor().constraintEqualToAnchor_constant(&content.leadingAnchor(), 20.0),
            ivars.bar.trailingAnchor().constraintEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            cancel.trailingAnchor().constraintEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            cancel.bottomAnchor().constraintEqualToAnchor_constant(&content.bottomAnchor(), -16.0),
        ]);
        ivars.cancel.replace(Some(cancel));
    }

    fn set_on_cancel(&self, on_cancel: impl Fn() + 'static) {
        self.ivars().on_cancel.replace(Some(Rc::new(on_cancel)));
    }

    fn present(&self) {
        self.ivars().window.center();
        activate_app(self.mtm());
        self.ivars().window.makeKeyAndOrderFront(None);
    }

    fn close(&self) {
        self.ivars().window.close();
    }

    fn animate(&self) {
        let bar = &self.ivars().bar;
        bar.setIndeterminate(true);
        // SAFETY: the sender is not used by the progress indicator.
        unsafe { bar.startAnimation(None) };
    }

    fn show(&self, received: u64, total: u64) {
        if total == 0 {
            return self.animate();
        }
        self.ivars().bar.setDoubleValue(received as f64 / total as f64);
        let text = format!(
            "{}{} / {}",
            tr("Đang tải: ", "내려받는 중: "),
            release::megabytes(received),
            release::megabytes(total)
        );
        self.ivars().status.setStringValue(&ns(&text));
    }

    fn show_installing(&self) {
        self.ivars().status.setStringValue(&ns(tr(
            "Đang kiểm tra chữ ký và cài đặt… Dokey sẽ tự mở lại.",
            "서명을 확인하고 설치하는 중… Dokey가 곧 다시 열립니다.",
        )));
        self.animate();
        if let Some(cancel) = self.ivars().cancel.borrow().as_ref() {
            cancel.setEnabled(false);
        }
    }
}
