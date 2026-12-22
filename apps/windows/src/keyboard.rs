// Dokey for Windows - keyboard hook and input injection.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Threads:
// - input thread: owns the engine (`input::Logic`), the WH_KEYBOARD_LL /
//   WH_MOUSE_LL hooks and the focus WinEvent hooks. The hook procedures only
//   run the engine and queue work; they never block, so Windows does not drop
//   the hook.
// - sender thread: calls SendInput for each queued job, in order.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, MAX_PATH, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    SetThreadPriority, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, MapVirtualKeyW, SendInput, ToUnicodeEx, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, MAPVK_VK_TO_VSC,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo, GetMessageW,
    GetWindowTextW, GetWindowThreadProcessId, PeekMessageW, PostMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND, GUITHREADINFO, HC_ACTION,
    HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, MSG, PM_NOREMOVE, WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_APP, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYUP,
    WM_USER, WM_XBUTTONDOWN,
};

use crate::input::{
    build_events, Host, Job, Key, Logic, Pending, ScanCodes, Synth, VK_BACK, VK_CAPITAL, VK_DELETE, VK_LSHIFT,
    VK_NUMLOCK, VK_SHIFT,
};
use crate::settings::Settings;
use crate::util::from_wide;

// Posted to the owner window by the input thread.
/// wParam: 1 = typing on, 0 = English.
pub const WM_DOKEY_TOGGLED: u32 = WM_APP + 1;
/// The foreground window changed.
pub const WM_DOKEY_FOCUS: u32 = WM_APP + 2;
/// The hotkey was pressed in an excluded app: lParam is a `Box<String>` with
/// its exe name (the receiver takes it with [`take_unexcluded`]) to take off
/// the excluded list.
pub const WM_DOKEY_UNEXCLUDE: u32 = WM_APP + 3;

/// lParam: `Box<Settings>` (the input thread frees it).
const WM_DOKEY_CONFIG: u32 = WM_APP + 100;

// ---- shared between threads -------------------------------------------------

struct Shared {
    pending: Arc<Pending>,
    marked_words: Arc<AtomicU32>,
    queue: Mutex<Queue>,
    wake: Condvar,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    quit: bool,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| Shared {
        pending: Arc::new(Pending::default()),
        marked_words: Arc::new(AtomicU32::new(0)),
        queue: Mutex::new(Queue::default()),
        wake: Condvar::new(),
    })
}

static OWNER: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static MACRO_EDITOR: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static IME_ACTIVE: AtomicBool = AtomicBool::new(false);
static INPUT_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static THREADS: Mutex<Option<(JoinHandle<()>, JoinHandle<()>)>> = Mutex::new(None);

fn now_ms() -> u64 {
    // SAFETY: no arguments.
    unsafe { GetTickCount64() }
}

fn key_down(vk: u32) -> bool {
    // SAFETY: any virtual-key code is accepted.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

// ---- sender thread -------------------------------------------------------------

fn to_input(event: &Synth) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: event.vk, wScan: event.scan, dwFlags: event.flags, time: 0, dwExtraInfo: event.tag },
        },
    }
}

fn send_inputs(inputs: &[INPUT]) -> usize {
    if inputs.is_empty() {
        return 0;
    }
    // SAFETY: `inputs` is a valid array of INPUT of the given length.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) as usize }
}

