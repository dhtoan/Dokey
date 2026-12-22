// Dokey for Windows - what to do with each key (no Win32 calls in here).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// `Logic` is the decision part of the keyboard hook: it runs the engine and
// says whether a key is swallowed and what must be typed instead. Everything
// it needs from Windows comes through the `Host` trait, so the same code runs
// under the real hook (`keyboard.rs`) and under a simulated keyboard in the
// tests (`input_tests.rs`).
//
// Ordering: a job is "pending" from the moment it is queued until the hook
// sees its last event (tagged `TAG_END`) come back. While a job is pending,
// every key event of the user is queued behind it instead of passing through
// - letters, shortcuts, and also Shift, Ctrl, Alt and Win going down or up.
// So the application always receives the same stream of events as if Dokey
// answered instantly: the user's next keys never overtake Dokey's own output,
// and a Ctrl pressed a moment too early never turns Dokey's Backspace into
// Ctrl+Backspace.

use std::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use dokey_core::{parse_macros, Dokey, Edit, Language};

use crate::settings::{Hotkey, Settings, GUARD_DELETE, SELECTION_GUARD};

// Every event Dokey injects carries one of these in dwExtraInfo, so the hook
// can recognise (and ignore) its own output. The last event of a job carries
// TAG_END: when the hook sees it, the job has been delivered.
pub const TAG_MID: usize = 0x444F_4B00; // "DOK\0"
pub const TAG_END: usize = 0x444F_4B01;

pub fn is_own_event(extra: usize) -> bool {
    extra == TAG_MID || extra == TAG_END
}

/// Give up waiting for our own events after this long.
pub const PENDING_TIMEOUT_MS: u64 = 400;

// Virtual-key codes (winuser.h).
pub const VK_BACK: u32 = 0x08;
pub const VK_SHIFT: u32 = 0x10;
pub const VK_CONTROL: u32 = 0x11;
pub const VK_MENU: u32 = 0x12;
pub const VK_CAPITAL: u32 = 0x14;
pub const VK_HANGUL: u32 = 0x15;
pub const VK_ESCAPE: u32 = 0x1B;
pub const VK_DELETE: u32 = 0x2E;
pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
pub const VK_NUMLOCK: u32 = 0x90;
pub const VK_SCROLL: u32 = 0x91;
pub const VK_LSHIFT: u32 = 0xA0;
pub const VK_RSHIFT: u32 = 0xA1;
pub const VK_LCONTROL: u32 = 0xA2;
pub const VK_RCONTROL: u32 = 0xA3;
pub const VK_LMENU: u32 = 0xA4;
pub const VK_RMENU: u32 = 0xA5;
pub const VK_VOLUME_MUTE: u32 = 0xAD;
pub const VK_MEDIA_PLAY_PAUSE: u32 = 0xB3;
pub const VK_PACKET: u32 = 0xE7;
/// An unassigned key: sent after Alt+Z so a lone Alt does not open the menu bar.
pub const VK_MASK: u32 = 0xE8;

// SendInput flags (winuser.h).
pub const KEYEVENTF_EXTENDEDKEY: u32 = 0x1;
pub const KEYEVENTF_KEYUP: u32 = 0x2;
pub const KEYEVENTF_UNICODE: u32 = 0x4;

/// A key event as the low-level hook sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Key {
    pub vk: u32,
    pub scan: u32,
    pub extended: bool,
    /// dwExtraInfo: `TAG_MID`/`TAG_END` for Dokey's own events.
    pub extra: usize,
}

/// How a real key is pressed again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    /// Down and up at once (the user's own key-up is swallowed).
    #[default]
    Press,
    /// Shift, Ctrl, Alt, Win going down...
    Down,
    /// ...and up: they keep their own timing.
    Up,
}

/// A real key to press again: Enter or Tab after an edit, or a deferred key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Replay {
    pub vk: u16,
    pub scan: u16,
    pub extended: bool,
    pub action: Action,
}

impl Replay {
    fn of(key: &Key, action: Action) -> Replay {
        Replay { vk: key.vk as u16, scan: key.scan as u16, extended: key.extended, action }
    }
}

