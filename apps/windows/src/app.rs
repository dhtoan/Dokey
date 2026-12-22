// Dokey for Windows - tray application.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Everything here runs on the UI thread. The state lives in `APP`; it is only
// borrowed for a moment to copy values in or out, never across a Win32 call
// that can run the window procedure again (menus, dialogs, Shell_NotifyIcon).

use std::cell::RefCell;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use dokey_core::{InputMethod, Language};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW, FillRect,
    GdiFlush, GetDC, GetStockObject, ReleaseDC, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BI_RGB, BLACK_BRUSH,
    DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, TRANSPARENT,
};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcessId, ReleaseMutex};
use windows_sys::Win32::UI::Controls::{
    TaskDialogIndirect, TASKDIALOGCONFIG, TASKDIALOG_BUTTON, TDCBF_CANCEL_BUTTON, TDE_CONTENT,
    TDF_ALLOW_DIALOG_CANCELLATION, TDF_CALLBACK_TIMER, TDF_EXPANDED_BY_DEFAULT, TDF_EXPAND_FOOTER_AREA,
    TDF_SHOW_PROGRESS_BAR, TDM_CLICK_BUTTON, TDM_SET_PROGRESS_BAR_POS, TDM_SET_PROGRESS_BAR_RANGE,
    TDM_UPDATE_ELEMENT_TEXT, TDN_CREATED, TDN_TIMER, TD_INFORMATION_ICON,
};
use windows_sys::Win32::UI::Input::Ime::ImmGetDefaultIMEWnd;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIIF_INFO,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetClassNameW, GetForegroundWindow,
    GetMessageW, GetSystemMetrics, GetWindowThreadProcessId, KillTimer, LoadIconW, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SendMessageTimeoutW, SendMessageW, SetForegroundWindow,
    SetMenuDefaultItem, SetTimer, TrackPopupMenuEx, TranslateMessage, HICON, HMENU, ICONINFO, IDCANCEL, IDYES,
    MB_ICONERROR, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MF_CHECKED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SMTO_ABORTIFHUNG, SMTO_BLOCK, SM_CXSMICON,
    SM_MENUDROPALIGNMENT, SW_SHOWNORMAL, TPM_LEFTALIGN, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_IME_CONTROL, WM_NULL, WM_SETTINGCHANGE, WM_TIMER,
    WM_USER, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::keyboard::{self, WM_DOKEY_FOCUS, WM_DOKEY_TOGGLED, WM_DOKEY_UNEXCLUDE};
use crate::panel::{self, PanelCallbacks, PanelStatus};
use crate::release::{is_newer_version, Release};
use crate::settings::{self, Hotkey};
use crate::util::{from_wide, int_resource, set_ui_korean, tr, ui_korean, wide, APP_VERSION, IDI_DOKEY};
use crate::{registry, updater};

/// Also used by the installer to find a running Dokey.
const WINDOW_CLASS: &str = "DokeyMainWindow";
/// Also used by the installer.
const MUTEX_NAME: &str = "DokeyAppMutex";

const WM_TRAY: u32 = WM_APP + 10;
/// Posted by a second Dokey.exe.
const WM_DOKEY_SHOWPANEL: u32 = WM_APP + 11;
/// wParam: interactive, lParam: `Box<Release>` or null.
const WM_DOKEY_UPDATE_CHECKED: u32 = WM_APP + 12;

// Tray notifications (shellapi.h).
const NIN_SELECT: u32 = WM_USER;
const NIN_KEYSELECT: u32 = WM_USER + 1;
const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;

const IMC_GETOPENSTATUS: WPARAM = 0x0005;

const TRAY_ID: u32 = 1;
const IME_TIMER: usize = 1;
const IME_TIMER_MS: u32 = 1000;
const UPDATE_TIMER: usize = 2;
const FIRST_UPDATE_CHECK_MS: u32 = 20 * 1000; // soon after start
const UPDATE_CHECK_EVERY_MS: u32 = 3 * 60 * 60 * 1000; // then every 3 hours...
const UPDATE_CHECK_GAP_SECONDS: u64 = 12 * 60 * 60; // ...but at most twice a day

const CMD_PANEL: u32 = 99;
const CMD_TOGGLE: u32 = 100;
const CMD_TELEX: u32 = 101;
const CMD_VNI: u32 = 102;
const CMD_SPELLING: u32 = 103;
const CMD_TONE_MODERN: u32 = 104;
const CMD_TONE_CLASSIC: u32 = 105;
const CMD_HOTKEY_CTRL_SHIFT: u32 = 106;
const CMD_HOTKEY_ALT_Z: u32 = 107;
const CMD_STARTUP: u32 = 108;
const CMD_EXCLUDE: u32 = 109;
const CMD_LANG_VIETNAMESE: u32 = 110;
const CMD_LANG_KOREAN: u32 = 111;
const CMD_ABOUT: u32 = 112;
const CMD_CHECK_UPDATES: u32 = 113;
const CMD_INSTALL_UPDATE: u32 = 114;
const CMD_EXIT: u32 = 115;

struct App {
    main_window: HWND,
    icon_vietnamese: HICON,
    icon_korean: HICON,
    icon_english: HICON,
    ime_active: bool,
    /// The application the user last typed in, and its exe name (for the excluded list).
    app_name: String,
    app_exe: String,
    app_chromium: bool,
    app_pid: u32,
    /// A newer release found by the last check.
    update: Option<Release>,
    checking_updates: bool,
    installing_update: bool,
    /// A click on the tray balloon opens the update dialog.
    balloon_is_update: bool,
    // The last answer of check_ime().
    ime_window: HWND,
    ime_layout: *mut c_void,
    ime_checked_at: u64,
    ime_result: bool,
}

thread_local! {
    static APP: RefCell<App> = const {
        RefCell::new(App {
            main_window: null_mut(),
            icon_vietnamese: null_mut(),
            icon_korean: null_mut(),
            icon_english: null_mut(),
            ime_active: false,
            app_name: String::new(),
            app_exe: String::new(),
            app_chromium: false,
            app_pid: 0,
            update: None,
            checking_updates: false,
            installing_update: false,
            balloon_is_update: false,
            ime_window: null_mut(),
            ime_layout: null_mut(),
            ime_checked_at: 0,
            ime_result: false,
        })
    };
}

