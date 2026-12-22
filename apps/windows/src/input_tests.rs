// Dokey for Windows - the keyboard hook logic under a simulated keyboard.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// A small model of what Windows does around Dokey: a keyboard whose events go
// through the hook (`Logic::on_key`), a sender that injects Dokey's jobs with
// SendInput (its events go through the hook too), and an application with a
// text box that receives whatever the hook lets through.
//
// The main property: the text the application ends up with must not depend
// on how fast the sender is. Every scenario is run twice: once with a sender
// that answers before the next key ("sync"), once with a sender that lags
// behind a fast typist in a random way ("async"). Both must give the same
// text, the same shortcuts, and leave no key stuck down.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use dokey_core::{parse_macros, Dokey, InputMethod, Language};

use crate::input::*;
use crate::settings::{Hotkey, Settings, GUARD_DELETE, SELECTION_GUARD};

const VK_TAB: u32 = 0x09;
const VK_RETURN: u32 = 0x0D;
const VK_SPACE: u32 = 0x20;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;

// ---- a small random number generator -------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03 | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }
}

// ---- the US keyboard layout -------------------------------------------------------

const SHIFTED_DIGITS: &str = ")!@#$%^&*(";
const OEM_KEYS: [(u32, char, char); 11] = [
    (0xBA, ';', ':'),
    (0xBB, '=', '+'),
    (0xBC, ',', '<'),
    (0xBD, '-', '_'),
    (0xBE, '.', '>'),
    (0xBF, '/', '?'),
    (0xC0, '`', '~'),
    (0xDB, '[', '{'),
    (0xDC, '\\', '|'),
    (0xDD, ']', '}'),
    (0xDE, '\'', '"'),
];

/// The key (and Shift) that types `ch`.
fn key_for(ch: char) -> Option<(u32, bool)> {
    match ch {
        'a'..='z' => Some((ch.to_ascii_uppercase() as u32, false)),
        'A'..='Z' => Some((ch as u32, true)),
        '0'..='9' => Some((ch as u32, false)),
        ' ' => Some((VK_SPACE, false)),
        '\n' => Some((VK_RETURN, false)),
        '\t' => Some((VK_TAB, false)),
        '\u{8}' => Some((VK_BACK, false)),
        '\u{1b}' => Some((VK_ESCAPE, false)),
        _ => {
            if let Some(digit) = SHIFTED_DIGITS.find(ch) {
                return Some(('0' as u32 + digit as u32, true));
            }
            OEM_KEYS.iter().find_map(|&(vk, plain, shifted)| {
                (ch == plain).then_some((vk, false)).or((ch == shifted).then_some((vk, true)))
            })
        }
    }
}

/// The character a key types (ToUnicodeEx).
fn char_for(vk: u32, shift: bool, caps: bool) -> Option<char> {
    match vk {
        0x41..=0x5A => {
            let letter = char::from_u32(vk)?;
            Some(if shift != caps { letter } else { letter.to_ascii_lowercase() })
        }
        0x30..=0x39 if shift => SHIFTED_DIGITS.chars().nth((vk - 0x30) as usize),
        0x30..=0x39 => char::from_u32(vk),
        VK_SPACE => Some(' '),
        VK_RETURN => Some('\r'),
        VK_TAB => Some('\t'),
        _ => OEM_KEYS.iter().find(|key| key.0 == vk).map(|&(_, plain, shifted)| if shift { shifted } else { plain }),
    }
}

// ---- the application ------------------------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Mods {
    shift: bool,
    ctrl: bool,
    alt: bool,
    win: bool,
    caps: bool,
}

/// A text box. With `completion`, it completes that word inline like an
/// address bar: after a typed letter the rest of the word is added and
/// selected; typing replaces the selection, Backspace only removes it.
#[derive(Default)]
struct App {
    text: Vec<char>,
    caret: usize,
    /// Characters after the caret that are selected (the inline completion).
    selected: usize,
    completion: Vec<char>,
    /// Shortcuts the application received ("^S", "^Back"...).
    commands: Vec<String>,
    high_surrogate: Option<u16>,
}

impl App {
    fn drop_selection(&mut self) {
        self.text.drain(self.caret..self.caret + self.selected);
        self.selected = 0;
    }

    fn insert(&mut self, ch: char, typed: bool) {
        self.drop_selection();
        self.text.insert(self.caret, ch);
        self.caret += 1;
        if !typed || self.completion.is_empty() || self.caret != self.text.len() {
            return;
        }
        let start = self.text.iter().rposition(|&c| c == ' ').map_or(0, |space| space + 1);
        let word = &self.text[start..];
        if !word.is_empty() && word.len() < self.completion.len() && self.completion.starts_with(word) {
            let rest = self.completion[word.len()..].to_vec();
            self.selected = rest.len();
            self.text.extend(rest);
        }
    }

    fn unicode(&mut self, unit: u16) {
        let ch = match (self.high_surrogate.take(), unit) {
            (Some(high), 0xDC00..=0xDFFF) => {
                char::from_u32(0x10000 + ((high as u32 - 0xD800) << 10) + (unit as u32 - 0xDC00))
            }
            (_, 0xD800..=0xDBFF) => {
                self.high_surrogate = Some(unit);
                None
            }
            _ => char::from_u32(unit as u32),
        };
        if let Some(ch) = ch {
            self.insert(ch, true);
        }
    }

    fn key_down(&mut self, vk: u32, mods: Mods) {
        let prefix = format!(
            "{}{}{}",
            if mods.ctrl { "^" } else { "" },
            if mods.alt { "Alt+" } else { "" },
            if mods.win { "Win+" } else { "" }
        );
        let shortcut = !prefix.is_empty();
        match vk {
            VK_BACK if shortcut => self.commands.push(format!("{prefix}Back")),
            VK_BACK if self.selected > 0 => self.drop_selection(),
            VK_BACK if self.caret > 0 => {
                self.caret -= 1;
                self.text.remove(self.caret);
            }
            VK_BACK => {}
            VK_DELETE if shortcut || mods.shift => {
                self.commands.push(format!("{prefix}Shift?{}+Del", mods.shift as u8))
            }
            VK_DELETE if self.selected > 0 => self.drop_selection(),
            VK_DELETE if self.caret < self.text.len() => {
                self.text.remove(self.caret);
            }
            VK_DELETE => {}
            VK_RETURN if shortcut => self.commands.push(format!("{prefix}Enter")),
            VK_RETURN => self.insert(if mods.shift { '\u{2028}' } else { '\n' }, false),
            VK_TAB if shortcut => self.commands.push(format!("{prefix}Tab")),
            VK_TAB => self.insert('\t', false),
            VK_ESCAPE => self.drop_selection(),
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END => {
                self.selected = 0; // the completion is accepted
                self.caret = match vk {
                    VK_LEFT => self.caret.saturating_sub(1),
                    VK_RIGHT => (self.caret + 1).min(self.text.len()),
                    VK_HOME => 0,
                    _ => self.text.len(),
                };
            }
            _ if shortcut => self.commands.push(format!("{prefix}{vk:02X}")),
            // A VK_PACKET that is not a Unicode event carries no character.
            _ => {
                if let Some(ch) = char_for(vk, mods.shift, mods.caps).filter(|ch| *ch >= ' ') {
                    self.insert(ch, true);
                }
            }
        }
    }

