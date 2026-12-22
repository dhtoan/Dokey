// Dokey Core - Hangul (2-beolsik) composer tests.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

mod common;

use common::{Failures, Rng};
use dokey_core::hangul::{compose, HangulEngine};
use dokey_core::{Dokey, Language, Options};

// Hand-written expectations: 2-beolsik keys on a US/ABC layout.
#[rustfmt::skip]
const WORDS: &[(&str, &str)] = &[
    ("gksrnr", "한국"),
    ("gksrmf", "한글"),
    ("dkssudgktpdy", "안녕하세요"),
    ("rkatkgkqslek", "감사합니다"),
    ("tkfkdgo", "사랑해"),
    ("wjsms gkrtoddlqslek.", "저는 학생입니다."),
    ("dlTdj", "있어"),
    ("dlTtmqslek", "있습니다"),
    ("ekfrdl", "닭이"),
    ("dlfrdj", "읽어"),
    ("dksgdk", "않아"),
    ("qkfqdk", "밟아"),
    ("rkqtdl", "값이"),
    ("RkRdk", "깎아"),
    ("Ekfrl", "딸기"),
    ("Tmrl", "쓰기"),
    ("Qkfrks", "빨간"),
    ("Wkek", "짜다"),
    // Compound vowels.
    ("rhk", "과"),
    ("rhkd", "광"),
    ("dho", "왜"),
    ("dhl", "외"),
    ("dnjs", "원"),
    ("dnp", "웨"),
    ("dnl", "위"),
    ("dml", "의"),
    ("rnjs", "권"),
    ("ghkdlxld", "화이팅"),
    // Shift matters only on q w e r t o p.
    ("GKS", "한"),
    ("rK", "가"),
    ("dO", "얘"),
    ("dP", "예"),
    ("dkO", "아ㅒ"),
    // Space, digits and punctuation end the word and go through unchanged.
    ("gks rnr", "한 국"),
    ("gks1rnr", "한1국"),
    ("dkssud!", "안녕!"),
    ("gks\nrnr", "한\n국"),
];

// The final consonant moves to the next syllable when a vowel follows it.
#[rustfmt::skip]
const SPLIT: &[(&str, &str)] = &[
    ("rkq", "갑"), ("rkqk", "가바"), ("rkqt", "값"), ("rkqtl", "갑시"), ("ekfr", "닭"), ("ekfrl", "달기"),
    ("dkfg", "앓"), ("dkfgk", "알하"), ("dlT", "있"), ("dlTj", "이써"), ("gksk", "하나"),
];

// Jamo that cannot join a syllable stay as compatibility jamo.
#[rustfmt::skip]
const LONE_JAMO: &[(&str, &str)] = &[
    ("r", "ㄱ"),
    ("k", "ㅏ"),
    ("rr", "ㄱㄱ"),
    ("rt", "ㄱㅅ"),   // lone consonants do not cluster
    ("kk", "ㅏㅏ"),
    ("hk", "ㅘ"),     // lone compound vowel
    ("hkl", "ㅘㅣ"),
    ("rhkl", "과ㅣ"),
    ("kr", "ㅏㄱ"),   // a syllable needs an initial consonant
    ("kRk", "ㅏ까"),
    ("dkE", "아ㄸ"),  // ㄸ ㅃ ㅉ are never finals
    ("dkEk", "아따"),
    ("dkQ", "아ㅃ"),
    ("dkW", "아ㅉ"),
    ("gkss", "한ㄴ"),  // ㄴ + ㄴ is not a cluster
    ("rkqtt", "값ㅅ"), // a cluster takes no third consonant
    ("QQ", "ㅃㅃ"),
];

// Backspace removes one jamo of the word being typed (key by key).
#[rustfmt::skip]
const BACKSPACE: &[(&str, &str)] = &[
    ("gks\u{8}", "하"),
    ("gks\u{8}\u{8}", "ㅎ"),
    ("gks\u{8}\u{8}\u{8}", ""),
    ("gks\u{8}\u{8}\u{8}\u{8}", ""),
    ("rhk\u{8}", "고"),
    ("rkqt\u{8}", "갑"),
    ("rkqtl\u{8}", "값"),
    ("rkqk\u{8}", "갑"),     // undoing the last key re-joins the final
    ("gksrnr\u{8}\u{8}\u{8}", "한"),
    ("gksrnr\u{8}\u{8}\u{8}\u{8}", "하"),
    ("gks\u{8}s", "한"),
    ("gks\u{8}k", "하ㅏ"),
    // After a word break the previous word is plain text again.
    ("gks \u{8}", "한"),
    ("gks \u{8}k", "한ㅏ"),
    ("gks \u{8}\u{8}", ""),
];

fn check(failures: &mut Failures, label: &str, keys: &str, expected: &str) {
    failures.compare(label, keys, &HangulEngine::simulate(keys), expected);
}

#[test]
fn hand_written_cases() {
    let mut failures = Failures::new("hangul");
    for (label, cases) in [("word", WORDS), ("split", SPLIT), ("jamo", LONE_JAMO), ("backspace", BACKSPACE)] {
        for &(keys, expected) in cases {
            check(&mut failures, label, keys, expected);
        }
    }
    failures.finish();
}

// Every precomposed syllable, typed from keys built with tables written here
// (independent of the composer's own tables).
const INITIAL_KEYS: [&str; 19] =
    ["r", "R", "s", "e", "E", "f", "a", "q", "Q", "t", "T", "d", "w", "W", "c", "z", "x", "v", "g"];
const VOWEL_KEYS: [&str; 21] =
    ["k", "o", "i", "O", "j", "p", "u", "P", "h", "hk", "ho", "hl", "y", "n", "nj", "np", "nl", "b", "m", "ml", "l"];
