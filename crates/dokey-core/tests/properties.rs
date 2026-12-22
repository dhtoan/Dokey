// Dokey Core - properties that hold for every word and every key sequence.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

mod common;

use common::{drive, expected_with_tone, is_stop, nucleus, telex_keys, vni_keys, Failures, Rng, Screen};
use dokey_core::vietnamese::{all_syllables, compose_letter, decompose_letter, Tone};
use dokey_core::{Encoding, Engine, InputMethod, Macro, Options, MAX_WORD_KEYS};

fn vni() -> Options {
    Options { method: InputMethod::Vni, ..Options::default() }
}

/// The tones a syllable can carry (stop finals: only sắc and nặng).
fn tones(syllable: &str) -> impl Iterator<Item = usize> + '_ {
    (0..=5).filter(move |tone| !is_stop(syllable) || matches!(tone, 0 | 1 | 5))
}

fn upper(text: &str) -> String {
    text.chars().flat_map(char::to_uppercase).collect()
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

#[test]
fn every_syllable_round_trips_in_vni() {
    let mut failures = Failures::new("vni round-trip");
    for syllable in all_syllables() {
        for tone in tones(syllable) {
            let expected = format!("{} ", expected_with_tone(syllable, tone, true));
            failures.check("vni", &format!("{} ", vni_keys(syllable, tone)), &expected, &vni());
        }
    }
    failures.finish();
}

#[test]
fn every_syllable_follows_the_old_tone_style() {
    let mut failures = Failures::new("old style");
    let old = Options { modern_tone_style: false, ..Options::default() };
    for syllable in all_syllables().iter().filter(|syllable| !syllable.contains("oo")) {
        for tone in tones(syllable) {
            let expected = format!("{} ", expected_with_tone(syllable, tone, false));
            failures.check("telex", &format!("{} ", telex_keys(syllable, tone)), &expected, &old);
            failures.check(
                "vni",
                &format!("{} ", vni_keys(syllable, tone)),
                &expected,
                &Options { method: InputMethod::Vni, ..old },
            );
        }
    }
    failures.finish();
}

// Shift and Caps Lock: the keys in capitals give the word in capitals.
#[test]
fn capitals_give_capitals() {
    let mut failures = Failures::new("capitals");
    for syllable in all_syllables().iter().filter(|syllable| !syllable.contains("oo")) {
        for tone in tones(syllable) {
            let expected = expected_with_tone(syllable, tone, true);
            for (method, keys, options) in
                [("telex", telex_keys(syllable, tone), Options::default()), ("vni", vni_keys(syllable, tone), vni())]
            {
                failures.check(method, &format!("{} ", upper(&keys)), &format!("{} ", upper(&expected)), &options);
                failures.check(
                    method,
                    &format!("{} ", capitalized(&keys)),
                    &format!("{} ", capitalized(&expected)),
                    &options,
                );
            }
        }
    }
    failures.finish();
}

// The tone key may come right after the vowels or anywhere later in the word.
#[test]
fn the_tone_key_may_come_before_the_final_consonant() {
    let mut failures = Failures::new("free tone position");
    for syllable in all_syllables().iter().filter(|syllable| !syllable.contains("oo")) {
        let chars: Vec<char> = syllable.chars().collect();
        let (_, end) = nucleus(&chars);
        if end == chars.len() {
            continue; // no final consonant
        }
        let (head, tail): (String, String) = (chars[..end].iter().collect(), chars[end..].iter().collect());
        for tone in tones(syllable).filter(|&tone| tone > 0) {
            let expected = format!("{} ", expected_with_tone(syllable, tone, true));
            // Tone key, then the final consonant.
            let telex = format!("{}{} ", telex_keys(&head, tone), tail);
            failures.check("telex", &telex, &expected, &Options::default());
            let keys = format!("{}{} ", vni_keys(&head, tone), tail);
            failures.check("vni", &keys, &expected, &vni());
        }
    }
    assert!(failures.total() > 10_000, "only {} checks", failures.total());
    failures.finish();
}

fn toneless(text: &[char]) -> String {
    text.iter()
        .map(|&ch| decompose_letter(ch).map_or(ch, |d| compose_letter(d.base, d.mark, Tone::None, d.upper)))
        .collect()
}

const LETTERS: &[char] = &[
    'a', 'a', 'e', 'e', 'o', 'o', 'u', 'i', 'y', 'd', 'd', 'w', 'w', 's', 'f', 'r', 'x', 'j', 'z', 'n', 'g', 'h', 'c',
    't', 'm', 'p', 'q', 'k', 'l', 'b', 'v', 'A', 'E', 'O', 'U', 'D', 'W', 'S', 'N', 'G', 'T',
];
const OTHERS: &[char] = &[
    ' ', ' ', ' ', '.', ',', '-', '\'', '"', '/', '@', '1', '2', '6', '7', '8', '9', '0', '\r', '\t', 'đ', 'â', 'é',
    '한', '😀', '\u{301}', '—',
];

/// Random typing as a platform with edit support sees it. `step` is called
/// after every key with the screen before it, the key and the screen after.
fn random_typing(seeds: u64, mut step: impl FnMut(u64, &Options, &[char], Option<char>, &Screen, &Engine)) {
    let macros = [
        Macro { key: "btw".into(), text: "by the way".into() },
        Macro { key: "vn".into(), text: "Việt Nam".into() },
        Macro { key: "sm".into(), text: "😀 ok".into() },
    ];
    for seed in 1..=seeds {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let options = Options {
            method: if rng.chance(35) { InputMethod::Vni } else { InputMethod::Telex },
            encoding: if rng.chance(10) { Encoding::UnicodeCombining } else { Encoding::Unicode },
            modern_tone_style: rng.chance(50),
            check_spelling: rng.chance(70),
            quick_telex: rng.chance(30),
        };
        let mut engine = Engine::new(options);
        if rng.chance(40) {
            engine.set_macros(&macros);
        }
        let mut screen = Screen::default();
        for _ in 0..40 + rng.below(80) {
            let before = screen.text.clone();
            let key = match rng.below(100) {
                0..=64 => Some(*rng.pick(LETTERS)),
                65..=81 => Some(*rng.pick(OTHERS)),
                82..=95 => None, // Backspace
                96..=97 => {
                    screen.apply(&engine.undo());
                    continue;
                }
                _ => {
                    engine.reset();
                    continue;
                }
            };
            match key {
                Some(key) => screen.key(&engine.key(key), key),
                None => screen.backspace(&engine.backspace_edit()),
            }
            step(seed, &options, &before, key, &screen, &engine);
        }
    }
}

// The engine never loses track of the text: the word it believes is on screen
// is the end of what the application shows.
#[test]
fn the_engine_knows_what_is_on_screen() {
    let mut checks = 0;
    random_typing(20_000, |seed, options, before, key, screen, engine| {
        checks += 1;
        let word = engine.current_word();
        assert!(
            screen.text().ends_with(&word),
            "seed {seed} {options:?}: after {key:?} the engine believes {word:?}, the screen shows {:?}",
            screen.text()
        );
        if let Some(key) = key {
            // Text before the current word is never touched.
            let kept = before.len() - before.iter().rev().take_while(|ch| !ch.is_whitespace()).count();
            assert!(
                screen.text.len() >= kept && screen.text[..kept] == before[..kept],
                "seed {seed} {options:?}: {key:?} changed text before the word: {:?} -> {:?}",
                before.iter().collect::<String>(),
                screen.text()
            );
        }
    });
    assert!(checks > 1_000_000, "only {checks} checks");
}

// Backspace removes the last character. It may move the tone ("hoàn" ->
// "hòa" in the old style), but it never changes a letter: in Dokey 0.5.4 it
// could ("two", Backspace -> "tư").
#[test]
fn backspace_only_removes_the_last_character() {
    let mut backspaces = 0;
    random_typing(20_000, |seed, options, before, key, screen, _| {
        if key.is_some() {
            return;
        }
        backspaces += 1;
        let expected = &before[..before.len().saturating_sub(1)];
        assert_eq!(
            toneless(&screen.text),
            toneless(expected),
            "seed {seed} {options:?}: Backspace on {:?} gave {:?}",
            before.iter().collect::<String>(),
            screen.text()
        );
    });
    assert!(backspaces > 100_000, "only {backspaces} backspaces");
}

// Characters Dokey has no rule for arrive exactly as typed, also outside the
// Basic Multilingual Plane (0.5.4 broke those in two).
#[test]
fn other_scripts_and_emoji_pass_through() {
    let text = "Xin chào 😀🇻🇳 한국어 日本語 Привет — “quotes” ½ €5 𝒳 \u{1F9D1}\u{200D}\u{1F4BB}";
    let untouched: String = text.chars().filter(|ch| !ch.is_ascii_alphabetic()).collect();
    for options in [Options::default(), vni(), Options { check_spelling: false, ..Options::default() }] {
        assert_eq!(Engine::simulate(&untouched, &options), untouched);
    }
    let mut failures = Failures::new("emoji");
    for (keys, expected) in [
        ("vieetj😀", "việt😀"),
        ("😀vieetj ", "😀việt "),
        ("dduowngf🇻🇳 ddi ", "đường🇻🇳 đi "),
        ("use😀", "use😀"),
        ("tieengs𝒳Vieetj ", "tiếng𝒳Việt "),
    ] {
        failures.check("telex", keys, expected, &Options::default());
    }
    failures.check("vni", "Vie65t😀 d9i ", "Việt😀 đi ", &vni());

    let mut engine = Engine::default();
    engine
        .set_macros(&[Macro { key: "sm".into(), text: "😀 ok".into() }, Macro { key: "co".into(), text: "🇻🇳".into() }]);
    failures.compare("macro", "sm co😀", &drive(&mut engine, "sm co😀 Sm "), "😀 ok 🇻🇳😀 😀 ok ");
    failures.finish();
}

// URLs, identifiers, a cat on the keyboard: long tokens stay as typed and
// nothing overflows.
#[test]
fn long_tokens_stay_as_typed() {
    let mut rng = Rng(42);
    for _ in 0..2000 {
        let long: String = (0..MAX_WORD_KEYS + 1 + rng.below(400)).map(|_| *rng.pick(LETTERS)).collect();
        let mut engine = Engine::default();
        let mut screen = Screen::default();
        for (index, key) in long.chars().enumerate() {
            let edit = engine.key(key);
            assert!(index < MAX_WORD_KEYS || !edit.handled, "key {index} of a long token was rewritten");
            screen.key(&edit, key);
        }
        let shown = screen.text();
        assert!(shown.ends_with(&long[MAX_WORD_KEYS..]), "{long:?} -> {shown:?}");
        // The next word is typed as usual.
        screen.key(&engine.key(' '), ' ');
        for key in "vieetj".chars() {
            screen.key(&engine.key(key), key);
        }
        assert!(screen.text().ends_with(" việt"), "after a long token: {:?}", screen.text());
    }
}
