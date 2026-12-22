// Dokey for Windows - the control panel window.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// A violet gradient, an icon sidebar and frosted glass cards with glossy
// emblems. Everything is drawn with GDI+ at the monitor's DPI; there are no
// image resources.
//
// The panel reads the settings with `settings::get()`, changes them with
// `settings::update(..)` and then calls `PanelCallbacks::settings_changed`,
// which saves them and applies them to the keyboard hook and the tray icon.
//
// Everything here runs on the UI thread. The state lives in `PANEL`; it is
// only borrowed for a moment to copy values in or out, never across a Win32
// call that can run a window procedure again, and never across a callback.

use std::cell::RefCell;
use std::ffi::CStr;
use std::mem::{replace, size_of, transmute, zeroed};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use dokey_core::{InputMethod, Language};
use windows_sys::core::{BOOL, GUID};
use windows_sys::Win32::Foundation::{COLORREF, FARPROC, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, SelectObject, SetBkColor, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, FIXED_PITCH, FW_NORMAL, HBRUSH, HDC, HFONT, MONITORINFO,
    MONITOR_DEFAULTTOPRIMARY, OUT_TT_PRECIS, PAINTSTRUCT, SRCCOPY, VARIABLE_PITCH,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeIntersect, CombineModeReplace, CompositingQualityHighQuality, FillModeAlternate, FontStyleBold,
    FontStyleRegular, GdipAddPathArc, GdipAddPathBezier, GdipAddPathEllipse, GdipAddPathLine, GdipCloneStringFormat,
    GdipClosePathFigure, GdipCreateBitmapFromScan0, GdipCreateFont, GdipCreateFontFamilyFromName, GdipCreateFromHDC,
    GdipCreateLineBrush, GdipCreateLineBrushFromRectWithAngle, GdipCreatePath, GdipCreatePathGradientFromPath,
    GdipCreatePen1, GdipCreateRegion, GdipCreateSolidFill, GdipCreateStringFormat, GdipDeleteBrush, GdipDeleteFont,
    GdipDeleteFontFamily, GdipDeleteGraphics, GdipDeletePath, GdipDeletePen, GdipDeleteRegion, GdipDeleteStringFormat,
    GdipDisposeImage, GdipDrawEllipse, GdipDrawLine, GdipDrawLines, GdipDrawPath, GdipDrawString, GdipFillEllipse,
    GdipFillPath, GdipFillPolygon, GdipFillRectangle, GdipGetClip, GdipGetGenericFontFamilySansSerif,
    GdipGetImageEncoders, GdipGetImageEncodersSize, GdipGetImageGraphicsContext, GdipGetStringFormatFlags,
    GdipMeasureString, GdipSaveImageToFile, GdipScaleWorldTransform, GdipSetClipPath, GdipSetClipRegion,
    GdipSetCompositingQuality, GdipSetLinePresetBlend, GdipSetPathGradientCenterColor,
    GdipSetPathGradientSurroundColorsWithCount, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
    GdipSetPixelOffsetMode, GdipSetSmoothingMode, GdipSetStringFormatAlign, GdipSetStringFormatFlags,
    GdipSetStringFormatLineAlign, GdipSetStringFormatTrimming, GdipSetTextRenderingHint,
    GdipStringFormatGetGenericTypographic, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput, GpBitmap, GpBrush,
    GpFont, GpFontFamily, GpGraphics, GpLineGradient, GpPath, GpPathGradient, GpPen, GpRegion, GpSolidFill,
    GpStringFormat, ImageCodecInfo, LineCapRound, LineJoinRound, MatrixOrderPrepend, Ok as GDIPLUS_OK,
    PixelOffsetModeHalf, PointF, RectF, SmoothingModeAntiAlias, StringAlignment, StringAlignmentCenter,
    StringAlignmentFar, StringAlignmentNear, StringFormatFlagsLineLimit, StringFormatFlagsMeasureTrailingSpaces,
    StringFormatFlagsNoClip, StringFormatFlagsNoWrap, StringTrimmingEllipsisCharacter,
    TextRenderingHintAntiAliasGridFit, UnitPixel, UnitWorld, WrapModeTile,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETMARGINS, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetSystemMetrics,
    GetWindowTextLengthW, GetWindowTextW, IsIconic, KillTimer, LoadCursorW, LoadIconW, LoadImageW, RegisterClassExW,
    SendMessageW, SetCursor, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, CW_USEDEFAULT,
    EC_LEFTMARGIN, EC_RIGHTMARGIN, EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_NOHIDESEL,
    ES_WANTRETURN, HTCLIENT, IDC_ARROW, IDC_HAND, IMAGE_ICON, SM_CXSMICON, SM_CYSMICON, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNA, SW_SHOWNORMAL, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY,
    WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_SETCURSOR, WM_SETFONT,
    WM_TIMER, WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN, WS_EX_APPWINDOW, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_SYSMENU,
};

use crate::settings::{self, Hotkey, Settings};
use crate::util::{from_wide, int_resource, set_ui_korean, tr, ui_korean, wide, APP_VERSION, IDI_DOKEY};
use crate::{keyboard, registry};

/// What the dashboard shows besides the settings.
#[derive(Clone, Debug, Default)]
pub struct PanelStatus {
    /// A Chinese/Japanese/Korean IME is on: Dokey stands aside.
    pub ime_active: bool,
    /// The last application the user typed in.
    pub app_name: String,
    /// Chrome, Edge, Electron...
    pub app_chromium: bool,
    /// Its exe name ("chrome.exe").
    pub app_exe: String,
    /// Words Dokey added marks to since it started.
    pub marked_words: u32,
    /// A newer release Dokey found, empty when none.
    pub update_version: String,
}

/// Called on the UI thread, never while the panel holds a lock or a borrow.
#[derive(Clone, Copy)]
pub struct PanelCallbacks {
    /// The panel changed the shared settings: save and apply them.
    pub settings_changed: fn(),
    pub status: fn() -> PanelStatus,
    /// "Kiểm tra cập nhật": check, or offer the release already found.
    pub check_updates: fn(),
}

const PANEL_CLASS: &str = "DokeyPanelWindow";
// The client area in 96-DPI units.
const WIDTH: f32 = 860.0;
const HEIGHT: f32 = 500.0;
const SIDEBAR: f32 = 68.0;
const REFRESH_TIMER: usize = 1;
/// Saves the macro list shortly after the last edit.
const MACRO_SAVE_TIMER: usize = 2;
const REFRESH_MS: u32 = 1500;
const MACRO_SAVE_MS: u32 = 700;
/// The "slow machine" pause in Chromium windows.
const SLOW_PAUSE_MS: u32 = 30;
const PROJECT_PAGE: &str = "https://github.com/dhtoan/Dokey";

const PAGE_DASHBOARD: usize = 0;
const PAGE_TYPING: usize = 1;
const PAGE_QUICK: usize = 2;
const PAGE_APPS: usize = 3;
const PAGE_ABOUT: usize = 4;
const PAGE_COUNT: usize = 5;

fn title(page: usize) -> &'static str {
    match page {
        PAGE_DASHBOARD => tr("Bảng điều khiển", "제어판"),
        PAGE_TYPING => tr("Kiểu gõ", "입력 방식"),
        PAGE_QUICK => tr("Gõ nhanh", "빠른 입력"),
        PAGE_APPS => tr("Ứng dụng", "앱"),
        _ => tr("Giới thiệu", "정보"),
    }
}

/// What a click (or the mouse over it) means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hot {
    None,
    /// A sidebar icon, with its page.
    Page(usize),
    Mode,
    Orb,
    Telex,
    Vni,
    Spelling,
    Tone,
    CtrlShift,
    AltZ,
    Slow,
    Startup,
    Github,
    Macros,
    QuickTelex,
    EscUndo,
    ExcludeAdd,
    LangVietnamese,
    LangKorean,
    Updates,
    AutoUpdate,
    /// A chip of the excluded list, with its index.
    Excluded(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct HotArea {
    rect: Rect,
    id: Hot,
}

struct Panel {
    gdiplus_token: usize,
    callbacks: Option<PanelCallbacks>,
    window: HWND,
    /// The "Gõ thử" box on the dashboard.
    try_edit: HWND,
    try_font: HFONT,
    /// The macro list on the "Gõ nhanh" page.
    macro_edit: HWND,
    macro_font: HFONT,
    well_brush: HBRUSH,
    page: usize,
    hover: Hot,
    tracking_mouse: bool,
    /// In 96-DPI units, rebuilt by every paint.
    hot: Vec<HotArea>,
}

thread_local! {
    static PANEL: RefCell<Panel> = const {
        RefCell::new(Panel {
            gdiplus_token: 0,
            callbacks: None,
            window: null_mut(),
            try_edit: null_mut(),
            try_font: null_mut(),
            macro_edit: null_mut(),
            macro_font: null_mut(),
            well_brush: null_mut(),
            page: PAGE_DASHBOARD,
            hover: Hot::None,
            tracking_mouse: false,
            hot: Vec::new(),
        })
    };
}

/// A short look at the panel's state. `action` must not call Win32 or a callback.
fn with_panel<R>(action: impl FnOnce(&mut Panel) -> R) -> R {
    PANEL.with(|panel| action(&mut panel.borrow_mut()))
}

// ---- colours -----------------------------------------------------------------------

/// 0xAARRGGBB, as GDI+ wants it.
type Color = u32;

const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Color {
    ((alpha as u32) << 24) | ((red as u32) << 16) | ((green as u32) << 8) | blue as u32
}

const fn rgb(red: u8, green: u8, blue: u8) -> Color {
    rgba(red, green, blue, 255)
}

const fn white(alpha: u8) -> Color {
    rgba(255, 255, 255, alpha)
}

const fn with_alpha(color: Color, alpha: u8) -> Color {
    (color & 0x00FF_FFFF) | ((alpha as u32) << 24)
}

/// 0x00BBGGRR, as GDI wants it.
const fn colorref(red: u8, green: u8, blue: u8) -> COLORREF {
    red as u32 | ((green as u32) << 8) | ((blue as u32) << 16)
}

const WHITE: Color = white(255);
const BACKGROUND_TOP: Color = rgb(0x29, 0x10, 0x61);
const BACKGROUND_MIDDLE: Color = rgb(0x4F, 0x1C, 0x9E);
const BACKGROUND_BOTTOM: Color = rgb(0x73, 0x26, 0xB3);
const GLOW_PINK: Color = rgb(237, 77, 217);
const GLOW_BLUE: Color = rgb(77, 115, 255);
const ACCENT_START: Color = rgb(250, 92, 217);
const ACCENT_END: Color = rgb(153, 56, 242);
const SUCCESS: Color = rgb(0x61, 0xE6, 0x8C);
const WARNING: Color = rgb(255, 189, 89);
/// 62% white.
const SECONDARY: Color = white(158);
/// The "Gõ thử" well, also the edit boxes' background.
const WELL: Color = rgb(78, 37, 140);
const WELL_COLORREF: COLORREF = colorref(78, 37, 140);

// ---- geometry ----------------------------------------------------------------------

/// A rectangle in 96-DPI units.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn right(self) -> f32 {
        self.x + self.w
    }

    fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// Like GDI+'s `RectF::Contains`: the right and the bottom edge are outside.
    fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    fn raw(self) -> RectF {
        RectF { X: self.x, Y: self.y, Width: self.w, Height: self.h }
    }
}

fn pt(x: f32, y: f32) -> PointF {
    PointF { X: x, Y: y }
}

fn lerp(a: PointF, b: PointF, t: f32) -> PointF {
    pt(a.X + (b.X - a.X) * t, a.Y + (b.Y - a.Y) * t)
}

/// The page area: above the orb on the dashboard, down to the bottom elsewhere.
fn content_rect(page: usize) -> Rect {
    let top = 36.0;
    let bottom = if page == PAGE_DASHBOARD { HEIGHT - 106.0 } else { HEIGHT - 20.0 };
    Rect::new(SIDEBAR + 22.0, top, WIDTH - SIDEBAR - 22.0 - 24.0, bottom - top)
}

/// The "Gõ thử" card's dark well, where the live panel puts an edit box.
fn try_well() -> Rect {
    let c = content_rect(PAGE_DASHBOARD);
    Rect::new(c.x + 12.0, c.y + 112.0 + 12.0 + 92.0 + 12.0 + 34.0, c.w - 24.0, 46.0)
}

/// 9 px padding, title, detail, 9 px padding.
const ROW_HEIGHT: f32 = 48.0;

fn settings_card_rect(c: Rect, rows: usize) -> Rect {
    Rect::new(c.x, c.y + 88.0 + 12.0, c.w, rows as f32 * ROW_HEIGHT + 6.0)
}

/// The macro list's well on the "Gõ nhanh" page, where the live panel puts a multi-line edit box.
fn macro_well() -> Rect {
    let c = content_rect(PAGE_QUICK);
    Rect::new(c.x, settings_card_rect(c, 3).bottom() + 32.0, c.w, 118.0)
}

/// The topmost hot area at a point in 96-DPI units.
fn hit_test(hot: &[HotArea], x: f32, y: f32) -> Hot {
    hot.iter().rev().find(|area| area.rect.contains(x, y)).map_or(Hot::None, |area| area.id)
}

// ---- GDI+ objects ------------------------------------------------------------------
//
// Thin owners of the flat API's objects. A constructor that fails leaves a
// null pointer; GDI+ checks its arguments and refuses to draw with it.

struct Path(*mut GpPath);

impl Path {
    fn new() -> Path {
        let mut path = null_mut();
        // SAFETY: the out pointer is valid for the call.
        unsafe { GdipCreatePath(FillModeAlternate, &mut path) };
        Path(path)
    }

    fn arc(&self, x: f32, y: f32, width: f32, height: f32, start: f32, sweep: f32) {
        // SAFETY: the path is owned by `self` (or null, which GDI+ rejects).
        unsafe { GdipAddPathArc(self.0, x, y, width, height, start, sweep) };
    }

    fn bezier(&self, a: PointF, b: PointF, c: PointF, d: PointF) {
        // SAFETY: as in arc().
        unsafe { GdipAddPathBezier(self.0, a.X, a.Y, b.X, b.Y, c.X, c.Y, d.X, d.Y) };
    }

    fn line(&self, a: PointF, b: PointF) {
        // SAFETY: as in arc().
        unsafe { GdipAddPathLine(self.0, a.X, a.Y, b.X, b.Y) };
    }

    fn ellipse(&self, r: Rect) {
        // SAFETY: as in arc().
        unsafe { GdipAddPathEllipse(self.0, r.x, r.y, r.w, r.h) };
    }

    fn close(&self) {
        // SAFETY: as in arc().
        unsafe { GdipClosePathFigure(self.0) };
    }

    fn round_rect(r: Rect, radius: f32) -> Path {
        let path = Path::new();
        let d = (radius * 2.0).min(r.w.min(r.h));
        path.arc(r.x, r.y, d, d, 180.0, 90.0);
        path.arc(r.right() - d, r.y, d, d, 270.0, 90.0);
        path.arc(r.right() - d, r.bottom() - d, d, d, 0.0, 90.0);
        path.arc(r.x, r.bottom() - d, d, d, 90.0, 90.0);
        path.close();
        path
    }