/// A short look at the UI thread's state. `action` must not call Win32.
fn with_app<R>(action: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|app| action(&mut app.borrow_mut()))
}

static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// `text` as a fixed UTF-16 buffer, cut to fit, always terminated.
///
/// Returns the array instead of filling one in place: the shell structs that
/// take these buffers are packed on 32-bit Windows, where a reference to one
/// of their fields is not allowed.
fn wide_array<const N: usize>(text: &str) -> [u16; N] {
    let mut buffer = [0u16; N];
    let mut length = 0;
    for unit in text.encode_utf16().take(N - 1) {
        buffer[length] = unit;
        length += 1;
    }
    if length > 0 && (0xD800..0xDC00).contains(&buffer[length - 1]) {
        buffer[length - 1] = 0; // half of a surrogate pair
    }
    buffer
}

// ---- icons ---------------------------------------------------------------------

/// Coverage (0..1) of a rounded square at pixel (x, y), 4x4 supersampled.
fn rounded_square_coverage(x: i32, y: i32, size: i32) -> f64 {
    let size = size as f64;
    let radius = size * 0.22;
    let inset = if size >= 24.0 { 0.5 } else { 0.0 };
    let (lo, hi) = (inset, size - inset);
    let mut inside = 0;
    for sy in 0..4 {
        for sx in 0..4 {
            let px = x as f64 + (sx as f64 + 0.5) / 4.0;
            let py = y as f64 + (sy as f64 + 0.5) / 4.0;
            let cx = px.clamp(lo + radius, hi - radius);
            let cy = py.clamp(lo + radius, hi - radius);
            let (dx, dy) = (px - cx, py - cy);
            if (lo..=hi).contains(&px) && (lo..=hi).contains(&py) && dx * dx + dy * dy <= radius * radius {
                inside += 1;
            }
        }
    }
    inside as f64 / 16.0
}

/// A white letter on a coloured rounded square, drawn at the exact tray size.
fn make_letter_icon(letter: char, (red, green, blue): (u8, u8, u8), size: i32) -> HICON {
    // SAFETY: GDI calls on objects created here; every object is released
    // before returning, and the pixel buffers are only used while their
    // bitmaps are alive.
    unsafe {
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of_val(&info.bmiHeader) as u32;
        info.bmiHeader.biWidth = size;
        info.bmiHeader.biHeight = -size; // top-down
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB as _;

        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut text_bits: *mut c_void = null_mut();
        let text_bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut text_bits, null_mut(), 0);
        let mut color_bits: *mut c_void = null_mut();
        let color_bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut color_bits, null_mut(), 0);
        ReleaseDC(null_mut(), screen);
        if text_bitmap.is_null() || color_bitmap.is_null() || text_bits.is_null() || color_bits.is_null() {
            if !text_bitmap.is_null() {
                DeleteObject(text_bitmap);
            }
            if !color_bitmap.is_null() {
                DeleteObject(color_bitmap);
            }
            DeleteDC(dc);
            return null_mut();
        }

        // 1. Render the letter white-on-black; its brightness is the coverage.
        let old_bitmap = SelectObject(dc, text_bitmap);
        let mut rect = RECT { left: 0, top: 0, right: size, bottom: size };
        FillRect(dc, &rect, GetStockObject(BLACK_BRUSH));
        let hangul = ('\u{AC00}'..='\u{D7A3}').contains(&letter); // "한": a wider glyph, Malgun Gothic
        let face = wide(if hangul { "Malgun Gothic" } else { "Segoe UI" });
        let height = -(size * if hangul { 66 } else { 80 } / 100);
        // Bold, TrueType only, antialiased (not ClearType: the colour fringes
        // would end up in the icon), variable pitch.
        let font = CreateFontW(height, 0, 0, 0, 700, 0, 0, 0, 1, 4, 0, 4, 2, face.as_ptr());
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, 0x00FF_FFFF);
        let mut text = [0u16; 2];
        let text = letter.encode_utf16(&mut text);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut rect,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        GdiFlush();
        SelectObject(dc, old_font);
        DeleteObject(font);
        SelectObject(dc, old_bitmap);

        // 2. Compose: background square, white letter, straight alpha.
        let bytes = (size * size * 4) as usize;
        let source = std::slice::from_raw_parts(text_bits as *const u8, bytes);
        let target = std::slice::from_raw_parts_mut(color_bits as *mut u8, bytes);
        for y in 0..size {
            for x in 0..size {
                let i = ((y * size + x) * 4) as usize;
                let t = source[i + 2] as f64 / 255.0;
                let alpha = rounded_square_coverage(x, y, size);
                let mix = |channel: u8| (channel as f64 * (1.0 - t) + 255.0 * t) as u8;
                target[i] = mix(blue);
                target[i + 1] = mix(green);
                target[i + 2] = mix(red);
                target[i + 3] = (alpha * 255.0 + 0.5) as u8;
            }
        }

        let mask = CreateBitmap(size, size, 1, 1, null());
        let icon_info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color_bitmap };
        let icon = CreateIconIndirect(&icon_info);
        DeleteObject(mask);
        DeleteObject(color_bitmap);
        DeleteObject(text_bitmap);
        DeleteDC(dc);
        icon
    }
}

fn destroy_icons(icons: [HICON; 3]) {
    for icon in icons {
        if !icon.is_null() {
            // SAFETY: the icon was made by make_letter_icon and is not used any more.
            unsafe { DestroyIcon(icon) };
        }
    }
}

fn create_tray_icons() {
    // SAFETY: no pointers.
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    let vietnamese = make_letter_icon('V', (0xD7, 0x26, 0x1E), size);
    let korean = make_letter_icon('한', (0x1F, 0x4F, 0xB8), size);
    let english = make_letter_icon('E', (0x5F, 0x63, 0x68), size);
    let old = with_app(|app| {
        let old = [app.icon_vietnamese, app.icon_korean, app.icon_english];
        (app.icon_vietnamese, app.icon_korean, app.icon_english) = (vietnamese, korean, english);
        old
    });
    destroy_icons(old);
}

