// Dokey Core - shared test helpers.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The helpers that compute expected results are written independently of the
// engine: they do not call its parser, tone placement or key encoder.

#![allow(dead_code)]

use dokey_core::vietnamese::{compose_letter, decompose_letter, Tone};
use dokey_core::{Edit, Engine, Options};

/// Collects failures so one run reports many of them, then panics.
pub struct Failures {
    name: &'static str,
    total: usize,
    failed: Vec<String>,
}

impl Failures {
    pub fn new(name: &'static str) -> Failures {
        Failures { name, total: 0, failed: Vec::new() }
    }

    pub fn compare(&mut self, label: &str, keys: &str, got: &str, expected: &str) {
        self.total += 1;
        if got != expected {
            self.failed.push(format!("[{label}] {:<24} => {got:?} (expected {expected:?})", show_keys(keys)));
        }
    }

    pub fn check(&mut self, label: &str, keys: &str, expected: &str, options: &Options) {
        let got = Engine::simulate(keys, options);
        self.compare(label, keys, &got, expected);
    }

    pub fn fail(&mut self, message: String) {
        self.total += 1;
        self.failed.push(message);
    }

    pub fn pass(&mut self) {
        self.total += 1;
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn finish(self) {
        if self.failed.is_empty() {
            println!("{}: {} checks passed", self.name, self.total);
            return;
        }
        let shown: Vec<&str> = self.failed.iter().take(60).map(String::as_str).collect();
        panic!("{}: {} of {} checks failed\n{}", self.name, self.failed.len(), self.total, shown.join("\n"));
    }
}

/// Keys with Backspace and Esc made visible.
pub fn show_keys(keys: &str) -> String {
    keys.chars()
        .map(|c| match c {
            '\u{8}' => '⌫',
            '\u{1b}' => '⎋',
            other => other,
        })
        .collect()
}

/// A text field as an application sees Dokey: it only receives the edits.
#[derive(Default)]
pub struct Screen {
    pub text: Vec<char>,
}

impl Screen {
    /// Applies the result of a key press that types `typed` when it passes.
    pub fn key(&mut self, edit: &Edit, typed: char) {
        if edit.handled {
            self.apply(edit);
        } else {
            self.text.push(typed);
        }
    }

    /// Applies the result of Backspace.
    pub fn backspace(&mut self, edit: &Edit) {
        if edit.handled {
            self.apply(edit);
        } else {
            self.text.pop();
        }
    }

    pub fn apply(&mut self, edit: &Edit) {
        if edit.handled {
            self.text.truncate(self.text.len().saturating_sub(edit.backspaces));
            self.text.extend(edit.insert.chars());
        }
    }

    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
}

/// Like `Engine::simulate`, but the way a platform with edit support drives
/// the engine: `\u{8}` = Backspace through `backspace_edit()`, `\u{1b}` = Esc
/// (undo).
pub fn drive(engine: &mut Engine, keys: &str) -> String {
    let mut screen = Screen::default();
    for c in keys.chars() {
        match c {
            '\u{8}' => screen.backspace(&engine.backspace_edit()),
            '\u{1b}' => screen.apply(&engine.undo()),
            _ => screen.key(&engine.key(c), c),
        }
    }
    screen.text()
}

const TELEX_TONE_KEYS: [&str; 6] = ["", "s", "f", "r", "x", "j"];
const VNI_TONE_KEYS: [&str; 6] = ["", "1", "2", "3", "4", "5"];

/// Telex keys that a person would type for `word` (marks right after the
/// letter, tone at the end).
pub fn telex_keys(word: &str, tone: usize) -> String {
    let mut out = String::new();
    for c in word.chars() {
        match c {
            'â' => out.push_str("aa"),
            'ê' => out.push_str("ee"),
            'ô' => out.push_str("oo"),
            'ă' => out.push_str("aw"),
            'ơ' => out.push_str("ow"),
            'ư' => out.push_str("uw"),
            'đ' => out.push_str("dd"),
            other => out.push(other),
        }
    }
    out + TELEX_TONE_KEYS[tone]
}

/// VNI keys for `word`: the mark digit right after its letter, tone at the end.
pub fn vni_keys(word: &str, tone: usize) -> String {
    let mut out = String::new();
    for c in word.chars() {
        match c {
            'â' => out.push_str("a6"),
            'ê' => out.push_str("e6"),
            'ô' => out.push_str("o6"),
            'ă' => out.push_str("a8"),
            'ơ' => out.push_str("o7"),
            'ư' => out.push_str("u7"),
            'đ' => out.push_str("d9"),
            other => out.push(other),
        }
    }
    out + VNI_TONE_KEYS[tone]
}

pub fn is_vowel(c: char) -> bool {
    "aăâeêioôơuưy".contains(c)
}

/// Where the nucleus of a toneless syllable starts and ends (in characters).
pub fn nucleus(word: &[char]) -> (usize, usize) {
    let vowel_at = |i: usize| word.get(i).copied().is_some_and(is_vowel);
    let mut start = 0;
    if word.len() > 2 && (word[..2] == ['q', 'u'] || word[..2] == ['g', 'i']) && vowel_at(2) {
        start = 2;
    } else {
        while start < word.len() && !is_vowel(word[start]) {
            start += 1;
        }
    }
    let mut end = start;
    while vowel_at(end) {
        end += 1;
    }
    (start, end)
}

/// Expected placement of a tone on a toneless lower-case syllable.
pub fn expected_with_tone(word: &str, tone: usize, modern: bool) -> String {
    if tone == 0 {
        return word.to_string();
    }
    let mut chars: Vec<char> = word.chars().collect();
    let (start, end) = nucleus(&chars);
    let run = &chars[start..end];
    let position = if let Some(marked) = run.iter().rposition(|c| "ăâêôơư".contains(*c)) {
        marked
    } else if end < chars.len() {
        run.len() - 1
    } else if run.len() == 3 {
        1
    } else if run.len() == 2 {
        let pair: String = run.iter().collect();
        usize::from(modern && matches!(pair.as_str(), "oa" | "oe" | "uy"))
    } else {
        0
    };
    let target = start + position;
    let d = decompose_letter(chars[target]).expect("a Vietnamese vowel");
    chars[target] = compose_letter(d.base, d.mark, Tone::ALL[tone], false);
    chars.into_iter().collect()
}

/// Does the syllable end in a stop consonant (only sắc and nặng allowed)?
pub fn is_stop(word: &str) -> bool {
    ["c", "ch", "p", "t", "k"].iter().any(|end| word.ends_with(end))
}

/// Is the syllable a word only with a tone? True for the stop finals c, ch, p, t
/// (mất, mật, never "mât"); final k is also written without one (Đăk Hà).
pub fn needs_tone(word: &str) -> bool {
    is_stop(word) && !word.ends_with('k')
}

/// The tones a finished syllable can carry, as indexes into `Tone::ALL`.
pub fn tones(syllable: &str) -> impl Iterator<Item = usize> + '_ {
    (0..=5).filter(move |&tone| match tone {
        0 => !needs_tone(syllable),
        1 | 5 => true,
        _ => !is_stop(syllable),
    })
}

/// A small deterministic random number generator (xorshift64*), so failures
/// reproduce from the seed.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    pub fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}
