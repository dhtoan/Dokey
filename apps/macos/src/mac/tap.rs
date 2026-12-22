// Dokey for macOS - the session event tap that turns key presses into Vietnamese.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::{self, NonNull};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2::rc::autoreleasepool;
use objc2_app_kit::NSRunningApplication;
use objc2_application_services::AXUIElement;
use objc2_core_foundation::{kCFRunLoopCommonModes, CFMachPort, CFRetained, CFRunLoop};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType,
};

use super::ax::{copy_attribute, process_of};
use crate::delivery::{effective_profile, plan, Step, TextKey, SELECTION_GUARD};
use crate::engine::{EngineEdit, SharedEngine};
use crate::keys::{
    typed_character, KeyCode, DOKEY_EVENT_TAG, FLAG_NUMERIC_PAD, FLAG_SECONDARY_FN, FLAG_SHIFT, FREE_TEXT_KEYS,
    KEY_BACKSPACE, KEY_LEFT_ARROW, KEY_SPACE,
};
use crate::tap_logic::{KeyDown, Outcome, TapLogic, TapState};

/// The Mach port of the event tap.
struct TapPort(CFRetained<CFMachPort>);

// SAFETY: the port is created once and never changed. The tap thread makes
// its run-loop source from it, once. The only things done with it from two
// threads (the tap thread and the main thread's watchdog) are
// CGEventTapEnable and CGEventTapIsEnabled, which only send a message to the
// window server and may be called from any thread.
unsafe impl Send for TapPort {}
// SAFETY: see above.
unsafe impl Sync for TapPort {}

pub struct KeyboardTap {
    engine: Arc<SharedEngine>,
    logic: TapLogic,
    state: Mutex<TapState>,
    port: OnceLock<TapPort>,
    /// The tap exists but nothing reads its events (no thread or no run-loop
    /// source could be made): it stays switched off.
    unserved: AtomicBool,
    /// Called on the main thread when the user presses the switch shortcut.
    on_toggle: fn(),
}

impl KeyboardTap {
    pub fn new(engine: Arc<SharedEngine>, on_toggle: fn()) -> Arc<KeyboardTap> {
        Arc::new(KeyboardTap {
            engine,
            logic: TapLogic::new(),
            state: Mutex::new(TapState::default()),
            port: OnceLock::new(),
            unserved: AtomicBool::new(false),
            on_toggle,
        })
    }