    fn click(&mut self, position: u32) {
        self.drop_selection();
        self.caret = position as usize % (self.text.len() + 1);
    }

    /// The text without the selected completion.
    fn committed(&self) -> String {
        let mut text = self.text.clone();
        text.drain(self.caret..self.caret + self.selected);
        text.into_iter().collect()
    }
}

// ---- the system around the hook -----------------------------------------------------

/// Everything `Logic` sees of Windows.
struct System {
    now: u64,
    down: [bool; 256],
    caps: bool,
    queue: VecDeque<Job>,
    app: App,
    google_docs: bool,
    ime: bool,
    macro_editor: bool,
    toggles: Vec<bool>,
    unexcluded: Vec<String>,
}

impl System {
    fn mods(&self) -> Mods {
        Mods {
            shift: self.key_down(VK_SHIFT),
            ctrl: self.key_down(VK_CONTROL),
            alt: self.key_down(VK_MENU),
            win: self.down[VK_LWIN as usize] || self.down[VK_RWIN as usize],
            caps: self.caps,
        }
    }

    /// An event the hook let through: the system and the application see it.
    fn deliver(&mut self, key: &Key, up: bool, unicode: bool) {
        if unicode {
            if !up {
                self.app.unicode(key.scan as u16);
            }
            return;
        }
        let mods = self.mods();
        let vk = key.vk as usize;
        if vk == VK_CAPITAL as usize && !up && !self.down[vk] {
            self.caps = !self.caps;
        }
        self.down[vk] = !up;
        if !up && !matches!(key.vk, VK_SHIFT..=VK_MENU | VK_LWIN | VK_RWIN | VK_LSHIFT..=VK_RMENU | VK_CAPITAL) {
            self.app.key_down(key.vk, mods);
        }
    }
}

impl Host for System {
    fn now_ms(&self) -> u64 {
        self.now
    }

    fn key_down(&self, vk: u32) -> bool {
        let down = |vk: u32| self.down[vk as usize];
        match vk {
            VK_SHIFT => down(VK_SHIFT) || down(VK_LSHIFT) || down(VK_RSHIFT),
            VK_CONTROL => down(VK_CONTROL) || down(VK_LCONTROL) || down(VK_RCONTROL),
            VK_MENU => down(VK_MENU) || down(VK_LMENU) || down(VK_RMENU),
            _ => down(vk),
        }
    }

    fn translate(&self, key: &Key, shift: bool) -> Option<char> {
        char_for(key.vk, shift, self.caps)
    }

    fn is_google_docs(&self) -> bool {
        self.google_docs
    }

    fn macro_editor_focused(&self) -> bool {
        self.macro_editor
    }

    fn ime_active(&self) -> bool {
        self.ime
    }

    fn send(&mut self, job: Job) {
        self.queue.push_back(job);
    }

    fn toggled(&mut self, vietnamese: bool) {
        self.toggles.push(vietnamese);
    }

    fn unexcluded(&mut self, exe: &str) {
        self.unexcluded.push(exe.to_string());
    }

    fn log(&mut self, _message: std::fmt::Arguments) {}
}

/// One thing that happens at the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Input {
    Key {
        vk: u32,
        up: bool,
    },
    /// Another program types a character (SendInput with KEYEVENTF_UNICODE).
    Packet(char),
    /// A mouse click that moves the caret.
    Click(u32),
    /// Time passes.
    Wait(u64),
}

/// Where the text is typed.
#[derive(Clone, Default)]
struct Env {
    chromium: bool,
    google_docs: bool,
    completion: String,
    /// Text already in the box (the caret starts at its end).
    initial: String,
}

/// How the sender thread keeps up with the typist.
#[derive(Clone, Copy, Debug)]
enum Schedule {
    /// Every job is delivered before the next key.
    Sync,
    /// The sender runs at random moments; `lag` percent of the time the next
    /// key comes first.
    Async { seed: u64, lag: u64 },
}

/// What a scenario leaves behind.
#[derive(Debug, PartialEq)]
struct Outcome {
    text: String,
    caret: usize,
    commands: Vec<String>,
    toggles: Vec<bool>,
    unexcluded: Vec<String>,
    /// Keys the system still believes are down.
    stuck: Vec<u32>,
    caps: bool,
    marked_words: u32,
    pending: i32,
}

struct World {
    logic: Logic,
    pending: Arc<Pending>,
    marked_words: Arc<AtomicU32>,
    system: System,
    /// The SendInput calls of the job being sent that are still to come.
    calls: VecDeque<(Vec<Synth>, u32)>,
    /// The sender sleeps until then.
    sender_ready: u64,
}

impl World {
    fn new(settings: &Settings, env: &Env) -> World {
        let pending = Arc::new(Pending::default());
        let marked_words = Arc::new(AtomicU32::new(0));
        let mut logic = Logic::new(settings.clone(), pending.clone(), marked_words.clone());
        logic.focus_changed(env.chromium, Some("app.exe".into()));
        let app = App {
            text: env.initial.chars().collect(),
            caret: env.initial.chars().count(),
            completion: env.completion.chars().collect(),
            ..App::default()
        };
        let system = System {
            now: 1000,
            down: [false; 256],
            caps: false,
            queue: VecDeque::new(),
            app,
            google_docs: env.google_docs,
            ime: false,
            macro_editor: false,
            toggles: Vec::new(),
            unexcluded: Vec::new(),
        };
        World { logic, pending, marked_words, system, calls: VecDeque::new(), sender_ready: 0 }
    }

    /// An event arrives at the low-level hook, and goes on if it is not swallowed.
    fn event(&mut self, key: Key, up: bool, unicode: bool) {
        if !self.logic.on_key(&key, up, &mut self.system) {
            self.system.deliver(&key, up, unicode);
        }
    }

    fn busy(&self) -> bool {
        !self.calls.is_empty() || !self.system.queue.is_empty()
    }

    /// The sender thread makes one SendInput call. `false`: nothing to send.
    fn sender_step(&mut self) -> bool {
        self.system.now = self.system.now.max(self.sender_ready);
        if self.calls.is_empty() {
            let Some(job) = self.system.queue.pop_front() else {
                return false;
            };
            let batch = build_events(&job, ScanCodes::default(), self.pending.is_cancelled(&job));
            if batch.events.is_empty() {
                self.pending.delivered(self.system.now); // as keyboard.rs does
                return true;
            }
            let mut start = 0;
            for &(end, pause) in &batch.calls {
                self.calls.push_back((batch.events[start..end].to_vec(), pause));
                start = end;
            }
            assert_eq!(start, batch.events.len(), "the calls cover every event");
        }
        let (events, pause) = self.calls.pop_front().expect("a call is waiting");
        for event in events {
            let unicode = event.flags & KEYEVENTF_UNICODE != 0;
            let key = Key {
                vk: if unicode { VK_PACKET } else { event.vk as u32 },
                scan: event.scan as u32,
                extended: event.flags & KEYEVENTF_EXTENDEDKEY != 0,
                extra: event.tag,
            };
            self.event(key, event.flags & KEYEVENTF_KEYUP != 0, unicode);
        }
        self.sender_ready = self.system.now + pause as u64;
        true
    }

