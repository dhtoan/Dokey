// Dokey for macOS - guide for granting Accessibility permission.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::cell::RefCell;
use std::rc::Rc;

use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSColor, NSFont, NSImage, NSImageScaling, NSImageView, NSTextField, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_application_services::{kAXTrustedCheckOptionPrompt, AXIsProcessTrusted, AXIsProcessTrustedWithOptions};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString};
use objc2_foundation::NSTimer;

use super::util::{
    activate, activate_app, add_subviews, app, new_window, ns, open_url, push_button, repeating_timer, system_font,
    Weight,
};
use crate::l10n::tr;

/// Whether macOS lets Dokey read and change key presses.
pub fn is_trusted() -> bool {
    // SAFETY: takes no arguments and only reads the process's own permission.
    unsafe { AXIsProcessTrusted() }
}

/// Shows the system prompt that adds Dokey to the Accessibility list.
pub fn prompt() {
    // SAFETY: a constant of ApplicationServices that never changes after the library is loaded.
    let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
    let options = CFDictionary::from_slices(&[key], &[CFBoolean::new(true)]);
    // SAFETY: the dictionary holds the one documented option, with the
    // boolean value it requires.
    let _ = unsafe { AXIsProcessTrustedWithOptions(Some(options.as_ref())) };
}

pub fn open_settings() {
    open_url("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility");
}

const STEPS_VI: &str = "macOS chỉ cho phép bộ gõ đọc và sửa phím khi được cấp quyền Trợ năng (Accessibility). \
Dokey không ghi lại, không lưu và không gửi phím gõ đi đâu.

1. Bấm “Mở Cài đặt Trợ năng” bên dưới.
2. Trong danh sách, bật công tắc cạnh Dokey. Nếu chưa có Dokey, bấm dấu + và chọn Dokey.app trong thư mục Applications.
3. Quay lại đây. Dokey tự nhận quyền, không cần khởi động lại.

Nếu bạn vừa cập nhật Dokey mà gõ không ra dấu: xoá Dokey khỏi danh sách (dấu −) rồi thêm lại. \
Mỗi bản dựng mới có chữ ký khác nên macOS coi là ứng dụng mới.";

const STEPS_KO: &str = "macOS에서는 손쉬운 사용(Accessibility) 권한이 있는 입력기만 키 입력을 읽고 고칠 수 있습니다. \
Dokey는 입력한 키를 기록하거나 저장하거나 외부로 보내지 않습니다.

1. 아래의 “손쉬운 사용 설정 열기”를 누르세요.
2. 목록에서 Dokey 옆의 스위치를 켜세요. Dokey가 없으면 + 버튼을 눌러 응용 프로그램 폴더의 Dokey.app을 추가하세요.
3. 이 창으로 돌아오세요. 다시 시작하지 않아도 Dokey가 권한을 바로 인식합니다.

업데이트 후 입력이 되지 않으면 목록에서 Dokey를 지운 뒤(− 버튼) 다시 추가하세요. \
새 빌드마다 서명이 달라 macOS가 새 앱으로 인식하기 때문입니다.";

pub struct PermissionIvars {
    window: Retained<NSWindow>,
    status_label: Retained<NSTextField>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    /// Called once permission is granted.
    on_granted: RefCell<Option<Rc<dyn Fn()>>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DokeyPermissionWindowController"]
    #[ivars = PermissionIvars]
    pub struct PermissionWindow;

    unsafe impl NSObjectProtocol for PermissionWindow {}

    impl PermissionWindow {
        #[unsafe(method(openSettings:))]
        fn open_settings(&self, _sender: Option<&AnyObject>) {
            prompt();
            open_settings();
        }

        #[unsafe(method(closeWindow:))]
        fn close_window(&self, _sender: Option<&AnyObject>) {
            self.stop_timer();
            self.ivars().window.close();
        }
    }
);

