// Dokey Core - Vietnamese letters, tones and syllable rules.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.
//
// The tables below are linguistic data: the Unicode code points of
// Vietnamese letters and the standard inventory of initials and rhymes.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// A diacritic that changes the letter itself (not its tone).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mark {
    #[default]
    None,
    /// â ê ô
    Circumflex,
    /// ă
    Breve,
    /// ơ ư
    Horn,
    /// đ
    Stroke,
}

/// One of the five tone marks, or none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Tone {
    #[default]
    None = 0,
    /// sắc
    Acute = 1,
    /// huyền
    Grave = 2,
    /// hỏi
    Hook = 3,
    /// ngã
    Tilde = 4,
    /// nặng
    Dot = 5,
}

impl Tone {
    pub const ALL: [Tone; 6] = [Tone::None, Tone::Acute, Tone::Grave, Tone::Hook, Tone::Tilde, Tone::Dot];

    fn from_index(index: usize) -> Tone {
        Tone::ALL[index]
    }
}

/// A letter taken apart: `base` is always a lower-case ASCII letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decomposed {
    pub base: u8,
    pub mark: Mark,
    pub tone: Tone,
    pub upper: bool,
}

pub(crate) fn is_vowel_base(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u' | b'y')
}

// Rows: a ă â e ê i o ô ơ u ư y. Columns: no tone, sắc, huyền, hỏi, ngã, nặng.
const LOWER: [[u16; 6]; 12] = [
    [0x0061, 0x00E1, 0x00E0, 0x1EA3, 0x00E3, 0x1EA1],
    [0x0103, 0x1EAF, 0x1EB1, 0x1EB3, 0x1EB5, 0x1EB7],
    [0x00E2, 0x1EA5, 0x1EA7, 0x1EA9, 0x1EAB, 0x1EAD],
    [0x0065, 0x00E9, 0x00E8, 0x1EBB, 0x1EBD, 0x1EB9],
    [0x00EA, 0x1EBF, 0x1EC1, 0x1EC3, 0x1EC5, 0x1EC7],
    [0x0069, 0x00ED, 0x00EC, 0x1EC9, 0x0129, 0x1ECB],
    [0x006F, 0x00F3, 0x00F2, 0x1ECF, 0x00F5, 0x1ECD],
    [0x00F4, 0x1ED1, 0x1ED3, 0x1ED5, 0x1ED7, 0x1ED9],
    [0x01A1, 0x1EDB, 0x1EDD, 0x1EDF, 0x1EE1, 0x1EE3],
    [0x0075, 0x00FA, 0x00F9, 0x1EE7, 0x0169, 0x1EE5],
    [0x01B0, 0x1EE9, 0x1EEB, 0x1EED, 0x1EEF, 0x1EF1],
    [0x0079, 0x00FD, 0x1EF3, 0x1EF7, 0x1EF9, 0x1EF5],
];
const UPPER: [[u16; 6]; 12] = [
    [0x0041, 0x00C1, 0x00C0, 0x1EA2, 0x00C3, 0x1EA0],
    [0x0102, 0x1EAE, 0x1EB0, 0x1EB2, 0x1EB4, 0x1EB6],
    [0x00C2, 0x1EA4, 0x1EA6, 0x1EA8, 0x1EAA, 0x1EAC],
    [0x0045, 0x00C9, 0x00C8, 0x1EBA, 0x1EBC, 0x1EB8],
    [0x00CA, 0x1EBE, 0x1EC0, 0x1EC2, 0x1EC4, 0x1EC6],
    [0x0049, 0x00CD, 0x00CC, 0x1EC8, 0x0128, 0x1ECA],
    [0x004F, 0x00D3, 0x00D2, 0x1ECE, 0x00D5, 0x1ECC],
    [0x00D4, 0x1ED0, 0x1ED2, 0x1ED4, 0x1ED6, 0x1ED8],
    [0x01A0, 0x1EDA, 0x1EDC, 0x1EDE, 0x1EE0, 0x1EE2],
    [0x0055, 0x00DA, 0x00D9, 0x1EE6, 0x0168, 0x1EE4],
    [0x01AF, 0x1EE8, 0x1EEA, 0x1EEC, 0x1EEE, 0x1EF0],
    [0x0059, 0x00DD, 0x1EF2, 0x1EF6, 0x1EF8, 0x1EF4],
];
const ROW_BASE: [u8; 12] = *b"aaaeeiooouuy";
const ROW_MARK: [Mark; 12] = [
    Mark::None,
    Mark::Breve,
    Mark::Circumflex,
    Mark::None,
    Mark::Circumflex,
    Mark::None,
    Mark::None,
    Mark::Circumflex,
    Mark::Horn,
    Mark::None,
    Mark::Horn,
    Mark::None,
];

