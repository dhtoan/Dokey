// Dokey Core - Vietnamese input engine.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Design: the engine keeps the raw keys of the current word and, after every
// key, re-derives the whole word from scratch (see SPEC.md). Because the
// derivation is a pure function of the keys, there is no incremental state
// to drift out of sync with what is on screen.

use crate::vietnamese::{
    combining_tone, compose_letter, decompose_letter, is_compatible_syllable_prefix, is_syllable, is_syllable_prefix,
    is_vowel_base, marked_letter, Mark, Tone,
};

/// Longest word (in keys) the engine still transforms; longer tokens (URLs,
/// identifiers) pass through untouched.
pub const MAX_WORD_KEYS: usize = 32;

/// How the user types marks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMethod {
    #[default]
    Telex,
    Vni,
}

/// How the output is encoded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Encoding {
    /// Precomposed characters (NFC).
    #[default]
    Unicode,
    /// Precomposed base letters followed by a combining tone mark.
    UnicodeCombining,
}

/// Engine settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub method: InputMethod,
    pub encoding: Encoding,
    /// `true`: hoà, khoẻ, thuý. `false`: hòa, khỏe, thúy.
    pub modern_tone_style: bool,
    /// Show the typed keys when the word is not Vietnamese.
    pub check_spelling: bool,
    /// `cc gg kk nn pp qq tt` at the start of a word -> `ch gi kh ng ph qu th`.
    pub quick_telex: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            method: InputMethod::Telex,
            encoding: Encoding::Unicode,
            modern_tone_style: true,
            check_spelling: true,
            quick_telex: false,
        }
    }
}

/// A text shortcut: typing `key` then a word break inserts `text`
/// ("btw" -> "by the way").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Macro {
    pub key: String,
    pub text: String,
}

/// What the platform must do after a key press.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    /// `false`: let the original key through unchanged.
    pub handled: bool,
    /// Characters to delete before inserting.
    pub backspaces: usize,
    /// Text to insert.
    pub insert: String,
}

impl Edit {
    /// The original key goes through; nothing else happens.
    pub fn pass() -> Edit {
        Edit::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Letter {
    base: u8, // b'a'..=b'z', or a digit typed literally in VNI
    mark: Mark,
    upper: bool,
    standalone_w: bool, // "ư" created by a lone Telex w
}

// Which modifier keys were undone ("aaa", "ss", ...) and now type literally.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyClass {
    CircA = 0,
    CircE,
    CircO,
    Horn,
    Breve,
    Stroke,
    Tone,
}
const CLASS_COUNT: usize = 7;

#[derive(Clone, Debug, Default)]
struct Word {
    letters: Vec<Letter>,
    tone: Tone,
    disabled: [bool; CLASS_COUNT],
    typed: Vec<char>,           // what to show if the word is not Vietnamese
    undid: bool,                // the last key cancelled a modifier
    applied: Option<KeyClass>,  // class applied by the current key
    previous: Option<KeyClass>, // class applied by the previous key
}

impl Word {
    fn is_disabled(&self, class: KeyClass) -> bool {
        self.disabled[class as usize]
    }

    fn disable(&mut self, class: KeyClass) {
        self.disabled[class as usize] = true;
    }