/// One unit of work for the sender thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Job {
    /// Backspace presses to send first.
    pub backspaces: usize,
    /// Before the Backspaces: this character, deleted again
    /// (`GUARD_DELETE`: the Delete key instead; 0: nothing).
    pub guard: u16,
    /// Then this text, as KEYEVENTF_UNICODE events.
    pub text: Vec<u16>,
    /// Then this key.
    pub replay: Option<Replay>,
    /// Pause between the backspaces and the rest (Chromium).
    pub pause_ms: u32,
    /// > 0: one key per SendInput with this pause (Google Docs).
    pub per_key_ms: u32,
    /// When the hook queued the job (`Host::now_ms`).
    pub queued_at: u64,
    /// The number of the job: they are sent in this order.
    pub seq: u64,
}

/// One synthetic key event (a KEYBDINPUT without the Win32 types).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Synth {
    pub vk: u16,
    pub scan: u16,
    pub flags: u32,
    pub tag: usize,
}

/// Scan codes of the keys Dokey presses (MapVirtualKeyW on the real system).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanCodes {
    pub back: u16,
    pub delete: u16,
}

impl Default for ScanCodes {
    fn default() -> ScanCodes {
        ScanCodes { back: 0x0E, delete: 0x53 }
    }
}

/// The events of one job, in the order they are sent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Batch {
    pub events: Vec<Synth>,
    /// The number of leading events that are the guard and the Backspaces.
    pub split: usize,
    /// One entry per SendInput call: the index after its last event, and the
    /// pause after it in milliseconds. Events of one call cannot be separated
    /// by the user's own keys; between two calls they can.
    pub calls: Vec<(usize, u32)>,
}

/// The events for `job`. `cancelled` (`Pending::is_cancelled`): the job is a
/// modifier going down whose key-up the system has seen already.
pub fn build_events(job: &Job, scans: ScanCodes, cancelled: bool) -> Batch {
    let key = |vk: u16, scan: u16, flags: u32| Synth { vk, scan, flags, tag: TAG_MID };
    let press = |out: &mut Vec<Synth>, vk: u16, scan: u16, flags: u32| {
        out.push(key(vk, scan, flags));
        out.push(key(vk, scan, flags | KEYEVENTF_KEYUP));
    };
    let mut out = Vec::with_capacity(job.backspaces * 2 + job.text.len() * 2 + 6);
    let mut extra = 0;
    if job.backspaces > 0 && job.guard == GUARD_DELETE {
        press(&mut out, VK_DELETE as u16, scans.delete, KEYEVENTF_EXTENDEDKEY);
    } else if job.backspaces > 0 && job.guard != 0 {
        press(&mut out, 0, job.guard, KEYEVENTF_UNICODE);
        extra = 1;
    }
    for _ in 0..job.backspaces + extra {
        press(&mut out, VK_BACK as u16, scans.back, 0);
    }
    let split = out.len();
    for &unit in &job.text {
        press(&mut out, 0, unit, KEYEVENTF_UNICODE);
    }
    let replay_at = out.len();
    if let Some(replay) = job.replay {
        let flags = if replay.extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
        match replay.action {
            Action::Press => press(&mut out, replay.vk, replay.scan, flags),
            // A "down" after the key-up would leave the key stuck.
            Action::Down if cancelled => {}
            Action::Down => out.push(key(replay.vk, replay.scan, flags)),
            Action::Up => out.push(key(replay.vk, replay.scan, flags | KEYEVENTF_KEYUP)),
        }
    }
    if let Some(last) = out.last_mut() {
        last.tag = TAG_END;
    }

    let mut calls = Vec::new();
    if job.per_key_ms > 0 {
        // Google Docs/Sheets: one key (down + up) at a time, with a pause after
        // the deletions and between keys.
        let mut end = 0;
        while end < replay_at {
            end += 2;
            calls.push((end, if end == split { job.per_key_ms + job.pause_ms } else { job.per_key_ms }));
        }
        if replay_at < out.len() {
            calls.push((out.len(), 0));
        }
    } else if job.pause_ms > 0 && split > 0 && split < out.len() {
        // Chromium: let the deletions land before the new text arrives.
        calls.push((split, job.pause_ms));
        calls.push((out.len(), 0));
    } else if !out.is_empty() {
        calls.push((out.len(), 0));
    }
    if let Some(last) = calls.last_mut() {
        last.1 = 0;
    }
    Batch { events: out, split, calls }
}