// ---- tray ------------------------------------------------------------------------

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let current = settings::get();
    let korean = current.language == Language::Korean;
    // SAFETY: NOTIFYICONDATAW is plain data; all zeroes is a valid value.
    let mut data: NOTIFYICONDATAW = unsafe { zeroed() };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ID;
    data.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
    data.uCallbackMessage = WM_TRAY;
    data.hIcon = with_app(|app| match (current.vietnamese, korean) {
        (false, _) => app.icon_english,
        (true, true) => app.icon_korean,
        (true, false) => app.icon_vietnamese,
    });
    let method = if current.method == InputMethod::Vni { "VNI" } else { "Telex" };
    let tip = if !current.vietnamese {
        "Dokey - English".to_string()
    } else if korean {
        "Dokey - 한국어 (두벌식)".to_string()
    } else {
        format!("{} ({method})", tr("Dokey - Tiếng Việt", "Dokey - 베트남어"))
    };
    data.szTip = wide_array(&tip);
    data
}

fn add_tray_icon(hwnd: HWND) {
    let mut data = tray_data(hwnd);
    // SAFETY: `data` is a complete NOTIFYICONDATAW.
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &data);
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
}

fn update_tray_icon(hwnd: HWND) {
    let data = tray_data(hwnd);
    // SAFETY: `data` is a complete NOTIFYICONDATAW.
    if unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) } == 0 {
        add_tray_icon(hwnd);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    // SAFETY: all zeroes is a valid NOTIFYICONDATAW; only the identification is needed.
    unsafe {
        let mut data: NOTIFYICONDATAW = zeroed();
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = hwnd;
        data.uID = TRAY_ID;
        Shell_NotifyIconW(NIM_DELETE, &data);
    }
}

/// Saves the settings and applies them everywhere.
fn apply(hwnd: HWND) {
    let current = settings::get();
    registry::save(&current);
    keyboard::update(&current);
    update_tray_icon(hwnd);
    panel::refresh();
}

// ---- updates ---------------------------------------------------------------------

fn now_seconds() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs())
}

/// A Windows notification from the tray icon. `update`: clicking it opens the update dialog.
fn show_balloon(hwnd: HWND, title: &str, text: &str, update: bool) {
    let mut data = tray_data(hwnd);
    data.uFlags |= NIF_INFO;
    data.szInfoTitle = wide_array(title);
    data.szInfo = wide_array(text);
    data.dwInfoFlags = NIIF_INFO | NIIF_RESPECT_QUIET_TIME;
    with_app(|app| app.balloon_is_update = update);
    // SAFETY: `data` is a complete NOTIFYICONDATAW.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
}

/// `interactive`: from the menu or the panel, always answers. Otherwise at
/// most twice a day, and only a notification when there is a new version.
fn check_for_updates(hwnd: HWND, interactive: bool) {
    if with_app(|app| app.checking_updates || app.installing_update) {
        return;
    }
    if !interactive {
        let current = settings::get();
        if !current.auto_check_updates {
            return;
        }
        if current.last_update_check != 0 && now_seconds() < current.last_update_check + UPDATE_CHECK_GAP_SECONDS {
            return;
        }
    }
    with_app(|app| app.checking_updates = true);
    let window = hwnd as usize;
    thread::spawn(move || {
        let found = updater::fetch_latest_release().map_or(null_mut(), |release| Box::into_raw(Box::new(release)));
        // SAFETY: the window procedure takes ownership of the box; if the post fails it is freed here.
        unsafe {
            if PostMessageW(window as HWND, WM_DOKEY_UPDATE_CHECKED, interactive as WPARAM, found as LPARAM) == 0
                && !found.is_null()
            {
                drop(Box::from_raw(found));
            }
        }
    });
}

fn ask(text: &str, flags: u32) -> i32 {
    // SAFETY: both strings are NUL-terminated and outlive the call.
    unsafe {
        MessageBoxW(null_mut(), wide(text).as_ptr(), wide("Dokey").as_ptr(), flags | MB_SETFOREGROUND | MB_TOPMOST)
    }
}