    fn append_literal(&mut self, key: char) {
        let upper = key.is_ascii_uppercase();
        let base = key.to_ascii_lowercase() as u8;
        self.letters.push(Letter { base, mark: Mark::None, upper, standalone_w: false });
    }
}

fn lower_marked(letters: &[Letter]) -> String {
    letters.iter().map(|l| marked_letter(l.base, l.mark)).collect()
}

/// `[begin, end)` of the vowel nucleus, skipping the u of "qu" and the i of "gi".
fn vowel_run(w: &[Letter]) -> (usize, usize) {
    let n = w.len();
    let vowel_at = |i: usize| i < n && is_vowel_base(w[i].base);
    let mut init = 0;
    // "qu" and "gi" before a vowel are initials: their u and i carry no tone.
    let qu = n > 2 && w[0].base == b'q' && w[1].base == b'u';
    let gi = n > 2 && w[0].base == b'g' && w[1].base == b'i' && w[1].mark == Mark::None;
    if (qu || gi) && vowel_at(2) {
        init = 2;
    } else {
        while init < n && !is_vowel_base(w[init].base) {
            init += 1;
        }
    }
    let mut end = init;
    while end < n && is_vowel_base(w[end].base) {
        end += 1;
    }
    (init, end)
}

fn has_vowel(w: &[Letter]) -> bool {
    let (b, e) = vowel_run(w);
    e > b
}

fn stop_final(w: &[Letter]) -> bool {
    let (b, e) = vowel_run(w);
    if e == b {
        return false;
    }
    matches!(lower_marked(&w[e..]).as_str(), "c" | "ch" | "p" | "t" | "k")
}

/// "ư" + "o" before a final consonant can only be "ươ": typing "uwon" means
/// "ươn", not a word that cannot exist ("ưon").
fn complete_uo(w: &mut [Letter]) {
    for i in 0..w.len().saturating_sub(2) {
        let (u, o, next) = (w[i], w[i + 1], w[i + 2].base);
        if u.base == b'u'
            && u.mark == Mark::Horn
            && o.base == b'o'
            && o.mark == Mark::None
            && matches!(next, b'n' | b'c' | b'i' | b'm' | b'p' | b't')
        {
            w[i + 1].mark = Mark::Horn;
        }
    }
}

fn tone_allowed(w: &[Letter], tone: Tone) -> bool {
    if tone == Tone::None {
        return true;
    }
    if !has_vowel(w) {
        return false;
    }
    if stop_final(w) {
        return tone == Tone::Acute || tone == Tone::Dot;
    }
    true
}

/// May this word still become a Vietnamese syllable?
fn plausible(w: &[Letter], tone: Tone, require_marks: bool) -> bool {
    if w.is_empty() {
        return true;
    }
    if !tone_allowed(w, tone) {
        return false;
    }
    let s = lower_marked(w);
    if is_syllable_prefix(&s) {
        return true;
    }
    if require_marks {
        return false;
    }
    // Accept if adding diacritics to the plain letters can still make a
    // syllable: "đuo" becomes đuôi, được (marks typed so far must match).
    is_compatible_syllable_prefix(&s)
}

fn tone_position(w: &[Letter], modern: bool) -> usize {
    let (b, e) = vowel_run(w);
    if e == b {
        return w.len();
    }
    // 1. A vowel with a diacritic takes the tone (the last one: ươ -> ơ).
    if let Some(i) = (b..e).rev().find(|&i| w[i].mark != Mark::None) {
        return i;
    }
    // 2. Closed syllable: last vowel of the nucleus.
    if e < w.len() {
        return e - 1;
    }
    // 3./4./5. Open syllable.
    match e - b {
        len if len >= 3 => b + 1,
        2 => {
            let (a, c) = (w[b].base, w[b + 1].base);
            let modern_pair = (a == b'o' && (c == b'a' || c == b'e')) || (a == b'u' && c == b'y');
            if modern && modern_pair {
                b + 1
            } else {
                b
            }
        }
        _ => b,
    }
}

struct Parser<'a> {
    options: &'a Options,
}