    fn drain(&mut self) {
        while self.sender_step() {}
    }

    fn input(&mut self, input: Input) {
        match input {
            Input::Key { vk, up } => {
                let extended = matches!(vk, VK_RCONTROL | VK_RMENU | VK_DELETE | VK_END..=VK_RIGHT | VK_LWIN | VK_RWIN);
                self.event(Key { vk, scan: vk & 0x7F, extended, extra: 0 }, up, false);
            }
            Input::Packet(ch) => {
                for unit in ch.encode_utf16(&mut [0; 2]).iter() {
                    for up in [false, true] {
                        self.event(Key { vk: VK_PACKET, scan: *unit as u32, extended: false, extra: 0 }, up, true);
                    }
                }
            }
            Input::Click(position) => {
                // A hand needs far longer to reach the mouse than Dokey to type.
                self.drain();
                self.system.app.click(position);
                self.logic.reset("mouse", &mut self.system);
            }
            Input::Wait(ms) => {
                if ms >= 20 {
                    self.drain();
                }
                self.system.now += ms;
            }
        }
    }

    fn run(mut self, inputs: &[Input], schedule: Schedule) -> Outcome {
        let mut rng = Rng::new(match schedule {
            Schedule::Sync => 0,
            Schedule::Async { seed, .. } => seed,
        });
        for &input in inputs {
            match schedule {
                Schedule::Sync => {
                    self.input(input);
                    self.drain();
                }
                Schedule::Async { lag, .. } => {
                    // The sender may run any number of times before the next key...
                    while self.busy() && !rng.chance(lag) {
                        self.sender_step();
                    }
                    // ...but it is never starved for long.
                    while self.busy()
                        && self.system.queue.front().is_some_and(|job| self.system.now - job.queued_at > 150)
                    {
                        self.sender_step();
                    }
                    self.input(input);
                    self.system.now += rng.below(3);
                }
            }
        }
        self.drain();
        self.outcome()
    }

    fn outcome(&self) -> Outcome {
        Outcome {
            text: self.system.app.committed(),
            caret: self.system.app.caret,
            commands: self.system.app.commands.clone(),
            toggles: self.system.toggles.clone(),
            unexcluded: self.system.unexcluded.clone(),
            stuck: (0..256).filter(|&vk| self.system.down[vk as usize]).collect(),
            caps: self.system.caps,
            marked_words: self.marked_words.load(Ordering::Relaxed),
            pending: self.pending.count(),
        }
    }
}

fn run(settings: &Settings, env: &Env, inputs: &[Input], schedule: Schedule) -> Outcome {
    World::new(settings, env).run(inputs, schedule)
}

// ---- a typist -----------------------------------------------------------------------

/// Turns text and shortcuts into key events the way hands do: Shift held
/// around capitals, and (with `roll`) each key going down before the previous
/// one comes up.
struct Typist {
    out: Vec<Input>,
    rng: Rng,
    shift: Option<u32>,
    rolling: Option<u32>,
    /// Percent of keys that stay down until the next key is pressed.
    roll: u64,
    /// Percent of keys followed by a pause.
    pauses: u64,
}

impl Typist {
    fn new(seed: u64, roll: u64, pauses: u64) -> Typist {
        Typist { out: Vec::new(), rng: Rng::new(seed), shift: None, rolling: None, roll, pauses }
    }

    fn down(&mut self, vk: u32) {
        self.out.push(Input::Key { vk, up: false });
    }

    fn up(&mut self, vk: u32) {
        self.out.push(Input::Key { vk, up: true });
    }

    fn release(&mut self) {
        if let Some(vk) = self.rolling.take() {
            self.up(vk);
        }
    }

    fn set_shift(&mut self, wanted: bool) {
        match (wanted, self.shift) {
            (true, None) => {
                let vk = if self.rng.chance(25) { VK_RSHIFT } else { VK_LSHIFT };
                self.down(vk);
                self.shift = Some(vk);
            }
            (false, Some(vk)) => {
                self.up(vk);
                self.shift = None;
            }
            _ => {}
        }
    }

    fn pause(&mut self) {
        if self.rng.chance(self.pauses) {
            let ms = if self.rng.chance(70) { 1 + self.rng.below(15) } else { 30 + self.rng.below(150) };
            self.out.push(Input::Wait(ms));
        }
    }

    /// One key press, with Shift as needed.
    fn tap(&mut self, vk: u32, shift: bool) {
        if self.rolling == Some(vk) {
            self.release();
        }
        if shift != self.shift.is_some() {
            if self.rng.chance(60) {
                self.release();
            }
            self.set_shift(shift);
        }
        self.down(vk);
        self.release();
        if self.rng.chance(self.roll) {
            self.rolling = Some(vk);
        } else {
            self.up(vk);
        }
        self.pause();
    }

    /// Types text: '\n' Enter, '\t' Tab, '\u{8}' Backspace, '\u{1b}' Esc.
    fn text(&mut self, text: &str) {
        for ch in text.chars() {
            let (vk, shift) = key_for(ch).unwrap_or_else(|| panic!("no key types {ch:?}"));
            self.tap(vk, shift);
        }
    }

    /// A key pressed with modifiers held (Ctrl+S, Shift+Enter, Alt+Z).
    fn chord(&mut self, modifiers: &[u32], vk: u32) {
        self.release();
        self.set_shift(false);
        for &modifier in modifiers {
            self.down(modifier);
        }
        self.down(vk);
        if self.rng.chance(50) {
            self.up(vk);
            for &modifier in modifiers.iter().rev() {
                self.up(modifier);
            }
        } else {
            // The modifiers come up first: common when typing fast.
            for &modifier in modifiers {
                self.up(modifier);
            }
            self.up(vk);
        }
        self.pause();
    }

    /// Modifiers pressed and released alone (the Ctrl+Shift hotkey).
    fn combo(&mut self, modifiers: &[u32]) {
        self.release();
        self.set_shift(false);
        for &modifier in modifiers {
            self.down(modifier);
        }
        for &modifier in modifiers.iter().rev() {
            self.up(modifier);
        }
        self.pause();
    }

    /// A key held down until it repeats.
    fn hold(&mut self, vk: u32, repeats: u64) {
        self.release();
        self.set_shift(false);
        for _ in 0..=repeats {
            self.down(vk);
        }
        self.up(vk);
    }

    fn finish(mut self) -> Vec<Input> {
        self.release();
        self.set_shift(false);
        self.out
    }
}

/// Plain typing, one key after the other.
fn plain(text: &str) -> Vec<Input> {
    let mut typist = Typist::new(1, 0, 0);
    typist.text(text);
    typist.finish()
}

fn typed(settings: &Settings, text: &str) -> String {
    run(settings, &Env::default(), &plain(text), Schedule::Sync).text
}

fn vietnamese(method: InputMethod) -> Settings {
    Settings { method, ..Settings::default() }
}

fn korean() -> Settings {
    Settings { language: Language::Korean, ..Settings::default() }
}