const D_STROKE_LOWER: char = '\u{0111}'; // đ
const D_STROKE_UPPER: char = '\u{0110}'; // Đ

fn unit(code: u16) -> char {
    // Every entry of the tables is a BMP scalar value (never a surrogate).
    char::from_u32(code as u32).unwrap_or('\u{FFFD}')
}

fn vowel_row(base: u8, mark: Mark) -> Option<usize> {
    (0..12).find(|&r| ROW_BASE[r] == base && ROW_MARK[r] == mark)
}

/// Lower-case letter with its diacritic, without tone (`a` + circumflex -> `â`).
pub fn marked_letter(base: u8, mark: Mark) -> char {
    if base == b'd' {
        return if mark == Mark::Stroke { D_STROKE_LOWER } else { 'd' };
    }
    match vowel_row(base, mark) {
        Some(row) => unit(LOWER[row][0]),
        None => base as char,
    }
}

/// Letter with diacritic, tone and case, as one precomposed character.
pub fn compose_letter(base: u8, mark: Mark, tone: Tone, upper: bool) -> char {
    if base == b'd' && mark == Mark::Stroke {
        return if upper { D_STROKE_UPPER } else { D_STROKE_LOWER };
    }
    match vowel_row(base, mark) {
        Some(row) => unit(if upper { UPPER[row][tone as usize] } else { LOWER[row][tone as usize] }),
        None if upper => base.to_ascii_uppercase() as char,
        None => base as char,
    }
}

/// Reverse of [`compose_letter`]. `None` for characters that are not Latin
/// letters used in Vietnamese.
pub fn decompose_letter(ch: char) -> Option<Decomposed> {
    if ch == D_STROKE_LOWER || ch == D_STROKE_UPPER {
        return Some(Decomposed { base: b'd', mark: Mark::Stroke, tone: Tone::None, upper: ch == D_STROKE_UPPER });
    }
    if ch.is_ascii_alphabetic() {
        return Some(Decomposed {
            base: ch.to_ascii_lowercase() as u8,
            mark: Mark::None,
            tone: Tone::None,
            upper: ch.is_ascii_uppercase(),
        });
    }
    let code = u16::try_from(ch as u32).ok()?;
    for r in 0..12 {
        for t in 0..6 {
            let upper = UPPER[r][t] == code;
            if upper || LOWER[r][t] == code {
                return Some(Decomposed { base: ROW_BASE[r], mark: ROW_MARK[r], tone: Tone::from_index(t), upper });
            }
        }
    }
    None
}

/// Combining mark (U+0301...) for a tone, or `None` for [`Tone::None`].
pub fn combining_tone(tone: Tone) -> Option<char> {
    match tone {
        Tone::None => None,
        Tone::Acute => Some('\u{0301}'),
        Tone::Grave => Some('\u{0300}'),
        Tone::Hook => Some('\u{0309}'),
        Tone::Tilde => Some('\u{0303}'),
        Tone::Dot => Some('\u{0323}'),
    }
}

/// Removes diacritics (not tones; strings checked here never carry tones).
pub fn strip_marks(lower_marked: &str) -> String {
    lower_marked
        .chars()
        .map(|c| match decompose_letter(c) {
            Some(d) if !c.is_ascii() => d.base as char,
            _ => c,
        })
        .collect()
}

// --- Syllable inventory --------------------------------------------------

const INITIALS: &[&str] = &[
    "", "b", "c", "ch", "d", "đ", "g", "gh", "gi", "h", "k", "kh", "l", "m", "n", "ng", "ngh", "nh", "p", "ph", "qu",
    "r", "s", "t", "th", "tr", "v", "x",
    // Names from the Central Highlands: Krông Búk, Mnông. Clusters that also start
    // words typed in English are left out: pr, pl, br, gl ("plus" and "pros" would
    // pick up a tone mark), hr and xt ("href", "xterm"), and đr, which would make
    // every word in dr- (drop, dream) a possible syllable while it is typed.
    "kr", "mn",
];