    /// A polygon whose corners are rounded with Bézier curves `corner` long.
    fn rounded_polygon(points: &[PointF], corner: f32) -> Path {
        let path = Path::new();
        let n = points.len();
        for (i, &cur) in points.iter().enumerate() {
            let toward = |other: PointF| {
                let (dx, dy) = (other.X - cur.X, other.Y - cur.Y);
                let length = (dx * dx + dy * dy).sqrt();
                lerp(cur, other, if length > 0.0 { (corner / length).min(0.5) } else { 0.0 })
            };
            let (a, b) = (toward(points[(i + n - 1) % n]), toward(points[(i + 1) % n]));
            path.bezier(a, lerp(a, cur, 0.6), lerp(b, cur, 0.6), b); // GDI+ joins the edges with lines
        }
        path.close();
        path
    }

    fn shape(shape: Shape, r: Rect) -> Path {
        let (w, h) = (r.w, r.h);
        let (cx, cy) = (r.x + w / 2.0, r.y + h / 2.0);
        match shape {
            Shape::Circle => {
                let path = Path::new();
                path.ellipse(r);
                path
            }
            Shape::Squircle => Path::round_rect(r, w * 0.28),
            Shape::Hexagon => {
                // pointy top
                let radius = h / 2.0;
                let points: [PointF; 6] = std::array::from_fn(|i| {
                    let a = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::FRAC_PI_3;
                    pt(cx + a.cos() as f32 * radius, cy + a.sin() as f32 * radius)
                });
                Path::rounded_polygon(&points, w * 0.13)
            }
            Shape::Shield => {
                let (l, t, rt, b) = (r.x, r.y, r.right(), r.bottom());
                let path = Path::new();
                path.bezier(
                    pt(cx, t),
                    pt(cx + w * 0.22, t + h * 0.09),
                    pt(rt - w * 0.06, t + h * 0.10),
                    pt(rt, t + h * 0.14),
                );
                path.line(pt(rt, t + h * 0.14), pt(rt, t + h * 0.46));
                path.bezier(pt(rt, t + h * 0.46), pt(rt, t + h * 0.74), pt(cx + w * 0.22, t + h * 0.90), pt(cx, b));
                path.bezier(pt(cx, b), pt(cx - w * 0.22, t + h * 0.90), pt(l, t + h * 0.74), pt(l, t + h * 0.46));
                path.line(pt(l, t + h * 0.46), pt(l, t + h * 0.14));
                path.bezier(
                    pt(l, t + h * 0.14),
                    pt(l + w * 0.06, t + h * 0.10),
                    pt(cx - w * 0.22, t + h * 0.09),
                    pt(cx, t),
                );
                path.close();
                path
            }
        }
    }
}

impl Drop for Path {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by GdipCreatePath and not used after this.
            unsafe { GdipDeletePath(self.0) };
        }
    }
}

struct Brush(*mut GpBrush);

impl Brush {
    fn solid(color: Color) -> Brush {
        let mut brush: *mut GpSolidFill = null_mut();
        // SAFETY: the out pointer is valid for the call.
        unsafe { GdipCreateSolidFill(color, &mut brush) };
        Brush(brush.cast())
    }

    fn linear(from: PointF, to: PointF, start: Color, end: Color) -> Brush {
        let mut brush: *mut GpLineGradient = null_mut();
        // SAFETY: the points and the out pointer are valid for the call.
        unsafe { GdipCreateLineBrush(&from, &to, start, end, WrapModeTile, &mut brush) };
        Brush(brush.cast())
    }

    /// A gradient from `top` to `bottom` (y coordinates).
    fn vertical(top: f32, bottom: f32, start: Color, end: Color) -> Brush {
        Brush::linear(pt(0.0, top), pt(0.0, bottom), start, end)
    }

    /// The pink-to-violet gradient of the switches and buttons, across `r`.
    fn accent(r: Rect) -> Brush {
        Brush::linear(pt(r.x - 1.0, r.y), pt(r.right() + 1.0, r.bottom()), ACCENT_START, ACCENT_END)
    }

    /// The window background: three colours along a 55 degree slope.
    fn background(all: Rect) -> Brush {
        let mut brush: *mut GpLineGradient = null_mut();
        let colors = [BACKGROUND_TOP, BACKGROUND_MIDDLE, BACKGROUND_BOTTOM];
        let positions = [0.0f32, 0.55, 1.0];
        // SAFETY: the rectangle, the arrays (3 entries each) and the out pointer are valid for the calls.
        unsafe {
            GdipCreateLineBrushFromRectWithAngle(
                &all.raw(),
                BACKGROUND_TOP,
                BACKGROUND_BOTTOM,
                55.0,
                1,
                WrapModeTile,
                &mut brush,
            );
            GdipSetLinePresetBlend(brush, colors.as_ptr(), positions.as_ptr(), 3);
        }
        Brush(brush.cast())
    }

    /// `color` at `alpha` in the centre of `path`, fading out to its edge.
    fn glow(path: &Path, color: Color, alpha: u8) -> Brush {
        let mut brush: *mut GpPathGradient = null_mut();
        let surround = with_alpha(color, 0);
        let mut count = 1;
        // SAFETY: the path is alive; the colour, the count and the out pointer are valid for the calls.
        unsafe {
            GdipCreatePathGradientFromPath(path.0, &mut brush);
            GdipSetPathGradientCenterColor(brush, with_alpha(color, alpha));
            GdipSetPathGradientSurroundColorsWithCount(brush, &surround, &mut count);
        }
        Brush(brush.cast())
    }
}

impl Drop for Brush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by one of the constructors and not used after this.
            unsafe { GdipDeleteBrush(self.0) };
        }
    }
}

struct Pen(*mut GpPen);

impl Pen {
    fn new(color: Color, width: f32) -> Pen {
        let mut pen = null_mut();
        // SAFETY: the out pointer is valid for the call.
        unsafe { GdipCreatePen1(color, width, UnitWorld, &mut pen) };
        Pen(pen)
    }

    fn round_caps(self) -> Pen {
        // SAFETY: the pen is owned by `self` (or null, which GDI+ rejects).
        unsafe {
            GdipSetPenStartCap(self.0, LineCapRound);
            GdipSetPenEndCap(self.0, LineCapRound);
        }
        self
    }

    fn round_join(self) -> Pen {
        // SAFETY: as in round_caps().
        unsafe { GdipSetPenLineJoin(self.0, LineJoinRound) };
        self
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by GdipCreatePen1 and not used after this.
            unsafe { GdipDeletePen(self.0) };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Weight {
    Regular,
    Semibold,
    Bold,
    Mono,
}

// GDI+ has no font fallback: Segoe UI and Consolas have no Hangul, so Hangul
// is drawn with Malgun Gothic (Korean text never needs Vietnamese letters, and
// mixed lines are split into runs below).
fn is_hangul(c: char) -> bool {
    matches!(c, '\u{1100}'..='\u{11FF}' | '\u{3130}'..='\u{318F}' | '\u{AC00}'..='\u{D7A3}')
}

/// Splits text into runs of Hangul and of everything else; spaces and ASCII
/// punctuation join the run they are in.
fn hangul_runs(text: &str) -> Vec<(String, bool)> {
    let mut runs: Vec<(String, bool)> = Vec::new();
    for c in text.chars() {
        let neutral = c.is_ascii() && !c.is_ascii_alphanumeric();
        let hangul = is_hangul(c);
        let starts_run = match runs.last() {
            Some(run) => !neutral && run.1 != hangul,
            None => true,
        };
        if starts_run {
            // Trailing spaces are not measured reliably: they start the next run instead.
            let mut spaces = String::new();
            if let Some(run) = runs.last_mut() {
                while run.0.ends_with(' ') {
                    run.0.pop();
                    spaces.push(' ');
                }
            }
            runs.push((spaces, hangul));
        }
        if let Some(run) = runs.last_mut() {
            run.0.push(c);
        }
    }
    runs
}

struct Font {
    family: *mut GpFontFamily,
    /// The family is GDI+'s shared sans serif, not ours to delete.
    generic: bool,
    font: *mut GpFont,
}

impl Font {
    /// `size` in pixels (96-DPI units, scaled by the graphics).
    fn new(weight: Weight, hangul: bool, size: f32) -> Font {
        let name = match weight {
            _ if hangul => "Malgun Gothic",
            Weight::Semibold => "Segoe UI Semibold",
            Weight::Mono => "Consolas",
            _ => "Segoe UI",
        };
        let bold = weight == Weight::Bold || (hangul && weight == Weight::Semibold);
        let (mut family, mut font) = (null_mut(), null_mut());
        // SAFETY: the name is NUL-terminated and the out pointers are valid for the calls.
        let generic = unsafe {
            let missing = GdipCreateFontFamilyFromName(wide(name).as_ptr(), null_mut(), &mut family) != GDIPLUS_OK;
            if missing {
                family = null_mut();
                GdipGetGenericFontFamilySansSerif(&mut family);
            }
            GdipCreateFont(family, size, if bold { FontStyleBold } else { FontStyleRegular }, UnitPixel, &mut font);
            missing
        };
        Font { family, generic, font }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: both were created in new() and are not used after this.
        unsafe {
            if !self.font.is_null() {
                GdipDeleteFont(self.font);
            }
            if !self.family.is_null() && !self.generic {
                GdipDeleteFontFamily(self.family);
            }
        }
    }
}

struct Format(*mut GpStringFormat);

impl Format {
    fn new() -> Format {
        let mut format = null_mut();
        // SAFETY: the out pointer is valid for the call.
        unsafe { GdipCreateStringFormat(0, 0, &mut format) };
        Format(format)
    }

    /// A copy of GDI+'s typographic format: no padding around the text.
    fn typographic() -> Format {
        let (mut generic, mut format) = (null_mut(), null_mut());
        // SAFETY: the out pointers are valid; the generic format belongs to GDI+ and is only copied.
        unsafe {
            GdipStringFormatGetGenericTypographic(&mut generic);
            GdipCloneStringFormat(generic, &mut format);
        }
        Format(format)
    }

    fn flags(&self) -> i32 {
        let mut flags = 0;
        // SAFETY: the format is owned by `self` (or null, which GDI+ rejects); the out pointer is valid.
        unsafe { GdipGetStringFormatFlags(self.0, &mut flags) };
        flags
    }

    fn set_flags(&self, flags: i32) {
        // SAFETY: as in flags().
        unsafe { GdipSetStringFormatFlags(self.0, flags) };
    }

    fn set_alignment(&self, horizontal: StringAlignment) {
        // SAFETY: as in flags().
        unsafe { GdipSetStringFormatAlign(self.0, horizontal) };
    }

    fn set_line_alignment(&self, vertical: StringAlignment) {
        // SAFETY: as in flags().
        unsafe { GdipSetStringFormatLineAlign(self.0, vertical) };
    }

    fn set_ellipsis(&self) {
        // SAFETY: as in flags().
        unsafe { GdipSetStringFormatTrimming(self.0, StringTrimmingEllipsisCharacter) };
    }
}

impl Drop for Format {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by one of the constructors and not used after this.
            unsafe { GdipDeleteStringFormat(self.0) };
        }
    }
}

/// How a label is drawn in its box.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    weight: Weight,
    color: Color,
    horizontal: StringAlignment,
    vertical: StringAlignment,
    wrap: bool,
}

/// One line at the top left of the box.
const fn style(size: f32, weight: Weight, color: Color) -> Style {
    Style { size, weight, color, horizontal: StringAlignmentNear, vertical: StringAlignmentNear, wrap: false }
}

impl Style {
    /// Centred horizontally.
    const fn center(mut self) -> Style {
        self.horizontal = StringAlignmentCenter;
        self
    }

    /// Centred vertically.
    const fn middle(mut self) -> Style {
        self.vertical = StringAlignmentCenter;
        self
    }

    /// Several lines.
    const fn wrap(mut self) -> Style {
        self.wrap = true;
        self
    }
}

struct Graphics(*mut GpGraphics);

impl Graphics {
    fn from_dc(dc: HDC) -> Graphics {
        let mut graphics = null_mut();
        // SAFETY: the caller keeps the device context alive longer than the graphics.
        unsafe { GdipCreateFromHDC(dc, &mut graphics) };
        Graphics(graphics)
    }

    fn from_bitmap(bitmap: &Bitmap) -> Graphics {
        let mut graphics = null_mut();
        // SAFETY: the bitmap is alive; the callers drop the graphics before it.
        unsafe { GdipGetImageGraphicsContext(bitmap.0.cast(), &mut graphics) };
        Graphics(graphics)
    }

    fn scale(&self, scale: f32) {
        // SAFETY: the graphics is owned by `self` (or null, which GDI+ rejects).
        unsafe { GdipScaleWorldTransform(self.0, scale, scale, MatrixOrderPrepend) };
    }
}

impl Drop for Graphics {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by one of the constructors and not used after this.
            unsafe { GdipDeleteGraphics(self.0) };
        }
    }
}

/// 32 bits per pixel with alpha (gdipluspixelformats.h).
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

struct Bitmap(*mut GpBitmap);

impl Bitmap {
    fn new(width: i32, height: i32) -> Bitmap {
        let mut bitmap = null_mut();
        // SAFETY: no pixel buffer is passed: GDI+ allocates it; the out pointer is valid.
        unsafe { GdipCreateBitmapFromScan0(width, height, 0, PIXEL_FORMAT_32BPP_ARGB, null(), &mut bitmap) };
        Bitmap(bitmap)
    }

    fn save(&self, path: &str, encoder: &GUID) -> bool {
        // SAFETY: the bitmap is owned by `self`; the path is NUL-terminated and the encoder id is valid.
        unsafe { GdipSaveImageToFile(self.0.cast(), wide(path).as_ptr(), encoder, null()) == GDIPLUS_OK }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: created by GdipCreateBitmapFromScan0 and not used after this.
            unsafe { GdipDisposeImage(self.0.cast()) };
        }
    }
}

/// Puts the clip region back when dropped.
struct Clip {
    graphics: *mut GpGraphics,
    old: *mut GpRegion,
}

impl Drop for Clip {
    fn drop(&mut self) {
        // SAFETY: the graphics outlives the clip (see Canvas::clip); the region was created there.
        unsafe {
            GdipSetClipRegion(self.graphics, self.old, CombineModeReplace);
            if !self.old.is_null() {
                GdipDeleteRegion(self.old);
            }
        }
    }
}

// ---- emblems: glossy 3D badges drawn in code -----------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Circle,
    Hexagon,
    Shield,
    Squircle,
}