/// What the engine alone makes of the same keys, applied to a text buffer.
fn engine_reference(settings: &Settings, keys: &str) -> String {
    let mut engine = Dokey::new(settings.engine_options());
    engine.set_language(settings.language);
    if settings.macros_enabled {
        engine.set_macros(&parse_macros(&settings.macros));
    }
    let mut text: Vec<char> = Vec::new();
    for key in keys.chars() {
        let edit = match key {
            '\u{8}' => engine.backspace_edit(),
            '\u{1b}' if settings.esc_undo => engine.undo(),
            '\u{1b}' => {
                engine.reset(); // not a character: the word ends, nothing is typed
                continue;
            }
            '\n' => engine.key('\r'),
            _ => engine.key(key),
        };
        if edit.handled {
            text.truncate(text.len().saturating_sub(edit.backspaces));
            text.extend(edit.insert.chars().map(|ch| if ch == '\r' { '\n' } else { ch }));
        } else {
            match key {
                '\u{8}' => {
                    text.pop();
                }
                '\u{1b}' => engine.reset(),
                _ => text.push(key),
            }
        }
    }
    text.into_iter().collect()
}

// ---- building the events ---------------------------------------------------------------

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn is_up(event: &Synth) -> bool {
    event.flags & KEYEVENTF_KEYUP != 0
}

#[test]
fn events_of_a_job() {
    let job = Job { backspaces: 2, text: utf16("ệt"), ..Job::default() };
    let batch = build_events(&job, ScanCodes::default(), false);
    let events = &batch.events;
    assert_eq!(events.len(), 8, "2 backspaces + 2 chars = 8 events");
    assert_eq!(batch.split, 4, "split after the backspaces");
    for (index, event) in events[..4].iter().enumerate() {
        assert_eq!(event.vk as u32, VK_BACK);
        assert_eq!(is_up(event), index % 2 == 1, "backspace down/up order");
    }
    assert!(events[4].vk == 0 && events[4].scan == 0x1EC7 && events[4].flags & KEYEVENTF_UNICODE != 0, "unicode ệ");
    assert_eq!(events[6].scan, 't' as u16);
    assert!(events[..7].iter().all(|event| event.tag == TAG_MID), "middle events tagged");
    assert!(events[7].tag == TAG_END && is_up(&events[7]), "last event is the end marker (key up)");
    assert!(events.iter().all(|event| is_own_event(event.tag)));
    assert!(!is_own_event(0) && !is_own_event(1), "foreign events are not ours");
    assert_eq!(batch.calls, [(8, 0)], "one SendInput call");

    let enter = Replay { vk: VK_RETURN as u16, scan: 0x1C, extended: false, action: Action::Press };
    let job = Job { text: utf16("à"), replay: Some(enter), ..Job::default() };
    let batch = build_events(&job, ScanCodes::default(), false);
    assert!(batch.split == 0 && batch.events.len() == 4, "text then replayed key");
    assert!(batch.events[2].vk as u32 == VK_RETURN && !is_up(&batch.events[2]) && is_up(&batch.events[3]));
    assert_eq!(batch.events[3].tag, TAG_END, "replayed key carries the end marker");

    let empty = build_events(&Job::default(), ScanCodes::default(), false);
    assert!(empty.events.is_empty() && empty.calls.is_empty(), "empty job, no events");

    let mut guarded = Job { backspaces: 1, guard: SELECTION_GUARD, text: utf16("â"), ..Job::default() };
    let batch = build_events(&guarded, ScanCodes::default(), false);
    assert!(batch.events.len() == 8 && batch.split == 6, "guard + 2 backspaces + 1 char");
    let first = batch.events[0];
    assert!(first.scan == SELECTION_GUARD && first.flags & KEYEVENTF_UNICODE != 0 && is_up(&batch.events[1]));
    assert!(batch.events[2].vk as u32 == VK_BACK && batch.events[4].vk as u32 == VK_BACK, "one more backspace");
    guarded.backspaces = 0;
    assert_eq!(build_events(&guarded, ScanCodes::default(), false).events.len(), 2, "no guard without backspaces");

    let delete = Job { backspaces: 1, guard: GUARD_DELETE, text: utf16("â"), ..Job::default() };
    let batch = build_events(&delete, ScanCodes::default(), false);
    assert_eq!(batch.events.len(), 6, "Delete + 1 backspace + 1 char");
    assert!(batch.events[0].vk as u32 == VK_DELETE && batch.events[0].flags & KEYEVENTF_EXTENDEDKEY != 0);
    assert_eq!(batch.split, 4);
}

#[test]
fn sender_calls() {
    let text = Job { backspaces: 2, text: utf16("ệt"), ..Job::default() };
    // Chromium: the deletions, a pause, the rest.
    let chromium = build_events(&Job { pause_ms: 12, ..text.clone() }, ScanCodes::default(), false);
    assert_eq!(chromium.calls, [(4, 12), (8, 0)]);
    // No pause without deletions, or without text after them.
    let job = Job { pause_ms: 12, text: utf16("a"), ..Job::default() };
    assert_eq!(build_events(&job, ScanCodes::default(), false).calls, [(2, 0)]);
    let job = Job { pause_ms: 12, backspaces: 1, ..Job::default() };
    assert_eq!(build_events(&job, ScanCodes::default(), false).calls, [(2, 0)]);
    // Google Docs: key by key, the longer pause after the deletions.
    let docs = build_events(&Job { pause_ms: 6, per_key_ms: 2, ..text.clone() }, ScanCodes::default(), false);
    assert_eq!(docs.calls, [(2, 2), (4, 8), (6, 2), (8, 0)]);
    // A replayed key is one call of its own.
    let enter = Replay { vk: VK_RETURN as u16, scan: 0x1C, extended: false, action: Action::Press };
    let docs =
        build_events(&Job { pause_ms: 6, per_key_ms: 2, replay: Some(enter), ..text }, ScanCodes::default(), false);
    assert_eq!(docs.calls, [(2, 2), (4, 8), (6, 2), (8, 2), (10, 0)]);
    for batch in [&chromium, &docs] {
        let ends: Vec<usize> = batch.calls.iter().map(|call| call.0).collect();
        assert!(ends.windows(2).all(|pair| pair[0] < pair[1]) && ends.last() == Some(&batch.events.len()));
        assert_eq!(batch.events.iter().filter(|event| event.tag == TAG_END).count(), 1);
    }
}

#[test]
fn modifier_events() {
    let control = |action| Replay { vk: VK_RCONTROL as u16, scan: 0x1D, extended: true, action };
    let job = |action| Job { replay: Some(control(action)), ..Job::default() };
    let down = build_events(&job(Action::Down), ScanCodes::default(), false);
    assert_eq!(down.events.len(), 1, "a modifier goes down without coming up");
    assert!(!is_up(&down.events[0]) && down.events[0].flags & KEYEVENTF_EXTENDEDKEY != 0);
    assert_eq!(down.events[0].tag, TAG_END, "the only event is the end marker");
    let up = build_events(&job(Action::Up), ScanCodes::default(), false);
    assert!(up.events.len() == 1 && is_up(&up.events[0]));
    // The system saw the key come up already: no late "down".
    assert!(build_events(&job(Action::Down), ScanCodes::default(), true).events.is_empty());

    let pending = Pending::default();
    assert!(!pending.is_cancelled(&Job { seq: 1, ..job(Action::Down) }));
    assert!(!pending.is_cancelled(&Job { seq: 1, ..job(Action::Up) }));
}

