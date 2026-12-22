// Dokey for macOS - small helpers shared by the windows and controls.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ptr::NonNull;

use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{available, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAlert, NSAppearance, NSAppearanceCustomization, NSApplication, NSBackingStoreType, NSBezelStyle, NSButton,
    NSColor, NSControl, NSFont, NSFontAttributeName, NSFontWeight, NSFontWeightBold, NSFontWeightHeavy,
    NSFontWeightMedium, NSFontWeightRegular, NSFontWeightSemibold, NSForegroundColorAttributeName, NSLayoutConstraint,
    NSView, NSWindow, NSWindowStyleMask, NSWorkspace,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSBundle, NSDictionary, NSPoint, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSize, NSString, NSTimer, NSURL,
};

pub fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

/// Fills in the one `%@` (or `%d`) of a translated sentence.
pub fn fill(template: &str, value: &str) -> String {
    template.replace("%@", value).replace("%d", value)
}

pub fn rgb(red: f64, green: f64, blue: f64) -> Retained<NSColor> {
    NSColor::colorWithRed_green_blue_alpha(red, green, blue, 1.0)
}

pub fn white(white: f64, alpha: f64) -> Retained<NSColor> {
    NSColor::colorWithWhite_alpha(white, alpha)
}

/// `NSFont.Weight`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
    Heavy,
}

impl Weight {
    fn value(self) -> NSFontWeight {
        // SAFETY: constants of AppKit that never change after the library is loaded.
        unsafe {
            match self {
                Weight::Regular => NSFontWeightRegular,
                Weight::Medium => NSFontWeightMedium,
                Weight::Semibold => NSFontWeightSemibold,
                Weight::Bold => NSFontWeightBold,
                Weight::Heavy => NSFontWeightHeavy,
            }
        }
    }
}

pub fn system_font(size: f64, weight: Weight) -> Retained<NSFont> {
    NSFont::systemFontOfSize_weight(size, weight.value())
}

/// A string with a font and a text colour, ready to be measured and drawn.
pub fn styled(text: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    // SAFETY: constants of AppKit that never change after the library is loaded.
    let keys: [&NSAttributedStringKey; 2] = unsafe { [NSFontAttributeName, NSForegroundColorAttributeName] };
    let values: [&AnyObject; 2] = [font, color];
    let attributes = NSDictionary::from_slices(&keys, &values);
    // SAFETY: the font attribute holds an NSFont and the colour attribute an
    // NSColor, the types these two keys require.
    unsafe { NSAttributedString::new_with_attributes(&ns(text), &attributes) }
}

pub fn point(x: f64, y: f64) -> NSPoint {
    NSPoint::new(x, y)
}

pub fn size(width: f64, height: f64) -> NSSize {
    NSSize::new(width, height)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(width, height))
}

/// The edges and middle of a rectangle, named as in Swift.
pub trait RectExt: Copy {
    fn min_x(self) -> f64;
    fn min_y(self) -> f64;
    fn mid_x(self) -> f64;
    fn mid_y(self) -> f64;
    fn max_x(self) -> f64;
    fn max_y(self) -> f64;
    fn width(self) -> f64;
    fn height(self) -> f64;
    /// Shrinks the rectangle by `dx` on the left and right and `dy` at the
    /// top and bottom (negative values grow it).
    fn inset(self, dx: f64, dy: f64) -> Self;
    fn contains(self, point: NSPoint) -> bool;
}

impl RectExt for NSRect {
    fn min_x(self) -> f64 {
        self.origin.x
    }

    fn min_y(self) -> f64 {
        self.origin.y
    }

    fn mid_x(self) -> f64 {
        self.origin.x + self.size.width / 2.0
    }

    fn mid_y(self) -> f64 {
        self.origin.y + self.size.height / 2.0
    }

    fn max_x(self) -> f64 {
        self.origin.x + self.size.width
    }

    fn max_y(self) -> f64 {
        self.origin.y + self.size.height
    }

    fn width(self) -> f64 {
        self.size.width
    }

    fn height(self) -> f64 {
        self.size.height
    }

    fn inset(self, dx: f64, dy: f64) -> NSRect {
        rect(self.origin.x + dx, self.origin.y + dy, self.size.width - 2.0 * dx, self.size.height - 2.0 * dy)
    }

    fn contains(self, point: NSPoint) -> bool {
        point.x >= self.min_x() && point.x < self.max_x() && point.y >= self.min_y() && point.y < self.max_y()
    }
}

pub fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(constraints));
}