const FINAL_KEYS: [&str; 28] = [
    "", "r", "R", "rt", "s", "sw", "sg", "e", "f", "fr", "fa", "fq", "ft", "fx", "fv", "fg", "a", "q", "qt", "t", "T",
    "d", "w", "c", "z", "x", "v", "g",
];
// For each final: the final that stays and the initial that moves when a vowel follows.
const FINAL_STAYS: [u32; 28] = [0, 0, 0, 1, 0, 4, 4, 0, 0, 8, 8, 8, 8, 8, 8, 8, 0, 0, 17, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const FINAL_MOVES: [u32; 28] =
    [0, 0, 1, 9, 2, 12, 18, 3, 5, 0, 6, 7, 9, 16, 17, 18, 6, 7, 9, 9, 10, 11, 12, 14, 15, 16, 17, 18];

fn syllable(l: u32, v: u32, t: u32) -> char {
    char::from_u32(0xAC00 + (l * 21 + v) * 28 + t).expect("a Hangul syllable")
}

#[test]
fn every_syllable() {
    let mut failures = Failures::new("hangul syllables");
    for l in 0..19u32 {
        for v in 0..21u32 {
            for t in 0..28u32 {
                let keys = format!("{}{}{}", INITIAL_KEYS[l as usize], VOWEL_KEYS[v as usize], FINAL_KEYS[t as usize]);
                let s = syllable(l, v, t);
                failures.compare("syllable", &keys, &compose(&keys), &s.to_string());
                // + ㅇㅏ: the final stays (값아, 닭아).
                let more = format!("{keys}dk");
                failures.compare("syllable+ㅇㅏ", &more, &compose(&more), &format!("{s}아"));
                // + ㅏ: the (last consonant of the) final becomes the next initial.
                if t == 0 {
                    continue;
                }
                let more = format!("{keys}k");
                let want: String =
                    [syllable(l, v, FINAL_STAYS[t as usize]), syllable(FINAL_MOVES[t as usize], 0, 0)].iter().collect();
                failures.compare("syllable+ㅏ", &more, &compose(&more), &want);
            }
        }
    }
    assert_eq!(failures.total(), 19 * 21 * 28 * 3 - 19 * 21);
    failures.finish();
}

// Platform view: the text on screen after every key equals compose() of the
// keys so far, every character is Hangul, and Enter is never handled: there
// is no pending composition to flush when the user presses it.
#[test]
fn random_words_keep_the_screen_in_sync() {
    let mut failures = Failures::new("hangul invariants");
    let alphabet: Vec<char> = "qwertyuiopasdfghjklzxcvbnmQWERTOP".chars().collect();
    let mut rng = Rng(12345);
    for _ in 0..20_000 {
        let mut engine = HangulEngine::new();
        let (mut screen, mut typed) = (common::Screen::default(), String::new());
        let mut ok = true;
        for _ in 0..1 + rng.below(24) {
            let key = *rng.pick(&alphabet);
            typed.push(key);
            screen.key(&engine.key(key), key);
            let text = screen.text();
            ok &= text == compose(&typed) && text == engine.current_word();
            ok &=
                text.chars().all(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c) || ('\u{3131}'..='\u{3163}').contains(&c));
        }
        let enter = engine.key('\r');
        ok &= !enter.handled && engine.current_word().is_empty();
        if ok {
            failures.pass();
        } else {
            failures.fail(format!("[invariant] {typed} => {:?} (expected {:?})", screen.text(), compose(&typed)));
        }
    }
    failures.finish();
}

// Long words: typing and Backspace work across many syllables; past the key
// limit a new word starts (the last syllable no longer splits back).
#[test]
fn long_words() {
    let mut failures = Failures::new("hangul long words");
    let keys = "gks".repeat(40);
    let all = "한".repeat(40);
    let but_last = "한".repeat(39);
    check(&mut failures, "long", &keys, &all);
    check(&mut failures, "long", &format!("{keys}k"), &format!("{but_last}하나"));
    check(&mut failures, "long", &format!("{keys}\u{8}\u{8}\u{8}\u{8}"), &format!("{}하", "한".repeat(38)));
    let many = "rk".repeat(128);
    let shown = "가".repeat(128);
    check(&mut failures, "long", &format!("{many}s"), &format!("{shown}ㄴ")); // key 257 starts a new word
    check(&mut failures, "long", &format!("{many}sk"), &format!("{shown}나"));
    failures.finish();
}

// What the platform apps drive: switching language, typing, Enter, Backspace.
#[test]
fn language_switch_through_the_facade() {
    let mut dokey = Dokey::new(Options::default());
    dokey.set_language(Language::Korean);
    dokey.key('g');
    dokey.key('k');
    let edit = dokey.key('s'); // 하 -> 한
    assert_eq!((edit.handled, edit.backspaces, edit.insert.as_str()), (true, 1, "한"));
    let edit = dokey.backspace_edit(); // 한 -> 하
    assert_eq!((edit.handled, edit.backspaces, edit.insert.as_str()), (true, 1, "하"));
    assert!(!dokey.key('\r').handled);
    assert!(!dokey.undo().handled);
    dokey.set_language(Language::Vietnamese);
    dokey.key('a');
    assert_eq!(dokey.key('a').insert, "â");
}

// Plain letters are always rewritten; non-jamo keys never are.
#[test]
fn jamo_keys_are_handled_and_breaks_are_not() {
    let mut engine = HangulEngine::new();
    assert!(engine.key('g').handled);
    for key in [' ', '\t', '1'] {
        assert!(!engine.key(key).handled);
    }
}
