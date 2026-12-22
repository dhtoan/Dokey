// Dokey Core - engine tests.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

mod common;

use std::collections::BTreeMap;

use common::{drive, expected_with_tone, needs_tone, telex_keys, tones, vni_keys, Failures};
use dokey_core::vietnamese::all_syllables;
use dokey_core::{Encoding, Engine, InputMethod, Macro, Options};

fn old_style() -> Options {
    Options { modern_tone_style: false, ..Options::default() }
}

fn vni() -> Options {
    Options { method: InputMethod::Vni, ..Options::default() }
}

// Hand-written expectations (independent of the engine's own tables).
#[rustfmt::skip]
const TELEX: &[(&str, &str)] = &[
    ("tieengs Vieetj ", "tiếng Việt "),
    ("dduowngf ", "đường "),
    // Mid-word "đuo" must stay Vietnamese (it can still become được, đuôi),
    // not flip back to the typed keys "dduo" and forth again.
    ("dduo", "đuo"),
    ("dduocwj ", "được "),
    ("dduocjw ", "được "),
    ("dduowcj ", "được "),
    ("haxy hayx ", "hãy hãy "),
    ("maf vaf ", "mà và "),
    ("DDuowngf ", "Đường "),
    ("nguoiwf ", "người "),
    ("nguowif ", "người "),
    ("chaof cacs banj ", "chào các bạn "),
    ("khoong ", "không "),
    ("cuar ", "của "),
    ("thuowr ", "thuở "),
    ("nguyeenx ", "nguyễn "),
    ("muoons ", "muốn "),
    ("hoaf ", "hoà "),
    ("khoer ", "khoẻ "),
    ("thuys ", "thuý "),
    ("hoanf ", "hoàn "),
    ("toans ", "toán "),
    ("quas ", "quá "),
    ("giaf ", "già "),
    ("gif ", "gì "),
    ("giuwx ", "giữ "),
    ("gifn ", "gìn "),
    ("ngoaif ", "ngoài "),
    ("xoays ", "xoáy "),
    ("khuyeen ", "khuyên "),
    ("chuyeenj ", "chuyện "),
    ("yeeu ", "yêu "),
    ("huwowng ", "hương "),
    ("mwa ", "mưa "),
    ("muwa ", "mưa "),
    ("nhw ", "như "),
    ("w ", "ư "),
    ("tuw ", "tư "),
    ("aw ", "aw "),      // "ă" alone is not a syllable
    ("use ", "use "),
    ("tiengs ", "tiengs "),  // no circumflex typed: not a word
    ("awn ", "ăn "),
    ("tieengs ", "tiếng "),
    ("tienges ", "tiếng "),
    ("tiengse ", "tiếng "),
    ("Tieengs ", "Tiếng "),
    ("TIEENGS ", "TIẾNG "),
    ("cuwowis ", "cưới "),
    ("ruowuj ", "rượu "),
    ("khuyux ", "khuỹu "),
    ("Vieetj Nam ", "Việt Nam "),
    ("hocj ", "học "),
    ("sachs ", "sách "),
    ("mootj ", "một "),
    ("hai ", "hai "),
    ("ba ", "ba "),
    ("boons ", "bốn "),
    ("nawm ", "năm "),
    ("sasu ", "sáu "),
    ("bayr ", "bảy "),
    ("tams ", "tám "),
    ("chins ", "chín "),
    ("muwowif ", "mười "),
    ("ddi ", "đi "),
    ("ddeens ", "đến "),
    ("dda ", "đa "),
    ("ddaauf ", "đầu "),
    ("ddoongf ", "đồng "),
    ("truwowngf ", "trường "),
    ("nghieengf ", "nghiềng "),
    ("nghiax ", "nghĩa "),
    ("phaanr ", "phẩn "),
    ("kys ", "ký "),
    ("lyx ", "lỹ "),
    ("thees ", "thế "),
    ("gioongs ", "giống "),
    ("quyeets ", "quyết "),
    ("quaan ", "quân "),
    ("oong ", "ông "),
    ("uoongs ", "uống "),
    ("ow ", "ơ "),
    ("owr ", "ở "),
    ("ddaay ", "đây "),
    ("ddoox ", "đỗ "),
    ("thaayf ", "thầy "),
    // undo by repeating the key
    ("aaa ", "aa "),
    ("ass ", "as "),
    ("ddd ", "dd "),
    ("ww ", "w "),
    ("asf ", "à "),
    ("asz ", "a "),
    // a tone key doubled before a consonant is typed once; before a vowel or
    // at the end of a longer English word both letters stay
    ("tesst ", "test "),
    ("marrketing ", "marketing "),
    ("Tesst ", "Test "),
    ("message ", "message "),
    ("different ", "different "),
    ("error ", "error "),
    ("password ", "password "),
    ("offfline ", "offline "),   // three keys type the double before a consonant
    ("test ", "tét "),
    ("pass ", "pass "),
    ("class ", "class "),
    ("less ", "less "),
    // English words are kept as typed
    ("windows ", "windows "),
    ("master ", "master "),
    ("chrome ", "chrome "),
    ("with ", "with "),
    ("google ", "google "),
    ("email ", "email "),
    ("github ", "github "),
    ("street ", "street "),
    ("Dokey ", "Dokey "),
    // punctuation and numbers break words
    ("vieetj, nam.", "việt, nam."),
    ("2026 laf nawm ", "2026 là năm "),
    // backspace
    ("tieengs\u{8}\u{8}n ", "tiến "),
    ("vieetj\u{8}t ", "việt "),
    ("booong ", "boong "),
    ("xooong ", "xoong "),
    ("huow ", "huơ "),
    // quốc: the only word where "qu" is followed by a rounded vowel
    ("quoosc ", "quốc "),
    ("quoocs ", "quốc "),
    ("Quoosc gia, toor quoosc. ", "Quốc gia, tổ quốc. "),
    ("QUOOSC TEES ", "QUỐC TẾ "),
    ("quoocj ", "quộc "),
    ("quoos ", "quoos "),
    ("quoon ", "quoon "),
    // k before a, o, ô, ơ in names; kW must not become kƯ
    ("Bawcs Kanj ", "Bắc Kạn "),
    ("Mee Koong ", "Mê Kông "),
    ("Kow Tu ", "Kơ Tu "),
    ("Kaf Tum ", "Kà Tum "),
    ("Kon Tum ", "Kon Tum "),
    ("kW kw kwh ", "kW kw kwh "),
    // rare rhymes and the initial mn
    ("ngueeuf ngoaof ", "nguều ngoào "),
    ("manf tuyn ", "màn tuyn "),
    ("Mnoong ", "Mnông "),
    // clusters that English also uses are not syllables
    ("href xterm plus drop ", "href xterm plus drop "),
];