/// How many jobs are queued or being typed. Shared by the hook thread and
/// the sender thread.
#[derive(Debug, Default)]
pub struct Pending {
    count: AtomicI32,
    since: AtomicU64,
    /// Per modifier key: jobs numbered below this were queued before the
    /// system saw the key come up.
    released: [AtomicU64; 8],
}

impl Pending {
    pub fn is_pending(&self, now_ms: u64) -> bool {
        if self.count.load(Ordering::SeqCst) <= 0 {
            return false;
        }
        if now_ms.saturating_sub(self.since.load(Ordering::SeqCst)) > PENDING_TIMEOUT_MS {
            // Our events never came back (blocked by UIPI, another hook...).
            // Do not hold the keyboard hostage.
            self.count.store(0, Ordering::SeqCst);
            return false;
        }
        true
    }

    pub fn queued(&self, now_ms: u64) {
        if self.count.fetch_add(1, Ordering::SeqCst) == 0 {
            self.since.store(now_ms, Ordering::SeqCst);
        }
    }

    pub fn delivered(&self, now_ms: u64) {
        self.since.store(now_ms, Ordering::SeqCst);
        if self.count.fetch_sub(1, Ordering::SeqCst) <= 0 {
            self.count.store(0, Ordering::SeqCst);
        }
    }

    pub fn count(&self) -> i32 {
        self.count.load(Ordering::SeqCst)
    }

    /// The user's key-up of the modifier in `slot` went straight to the
    /// system (the hook had given up on the jobs before `seq`).
    fn released(&self, slot: usize, seq: u64) {
        self.released[slot].store(seq, Ordering::SeqCst);
    }

    /// Is `job` a modifier going down that the user has released since?
    pub fn is_cancelled(&self, job: &Job) -> bool {
        let down = job.replay.filter(|replay| replay.action == Action::Down);
        down.and_then(|replay| modifier_slot(replay.vk as u32))
            .is_some_and(|slot| job.seq < self.released[slot].load(Ordering::SeqCst))
    }
}

/// What the hook needs from the system.
pub trait Host {
    /// A monotonic clock, in milliseconds.
    fn now_ms(&self) -> u64;
    /// Is this key held down right now (GetAsyncKeyState)?
    fn key_down(&self, vk: u32) -> bool;
    /// The character this key produces in the focused window's keyboard
    /// layout with Shift as given, or `None` (arrows, F-keys, dead keys...).
    /// Ctrl/Alt/Win are handled before this is called.
    fn translate(&self, key: &Key, shift: bool) -> Option<char>;
    /// Is the foreground window Google Docs/Sheets/Slides?
    fn is_google_docs(&self) -> bool;
    /// Does the macro editor of the control panel have the focus?
    fn macro_editor_focused(&self) -> bool;
    /// Is an East Asian (or Microsoft Vietnamese) IME open in the focused window?
    fn ime_active(&self) -> bool;
    /// Hands a job to the sender thread.
    fn send(&mut self, job: Job);
    /// The hotkey switched typing on or off.
    fn toggled(&mut self, vietnamese: bool);
    /// The hotkey was pressed in an excluded app: it is off the list now.
    fn unexcluded(&mut self, exe: &str);
    /// Debug log (never which key was pressed).
    fn log(&mut self, message: std::fmt::Arguments);
}

/// The modifier keys, left and right (the low-level hook reports them apart).
const MODIFIERS: [u32; 8] = [VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN];

/// The slot of a modifier key in `MODIFIERS` (the generic codes count as left).
fn modifier_slot(vk: u32) -> Option<usize> {
    match vk {
        VK_SHIFT => Some(0),
        VK_CONTROL => Some(2),
        VK_MENU => Some(4),
        _ => MODIFIERS.iter().position(|&modifier| modifier == vk),
    }
}

/// Keys that neither type nor move the caret: they leave the word alone.
fn is_neutral(vk: u32) -> bool {
    matches!(vk, VK_CAPITAL | VK_NUMLOCK | VK_SCROLL | VK_VOLUME_MUTE..=VK_MEDIA_PLAY_PAUSE)
}

/// Letters and digits (VNI marks) belong to a word; anything else ends it.
fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric()
}

/// Shift, Ctrl, Alt, Win as the user holds them.
#[derive(Clone, Copy)]
struct Held {
    shift: bool,
    ctrl: bool,
    alt: bool,
    win: bool,
}