#[derive(Clone, Copy)]
enum Symbol {
    Text(&'static str),
    Check,
    Bolt,
    Keycap,
    Grid,
}

struct Emblem {
    shape: Shape,
    top: Color,
    bottom: Color,
    symbol: Symbol,
}

const MODE_ON: Emblem =
    Emblem { shape: Shape::Squircle, top: rgb(250, 115, 219), bottom: rgb(158, 41, 204), symbol: Symbol::Text("V") };
const MODE_KOREAN: Emblem =
    Emblem { shape: Shape::Squircle, top: rgb(110, 160, 255), bottom: rgb(40, 70, 200), symbol: Symbol::Text("한") };
const MODE_OFF: Emblem =
    Emblem { shape: Shape::Squircle, top: rgb(150, 160, 190), bottom: rgb(80, 85, 120), symbol: Symbol::Text("E") };
const READY: Emblem =
    Emblem { shape: Shape::Shield, top: rgb(102, 235, 158), bottom: rgb(13, 140, 102), symbol: Symbol::Check };
const PAUSED: Emblem =
    Emblem { shape: Shape::Shield, top: rgb(255, 199, 102), bottom: rgb(230, 102, 26), symbol: Symbol::Text("!") };
const METHOD: Emblem =
    Emblem { shape: Shape::Hexagon, top: rgb(255, 173, 102), bottom: rgb(217, 77, 51), symbol: Symbol::Keycap };
const APPS: Emblem =
    Emblem { shape: Shape::Hexagon, top: rgb(107, 158, 255), bottom: rgb(46, 64, 217), symbol: Symbol::Grid };
const COUNT: Emblem =
    Emblem { shape: Shape::Circle, top: rgb(89, 242, 230), bottom: rgb(13, 140, 179), symbol: Symbol::Bolt };
const ABOUT: Emblem =
    Emblem { shape: Shape::Squircle, top: rgb(250, 115, 219), bottom: rgb(115, 51, 242), symbol: Symbol::Text("đ") };
const APP_ICON: Emblem = Emblem {
    shape: Shape::Squircle,
    top: rgb(0xE8, 0x3A, 0x2F),
    bottom: rgb(0xB0, 0x1E, 0x17),
    symbol: Symbol::Text("Đ"),
};

// ---- drawing -----------------------------------------------------------------------

/// Everything one drawing of the panel depends on.
struct View<'a> {
    page: usize,
    hover: Hot,
    settings: &'a Settings,
    status: &'a PanelStatus,
    /// Dokey starts with Windows (only asked for on the apps page).
    startup: bool,
    /// The live panel has its edit boxes; a rendering to a file draws their text itself.
    has_try_edit: bool,
    has_macro_edit: bool,
}

/// A dashboard card: emblem on the left, then caption, value and status line.
struct Stat<'a> {
    caption: &'a str,
    value: &'a str,
    value_size: f32,
    status: &'a str,
    ok: bool,
    emblem: &'a Emblem,
    emblem_size: f32,
    id: Hot,
}

/// A settings row: title and detail.
type Row<'a> = (&'a str, &'a str);

fn hotkey_text(hotkey: Hotkey) -> &'static str {
    if hotkey == Hotkey::AltZ {
        "Alt+Z"
    } else {
        "Ctrl+Shift"
    }
}

fn try_placeholder(korean: bool) -> &'static str {
    if korean {
        tr(
            "Gõ thử tiếng Hàn ở đây, ví dụ: dkssudgktpdy → 안녕하세요",
            "여기에 입력해 보세요. 예: dkssudgktpdy → 안녕하세요",
        )
    } else {
        tr("Gõ thử ở đây, ví dụ: Vieetj Nam, dduowngf, Haxy…", "여기에 입력해 보세요. 예: Vieetj Nam, dduowngf, Haxy…")
    }
}

/// Draws in 96-DPI units (the caller scales the graphics) and collects the
/// clickable areas.
struct Canvas<'a> {
    graphics: *mut GpGraphics,
    view: &'a View<'a>,
    hot: Vec<HotArea>,
}