impl Parser<'_> {
    fn parse(&self, keys: &[char]) -> Word {
        let mut word = Word::default();
        for &k in keys {
            self.feed(&mut word, k);
        }
        word
    }

    fn ok(&self, letters: &[Letter], tone: Tone, require_marks: bool) -> bool {
        !self.options.check_spelling || plausible(letters, tone, require_marks)
    }

    /// Returns true if the key was consumed as a tone key.
    fn apply_tone(&self, w: &mut Word, tone: Tone, key: char) -> bool {
        if w.is_disabled(KeyClass::Tone) || !has_vowel(&w.letters) {
            return false;
        }
        if w.tone == tone && w.previous == Some(KeyClass::Tone) {
            // undo: "ass" -> "as"
            w.tone = Tone::None;
            w.disable(KeyClass::Tone);
            w.append_literal(key);
            w.undid = true;
            return true;
        }
        if w.tone == tone {
            return false;
        }
        if !self.ok(&w.letters, tone, false) {
            return false;
        }
        w.tone = tone;
        w.applied = Some(KeyClass::Tone);
        true
    }

    fn remove_tone(&self, w: &mut Word) -> bool {
        if w.is_disabled(KeyClass::Tone) || w.tone == Tone::None {
            return false;
        }
        w.tone = Tone::None;
        true
    }

    fn apply_circumflex(&self, w: &mut Word, class: KeyClass, key: char, bases: &[u8]) -> bool {
        if w.is_disabled(class) {
            return false;
        }
        let (b, e) = vowel_run(&w.letters);
        for i in (b..e).rev() {
            let letter = w.letters[i];
            if !bases.contains(&letter.base) {
                continue;
            }
            if letter.mark == Mark::Circumflex {
                // undo: "aaa" -> "aa"
                if w.previous != Some(class) {
                    return false;
                }
                w.letters[i].mark = Mark::None;
                w.disable(class);
                w.append_literal(key);
                w.undid = true;
                return true;
            }
            if letter.mark != Mark::None {
                continue;
            }
            let mut trial = w.letters.clone();
            trial[i].mark = Mark::Circumflex;
            if self.ok(&trial, w.tone, true) {
                w.letters = trial;
                w.applied = Some(class);
                return true;
            }
            return false;
        }
        false
    }

    /// Telex w / VNI 7 (horn) and VNI 8 (breve). Telex w also does breve on a.
    fn apply_horn_breve(&self, w: &mut Word, key: char, horn: bool, breve: bool, standalone: bool) -> bool {
        let class = if horn { KeyClass::Horn } else { KeyClass::Breve };
        if w.is_disabled(class) {
            return false;
        }
        let (b, e) = vowel_run(&w.letters);

        // Undo when every candidate already carries the mark.
        let marked: Vec<usize> = (b..e)
            .filter(|&i| {
                let mark = w.letters[i].mark;
                (horn && mark == Mark::Horn) || (breve && mark == Mark::Breve)
            })
            .collect();

        // u+o -> ươ together.
        for i in b..e.saturating_sub(1) {
            let (u, o) = (w.letters[i], w.letters[i + 1]);
            if horn && u.base == b'u' && o.base == b'o' {
                if u.mark == Mark::Horn && o.mark == Mark::Horn {
                    if w.previous != Some(class) {
                        return false;
                    }
                    return self.undo(w, class, key, &marked);
                }
                if (u.mark == Mark::None || u.mark == Mark::Horn) && o.mark == Mark::None {
                    let mut trial = w.letters.clone();
                    trial[i].mark = Mark::Horn;
                    trial[i + 1].mark = Mark::Horn;
                    if self.ok(&trial, w.tone, true) {
                        w.letters = trial;
                        w.applied = Some(class);
                        return true;
                    }
                }
            }
        }
        // Otherwise the last vowel that accepts the mark.
        let mut candidate = false;
        for i in (b..e).rev() {
            let letter = w.letters[i];
            let mark = if horn && (letter.base == b'o' || letter.base == b'u') {
                Mark::Horn
            } else if breve && letter.base == b'a' {
                Mark::Breve
            } else {
                continue;
            };
            candidate = true;
            if letter.mark != Mark::None {
                continue;
            }
            let mut trial = w.letters.clone();
            trial[i].mark = mark;
            if self.ok(&trial, w.tone, true) {
                w.letters = trial;
                w.applied = Some(class);
                return true;
            }
        }
        if !marked.is_empty() && w.previous == Some(class) {
            return self.undo(w, class, key, &marked);
        }
        // Telex: a lone w is "ư" (nhw -> như).
        if standalone && !candidate && e == b {
            let mut trial = w.letters.clone();
            trial.push(Letter { base: b'u', mark: Mark::Horn, upper: key == 'W', standalone_w: true });
            if self.ok(&trial, w.tone, true) {
                w.letters = trial;
                w.applied = Some(class);
                return true;
            }
        }
        false
    }

    fn undo(&self, w: &mut Word, class: KeyClass, key: char, marked: &[usize]) -> bool {
        let mut replaced_standalone = false;
        for &index in marked.iter().rev() {
            let letter = &mut w.letters[index];
            if letter.standalone_w {
                // "ww" -> "w"
                *letter = Letter { base: b'w', mark: Mark::None, upper: letter.upper, standalone_w: false };
                replaced_standalone = true;
            } else {
                letter.mark = Mark::None;
            }
        }
        w.disable(class);
        if !replaced_standalone {
            w.append_literal(key);
        }
        w.undid = true;
        true
    }

    fn apply_stroke(&self, w: &mut Word, key: char) -> bool {
        if w.is_disabled(KeyClass::Stroke) || w.letters.first().map(|l| l.base) != Some(b'd') {
            return false;
        }
        if w.letters[0].mark == Mark::Stroke {
            // "ddd" -> "dd"
            if w.previous != Some(KeyClass::Stroke) {
                return false;
            }
            w.letters[0].mark = Mark::None;
            w.disable(KeyClass::Stroke);
            w.append_literal(key);
            w.undid = true;
            return true;
        }
        let mut trial = w.letters.clone();
        trial[0].mark = Mark::Stroke;
        if !self.ok(&trial, w.tone, true) {
            return false;
        }
        w.letters = trial;
        w.applied = Some(KeyClass::Stroke);
        true
    }

    fn feed(&self, w: &mut Word, k: char) {
        let lower = k.to_ascii_lowercase();
        w.undid = false;
        w.previous = w.applied.take();
        let used = match self.options.method {
            InputMethod::Telex => {
                let used = match lower {
                    's' => self.apply_tone(w, Tone::Acute, k),
                    'f' => self.apply_tone(w, Tone::Grave, k),
                    'r' => self.apply_tone(w, Tone::Hook, k),
                    'x' => self.apply_tone(w, Tone::Tilde, k),
                    'j' => self.apply_tone(w, Tone::Dot, k),
                    'z' => self.remove_tone(w),
                    'a' => self.apply_circumflex(w, KeyClass::CircA, k, b"a"),
                    'e' => self.apply_circumflex(w, KeyClass::CircE, k, b"e"),
                    'o' => self.apply_circumflex(w, KeyClass::CircO, k, b"o"),
                    'w' => self.apply_horn_breve(w, k, true, true, true),
                    'd' => self.apply_stroke(w, k),
                    _ => false,
                };
                // Telex w both horns and breves: share one undo state.
                if lower == 'w' && (w.is_disabled(KeyClass::Horn) || w.is_disabled(KeyClass::Breve)) {
                    w.disable(KeyClass::Horn);
                    w.disable(KeyClass::Breve);
                }
                used
            }
            InputMethod::Vni => match lower {
                '1' => self.apply_tone(w, Tone::Acute, k),
                '2' => self.apply_tone(w, Tone::Grave, k),
                '3' => self.apply_tone(w, Tone::Hook, k),
                '4' => self.apply_tone(w, Tone::Tilde, k),
                '5' => self.apply_tone(w, Tone::Dot, k),
                '0' => self.remove_tone(w),
                '6' => self.apply_circumflex(w, KeyClass::CircA, k, b"aeo"),
                '7' => self.apply_horn_breve(w, k, true, false, false),
                '8' => self.apply_horn_breve(w, k, false, true, false),
                '9' => self.apply_stroke(w, k),
                _ => false,
            },
        };
        if !used {
            w.append_literal(k);
        }
        // An undo key replaces the modifier key it cancels ("aaa" -> "aa").
        if !w.undid {
            w.typed.push(k);
        }
    }
}