#[test]
fn pending_jobs() {
    let pending = Pending::default();
    assert!(!pending.is_pending(0));
    pending.queued(10);
    pending.queued(20);
    assert!(pending.is_pending(30) && pending.count() == 2);
    pending.delivered(40);
    assert!(pending.is_pending(40 + PENDING_TIMEOUT_MS), "the clock restarts with each delivery");
    assert!(!pending.is_pending(41 + PENDING_TIMEOUT_MS), "our events never came back: give up");
    assert_eq!(pending.count(), 0);
    pending.delivered(900); // a late end marker
    assert_eq!(pending.count(), 0, "never negative");
    pending.queued(1000);
    assert!(pending.is_pending(1001));
}

// ---- typing through the whole pipeline ---------------------------------------------------

#[test]
fn engine_contract() {
    let telex = vietnamese(InputMethod::Telex);
    let vni = vietnamese(InputMethod::Vni);
    assert_eq!(typed(&telex, "Vieetj Nam"), "Việt Nam");
    assert_eq!(typed(&telex, "dduowngf "), "đường ");
    assert_eq!(typed(&vni, "Vie65t"), "Việt");
    assert_eq!(typed(&telex, "windows "), "windows ");
    assert_eq!(typed(&telex, "Haxy "), "Hãy ");
    assert_eq!(typed(&telex, "ddoox "), "đỗ ");
    assert_eq!(typed(&telex, "dodox DDoox "), "đỗ Đỗ ");
    assert_eq!(typed(&telex, "thaayf thayaf "), "thầy thầy ");
    assert_eq!(typed(&telex, "ddd "), "dd ");
    assert_eq!(typed(&vni, "d9o64 "), "đỗ ");
    assert_eq!(typed(&telex, "xin \u{8}f"), "xìn", "Backspace after the space reopens the word");
    assert_eq!(typed(&telex, "tieesng\u{8}\u{8}s"), "tiees", "the tone key twice: as typed");
    let undo = Settings { esc_undo: true, ..telex.clone() };
    assert_eq!(typed(&undo, "tieesng\u{1b}"), "tieesng", "Esc undoes the marks");
    assert_eq!(typed(&telex, "tieesng\u{1b}"), "tiếng", "...only when the option is on");
    let macros = Settings { macros: "btw = by the way".into(), ..telex.clone() };
    assert_eq!(typed(&macros, "btw "), "by the way ");
    assert_eq!(typed(&macros, "Btw "), "By the way ");
    assert_eq!(typed(&Settings { macros_enabled: false, ..macros }, "btw "), "btw ");
    assert_eq!(typed(&korean(), "dkssudgktpdy "), "안녕하세요 ");
    assert_eq!(typed(&korean(), "gksrnr\n"), "한국\n", "Korean: Enter goes through");
    assert_eq!(typed(&korean(), "gks\u{8}"), "하", "Korean: Backspace drops one jamo");
    assert_eq!(typed(&telex, "Tooi yeeu tieengs Vieetj.\nXin chaof!\t"), "Tôi yêu tiếng Việt.\nXin chào!\t");
}

/// A text box with a selected inline completion after the caret
/// ("tha|nhnien|"), as address bars have.
#[test]
fn selection_guard() {
    let env = Env { completion: "thanhnien".into(), ..Env::default() };
    let telex = vietnamese(InputMethod::Telex);
    let world = World::new(&telex, &env);
    let outcome = world.run(&plain("thaa"), Schedule::Sync);
    assert_eq!(outcome.text, "thâ", "with the guard the letter is replaced");

    let unguarded = Settings { selection_guard: 0, ..telex.clone() };
    let outcome = run(&unguarded, &env, &plain("thaa"), Schedule::Sync);
    assert_eq!(outcome.text, "thaâ", "without the guard Backspace only removes the completion");

    let delete = Settings { selection_guard: GUARD_DELETE, ..telex.clone() };
    assert_eq!(run(&delete, &env, &plain("thaa"), Schedule::Sync).text, "thâ", "the Delete key works too");

    // Whole words, as fast as the keys come.
    for seed in 0..200 {
        let schedule = Schedule::Async { seed, lag: 80 };
        let outcome = run(&telex, &env, &plain("thanh nieen thanhf ddoox "), schedule);
        assert_eq!(outcome.text, "thanh niên thành đỗ ", "seed {seed}");
    }
}

/// Typing capitals holds Shift, and Shift+Delete cuts to the clipboard (in an
/// address bar it deletes the suggestion from the history).
#[test]
fn delete_guard_is_never_shift_delete() {
    let delete = Settings { selection_guard: GUARD_DELETE, ..Settings::default() };
    for schedule in [Schedule::Sync, Schedule::Async { seed: 3, lag: 90 }] {
        let outcome = run(&delete, &Env::default(), &plain("VIEETJ NAM dduowngf DDUOWNGF "), schedule);
        assert_eq!(outcome.text, "VIỆT NAM đường ĐƯỜNG ");
        assert_eq!(outcome.commands, [] as [&str; 0], "{schedule:?}");
    }
}

#[test]
fn fast_typing_keeps_the_order() {
    let line = "Vieetj Nam dduowngf windows Tooi yeeu tieengs Vieetj \nHaxy xin \u{8}f btw \n";
    let expected = "Việt Nam đường windows Tôi yêu tiếng Việt \nHãy xìn by the way \n";
    let telex = vietnamese(InputMethod::Telex);
    for (chromium, google_docs) in [(false, false), (true, false), (true, true)] {
        let env = Env { chromium, google_docs, ..Env::default() };
        assert_eq!(run(&telex, &env, &plain(line), Schedule::Sync).text, expected);
        for seed in 0..300 {
            // Rollover: each key goes down before the previous one comes up.
            let mut typist = Typist::new(seed, 70, 10);
            typist.text(line);
            let inputs = typist.finish();
            let outcome = run(&telex, &env, &inputs, Schedule::Async { seed, lag: 50 + seed % 50 });
            assert_eq!(outcome.text, expected, "seed {seed}, chromium {chromium}, docs {google_docs}");
            assert!(outcome.stuck.is_empty() && outcome.pending == 0, "seed {seed}: {outcome:?}");
        }
    }
}

// ---- shortcuts and modifiers --------------------------------------------------------------

fn key(vk: u32, up: bool) -> Input {
    Input::Key { vk, up }
}

/// A sender that does nothing until the scenario is over (or the timeout).
const STALLED: Schedule = Schedule::Async { seed: 1, lag: 100 };

#[test]
fn a_shortcut_right_after_a_word_stays_a_shortcut() {
    // "vieetj" then Ctrl+S, with Ctrl already up again before Dokey gets to
    // send anything. The application must see the word, then Ctrl+S - not
    // an "s", and never Ctrl+Backspace (which deletes a whole word).
    let mut inputs = plain("xin vieetj");
    inputs.extend([key(VK_LCONTROL, false), key('S' as u32, false), key(VK_LCONTROL, true), key('S' as u32, true)]);
    inputs.extend(plain(" nam"));
    for schedule in [Schedule::Sync, STALLED, Schedule::Async { seed: 7, lag: 60 }] {
        let outcome =
            run(&vietnamese(InputMethod::Telex), &Env { chromium: true, ..Env::default() }, &inputs, schedule);
        assert_eq!(outcome.text, "xin việt nam", "{schedule:?}");
        assert_eq!(outcome.commands, ["^53"], "{schedule:?}");
        assert!(outcome.stuck.is_empty(), "{schedule:?}: {outcome:?}");
    }
}