impl Canvas<'_> {
    // ---- primitives ----

    fn fill_path(&self, brush: &Brush, path: &Path) {
        // SAFETY: the graphics, the brush and the path are alive (or null, which GDI+ rejects).
        unsafe { GdipFillPath(self.graphics, brush.0, path.0) };
    }

    fn draw_path(&self, pen: &Pen, path: &Path) {
        // SAFETY: as in fill_path().
        unsafe { GdipDrawPath(self.graphics, pen.0, path.0) };
    }

    fn fill_ellipse(&self, brush: &Brush, r: Rect) {
        // SAFETY: as in fill_path().
        unsafe { GdipFillEllipse(self.graphics, brush.0, r.x, r.y, r.w, r.h) };
    }

    fn draw_ellipse(&self, pen: &Pen, r: Rect) {
        // SAFETY: as in fill_path().
        unsafe { GdipDrawEllipse(self.graphics, pen.0, r.x, r.y, r.w, r.h) };
    }

    fn fill_rect(&self, brush: &Brush, r: Rect) {
        // SAFETY: as in fill_path().
        unsafe { GdipFillRectangle(self.graphics, brush.0, r.x, r.y, r.w, r.h) };
    }

    fn fill_polygon(&self, brush: &Brush, points: &[PointF]) {
        // SAFETY: as in fill_path(); the count is the slice's length.
        unsafe { GdipFillPolygon(self.graphics, brush.0, points.as_ptr(), points.len() as i32, FillModeAlternate) };
    }

    fn draw_lines(&self, pen: &Pen, points: &[PointF]) {
        // SAFETY: as in fill_path(); the count is the slice's length.
        unsafe { GdipDrawLines(self.graphics, pen.0, points.as_ptr(), points.len() as i32) };
    }

    fn draw_line(&self, pen: &Pen, a: PointF, b: PointF) {
        // SAFETY: as in fill_path().
        unsafe { GdipDrawLine(self.graphics, pen.0, a.X, a.Y, b.X, b.Y) };
    }

    /// Draws inside `path` only, until the result is dropped.
    fn clip(&self, path: &Path) -> Clip {
        let mut old = null_mut();
        // SAFETY: the graphics and the path are alive; the region is owned by the Clip,
        // which the callers drop before the graphics.
        unsafe {
            GdipCreateRegion(&mut old);
            GdipGetClip(self.graphics, old);
            GdipSetClipPath(self.graphics, path.0, CombineModeIntersect);
        }
        Clip { graphics: self.graphics, old }
    }

    fn draw_string(&self, text: &str, font: &Font, r: Rect, format: &Format, brush: &Brush) {
        // SAFETY: the text is NUL-terminated (length -1); the other objects are alive.
        unsafe { GdipDrawString(self.graphics, wide(text).as_ptr(), -1, font.font, &r.raw(), format.0, brush.0) };
    }

    fn run_width(&self, text: &str, font: &Font) -> f32 {
        let format = Format::typographic();
        format.set_flags(format.flags() | StringFormatFlagsMeasureTrailingSpaces | StringFormatFlagsNoWrap);
        let (origin, mut bounds) = (Rect::new(0.0, 0.0, 0.0, 0.0).raw(), Rect::new(0.0, 0.0, 0.0, 0.0).raw());
        // SAFETY: the text is NUL-terminated (length -1); the rectangles and the objects are alive.
        unsafe {
            GdipMeasureString(
                self.graphics,
                wide(text).as_ptr(),
                -1,
                font.font,
                &origin,
                format.0,
                &mut bounds,
                null_mut(),
                null_mut(),
            );
        }
        bounds.Width
    }

    fn label(&self, text: &str, r: Rect, style: Style) {
        let brush = Brush::solid(style.color);
        let runs = hangul_runs(text);
        if runs.len() <= 1 || style.wrap {
            let hangul = runs.iter().any(|run| run.1);
            let font = Font::new(style.weight, hangul, style.size);
            let format = Format::new();
            format.set_alignment(style.horizontal);
            format.set_line_alignment(style.vertical);
            format.set_ellipsis();
            if !style.wrap {
                format.set_flags(StringFormatFlagsNoWrap);
            }
            self.draw_string(text, &font, r, &format, &brush);
            return;
        }
        // Mixed Hangul and Vietnamese on one line: draw run after run.
        let fonts: Vec<Font> = runs.iter().map(|run| Font::new(style.weight, run.1, style.size)).collect();
        let widths: Vec<f32> = runs.iter().zip(&fonts).map(|(run, font)| self.run_width(&run.0, font)).collect();
        let total: f32 = widths.iter().sum();
        let mut x = if style.horizontal == StringAlignmentCenter {
            r.x + (r.w - total) / 2.0
        } else if style.horizontal == StringAlignmentFar {
            r.right() - total
        } else {
            r.x
        };
        let format = Format::typographic();
        format.set_line_alignment(style.vertical);
        // GenericTypographic has LineLimit, which hides a line that does not fit the
        // box entirely: Malgun Gothic's line is taller than Segoe UI's.
        format.set_flags(
            (format.flags() & !StringFormatFlagsLineLimit)
                | StringFormatFlagsMeasureTrailingSpaces
                | StringFormatFlagsNoWrap
                | StringFormatFlagsNoClip,
        );
        for ((run, font), width) in runs.iter().zip(&fonts).zip(&widths) {
            let room = (width + 4.0).max(r.right() - x);
            self.draw_string(&run.0, font, Rect::new(x, r.y, room, r.h), &format, &brush);
            x += width;
        }
    }

    fn text_width(&self, text: &str, size: f32, weight: Weight) -> f32 {
        hangul_runs(text).iter().map(|run| self.run_width(&run.0, &Font::new(weight, run.1, size))).sum()
    }

    /// A soft round glow fading out to the edge of `r`.
    fn fill_glow(&self, r: Rect, color: Color, alpha: u8) {
        let ellipse = Path::new();
        ellipse.ellipse(r);
        self.fill_ellipse(&Brush::glow(&ellipse, color, alpha), r);
    }

    fn add_hot(&mut self, rect: Rect, id: Hot) {
        self.hot.push(HotArea { rect, id });
    }

    // ---- emblems ----

    fn symbol(&self, emblem: &Emblem, body: Rect, color: Color) {
        let (x, y, w, h) = (body.x, body.y, body.w, body.h);
        let at = |fx: f32, fy: f32| pt(x + w * fx, y + h * fy);
        match emblem.symbol {
            Symbol::Text(text) => {
                let size = h * if text.starts_with('!') { 0.56 } else { 0.58 };
                let lift = if emblem.shape == Shape::Shield { -h * 0.04 } else { 0.0 };
                self.label(text, Rect::new(x, y + lift, w, h), style(size, Weight::Bold, color).center().middle());
            }
            Symbol::Check => {
                let pen = Pen::new(color, w * 0.10).round_caps().round_join();
                self.draw_lines(&pen, &[at(0.30, 0.47), at(0.45, 0.62), at(0.71, 0.34)]);
            }
            Symbol::Bolt => {
                let points = [
                    at(0.56, 0.16),
                    at(0.30, 0.55),
                    at(0.48, 0.55),
                    at(0.43, 0.85),
                    at(0.71, 0.43),
                    at(0.53, 0.43),
                    at(0.60, 0.16),
                ];
                self.fill_polygon(&Brush::solid(color), &points);
            }
            Symbol::Keycap => {
                let key = Path::round_rect(Rect::new(x + w * 0.25, y + h * 0.31, w * 0.50, h * 0.38), w * 0.08);
                self.draw_path(&Pen::new(color, w * 0.055), &key);
                let text = style(h * 0.19, Weight::Bold, color).center().middle();
                self.label("Aa", Rect::new(x, y + h * 0.01, w, h), text);
            }
            Symbol::Grid => {
                let brush = Brush::solid(color);
                let (cell, gap) = (w * 0.19, w * 0.06);
                let (left, top) = (x + (w - cell * 2.0 - gap) / 2.0, y + (h - cell * 2.0 - gap) / 2.0);
                for i in 0..4 {
                    let (column, row) = ((i % 2) as f32, (i / 2) as f32);
                    let square = Rect::new(left + column * (cell + gap), top + row * (cell + gap), cell, cell);
                    self.fill_path(&brush, &Path::round_rect(square, cell * 0.28));
                }
            }
        }
    }

    /// Draws an emblem filling `area`: glow, gradient body, glossy cap, rim, symbol.
    /// Everything stays inside `area`, so nothing is clipped by the card.
    fn emblem(&self, emblem: &Emblem, area: Rect, glow: bool) {
        let inset = if glow { area.w * 0.08 } else { 0.0 };
        let body = Rect::new(area.x + inset, area.y + inset, area.w - inset * 2.0, area.h - inset * 2.0);
        if glow {
            self.fill_glow(area, emblem.bottom, 115);
        }

        let path = Path::shape(emblem.shape, body);
        // Vertical gradient: a slanted one would wrap around (tile) in the far corner.
        self.fill_path(&Brush::vertical(body.y - 1.0, body.bottom() + 1.0, emblem.top, emblem.bottom), &path);

        // Glossy cap over the upper half and a faint light from below.
        {
            let _clip = self.clip(&path);
            let cap = Rect::new(body.x - body.w * 0.18, body.y - body.h * 0.62, body.w * 1.36, body.h * 1.10);
            self.fill_ellipse(&Brush::vertical(cap.y, cap.bottom() + 1.0, white(66), white(4)), cap);
            let under = Rect::new(body.x + body.w * 0.1, body.y + body.h * 0.72, body.w * 0.8, body.h * 0.5);
            self.fill_glow(under, WHITE, 28);
        }

        self.draw_path(&Pen::new(white(71), (body.w * 0.016).max(1.0)), &path);

        // The symbol with a soft drop shadow.
        let shadow = Rect::new(body.x, body.y + body.h * 0.02, body.w, body.h);
        self.symbol(emblem, shadow, rgba(40, 0, 60, 70));
        self.symbol(emblem, body, WHITE);
    }

    // ---- controls ----

    fn card(&self, r: Rect, hover: bool) {
        let path = Path::round_rect(r, 16.0);
        self.fill_path(&Brush::solid(white(if hover { 28 } else { 18 })), &path);
        {
            let _clip = self.clip(&path);
            let sheen = Rect::new(r.x, r.y, r.w, r.h * 0.45);
            self.fill_rect(&Brush::vertical(sheen.y - 1.0, sheen.bottom() + 1.0, white(18), white(0)), sheen);
        }
        self.draw_path(&Pen::new(white(if hover { 52 } else { 28 }), 1.0), &path);
    }

    /// "✓ text" in green or "● text" in orange; the marks are drawn, not font glyphs.
    fn status(&self, x: f32, y: f32, width: f32, text: &str, ok: bool) {
        let color = if ok { SUCCESS } else { WARNING };
        if ok {
            let pen = Pen::new(color, 1.8).round_caps();
            self.draw_lines(&pen, &[pt(x + 1.0, y + 9.5), pt(x + 4.0, y + 12.5), pt(x + 10.0, y + 5.5)]);
        } else {
            self.fill_ellipse(&Brush::solid(color), Rect::new(x + 1.5, y + 5.5, 7.0, 7.0));
        }
        self.label(text, Rect::new(x + 18.0, y, width - 18.0, 18.0), style(12.0, Weight::Semibold, color).middle());
    }

    fn toggle(&mut self, right: f32, cy: f32, on: bool, id: Hot) {
        let r = Rect::new(right - 44.0, cy - 12.0, 44.0, 24.0);
        let track = Path::round_rect(r, 12.0);
        if on {
            self.fill_path(&Brush::accent(r), &track);
        } else {
            self.fill_path(&Brush::solid(white(if self.view.hover == id { 66 } else { 52 })), &track);
        }
        let knob = if on { r.right() - 22.0 } else { r.x + 2.0 };
        self.fill_ellipse(&Brush::solid(rgba(30, 0, 60, 60)), Rect::new(knob, r.y + 3.0, 20.0, 20.0));
        self.fill_ellipse(&Brush::solid(WHITE), Rect::new(knob, r.y + 2.0, 20.0, 20.0));
        self.add_hot(r, id);
    }

    /// A segmented choice; every option has its text and what a click on it means.
    fn pills(&mut self, right: f32, cy: f32, width: f32, options: &[(&str, Hot)], selected: usize) {
        let r = Rect::new(right - width, cy - 14.0, width, 28.0);
        self.fill_path(&Brush::solid(white(26)), &Path::round_rect(r, 14.0));
        let segment = (r.w - 4.0) / options.len() as f32;
        for (i, &(text, id)) in options.iter().enumerate() {
            let s = Rect::new(r.x + 2.0 + i as f32 * segment, r.y + 2.0, segment, r.h - 4.0);
            if i == selected {
                self.fill_path(&Brush::accent(s), &Path::round_rect(s, 12.0));
            } else if self.view.hover == id {
                self.fill_path(&Brush::solid(white(20)), &Path::round_rect(s, 12.0));
            }
            let color = if i == selected { WHITE } else { white(175) };
            self.label(text, s, style(12.5, Weight::Semibold, color).center().middle());
            self.add_hot(s, id);
        }
    }

    fn accent_button(&mut self, r: Rect, text: &str, id: Hot) {
        let path = Path::round_rect(r, r.h / 2.0);
        self.fill_path(&Brush::accent(r), &path);
        if self.view.hover == id {
            self.fill_path(&Brush::solid(white(30)), &path);
        }
        self.label(text, r, style(13.0, Weight::Semibold, WHITE).center().middle());
        self.add_hot(r, id);
    }

    /// The round on/off button at the bottom: glow, pulse ring, glossy body.
    fn orb(&mut self, area: Rect, on: bool) {
        let hover = self.view.hover == Hot::Orb;
        let (cx, cy) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        let glow = if on { ACCENT_START } else { rgb(170, 150, 220) };
        self.fill_glow(area, glow, if hover { 150 } else { 115 });
        let ring = Pen::new(white(if on { 95 } else { 55 }), 2.0);
        self.draw_ellipse(&ring, Rect::new(cx - 39.0, cy - 39.0, 78.0, 78.0));

        let body = Rect::new(cx - 32.0, cy - 32.0, 64.0, 64.0);
        let path = Path::new();
        path.ellipse(body);
        let (top, bottom) = if on { (ACCENT_START, ACCENT_END) } else { (rgb(140, 120, 190), rgb(80, 60, 130)) };
        self.fill_path(&Brush::vertical(body.y - 1.0, body.bottom() + 1.0, top, bottom), &path);
        {
            let _clip = self.clip(&path);
            let cap = Rect::new(body.x - 8.0, body.y - 40.0, body.w + 16.0, 70.0);
            self.fill_ellipse(&Brush::vertical(cap.y, cap.bottom() + 1.0, white(120), white(8)), cap);
        }
        self.draw_ellipse(&Pen::new(white(165), 1.6), body);
        let text = if on { tr("Tắt", "끄기") } else { tr("Bật", "켜기") };
        self.label(text, body, style(15.0, Weight::Semibold, WHITE).center().middle());
        self.add_hot(body, Hot::Orb);
    }

    // ---- sidebar ----

    fn sidebar_icon(&self, page: usize, r: Rect, color: Color) {
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let brush = Brush::solid(color);
        let pen = Pen::new(color, 1.7).round_join();
        match page {
            PAGE_DASHBOARD => {
                for i in 0..4 {
                    let (column, row) = ((i % 2) as f32, (i / 2) as f32);
                    let square = Rect::new(cx - 9.0 + column * 10.0, cy - 9.0 + row * 10.0, 8.0, 8.0);
                    self.fill_path(&brush, &Path::round_rect(square, 2.5));
                }
            }
            PAGE_TYPING => {
                self.draw_path(&pen, &Path::round_rect(Rect::new(cx - 10.0, cy - 7.0, 20.0, 14.0), 3.0));
                for i in 0..4 {
                    self.fill_rect(&brush, Rect::new(cx - 6.5 + i as f32 * 3.8, cy - 3.5, 2.0, 2.0));
                }
                self.fill_rect(&brush, Rect::new(cx - 5.0, cy + 2.0, 10.0, 1.8));
            }
            PAGE_QUICK => {
                let bolt = [
                    pt(cx + 1.5, cy - 10.0),
                    pt(cx - 6.5, cy + 1.5),
                    pt(cx - 0.5, cy + 1.5),
                    pt(cx - 2.0, cy + 10.0),
                    pt(cx + 6.5, cy - 2.0),
                    pt(cx + 0.5, cy - 2.0),
                    pt(cx + 2.5, cy - 10.0),
                ];
                self.fill_polygon(&brush, &bolt);
            }
            PAGE_APPS => {
                for i in 0..9 {
                    let (column, row) = ((i % 3) as f32, (i / 3) as f32);
                    self.fill_ellipse(&brush, Rect::new(cx - 8.5 + column * 6.5, cy - 8.5 + row * 6.5, 4.0, 4.0));
                }
            }
            PAGE_ABOUT => {
                self.draw_ellipse(&pen, Rect::new(cx - 9.0, cy - 9.0, 18.0, 18.0));
                self.fill_ellipse(&brush, Rect::new(cx - 1.2, cy - 5.2, 2.4, 2.4));
                self.fill_rect(&brush, Rect::new(cx - 0.9, cy - 1.5, 1.8, 6.5));
            }
            _ => {}
        }
    }

    fn sidebar(&mut self) {
        let bar = Rect::new(0.0, 0.0, SIDEBAR, HEIGHT);
        self.fill_rect(&Brush::vertical(-1.0, HEIGHT + 1.0, rgba(0, 0, 0, 56), rgba(0, 0, 0, 26)), bar);
        self.emblem(&APP_ICON, Rect::new((SIDEBAR - 34.0) / 2.0, 20.0, 34.0, 34.0), false);
        for page in 0..PAGE_COUNT {
            let r = Rect::new((SIDEBAR - 38.0) / 2.0, 82.0 + page as f32 * 46.0, 38.0, 38.0);
            let (selected, hover) = (page == self.view.page, self.view.hover == Hot::Page(page));
            if selected || hover {
                self.fill_path(&Brush::solid(white(if selected { 36 } else { 16 })), &Path::round_rect(r, 10.0));
            }
            let color = if selected { ACCENT_START } else { white(if hover { 230 } else { 185 }) };
            self.sidebar_icon(page, r, color);
            self.add_hot(r, Hot::Page(page));
        }
    }

    fn background(&self) {
        let all = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        self.fill_rect(&Brush::background(all), all);
        let (pink, blue) = (WIDTH * 0.45, WIDTH * 0.40);
        let glow = |cx: f32, cy: f32, radius: f32| Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0);
        self.fill_glow(glow(WIDTH * 0.85, HEIGHT * 0.85, pink), GLOW_PINK, 89);
        self.fill_glow(glow(WIDTH * 0.25, HEIGHT * 0.05, blue), GLOW_BLUE, 89);
    }

    // ---- pages ----

    fn stat_card(&mut self, r: Rect, stat: &Stat) {
        self.card(r, stat.id != Hot::None && self.view.hover == stat.id);
        let size = stat.emblem_size;
        self.emblem(stat.emblem, Rect::new(r.x + 10.0, r.y + (r.h - size) / 2.0, size, size), true);

        let x = r.x + 10.0 + size + 10.0;
        let width = r.right() - 14.0 - x;
        let (caption_height, value_height, status_height) = (17.0, (stat.value_size * 1.34).round(), 18.0);
        let mut y = r.y + (r.h - (caption_height + 2.0 + value_height + 4.0 + status_height)) / 2.0;
        let caption = style(12.0, Weight::Semibold, SECONDARY).middle();
        self.label(stat.caption, Rect::new(x, y, width, caption_height), caption);
        y += caption_height + 2.0;
        let value = style(stat.value_size, Weight::Bold, WHITE).middle();
        self.label(stat.value, Rect::new(x - 1.0, y, width + 1.0, value_height), value);
        y += value_height + 4.0;
        self.status(x, y, width, stat.status, stat.ok);
        if stat.id != Hot::None {
            self.add_hot(r, stat.id);
        }
    }

    fn dashboard(&mut self, c: Rect) {
        let (s, st) = (self.view.settings, self.view.status);
        let korean = s.language == Language::Korean;
        let state_width = (c.w - 12.0) / 2.25;
        let mode_width = c.w - 12.0 - state_width;
        let mode = Rect::new(c.x, c.y, mode_width, 112.0);
        let state = Rect::new(c.x + mode_width + 12.0, c.y, state_width, 112.0);
        let language = if korean { tr("Tiếng Hàn", "한국어") } else { tr("Tiếng Việt", "베트남어") };
        let switch = format!(
            "{}{}{}",
            if s.vietnamese { tr("Đang bật · ", "켜짐 · ") } else { tr("Đang tắt · ", "꺼짐 · ") },
            hotkey_text(s.hotkey),
            tr(" để chuyển", "로 전환")
        );
        self.stat_card(
            mode,
            &Stat {
                caption: tr("Chế độ gõ", "입력 모드"),
                value: if s.vietnamese { language } else { tr("Tiếng Anh", "영어") },
                value_size: 28.0,
                status: &switch,
                ok: s.vietnamese,
                emblem: match (s.vietnamese, korean) {
                    (false, _) => &MODE_OFF,
                    (true, true) => &MODE_KOREAN,
                    (true, false) => &MODE_ON,
                },
                emblem_size: 96.0,
                id: Hot::Mode,
            },
        );
        let excluded = if ui_korean() {
            format!("제외된 앱: {}", st.app_name)
        } else {
            format!("Không gõ tiếng Việt trong {}", st.app_name)
        };
        let (value, status, ok, emblem) = if s.is_excluded(&st.app_exe) {
            (tr("Tạm nghỉ", "일시 중지"), excluded.as_str(), false, &PAUSED)
        } else if st.ime_active {
            let why = tr("Bộ gõ Trung/Nhật/Hàn đang bật", "다른 입력기(중국어/일본어/한국어) 사용 중");
            (tr("Tạm nghỉ", "일시 중지"), why, false, &PAUSED)
        } else {
            let listening = tr("Dokey đang nghe bàn phím", "Dokey가 키보드를 듣고 있습니다");
            (tr("Sẵn sàng", "준비됨"), listening, true, &READY)
        };
        self.stat_card(
            state,
            &Stat {
                caption: tr("Trạng thái", "상태"),
                value,
                value_size: 22.0,
                status,
                ok,
                emblem,
                emblem_size: 80.0,
                id: Hot::None,
            },
        );

        let (w, y, h) = ((c.w - 24.0) / 3.0, c.y + 124.0, 92.0);
        let small = |caption, value, status, ok, emblem| Stat {
            caption,
            value,
            value_size: 19.0,
            status,
            ok,
            emblem,
            emblem_size: 60.0,
            id: Hot::None,
        };
        let method = if korean {
            small(tr("Kiểu gõ", "입력 방식"), "두벌식", tr("Theo vị trí phím", "키 위치 기준"), true, &METHOD)
        } else {
            small(
                tr("Kiểu gõ", "입력 방식"),
                if s.method == InputMethod::Vni { "VNI" } else { "Telex" },
                tr("Unicode dựng sẵn", "유니코드 완성형"),
                true,
                &METHOD,
            )
        };
        self.stat_card(Rect::new(c.x, y, w, h), &method);
        let app = if st.app_name.is_empty() {
            small(tr("Ứng dụng", "앱"), "—", tr("Chưa có", "없음"), false, &APPS)
        } else {
            let group = if st.app_chromium {
                tr("Nhóm: trình duyệt", "유형: 브라우저")
            } else {
                tr("Nhóm: ứng dụng thường", "유형: 일반 앱")
            };
            small(tr("Ứng dụng", "앱"), &st.app_name, group, true, &APPS)
        };
        self.stat_card(Rect::new(c.x + w + 12.0, y, w, h), &app);
        let count = format!("{}{}", st.marked_words, tr(" từ", "개"));
        let counted = if korean {
            tr("Đã ghép chữ", "조합한 단어")
        } else {
            tr("Đã thêm dấu", "성조를 붙인 단어")
        };
        let words = small(counted, &count, tr("từ lúc mở Dokey", "Dokey 실행 후"), true, &COUNT);
        self.stat_card(Rect::new(c.x + (w + 12.0) * 2.0, y, w, h), &words);

        let try_card = Rect::new(c.x, y + h + 12.0, c.w, 92.0);
        self.card(try_card, false);
        self.label(
            tr("Gõ thử", "입력 테스트"),
            Rect::new(try_card.x + 16.0, try_card.y + 10.0, 200.0, 20.0),
            style(12.0, Weight::Semibold, SECONDARY).middle(),
        );
        let well = try_well();
        self.fill_path(&Brush::solid(WELL), &Path::round_rect(well, 10.0));
        if !self.view.has_try_edit {
            // rendering to a file: no edit box, show its placeholder
            self.label(
                try_placeholder(korean),
                Rect::new(well.x + 14.0, well.y, well.w - 28.0, well.h),
                style(17.0, Weight::Regular, white(120)).middle(),
            );
        }
    }

    /// A page header: emblem on the left, big title and subtitle.
    fn hero(&self, r: Rect, title: &str, subtitle: &str, emblem: &Emblem) {
        self.card(r, false);
        let size = 80.0;
        self.emblem(emblem, Rect::new(r.x + 10.0, r.y + (r.h - size) / 2.0, size, size), true);
        let x = r.x + 10.0 + size + 12.0;
        let width = r.right() - x - 16.0;
        self.label(title, Rect::new(x, r.y + 16.0, width, 32.0), style(22.0, Weight::Bold, WHITE).middle());
        let secondary = style(13.0, Weight::Regular, SECONDARY).middle();
        self.label(subtitle, Rect::new(x + 1.0, r.y + 50.0, width, 20.0), secondary);
    }

    /// A glass card of rows; returns the vertical centre of each row for its control.
    fn settings_card<const N: usize>(&self, r: Rect, rows: [Row; N]) -> [f32; N] {
        self.card(r, false);
        let mut centres = [0.0; N];
        for (i, ((title, detail), centre)) in rows.iter().zip(&mut centres).enumerate() {
            let top = r.y + 3.0 + i as f32 * ROW_HEIGHT;
            if i > 0 {
                self.fill_rect(&Brush::solid(white(18)), Rect::new(r.x + 1.0, top, r.w - 2.0, 1.0));
            }
            let (x, width) = (r.x + 18.0, r.w - 280.0);
            self.label(title, Rect::new(x, top + 8.0, width, 19.0), style(13.0, Weight::Semibold, WHITE));
            self.label(detail, Rect::new(x, top + 26.0, width, 17.0), style(11.0, Weight::Regular, SECONDARY));
            *centre = top + ROW_HEIGHT / 2.0;
        }
        centres
    }

    fn typing_page(&mut self, c: Rect) {
        let s = self.view.settings;
        let korean = s.language == Language::Korean;
        self.hero(
            Rect::new(c.x, c.y, c.w, 88.0),
            tr("Kiểu gõ", "입력 방식"),
            tr("Chọn ngôn ngữ, cách gõ và cách Dokey xử lý chữ.", "언어와 입력 방식을 고르세요."),
            if korean { &MODE_KOREAN } else { &METHOD },
        );
        let language: Row = (
            tr("Ngôn ngữ", "언어"),
            tr("Tiếng Việt (Telex, VNI) hoặc tiếng Hàn (두벌식)", "베트남어(Telex, VNI) 또는 한국어(두벌식)"),
        );
        let languages = [(tr("Tiếng Việt", "베트남어"), Hot::LangVietnamese), ("한국어", Hot::LangKorean)];
        let hotkeys = [("Ctrl + Shift", Hot::CtrlShift), ("Alt + Z", Hot::AltZ)];
        let hotkey = usize::from(s.hotkey == Hotkey::AltZ);
        let secondary = style(12.0, Weight::Regular, SECONDARY).wrap();

        if korean {
            let card = settings_card_rect(c, 3);
            let y = self.settings_card(
                card,
                [
                    language,
                    (
                        tr("Bàn phím", "자판"),
                        tr(
                            "두벌식 (KS X 5002), đọc theo vị trí phím: gksrnr → 한국",
                            "두벌식 (KS X 5002), 키 위치 기준: gksrnr → 한국",
                        ),
                    ),
                    (
                        tr("Phím chuyển Anh/Hàn", "한/영 전환 키"),
                        tr(
                            "Dùng được ở mọi ứng dụng; phím 한/영 cũng chuyển được",
                            "모든 앱에서 사용 가능, 한/영 키도 사용 가능",
                        ),
                    ),
                ],
            );
            let right = card.right() - 18.0;
            self.pills(right, y[0], 200.0, &languages, 1);
            self.pills(right, y[2], 200.0, &hotkeys, hotkey);
            self.label(
                "dkssudgktpdy → 안녕하세요   ·   gksrnr → 한국   ·   rkatkgkqslek → 감사합니다   ·   dlTdjdy → 있어요",
                Rect::new(c.x + 2.0, card.bottom() + 12.0, c.w - 4.0, 20.0),
                style(13.0, Weight::Semibold, white(225)),
            );
            self.label(
                tr(
                    "Giữ bố cục bàn phím English (US) của Windows; không cần bật bộ gõ tiếng Hàn của Microsoft. \
                     Chữ hiện ra ngay, không có chữ đang ghép dở, nên bấm Enter không làm mất âm tiết cuối.",
                    "Windows 키보드는 영어(미국) 그대로 두세요. Microsoft 한국어 입력기는 켤 필요가 없습니다. \
                     조합 중인 글자 없이 바로 입력되므로 Enter를 눌러도 마지막 글자가 사라지지 않습니다.",
                ),
                Rect::new(c.x + 2.0, card.bottom() + 40.0, c.w - 4.0, 40.0),
                secondary,
            );
            return;
        }

        let card = settings_card_rect(c, 5);
        let y = self.settings_card(
            card,
            [
                language,
                (
                    tr("Kiểu gõ", "베트남어 입력 방식"),
                    tr("Gõ dấu bằng chữ cái (Telex) hoặc chữ số (VNI)", "문자(Telex) 또는 숫자(VNI)로 성조 입력"),
                ),
                (
                    tr("Kiểm tra chính tả", "맞춤법 검사"),
                    tr(
                        "Giữ nguyên từ không phải tiếng Việt: windows, chrome…",
                        "베트남어가 아닌 단어는 그대로: windows, chrome…",
                    ),
                ),
                (
                    tr("Đặt dấu kiểu mới", "새 성조 위치"),
                    tr("Bật: hoà, khoẻ, thuý · Tắt: hòa, khỏe, thúy", "켜기: hoà, khoẻ, thuý · 끄기: hòa, khỏe, thúy"),
                ),
                (tr("Phím chuyển Anh/Việt", "전환 단축키"), tr("Dùng được ở mọi ứng dụng", "모든 앱에서 사용 가능")),
            ],
        );
        let right = card.right() - 18.0;
        self.pills(right, y[0], 200.0, &languages, 0);
        let methods = [("Telex", Hot::Telex), ("VNI", Hot::Vni)];
        self.pills(right, y[1], 164.0, &methods, usize::from(s.method == InputMethod::Vni));
        self.toggle(right, y[2], s.check_spelling, Hot::Spelling);
        self.toggle(right, y[3], s.modern_tone, Hot::Tone);
        self.pills(right, y[4], 200.0, &hotkeys, hotkey);

        let examples = if s.method == InputMethod::Vni {
            "Ví dụ VNI:  Vie65t Nam → Việt Nam   ·   d9u7o7ng2 → đường   ·   1–5 = sắc huyền hỏi ngã nặng, \
             6 = mũ, 7 = móc, 8 = trăng, 9 = đ"
        } else {
            "Ví dụ Telex:  Vieetj Nam → Việt Nam   ·   dduowngf → đường   ·   s f r x j = sắc huyền hỏi ngã nặng, \
             aa ee oo = â ê ô, aw ow uw = ă ơ ư, dd = đ"
        };
        self.label(examples, Rect::new(c.x + 2.0, card.bottom() + 12.0, c.w - 4.0, 40.0), secondary);
    }

    fn quick_page(&mut self, c: Rect) {
        let s = self.view.settings;
        self.hero(
            Rect::new(c.x, c.y, c.w, 88.0),
            tr("Gõ nhanh", "빠른 입력"),
            if s.language == Language::Korean {
                tr("Các tính năng này dành cho tiếng Việt.", "이 기능은 베트남어 입력에 적용됩니다.")
            } else {
                tr("Gõ tắt, Quick Telex và hoàn tác bằng Esc.", "약어, Quick Telex, Esc로 되돌리기")
            },
            &COUNT,
        );
        let card = settings_card_rect(c, 3);
        let y = self.settings_card(
            card,
            [
                (
                    tr("Gõ tắt", "약어"),
                    tr(
                        "Gõ từ tắt rồi dấu cách: vn → Việt Nam, ko → không",
                        "약어 입력 후 스페이스: vn → Việt Nam, ko → không",
                    ),
                ),
                (
                    "Quick Telex",
                    tr(
                        "cc → ch, gg → gi, kk → kh, nn → ng, pp → ph, qq → qu, tt → th (đầu từ)",
                        "단어 첫머리: cc → ch, gg → gi, kk → kh, nn → ng, pp → ph, qq → qu, tt → th",
                    ),
                ),
                (
                    tr("Hoàn tác bằng Esc", "Esc로 되돌리기"),
                    tr(
                        "Bấm Esc khi đang gõ để trả từ về đúng phím đã gõ: tiếng → tieesng",
                        "입력 중 Esc: 입력한 키 그대로 되돌림 (tiếng → tieesng)",
                    ),
                ),
            ],
        );
        let right = card.right() - 18.0;
        self.toggle(right, y[0], s.macros_enabled, Hot::Macros);
        self.toggle(right, y[1], s.quick_telex, Hot::QuickTelex);
        self.toggle(right, y[2], s.esc_undo, Hot::EscUndo);

        let well = macro_well();
        self.label(
            tr(
                "Danh sách gõ tắt (mỗi dòng: từ tắt = nội dung; dòng bắt đầu bằng # là ghi chú)",
                "약어 목록 (한 줄에 하나씩: 약어 = 내용, #으로 시작하면 주석)",
            ),
            Rect::new(c.x + 2.0, well.y - 22.0, c.w - 4.0, 18.0),
            style(12.0, Weight::Semibold, SECONDARY),
        );
        self.fill_path(&Brush::solid(WELL), &Path::round_rect(well, 10.0));
        if !self.view.has_macro_edit {
            // rendering to a file: show the list itself
            self.label(
                &s.macros,
                Rect::new(well.x + 12.0, well.y + 8.0, well.w - 24.0, well.h - 16.0),
                style(13.0, Weight::Mono, white(225)).wrap(),
            );
        }
        self.label(
            tr(
                "Mẹo: gõ \"xin\", dấu cách rồi Backspace là quay lại sửa dấu từ đó (\"f\" ra \"xìn\"). \
                 Xoá phụ âm cuối thì dấu thanh tự về đúng chỗ.",
                "팁: 단어와 스페이스를 입력한 뒤 Backspace를 누르면 그 단어의 성조를 다시 고칠 수 있습니다.",
            ),
            Rect::new(c.x + 2.0, well.bottom() + 8.0, c.w - 4.0, 34.0),
            style(12.0, Weight::Regular, SECONDARY).wrap(),
        );
    }

    fn apps_page(&mut self, c: Rect) {
        let (s, st) = (self.view.settings, self.view.status);
        self.hero(
            Rect::new(c.x, c.y, c.w, 88.0),
            tr("Ứng dụng", "앱"),
            tr(
                "Dokey tự nhận biết trình duyệt, Electron và ứng dụng thường.",
                "Dokey는 브라우저, Electron, 일반 앱을 자동으로 구분합니다.",
            ),
            &APPS,
        );
        let card = settings_card_rect(c, 4);
        let y = self.settings_card(
            card,
            [
                (
                    tr("Tương thích máy chậm", "느린 PC 호환"),
                    tr(
                        "Nghỉ lâu hơn giữa phím xoá và chữ mới trong Chrome, Edge, Electron",
                        "Chrome, Edge, Electron에서 지우기와 새 글자 사이에 더 오래 대기",
                    ),
                ),
                (
                    tr("Khởi động cùng Windows", "Windows 시작 시 실행"),
                    tr("Tự chạy Dokey khi đăng nhập", "로그인할 때 Dokey 자동 실행"),
                ),
                (
                    tr("Tự kiểm tra bản mới", "새 버전 자동 확인"),
                    tr(
                        "Báo khi có bản phát hành mới, cập nhật ngay trên máy",
                        "새 버전이 나오면 알리고 바로 업데이트합니다",
                    ),
                ),
                (
                    tr("Ứng dụng loại trừ", "제외할 앱"),
                    tr(
                        "Luôn gõ tiếng Anh trong các ứng dụng này; bấm phím chuyển ở đó để bỏ loại trừ",
                        "이 앱에서는 항상 영어로 입력, 그 앱에서 전환 키를 누르면 해제",
                    ),
                ),
            ],
        );
        let right = card.right() - 18.0;
        self.toggle(right, y[0], s.chromium_pause_ms >= SLOW_PAUSE_MS, Hot::Slow);
        self.toggle(right, y[1], self.view.startup, Hot::Startup);
        self.toggle(right, y[2], s.auto_check_updates, Hot::AutoUpdate);
        if !st.app_exe.is_empty() && !s.is_excluded(&st.app_exe) {
            let text = format!("{}{}", tr("Thêm ", "추가: "), st.app_name);
            let width = (self.text_width(&text, 13.0, Weight::Semibold) + 32.0).min(220.0);
            self.accent_button(Rect::new(right - width, y[3] - 14.0, width, 28.0), &text, Hot::ExcludeAdd);
        }

        // The excluded apps as chips; clicking one removes it.
        let (mut x, top) = (c.x, card.bottom() + 10.0);
        if s.excluded_apps.is_empty() {
            self.label(
                tr("Chưa loại trừ ứng dụng nào.", "제외된 앱이 없습니다."),
                Rect::new(x + 2.0, top, c.w, 26.0),
                style(12.0, Weight::Regular, SECONDARY).middle(),
            );
        }
        for (i, exe) in s.excluded_apps.iter().enumerate() {
            let width = self.text_width(exe, 12.0, Weight::Semibold) + 40.0;
            if x + width > c.right() {
                break;
            }
            let chip = Rect::new(x, top, width, 26.0);
            let id = Hot::Excluded(i);
            let fill = Brush::solid(white(if self.view.hover == id { 46 } else { 26 }));
            self.fill_path(&fill, &Path::round_rect(chip, 13.0));
            let name = style(12.0, Weight::Semibold, white(235)).middle();
            self.label(exe, Rect::new(chip.x + 12.0, chip.y, width - 30.0, chip.h), name);
            let cross = Pen::new(white(200), 1.5);
            let (cx, cy) = (chip.right() - 14.0, chip.y + 13.0);
            self.draw_line(&cross, pt(cx - 3.5, cy - 3.5), pt(cx + 3.5, cy + 3.5));
            self.draw_line(&cross, pt(cx - 3.5, cy + 3.5), pt(cx + 3.5, cy - 3.5));
            self.add_hot(chip, id);
            x += width + 8.0;
        }

        let note = tr(
            "Trình duyệt và ứng dụng Electron (Chrome, Edge, Cốc Cốc, VS Code, Zalo…): Dokey nghỉ một chút giữa phím \
             xoá và chữ mới để trang web kịp xử lý. Google Docs, Sheets, Slides: Dokey gửi từng phím một. \
             Ứng dụng thường (Notepad, Word, Excel…): Dokey xoá và gõ chữ mới trong một lần gửi phím.",
            "브라우저와 Electron 앱(Chrome, Edge, Whale, VS Code, KakaoTalk 등): 지우기와 새 글자 사이에 잠시 기다려 \
             웹 페이지가 처리할 시간을 줍니다. Google Docs, Sheets, Slides: 한 번에 한 키씩 보냅니다. \
             일반 앱(메모장, Word, Excel 등): 지우기와 새 글자를 한 번에 보냅니다.",
        );
        let note_rect = Rect::new(c.x + 2.0, top + 38.0, c.w - 4.0, 54.0);
        self.label(note, note_rect, style(12.0, Weight::Regular, SECONDARY).wrap());
        if !st.app_name.is_empty() {
            let line = format!(
                "{}{}{}",
                tr("Ứng dụng vừa dùng: ", "최근 사용한 앱: "),
                st.app_name,
                if st.app_chromium {
                    tr(" (trình duyệt, Electron).", " (브라우저, Electron)")
                } else {
                    tr(" (ứng dụng thường).", " (일반 앱)")
                }
            );
            self.label(
                &line,
                Rect::new(c.x + 2.0, note_rect.bottom() + 6.0, c.w - 4.0, 20.0),
                style(12.0, Weight::Regular, SECONDARY),
            );
        }
    }

    fn about_page(&mut self, c: Rect) {
        let st = self.view.status;
        let cx = c.x + c.w / 2.0;
        self.emblem(&ABOUT, Rect::new(cx - 60.0, c.y + 6.0, 120.0, 120.0), true);
        let mut y = c.y + 130.0;
        self.label("Dokey", Rect::new(c.x, y, c.w, 42.0), style(30.0, Weight::Bold, WHITE).center());
        y += 42.0;
        let secondary = style(13.0, Weight::Regular, SECONDARY).center();
        let version = format!("{}{APP_VERSION}", tr("Phiên bản ", "버전 "));
        self.label(&version, Rect::new(c.x, y, c.w, 20.0), secondary);
        y += 30.0;
        self.label(
            tr(
                "Bộ gõ tiếng Việt và tiếng Hàn cho Windows, chạy trên lõi Dokey Core.\n\
                 Mỗi phím, Dokey dựng lại cả từ và kiểm tra chính tả với 3.964 âm tiết,\n\
                 nên gõ đúng ngay lần đầu và giữ nguyên các từ tiếng Anh.",
                "Dokey Core 기반의 Windows용 베트남어·한국어 입력기입니다.\n\
                 한국어는 두벌식 자판을 키 위치로 읽어 조합 중인 글자 없이 바로 입력합니다.\n\
                 어떤 키보드 배열에서도 동작합니다.",
            ),
            Rect::new(c.x + c.w * 0.1, y, c.w * 0.8, 64.0),
            secondary.wrap(),
        );
        y += 76.0;
        let update = if st.update_version.is_empty() {
            tr("Kiểm tra cập nhật", "업데이트 확인").to_string()
        } else {
            format!("{}{}", tr("Cập nhật lên ", "업데이트: "), st.update_version)
        };
        self.accent_button(Rect::new(cx - 226.0, y, 220.0, 32.0), &update, Hot::Updates);
        let project = tr("Trang dự án trên GitHub", "GitHub 프로젝트 페이지");
        self.accent_button(Rect::new(cx + 6.0, y, 220.0, 32.0), project, Hot::Github);
        y += 46.0;
        self.label(
            "© 2026 Do Huy Toan. All rights reserved.",
            Rect::new(c.x, y, c.w, 18.0),
            style(11.0, Weight::Regular, white(115)).center(),
        );
    }

    /// The whole panel.
    fn render(&mut self) {
        // SAFETY: the graphics is alive (or null, which GDI+ rejects).
        unsafe {
            GdipSetSmoothingMode(self.graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(self.graphics, PixelOffsetModeHalf);
            GdipSetTextRenderingHint(self.graphics, TextRenderingHintAntiAliasGridFit);
            GdipSetCompositingQuality(self.graphics, CompositingQualityHighQuality);
        }
        self.hot.clear();

        self.background();
        self.sidebar();
        let page = self.view.page;
        self.label(
            title(page),
            Rect::new(SIDEBAR, 6.0, WIDTH - SIDEBAR, 22.0),
            style(13.0, Weight::Semibold, white(217)).center().middle(),
        );
        let content = content_rect(page);
        match page {
            PAGE_DASHBOARD => self.dashboard(content),
            PAGE_TYPING => self.typing_page(content),
            PAGE_QUICK => self.quick_page(content),
            PAGE_APPS => self.apps_page(content),
            _ => self.about_page(content),
        }
        if page == PAGE_DASHBOARD {
            // the on/off orb lives on the dashboard only
            let cx = content.x + content.w / 2.0;
            self.orb(Rect::new(cx - 50.0, HEIGHT - 106.0, 100.0, 100.0), self.view.settings.vietnamese);
        }
    }
}