/// The state of the keyboard hook. Lives on the input thread.
pub struct Logic {
    engine: Dokey,
    settings: Settings,
    pending: Arc<Pending>,
    marked_words: Arc<AtomicU32>,
    /// Per key, since its last key-up: a key-down was swallowed...
    swallowed: [bool; 256],
    /// ...and a key-down passed (a held key repeats, and each repeat is decided anew).
    passed: [bool; 256],
    /// Modifier keys whose last event waits behind a pending job: the system
    /// has not seen it yet, so this is where the key really is (true: down).
    waiting: [Option<bool>; 8],
    /// The number of the next job.
    next_seq: u64,
    combo_armed: bool,      // Ctrl+Shift pressed with nothing else in between
    word_marked: bool,      // the current word was already counted in marked_words
    chromium: bool,         // Chrome, Edge, Brave, Opera, Electron apps (VS Code, Slack, Discord...)
    foreground_exe: String, // lower-case exe name of the foreground app
    excluded: bool,         // the foreground app is on the excluded list: English
    macros_suspended: bool, // the macro editor has the focus
}

impl Logic {
    pub fn new(settings: Settings, pending: Arc<Pending>, marked_words: Arc<AtomicU32>) -> Logic {
        let mut logic = Logic {
            engine: Dokey::new(settings.engine_options()),
            settings: Settings::default(),
            pending,
            marked_words,
            swallowed: [false; 256],
            passed: [false; 256],
            waiting: [None; 8],
            next_seq: 1,
            combo_armed: false,
            word_marked: false,
            chromium: false,
            foreground_exe: String::new(),
            excluded: false,
            macros_suspended: false,
        };
        logic.set_settings(settings);
        logic
    }