// Rhymes as written after an ordinary initial consonant.
#[rustfmt::skip]
const RHYMES: &[&str] = &[
    "a", "ac", "ach", "ai", "am", "an", "ang", "anh", "ao", "ap", "at", "au", "ay",
    "ăc", "ăk", "ăm", "ăn", "ăng", "ăp", "ăt", // ăk: Đắk Lắk
    "âc", "âm", "ân", "âng", "âp", "ât", "âu", "ây",
    "e", "ec", "em", "en", "eng", "eo", "ep", "et",
    "ê", "êch", "êm", "ên", "ênh", "êp", "êt", "êu",
    "i", "ia", "ich", "im", "in", "inh", "ip", "it", "iu",
    "iêc", "iêm", "iên", "iêng", "iêp", "iêt", "iêu",
    "o", "oc", "oi", "om", "on", "ong", "op", "ot",
    "oa", "oac", "oach", "oai", "oam", "oan", "oang", "oanh", "oao", "oap", "oat", "oay",
    "oăc", "oăm", "oăn", "oăng", "oăt", "oe", "oen", "oeo", "oet", "ooc", "oong",
    "ô", "ôc", "ôi", "ôm", "ôn", "ông", "ôp", "ôt",
    "ơ", "ơi", "ơm", "ơn", "ơp", "ơt",
    "u", "ua", "uc", "uk", "ui", "um", "un", "ung", "up", "ut", // uk: Búk
    "uân", "uâng", "uât", "uây", "uê", "uêch", "uênh", "uêu", "uơ", // uêu: nguều ngoào
    "uy", "uych", "uyn", "uynh", "uyp", "uyt", "uya", "uyu", "uyên", "uyêt", // uyn: màn tuyn
    "uôc", "uôi", "uôm", "uôn", "uông", "uôt",
    "ư", "ưa", "ưc", "ưi", "ưm", "ưn", "ưng", "ưt", "ưu",
    "ươc", "ươi", "ươm", "ươn", "ương", "ươp", "ươt", "ươu",
    "y",
];

// Rhymes that only follow "qu" (the u belongs to the initial).
// "ôc" is here for one word, quốc: no other rounded vowel follows "qu".
const QU_ONLY_RHYMES: &[&str] = &["y", "yên", "yêt", "ynh", "ych", "yt", "yp", "ôc"];

fn is_front(c: char) -> bool {
    matches!(c, 'e' | 'ê' | 'i' | 'y')
}

#[derive(Default)]
struct Dictionary {
    marked: HashSet<String>,
    stripped: HashSet<String>,
    // Marked prefixes grouped by their unmarked form, for is_compatible_syllable_prefix.
    by_stripped: HashMap<String, Vec<String>>,
    syllables: Vec<String>,
    complete: HashSet<String>,
}

impl Dictionary {
    fn add(&mut self, syllable: String) {
        let mut prefix = String::with_capacity(syllable.len());
        for c in syllable.chars() {
            prefix.push(c);
            let plain = strip_marks(&prefix);
            if self.marked.insert(prefix.clone()) {
                self.by_stripped.entry(plain.clone()).or_default().push(prefix.clone());
            }
            self.stripped.insert(plain);
        }
        self.complete.insert(syllable.clone());
        self.syllables.push(syllable);
    }

    fn build() -> Dictionary {
        let mut dict = Dictionary::default();
        for &initial in INITIALS {
            if initial == "qu" {
                for &rhyme in RHYMES {
                    let first = rhyme.chars().next().unwrap_or(' ');
                    let short_i = first == 'i' && rhyme.chars().count() <= 3 && !rhyme.contains('ê');
                    if matches!(first, 'a' | 'ă' | 'â' | 'e' | 'ê' | 'ơ') || short_i {
                        dict.add(format!("{initial}{rhyme}"));
                    }
                }
                for &rhyme in QU_ONLY_RHYMES {
                    dict.add(format!("{initial}{rhyme}"));
                }
                continue;
            }
            for &rhyme in RHYMES {
                let mut chars = rhyme.chars();
                let first = chars.next().unwrap_or(' ');
                let rest = chars.as_str();
                if initial.is_empty() {
                    // "iê" is written "yê" when nothing precedes it.
                    if first == 'i' && rest.starts_with('ê') {
                        dict.add(format!("y{rest}"));
                    } else {
                        dict.add(rhyme.to_string());
                    }
                    continue;
                }
                if initial == "gi" {
                    // gi + i... drops one i (gì, gìn, giêng).
                    dict.add(if first == 'i' { format!("{initial}{rest}") } else { format!("{initial}{rhyme}") });
                    continue;
                }
                let front = is_front(first);
                // "k" stands before e, ê, i, y in ordinary words (kẻ, kính), and before
                // a, o, ô, ơ in names: Bắc Kạn, Mê Kông, Kơ Tu, Kà Tum. Not before u or ư:
                // "kW" would turn into "kƯ".
                if initial == "k" && !front && !matches!(first, 'a' | 'ă' | 'â' | 'o' | 'ô' | 'ơ') {
                    continue;
                }
                if matches!(initial, "c" | "g" | "ng") && front {
                    continue;
                }
                if matches!(initial, "gh" | "ngh") && (!front || first == 'y') {
                    continue;
                }
                dict.add(format!("{initial}{rhyme}"));
            }
        }
        dict
    }
}