#[test]
fn shift_enter_stays_shift_enter() {
    let mut inputs = plain("chaof");
    inputs.extend([key(VK_RSHIFT, false), key(VK_RETURN, false), key(VK_RSHIFT, true), key(VK_RETURN, true)]);
    inputs.extend(plain("banj\n"));
    for schedule in [Schedule::Sync, STALLED, Schedule::Async { seed: 5, lag: 70 }] {
        let outcome = run(&vietnamese(InputMethod::Telex), &Env::default(), &inputs, schedule);
        assert_eq!(outcome.text, "chào\u{2028}bạn\n", "{schedule:?}");
        assert!(outcome.stuck.is_empty());
    }
}

#[test]
fn text_from_another_program_is_not_lost() {
    // An emoji picker or a text expander types while Dokey's edit is on its way.
    let mut inputs = plain("vieetj");
    inputs.extend([Input::Packet('😀'), Input::Packet('é')]);
    inputs.extend(plain("as "));
    for schedule in [Schedule::Sync, STALLED, Schedule::Async { seed: 2, lag: 50 }] {
        let outcome = run(&vietnamese(InputMethod::Telex), &Env::default(), &inputs, schedule);
        assert_eq!(outcome.text, "việt😀éá ", "{schedule:?}");
    }
}

#[test]
fn hotkeys() {
    let ctrl_shift = Settings::default();
    let combo = [key(VK_LCONTROL, false), key(VK_LSHIFT, false), key(VK_LSHIFT, true), key(VK_LCONTROL, true)];
    let mut inputs = plain("aan ");
    inputs.extend(combo);
    inputs.extend(plain("aan "));
    inputs.extend(combo);
    inputs.extend(plain("aan"));
    for schedule in [Schedule::Sync, STALLED, Schedule::Async { seed: 9, lag: 60 }] {
        let outcome = run(&ctrl_shift, &Env::default(), &inputs, schedule);
        assert_eq!(outcome.text, "ân aan ân", "{schedule:?}");
        assert_eq!(outcome.toggles, [false, true]);
        assert!(outcome.stuck.is_empty() && outcome.commands.is_empty());
    }

    // Ctrl+Shift+S is a shortcut, not the hotkey.
    let mut inputs =
        vec![key(VK_LCONTROL, false), key(VK_LSHIFT, false), key('S' as u32, false), key('S' as u32, true)];
    inputs.extend([key(VK_LSHIFT, true), key(VK_LCONTROL, true)]);
    let outcome = run(&ctrl_shift, &Env::default(), &inputs, Schedule::Sync);
    assert!(outcome.toggles.is_empty() && outcome.commands == ["^53"]);

    // Alt+Z: the application never sees the Z, and a key is pressed so that a
    // lone Alt does not open the menu bar.
    let alt_z = Settings { hotkey: Hotkey::AltZ, ..Settings::default() };
    let chord = [key(VK_LMENU, false), key('Z' as u32, false), key('Z' as u32, true), key(VK_LMENU, true)];
    let mut inputs = plain("aan ");
    inputs.extend(chord);
    inputs.extend(plain("aan Z"));
    inputs.extend(chord);
    inputs.extend(plain("aan"));
    inputs.extend(combo); // not the hotkey any more
    for schedule in [Schedule::Sync, STALLED, Schedule::Async { seed: 4, lag: 60 }] {
        let outcome = run(&alt_z, &Env::default(), &inputs, schedule);
        assert_eq!(outcome.text, "ân aan Zân", "{schedule:?}");
        assert_eq!(outcome.toggles, [false, true]);
        assert_eq!(outcome.commands, ["Alt+E8", "Alt+E8"], "the mask key, with Alt still down");
        assert!(outcome.stuck.is_empty());
    }
}

#[test]
fn korean_keys_follow_the_position_not_the_layout() {
    let mut world = World::new(&korean(), &Env::default());
    world.system.caps = true; // Caps Lock does not matter for jamo
    assert_eq!(world.run(&plain("gksrmf Rk"), Schedule::Sync).text, "한글 까");

    // The 한/영 key toggles while Dokey types Korean...
    let mut inputs = plain("gks ");
    inputs.extend([key(VK_HANGUL, false), key(VK_HANGUL, true)]);
    inputs.extend(plain("gks"));
    let outcome = run(&korean(), &Env::default(), &inputs, Schedule::Sync);
    assert_eq!((outcome.text.as_str(), outcome.toggles.as_slice()), ("한 gks", [false].as_slice()));
    // ...but belongs to the Microsoft IME while that one is open, and is an
    // ordinary key in Vietnamese.
    let mut world = World::new(&korean(), &Env::default());
    world.system.ime = true;
    let outcome = world.run(&inputs, Schedule::Sync);
    assert_eq!((outcome.text.as_str(), outcome.toggles.len()), ("gks gks", 0));
    let outcome = run(&Settings::default(), &Env::default(), &inputs, Schedule::Sync);
    assert!(outcome.toggles.is_empty());
}

#[test]
fn dokey_stands_aside() {
    let telex = Settings::default();
    // Off, an IME is open, or the application is excluded: keys pass untouched.
    let off = Settings { vietnamese: false, ..telex.clone() };
    assert_eq!(typed(&off, "vieetj "), "vieetj ");
    let mut world = World::new(&telex, &Env::default());
    world.system.ime = true;
    assert_eq!(world.run(&plain("vieetj "), Schedule::Sync).text, "vieetj ");

    let excluded = Settings { excluded_apps: vec!["app.exe".into()], ..telex.clone() };
    assert_eq!(typed(&excluded, "vieetj "), "vieetj ");
    // The hotkey in an excluded application takes it off the list.
    let mut inputs = plain("aa ");
    inputs.extend([key(VK_LCONTROL, false), key(VK_LSHIFT, false), key(VK_LSHIFT, true), key(VK_LCONTROL, true)]);
    inputs.extend(plain("aa"));
    let outcome = run(&excluded, &Env::default(), &inputs, Schedule::Sync);
    assert_eq!(outcome.text, "aa â");
    assert_eq!(outcome.unexcluded, ["app.exe"]);
    assert!(outcome.toggles.is_empty(), "Vietnamese was on already: only the exclusion goes");

    // Shortcuts do not expand while the user edits them in the control panel.
    let mut world = World::new(&telex, &Env::default());
    world.system.macro_editor = true;
    assert_eq!(world.run(&plain("btw vn "), Schedule::Sync).text, "btw vn ");
    assert_eq!(typed(&telex, "btw vn "), "by the way Việt Nam ");
}