fn open_page(hwnd: HWND, url: &str) {
    // SAFETY: the strings are NUL-terminated and outlive the call.
    unsafe { ShellExecuteW(hwnd, wide("open").as_ptr(), wide(url).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// The download, shared by the worker thread and the progress dialog.
struct DownloadJob {
    release: Release,
    path: PathBuf,
    error: Mutex<String>,
    received: AtomicU64,
    /// 0 running, 1 done, -1 failed.
    state: AtomicI32,
    cancel: AtomicBool,
}

unsafe extern "system" fn download_dialog_proc(
    dialog: HWND,
    notification: u32,
    _wparam: WPARAM,
    _lparam: LPARAM,
    data: isize,
) -> i32 {
    // SAFETY: `data` is the DownloadJob that install_update() keeps alive while the dialog is open.
    let job = unsafe { &*(data as *const DownloadJob) };
    // SAFETY: messages to the task dialog that called us; the text outlives the call.
    unsafe {
        if notification == TDN_CREATED as u32 {
            SendMessageW(dialog, TDM_SET_PROGRESS_BAR_RANGE as u32, 0, 100 << 16);
        } else if notification == TDN_TIMER as u32 {
            if job.state.load(Ordering::SeqCst) != 0 {
                SendMessageW(dialog, TDM_CLICK_BUTTON as u32, IDCANCEL as WPARAM, 0);
                return 0;
            }
            let (total, received) = (job.release.size, job.received.load(Ordering::Relaxed));
            if let Some(percent) = received.saturating_mul(100).checked_div(total) {
                SendMessageW(dialog, TDM_SET_PROGRESS_BAR_POS as u32, percent.min(100) as WPARAM, 0);
            }
            let megabytes = |bytes: u64| bytes as f64 / 1_048_576.0;
            let text = wide(&format!("{:.1} / {:.1} MB", megabytes(received), megabytes(total)));
            SendMessageW(dialog, TDM_UPDATE_ELEMENT_TEXT as u32, TDE_CONTENT as WPARAM, text.as_ptr() as LPARAM);
        }
    }
    0
}

fn install_update(hwnd: HWND, release: &Release) {
    if with_app(|app| app.installing_update) {
        return;
    }
    let job = Arc::new(DownloadJob {
        release: release.clone(),
        path: updater::update_folder().join(format!("Dokey-{}-Windows-Setup.exe", release.version)),
        error: Mutex::new(String::new()),
        received: AtomicU64::new(0),
        state: AtomicI32::new(0),
        cancel: AtomicBool::new(false),
    });
    let worker = job.clone();
    thread::spawn(move || {
        let mut progress = |received: u64, _total: u64| {
            worker.received.store(received, Ordering::Relaxed);
            !worker.cancel.load(Ordering::Relaxed)
        };
        let result = updater::download_installer(&worker.release, &worker.path, &mut progress);
        if let Err(error) = &result {
            *worker.error.lock().unwrap_or_else(PoisonError::into_inner) = error.clone();
        }
        worker.state.store(if result.is_ok() { 1 } else { -1 }, Ordering::SeqCst);
    });

    let title = wide(&format!("{}{}", tr("Đang tải Dokey ", "Dokey 내려받는 중: "), release.version));
    let (window_title, content) = (wide("Dokey"), wide("0.0 MB"));
    let footer = wide(tr(
        "Dokey kiểm tra mã SHA-256 rồi cài đè đúng chỗ cũ và tự mở lại.",
        "SHA-256을 확인한 뒤 같은 위치에 설치하고 다시 엽니다.",
    ));
    // SAFETY: all zeroes is a valid TASKDIALOGCONFIG; the strings and the job outlive the dialog.
    unsafe {
        let mut config: TASKDIALOGCONFIG = zeroed();
        config.cbSize = size_of::<TASKDIALOGCONFIG>() as u32;
        config.dwFlags = TDF_SHOW_PROGRESS_BAR | TDF_CALLBACK_TIMER | TDF_ALLOW_DIALOG_CANCELLATION;
        config.dwCommonButtons = TDCBF_CANCEL_BUTTON;
        config.pszWindowTitle = window_title.as_ptr();
        config.pszMainInstruction = title.as_ptr();
        config.pszContent = content.as_ptr();
        config.pszFooter = footer.as_ptr();
        config.pfCallback = Some(download_dialog_proc);
        config.lpCallbackData = Arc::as_ptr(&job) as isize;
        TaskDialogIndirect(&config, null_mut(), null_mut(), null_mut());
    }

    let state = job.state.load(Ordering::SeqCst);
    if state == 0 {
        job.cancel.store(true, Ordering::Relaxed); // cancelled by the user
        return;
    }
    let mut error = job.error.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if state == 1 {
        match updater::run_installer(&job.path) {
            Ok(()) => {
                // The installer closes this Dokey and starts the new one.
                with_app(|app| app.installing_update = true);
                return;
            }
            Err(reason) => error = reason,
        }
    }
    let text = format!(
        "{}{error}{}",
        tr("Chưa cập nhật được Dokey: ", "Dokey를 업데이트하지 못했습니다: "),
        tr(
            ".\nBản đang dùng vẫn giữ nguyên.\n\nMở trang phát hành để tải bằng tay?",
            ".\n현재 버전은 그대로 유지됩니다.\n\n릴리스 페이지를 열까요?",
        )
    );
    if ask(&text, MB_YESNO | MB_ICONWARNING) == IDYES {
        open_page(hwnd, &release.page);
    }
}

const BUTTON_UPDATE: i32 = 100;
const BUTTON_LATER: i32 = 101;
const BUTTON_SKIP: i32 = 102;

/// The update dialog for the release the last check found.
fn offer_update(hwnd: HWND) {
    let Some(release) = with_app(|app| app.update.clone()) else {
        check_for_updates(hwnd, true);
        return;
    };
    let can_install = !release.installer.is_empty();
    let instruction = wide(&format!("{}{}", tr("Đã có Dokey ", "새 버전: Dokey "), release.version));
    let content = wide(&format!(
        "{}{APP_VERSION}.\n\n{}",
        tr("Bạn đang dùng bản ", "현재 버전: "),
        if can_install {
            tr(
                "Dokey sẽ tự tải bản mới, kiểm tra mã SHA-256, cài đè đúng chỗ cũ rồi mở lại. \
                 Không cần tải hay cài bằng tay.",
                "Dokey가 새 버전을 내려받아 SHA-256을 확인하고, 같은 위치에 설치한 뒤 다시 엽니다. \
                 직접 내려받거나 설치할 필요가 없습니다.",
            )
        } else {
            tr(
                "Bản này chưa có bộ cài Windows. Mở trang phát hành để xem.",
                "이 버전에는 Windows 설치 파일이 없습니다. 릴리스 페이지를 확인하세요.",
            )
        }
    ));
    let update_label = wide(if can_install {
        tr("Cập nhật ngay", "지금 업데이트")
    } else {
        tr("Mở trang phát hành", "릴리스 페이지 열기")
    });
    let later_label = wide(tr("Để sau", "나중에"));
    let skip_label = wide(tr("Bỏ qua bản này", "이 버전 건너뛰기"));
    let buttons = [
        TASKDIALOG_BUTTON { nButtonID: BUTTON_UPDATE, pszButtonText: update_label.as_ptr() },
        TASKDIALOG_BUTTON { nButtonID: BUTTON_LATER, pszButtonText: later_label.as_ptr() },
        TASKDIALOG_BUTTON { nButtonID: BUTTON_SKIP, pszButtonText: skip_label.as_ptr() },
    ];
    let window_title = wide("Dokey");
    let notes = wide(&release.notes);
    let expanded = wide(tr("Ẩn ghi chú phát hành", "릴리스 노트 숨기기"));
    let collapsed = wide(tr("Có gì mới", "새로운 기능"));
    let mut pressed = 0;
    // SAFETY: all zeroes is a valid TASKDIALOGCONFIG; every string and the buttons outlive the dialog.
    let result = unsafe {
        let mut config: TASKDIALOGCONFIG = zeroed();
        config.cbSize = size_of::<TASKDIALOGCONFIG>() as u32;
        config.dwFlags = TDF_ALLOW_DIALOG_CANCELLATION | TDF_EXPANDED_BY_DEFAULT | TDF_EXPAND_FOOTER_AREA;
        config.pszWindowTitle = window_title.as_ptr();
        config.Anonymous1.pszMainIcon = TD_INFORMATION_ICON;
        config.pszMainInstruction = instruction.as_ptr();
        config.pszContent = content.as_ptr();
        if !release.notes.is_empty() {
            config.pszExpandedInformation = notes.as_ptr();
            config.pszExpandedControlText = expanded.as_ptr();
            config.pszCollapsedControlText = collapsed.as_ptr();
        }
        config.pButtons = buttons.as_ptr();
        config.cButtons = buttons.len() as u32;
        config.nDefaultButton = BUTTON_UPDATE;
        SetForegroundWindow(hwnd);
        TaskDialogIndirect(&config, &mut pressed, null_mut(), null_mut())
    };
    if result < 0 {
        return;
    }
    if pressed == BUTTON_UPDATE {
        if can_install {
            install_update(hwnd, &release);
        } else {
            open_page(hwnd, &release.page);
        }
    } else if pressed == BUTTON_SKIP {
        let current = settings::update(|s| {
            s.skipped_version = release.version.clone();
            s.clone()
        });
        registry::save(&current);
    }
}

fn on_update_checked(hwnd: HWND, interactive: bool, found: Option<Release>) {
    with_app(|app| app.checking_updates = false);
    if found.is_some() {
        let current = settings::update(|s| {
            s.last_update_check = now_seconds();
            s.clone()
        });
        registry::save(&current);
    }
    match found {
        Some(release) if is_newer_version(&release.version, APP_VERSION) => {
            let version = release.version.clone();
            let fresh = with_app(|app| {
                let fresh = !app.update.as_ref().is_some_and(|known| known.version == version);
                app.update = Some(release);
                fresh
            });
            panel::refresh();
            if interactive {
                offer_update(hwnd);
            } else if fresh && settings::get().skipped_version != version {
                show_balloon(
                    hwnd,
                    &format!("{}{version}", tr("Đã có Dokey ", "새 버전: Dokey ")),
                    tr(
                        "Bấm để xem có gì mới và cập nhật ngay trên máy.",
                        "클릭하면 새 기능을 보고 바로 업데이트할 수 있습니다.",
                    ),
                    true,
                );
            }
        }
        Some(_) if interactive => {
            let text = format!(
                "{}{APP_VERSION}.",
                tr("Bạn đang dùng bản mới nhất: Dokey ", "최신 버전을 사용하고 있습니다: Dokey ")
            );
            ask(&text, MB_OK | MB_ICONINFORMATION);
        }
        None if interactive => {
            ask(
                tr(
                    "Không kiểm tra được bản mới. Hãy kiểm tra kết nối mạng rồi thử lại.",
                    "새 버전을 확인할 수 없습니다. 네트워크를 확인한 뒤 다시 시도하세요.",
                ),
                MB_OK | MB_ICONWARNING,
            );
        }
        _ => {}
    }
}

/// `--download-update <folder>`: fetch the latest release, download and verify
/// its installer, write `<folder>\result.txt` and exit (used by CI).
fn download_update_test(folder: &str) -> i32 {
    let folder = PathBuf::from(folder);
    let found = updater::fetch_latest_release();
    let mut error = String::new();
    let mut ok = false;
    let release = found.clone().unwrap_or_default();
    match &found {
        None => error = "cannot read the latest release".into(),
        Some(release) => {
            let path = folder.join(format!("Dokey-{}-Windows-Setup.exe", release.version));
            match updater::download_installer(release, &path, &mut |_, _| true) {
                Ok(()) => ok = true,
                Err(reason) => error = reason,
            }
        }
    }
    let notes: String = release.notes.chars().take(200).collect();
    let report = format!(
        "\u{FEFF}version={}\nnewer={}\ninstaller={}\nsize={}\nsha256={}\nok={}\nerror={error}\nnotes={notes}\n",
        release.version,
        is_newer_version(&release.version, APP_VERSION) as u8,
        release.installer,
        release.size,
        release.sha256,
        ok as u8,
    );
    // The exit code already says whether it worked; the report is for the log.
    let _ = std::fs::write(folder.join("result.txt"), report);
    if ok {
        0
    } else {
        3
    }
}

// ---- control panel ---------------------------------------------------------------

/// "Google Chrome" for chrome.exe: the file description, else the file name.
fn app_name_of(pid: u32) -> String {
    let path = keyboard::exe_path_of(pid);
    if path.is_empty() {
        return String::new();
    }
    let wide_path = wide(&path);
    // SAFETY: the buffer has the size the API asked for; the pointers VerQueryValueW
    // returns point into it and are only used while it is alive.
    let description = unsafe {
        let mut handle = 0;
        let size = GetFileVersionInfoSizeW(wide_path.as_ptr(), &mut handle);
        let mut info = vec![0u8; size as usize];
        let mut translation: *mut c_void = null_mut();
        let mut length = 0u32;
        if size > 0
            && GetFileVersionInfoW(wide_path.as_ptr(), 0, size, info.as_mut_ptr().cast()) != 0
            && VerQueryValueW(
                info.as_ptr().cast(),
                wide("\\VarFileInfo\\Translation").as_ptr(),
                &mut translation,
                &mut length,
            ) != 0
            && length >= 4
        {
            let words = std::slice::from_raw_parts(translation as *const u16, 2);
            let query = wide(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", words[0], words[1]));
            let mut text: *mut c_void = null_mut();
            if VerQueryValueW(info.as_ptr().cast(), query.as_ptr(), &mut text, &mut length) != 0 && length > 1 {
                from_wide(std::slice::from_raw_parts(text as *const u16, length as usize))
            } else {
                String::new()
            }
        } else {
            String::new()
        }
    };
    if !description.trim().is_empty() {
        return description;
    }
    let file = path.rsplit('\\').next().unwrap_or(&path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_string()
}

/// Remembers the foreground application for the dashboard (not Dokey itself).
fn track_foreground_app() {
    let mut pid = 0;
    let mut class = [0u16; 64];
    // SAFETY: plain queries; the buffer size is passed.
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_null() || GetWindowThreadProcessId(foreground, &mut pid) == 0 || pid == GetCurrentProcessId() {
            return;
        }
        GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32);
    }
    let chromium = from_wide(&class).starts_with("Chrome_WidgetWin_");
    let known = with_app(|app| {
        app.app_chromium = chromium;
        pid == app.app_pid && !app.app_name.is_empty()
    });
    if known {
        return;
    }
    let (name, exe) = (app_name_of(pid), keyboard::exe_name_of(pid));
    with_app(|app| {
        app.app_pid = pid;
        app.app_name = name;
        app.app_exe = exe;
    });
}

fn panel_settings_changed() {
    apply(with_app(|app| app.main_window));
}

fn panel_status() -> PanelStatus {
    with_app(|app| PanelStatus {
        ime_active: app.ime_active,
        app_name: app.app_name.clone(),
        app_chromium: app.app_chromium,
        app_exe: app.app_exe.clone(),
        marked_words: keyboard::marked_word_count(),
        update_version: app.update.as_ref().map(|release| release.version.clone()).unwrap_or_default(),
    })
}

fn panel_check_updates() {
    offer_update(with_app(|app| app.main_window));
}

fn append(menu: HMENU, flags: u32, id: usize, label: &str) {
    // SAFETY: the label is NUL-terminated and copied by the menu.
    unsafe { AppendMenuW(menu, flags, id, wide(label).as_ptr()) };
}

fn separator(menu: HMENU) {
    // SAFETY: a separator has no label.
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) };
}

fn check(on: bool) -> u32 {
    MF_STRING | if on { MF_CHECKED } else { MF_UNCHECKED }
}

fn show_menu(hwnd: HWND, x: i32, y: i32) {
    let current = settings::get();
    let (update, app_name, app_exe) =
        with_app(|app| (app.update.as_ref().map(|r| r.version.clone()), app.app_name.clone(), app.app_exe.clone()));
    let korean = current.language == Language::Korean;
    // SAFETY: the menus are created and destroyed here; TrackPopupMenuEx runs its
    // own message loop, and no borrow of APP is held across it.
    unsafe {
        let menu = CreatePopupMenu();
        let hotkeys = CreatePopupMenu();
        if let Some(version) = update {
            let label = format!("⬆ {}{version}…", tr("Cập nhật lên Dokey ", "Dokey 업데이트: "));
            append(menu, MF_STRING, CMD_INSTALL_UPDATE as usize, &label);
        }
        append(menu, MF_STRING, CMD_PANEL as usize, tr("Mở bảng điều khiển", "제어판 열기"));
        SetMenuDefaultItem(menu, CMD_PANEL, 0);
        separator(menu);

        let toggle = format!(
            "{}\t{}",
            if korean {
                tr("Gõ tiếng Hàn", "한국어 입력")
            } else {
                tr("Gõ tiếng Việt", "베트남어 입력")
            },
            if current.hotkey == Hotkey::AltZ { "Alt+Z" } else { "Ctrl+Shift" }
        );
        append(menu, check(current.vietnamese), CMD_TOGGLE as usize, &toggle);
        separator(menu);
        append(menu, check(!korean), CMD_LANG_VIETNAMESE as usize, tr("Tiếng Việt", "베트남어 (Tiếng Việt)"));
        append(menu, check(korean), CMD_LANG_KOREAN as usize, tr("Tiếng Hàn (한국어, 두벌식)", "한국어 (두벌식)"));
        separator(menu);
        if !korean {
            // Vietnamese options
            let telex = current.method == InputMethod::Telex;
            append(menu, check(telex), CMD_TELEX as usize, tr("Kiểu gõ Telex", "Telex 입력"));
            append(menu, check(!telex), CMD_VNI as usize, tr("Kiểu gõ VNI", "VNI 입력"));
            separator(menu);
            append(menu, check(current.check_spelling), CMD_SPELLING as usize, tr("Kiểm tra chính tả", "맞춤법 검사"));
            append(
                menu,
                check(current.modern_tone),
                CMD_TONE_MODERN as usize,
                tr("Dấu kiểu mới (hoà, khoẻ, thuý)", "새 성조 위치 (hoà, khoẻ, thuý)"),
            );
            append(
                menu,
                check(!current.modern_tone),
                CMD_TONE_CLASSIC as usize,
                tr("Dấu kiểu cũ (hòa, khỏe, thúy)", "옛 성조 위치 (hòa, khỏe, thúy)"),
            );
            separator(menu);
        }
        append(hotkeys, check(current.hotkey == Hotkey::CtrlShift), CMD_HOTKEY_CTRL_SHIFT as usize, "Ctrl+Shift");
        append(hotkeys, check(current.hotkey == Hotkey::AltZ), CMD_HOTKEY_ALT_Z as usize, "Alt+Z");
        let hotkey_label = if korean {
            tr("Phím tắt chuyển Anh/Hàn", "한/영 전환 키")
        } else {
            tr("Phím tắt chuyển Anh/Việt", "전환 단축키")
        };
        append(menu, MF_POPUP, hotkeys as usize, hotkey_label);
        append(
            menu,
            check(registry::is_startup_enabled()),
            CMD_STARTUP as usize,
            tr("Khởi động cùng Windows", "Windows 시작 시 실행"),
        );
        if !app_exe.is_empty() {
            let label = if ui_korean() {
                format!("{app_name}에서 사용 안 함")
            } else {
                format!("Không gõ tiếng Việt trong {app_name}")
            };
            append(menu, check(current.is_excluded(&app_exe)), CMD_EXCLUDE as usize, &label);
        }
        separator(menu);
        append(menu, MF_STRING, CMD_CHECK_UPDATES as usize, tr("Kiểm tra cập nhật…", "업데이트 확인…"));
        append(menu, MF_STRING, CMD_ABOUT as usize, tr("Giới thiệu Dokey", "Dokey 정보"));
        append(menu, MF_STRING, CMD_EXIT as usize, tr("Thoát", "종료"));

        // Without this the menu does not close when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let align = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
        TrackPopupMenuEx(menu, TPM_RIGHTBUTTON | align, x, y, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu); // also destroys the submenu
    }
}

fn on_command(hwnd: HWND, id: u32) {
    match id {
        CMD_STARTUP => return registry::set_startup_enabled(!registry::is_startup_enabled()),
        CMD_PANEL => return panel::show(0),
        CMD_ABOUT => return panel::show(4),
        CMD_CHECK_UPDATES => return check_for_updates(hwnd, true),
        CMD_INSTALL_UPDATE => return offer_update(hwnd),
        CMD_EXIT => {
            // SAFETY: our own window.
            unsafe { DestroyWindow(hwnd) };
            return;
        }
        _ => {}
    }
    let app_exe = with_app(|app| app.app_exe.clone());
    let known = settings::update(|s| {
        match id {
            CMD_TOGGLE => s.vietnamese = !s.vietnamese,
            CMD_TELEX => s.method = InputMethod::Telex,
            CMD_VNI => s.method = InputMethod::Vni,
            CMD_SPELLING => s.check_spelling = !s.check_spelling,
            CMD_TONE_MODERN => s.modern_tone = true,
            CMD_TONE_CLASSIC => s.modern_tone = false,
            CMD_HOTKEY_CTRL_SHIFT => s.hotkey = Hotkey::CtrlShift,
            CMD_HOTKEY_ALT_Z => s.hotkey = Hotkey::AltZ,
            CMD_LANG_VIETNAMESE => (s.language, s.vietnamese) = (Language::Vietnamese, true),
            CMD_LANG_KOREAN => (s.language, s.vietnamese) = (Language::Korean, true),
            CMD_EXCLUDE => {
                let excluded = s.is_excluded(&app_exe);
                s.set_excluded(&app_exe, !excluded);
            }
            _ => return false,
        }
        true
    });
    if known {
        apply(hwnd);
    }
}

// ---- IME detection ---------------------------------------------------------------

/// Asks the focused window whether an East Asian (or Microsoft Vietnamese) IME
/// is open; Dokey stays out of the way while it is. SendMessageTimeout keeps a
/// hung application from freezing Dokey; the answer is cached per window.
fn check_ime(force: bool) {
    const LANG_CHINESE: usize = 0x04;
    const LANG_JAPANESE: usize = 0x11;
    const LANG_KOREAN: usize = 0x12;
    const LANG_VIETNAMESE: usize = 0x2A;
    // SAFETY: plain queries.
    let (foreground, layout, now) = unsafe {
        let foreground = GetForegroundWindow();
        (foreground, GetKeyboardLayout(GetWindowThreadProcessId(foreground, null_mut())), GetTickCount64())
    };
    let cached = with_app(|app| {
        !force && foreground == app.ime_window && layout == app.ime_layout && now - app.ime_checked_at < 3000
    });
    if cached {
        return;
    }
    let mut active = false;
    if matches!(layout as usize & 0x3FF, LANG_CHINESE | LANG_JAPANESE | LANG_KOREAN | LANG_VIETNAMESE) {
        let mut open = 0usize;
        // SAFETY: `open` outlives the call; the timeout keeps a hung application from blocking us.
        unsafe {
            let ime = ImmGetDefaultIMEWnd(foreground);
            if !ime.is_null()
                && SendMessageTimeoutW(
                    ime,
                    WM_IME_CONTROL,
                    IMC_GETOPENSTATUS,
                    0,
                    SMTO_ABORTIFHUNG | SMTO_BLOCK,
                    50,
                    &mut open,
                ) != 0
            {
                active = open != 0;
            }
        }
    }
    let changed = with_app(|app| {
        app.ime_window = foreground;
        app.ime_layout = layout;
        app.ime_checked_at = now;
        let changed = active != app.ime_result || force;
        if changed {
            app.ime_result = active;
            app.ime_active = active;
        }
        changed
    });
    if changed {
        keyboard::set_ime_active(active);
    }
}

// ---- window --------------------------------------------------------------------

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => {
            add_tray_icon(hwnd);
            // SAFETY: timers on our own window.
            unsafe {
                SetTimer(hwnd, IME_TIMER, IME_TIMER_MS, None);
                SetTimer(hwnd, UPDATE_TIMER, FIRST_UPDATE_CHECK_MS, None);
            }
        }
        WM_TRAY => match lparam as u32 & 0xFFFF {
            NIN_SELECT | NIN_KEYSELECT => on_command(hwnd, CMD_TOGGLE),
            WM_CONTEXTMENU => show_menu(hwnd, wparam as u16 as i16 as i32, (wparam >> 16) as u16 as i16 as i32),
            NIN_BALLOONUSERCLICK if with_app(|app| std::mem::take(&mut app.balloon_is_update)) => {
                offer_update(hwnd);
            }
            _ => {}
        },
        WM_COMMAND => on_command(hwnd, wparam as u32 & 0xFFFF),
        WM_DOKEY_TOGGLED => {
            let current = settings::update(|s| {
                s.vietnamese = wparam != 0;
                s.clone()
            });
            registry::save(&current);
            update_tray_icon(hwnd);
            panel::refresh();
        }
        WM_DOKEY_FOCUS => {
            check_ime(true);
            track_foreground_app();
        }
        WM_DOKEY_UNEXCLUDE => {
            // SAFETY: the message comes from keyboard.rs and is handled once.
            let exe = unsafe { keyboard::take_unexcluded(lparam) };
            let current = settings::update(|s| {
                if let Some(exe) = &exe {
                    s.set_excluded(exe, false);
                }
                s.clone()
            });
            registry::save(&current); // the input thread already has the change
            panel::refresh();
        }
        WM_DOKEY_SHOWPANEL => panel::show(0),
        WM_TIMER => {
            if wparam == IME_TIMER {
                check_ime(false);
            }
            if wparam == UPDATE_TIMER {
                // SAFETY: a timer on our own window.
                unsafe { SetTimer(hwnd, UPDATE_TIMER, UPDATE_CHECK_EVERY_MS, None) };
                check_for_updates(hwnd, false);
            }
        }
        WM_DOKEY_UPDATE_CHECKED => {
            let found = lparam as *mut Release;
            // SAFETY: the pointer was made by Box::into_raw in check_for_updates().
            let found = (!found.is_null()).then(|| *unsafe { Box::from_raw(found) });
            on_update_checked(hwnd, wparam != 0, found);
        }
        WM_SETTINGCHANGE | WM_DISPLAYCHANGE => {
            create_tray_icons();
            update_tray_icon(hwnd);
        }
        // SAFETY: our own window.
        WM_CLOSE => unsafe {
            DestroyWindow(hwnd);
        },
        WM_DESTROY => {
            // SAFETY: timers on our own window.
            unsafe {
                KillTimer(hwnd, IME_TIMER);
                KillTimer(hwnd, UPDATE_TIMER);
            }
            panel::shutdown();
            remove_tray_icon(hwnd);
            // SAFETY: ends the message loop of this thread.
            unsafe { PostQuitMessage(0) };
        }
        _ => {
            let taskbar_created = TASKBAR_CREATED.load(Ordering::Relaxed);
            if taskbar_created != 0 && msg == taskbar_created {
                add_tray_icon(hwnd); // Explorer restarted
                return 0;
            }
            // SAFETY: the default handling of a message for our own window.
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
    }
    0
}

