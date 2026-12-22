// Dokey Core - Korean (Hangul) composition, 2-beolsik (두벌식) layout.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The tables below are public Unicode data: the jamo of the standard Korean
// 2-set keyboard (KS X 5002), the order of initials, medials and finals used
// by the precomposed syllables (U+AC00 + (initial * 21 + medial) * 28 + final),
// and the standard compound vowels and final consonant clusters.
//
// Like the Vietnamese rules, composition is a pure function of the keys of
// the current word: the engine re-derives the whole word after every key.

use crate::engine::Edit;

// Lower-case keys and the jamo they type; Shift changes only q w e r t o p.
const KEYS: &str = "qwertyuiopasdfghjklzxcvbnm";
const JAMO: &str = "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅋㅌㅊㅍㅠㅜㅡ";
const SHIFT_KEYS: &str = "qwertop";
const SHIFT_JAMO: &str = "ㅃㅉㄸㄲㅆㅒㅖ";

// Syllable order of initials (19) and finals (27, after "no final").
// Medials are U+314F..U+3163 in syllable order (ㅏ ㅐ ... ㅣ).
const INITIALS: &str = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
const FINALS: &str = "ㄱㄲㄳㄴㄵㄶㄷㄹㄺㄻㄼㄽㄾㄿㅀㅁㅂㅄㅅㅆㅇㅈㅊㅋㅌㅍㅎ";
const FIRST_VOWEL: char = '\u{314F}'; // ㅏ
const LAST_VOWEL: char = '\u{3163}'; // ㅣ
const SYLLABLE_BASE: u32 = 0xAC00;

/// A word longer than this starts over as a new word (its syllables stay on
/// screen but are no longer re-derived or split).
const MAX_WORD_KEYS: usize = 256;

#[rustfmt::skip]
const VOWEL_PAIRS: &[(char, char, char)] = &[
    ('ㅗ', 'ㅏ', 'ㅘ'), ('ㅗ', 'ㅐ', 'ㅙ'), ('ㅗ', 'ㅣ', 'ㅚ'), ('ㅜ', 'ㅓ', 'ㅝ'),
    ('ㅜ', 'ㅔ', 'ㅞ'), ('ㅜ', 'ㅣ', 'ㅟ'), ('ㅡ', 'ㅣ', 'ㅢ'),
];

#[rustfmt::skip]
const FINAL_PAIRS: &[(char, char, char)] = &[
    ('ㄱ', 'ㅅ', 'ㄳ'), ('ㄴ', 'ㅈ', 'ㄵ'), ('ㄴ', 'ㅎ', 'ㄶ'), ('ㄹ', 'ㄱ', 'ㄺ'),
    ('ㄹ', 'ㅁ', 'ㄻ'), ('ㄹ', 'ㅂ', 'ㄼ'), ('ㄹ', 'ㅅ', 'ㄽ'), ('ㄹ', 'ㅌ', 'ㄾ'),
    ('ㄹ', 'ㅍ', 'ㄿ'), ('ㄹ', 'ㅎ', 'ㅀ'), ('ㅂ', 'ㅅ', 'ㅄ'),
];

fn index_of(table: &str, c: char) -> Option<usize> {
    table.chars().position(|t| t == c)
}

fn is_vowel(jamo: char) -> bool {
    (FIRST_VOWEL..=LAST_VOWEL).contains(&jamo)
}

fn join(pairs: &[(char, char, char)], first: char, second: char) -> Option<char> {
    pairs.iter().find(|p| p.0 == first && p.1 == second).map(|p| p.2)
}

/// One character on screen: a syllable, a lone jamo, or a non-jamo key.
#[derive(Clone, Copy, Default)]
struct Block {
    initial: Option<char>,
    vowel: Option<char>,
    last: Option<char>,
    closed: bool, // a non-jamo key: nothing joins it
}

impl Block {
    fn glyph(&self) -> char {
        if let (Some(initial), Some(vowel)) = (self.initial, self.vowel) {
            let l = index_of(INITIALS, initial).unwrap_or(0) as u32;
            let v = vowel as u32 - FIRST_VOWEL as u32;
            let t = self.last.and_then(|f| index_of(FINALS, f)).map_or(0, |i| i as u32 + 1);
            return char::from_u32(SYLLABLE_BASE + (l * 21 + v) * 28 + t).unwrap_or('\u{FFFD}');
        }
        self.initial.or(self.vowel).unwrap_or('\u{FFFD}')
    }
}

fn add_consonant(blocks: &mut Vec<Block>, jamo: char) {
    if let Some(cur) = blocks.last_mut().filter(|b| !b.closed) {
        if cur.initial.is_some() && cur.vowel.is_some() {
            match cur.last {
                // 가 + ㄴ -> 간; ㄸ ㅃ ㅉ are never finals.
                None if index_of(FINALS, jamo).is_some() => {
                    cur.last = Some(jamo);
                    return;
                }
                // 갑 + ㅅ -> 값 (a cluster never takes a third consonant).
                Some(last) => {
                    if let Some(cluster) = join(FINAL_PAIRS, last, jamo) {
                        cur.last = Some(cluster);
                        return;
                    }
                }
                None => {}
            }
        }
    }
    // A lone consonant does not join another one (ㄱ + ㅅ -> ㄱㅅ).
    blocks.push(Block { initial: Some(jamo), ..Block::default() });
}

