// Dokey for macOS - the checks of `Dokey --self-test` that need nothing from
// the system: the bundled engine, app classification and the send path.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use dokey_core::Language;

use crate::apps::{self, AppKind};
use crate::delivery::{deletion_steps, DeletionStep, SELECTION_GUARD};
use crate::engine::SharedEngine;
use crate::keys::us_letter;
use crate::prefs::{engine_options, ENCODING_UNICODE, METHOD_TELEX, METHOD_VNI};
use crate::text_box::CompletingField;

/// One line of the self-test: what came out and what should have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub name: String,
    pub actual: String,
    pub expected: String,
}

impl Check {
    pub fn new(name: impl Into<String>, actual: impl Into<String>, expected: impl Into<String>) -> Check {
        Check { name: name.into(), actual: actual.into(), expected: expected.into() }
    }

    /// A check of a condition rather than of a text.
    pub fn of(name: &str, holds: bool) -> Check {
        Check::new(name, if holds { "ok" } else { "bad" }, "ok")
    }

    pub fn passed(&self) -> bool {
        self.actual == self.expected
    }

    /// The line `--self-test` prints for this check.
    pub fn line(&self) -> String {
        if self.passed() {
            format!("ok    {}", self.name)
        } else {
            format!("FAIL  {}: got \"{}\", expected \"{}\"", self.name, self.actual, self.expected)
        }
    }
}

/// The last line of `--self-test`.
pub fn summary(failures: usize) -> String {
    if failures == 0 {
        "All self-tests passed.".to_string()
    } else {
        format!("{failures} self-test(s) failed.")
    }
}

fn telex_engine(quick_telex: bool) -> SharedEngine {
    SharedEngine::new(engine_options(METHOD_TELEX, ENCODING_UNICODE, true, true, quick_telex))
}

/// Runs every check that needs no window, keyboard or Accessibility permission.
pub fn run() -> Vec<Check> {
    let mut checks = Vec::new();

    let telex = telex_engine(false);
    checks.push(Check::new("telex sentence", telex.simulate("Xin chaof cacs banj "), "Xin chào các bạn "));
    checks.push(Check::new("telex dd/uow", telex.simulate("dduowngf "), "đường "));
    checks.push(Check::new("english kept", telex.simulate("windows chrome "), "windows chrome "));
    checks.push(Check::new("end-of-word fix", telex.simulate("thuowr "), "thuở "));
    checks.push(Check::new("undo by repeat", telex.simulate("aaa "), "aa "));

    let vni = SharedEngine::new(engine_options(METHOD_VNI, ENCODING_UNICODE, false, true, false));
    checks.push(Check::new("vni", vni.simulate("Vie65t Nam "), "Việt Nam "));
    checks.push(Check::new("old tone style", vni.simulate("hoa2 "), "hòa "));

    let macros = telex_engine(true);
    macros.set_macros("vn = Việt Nam");
    checks.push(Check::new("macro", macros.simulate("vn "), "Việt Nam "));
    checks.push(Check::new("quick telex", macros.simulate("ccaof "), "chào "));
    checks.push(Check::new("highland names", macros.simulate("DDawks Lawks "), "Đắk Lắk "));
    macros.reset();
    for ch in "tieengs".chars() {
        macros.key(ch);
    }
    let undone = match macros.undo() {
        Some(edit) => format!("{}:{}", edit.backspaces, String::from_utf16_lossy(&edit.text)),
        None => "nil".to_string(),
    };
    checks.push(Check::new("undo", undone, "3:eengs"));

    let korean = telex_engine(false);
    korean.set_language(Language::Korean);
    checks.push(Check::new("korean", korean.simulate("dkssudgktpdy gksrnr"), "안녕하세요 한국"));
    checks.push(Check::new("korean split", korean.simulate("rkqtdl dlTdj"), "값이 있어"));
    let letters: String = [(4, false), (40, false), (15, true), (50, false)]
        .into_iter()
        .map(|(key, shift)| us_letter(key, shift).unwrap_or('-'))
        .collect();
    checks.push(Check::new("korean key codes", letters, "hkR-"));
    checks
        .push(Check::of("vscode", apps::is_vs_code("com.microsoft.VSCode") && !apps::is_vs_code("com.google.Chrome")));

    let kinds = [
        ("com.google.Chrome", AppKind::Browser),
        ("com.microsoft.edgemac", AppKind::Browser),
        ("com.anthropic.claudefordesktop", AppKind::Electron),
        ("com.microsoft.VSCode", AppKind::Electron),
        ("com.apple.TextEdit", AppKind::Normal),
    ];
    for (id, kind) in kinds {
        checks.push(Check::new(format!("classify {id}"), apps::classify(id, || None).raw_value(), kind.raw_value()));
    }

    // The send path against a text box that selects an inline completion after
    // the caret, like an address bar ("dd" used to give "dđ" there).
    for (keys, expected) in [("ddoox ", "đỗ "), ("thaayf ", "thầy "), ("dduowcj ", "được "), ("Vieetj ", "Việt ")]
    {
        for (select, completes) in [(true, true), (false, true), (true, false), (false, false)] {
            let name = format!(
                "{} box, {}: {keys}",
                if completes { "completion" } else { "plain" },
                if select { "select" } else { "backspace" }
            );
            checks.push(Check::new(name, typed_into_box(keys, select, completes), expected));
        }
    }
    checks
}

/// Types `keys` through the engine into a text box, deleting the way the
/// event tap does, and returns what the box then holds.
fn typed_into_box(keys: &str, select: bool, completes: bool) -> String {
    const WORDS: [&str; 4] = ["dantri.com.vn", "thanhnien.vn", "duoc.vn", "vietnamnet.vn"];
    let mut field = CompletingField::new(if completes { &WORDS } else { &[] });
    let engine = telex_engine(false);
    for ch in keys.chars() {
        let Some(edit) = engine.key(ch) else {
            field.type_units(ch.encode_utf16(&mut [0; 2]));
            continue;
        };
        for step in deletion_steps(edit.backspaces, select && !edit.text.is_empty(), true) {
            match step {
                DeletionStep::GuardCharacter => field.type_units(&[SELECTION_GUARD]),
                DeletionStep::SelectLeft => field.shift_left(),
                DeletionStep::Backspace => field.backspace(),
            }
        }
        if !edit.text.is_empty() {
            field.type_units(&edit.text);
        }
    }
    field.typed_text()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_check_passes() {
        let checks = run();
        assert_eq!(checks.len(), 36);
        let failed: Vec<String> = checks.iter().filter(|check| !check.passed()).map(Check::line).collect();
        assert!(failed.is_empty(), "{}", failed.join("\n"));
    }

    #[test]
    fn lines_look_like_the_swift_self_test() {
        assert_eq!(Check::new("vni", "a", "a").line(), "ok    vni");
        assert_eq!(Check::new("vni", "a", "b").line(), "FAIL  vni: got \"a\", expected \"b\"");
        assert_eq!(Check::of("vscode", false).line(), "FAIL  vscode: got \"bad\", expected \"ok\"");
        assert_eq!(summary(0), "All self-tests passed.");
        assert_eq!(summary(2), "2 self-test(s) failed.");
    }
}