const TELEX_OLD: &[(&str, &str)] =
    &[("hoaf ", "hòa "), ("khoer ", "khỏe "), ("thuys ", "thúy "), ("hoanf ", "hoàn "), ("quoosc ", "quốc ")];

const VNI: &[(&str, &str)] = &[
    ("tie61ng Vie65t ", "tiếng Việt "),
    ("d9u7o7ng2 ", "đường "),
    ("ngu7o7i2 ", "người "),
    ("nguoi72 ", "người "),
    ("cha2o ca1c ba5n ", "chào các bạn "),
    ("kho6ng ", "không "),
    ("hoa2 ", "hoà "),
    ("qua1 ", "quá "),
    ("a8n ", "ăn "),
    ("a11 ", "a1 "),
    ("a66 ", "a6 "),
    ("2026 ", "2026 "),
    ("windows ", "windows "),
    ("quo61c ", "quốc "),
    ("quo6c1 ", "quốc "),
    ("Ba81c Ka5n ", "Bắc Kạn "),
    ("da6t ", "da6t "),
];

#[test]
fn hand_written_cases() {
    let mut failures = Failures::new("hand-written");
    for &(keys, expected) in TELEX {
        failures.check("telex", keys, expected, &Options::default());
    }
    for &(keys, expected) in TELEX_OLD {
        failures.check("telex-old", keys, expected, &old_style());
    }
    for &(keys, expected) in VNI {
        failures.check("vni", keys, expected, &vni());
    }
    let combining = Options { encoding: Encoding::UnicodeCombining, ..Options::default() };
    failures.check("combining", "vieetj ", "vi\u{00EA}\u{0323}t ", &combining);
    failures.finish();
}

#[test]
fn every_syllable_round_trips_in_telex() {
    let mut failures = Failures::new("round-trip");
    let options = Options::default();
    for syllable in all_syllables() {
        // "oo" needs a third o in Telex (booong -> boong); covered by hand cases.
        if syllable.contains("oo") {
            continue;
        }
        for tone in tones(syllable) {
            let expected = format!("{} ", expected_with_tone(syllable, tone, true));
            failures.check("telex", &format!("{} ", telex_keys(syllable, tone)), &expected, &options);
        }
    }
    assert!(all_syllables().len() > 3000, "the dictionary looks too small: {}", all_syllables().len());
    failures.finish();
}