/// Draws the whole panel in 96-DPI units (the caller scales the graphics) and
/// returns its clickable areas.
fn render(graphics: &Graphics, view: &View) -> Vec<HotArea> {
    let mut canvas = Canvas { graphics: graphics.0, view, hot: Vec::new() };
    canvas.render();
    canvas.hot
}

// ---- window --------------------------------------------------------------------------

/// A function of user32.dll that the first releases of Windows 10 do not have.
fn user32_function(name: &CStr) -> FARPROC {
    // SAFETY: both names are NUL-terminated; a missing module or function gives None.
    unsafe { GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), name.as_ptr().cast()) }
}

fn dpi_of(hwnd: HWND) -> u32 {
    type GetDpiForWindow = unsafe extern "system" fn(HWND) -> u32;
    static FUNCTION: OnceLock<Option<GetDpiForWindow>> = OnceLock::new();
    let function = FUNCTION.get_or_init(|| {
        // SAFETY: user32's GetDpiForWindow has this signature.
        user32_function(c"GetDpiForWindow")
            .map(|found| unsafe { transmute::<unsafe extern "system" fn() -> isize, GetDpiForWindow>(found) })
    });
    // SAFETY: a call of GetDpiForWindow; any window handle is accepted.
    let dpi = function.map_or(96, |get| unsafe { get(hwnd) });
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

/// `MulDiv(value, dpi, 96)`: a length in 96-DPI units as physical pixels.
fn scaled(value: i32, dpi: u32) -> i32 {
    ((value as i64 * dpi as i64 + 48) / 96) as i32
}

/// The outer size of a window whose client area is the panel at `dpi`.
fn window_size_for(dpi: u32, style: u32, ex_style: u32) -> (i32, i32) {
    type AdjustWindowRectExForDpi = unsafe extern "system" fn(*mut RECT, u32, BOOL, u32, u32) -> BOOL;
    static FUNCTION: OnceLock<Option<AdjustWindowRectExForDpi>> = OnceLock::new();
    let function = FUNCTION.get_or_init(|| {
        // SAFETY: user32's AdjustWindowRectExForDpi has this signature.
        user32_function(c"AdjustWindowRectExForDpi")
            .map(|found| unsafe { transmute::<unsafe extern "system" fn() -> isize, AdjustWindowRectExForDpi>(found) })
    });
    let mut r = RECT { left: 0, top: 0, right: scaled(WIDTH as i32, dpi), bottom: scaled(HEIGHT as i32, dpi) };
    // SAFETY: the rectangle is valid for the call.
    unsafe {
        match function {
            Some(adjust) => adjust(&mut r, style, 0, ex_style, dpi),
            None => AdjustWindowRectEx(&mut r, style, 0, ex_style),
        };
    }
    (r.right - r.left, r.bottom - r.top)
}

/// The client coordinates of a mouse message (`GET_X_LPARAM`, `GET_Y_LPARAM`).
fn point_of(lparam: LPARAM) -> (i32, i32) {
    ((lparam & 0xFFFF) as u16 as i16 as i32, ((lparam >> 16) & 0xFFFF) as u16 as i16 as i32)
}

/// A point of the client area (physical pixels) in 96-DPI units.
fn panel_point(hwnd: HWND, x: i32, y: i32) -> (f32, f32) {
    let scale = dpi_of(hwnd) as f32 / 96.0;
    (x as f32 / scale, y as f32 / scale)
}

fn invalidate(hwnd: HWND) {
    // SAFETY: a null rectangle means the whole client area; an invalid handle is refused.
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

/// Shows the hint of the "Gõ thử" box, also while it has the focus.
fn set_cue_banner(try_edit: HWND) {
    let korean = settings::get().language == Language::Korean;
    let text = wide(try_placeholder(korean));
    // SAFETY: the text is NUL-terminated and copied by the edit box during the call.
    unsafe { SendMessageW(try_edit, EM_SETCUEBANNER, 1, text.as_ptr() as LPARAM) };
}

/// Saves and applies the settings the panel just changed.
fn changed() {
    if let Some(callbacks) = with_panel(|panel| panel.callbacks) {
        (callbacks.settings_changed)();
    }
    refresh();
}

/// Gives an edit box its font and its place (physical pixels), shown or hidden.
fn place_edit(edit: HWND, font: HFONT, (x, y, width, height): (i32, i32, i32, i32), visible: bool) {
    // SAFETY: messages and calls for our own child window; the font stays alive
    // until layout_edits() replaces it or the panel is destroyed.
    unsafe {
        SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
        SendMessageW(edit, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as WPARAM, 0);
        SetWindowPos(edit, null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
        ShowWindow(edit, if visible { SW_SHOWNA } else { SW_HIDE });
    }
}

fn delete_font(font: HFONT) {
    if !font.is_null() {
        // SAFETY: a font made by layout_edits() that no edit box uses any more.
        unsafe { DeleteObject(font) };
    }
}

/// Places the "Gõ thử" edit box in its well (physical pixels) and shows it on
/// the dashboard only; the same for the macro list on the "Gõ nhanh" page.
fn layout_edits(hwnd: HWND) {
    let (try_edit, macro_edit, page) = with_panel(|panel| (panel.try_edit, panel.macro_edit, panel.page));
    if try_edit.is_null() {
        return;
    }
    let scale = dpi_of(hwnd) as f32 / 96.0;
    let px = |value: f32| (value * scale).round() as i32;
    let create_font = |height: i32, pitch: u8, face: &str| {
        // SAFETY: the face name is NUL-terminated and copied by the call.
        unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_TT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                pitch as u32,
                wide(face).as_ptr(),
            )
        }
    };

    let font = create_font(px(17.0), VARIABLE_PITCH, "Segoe UI");
    let well = try_well();
    let text_height = 26.0;
    let place = (px(well.x + 14.0), px(well.y + (well.h - text_height) / 2.0), px(well.w - 28.0), px(text_height));
    place_edit(try_edit, font, place, page == PAGE_DASHBOARD);
    delete_font(with_panel(|panel| replace(&mut panel.try_font, font)));

    if macro_edit.is_null() {
        return;
    }
    let font = create_font(px(14.0), FIXED_PITCH, "Consolas");
    let well = macro_well();
    let place = (px(well.x + 12.0), px(well.y + 8.0), px(well.w - 24.0), px(well.h - 16.0));
    place_edit(macro_edit, font, place, page == PAGE_QUICK);
    delete_font(with_panel(|panel| replace(&mut panel.macro_font, font)));
}

/// The macro list as the edit box wants it ("\n" -> "\r\n").
fn to_edit_text(macros: &str) -> String {
    macros.replace('\n', "\r\n")
}

/// The edit box's text as the settings keep it ("\r\n" -> "\n").
fn from_edit_text(text: &str) -> String {
    text.replace('\r', "")
}

fn window_text(hwnd: HWND) -> String {
    // SAFETY: the buffer has room for the text and its NUL.
    unsafe {
        let length = GetWindowTextLengthW(hwnd).max(0);
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = GetWindowTextW(hwnd, buffer.as_mut_ptr(), length + 1).clamp(0, length);
        from_wide(&buffer[..copied as usize])
    }
}

/// Reads the macro edit box back into the settings.
fn save_macros() {
    let (macro_edit, callbacks) = with_panel(|panel| (panel.macro_edit, panel.callbacks));
    if macro_edit.is_null() {
        return;
    }
    let macros = from_edit_text(&window_text(macro_edit));
    let changed = settings::update(|s| {
        let changed = s.macros != macros;
        if changed {
            s.macros = macros;
        }
        changed
    });
    if changed {
        if let Some(callbacks) = callbacks {
            (callbacks.settings_changed)();
        }
    }
}

fn select_page(page: usize) {
    if with_panel(|panel| panel.page) == PAGE_QUICK && page != PAGE_QUICK {
        save_macros();
    }
    let (window, try_edit, macro_edit) = with_panel(|panel| {
        panel.page = page;
        (panel.window, panel.try_edit, panel.macro_edit)
    });
    if !window.is_null() {
        // SAFETY: plain calls; the focus moves to our own window.
        unsafe {
            let focus = GetFocus();
            if (page != PAGE_DASHBOARD && focus == try_edit) || (page != PAGE_QUICK && focus == macro_edit) {
                SetFocus(window);
            }
        }
        layout_edits(window);
    }
    refresh();
}

fn on_click(id: Hot) {
    let (window, callbacks) = with_panel(|panel| (panel.window, panel.callbacks));
    match id {
        Hot::None => return,
        Hot::Page(page) => return select_page(page),
        Hot::Startup => {
            registry::set_startup_enabled(!registry::is_startup_enabled());
            return refresh();
        }
        Hot::Github => {
            // SAFETY: the strings are NUL-terminated and outlive the call.
            unsafe {
                ShellExecuteW(
                    window,
                    wide("open").as_ptr(),
                    wide(PROJECT_PAGE).as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
            return;
        }
        Hot::Updates => {
            if let Some(callbacks) = callbacks {
                (callbacks.check_updates)();
            }
            return;
        }
        _ => {}
    }
    // Asked before the settings are locked: the callback reads them too.
    let app_exe = match (id, callbacks) {
        (Hot::ExcludeAdd, Some(callbacks)) => Some((callbacks.status)().app_exe),
        _ => None,
    };
    let known = settings::update(|s| {
        match id {
            Hot::Mode | Hot::Orb => s.vietnamese = !s.vietnamese,
            Hot::Telex => s.method = InputMethod::Telex,
            Hot::Vni => s.method = InputMethod::Vni,
            Hot::Spelling => s.check_spelling = !s.check_spelling,
            Hot::Tone => s.modern_tone = !s.modern_tone,
            Hot::CtrlShift => s.hotkey = Hotkey::CtrlShift,
            Hot::AltZ => s.hotkey = Hotkey::AltZ,
            Hot::Slow => {
                s.chromium_pause_ms = if s.chromium_pause_ms >= SLOW_PAUSE_MS {
                    Settings::default().chromium_pause_ms
                } else {
                    SLOW_PAUSE_MS
                };
            }
            Hot::AutoUpdate => s.auto_check_updates = !s.auto_check_updates,
            Hot::LangVietnamese => (s.language, s.vietnamese) = (Language::Vietnamese, true),
            Hot::LangKorean => (s.language, s.vietnamese) = (Language::Korean, true),
            Hot::Macros => s.macros_enabled = !s.macros_enabled,
            Hot::QuickTelex => s.quick_telex = !s.quick_telex,
            Hot::EscUndo => s.esc_undo = !s.esc_undo,
            Hot::ExcludeAdd => {
                if let Some(exe) = &app_exe {
                    s.set_excluded(exe, true);
                }
            }
            Hot::Excluded(index) if index < s.excluded_apps.len() => {
                s.excluded_apps.remove(index);
            }
            _ => return false,
        }
        true
    });
    if known {
        changed();
    }
}

fn paint(hwnd: HWND) {
    let (callbacks, page, hover, has_try_edit, has_macro_edit) = with_panel(|panel| {
        (panel.callbacks, panel.page, panel.hover, !panel.try_edit.is_null(), !panel.macro_edit.is_null())
    });
    let status = callbacks.map(|callbacks| (callbacks.status)()).unwrap_or_default();
    let current = settings::get();
    let view = View {
        page,
        hover,
        settings: &current,
        status: &status,
        startup: page == PAGE_APPS && registry::is_startup_enabled(),
        has_try_edit,
        has_macro_edit,
    };
    let scale = dpi_of(hwnd) as f32 / 96.0;
    let mut hot = None;
    // SAFETY: GDI calls on our own window; every object made here is released
    // before returning, and the graphics is dropped before its device context.
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut client: RECT = zeroed();
        GetClientRect(hwnd, &mut client);
        let (width, height) = (client.right, client.bottom);
        if width > 0 && height > 0 {
            let memory = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, width, height);
            let old = SelectObject(memory, bitmap);
            {
                let graphics = Graphics::from_dc(memory);
                graphics.scale(scale);
                hot = Some(render(&graphics, &view));
            }
            BitBlt(dc, 0, 0, width, height, memory, 0, 0, SRCCOPY);
            SelectObject(memory, old);
            DeleteObject(bitmap);
            DeleteDC(memory);
        }
        EndPaint(hwnd, &ps);
    }
    if let Some(hot) = hot {
        with_panel(|panel| panel.hot = hot);
    }
}

fn on_create(hwnd: HWND) {
    // SAFETY: calls for the window being created; the attribute values and the
    // strings outlive the calls that read them.
    let (try_edit, macro_edit) = unsafe {
        // Dark title bar in the background's colour (Windows 11; ignored elsewhere).
        let dark: BOOL = 1;
        let (caption, text) = (colorref(0x29, 0x10, 0x61), colorref(255, 255, 255));
        let attribute = |id: i32, value: *const u32| DwmSetWindowAttribute(hwnd, id as u32, value.cast(), 4);
        attribute(DWMWA_USE_IMMERSIVE_DARK_MODE, (&dark as *const BOOL).cast());
        attribute(DWMWA_CAPTION_COLOR, &caption);
        attribute(DWMWA_TEXT_COLOR, &text);
        SetTimer(hwnd, REFRESH_TIMER, REFRESH_MS, None);

        let instance = GetModuleHandleW(null());
        let (class, empty) = (wide("EDIT"), wide(""));
        let create = |style: u32| {
            CreateWindowExW(0, class.as_ptr(), empty.as_ptr(), style, 0, 0, 10, 10, hwnd, null_mut(), instance, null())
        };
        // "Gõ thử": a plain edit box, so Dokey types into it with Backspace like any normal app.
        let try_edit = create(WS_CHILD | ES_AUTOHSCROLL as u32);
        // The macro list, edited in place and saved shortly after each change.
        let macro_edit = create(WS_CHILD | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN | ES_NOHIDESEL) as u32);
        (try_edit, macro_edit)
    };
    with_panel(|panel| (panel.try_edit, panel.macro_edit) = (try_edit, macro_edit));
    if !try_edit.is_null() {
        set_cue_banner(try_edit);
    }
    if !macro_edit.is_null() {
        let macros = wide(&to_edit_text(&settings::get().macros));
        // SAFETY: the text is NUL-terminated and copied by the edit box.
        unsafe { SetWindowTextW(macro_edit, macros.as_ptr()) };
        keyboard::set_macro_editor(macro_edit);
    }
    layout_edits(hwnd);
}