fn dictionary() -> &'static Dictionary {
    static DICTIONARY: OnceLock<Dictionary> = OnceLock::new();
    DICTIONARY.get_or_init(Dictionary::build)
}

/// Can this (lower case, with diacritics, no tone) still grow into a syllable?
pub fn is_syllable_prefix(lower_marked: &str) -> bool {
    dictionary().marked.contains(lower_marked)
}

/// Like [`is_syllable_prefix`], for a string without any diacritic.
pub fn is_stripped_syllable_prefix(lower_unmarked: &str) -> bool {
    dictionary().stripped.contains(lower_unmarked)
}

/// Can this become a syllable prefix by adding diacritics to its plain letters?
/// Letters that already carry a mark must match ("đuo" -> đuô/đươ: yes).
pub fn is_compatible_syllable_prefix(lower_marked: &str) -> bool {
    let Some(candidates) = dictionary().by_stripped.get(&strip_marks(lower_marked)) else {
        return false;
    };
    candidates.iter().any(|prefix| {
        // A marked letter must match; a plain letter may still get its mark.
        lower_marked.chars().zip(prefix.chars()).all(|(typed, wanted)| typed == wanted || typed.is_ascii())
    })
}

/// Is this exactly a complete syllable (lower case, with diacritics, no tone)?
pub fn is_syllable(lower_marked: &str) -> bool {
    dictionary().complete.contains(lower_marked)
}

/// Every complete syllable (without tone) in the dictionary.
pub fn all_syllables() -> &'static [String] {
    &dictionary().syllables
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_and_decompose_are_inverse() {
        for row in 0..12 {
            for tone in Tone::ALL {
                for upper in [false, true] {
                    let ch = compose_letter(ROW_BASE[row], ROW_MARK[row], tone, upper);
                    let d = decompose_letter(ch).expect("a table letter decomposes");
                    assert_eq!((d.base, d.mark, d.tone, d.upper), (ROW_BASE[row], ROW_MARK[row], tone, upper), "{ch}");
                }
            }
        }
        assert_eq!(compose_letter(b'd', Mark::Stroke, Tone::None, true), 'Đ');
        assert_eq!(decompose_letter('đ').map(|d| (d.base, d.mark)), Some((b'd', Mark::Stroke)));
        assert_eq!(decompose_letter('é').map(|d| d.tone), Some(Tone::Acute));
        assert!(decompose_letter('1').is_none());
        assert!(decompose_letter('ß').is_none());
    }

    #[test]
    fn tables_agree_with_unicode_case_mapping() {
        for row in 0..12 {
            for tone in 0..6 {
                let lower = unit(LOWER[row][tone]);
                let upper = unit(UPPER[row][tone]);
                assert_eq!(lower.to_uppercase().collect::<String>(), upper.to_string());
                assert_eq!(upper.to_lowercase().collect::<String>(), lower.to_string());
            }
        }
    }

    #[test]
    fn dictionary_rules() {
        for word in ["nghiêng", "quyên", "gi", "giêng", "yêu", "krông", "đăk", "uơ", "khuyu", "quôc"] {
            assert!(is_syllable(word), "{word}");
        }
        for word in ["kan", "kông", "kơ", "mnông", "nguêu", "tuyn"] {
            assert!(is_syllable(word), "{word}");
        }
        for word in [
            "ce", "ghô", "nghy", "iêu", "qa", "quô", "quôn", "quo", "quu", "ku", "kư", "prông", "plu", "hrê", "xtiêng",
            "đrăk",
        ] {
            assert!(!is_syllable(word), "{word}");
        }
        assert!(is_syllable_prefix("ngh"));
        assert!(is_compatible_syllable_prefix("đuo"));
        assert!(!is_compatible_syllable_prefix("đuoz"));
        assert!(is_stripped_syllable_prefix("duon"));
        assert_eq!(strip_marks("đường"), "duờng".replace('ờ', "o"));
    }
}