// A syllable that ends in c, ch, p or t is a word only with a sắc or nặng tone.
// Without one, the keys come back when the word ends: "data" is not "dât".
// Dokey 0.5.4 kept the marks ("data " gave "dât ").
#[test]
fn a_stop_final_without_a_tone_goes_back_to_its_keys() {
    let mut failures = Failures::new("toneless stop final");
    let telex = Options::default();
    let no_check = Options { check_spelling: false, ..Options::default() };
    for syllable in all_syllables().iter().filter(|syllable| needs_tone(syllable) && !syllable.contains("oo")) {
        let keys = format!("{} ", telex_keys(syllable, 0));
        failures.check("telex", &keys, &keys, &telex);
        let keys = format!("{} ", vni_keys(syllable, 0));
        failures.check("vni", &keys, &keys, &vni());
        // With the spelling check off, the marks stay.
        failures.check("no check", &format!("{} ", telex_keys(syllable, 0)), &format!("{syllable} "), &no_check);
    }
    for (keys, expected) in [
        ("data root keep meet boot ", "data root keep meet boot "),
        ("OOP AAC Deep ", "OOP AAC Deep "),
        ("daat, daats. ", "daat, dất. "),
        // The word is still a syllable while it is typed: the tone may come last.
        ("daat", "dât"),
        ("daats ", "dất "),
        ("vieet\u{8}tj ", "việt "),
        // After the keys came back, Backspace opens the word again and the tone
        // can still be added.
        ("nuowc \u{8}s ", "nước "),
        ("data \u{8}s ", "dất "), // the same keys as "datas"
        // Final k: names from the Central Highlands, with or without a tone.
        ("DDawk Haf, DDawks Lawks ", "Đăk Hà, Đắk Lắk "),
    ] {
        failures.check("telex", keys, expected, &telex);
    }
    failures.finish();
}

fn check_drive(failures: &mut Failures, keys: &str, expected: &str, options: &Options, macros: &[Macro]) {
    let mut engine = Engine::new(*options);
    engine.set_macros(macros);
    let got = drive(&mut engine, keys);
    failures.compare("edit", keys, &got, expected);
}

// Features learned from comparing typing behaviour with other input methods.
#[test]
fn editing_features() {
    let mut failures = Failures::new("editing");
    let o = Options::default();
    let mut check =
        |keys: &str, expected: &str, options: &Options| check_drive(&mut failures, keys, expected, options, &[]);
    // Backspace over the space after a word reopens it.
    check("xin \u{8}f ", "xìn ", &o);
    check("Vieet \u{8}j ", "Việt ", &o);
    check("xin  \u{8}f", "xin f", &o); // two spaces: no reopen
    check("thuowr \u{8}", "thuở", &o);
    // Backspace re-places the tone (old style moves it back).
    check("hoanf\u{8} ", "hòa ", &old_style());
    check("hoanf\u{8} ", "hoà ", &o);
    check("tieengs\u{8}\u{8}", "tiế", &o);
    // ư + o before a final consonant is ươ.
    check("uwon ", "ươn ", &o);
    check("dduwocj ", "được ", &o);
    check("nguwowif ", "người ", &o);
    // Central Highlands place names.
    check("DDawks Lawks ", "Đắk Lắk ", &o);
    check("Kroong Buks ", "Krông Búk ", &o);
    check("dawkf ", "dawkf ", &o); // k final only with sắc/nặng

    // Esc undoes the marks of the current word.
    check("tieengs\u{1b} ", "tieengs ", &o);
    check("thu\u{1b}", "thu", &o); // nothing to undo
    check("vieejt\u{1b}s ", "vieejts ", &o); // the rest of the word stays literal
    check("vieejt\u{1b} vieejt ", "vieejt việt ", &o);
    // Quick Telex.
    let quick = Options { quick_telex: true, ..o };
    check("ccaof nnayf ttaayf kkoong ggas qqas ", "chào ngày thầy không giá quá ", &quick);
    check("Ccaof ", "Chào ", &quick);
    check("app accept ", "app accept ", &quick);
    check("ccaof ", "ccaof ", &o); // off by default

    // Macros.
    let macros = [
        Macro { key: "btw".into(), text: "by the way".into() },
        Macro { key: "vn".into(), text: "Việt Nam".into() },
        Macro { key: "ko".into(), text: "không".into() },
    ];
    let mut check = |keys: &str, expected: &str| check_drive(&mut failures, keys, expected, &o, &macros);
    check("btw ", "by the way ");
    check("Btw, ", "By the way, ");
    check("BTW ", "BY THE WAY ");
    check("ko ", "không ");
    check("VN.", "VIỆT NAM.");
    check("kon ", "kon "); // not the shortcut
    failures.finish();
}