/// Adds `views` to `parent`, laid out by constraints only.
pub fn add_subviews(parent: &NSView, views: &[&NSView]) {
    for view in views {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        parent.addSubview(view);
    }
}

/// The version in the app's Info.plist ("0.6.0"); none when the program runs
/// outside its bundle.
pub fn bundle_version() -> Option<String> {
    let value = NSBundle::mainBundle().objectForInfoDictionaryKey(&ns("CFBundleShortVersionString"))?;
    Some(value.downcast_ref::<NSString>()?.to_string())
}

pub fn app(mtm: MainThreadMarker) -> Retained<NSApplication> {
    NSApplication::sharedApplication(mtm)
}

/// Brings Dokey to the front, ahead of the app the user was in.
pub fn activate_app(mtm: MainThreadMarker) {
    #[allow(deprecated)] // the replacement only exists since macOS 14
    app(mtm).activateIgnoringOtherApps(true);
}

pub fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&ns(url)) {
        NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

/// A window that is kept when the user closes it: its owner shows it again later.
pub fn new_window(mtm: MainThreadMarker, width: f64, height: f64, style: NSWindowStyleMask) -> Retained<NSWindow> {
    // SAFETY: the standard designated initialiser, with a valid rectangle.
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect(0.0, 0.0, width, height),
            style,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    // SAFETY: Dokey's windows are owned by Rust values that keep a reference;
    // AppKit releasing them on close as well would free them twice.
    unsafe { window.setReleasedWhenClosed(false) };
    window
}

/// Dokey's own windows are always dark, whatever the system appearance.
pub fn make_dark(window: &NSWindow) {
    // The names are spelled out: the constant for dark Aqua is not in the
    // AppKit of macOS 10.13, and a program that refers to a symbol the
    // system lacks does not start there.
    let name = if available!(macos = 10.14) { "NSAppearanceNameDarkAqua" } else { "NSAppearanceNameVibrantDark" };
    window.setAppearance(NSAppearance::appearanceNamed(&ns(name)).as_deref());
}

/// A timer on the main run loop that calls `tick` every `seconds`.
pub fn repeating_timer(seconds: f64, tick: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| tick());
    // SAFETY: the block takes the one argument the method passes it. It is
    // not Send, which is sound because the timer is scheduled on the main
    // thread's run loop and therefore fires on the main thread.
    unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, true, &block) }
}

/// A standard push button that sends `action` to `target`.
///
/// The button does not keep `target` alive: the owner of the window does.
pub fn push_button(mtm: MainThreadMarker, title: &str, target: &AnyObject, action: Sel) -> Retained<NSButton> {
    // SAFETY: every caller passes a selector that `target` implements with
    // the one-argument action signature.
    let button = unsafe { NSButton::buttonWithTitle_target_action(&ns(title), Some(target), Some(action), mtm) };
    button.setBezelStyle(NSBezelStyle::Push);
    button
}

/// Makes `control` send `action` to `target` when the user clicks it.
///
/// The control does not keep `target` alive: the owner of the window does.
pub fn connect(control: &NSControl, target: &AnyObject, action: Sel) {
    // SAFETY: every caller passes a selector that `target` implements with
    // the one-argument action signature.
    unsafe {
        control.setTarget(Some(target));
        control.setAction(Some(action));
    }
}

/// Calls `work` once on the main thread, `seconds` from now.
pub fn once_after(seconds: f64, work: impl Fn() + 'static) {
    let block = RcBlock::new(move |_timer: NonNull<NSTimer>| work());
    // SAFETY: as for `repeating_timer`. The run loop keeps the timer until it fires.
    let timer = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(seconds, false, &block) };
    // Also while a menu or a modal dialog is open.
    // SAFETY: a valid timer, and a constant of Foundation that never changes.
    unsafe { NSRunLoop::currentRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
}

/// Runs `work` on the main thread, soon. For results that arrive on other threads.
pub fn on_main(work: impl FnOnce(MainThreadMarker) + Send + 'static) {
    DispatchQueue::main().exec_async(move || {
        // Always present here: the main queue runs on the main thread.
        if let Some(mtm) = MainThreadMarker::new() {
            work(mtm);
        }
    });
}

/// A dialog with a title, an explanation and buttons (the first is the default).
pub fn alert(mtm: MainThreadMarker, message: &str, information: &str, buttons: &[&str]) -> Retained<NSAlert> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&ns(message));
    alert.setInformativeText(&ns(information));
    for button in buttons {
        alert.addButtonWithTitle(&ns(button));
    }
    alert
}