/// The application. Returns the process exit code.
///
/// - `--self-test`: install and remove the hooks, then exit (used by CI).
/// - `--background`: start in the tray without opening the control panel (sign-in).
/// - `--render-panel <prefix>`: draw the control panel pages to PNG files and exit.
/// - `--updated`: started by the installer after an update (tray only, a notification).
/// - `--download-update <folder>`: download and verify the latest installer, then exit (CI).
/// - `--ui-lang ko|vi`: the language of the user interface (default: follows Windows).
pub fn run() -> i32 {
    let (mut self_test, mut background, mut updated) = (false, false, false);
    let (mut render_prefix, mut download_folder) = (None, None);
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--self-test" => self_test = true,
            "--background" => background = true,
            "--updated" => (background, updated) = (true, true),
            "--download-update" => download_folder = arguments.next(),
            "--render-panel" => render_prefix = arguments.next(),
            "--ui-lang" => set_ui_korean(arguments.next().as_deref() == Some("ko")),
            _ => {}
        }
    }

    settings::set(registry::load());
    if let Some(folder) = download_folder {
        return download_update_test(&folder);
    }
    if let Some(prefix) = render_prefix {
        if !panel::init(None) {
            return 2;
        }
        let result = panel::render_images(&prefix);
        panel::shutdown();
        return result;
    }

    // SAFETY: Win32 calls with valid, NUL-terminated strings; the window class
    // and the window live until the message loop ends.
    unsafe {
        let mutex = CreateMutexW(null(), 1, wide(MUTEX_NAME).as_ptr());
        let class_name = wide(WINDOW_CLASS);
        if GetLastError() == ERROR_ALREADY_EXISTS && !self_test {
            // Started again (Start menu, desktop icon): show the running Dokey's panel.
            let running = FindWindowW(class_name.as_ptr(), null());
            let mut pid = 0;
            if !running.is_null() && GetWindowThreadProcessId(running, &mut pid) != 0 {
                AllowSetForegroundWindow(pid);
                PostMessageW(running, WM_DOKEY_SHOWPANEL, 0, 0);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return 0;
        }

        TASKBAR_CREATED.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Ordering::Relaxed);
        create_tray_icons();

        let instance = GetModuleHandleW(null());
        let mut class: WNDCLASSEXW = zeroed();
        class.cbSize = size_of::<WNDCLASSEXW>() as u32;
        class.lpfnWndProc = Some(wnd_proc);
        class.hInstance = instance;
        class.hIcon = LoadIconW(instance, int_resource(IDI_DOKEY));
        class.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&class);
        // A hidden top-level window (not message-only) so the installer can find it.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            wide("Dokey").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return 1;
        }
        with_app(|app| app.main_window = hwnd);

        let current = settings::get();
        if self_test {
            let ok = keyboard::start(hwnd, &current);
            if ok {
                keyboard::stop();
            }
            DestroyWindow(hwnd);
            return if ok { 0 } else { 2 };
        }
        if !keyboard::start(hwnd, &current) {
            let text = tr(
                "Không cài được bộ bắt phím của Windows. Dokey sẽ thoát.",
                "Windows 키보드 후크를 설치할 수 없습니다. Dokey를 종료합니다.",
            );
            MessageBoxW(hwnd, wide(text).as_ptr(), wide("Dokey").as_ptr(), MB_OK | MB_ICONERROR);
            DestroyWindow(hwnd);
            return 1;
        }

        panel::init(Some(PanelCallbacks {
            settings_changed: panel_settings_changed,
            status: panel_status,
            check_updates: panel_check_updates,
        }));
        track_foreground_app();
        if !background {
            panel::show(0);
        }
        if updated {
            show_balloon(
                hwnd,
                &format!("{}{APP_VERSION}", tr("Đã cập nhật Dokey ", "Dokey 업데이트 완료: ")),
                tr(
                    "Dokey đang chạy bản mới. Cài đặt của bạn vẫn giữ nguyên.",
                    "새 버전이 실행 중입니다. 설정은 그대로 유지됩니다.",
                ),
                false,
            );
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        keyboard::stop();
        destroy_icons(with_app(|app| [app.icon_vietnamese, app.icon_korean, app.icon_english]));
        if !mutex.is_null() {
            ReleaseMutex(mutex);
            CloseHandle(mutex);
        }
    }
    0
}