// Backspace takes away the last character and nothing else. Dokey 0.5.4
// answered it with whatever the remaining keys spell, so a literal "w" came
// back as "ư" and letters moved inside words Dokey had left as typed.
#[test]
fn backspace_never_rewrites_letters() {
    let mut failures = Failures::new("backspace");
    let telex = Options::default();
    let loose = Options { check_spelling: false, ..telex };
    let cases: [(&str, &Options); 12] = [
        ("twwo", &telex),               // 0.5.4: "tư"
        ("wl", &telex),                 // 0.5.4: "ư"
        ("pwid", &telex),               // 0.5.4: "pưi"
        ("Swg", &telex),                // 0.5.4: "Sư"
        ("vwanx\u{8}", &telex),         // 0.5.4: "vưa"
        ("WChu\u{8}", &telex),          // 0.5.4: "ƯC"
        ("veefbaifgian \u{8}", &loose), // 0.5.4: "vềbaigiaf"
        ("bkoojtooi\u{1b}lafCUR wrwi", &loose),
        ("Tie61ng \u{8}", &Options { method: InputMethod::Vni, ..loose }),
        ("hoa2nngoan2i \u{8}c", &Options { method: InputMethod::Vni, ..loose }),
        ("tieengs", &telex), // marks stay: "tiến"
        ("dduowngf", &telex),
    ];
    for (keys, options) in cases {
        let mut before: Vec<char> = drive(&mut Engine::new(*options), keys).chars().collect();
        before.pop();
        let expected: String = before.into_iter().collect();
        let keys = format!("{keys}\u{8}");
        check_drive(&mut failures, &keys, &expected, options, &[]);
    }
    // The word goes on from what is left on screen.
    check_drive(&mut failures, "twwo\u{8}o ", "two ", &telex, &[]);
    check_drive(&mut failures, "wl\u{8}\u{8}vieetj ", "việt ", &telex, &[]);
    check_drive(&mut failures, "tieengs\u{8}\u{8}ng ", "tiếng ", &telex, &[]);
    failures.finish();
}

// Regression corpus: real English/developer words and Vietnamese sentences.
#[test]
fn corpus() {
    let mut failures = Failures::new("corpus");
    let options = Options::default();
    let known: BTreeMap<&str, &str> = include_str!("data/english_known.txt")
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split_once(" -> "))
        .collect();
    let mut words = 0;
    for line in include_str!("data/english.txt").lines().filter(|line| !line.starts_with('#')) {
        for word in line.split_whitespace() {
            words += 1;
            let expected = format!("{} ", known.get(word).unwrap_or(&word));
            failures.check("english", &format!("{word} "), &expected, &options);
        }
    }
    let mut sentences = 0;
    for line in include_str!("data/vietnamese_telex.txt").lines().filter(|line| !line.starts_with('#')) {
        if let Some((keys, expected)) = line.split_once(" | ") {
            sentences += 1;
            failures.check("vietnamese", &format!("{keys} "), &format!("{expected} "), &options);
        }
    }
    assert!(words >= 1000 && sentences >= 25, "data files missing or too small: {words} words, {sentences} sentences");
    failures.finish();
}

// Each key's edit, for a doubled key that becomes one letter: an app that only
// sees the edits must end up with the same text (the macOS/Windows send paths).
#[test]
fn doubled_key_edits() {
    let steps: [(char, bool, usize, &str); 5] =
        [('d', false, 0, ""), ('d', true, 1, "đ"), ('o', false, 0, ""), ('o', true, 1, "ô"), ('x', true, 1, "ỗ")];
    let mut engine = Engine::new(Options::default());
    for (key, handled, backspaces, insert) in steps {
        let edit = engine.key(key);
        assert_eq!((edit.handled, edit.backspaces), (handled, backspaces), "ddoox at '{key}'");
        if handled {
            assert_eq!(edit.insert, insert, "ddoox at '{key}'");
        }
    }
}

// Plain letters must not cause synthetic events.
#[test]
fn plain_letters_pass_through() {
    let mut engine = Engine::default();
    for key in "ban".chars() {
        assert!(!engine.key(key).handled, "plain letter '{key}' was rewritten");
    }
    assert_eq!(engine.current_word(), "ban");
}