fn add_vowel(blocks: &mut Vec<Block>, jamo: char) {
    if let Some(cur) = blocks.last_mut().filter(|b| !b.closed) {
        if let Some(last) = cur.last {
            // A vowel takes the last consonant of the final as its initial:
            // 갑 + ㅏ -> 가바, 값 + ㅣ -> 갑시, 있 + ㅓ -> 이써.
            let (kept, moved) = match FINAL_PAIRS.iter().find(|p| p.2 == last) {
                Some(pair) => (Some(pair.0), pair.1),
                None => (None, last),
            };
            cur.last = kept;
            blocks.push(Block { initial: Some(moved), vowel: Some(jamo), ..Block::default() });
            return;
        }
        if let Some(vowel) = cur.vowel {
            // 고 + ㅏ -> 과, ㅡ + ㅣ -> ㅢ.
            if let Some(compound) = join(VOWEL_PAIRS, vowel, jamo) {
                cur.vowel = Some(compound);
                return;
            }
        } else if cur.initial.is_some() {
            cur.vowel = Some(jamo); // ㄱ + ㅏ -> 가
            return;
        }
    }
    blocks.push(Block { vowel: Some(jamo), ..Block::default() });
}

/// The jamo (compatibility jamo U+3131..U+3163) that a key of the 2-beolsik
/// layout types, by the key's Latin letter on a US/ABC layout: r -> ㄱ,
/// k -> ㅏ, R -> ㄲ. Shift only matters on q w e r t o p. `None` for other keys.
pub fn jamo_for_key(key: char) -> Option<char> {
    if !key.is_ascii_alphabetic() {
        return None;
    }
    let lower = key.to_ascii_lowercase();
    if key.is_ascii_uppercase() {
        if let Some(i) = index_of(SHIFT_KEYS, lower) {
            return SHIFT_JAMO.chars().nth(i);
        }
    }
    index_of(KEYS, lower).and_then(|i| JAMO.chars().nth(i))
}

/// Is this a key the composer consumes (a Latin letter)?
pub fn is_jamo_key(key: char) -> bool {
    jamo_for_key(key).is_some()
}

/// Pure function: the text that these keys type. Jamo are joined into
/// precomposed syllables (U+AC00..U+D7A3); a jamo that cannot join a syllable
/// is shown as compatibility jamo. "gksrnr" -> 한국, "rkqk" -> 가바.
pub fn compose(keys: &str) -> String {
    compose_chars(&keys.chars().collect::<Vec<_>>()).into_iter().collect()
}

fn compose_chars(keys: &[char]) -> Vec<char> {
    let mut blocks: Vec<Block> = Vec::with_capacity(keys.len());
    for &key in keys {
        match jamo_for_key(key) {
            None => blocks.push(Block { initial: Some(key), closed: true, ..Block::default() }),
            Some(jamo) if is_vowel(jamo) => add_vowel(&mut blocks, jamo),
            Some(jamo) => add_consonant(&mut blocks, jamo),
        }
    }
    blocks.iter().map(Block::glyph).collect()
}

/// Drives [`compose`] the way [`crate::Engine`] drives the Vietnamese rules:
/// keeps the keys of the current word and turns each key into an [`Edit`]
/// (delete N, insert text). The text on screen is always final; nothing is
/// ever pending or "marked".
#[derive(Clone, Debug, Default)]
pub struct HangulEngine {
    raw: Vec<char>,     // keys of the current word
    display: Vec<char>, // what is on screen for the current word
}

impl HangulEngine {
    pub fn new() -> HangulEngine {
        HangulEngine::default()
    }

    /// Start a new word (mouse click, arrow keys, focus change...).
    pub fn reset(&mut self) {
        self.raw.clear();
        self.display.clear();
    }

    pub fn current_word(&self) -> String {
        self.display.iter().collect()
    }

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

    /// A key typed by the user. Letters are jamo keys; anything else ends the
    /// word and is never handled (there is nothing left to flush).
    pub fn key(&mut self, ch: char) -> Edit {
        if !is_jamo_key(ch) {
            // Space, Enter, Tab, digits, punctuation: the word on screen is
            // already final, so the key always goes through untouched.
            self.reset();
            return Edit::pass();
        }
        if self.raw.len() >= MAX_WORD_KEYS {
            self.reset();
        }
        self.raw.push(ch);
        let next = compose_chars(&self.raw);
        self.commit(next, Some(ch))
    }

    /// Backspace removes the last key (jamo) of the current word: 한 ⌫ -> 하.
    /// Handled when the platform must swallow the Backspace and apply the
    /// edit; not handled when a plain Backspace already gives the right text.
    pub fn backspace_edit(&mut self) -> Edit {
        if self.display.is_empty() {
            self.reset();
            return Edit::pass();
        }
        self.raw.pop();
        let next = compose_chars(&self.raw);
        if next[..] == self.display[..self.display.len() - 1] {
            // A plain Backspace does it.
            self.display = next;
            if self.display.is_empty() {
                self.reset();
            }
            return Edit::pass();
        }
        self.commit(next, None)
    }

    /// Type `keys` into an in-memory buffer (`\u{8}` = Backspace) and return
    /// the text.
    pub fn simulate(keys: &str) -> String {
        let mut engine = HangulEngine::new();
        let mut text: Vec<char> = Vec::with_capacity(keys.len());
        for c in keys.chars() {
            let backspace = c == '\u{8}';
            let edit = if backspace { engine.backspace_edit() } else { engine.key(c) };
            if !edit.handled {
                if backspace {
                    text.pop();
                } else {
                    text.push(c);
                }
                continue;
            }
            text.truncate(text.len().saturating_sub(edit.backspaces));
            text.extend(edit.insert.chars());
        }
        text.into_iter().collect()
    }
}