    /// The state is plain data that is replaced as a whole, so a lock that
    /// was held during a panic elsewhere still guards a usable value. (Release
    /// builds abort on a panic; this matters in builds that unwind.)
    pub fn state(&self) -> TapState {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set_state(&self, state: TapState) {
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = state;
    }

    pub fn is_running(&self) -> bool {
        self.port.get().is_some() && !self.unserved.load(Ordering::Relaxed)
    }

    /// Words Dokey has changed (added marks to) since it started.
    pub fn edited_words(&self) -> usize {
        self.logic.edited_words()
    }

    /// Creates the tap and runs it on its own thread, so a busy main thread
    /// (menus, windows) never delays typing. Fails without Accessibility permission.
    pub fn start(self: &Arc<Self>) -> bool {
        if self.port.get().is_some() {
            return self.is_running();
        }
        let mask: u64 = (1 << CGEventType::KeyDown.0)
            | (1 << CGEventType::FlagsChanged.0)
            | (1 << CGEventType::LeftMouseDown.0)
            | (1 << CGEventType::RightMouseDown.0)
            | (1 << CGEventType::OtherMouseDown.0);
        // The callback keeps using this pointer for as long as the tap exists,
        // which is until the process ends: it owns one reference of its own.
        let user_info = Arc::into_raw(Arc::clone(self));
        // SAFETY: `tap_callback` has the signature CGEventTapCreate expects, and
        // `user_info` stays valid for every call of it (see above).
        let created = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(tap_callback),
                user_info.cast_mut().cast::<c_void>(),
            )
        };
        let Some(port) = created else {
            // SAFETY: no tap was created, so nothing else holds the reference
            // that `Arc::into_raw` handed out just above.
            drop(unsafe { Arc::from_raw(user_info) });
            return false;
        };
        if self.port.set(TapPort(port)).is_err() {
            return true; // only the main thread starts the tap, so this cannot happen
        }
        let tap = Arc::clone(self);
        let thread = std::thread::Builder::new().name("Dokey event tap".to_string()).spawn(move || tap.run());
        if thread.is_err() {
            // No thread to serve the tap: switch it off, or every key would
            // wait for the system's timeout.
            self.give_up();
        }
        self.is_running()
    }

    /// Switches the tap off for good; the watchdog leaves it alone from then on.
    fn give_up(&self) {
        self.unserved.store(true, Ordering::Relaxed);
        if let Some(port) = self.port.get() {
            CGEvent::tap_enable(&port.0, false);
        }
    }

    /// The body of the tap thread.
    fn run(&self) {
        let Some(port) = self.port.get() else { return };
        // Typing must not wait behind background work.
        // SAFETY: changes the scheduling class of the calling thread only.
        unsafe { pthread_set_qos_class_self_np(QOS_CLASS_USER_INTERACTIVE, 0) };
        let source = CFMachPort::new_run_loop_source(None, Some(&port.0), 0);
        let (Some(source), Some(run_loop)) = (source, CFRunLoop::current()) else {
            self.give_up();
            return;
        };
        // SAFETY: a constant of CoreFoundation that is set before any code of the app runs.
        let common_modes = unsafe { kCFRunLoopCommonModes };
        run_loop.add_source(Some(&source), common_modes);
        CGEvent::tap_enable(&port.0, true);
        CFRunLoop::run();
    }

    /// Watchdog: macOS turns a tap off when it is slow or after secure input.
    /// Returns true when the tap had to be switched back on.
    pub fn ensure_enabled(&self) -> bool {
        let Some(port) = self.port.get() else { return false };
        if self.unserved.load(Ordering::Relaxed) || CGEvent::tap_is_enabled(&port.0) {
            return false;
        }
        self.logic.new_word(&self.engine);
        CGEvent::tap_enable(&port.0, true);
        true
    }

    // Event handling (tap thread)

    /// Returns true when the event is swallowed.
    fn handle(&self, proxy: CGEventTapProxy, kind: CGEventType, event: NonNull<CGEvent>) -> bool {
        if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
            // These two are notices, not events: the pointer is not looked at.
            self.logic.new_word(&self.engine);
            if let Some(port) = self.port.get() {
                CGEvent::tap_enable(&port.0, true);
            }
            return false;
        }
        // SAFETY: for every real event the system passes a valid one that
        // outlives the callback.
        let event = unsafe { event.as_ref() };
        if kind == CGEventType::LeftMouseDown
            || kind == CGEventType::RightMouseDown
            || kind == CGEventType::OtherMouseDown
        {
            self.logic.mouse_down(&self.engine);
            false
        } else if kind == CGEventType::FlagsChanged {
            let flags = CGEvent::flags(Some(event)).0;
            if self.logic.flags_changed(self.state().hotkey, flags, &self.engine) {
                self.request_toggle();
            }
            false
        } else if kind == CGEventType::KeyDown {
            self.key_down(proxy, event)
        } else {
            false
        }
    }

    fn key_down(&self, proxy: CGEventTapProxy, event: &CGEvent) -> bool {
        let field = |field: CGEventField| CGEvent::integer_value_field(Some(event), field);
        let down = KeyDown {
            // Key codes fit in 16 bits; like the Swift app, anything above is cut off.
            key_code: field(CGEventField::KeyboardEventKeycode) as KeyCode,
            flags: CGEvent::flags(Some(event)).0,
            autorepeat: field(CGEventField::KeyboardEventAutorepeat) != 0,
            user_data: field(CGEventField::EventSourceUserData),
        };
        let state = self.state();
        if state.debug_log && down.user_data != DOKEY_EVENT_TAG {
            debug_log::key();
        }
        let decision = self.logic.key_down(&down, || typed_character_of(event), &state, &self.engine);
        if decision.toggle {
            self.request_toggle();
        }
        match decision.outcome {
            Outcome::Pass => false,
            Outcome::Swallow => true,
            Outcome::Deliver { edit, repost_original } => {
                self.deliver(&edit, down.key_code, proxy, &state, repost_original.then_some(event));
                true
            }
        }
    }

    fn request_toggle(&self) {
        DispatchQueue::main().exec_async(self.on_toggle);
    }

    // Synthetic events

    /// Swallows the original key and replays the edit: Backspaces, then the new text,
    /// then (for Return/Tab) a copy of the original key. CGEventTapPostEvent inserts
    /// the events right after this tap, ahead of any key the user types next.
    fn deliver(
        &self,
        edit: &EngineEdit,
        typed_key: KeyCode,
        proxy: CGEventTapProxy,
        state: &TapState,
        original: Option<&CGEvent>,
    ) {
        let profile = effective_profile(state, spotlight_focused);
        let plan = plan(edit, profile, state, original.is_some());
        if state.debug_log {
            debug_log::write(edit, state.app_kind.raw_value(), plan.selected);
        }
        let mut text_key: Option<KeyCode> = None;
        for step in &plan.steps {
            match step {
                Step::Guard => post_text(&[SELECTION_GUARD], free_text_key(), true, proxy),
                Step::SelectLeft => {
                    post_key(KEY_LEFT_ARROW, FLAG_SHIFT | FLAG_SECONDARY_FN | FLAG_NUMERIC_PAD, proxy);
                }
                Step::Backspace => post_key(KEY_BACKSPACE, 0, proxy),
                Step::Pause(microseconds) => std::thread::sleep(Duration::from_micros(u64::from(*microseconds))),
                Step::Text(range) => {
                    let key = *text_key.get_or_insert_with(|| match plan.text_key {
                        TextKey::Typed => typed_key,
                        TextKey::Fixed(key) => key,
                        TextKey::SpaceUnlessHeld if !key_is_down(KEY_SPACE) => KEY_SPACE,
                        TextKey::SpaceUnlessHeld | TextKey::Free => free_text_key(),
                    });
                    if let Some(units) = edit.text.get(range.clone()) {
                        post_text(units, key, plan.text_up, proxy);
                    }
                }
                Step::RepostOriginal => {
                    if let Some(copy) = CGEvent::new_copy(original) {
                        CGEvent::set_integer_value_field(
                            Some(&copy),
                            CGEventField::EventSourceUserData,
                            DOKEY_EVENT_TAG,
                        );
                        // SAFETY: `proxy` is the one this callback was called with.
                        unsafe { CGEvent::tap_post_event(proxy, Some(&copy)) };
                    }
                }
            }
        }
    }
}