fn on_destroy(hwnd: HWND) {
    // SAFETY: timers on our own window.
    unsafe {
        KillTimer(hwnd, REFRESH_TIMER);
        KillTimer(hwnd, MACRO_SAVE_TIMER);
    }
    save_macros(); // the children still exist during WM_DESTROY
    keyboard::set_macro_editor(null_mut());
    let (try_font, macro_font) = with_panel(|panel| {
        panel.try_edit = null_mut(); // destroyed with their parent
        panel.macro_edit = null_mut();
        panel.window = null_mut();
        panel.hover = Hot::None;
        panel.tracking_mouse = false;
        (replace(&mut panel.try_font, null_mut()), replace(&mut panel.macro_font, null_mut()))
    });
    delete_font(try_font);
    delete_font(macro_font);
}

unsafe extern "system" fn panel_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_CREATE => on_create(hwnd),
        WM_COMMAND => {
            let macro_edit = with_panel(|panel| panel.macro_edit);
            if !macro_edit.is_null() && lparam as HWND == macro_edit && (wparam >> 16) & 0xFFFF == EN_CHANGE as usize {
                // SAFETY: a timer on our own window.
                unsafe { SetTimer(hwnd, MACRO_SAVE_TIMER, MACRO_SAVE_MS, None) };
            }
        }
        WM_CTLCOLOREDIT => {
            let (try_edit, macro_edit, brush) =
                with_panel(|panel| (panel.try_edit, panel.macro_edit, panel.well_brush));
            let edit = lparam as HWND;
            if edit.is_null() || (edit != try_edit && edit != macro_edit) {
                // SAFETY: the default handling of a message for our own window.
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            // SAFETY: wParam is the edit box's device context for this message.
            unsafe {
                SetTextColor(wparam as HDC, colorref(255, 255, 255));
                SetBkColor(wparam as HDC, WELL_COLORREF);
            }
            return brush as LRESULT;
        }
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE => {
            if !with_panel(|panel| panel.tracking_mouse) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                // SAFETY: `track` is a complete TRACKMOUSEEVENT.
                let tracking = unsafe { TrackMouseEvent(&mut track) } != 0;
                with_panel(|panel| panel.tracking_mouse = tracking);
            }
            let (x, y) = point_of(lparam);
            let (x, y) = panel_point(hwnd, x, y);
            let moved = with_panel(|panel| {
                let hot = hit_test(&panel.hot, x, y);
                replace(&mut panel.hover, hot) != hot
            });
            if moved {
                invalidate(hwnd);
            }
        }
        WM_MOUSELEAVE => {
            let left = with_panel(|panel| {
                panel.tracking_mouse = false;
                replace(&mut panel.hover, Hot::None) != Hot::None
            });
            if left {
                invalidate(hwnd);
            }
        }
        WM_SETCURSOR => {
            if lparam as u32 & 0xFFFF != HTCLIENT || with_panel(|panel| panel.hover) == Hot::None {
                // SAFETY: the default handling of a message for our own window.
                return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
            }
            // SAFETY: a system cursor; nothing to release.
            unsafe { SetCursor(LoadCursorW(null_mut(), IDC_HAND)) };
            return 1;
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point_of(lparam);
            let (x, y) = panel_point(hwnd, x, y);
            let (page, try_edit, macro_edit) = with_panel(|panel| (panel.page, panel.try_edit, panel.macro_edit));
            let mut target = hwnd;
            if page == PAGE_DASHBOARD && !try_edit.is_null() && try_well().contains(x, y) {
                target = try_edit;
            }
            if page == PAGE_QUICK && !macro_edit.is_null() && macro_well().contains(x, y) {
                target = macro_edit;
            }
            // SAFETY: the focus goes to our own window or one of its edit boxes.
            unsafe { SetFocus(target) };
            let hot = with_panel(|panel| hit_test(&panel.hot, x, y));
            if hot != Hot::None {
                on_click(hot);
            }
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE as WPARAM {
                // SAFETY: our own window.
                unsafe { DestroyWindow(hwnd) };
            }
        }
        WM_TIMER => {
            // SAFETY: a query and a timer of our own window.
            if wparam == REFRESH_TIMER && unsafe { IsIconic(hwnd) } == 0 {
                invalidate(hwnd);
            }
            if wparam == MACRO_SAVE_TIMER {
                // SAFETY: as above.
                unsafe { KillTimer(hwnd, MACRO_SAVE_TIMER) };
                save_macros();
            }
        }
        WM_DPICHANGED => {
            // SAFETY: lParam points to the rectangle Windows suggests for the new DPI.
            unsafe {
                let r = &*(lparam as *const RECT);
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(hwnd, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, flags);
            }
            layout_edits(hwnd);
            invalidate(hwnd);
        }
        WM_DESTROY => on_destroy(hwnd),
        // SAFETY: the default handling of a message for our own window.
        _ => return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
    0
}