fn sender_loop() {
    let shared = shared();
    // SAFETY: plain lookups of the scan codes of two keys.
    let scans = unsafe {
        ScanCodes {
            back: MapVirtualKeyW(VK_BACK, MAPVK_VK_TO_VSC) as u16,
            delete: MapVirtualKeyW(VK_DELETE, MAPVK_VK_TO_VSC) as u16,
        }
    };
    loop {
        let job = {
            let mut queue = shared.queue.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                if queue.quit {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    break job;
                }
                queue = shared.wake.wait(queue).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let batch = build_events(&job, scans, shared.pending.is_cancelled(&job));
        let inputs: Vec<INPUT> = batch.events.iter().map(to_input).collect();
        let mut start = 0;
        for &(end, pause_ms) in &batch.calls {
            if send_inputs(&inputs[start..end]) < end - start {
                start = 0; // blocked (an elevated window, another hook): give up on this job
                break;
            }
            start = end;
            if pause_ms > 0 {
                thread::sleep(Duration::from_millis(pause_ms as u64));
            }
        }
        if start < inputs.len() || inputs.is_empty() {
            shared.pending.delivered(now_ms()); // the end marker will not come back
        }
    }
}

// ---- input thread only ----------------------------------------------------------

struct InputState {
    logic: Logic,
    host: WinHost,
    last_focus: HWND,
}

thread_local! {
    static INPUT: RefCell<Option<InputState>> = const { RefCell::new(None) };
}

/// Runs `action` on the input thread's state. Does nothing off that thread or
/// when the state is already in use (a hook called from inside a hook).
fn with_input<R>(action: impl FnOnce(&mut InputState) -> R) -> Option<R> {
    INPUT.with(|cell| cell.try_borrow_mut().ok().and_then(|mut state| state.as_mut().map(action)))
}

/// What `input::Logic` asks of Windows.
struct WinHost {
    debug_log: bool,
    log_file: Option<File>,
}

impl WinHost {
    fn write_log(&mut self, message: std::fmt::Arguments) {
        if !self.debug_log {
            return;
        }
        if self.log_file.is_none() {
            let path = std::env::temp_dir().join("dokey-debug.log");
            self.log_file = OpenOptions::new().create(true).append(true).open(path).ok();
        }
        if let Some(file) = &mut self.log_file {
            // The log is a debugging aid: a failed write is not worth reporting.
            let _ = writeln!(file, "{} {}", now_ms(), message);
        }
    }
}

impl Host for WinHost {
    fn now_ms(&self) -> u64 {
        now_ms()
    }

    fn key_down(&self, vk: u32) -> bool {
        key_down(vk)
    }

    fn translate(&self, key: &Key, shift: bool) -> Option<char> {
        let mut state = [0u8; 256];
        if shift {
            state[VK_SHIFT as usize] = 0x80;
            state[VK_LSHIFT as usize] = 0x80;
        }
        let mut buffer = [0u16; 4];
        // SAFETY: plain state queries; the buffers outlive the call and their sizes are passed.
        let count = unsafe {
            if GetKeyState(VK_CAPITAL as i32) & 1 != 0 {
                state[VK_CAPITAL as usize] = 0x01;
            }
            if GetKeyState(VK_NUMLOCK as i32) & 1 != 0 {
                state[VK_NUMLOCK as usize] = 0x01;
            }
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
            let layout = GetKeyboardLayout(thread);
            // Flag 0x4: do not change the keyboard state (keeps dead keys working).
            ToUnicodeEx(key.vk, key.scan, state.as_ptr(), buffer.as_mut_ptr(), buffer.len() as i32, 0x4, layout)
        };
        if count != 1 {
            return None;
        }
        char::from_u32(buffer[0] as u32).filter(|&ch| ch >= ' ' || ch == '\r' || ch == '\t')
    }

    /// Google Docs, Sheets and Slides (English or Vietnamese titles) drop keys
    /// sent in one burst: they get one key at a time.
    fn is_google_docs(&self) -> bool {
        const TITLES: [&str; 6] = [
            "Google Docs",
            "Google Sheets",
            "Google Slides",
            "Google Tài liệu",
            "Google Trang tính",
            "Google Trang trình bày",
        ];
        let mut title = [0u16; 256];
        // SAFETY: the buffer size is passed; no message is sent to another process, so this cannot hang.
        unsafe { GetWindowTextW(GetForegroundWindow(), title.as_mut_ptr(), title.len() as i32) };
        let title = from_wide(&title);
        TITLES.iter().any(|name| title.contains(name))
    }

    fn macro_editor_focused(&self) -> bool {
        let editor = MACRO_EDITOR.load(Ordering::Relaxed);
        if editor.is_null() {
            return false;
        }
        // SAFETY: plain queries about the foreground window; `info` has its size set.
        unsafe {
            let mut pid = 0;
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
            let mut info: GUITHREADINFO = zeroed();
            info.cbSize = size_of::<GUITHREADINFO>() as u32;
            pid == GetCurrentProcessId() && GetGUIThreadInfo(thread, &mut info) != 0 && info.hwndFocus == editor
        }
    }

    fn ime_active(&self) -> bool {
        IME_ACTIVE.load(Ordering::Relaxed)
    }

    fn send(&mut self, job: Job) {
        let shared = shared();
        shared.queue.lock().unwrap_or_else(PoisonError::into_inner).jobs.push_back(job);
        shared.wake.notify_one();
    }

    fn toggled(&mut self, vietnamese: bool) {
        // SAFETY: posting to the owner window; a failed post only loses the tray refresh.
        unsafe { PostMessageW(OWNER.load(Ordering::Relaxed), WM_DOKEY_TOGGLED, vietnamese as WPARAM, 0) };
    }

    fn unexcluded(&mut self, exe: &str) {
        let boxed = Box::into_raw(Box::new(exe.to_string()));
        // SAFETY: the receiver takes ownership of the box; if the post fails it is freed here.
        unsafe {
            if PostMessageW(OWNER.load(Ordering::Relaxed), WM_DOKEY_UNEXCLUDE, 0, boxed as LPARAM) == 0 {
                drop(Box::from_raw(boxed));
            }
        }
    }

    fn log(&mut self, message: std::fmt::Arguments) {
        self.write_log(message);
    }
}

/// The exe name carried by a [`WM_DOKEY_UNEXCLUDE`] message.
///
/// # Safety
/// `lparam` must be the lParam of a `WM_DOKEY_UNEXCLUDE` message posted by
/// this module, and each message must be taken once.
pub unsafe fn take_unexcluded(lparam: LPARAM) -> Option<String> {
    let pointer = lparam as *mut String;
    // SAFETY: per the contract, the pointer came from Box::into_raw above.
    (!pointer.is_null()).then(|| *unsafe { Box::from_raw(pointer) })
}

fn class_name(hwnd: HWND) -> String {
    let mut class = [0u16; 64];
    // SAFETY: the buffer size is passed.
    unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    from_wide(&class)
}

/// Is the foreground window Chrome, Edge, Brave, Opera or an Electron app
/// (VS Code, Slack, Discord...)?
pub fn foreground_is_chromium() -> bool {
    // SAFETY: no arguments.
    class_name(unsafe { GetForegroundWindow() }).starts_with("Chrome_WidgetWin_")
}

fn update_focus(state: &mut InputState, focus: HWND, foreground_changed: bool) {
    state.last_focus = focus;
    let exe = foreground_changed.then(|| {
        let mut pid = 0;
        // SAFETY: plain query; `pid` is a valid out pointer.
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
        exe_name_of(pid)
    });
    state.logic.focus_changed(foreground_is_chromium(), exe);
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for WH_KEYBOARD_LL with HC_ACTION, lParam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let up = wparam == WM_KEYUP as WPARAM || wparam == WM_SYSKEYUP as WPARAM;
        let key = Key {
            vk: info.vkCode,
            scan: info.scanCode,
            extended: info.flags & LLKHF_EXTENDED != 0,
            extra: info.dwExtraInfo,
        };
        let swallow = with_input(|state| state.logic.on_key(&key, up, &mut state.host)).unwrap_or(false);
        if swallow {
            return 1;
        }
    }
    // SAFETY: passing the unchanged arguments on, as the hook contract requires.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32
        && matches!(wparam as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN)
    {
        // The caret may have moved.
        with_input(|state| state.logic.reset("mouse", &mut state.host));
    }
    // SAFETY: passing the unchanged arguments on, as the hook contract requires.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    with_input(|state| {
        if event == EVENT_SYSTEM_FOREGROUND {
            state.logic.reset("foreground", &mut state.host);
            update_focus(state, hwnd, true);
            // SAFETY: posting to the owner window.
            unsafe { PostMessageW(OWNER.load(Ordering::Relaxed), WM_DOKEY_FOCUS, 0, 0) };
        } else if event == EVENT_OBJECT_FOCUS && hwnd != state.last_focus {
            // Only a change of window counts: Chromium raises focus events inside
            // one window (popups, accessibility) while the user is still typing.
            state.host.write_log(format_args!("focus window {hwnd:p} class {}", class_name(hwnd)));
            state.logic.reset("focus", &mut state.host);
            update_focus(state, hwnd, false);
        }
    });
}