const QOS_CLASS_USER_INTERACTIVE: u32 = 0x21;

extern "C" {
    /// `<pthread/qos.h>`, in libSystem since macOS 10.10.
    fn pthread_set_qos_class_self_np(qos_class: u32, relative_priority: i32) -> i32;
}

thread_local! {
    /// The source of the events Dokey posts. Its private state keeps a held
    /// Shift or a pressed mouse button out of them. Tap thread only.
    static EVENT_SOURCE: Option<CFRetained<CGEventSource>> = CGEventSource::new(CGEventSourceStateID::Private);
}

unsafe extern "C-unwind" fn tap_callback(
    proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    let pass = event.as_ptr();
    // SAFETY: `user_info` is the pointer `KeyboardTap::start` got from
    // `Arc::into_raw`; that reference is never given back, so the tap is alive.
    let Some(tap) = (unsafe { user_info.cast::<KeyboardTap>().as_ref() }) else { return pass };
    // A panic must never unwind into the window server's callback frame. In
    // a build that unwinds, the key simply goes through unchanged; release
    // builds abort on a panic (see the workspace profile), so nothing in
    // `handle` may panic in the first place.
    match catch_unwind(AssertUnwindSafe(|| tap.handle(proxy, kind, event))) {
        Ok(true) => ptr::null_mut(),
        Ok(false) | Err(_) => pass,
    }
}

/// The single printable character this key produces with the current layout.
fn typed_character_of(event: &CGEvent) -> Option<char> {
    let mut length = 0;
    let mut units = [0u16; 4];
    // SAFETY: `units` has room for the 4 units announced, and `length` is a
    // valid place for the count.
    unsafe { CGEvent::keyboard_get_unicode_string(Some(event), 4, &mut length, units.as_mut_ptr()) };
    typed_character(units.get(..usize::try_from(length).ok()?)?)
}

fn key_is_down(key: KeyCode) -> bool {
    CGEventSource::key_state(CGEventSourceStateID::HIDSystemState, key)
}