/// The class id of the GDI+ image encoder for a MIME type.
fn encoder_for(mime: &str) -> Option<GUID> {
    let mime = wide(mime);
    let (mut count, mut size) = (0u32, 0u32);
    // SAFETY: GDI+ fills `size` bytes with `count` records followed by their strings;
    // the buffer is that large and aligned for the records, and outlives their use.
    unsafe {
        if GdipGetImageEncodersSize(&mut count, &mut size) != GDIPLUS_OK || size == 0 {
            return None;
        }
        let mut buffer = vec![0u64; (size as usize).div_ceil(size_of::<u64>())];
        let codecs = buffer.as_mut_ptr().cast::<ImageCodecInfo>();
        if GdipGetImageEncoders(count, size, codecs) != GDIPLUS_OK {
            return None;
        }
        for i in 0..count as usize {
            let codec = &*codecs.add(i);
            // The MIME type is NUL-terminated: the comparison stops at the first difference.
            if !codec.MimeType.is_null() && (0..mime.len()).all(|at| *codec.MimeType.add(at) == mime[at]) {
                return Some(codec.Clsid);
            }
        }
    }
    None
}

/// Starts GDI+ and registers the window class. `None`: only for `render_images`.
pub fn init(callbacks: Option<PanelCallbacks>) -> bool {
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 0,
    };
    let mut token = 0;
    // SAFETY: the token and the input are valid for the call; no output is asked for.
    if unsafe { GdiplusStartup(&mut token, &input, null_mut()) } != GDIPLUS_OK {
        return false;
    }
    let class_name = wide(PANEL_CLASS);
    // SAFETY: all zeroes is a valid WNDCLASSEXW; the class name is copied by the call.
    let well_brush = unsafe {
        let instance = GetModuleHandleW(null());
        let mut class: WNDCLASSEXW = zeroed();
        class.cbSize = size_of::<WNDCLASSEXW>() as u32;
        class.lpfnWndProc = Some(panel_proc);
        class.hInstance = instance;
        class.hIcon = LoadIconW(instance, int_resource(IDI_DOKEY));
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        class.hIconSm = LoadImageW(instance, int_resource(IDI_DOKEY), IMAGE_ICON, width, height, 0);
        class.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        class.lpszClassName = class_name.as_ptr();
        RegisterClassExW(&class);
        CreateSolidBrush(WELL_COLORREF)
    };
    with_panel(|panel| {
        panel.gdiplus_token = token;
        panel.callbacks = callbacks;
        panel.well_brush = well_brush;
    });
    true
}

/// Closes the panel and stops GDI+.
pub fn shutdown() {
    let window = with_panel(|panel| panel.window);
    if !window.is_null() {
        // SAFETY: our own window; WM_DESTROY clears the state.
        unsafe { DestroyWindow(window) };
    }
    let (well_brush, token) =
        with_panel(|panel| (replace(&mut panel.well_brush, null_mut()), replace(&mut panel.gdiplus_token, 0)));
    // SAFETY: the brush and the token were made by init() and are not used after this.
    unsafe {
        if !well_brush.is_null() {
            DeleteObject(well_brush);
        }
        if token != 0 {
            GdiplusShutdown(token);
        }
    }
}

/// Opens the panel (or brings it to the front) on a page:
/// 0 dashboard, 1 typing, 2 quick typing, 3 apps, 4 about.
pub fn show(page: usize) {
    if page < PAGE_COUNT {
        select_page(page);
    }
    let mut window = with_panel(|panel| panel.window);
    // SAFETY: Win32 calls for our own window with valid, NUL-terminated strings.
    // No borrow of PANEL is held: they run the window procedure.
    unsafe {
        if window.is_null() {
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
            let ex_style = WS_EX_APPWINDOW;
            window = CreateWindowExW(
                ex_style,
                wide(PANEL_CLASS).as_ptr(),
                wide("Dokey").as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                100,
                100,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return;
            }
            with_panel(|panel| panel.window = window);
            // Size for the DPI of the monitor the window landed on, centred in its work area.
            let (width, height) = window_size_for(dpi_of(window), style, ex_style);
            let mut monitor: MONITORINFO = zeroed();
            monitor.cbSize = size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTOPRIMARY), &mut monitor);
            let work = monitor.rcWork;
            let x = work.left + ((work.right - work.left - width) / 2).max(0);
            let y = work.top + ((work.bottom - work.top - height) / 2).max(0);
            SetWindowPos(window, null_mut(), x, y, width, height, SWP_NOZORDER | SWP_NOACTIVATE);
            ShowWindow(window, SW_SHOW);
        } else if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        InvalidateRect(window, null(), 0);
        SetForegroundWindow(window);
    }
}

/// Redraws the panel after the settings changed elsewhere (tray menu, hotkey).
pub fn refresh() {
    let (window, try_edit) = with_panel(|panel| (panel.window, panel.try_edit));
    if window.is_null() {
        return;
    }
    if !try_edit.is_null() {
        set_cue_banner(try_edit);
    }
    invalidate(window);
}

