// Dokey Core - behaviour frozen from the C++ engine of Dokey 0.5.4.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// Before the C++ engine was retired, it and this engine were driven with the
// same 5.5 million random key sequences (words of the test corpus, mutated
// words, key soup, Backspace, undo, reset, shortcuts, Korean; every option).
// They answered every key alike, except where 0.5.4 answered a Backspace by
// rewriting letters (see `backspace_never_rewrites_letters` in engine.rs).
//
// `data/golden_0.5.4.txt` keeps 4000 of those sequences with a hash of what
// the C++ engine answered, key by key. Each line:
//
//   method encoding modern spelling quick korean macros| ops <TAB> hash
//
// The flags are 0 or 1 (method 1: VNI, encoding 1: combining tones). Ops:
// `k<hex>` a key, `B` backspace_edit, `b` backspace, `U` undo, `R` reset.
// The answer to an op is `0` (not handled) or `1,<backspaces>,<UTF-16 units>`
// (`-` for `b` and `R`), then `/` and the current word; answers are joined
// by spaces and hashed with FNV-1a (64 bits).

use std::collections::HashMap;
use std::fmt::Write;

use dokey_core::{Dokey, Edit, Encoding, InputMethod, Language, Macro, Options};

const GOLDEN: &str = include_str!("data/golden_0.5.4.txt");

// Sequences of the golden file that are answered differently on purpose, with
// the hash of the new answers: since 0.6.1 the dictionary has quốc, k before
// a, o, ô and ơ (Bắc Kạn, Mê Kông), the initial mn (Mnông) and the rhymes uêu
// and uyn, so keys that used to fall outside every syllable now build one.
// Same line format. To refresh after another deliberate change:
//   cargo test -p dokey-core --test golden -- --ignored --nocapture
const CHANGED: &str = include_str!("data/golden_changed.txt");

fn macros() -> Vec<Macro> {
    let list = [
        ("btw", "by the way"),
        ("vn", "Việt Nam"),
        ("ko", "không"),
        ("dc", "được"),
        ("Tks", "Thanks"),
        ("a1", "số một"),
        ("đc", "được"),
        ("x", "y z"),
    ];
    list.iter().map(|(key, text)| Macro { key: key.to_string(), text: text.to_string() }).collect()
}

fn units(out: &mut String, text: &str) {
    for (index, unit) in text.encode_utf16().enumerate() {
        write!(out, "{}{unit:x}", if index > 0 { "." } else { "" }).unwrap();
    }
}

fn answer(out: &mut String, edit: &Edit) {
    if edit.handled {
        write!(out, "1,{},", edit.backspaces).unwrap();
        units(out, &edit.insert);
    } else {
        out.push('0');
    }
}

/// What the engine answers to each op of a case, in the format of the file.
fn trace(case: &str) -> String {
    let (flags, ops) = case.split_once('|').expect("flags|ops");
    let flags: Vec<bool> = flags.split_whitespace().map(|flag| flag == "1").collect();
    let options = Options {
        method: if flags[0] { InputMethod::Vni } else { InputMethod::Telex },
        encoding: if flags[1] { Encoding::UnicodeCombining } else { Encoding::Unicode },
        modern_tone_style: flags[2],
        check_spelling: flags[3],
        quick_telex: flags[4],
    };
    let mut engine = Dokey::new(options);
    if flags[6] {
        engine.set_macros(&macros());
    }
    if flags[5] {
        engine.set_language(Language::Korean);
    }
    let mut out = String::new();
    for op in ops.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        match op.as_bytes()[0] {
            b'k' => {
                let code = u32::from_str_radix(&op[1..], 16).expect("a key in hex");
                answer(&mut out, &engine.key(char::from_u32(code).expect("a character")));
            }
            b'B' => answer(&mut out, &engine.backspace_edit()),
            b'U' => answer(&mut out, &engine.undo()),
            b'b' => {
                engine.backspace();
                out.push('-');
            }
            b'R' => {
                engine.reset();
                out.push('-');
            }
            other => panic!("unknown op {:?}", other as char),
        }
        out.push('/');
        units(&mut out, &engine.current_word());
    }
    out
}

fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3))
}

/// The ops with the keys as characters: "k74 k6f B" -> "to⌫".
fn readable(ops: &str) -> String {
    ops.split_whitespace()
        .map(|op| match op.as_bytes()[0] {
            b'k' => {
                let ch = u32::from_str_radix(&op[1..], 16).ok().and_then(char::from_u32).unwrap_or('?');
                if ch.is_control() {
                    format!("<{:x}>", ch as u32)
                } else {
                    ch.to_string()
                }
            }
            b'B' => "⌫".to_string(),
            b'b' => "<backspace>".to_string(),
            b'U' => "<undo>".to_string(),
            _ => "<reset>".to_string(),
        })
        .collect()
}

#[test]
fn answers_every_key_like_dokey_0_5_4() {
    let changed: HashMap<&str, &str> =
        CHANGED.lines().map(|line| line.split_once('\t').expect("case<TAB>hash")).collect();
    let mut failed = Vec::new();
    let mut total = 0;
    let mut deliberate = 0;
    for line in GOLDEN.lines() {
        let (case, hash) = line.split_once('\t').expect("case<TAB>hash");
        total += 1;
        let got = trace(case);
        let now = format!("{:016x}", fnv1a(&got));
        if now == hash {
            assert!(!changed.contains_key(case), "listed as changed, but answered as in 0.5.4: {case}");
        } else if changed.get(case) == Some(&now.as_str()) {
            deliberate += 1;
        } else {
            let (flags, ops) = case.split_once('|').unwrap();
            failed.push(format!("[{flags}] {}\n    now: {got}", readable(ops)));
        }
    }
    assert_eq!(total, 4000, "the whole file was read");
    let shown: Vec<&str> = failed.iter().take(20).map(String::as_str).collect();
    assert!(failed.is_empty(), "{} of {total} sequences changed since 0.5.4:\n{}", failed.len(), shown.join("\n"));
    assert_eq!(deliberate, changed.len(), "every line of golden_changed.txt is a sequence of the golden file");
    println!("golden: {} sequences as in 0.5.4, {deliberate} changed on purpose", total - deliberate);
}

/// Prints the lines for `data/golden_changed.txt`: every sequence that is not
/// answered as in 0.5.4, with the hash of what the engine answers now.
#[test]
#[ignore = "a tool: run it after a deliberate change of behaviour"]
fn print_changed_sequences() {
    for line in GOLDEN.lines() {
        let (case, hash) = line.split_once('\t').expect("case<TAB>hash");
        let now = format!("{:016x}", fnv1a(&trace(case)));
        if now != hash {
            println!("CHANGED\t{case}\t{now}\t{}", readable(case.split_once('|').unwrap().1));
        }
    }
}