/// The virtual key that text events carry. Apps see a key-down for that key, so
/// it must not be one the user is still holding: typing "ma" + "f" fast, the
/// A key is often still down, and a synthetic key-down for A then makes
/// Chromium/Electron (Claude, Chrome) drop the "à" as a repeat. Use a key that
/// is not down right now, preferring ones rarely held while typing.
fn free_text_key() -> KeyCode {
    // b, v, n, comma, period, grave, semicolon
    FREE_TEXT_KEYS.into_iter().find(|key| !key_is_down(*key)).unwrap_or(FREE_TEXT_KEYS[0])
}

fn post_key(key: KeyCode, flags: u64, proxy: CGEventTapProxy) {
    EVENT_SOURCE.with(|source| {
        for down in [true, false] {
            let Some(event) = CGEvent::new_keyboard_event(source.as_deref(), key, down) else { continue };
            // A held Shift must not turn Backspace into Shift-Backspace.
            CGEvent::set_flags(Some(&event), CGEventFlags(flags));
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, DOKEY_EVENT_TAG);
            // SAFETY: `proxy` is the one the tap callback was called with.
            unsafe { CGEvent::tap_post_event(proxy, Some(&event)) };
        }
    });
}

fn post_text(units: &[u16], key: KeyCode, up: bool, proxy: CGEventTapProxy) {
    EVENT_SOURCE.with(|source| {
        for down in [true, false] {
            if !down && !up {
                break;
            }
            let Some(event) = CGEvent::new_keyboard_event(source.as_deref(), key, down) else { continue };
            CGEvent::set_flags(Some(&event), CGEventFlags(0));
            // SAFETY: the pointer and the length describe the `units` slice,
            // which the call copies into the event.
            unsafe { CGEvent::keyboard_set_unicode_string(Some(&event), units.len() as _, units.as_ptr()) };
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, DOKEY_EVENT_TAG);
            // SAFETY: `proxy` is the one the tap callback was called with.
            unsafe { CGEvent::tap_post_event(proxy, Some(&event)) };
        }
    });
}

thread_local! {
    // SAFETY: creates the system-wide accessibility object; no preconditions.
    static SYSTEM_WIDE: CFRetained<AXUIElement> = unsafe { AXUIElement::new_system_wide() };
}

/// Finds out whether Spotlight's search field has keyboard focus.
fn spotlight_focused() -> bool {
    // The tap thread has no autorelease pool of its own.
    autoreleasepool(|_| {
        SYSTEM_WIDE.with(|system_wide| {
            let Some(value) = copy_attribute(system_wide, "AXFocusedApplication") else { return false };
            let Some(pid) = value.downcast_ref::<AXUIElement>().and_then(process_of) else { return false };
            NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
                .and_then(|app| app.bundleIdentifier())
                .is_some_and(|id| id.to_string() == "com.apple.Spotlight")
        })
    })
}

/// Opt-in trace of what Dokey sends, for diagnosing lost letters:
/// `defaults write com.dhtoan.dokey.mac debugLog -bool true`, then read
/// ~/Library/Logs/Dokey.log. Off by default; it contains the words typed.
mod debug_log {
    use std::fs::OpenOptions;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::mpsc::{channel, Sender};
    use std::sync::OnceLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    use crate::engine::EngineEdit;

    /// Lines go to a writer thread, so the tap never waits for the disk.
    fn send(line: String) {
        static SENDER: OnceLock<Option<Sender<String>>> = OnceLock::new();
        let sender = SENDER.get_or_init(|| {
            let home = std::env::var_os("HOME")?;
            let path = PathBuf::from(home).join("Library/Logs/Dokey.log");
            let (sender, receiver) = channel::<String>();
            let writer = move || {
                for line in receiver {
                    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
                        // A log line that cannot be written is not worth more than this.
                        let _ = file.write_all(line.as_bytes());
                    }
                }
            };
            std::thread::Builder::new().name("Dokey debug log".to_string()).spawn(writer).ok()?;
            Some(sender)
        });
        if let Some(sender) = sender {
            // The receiver lives as long as the process; a failed send only loses a log line.
            let _ = sender.send(line);
        }
    }

    fn now() -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |elapsed| elapsed.as_secs_f64())
    }

    /// A physical key arrived (only the time is logged, not which key).
    pub fn key() {
        send(format!("{:.3} key\n", now()));
    }

    pub fn write(edit: &EngineEdit, kind: &str, selected: bool) {
        let how = if selected { "select" } else { "backspace" };
        let text = String::from_utf16_lossy(&edit.text);
        send(format!("{:.3} {kind} {how} x{} -> \"{text}\"\n", now(), edit.backspaces));
    }
}