/// `--render-panel <prefix>`: writes `<prefix>-1.png`... for CI and the README.
/// Returns the process exit code.
pub fn render_images(prefix: &str) -> i32 {
    let Some(png) = encoder_for("image/png") else {
        return 2;
    };
    let mut status = PanelStatus {
        app_name: "Google Chrome".into(),
        app_chromium: true,
        app_exe: "chrome.exe".into(),
        marked_words: 128,
        ..PanelStatus::default()
    };
    let mut demo = settings::get();
    demo.set_excluded("zalo.exe", true); // show a chip on the apps page
    struct Shot {
        page: usize,
        scale: f32,
        english: bool,
        ime: bool,
        /// Korean user interface, typing Korean.
        korean: bool,
    }
    let shot = |page, scale, english, ime, korean| Shot { page, scale, english, ime, korean };
    // The five pages, the dashboard in English with an IME on, at 150% scale,
    // then the Korean user interface: dashboard, typing page, apps page.
    let shots = [
        shot(PAGE_DASHBOARD, 1.0, false, false, false),
        shot(PAGE_TYPING, 1.0, false, false, false),
        shot(PAGE_QUICK, 1.0, false, false, false),
        shot(PAGE_APPS, 1.0, false, false, false),
        shot(PAGE_ABOUT, 1.0, false, false, false),
        shot(PAGE_DASHBOARD, 1.0, true, true, false),
        shot(PAGE_DASHBOARD, 1.5, false, false, false),
        shot(PAGE_DASHBOARD, 1.0, false, false, true),
        shot(PAGE_TYPING, 1.0, false, false, true),
        shot(PAGE_APPS, 1.0, false, false, true),
    ];
    let user_interface = ui_korean();
    let mut failures = 0;
    for (n, shot) in shots.iter().enumerate() {
        demo.vietnamese = !shot.english;
        demo.language = if shot.korean { Language::Korean } else { Language::Vietnamese };
        set_ui_korean(shot.korean);
        status.ime_active = shot.ime;
        status.app_name = if shot.korean { "KakaoTalk" } else { "Google Chrome" }.into();
        status.app_chromium = !shot.korean;
        let view = View {
            page: shot.page,
            hover: Hot::None,
            settings: &demo,
            status: &status,
            startup: shot.page == PAGE_APPS && registry::is_startup_enabled(),
            has_try_edit: false,
            has_macro_edit: false,
        };
        let bitmap = Bitmap::new((WIDTH * shot.scale) as i32, (HEIGHT * shot.scale) as i32);
        {
            let graphics = Graphics::from_bitmap(&bitmap);
            graphics.scale(shot.scale);
            render(&graphics, &view);
        }
        if !bitmap.save(&format!("{prefix}-{}.png", n + 1), &png) {
            failures += 1;
        }
    }
    set_ui_korean(user_interface);
    if failures > 0 {
        2
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP};

    use super::*;

    #[test]
    fn colours_are_argb_for_gdiplus_and_bgr_for_gdi() {
        assert_eq!(rgb(0x29, 0x10, 0x61), 0xFF29_1061);
        assert_eq!(rgba(40, 0, 60, 70), 0x4628_003C);
        assert_eq!(white(18), 0x12FF_FFFF);
        assert_eq!(with_alpha(GLOW_PINK, 0), 0x00ED_4DD9);
        assert_eq!(with_alpha(white(3), 255), WHITE);
        assert_eq!(colorref(78, 37, 140), 0x008C_254E);
        // The well is the same colour for GDI+ (drawn) and GDI (the edit boxes).
        assert_eq!(WELL, rgb(78, 37, 140));
        assert_eq!(WELL_COLORREF, colorref(78, 37, 140));
    }

    #[test]
    fn rectangles_exclude_their_right_and_bottom_edge() {
        let r = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert_eq!((r.right(), r.bottom()), (40.0, 60.0));
        assert!(r.contains(10.0, 20.0) && r.contains(39.9, 59.9));
        assert!(!r.contains(40.0, 30.0) && !r.contains(20.0, 60.0));
        assert!(!r.contains(9.9, 30.0) && !r.contains(20.0, 19.9));
    }

    #[test]
    fn layout_fits_the_window() {
        let dashboard = content_rect(PAGE_DASHBOARD);
        assert_eq!(dashboard, Rect::new(90.0, 36.0, 746.0, 358.0));
        assert_eq!(content_rect(PAGE_APPS), Rect::new(90.0, 36.0, 746.0, 444.0));
        assert_eq!(dashboard.right(), WIDTH - 24.0);

        // The "Gõ thử" well lies inside its card, which lies inside the page.
        let well = try_well();
        assert_eq!(well, Rect::new(102.0, 298.0, 722.0, 46.0));
        let try_card = Rect::new(dashboard.x, dashboard.y + 124.0 + 92.0 + 12.0, dashboard.w, 92.0);
        assert!(try_card.bottom() <= dashboard.bottom());
        assert!(well.y > try_card.y && well.bottom() < try_card.bottom());

        // The macro well and the tip under it stay above the bottom margin.
        let quick = content_rect(PAGE_QUICK);
        assert_eq!(settings_card_rect(quick, 3), Rect::new(90.0, 136.0, 746.0, 150.0));
        let macros = macro_well();
        assert_eq!(macros, Rect::new(90.0, 318.0, 746.0, 118.0));
        assert!(macros.bottom() + 8.0 + 34.0 <= quick.bottom());

        // The orb sits under the dashboard's content.
        assert_eq!(HEIGHT - 106.0, dashboard.bottom());
    }

    #[test]
    fn the_topmost_hot_area_wins() {
        let card = HotArea { rect: Rect::new(0.0, 0.0, 100.0, 100.0), id: Hot::Mode };
        let chip = HotArea { rect: Rect::new(40.0, 40.0, 20.0, 20.0), id: Hot::Excluded(2) };
        let hot = [card, chip];
        assert_eq!(hit_test(&hot, 10.0, 10.0), Hot::Mode);
        assert_eq!(hit_test(&hot, 50.0, 50.0), Hot::Excluded(2)); // drawn later, so on top
        assert_eq!(hit_test(&hot, 100.0, 50.0), Hot::None);
        assert_eq!(hit_test(&[], 1.0, 1.0), Hot::None);
    }

    fn runs(text: &str) -> Vec<(String, bool)> {
        let runs = hangul_runs(text);
        assert_eq!(runs.iter().map(|run| run.0.as_str()).collect::<String>(), text);
        runs
    }

    #[test]
    fn hangul_and_other_text_are_split_into_runs() {
        assert!(runs("").is_empty());
        assert_eq!(runs("Tiếng Việt, 3.964 âm tiết"), [("Tiếng Việt, 3.964 âm tiết".to_string(), false)]);
        assert_eq!(runs("한국어 (두벌식)"), [("한국어 (두벌식)".to_string(), true)]);
        // Punctuation stays in the run it follows; the spaces before a new run start it.
        assert_eq!(
            runs("베트남어(Telex, VNI) 또는 한국어"),
            [("베트남어(".to_string(), true), ("Telex, VNI)".to_string(), false), (" 또는 한국어".to_string(), true)]
        );
        assert_eq!(
            runs("gksrnr → 한국   ·   dlTdjdy"),
            [("gksrnr →".to_string(), false), (" 한국".to_string(), true), ("   ·   dlTdjdy".to_string(), false)]
        );
        // Leading punctuation belongs to the first run, whatever comes next.
        assert_eq!(runs("  한"), [("".to_string(), false), ("  한".to_string(), true)]);
        assert!(is_hangul('한') && is_hangul('ㄱ') && is_hangul('ᄀ'));
        assert!(!is_hangul('đ') && !is_hangul('A') && !is_hangul('→'));
    }

    #[test]
    fn lengths_scale_with_the_dpi() {
        assert_eq!(scaled(860, 96), 860);
        assert_eq!(scaled(860, 144), 1290);
        assert_eq!(scaled(500, 120), 625);
        assert_eq!(scaled(17, 168), 30); // 29.75 rounds up, as MulDiv does
        assert_eq!(scaled(1, 144), 2); // 1.5 rounds up
    }

    #[test]
    fn mouse_coordinates_are_signed_words() {
        assert_eq!(point_of(0x0064_00C8), (200, 100));
        assert_eq!(point_of(0xFFFF_FFFEu32 as LPARAM), (-2, -1));
    }

    #[test]
    fn macro_text_round_trips_through_the_edit_box() {
        let macros = "# note\nvn = Việt Nam\nko = không\n";
        assert_eq!(to_edit_text(macros), "# note\r\nvn = Việt Nam\r\nko = không\r\n");
        assert_eq!(from_edit_text(&to_edit_text(macros)), macros);
        assert_eq!(from_edit_text("a\r\n\r\nb"), "a\n\nb");
    }

    #[test]
    fn hotkey_names() {
        assert_eq!(hotkey_text(Hotkey::CtrlShift), "Ctrl+Shift");
        assert_eq!(hotkey_text(Hotkey::AltZ), "Alt+Z");
    }

    /// Draws every page into a bitmap and returns the clickable areas of each.
    fn render_pages(settings: &Settings, status: &PanelStatus) -> Vec<Vec<HotArea>> {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let mut token = 0;
        // SAFETY: the token and the input are valid for the call.
        assert_eq!(unsafe { GdiplusStartup(&mut token, &input, null_mut()) }, GDIPLUS_OK);
        let pages = (0..PAGE_COUNT)
            .map(|page| {
                let view = View {
                    page,
                    hover: Hot::None,
                    settings,
                    status,
                    startup: false,
                    has_try_edit: false,
                    has_macro_edit: false,
                };
                let bitmap = Bitmap::new(WIDTH as i32, HEIGHT as i32);
                assert!(!bitmap.0.is_null());
                let graphics = Graphics::from_bitmap(&bitmap);
                assert!(!graphics.0.is_null());
                render(&graphics, &view)
            })
            .collect();
        // SAFETY: every GDI+ object made above has been dropped.
        unsafe { GdiplusShutdown(token) };
        pages
    }

    #[test]
    fn every_page_has_its_controls() {
        let mut settings = Settings::default();
        settings.set_excluded("zalo.exe", true);
        let status = PanelStatus {
            app_name: "Google Chrome".into(),
            app_chromium: true,
            app_exe: "chrome.exe".into(),
            marked_words: 128,
            ..PanelStatus::default()
        };
        let pages = render_pages(&settings, &status);
        let ids = |page: usize| pages[page].iter().map(|area| area.id).collect::<Vec<_>>();
        let sidebar: Vec<Hot> = (0..PAGE_COUNT).map(Hot::Page).collect();

        let inside = Rect::new(0.0, 0.0, WIDTH + 0.01, HEIGHT + 0.01);
        for (page, areas) in pages.iter().enumerate() {
            assert_eq!(ids(page)[..PAGE_COUNT], sidebar[..]);
            for area in areas {
                let r = area.rect;
                assert!(r.w > 0.0 && r.h > 0.0, "{area:?}");
                assert!(inside.contains(r.x, r.y) && inside.contains(r.right(), r.bottom()), "{area:?}");
            }
        }
        assert_eq!(ids(PAGE_DASHBOARD)[PAGE_COUNT..], [Hot::Mode, Hot::Orb]);
        assert_eq!(
            ids(PAGE_TYPING)[PAGE_COUNT..],
            [
                Hot::LangVietnamese,
                Hot::LangKorean,
                Hot::Telex,
                Hot::Vni,
                Hot::Spelling,
                Hot::Tone,
                Hot::CtrlShift,
                Hot::AltZ
            ]
        );
        assert_eq!(ids(PAGE_QUICK)[PAGE_COUNT..], [Hot::Macros, Hot::QuickTelex, Hot::EscUndo]);
        assert_eq!(
            ids(PAGE_APPS)[PAGE_COUNT..],
            [Hot::Slow, Hot::Startup, Hot::AutoUpdate, Hot::ExcludeAdd, Hot::Excluded(0)]
        );
        assert_eq!(ids(PAGE_ABOUT)[PAGE_COUNT..], [Hot::Updates, Hot::Github]);

        // A click in the middle of the orb reaches the orb, not the card above it.
        let orb = pages[PAGE_DASHBOARD].iter().find(|area| area.id == Hot::Orb).map(|area| area.rect);
        assert_eq!(orb, Some(Rect::new(431.0, 412.0, 64.0, 64.0)));
        assert_eq!(hit_test(&pages[PAGE_DASHBOARD], 463.0, 444.0), Hot::Orb);

        // Typing Korean: no Vietnamese options, and the app in use cannot be added twice.
        settings.language = Language::Korean;
        settings.set_excluded("chrome.exe", true);
        let pages = render_pages(&settings, &status);
        let ids = |page: usize| pages[page][PAGE_COUNT..].iter().map(|area| area.id).collect::<Vec<_>>();
        assert_eq!(ids(PAGE_TYPING), [Hot::LangVietnamese, Hot::LangKorean, Hot::CtrlShift, Hot::AltZ]);
        assert_eq!(ids(PAGE_APPS), [Hot::Slow, Hot::Startup, Hot::AutoUpdate, Hot::Excluded(0), Hot::Excluded(1)]);
    }

    static SAVES: AtomicU32 = AtomicU32::new(0);
    static UPDATE_CHECKS: AtomicU32 = AtomicU32::new(0);

    /// Like the application's callback, it calls back into the panel.
    fn settings_saved() {
        SAVES.fetch_add(1, Ordering::Relaxed);
        refresh();
    }

    fn notepad() -> PanelStatus {
        PanelStatus { app_name: "Notepad".into(), app_exe: "notepad.exe".into(), ..PanelStatus::default() }
    }

    fn updates_checked() {
        UPDATE_CHECKS.fetch_add(1, Ordering::Relaxed);
    }

    fn send(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: a message for a window of this thread, handled before the call returns.
        unsafe { SendMessageW(window, msg, wparam, lparam) }
    }

    /// Repaints, then moves the mouse to the middle of a control and clicks it.
    fn click(window: HWND, id: Hot) {
        send(window, WM_PAINT, 0, 0);
        let rect = with_panel(|panel| panel.hot.iter().find(|area| area.id == id).map(|a| a.rect));
        let rect = rect.unwrap_or_else(|| panic!("{id:?} is not on the page"));
        let scale = dpi_of(window) as f32 / 96.0;
        let x = ((rect.x + rect.w / 2.0) * scale).round() as u16;
        let y = ((rect.y + rect.h / 2.0) * scale).round() as u16;
        let lparam = ((y as u32) << 16 | x as u32) as LPARAM;
        send(window, WM_MOUSEMOVE, 0, lparam);
        assert_eq!(with_panel(|panel| panel.hover), id);
        send(window, WM_LBUTTONDOWN, 0, lparam);
    }

    /// Runs the window procedure the way the application does, on a real but
    /// hidden window whose callback calls back into the panel. A borrow of
    /// PANEL held across one of those calls would panic here.
    #[test]
    fn the_window_handles_its_messages() {
        let before = settings::get();
        settings::set(Settings::default());
        assert!(init(Some(PanelCallbacks {
            settings_changed: settings_saved,
            status: notepad,
            check_updates: updates_checked,
        })));
        // SAFETY: the strings are NUL-terminated and outlive the call.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                wide(PANEL_CLASS).as_ptr(),
                wide("Dokey test").as_ptr(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                WIDTH as i32,
                HEIGHT as i32,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!window.is_null());
        with_panel(|panel| panel.window = window);
        let (try_edit, macro_edit) = with_panel(|panel| (panel.try_edit, panel.macro_edit));
        assert!(!try_edit.is_null() && !macro_edit.is_null());
        assert_eq!(from_edit_text(&window_text(macro_edit)), settings::DEFAULT_MACROS);

        // The dashboard.
        click(window, Hot::Orb);
        assert!(!settings::get().vietnamese);
        click(window, Hot::Mode);
        assert!(settings::get().vietnamese);
        assert_eq!(SAVES.load(Ordering::Relaxed), 2);

        // The typing page.
        click(window, Hot::Page(PAGE_TYPING));
        assert_eq!(with_panel(|panel| panel.page), PAGE_TYPING);
        for id in [Hot::Vni, Hot::AltZ, Hot::Spelling, Hot::Tone] {
            click(window, id);
        }
        let s = settings::get();
        assert_eq!((s.method, s.hotkey), (InputMethod::Vni, Hotkey::AltZ));
        assert!(!s.check_spelling && !s.modern_tone);
        click(window, Hot::Telex);
        click(window, Hot::CtrlShift);
        click(window, Hot::LangKorean);
        assert_eq!(settings::get().language, Language::Korean);
        send(window, WM_PAINT, 0, 0);
        assert!(with_panel(|panel| panel.hot.iter().all(|area| area.id != Hot::Telex)));
        click(window, Hot::LangVietnamese);
        let s = settings::get();
        assert_eq!((s.language, s.method, s.hotkey), (Language::Vietnamese, InputMethod::Telex, Hotkey::CtrlShift));

        // The quick typing page: an edit of the list is saved by its timer.
        click(window, Hot::Page(PAGE_QUICK));
        for id in [Hot::Macros, Hot::QuickTelex, Hot::EscUndo] {
            click(window, id);
        }
        let s = settings::get();
        assert!(!s.macros_enabled && s.quick_telex && s.esc_undo);
        // SAFETY: the text is NUL-terminated and copied by the edit box.
        unsafe { SetWindowTextW(macro_edit, wide("vn = Việt Nam\r\nko = không").as_ptr()) };
        send(window, WM_COMMAND, (EN_CHANGE as WPARAM) << 16, macro_edit as LPARAM);
        send(window, WM_TIMER, MACRO_SAVE_TIMER, 0);
        assert_eq!(settings::get().macros, "vn = Việt Nam\nko = không");

        // The apps page, without the startup switch: it writes to the registry.
        click(window, Hot::Page(PAGE_APPS));
        click(window, Hot::Slow);
        assert_eq!(settings::get().chromium_pause_ms, SLOW_PAUSE_MS);
        click(window, Hot::Slow);
        assert_eq!(settings::get().chromium_pause_ms, Settings::default().chromium_pause_ms);
        click(window, Hot::AutoUpdate);
        assert!(!settings::get().auto_check_updates);
        click(window, Hot::ExcludeAdd);
        assert_eq!(settings::get().excluded_apps, ["notepad.exe"]);
        click(window, Hot::Excluded(0));
        assert!(settings::get().excluded_apps.is_empty());

        // The about page, without the GitHub button: it opens the browser.
        click(window, Hot::Page(PAGE_ABOUT));
        click(window, Hot::Updates);
        assert_eq!(UPDATE_CHECKS.load(Ordering::Relaxed), 1);

        // The other messages. The mouse is still over the update button.
        assert_eq!(send(window, WM_SETCURSOR, window as WPARAM, HTCLIENT as LPARAM), 1);
        send(window, WM_MOUSELEAVE, 0, 0);
        assert_eq!(with_panel(|panel| panel.hover), Hot::None);
        send(window, WM_TIMER, REFRESH_TIMER, 0);
        // SAFETY: the rectangle and the device context live until the calls return.
        unsafe {
            let mut place: RECT = zeroed();
            GetWindowRect(window, &mut place);
            send(window, WM_DPICHANGED, 0, &place as *const RECT as LPARAM);
            let dc = CreateCompatibleDC(null_mut());
            let brush = send(window, WM_CTLCOLOREDIT, dc as WPARAM, try_edit as LPARAM);
            assert_eq!(brush, with_panel(|panel| panel.well_brush) as LRESULT);
            DeleteDC(dc);
        }

        // Escape closes the panel and saves the list being edited.
        click(window, Hot::Page(PAGE_QUICK));
        // SAFETY: as above.
        unsafe { SetWindowTextW(macro_edit, wide("dc = được").as_ptr()) };
        send(window, WM_KEYDOWN, VK_ESCAPE as WPARAM, 0);
        assert_eq!(settings::get().macros, "dc = được");
        assert!(with_panel(|panel| {
            panel.window.is_null() && panel.try_edit.is_null() && panel.macro_edit.is_null()
        }));
        assert_eq!(SAVES.load(Ordering::Relaxed), 20);
        shutdown();
        settings::set(before);
    }
}