#[test]
fn the_word_ends_when_the_caret_may_have_moved() {
    let telex = Settings::default();
    let arrows = |vk: u32| {
        let mut inputs = plain("a");
        inputs.extend([key(vk, false), key(vk, true)]);
        inputs.extend(plain("a"));
        run(&telex, &Env::default(), &inputs, Schedule::Sync).text
    };
    assert_eq!(arrows(VK_END), "aa", "End: a new word");
    assert_eq!(arrows(VK_LEFT), "aa");
    assert_eq!(arrows(VK_NUMLOCK), "â", "Num Lock leaves the word alone");
    let mut inputs = plain("a");
    inputs.push(Input::Click(1));
    inputs.extend(plain("a"));
    assert_eq!(run(&telex, &Env::default(), &inputs, Schedule::Sync).text, "aa", "a mouse click: a new word");
    // Ctrl+A in the middle of a word.
    let mut inputs = plain("a");
    inputs.extend([key(VK_RCONTROL, false), key('A' as u32, false), key('A' as u32, true), key(VK_RCONTROL, true)]);
    inputs.extend(plain("a"));
    let outcome = run(&telex, &Env::default(), &inputs, Schedule::Sync);
    assert_eq!((outcome.text.as_str(), outcome.commands.len()), ("aa", 1));
}

#[test]
fn marked_words_are_counted_once() {
    let outcome = run(&Settings::default(), &Env::default(), &plain("Vieetj Nam ddepj quas the "), Schedule::Sync);
    assert_eq!(outcome.marked_words, 3, "Việt, đẹp, quá");
}

#[test]
fn a_stalled_sender_does_not_hold_the_keyboard() {
    // Dokey's events never arrive (a hung sender): after the timeout the
    // user's keys pass again, and nothing stays stuck.
    let telex = Settings::default();
    let mut world = World::new(&telex, &Env::default());
    for input in plain("aa") {
        world.input(input); // the second "a" is swallowed: an edit is queued
    }
    world.input(key(VK_LCONTROL, false)); // waits behind the edit
    world.input(Input::Wait(5));
    world.system.now += PENDING_TIMEOUT_MS + 50; // (no drain: the sender is stuck)
    world.input(key(VK_LCONTROL, true)); // the timeout is over: passes
    for input in plain("n bc") {
        world.input(input);
    }
    assert_eq!(world.system.app.committed(), "an bc", "keys pass again");
    world.drain(); // the sender wakes up at last
    let outcome = world.outcome();
    assert!(outcome.stuck.is_empty(), "a late Ctrl-down must not arrive after its key-up: {outcome:?}");
    assert_eq!(outcome.pending, 0);
    // And typing works as before.
    for input in plain(" aan") {
        world.input(input);
        world.drain();
    }
    assert!(world.system.app.committed().ends_with(" ân"));
}

// ---- random scenarios -----------------------------------------------------------------------

const CORPUS: &str = include_str!("../../../crates/dokey-core/tests/data/vietnamese_telex.txt");
const VNI_WORDS: [&str; 12] = [
    "Vie65t",
    "d9u7o7ng2",
    "tie61ng",
    "ngu7o7i2",
    "ho2a",
    "khoe3",
    "thuy1",
    "d9o64",
    "an8",
    "a6m",
    "u7o7c1",
    "nghie6ng",
];
const ENGLISH_WORDS: [&str; 10] =
    ["windows", "the", "Google", "class", "address", "off", "wow", "test", "README", "https"];
const KOREAN_WORDS: [&str; 8] = ["dkssud", "gktpdy", "gksrnr", "Rk", "dhk", "rkqt", "T", "dlqslek"];
const PUNCTUATION: [&str; 10] = [" ", " ", " ", ", ", ". ", "!", "? ", ";", "-", "\""];

struct Scenario {
    settings: Settings,
    env: Env,
    inputs: Vec<Input>,
}

fn telex_words() -> Vec<&'static str> {
    CORPUS
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(" | "))
        .flat_map(|(keys, _)| keys.split(' '))
        .filter(|word| word.chars().all(|ch| key_for(ch).is_some()))
        .collect()
}