fn input_thread(settings: Settings, ready: mpsc::Sender<bool>) {
    let shared = shared();
    // SAFETY: Win32 calls with valid arguments; the hook procedures above match the required signatures.
    unsafe {
        let mut msg: MSG = zeroed();
        PeekMessageW(&mut msg, null_mut(), WM_USER, WM_USER, PM_NOREMOVE); // create the message queue
        INPUT_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
        // Respond to hooks before any other thread in this process.
        SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);

        let host = WinHost { debug_log: settings.debug_log, log_file: None };
        let logic = Logic::new(settings, shared.pending.clone(), shared.marked_words.clone());
        INPUT.with(|cell| *cell.borrow_mut() = Some(InputState { logic, host, last_focus: null_mut() }));

        let instance = GetModuleHandleW(null());
        let keyboard_hook: HHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), instance, 0);
        let mouse_hook: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), instance, 0);
        let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
        let foreground_hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(win_event_proc),
            0,
            0,
            flags,
        );
        let focus_hook =
            SetWinEventHook(EVENT_OBJECT_FOCUS, EVENT_OBJECT_FOCUS, null_mut(), Some(win_event_proc), 0, 0, flags);
        with_input(|state| update_focus(state, GetForegroundWindow(), true));

        let ok = !keyboard_hook.is_null();
        // The receiver is waiting in start(); if it is gone there is nobody to tell.
        let _ = ready.send(ok);
        if ok {
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.hwnd.is_null() && msg.message == WM_DOKEY_CONFIG {
                    let settings = *Box::from_raw(msg.lParam as *mut Settings);
                    with_input(|state| {
                        state.host.debug_log = settings.debug_log;
                        state.logic.set_settings(settings);
                    });
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            UnhookWindowsHookEx(keyboard_hook);
        }
        if !focus_hook.is_null() {
            UnhookWinEvent(focus_hook);
        }
        if !foreground_hook.is_null() {
            UnhookWinEvent(foreground_hook);
        }
        if !mouse_hook.is_null() {
            UnhookWindowsHookEx(mouse_hook);
        }
    }
    INPUT.with(|cell| *cell.borrow_mut() = None);
}