/// Was a tone key cancelled by repeating it ("ss", "rr", "ff"...)? Also
/// returns what the word shows when it is not Vietnamese.
fn tone_undone(keys: &[char], options: &Options) -> (bool, Vec<char>) {
    let word = Parser { options }.parse(keys);
    (word.is_disabled(KeyClass::Tone), word.typed)
}

fn is_word_key(ch: char, method: InputMethod) -> bool {
    ch.is_ascii_alphabetic() || (method == InputMethod::Vni && ch.is_ascii_digit())
}

fn upper_string(text: &str) -> String {
    text.chars().flat_map(char::to_uppercase).collect()
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Removes the tone of every letter, keeping diacritics and case.
fn without_tones(text: &[char]) -> Vec<char> {
    text.iter()
        .map(|&c| match decompose_letter(c) {
            Some(d) => compose_letter(d.base, d.mark, Tone::None, d.upper),
            None => c,
        })
        .collect()
}

/// Canonical keys that produce `text` (used to resume after Backspace).
fn encode_keys(text: &[char], method: InputMethod) -> Option<Vec<char>> {
    let mut keys = Vec::with_capacity(text.len() + 4);
    let mut tone = Tone::None;
    for &c in text {
        if c.is_ascii_digit() {
            keys.push(c);
            continue;
        }
        let d = decompose_letter(c)?;
        if d.tone != Tone::None {
            tone = d.tone;
        }
        let base = d.base as char;
        keys.push(if d.upper { base.to_ascii_uppercase() } else { base });
        let mark_key = match (method, d.mark) {
            (_, Mark::None) => None,
            (InputMethod::Telex, Mark::Circumflex) => Some(base),
            (InputMethod::Telex, Mark::Breve | Mark::Horn) => Some('w'),
            (InputMethod::Telex, Mark::Stroke) => Some('d'),
            (InputMethod::Vni, Mark::Circumflex) => Some('6'),
            (InputMethod::Vni, Mark::Horn) => Some('7'),
            (InputMethod::Vni, Mark::Breve) => Some('8'),
            (InputMethod::Vni, Mark::Stroke) => Some('9'),
        };
        keys.extend(mark_key);
    }
    let tone_key = match (method, tone) {
        (_, Tone::None) => None,
        (InputMethod::Telex, Tone::Acute) => Some('s'),
        (InputMethod::Telex, Tone::Grave) => Some('f'),
        (InputMethod::Telex, Tone::Hook) => Some('r'),
        (InputMethod::Telex, Tone::Tilde) => Some('x'),
        (InputMethod::Telex, Tone::Dot) => Some('j'),
        (InputMethod::Vni, Tone::Acute) => Some('1'),
        (InputMethod::Vni, Tone::Grave) => Some('2'),
        (InputMethod::Vni, Tone::Hook) => Some('3'),
        (InputMethod::Vni, Tone::Tilde) => Some('4'),
        (InputMethod::Vni, Tone::Dot) => Some('5'),
    };
    keys.extend(tone_key);
    Some(keys)
}

/// The Vietnamese input engine: feed it keys, apply the edits it returns.
#[derive(Clone, Debug, Default)]
pub struct Engine {
    options: Options,
    macros: Vec<Macro>,
    raw: Vec<char>,     // keys of the current word, as the parser reads them
    typed: Vec<char>,   // keys exactly as typed (for undo)
    display: Vec<char>, // what is on screen for the current word
    literal: bool,      // after undo: the rest of the word is typed as is
    // The previous word, while only one space follows it (for reopening).
    previous: Option<Previous>,
}

#[derive(Clone, Debug)]
struct Previous {
    raw: Vec<char>,
    typed: Vec<char>,
    display: Vec<char>,
}

impl Engine {
    pub fn new(options: Options) -> Engine {
        Engine { options, ..Engine::default() }
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Changes the settings and starts a new word.
    pub fn set_options(&mut self, options: Options) {
        self.options = options;
        self.reset();
    }

    /// Text shortcuts, expanded when a word break follows the key (the case of
    /// the typed key decides the case: btw, Btw, BTW). An empty list turns
    /// them off.
    pub fn set_macros(&mut self, macros: &[Macro]) {
        self.macros = macros
            .iter()
            .filter(|m| !m.key.is_empty() && m.key.chars().count() <= MAX_WORD_KEYS)
            .map(|m| Macro { key: m.key.to_ascii_lowercase(), text: m.text.clone() })
            .collect();
    }

    /// The word currently shown, as the engine believes it (for tests and
    /// debugging).
    pub fn current_word(&self) -> String {
        self.display.iter().collect()
    }

    /// Start a new word: call on mouse clicks, focus/app changes, arrow keys,
    /// shortcuts and anything else that moves the caret.
    pub fn reset(&mut self) {
        self.end_word();
        self.previous = None;
    }

    fn end_word(&mut self) {
        self.raw.clear();
        self.typed.clear();
        self.display.clear();
        self.literal = false;
    }

    fn expand_macro(&mut self, break_key: char) -> Option<Edit> {
        if self.macros.is_empty() || self.typed.is_empty() || self.literal {
            return None;
        }
        let key: String = self.typed.iter().map(char::to_ascii_lowercase).collect();
        let uppers = self.typed.iter().filter(|c| c.is_ascii_uppercase()).count();
        let found = self.macros.iter().find(|m| m.key == key)?;
        let mut text = if uppers == self.typed.len() && self.typed.len() > 1 {
            upper_string(&found.text) // BTW -> BY THE WAY
        } else if uppers > 0 && self.typed[0].is_ascii_uppercase() {
            capitalize(&found.text) // Btw -> By the way
        } else {
            found.text.clone()
        };
        text.push(break_key);
        Some(self.commit(text.chars().collect(), Some(break_key)))
    }

    fn render(&self, keys: &[char], word_ended: bool) -> Vec<char> {
        let mut w = Parser { options: &self.options }.parse(keys);
        complete_uo(&mut w.letters);
        let check = self.options.check_spelling;
        if check && !plausible(&w.letters, w.tone, false) {
            return w.typed; // not Vietnamese: show what was typed
        }

        // "ươ" cannot end a syllable: at the end of the word it must be "uơ" (thuở, huơ).
        let n = w.letters.len();
        if word_ended && n >= 2 {
            let (u, o) = (w.letters[n - 2], w.letters[n - 1]);
            if u.base == b'u' && u.mark == Mark::Horn && !u.standalone_w && o.base == b'o' && o.mark == Mark::Horn {
                w.letters[n - 2].mark = Mark::None;
            }
        }
        // A finished word must be a whole syllable, not just the start of one
        // ("use" stays "use" rather than "úe"). Vowel-less words (đ) are kept.
        if word_ended && check && has_vowel(&w.letters) && !is_syllable(&lower_marked(&w.letters)) {
            return w.typed;
        }
        // A syllable that ends in c, ch, p or t is a word only with a sắc or nặng
        // tone: "data" must not stay "dât", nor "root" "rôt". Final k is left alone,
        // names from the Central Highlands are also written without a tone (Đăk Hà).
        if word_ended && check && w.tone == Tone::None && stop_final(&w.letters) && w.letters[n - 1].base != b'k' {
            return w.typed;
        }

        let tone_pos = if w.tone == Tone::None { n } else { tone_position(&w.letters, self.options.modern_tone_style) };
        let mut out = Vec::with_capacity(n + 1);
        for (i, letter) in w.letters.iter().enumerate() {
            if !letter.base.is_ascii_lowercase() {
                // A VNI digit typed literally stays a digit.
                out.push(letter.base as char);
                continue;
            }
            let toned = i == tone_pos;
            if toned && self.options.encoding == Encoding::UnicodeCombining {
                out.push(compose_letter(letter.base, letter.mark, Tone::None, letter.upper));
                out.extend(combining_tone(w.tone));
            } else {
                let tone = if toned { w.tone } else { Tone::None };
                out.push(compose_letter(letter.base, letter.mark, tone, letter.upper));
            }
        }
        out
    }

    /// Turns "the word on screen becomes `next`" into an edit. `typed` is the
    /// key being pressed: when the edit is just that key, it passes through.
    fn commit(&mut self, next: Vec<char>, typed: Option<char>) -> Edit {
        let common = self.display.iter().zip(&next).take_while(|(a, b)| a == b).count();
        let backspaces = self.display.len() - common;
        let insert = &next[common..];
        let plain_key = backspaces == 0 && insert.len() == 1 && Some(insert[0]) == typed;
        let edit =
            if plain_key { Edit::pass() } else { Edit { handled: true, backspaces, insert: insert.iter().collect() } };
        self.display = next;
        edit
    }

    /// A printable character typed by the user.
    pub fn key(&mut self, ch: char) -> Edit {
        if !is_word_key(ch, self.options.method) {
            return self.word_break(ch);
        }
        self.previous = None;
        if self.literal {
            // After undo, the rest of the word stays as typed.
            self.typed.push(ch);
            self.display.push(ch);
            return Edit::pass();
        }
        if self.raw.is_empty() && ch.is_ascii_digit() {
            return Edit::pass(); // a number, not a word
        }
        self.typed.push(ch);
        // Quick Telex: a doubled first consonant is a two-letter initial (cc -> ch).
        if self.options.quick_telex
            && self.options.method == InputMethod::Telex
            && self.raw.len() == 1
            && self.typed.len() == 2
        {
            const FROM: &[u8] = b"cgknpqt";
            const TO: &[u8] = b"hihghuh";
            let lower = ch.to_ascii_lowercase();
            if lower == self.raw[0].to_ascii_lowercase() {
                if let Some(i) = FROM.iter().position(|&c| c as char == lower) {
                    let second = TO[i] as char;
                    self.raw.push(if ch.is_ascii_uppercase() { second.to_ascii_uppercase() } else { second });
                    let next = self.render(&self.raw, false);
                    return self.commit(next, Some(ch));
                }
            }
        }
        self.raw.push(ch);
        if self.raw.len() > MAX_WORD_KEYS {
            // Long tokens (URLs, IDs): stop transforming.
            self.display.push(ch);
            return Edit::pass();
        }
        let next = self.render(&self.raw, false);
        self.commit(next, Some(ch))
    }

    /// Word break: space, punctuation, Telex digits... Apply end-of-word
    /// corrections, then let the break key through as part of the edit.
    fn word_break(&mut self, ch: char) -> Edit {
        let had_word = !self.display.is_empty();
        let expansion = self.expand_macro(ch);
        let expanded = expansion.is_some();
        let mut edit = expansion.unwrap_or_default();
        if !expanded && !self.literal && !self.raw.is_empty() && self.raw.len() <= MAX_WORD_KEYS {
            let mut done = self.render(&self.raw, true);
            // A longer word that is not Vietnamese and only lost a letter to a
            // cancelled tone key is English with a double letter when the
            // double ends the word or a vowel (or w) follows it: pass, message,
            // password. Show every key typed. Before a consonant the double
            // is the Telex way to type the letter once: "tesst" -> "test",
            // "marrketing" -> "marketing". Short "ass" -> "as" keeps it too.
            if self.typed.len() >= 4 && self.typed.len() == self.raw.len() {
                let (undone, shown) = tone_undone(&self.raw, &self.options);
                if undone && done == shown && done.len() < self.typed.len() {
                    // Keys up to and including the cancelling one.
                    let mut cancel = 2;
                    while cancel < self.raw.len() && !tone_undone(&self.raw[..cancel], &self.options).0 {
                        cancel += 1;
                    }
                    let next = self.raw.get(cancel).map(char::to_ascii_lowercase);
                    if next.is_none_or(|c| "aeiouwy".contains(c)) {
                        done = self.typed.clone();
                    }
                }
            }
            if done != self.display {
                let mut next = done;
                next.push(ch);
                edit = self.commit(next, Some(ch));
                self.display.pop(); // the break key is not part of the word
            }
        }
        // Remember the word while a single space follows it, so Backspace can reopen it.
        let remember = ch == ' ' && had_word && !expanded && !self.literal && self.raw.len() <= MAX_WORD_KEYS;
        self.previous = remember.then(|| Previous {
            raw: self.raw.clone(),
            typed: self.typed.clone(),
            display: self.display.clone(),
        });
        self.end_word();
        edit
    }

    /// The user pressed Backspace. The platform lets the key through; the
    /// engine only updates its view of the current word.
    pub fn backspace(&mut self) {
        self.backspace_impl(false);
    }

    /// Backspace for platforms that can apply an edit. If `handled` is set the
    /// platform swallows the Backspace and applies the edit instead (which
    /// already includes the deletion): the tone moved ("hoàn" -> "hòa" in the
    /// old style). Otherwise the Backspace goes through as usual.
    /// Backspace right after "word + space" reopens that word
    /// (xin ␣ ⌫ f -> xìn).
    pub fn backspace_edit(&mut self) -> Edit {
        self.backspace_impl(true)
    }

    fn backspace_impl(&mut self, allow_edit: bool) -> Edit {
        if self.display.is_empty() {
            // Deleting the single space after a word reopens that word.
            if self.raw.is_empty() {
                if let Some(previous) = self.previous.take() {
                    self.raw = previous.raw;
                    self.typed = previous.typed;
                    self.display = previous.display;
                    self.literal = self.raw.is_empty();
                    return Edit::pass();
                }
            }
            self.reset();
            return Edit::pass();
        }
        self.previous = None;
        if self.literal {
            self.display.pop();
            self.typed.pop();
            if self.display.is_empty() {
                self.end_word();
            }
            return Edit::pass();
        }
        if self.options.encoding != Encoding::Unicode {
            self.reset();
            return Edit::pass();
        }
        let remaining = &self.display[..self.display.len() - 1];
        let keys = match encode_keys(remaining, self.options.method) {
            Some(keys) if !remaining.is_empty() => keys,
            _ => {
                self.reset(); // cannot resume this word: the next key starts a new one
                return Edit::pass();
            }
        };
        let next = self.render(&keys, false);
        if next == remaining {
            self.display.pop();
            self.raw = keys.clone();
            self.typed = keys;
            return Edit::pass();
        }
        // Same letters, different tone position ("hoàn" -> "hòa" in the old
        // style): the platform applies the corrected word instead of a plain
        // Backspace. Anything else (a literal "w" that would turn into "ư")
        // is not a correction: start over.
        if allow_edit && next.len() == remaining.len() && without_tones(&next) == without_tones(remaining) {
            let edit = self.commit(next, None);
            self.raw = keys.clone();
            self.typed = keys;
            return edit;
        }
        self.reset();
        Edit::pass()
    }

    /// Undo the marks of the current word: show the keys exactly as typed
    /// (tiếng -> tieesng). Not handled when the word has no marks.
    pub fn undo(&mut self) -> Edit {
        if self.display.is_empty() || self.literal || self.typed == self.display {
            return Edit::pass();
        }
        let edit = self.commit(self.typed.clone(), None);
        self.literal = true;
        self.previous = None;
        edit
    }

    /// Convenience for tests and the CLI: type a whole string and return the
    /// final text, applying every edit to an in-memory buffer. `\u{8}` is
    /// Backspace. Characters that are not keys pass through unchanged.
    pub fn simulate(keys: &str, options: &Options) -> String {
        let mut engine = Engine::new(*options);
        let mut text: Vec<char> = Vec::with_capacity(keys.len());
        for c in keys.chars() {
            if c == '\u{8}' {
                text.pop();
                engine.backspace();
                continue;
            }
            let edit = engine.key(c);
            if !edit.handled {
                text.push(c);
                continue;
            }
            text.truncate(text.len().saturating_sub(edit.backspaces));
            text.extend(edit.insert.chars());
        }
        text.into_iter().collect()
    }
}