    /// New settings from the tray or the panel. Starts a new word.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
        self.engine.set_options(self.settings.engine_options());
        self.engine.set_language(self.settings.language);
        self.apply_macros();
        self.excluded = self.settings.is_excluded(&self.foreground_exe);
    }

    fn apply_macros(&mut self) {
        let active = self.settings.macros_enabled && !self.macros_suspended;
        let macros = if active { parse_macros(&self.settings.macros) } else { Vec::new() };
        self.engine.set_macros(&macros);
    }

    /// Shortcuts must not expand while the user edits them in the control panel.
    fn update_macro_suspension(&mut self, host: &dyn Host) {
        let suspend = host.macro_editor_focused();
        if suspend != self.macros_suspended {
            self.macros_suspended = suspend;
            self.apply_macros();
        }
    }

    /// Start a new word: the caret may have moved.
    pub fn reset(&mut self, why: &str, host: &mut dyn Host) {
        host.log(format_args!("reset: {why}"));
        self.engine.reset();
    }

    /// The focused window changed. `foreground_exe`: the foreground
    /// application changed too, and this is its lower-case exe name.
    pub fn focus_changed(&mut self, chromium: bool, foreground_exe: Option<String>) {
        self.chromium = chromium;
        if let Some(exe) = foreground_exe {
            self.excluded = self.settings.is_excluded(&exe);
            self.foreground_exe = exe;
        }
    }

    fn toggle(&mut self, host: &mut dyn Host) {
        if self.excluded {
            // The hotkey in an excluded app takes it off the list (and turns Vietnamese on).
            self.excluded = false;
            self.settings.set_excluded(&self.foreground_exe, false);
            host.unexcluded(&self.foreground_exe);
            if self.settings.vietnamese {
                self.engine.reset();
                return;
            }
        }
        self.settings.vietnamese = !self.settings.vietnamese;
        self.engine.reset();
        host.toggled(self.settings.vietnamese);
    }

    fn send(&mut self, mut job: Job, host: &mut dyn Host) {
        job.queued_at = host.now_ms();
        job.seq = self.next_seq;
        self.next_seq += 1;
        self.pending.queued(job.queued_at);
        host.send(job);
    }

    fn swallow(&mut self, key: &Key) -> bool {
        self.swallowed[key.vk as usize] = true;
        true
    }

    /// Where the user holds the modifier keys: what the system says, corrected
    /// by the modifier events that still wait behind a pending job.
    fn held(&mut self, host: &dyn Host) -> Held {
        if self.waiting.iter().any(Option::is_some) && !self.pending.is_pending(host.now_ms()) {
            self.waiting = [None; 8]; // all delivered: the system is up to date
        }
        let waiting = self.waiting;
        let side = |slot: usize| waiting[slot].unwrap_or_else(|| host.key_down(MODIFIERS[slot]));
        let either = |generic: Option<u32>, left: usize| match (waiting[left], waiting[left + 1], generic) {
            (None, None, Some(generic)) => host.key_down(generic),
            _ => side(left) || side(left + 1),
        };
        Held {
            shift: either(Some(VK_SHIFT), 0),
            ctrl: either(Some(VK_CONTROL), 2),
            alt: either(Some(VK_MENU), 4),
            win: either(None, 6),
        }
    }

    /// Lets the key through, or queues it behind a pending job.
    fn pass_or_defer(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        if !self.pending.is_pending(host.now_ms()) {
            return false;
        }
        let job = if key.vk == VK_PACKET {
            // A character from another program: its code is in the scan code,
            // and only a Unicode event carries it to the application.
            Job { text: vec![key.scan as u16], ..Job::default() }
        } else {
            Job { replay: Some(Replay::of(key, Action::Press)), ..Job::default() }
        };
        self.send(job, host);
        self.swallow(key)
    }

    /// Queues the engine's edit for `key` (`ch`: the character typed, `None`
    /// for Backspace and Esc).
    fn send_edit(&mut self, key: &Key, ch: Option<char>, edit: Edit, host: &mut dyn Host) -> bool {
        if edit.backspaces > 0 && !self.word_marked && ch.is_some() {
            self.marked_words.fetch_add(1, Ordering::Relaxed);
            self.word_marked = true;
        }
        if edit.insert.chars().next_back().is_some_and(|last| !is_word_char(last)) {
            self.word_marked = false;
        }
        host.log(format_args!(
            "edit: {} backspaces, {} chars, chromium {}",
            edit.backspaces,
            edit.insert.chars().count(),
            self.chromium as u8
        ));

        let mut guard = self.settings.selection_guard;
        if guard == GUARD_DELETE && self.held(host).shift {
            // Shift+Delete cuts to the clipboard, and in a browser's address bar
            // it removes the suggestion from the history: use the character.
            guard = SELECTION_GUARD;
        }
        let mut job =
            Job { backspaces: edit.backspaces, guard, text: edit.insert.encode_utf16().collect(), ..Job::default() };
        if let Some(control) = ch.filter(|c| (*c as u32) < 0x20) {
            if job.text.last() == Some(&(control as u16)) {
                // Enter/Tab ended the word: send the real key, not a control character.
                job.text.pop();
                job.replay = Some(Replay::of(key, Action::Press));
            }
        }
        if self.chromium && job.backspaces > 0 && !job.text.is_empty() {
            job.pause_ms = self.settings.chromium_pause_ms;
            if host.is_google_docs() {
                let slow = self.settings.chromium_pause_ms >= 30;
                job.per_key_ms = if slow { 4 } else { 2 };
                job.pause_ms = if slow { 12 } else { 6 };
            }
        }
        self.send(job, host);
        self.swallow(key)
    }

    /// A key event from the low-level hook. Returns `true` to swallow it.
    pub fn on_key(&mut self, key: &Key, up: bool, host: &mut dyn Host) -> bool {
        if is_own_event(key.extra) {
            if key.extra == TAG_END {
                self.pending.delivered(host.now_ms());
            }
            return false;
        }
        if key.vk >= 256 {
            return false;
        }
        if let Some(slot) = modifier_slot(key.vk) {
            return self.on_modifier(key, slot, up, host);
        }
        let vk = key.vk as usize;
        if up {
            // The system must see this key-up if it saw a key-down: else the
            // key stays "down" for everyone who asks (GetAsyncKeyState).
            let swallowed = std::mem::take(&mut self.swallowed[vk]);
            let passed = std::mem::take(&mut self.passed[vk]);
            return swallowed && !passed;
        }
        let swallow = self.on_key_down(key, host);
        if !swallow {
            self.passed[vk] = true;
        }
        swallow
    }

    /// Shift, Ctrl, Alt or Win going down or up.
    fn on_modifier(&mut self, key: &Key, slot: usize, up: bool, host: &mut dyn Host) -> bool {
        let held = self.held(host);
        let (shift, ctrl, alt, win) = (slot < 2, (2..4).contains(&slot), (4..6).contains(&slot), slot >= 6);
        if !up {
            // The key being pressed is not in `held` yet.
            self.combo_armed = self.settings.hotkey == Hotkey::CtrlShift
                && (held.ctrl || ctrl)
                && (held.shift || shift)
                && !(held.alt || alt)
                && !(held.win || win);
        } else if self.combo_armed && (shift || ctrl) {
            self.combo_armed = false;
            self.toggle(host);
        }
        if !self.pending.is_pending(host.now_ms()) {
            self.waiting[slot] = None;
            if up {
                // If the hook gave up on a job that presses this key, the
                // sender must not press it after this.
                self.pending.released(slot, self.next_seq);
            }
            return false;
        }
        // Behind the pending job, like every other key: Dokey's Backspaces must
        // not meet a Ctrl that was pressed after them.
        self.waiting[slot] = Some(!up);
        let action = if up { Action::Up } else { Action::Down };
        self.send(Job { replay: Some(Replay::of(key, action)), ..Job::default() }, host);
        true
    }

    fn on_key_down(&mut self, key: &Key, host: &mut dyn Host) -> bool {
        let vk = key.vk;
        let Held { shift, ctrl, alt, win } = self.held(host);
        self.combo_armed = false;

        if self.settings.hotkey == Hotkey::AltZ && vk == 'Z' as u32 && alt && !ctrl && !win {
            self.toggle(host);
            // Alt pressed and released alone would open the menu bar.
            let mask = Replay { vk: VK_MASK as u16, scan: 0, extended: false, action: Action::Press };
            self.send(Job { replay: Some(mask), ..Job::default() }, host);
            return self.swallow(key);
        }

        // The 한/영 key of Korean keyboards toggles too while Dokey types Korean
        // (no Microsoft IME is open then, so nobody else wants it).
        let ime_active = host.ime_active();
        if vk == VK_HANGUL && self.settings.language == Language::Korean && !ime_active {
            self.toggle(host);
            return self.swallow(key);
        }

        if vk == VK_PACKET {
            // Text injected by another program.
            self.reset("packet", host);
            return self.pass_or_defer(key, host);
        }
        if !self.settings.vietnamese || self.excluded || ime_active {
            return self.pass_or_defer(key, host);
        }
        if ctrl || alt || win {
            self.reset("shortcut", host);
            return self.pass_or_defer(key, host);
        }
        if vk == VK_BACK {
            // The engine may rewrite the word (the tone moves back: hoàn -> hòa)
            // or reopen the word before a space.
            let edit = self.engine.backspace_edit();
            if edit.handled {
                return self.send_edit(key, None, edit, host);
            }
            return self.pass_or_defer(key, host);
        }
        if vk == VK_ESCAPE && self.settings.esc_undo && !shift {
            let edit = self.engine.undo(); // tiếng -> tieesng
            if edit.handled {
                return self.send_edit(key, None, edit, host);
            }
            self.engine.reset();
            return self.pass_or_defer(key, host);
        }
        if is_neutral(vk) {
            return self.pass_or_defer(key, host);
        }

        // Korean 2-beolsik maps key positions, not characters: letters come from the
        // virtual-key code (US positions, any layout); Caps Lock is ignored.
        let letter = char::from_u32(vk).filter(char::is_ascii_uppercase);
        let ch = match letter {
            Some(letter) if self.settings.language == Language::Korean => {
                Some(if shift { letter } else { letter.to_ascii_lowercase() })
            }
            _ => host.translate(key, shift),
        };
        let Some(ch) = ch else {
            // Arrows, Home, Delete, Esc, F-keys...
            self.reset("non-character key", host);
            return self.pass_or_defer(key, host);
        };

        self.update_macro_suspension(host);
        host.log(format_args!("key (word char {}), {} jobs pending", is_word_char(ch) as u8, self.pending.count()));
        let edit = self.engine.key(ch);
        if !edit.handled {
            if !is_word_char(ch) {
                self.word_marked = false;
            }
            if !self.pending.is_pending(host.now_ms()) {
                return false;
            }
            // Behind the pending job: the character itself, or the real key for Enter and Tab.
            let mut job = Job::default();
            if (ch as u32) < 0x20 {
                job.replay = Some(Replay::of(key, Action::Press));
            } else {
                job.text = ch.encode_utf16(&mut [0; 2]).to_vec();
            }
            self.send(job, host);
            return self.swallow(key);
        }
        self.send_edit(key, Some(ch), edit, host)
    }
}