// ---- public interface --------------------------------------------------------------

/// Starts the input thread (hooks + engine) and the sender thread. `false`
/// when Windows refused the keyboard hook.
pub fn start(owner: HWND, settings: &Settings) -> bool {
    OWNER.store(owner, Ordering::SeqCst);
    shared().queue.lock().unwrap_or_else(PoisonError::into_inner).quit = false;
    let sender = thread::spawn(sender_loop);
    let (ready, started) = mpsc::channel();
    let settings = settings.clone();
    let input = thread::spawn(move || input_thread(settings, ready));
    let ok = started.recv().unwrap_or(false);
    *THREADS.lock().unwrap_or_else(PoisonError::into_inner) = Some((input, sender));
    if !ok {
        stop();
    }
    ok
}

pub fn stop() {
    let Some((input, sender)) = THREADS.lock().unwrap_or_else(PoisonError::into_inner).take() else {
        return;
    };
    // SAFETY: posting WM_QUIT to our own input thread.
    unsafe { PostThreadMessageW(INPUT_THREAD_ID.load(Ordering::SeqCst), WM_QUIT, 0, 0) };
    // A thread that panicked has nothing left to clean up.
    let _ = input.join();
    {
        let mut queue = shared().queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.quit = true;
        queue.jobs.clear();
    }
    shared().wake.notify_all();
    let _ = sender.join();
}

/// Applies new settings on the input thread.
pub fn update(settings: &Settings) {
    let boxed = Box::into_raw(Box::new(settings.clone()));
    // SAFETY: the input thread takes ownership of the box; if the post fails it is freed here.
    unsafe {
        if PostThreadMessageW(INPUT_THREAD_ID.load(Ordering::SeqCst), WM_DOKEY_CONFIG, 0, boxed as LPARAM) == 0 {
            drop(Box::from_raw(boxed));
        }
    }
}

/// Set by the UI thread after asking the focused window's IME (see `app.rs`).
pub fn set_ime_active(active: bool) {
    IME_ACTIVE.store(active, Ordering::Relaxed);
}

/// Words Dokey added marks to since it started (for the control panel).
pub fn marked_word_count() -> u32 {
    shared().marked_words.load(Ordering::Relaxed)
}

/// The panel's macro editor: shortcuts do not expand while it has the focus.
pub fn set_macro_editor(editor: HWND) {
    MACRO_EDITOR.store(editor, Ordering::Relaxed);
}

/// The full path of a process's executable, or "".
pub fn exe_path_of(pid: u32) -> String {
    // SAFETY: the handle is checked and closed; the buffer size is passed.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut path = [0u16; MAX_PATH as usize];
        let mut size = MAX_PATH;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut size);
        CloseHandle(process);
        if ok == 0 {
            return String::new();
        }
        from_wide(&path)
    }
}

/// Lower-case exe name of a process ("chrome.exe"), or "".
pub fn exe_name_of(pid: u32) -> String {
    let path = exe_path_of(pid);
    path.rsplit('\\').next().unwrap_or_default().to_lowercase()
}