impl PermissionWindow {
    pub fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let window = new_window(mtm, 520.0, 400.0, NSWindowStyleMask::Titled | NSWindowStyleMask::Closable);
        window.setTitle(&ns(tr("Cấp quyền Trợ năng cho Dokey", "Dokey에 손쉬운 사용 권한 허용")));
        let status_label = NSTextField::labelWithString(&ns(""), mtm);
        let this = Self::alloc(mtm).set_ivars(PermissionIvars {
            window,
            status_label,
            timer: RefCell::new(None),
            on_granted: RefCell::new(None),
        });
        // SAFETY: `init` is the designated initialiser of NSObject.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.build_content(mtm);
        this
    }

    pub fn set_on_granted(&self, on_granted: impl Fn() + 'static) {
        self.ivars().on_granted.replace(Some(Rc::new(on_granted)));
    }

    fn build_content(&self, mtm: MainThreadMarker) {
        let Some(content) = self.ivars().window.contentView() else { return };
        let status_label = &self.ivars().status_label;

        let image = app(mtm)
            .applicationIconImage()
            .unwrap_or_else(|| NSImage::initWithSize(NSImage::alloc(), Default::default()));
        let icon = NSImageView::imageViewWithImage(&image, mtm);
        icon.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);

        let title = NSTextField::labelWithString(
            &ns(tr("Dokey cần quyền Trợ năng để gõ", "Dokey가 입력하려면 손쉬운 사용 권한이 필요합니다")),
            mtm,
        );
        title.setFont(Some(&NSFont::boldSystemFontOfSize(15.0)));

        let steps = NSTextField::wrappingLabelWithString(&ns(tr(STEPS_VI, STEPS_KO)), mtm);
        steps.setFont(Some(&NSFont::systemFontOfSize(13.0)));

        status_label.setFont(Some(&system_font(13.0, Weight::Semibold)));

        let open_button =
            push_button(mtm, tr("Mở Cài đặt Trợ năng", "손쉬운 사용 설정 열기"), self.as_ref(), sel!(openSettings:));
        open_button.setKeyEquivalent(&ns("\r"));
        let later_button = push_button(mtm, tr("Để sau", "나중에"), self.as_ref(), sel!(closeWindow:));

        let views: [&NSView; 6] = [&icon, &title, &steps, status_label, &open_button, &later_button];
        add_subviews(&content, &views);
        activate(&[
            icon.topAnchor().constraintEqualToAnchor_constant(&content.topAnchor(), 20.0),
            icon.leadingAnchor().constraintEqualToAnchor_constant(&content.leadingAnchor(), 20.0),
            icon.widthAnchor().constraintEqualToConstant(64.0),
            icon.heightAnchor().constraintEqualToConstant(64.0),
            title.topAnchor().constraintEqualToAnchor_constant(&content.topAnchor(), 28.0),
            title.leadingAnchor().constraintEqualToAnchor_constant(&icon.trailingAnchor(), 16.0),
            title.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            status_label.topAnchor().constraintEqualToAnchor_constant(&title.bottomAnchor(), 8.0),
            status_label.leadingAnchor().constraintEqualToAnchor(&title.leadingAnchor()),
            steps.topAnchor().constraintEqualToAnchor_constant(&icon.bottomAnchor(), 16.0),
            steps.leadingAnchor().constraintEqualToAnchor_constant(&content.leadingAnchor(), 20.0),
            steps.trailingAnchor().constraintEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            open_button.topAnchor().constraintGreaterThanOrEqualToAnchor_constant(&steps.bottomAnchor(), 16.0),
            open_button.trailingAnchor().constraintEqualToAnchor_constant(&content.trailingAnchor(), -20.0),
            open_button.bottomAnchor().constraintEqualToAnchor_constant(&content.bottomAnchor(), -20.0),
            later_button.centerYAnchor().constraintEqualToAnchor(&open_button.centerYAnchor()),
            later_button.trailingAnchor().constraintEqualToAnchor_constant(&open_button.leadingAnchor(), -8.0),
        ]);
    }

    pub fn present(&self) {
        let mtm = self.mtm();
        self.refresh();
        let window = &self.ivars().window;
        window.center();
        activate_app(mtm);
        window.makeKeyAndOrderFront(None);
        self.stop_timer();
        let weak = Weak::new(self);
        let timer = repeating_timer(1.0, move || {
            if let Some(this) = weak.load() {
                this.refresh();
            }
        });
        self.ivars().timer.replace(Some(timer));
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.ivars().timer.take() {
            timer.invalidate();
        }
    }

    fn refresh(&self) {
        let status_label = &self.ivars().status_label;
        if is_trusted() {
            status_label.setStringValue(&ns(tr(
                "✓ Đã có quyền. Bạn có thể bắt đầu gõ.",
                "✓ 권한이 허용되었습니다. 바로 입력할 수 있습니다.",
            )));
            status_label.setTextColor(Some(&NSColor::systemGreenColor()));
            self.stop_timer();
            // Cloned out first: the callback may open windows, which runs
            // code that can come back here.
            let on_granted = self.ivars().on_granted.borrow().clone();
            if let Some(on_granted) = on_granted {
                on_granted();
            }
        } else {
            status_label.setStringValue(&ns(tr("Chưa có quyền Trợ năng.", "아직 손쉬운 사용 권한이 없습니다.")));
            status_label.setTextColor(Some(&NSColor::systemOrangeColor()));
        }
    }
}