fn scenario(seed: u64, words: &[&'static str]) -> Scenario {
    let mut rng = Rng::new(seed);
    let mut settings = Settings {
        method: if rng.chance(30) { InputMethod::Vni } else { InputMethod::Telex },
        language: if rng.chance(12) { Language::Korean } else { Language::Vietnamese },
        hotkey: if rng.chance(50) { Hotkey::AltZ } else { Hotkey::CtrlShift },
        selection_guard: rng.pick(&[SELECTION_GUARD, SELECTION_GUARD, 0, GUARD_DELETE]),
        check_spelling: rng.chance(80),
        modern_tone: rng.chance(50),
        quick_telex: rng.chance(30),
        esc_undo: rng.chance(60),
        macros_enabled: rng.chance(70),
        macros: "btw = by the way\nvn = Việt Nam\nsm = 😀 ok\nko = không".into(),
        chromium_pause_ms: rng.pick(&[0, 12, 40]),
        ..Settings::default()
    };
    if rng.chance(5) {
        settings.vietnamese = false;
    }
    let chromium = rng.chance(45);
    let pool: &[&str] = match (settings.language, settings.method) {
        (Language::Korean, _) => &KOREAN_WORDS,
        (_, InputMethod::Vni) => &VNI_WORDS,
        _ => words,
    };
    let env = Env {
        chromium,
        google_docs: chromium && rng.chance(35),
        completion: if rng.chance(25) { rng.pick(pool).to_lowercase() + "xyz" } else { String::new() },
        initial: if rng.chance(30) { "abc def ".into() } else { String::new() },
    };

    let mut typist = Typist::new(seed ^ 0xABCD, rng.pick(&[0, 30, 80]), rng.pick(&[0, 10, 40]));
    for _ in 0..4 + rng.below(30) {
        match rng.below(100) {
            0..=44 => {
                let word = if rng.chance(15) { rng.pick(&ENGLISH_WORDS) } else { rng.pick(pool) };
                typist.text(word);
                typist.text(rng.pick(&PUNCTUATION));
            }
            45..=54 => {
                for _ in 0..1 + rng.below(4) {
                    let ch = rng.pick(&[
                        'a', 'e', 'o', 'u', 'd', 'w', 's', 'f', 'j', 'x', 'r', 'z', 'A', 'D', '1', '6', '9', '[', ']',
                    ]);
                    typist.text(&ch.to_string());
                }
            }
            55..=62 => {
                for _ in 0..1 + rng.below(3) {
                    typist.tap(VK_BACK, false);
                }
            }
            63..=65 => typist.tap(VK_RETURN, false),
            66 => typist.chord(&[VK_LSHIFT], VK_RETURN),
            67..=68 => typist.tap(VK_TAB, false),
            69..=71 => typist.tap(VK_ESCAPE, false),
            72..=75 => typist.tap(rng.pick(&[VK_LEFT, VK_RIGHT, VK_HOME, VK_END, VK_DELETE, VK_NUMLOCK]), false),
            76..=81 => {
                let modifier = rng.pick(&[VK_LCONTROL, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_LWIN]);
                let vk = rng.pick(&['S' as u32, 'A' as u32, 'V' as u32, VK_BACK, VK_RETURN, VK_TAB]);
                typist.chord(&[modifier], vk);
            }
            82..=83 => typist.combo(&[VK_LCONTROL, VK_LSHIFT]),
            84 => typist.combo(&[VK_RSHIFT, VK_RCONTROL]),
            85 => typist.chord(&[VK_LMENU], 'Z' as u32),
            86..=89 => {
                for _ in 0..1 + rng.below(3) {
                    typist.release();
                    typist.out.push(Input::Packet(rng.pick(&['é', 'ß', '😀', 'x', '한', ' '])));
                }
            }
            90..=92 => {
                typist.release();
                typist.set_shift(false);
                typist.out.push(Input::Click(rng.below(50) as u32));
            }
            93..=95 => typist.hold(rng.pick(&['A' as u32, 'O' as u32, VK_BACK, VK_SPACE]), 1 + rng.below(4)),
            _ => typist.out.push(Input::Wait(50 + rng.below(600))),
        }
    }
    Scenario { settings, env, inputs: typist.finish() }
}

/// The inputs in a form that fits on a few lines.
fn show(inputs: &[Input]) -> String {
    inputs
        .iter()
        .map(|input| match *input {
            Input::Key { vk, up } => format!("{}{vk:02X}", if up { '-' } else { '+' }),
            Input::Packet(ch) => format!("P{ch}"),
            Input::Click(position) => format!("C{position}"),
            Input::Wait(ms) => format!("W{ms}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn a_slow_sender_changes_nothing() {
    let words = telex_words();
    assert!(words.len() > 200, "the corpus is there");
    let mut failures = Vec::new();
    let mut deferred_runs = 0;
    for seed in 0..6000 {
        let Scenario { settings, env, inputs } = scenario(seed, &words);
        let reference = run(&settings, &env, &inputs, Schedule::Sync);
        assert!(reference.stuck.is_empty() && reference.pending == 0, "seed {seed}: {reference:?}");
        for lag in [30, 75, 97] {
            let outcome = run(&settings, &env, &inputs, Schedule::Async { seed: seed * 31 + lag, lag });
            deferred_runs += 1;
            if outcome != reference {
                failures.push(format!(
                    "seed {seed} lag {lag} {:?}/{:?} guard {:#x} chromium {} docs {} completion {:?}\n  keys: {}\n  sync:  {reference:?}\n  async: {outcome:?}",
                    settings.language,
                    settings.method,
                    settings.selection_guard,
                    env.chromium,
                    env.google_docs,
                    env.completion,
                    show(&inputs),
                ));
                break;
            }
        }
        if failures.len() >= 5 {
            break;
        }
    }
    assert!(
        failures.is_empty(),
        "{} scenario(s) depend on the sender's speed:\n{}",
        failures.len(),
        failures.join("\n")
    );
    println!("a_slow_sender_changes_nothing: {deferred_runs} delayed runs match their instant run");
}

/// Plain typing through hook, sender and application gives what the engine
/// alone gives: nothing is lost or doubled on the way.
#[test]
fn the_pipeline_matches_the_engine() {
    let words = telex_words();
    let mut checked = 0;
    for seed in 0..3000 {
        let mut rng = Rng::new(seed + 77);
        let settings = Settings {
            method: if rng.chance(30) { InputMethod::Vni } else { InputMethod::Telex },
            language: if rng.chance(15) { Language::Korean } else { Language::Vietnamese },
            check_spelling: rng.chance(80),
            modern_tone: rng.chance(50),
            quick_telex: rng.chance(30),
            esc_undo: rng.chance(50),
            selection_guard: rng.pick(&[SELECTION_GUARD, 0, GUARD_DELETE]),
            ..Settings::default()
        };
        let pool: &[&str] = match (settings.language, settings.method) {
            (Language::Korean, _) => &KOREAN_WORDS,
            (_, InputMethod::Vni) => &VNI_WORDS,
            _ => &words,
        };
        let mut keys = String::new();
        for _ in 0..3 + rng.below(25) {
            match rng.below(100) {
                0..=59 => keys += rng.pick(pool),
                60..=69 => keys += rng.pick(&ENGLISH_WORDS),
                70..=79 => {
                    keys.push(rng.pick(&['a', 'w', 'd', 's', 'f', 'j', 'z', 'A', 'W', '1', '9', '[', '}', 'o', 'e']))
                }
                80..=89 => keys.push('\u{8}'),
                90..=92 => keys.push('\n'),
                93..=94 => keys.push('\t'),
                _ => keys.push('\u{1b}'),
            }
            if rng.chance(60) {
                keys += rng.pick(&PUNCTUATION);
            }
        }
        let expected = engine_reference(&settings, &keys);
        let mut typist = Typist::new(seed, rng.pick(&[0, 50]), 5);
        typist.text(&keys);
        let inputs = typist.finish();
        for schedule in [Schedule::Sync, Schedule::Async { seed, lag: 85 }] {
            let outcome = run(&settings, &Env { chromium: seed % 2 == 0, ..Env::default() }, &inputs, schedule);
            assert_eq!(outcome.text, expected, "seed {seed} {schedule:?} {:?} keys {keys:?}", settings.method);
            assert!(outcome.commands.is_empty() && outcome.stuck.is_empty(), "seed {seed}: {outcome:?}");
            checked += 1;
        }
    }
    println!("the_pipeline_matches_the_engine: {checked} runs");
}

/// Any stream of key events at all: nothing panics, every job is delivered,
/// and the hook swallows a key-up only after it swallowed the key-down.
#[test]
fn random_key_events_never_break_the_hook() {
    for seed in 0..3000 {
        let mut rng = Rng::new(seed + 5000);
        let settings = Settings {
            language: if rng.chance(30) { Language::Korean } else { Language::Vietnamese },
            method: if rng.chance(50) { InputMethod::Vni } else { InputMethod::Telex },
            hotkey: if rng.chance(50) { Hotkey::AltZ } else { Hotkey::CtrlShift },
            esc_undo: rng.chance(50),
            ..Settings::default()
        };
        let mut world = World::new(&settings, &Env { chromium: rng.chance(50), ..Env::default() });
        let mut down = [false; 256];
        for _ in 0..200 {
            let vk = match rng.below(10) {
                0..=4 => 0x41 + rng.below(26) as u32,
                5 => rng.pick(&[VK_LSHIFT, VK_RSHIFT, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_LWIN, VK_SHIFT]),
                6 => rng.pick(&[VK_BACK, VK_RETURN, VK_SPACE, VK_ESCAPE, VK_TAB, VK_CAPITAL, VK_HANGUL, VK_PACKET]),
                _ => rng.below(256) as u32,
            };
            let up = rng.chance(45);
            let swallowed_before = world.system.queue.len();
            let key = Key { vk, scan: rng.below(0x10000) as u32, extended: rng.chance(10), extra: 0 };
            let swallowed = world.logic.on_key(&key, up, &mut world.system);
            if !swallowed {
                world.system.deliver(&key, up, false);
            }
            let queued = world.system.queue.len() > swallowed_before;
            assert!(!queued || swallowed, "seed {seed}: a job was queued for a key that also passed");
            down[vk as usize] = !up;
            if rng.chance(40) {
                world.sender_step();
            }
            world.system.now += rng.below(40);
        }
        // Let go of everything, then let the sender finish.
        for vk in 0..256u32 {
            if down[vk as usize] {
                world.input(key(vk, true));
            }
        }
        world.drain();
        let outcome = world.outcome();
        assert_eq!(outcome.pending, 0, "seed {seed}");
        assert!(outcome.stuck.is_empty(), "seed {seed}: stuck keys {:?}", outcome.stuck);
    }
}
