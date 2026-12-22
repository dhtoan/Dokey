// Dokey for macOS - plans the synthetic events that replay one edit.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use std::ops::Range;

use crate::apps::{AppKind, DeliveryProfile, Tuning};
use crate::engine::EngineEdit;
use crate::tap_logic::TapState;

/// Typed before deletions with `clear_selection`. It must be a character the
/// address bar does not skip when it looks for a completion: Chrome and Edge
/// ignore U+200B and bring the same completion back ("ddoox" still gave
/// "dđỗ" on Windows, measured in the real address bars), U+00B7 ends it.
pub const SELECTION_GUARD: u16 = 0x00B7; // MIDDLE DOT

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletionStep {
    GuardCharacter,
    SelectLeft,
    Backspace,
}

/// How the old letters go before the new text is typed: selected with
/// Shift+← (typed over) or deleted with Backspace. With `clear_selection`,
/// `SELECTION_GUARD` goes first: it replaces whatever the app had selected
/// after the caret (an address bar's inline completion), and one more
/// step removes it, so the steps always act on the letters Dokey typed.
pub fn deletion_steps(backspaces: usize, select: bool, clear_selection: bool) -> Vec<DeletionStep> {
    if backspaces == 0 {
        return Vec::new();
    }
    let step = if select { DeletionStep::SelectLeft } else { DeletionStep::Backspace };
    let count = if clear_selection { backspaces + 1 } else { backspaces };
    let mut steps = Vec::with_capacity(count + 1);
    if clear_selection {
        steps.push(DeletionStep::GuardCharacter);
    }
    steps.resize(steps.len() + count, step);
    steps
}

fn is_lead_surrogate(unit: u16) -> bool {
    (0xD800..=0xDBFF).contains(&unit)
}

/// Splits `text` into the pieces that go into one key event each: at most
/// `units_per_event` UTF-16 units, but never half of a surrogate pair.
pub fn text_chunks(text: &[u16], units_per_event: usize) -> Vec<Range<usize>> {
    let chunk = units_per_event.max(1);
    let mut chunks = Vec::with_capacity(text.len().div_ceil(chunk));
    let mut start = 0;
    while start < text.len() {
        let mut end = (start + chunk).min(text.len());
        // Never split a surrogate pair across two events.
        if end < text.len() && text.get(end - 1).copied().is_some_and(is_lead_surrogate) {
            end += 1;
        }
        chunks.push(start..end);
        start = end;
    }
    chunks
}

/// The virtual key that text events carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKey {
    /// The key the user just typed.
    Typed,
    /// A key that is not down right now (see `keys::FREE_TEXT_KEYS`).
    Free,
    /// Space, unless Space itself is held; then a free key.
    SpaceUnlessHeld,
    Fixed(u16),
}

/// One thing the tap does while it replays an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Type `SELECTION_GUARD` (key down and up, on a free key).
    Guard,
    /// Shift+←.
    SelectLeft,
    Backspace,
    /// Sleep for this many microseconds.
    Pause(u32),
    /// Type these units of the edit's text in one key event.
    Text(Range<usize>),
    /// Post a copy of the key the user pressed (Return or Tab).
    RepostOriginal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// The old letters are selected and typed over (for the debug log).
    pub selected: bool,
    /// Which key the `Step::Text` events carry; decided once, right before
    /// the first of them is posted.
    pub text_key: TextKey,
    /// Text events are sent as key down and key up (false: key down only).
    pub text_up: bool,
}

/// The profile one edit is replayed with. `spotlight_focused` is only asked
/// when the front app is a normal one.
pub fn effective_profile(state: &TapState, spotlight_focused: impl FnOnce() -> bool) -> DeliveryProfile {
    let mut profile = state.site_profile.unwrap_or(state.profile);
    // Spotlight's search field never becomes the front app; it has an inline
    // completion like a browser address bar, so treat it like one.
    if state.app_kind == AppKind::Normal && spotlight_focused() {
        profile = AppKind::Browser.profile(state.profile.settle > 0, &Tuning::default());
    }
    // Korean rewrites nearly every key. VS Code's terminal (xterm.js) reads
    // Shift+← as an escape sequence, so VS Code gets Backspace instead.
    if state.korean && state.vs_code {
        profile.select = false;
    }
    profile
}

/// Replays `edit`: Backspaces (or a selection), then the new text, then (for
/// Return/Tab) a copy of the original key.
pub fn plan(edit: &EngineEdit, profile: DeliveryProfile, state: &TapState, repost_original: bool) -> Plan {
    // Rich editors (ProseMirror/Tiptap in Claude, Notion…) can ignore synthetic
    // Backspaces: selecting the old letters with Shift+← and typing over them
    // works. Address bars select an inline completion after the caret, which
    // the browser profile clears first (see deletion_steps). Combining marks
    // are skipped: ← moves by whole character.
    let selected = profile.select && !edit.text.is_empty() && !state.combining;
    let mut steps = Vec::new();
    let pause = |steps: &mut Vec<Step>, microseconds: u32| {
        if microseconds > 0 {
            steps.push(Step::Pause(microseconds));
        }
    };

    for step in deletion_steps(edit.backspaces, selected, profile.clear_selection && !state.korean) {
        steps.push(match step {
            DeletionStep::GuardCharacter => Step::Guard,
            DeletionStep::SelectLeft => Step::SelectLeft,
            DeletionStep::Backspace => Step::Backspace,
        });
        pause(&mut steps, profile.step);
    }
    if edit.backspaces > 0 && !edit.text.is_empty() {
        pause(&mut steps, profile.settle);
    }

    let text_key = match profile.text_key {
        -1 => TextKey::Typed,
        // Chromium treats a letter key carrying a Hangul character like Korean IME
        // input and sometimes loses the next Shift+← selection (measured in a
        // ProseMirror editor on Edge: about 1 in 2 first words wrong with a letter
        // key, 1 in 10 with Space). Korean in browsers and Electron apps therefore
        // tags its text with the Space key, unless Space itself is held.
        key if key < 0 => {
            if state.korean && state.app_kind != AppKind::Normal {
                TextKey::SpaceUnlessHeld
            } else {
                TextKey::Free
            }
        }
        key => TextKey::Fixed(u16::try_from(key).unwrap_or(0)),
    };
    for chunk in text_chunks(&edit.text, profile.units_per_event) {
        steps.push(Step::Text(chunk));
        pause(&mut steps, profile.step);
    }
    if !edit.text.is_empty() {
        pause(&mut steps, profile.tail);
    }

    if repost_original {
        steps.push(Step::RepostOriginal);
    }
    Plan { steps, selected, text_key, text_up: profile.text_up }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::site_rule;
    use crate::engine::SharedEngine;
    use crate::text_box::CompletingField;
    use dokey_core::Options;
    use DeletionStep::{Backspace, GuardCharacter, SelectLeft};

    fn edit(backspaces: usize, text: &str) -> EngineEdit {
        EngineEdit { backspaces, text: text.encode_utf16().collect() }
    }

    fn state(kind: AppKind) -> TapState {
        TapState { app_kind: kind, profile: kind.profile(false, &Tuning::default()), ..TapState::default() }
    }

    fn plan_for(e: &EngineEdit, state: &TapState) -> Plan {
        plan(e, effective_profile(state, || false), state, false)
    }

    #[test]
    fn deletion_step_lists() {
        assert_eq!(deletion_steps(0, true, true), []);
        assert_eq!(deletion_steps(0, false, false), []);
        assert_eq!(deletion_steps(2, false, false), [Backspace, Backspace]);
        assert_eq!(deletion_steps(2, true, false), [SelectLeft, SelectLeft]);
        // The guard character is one more thing to remove.
        assert_eq!(deletion_steps(2, true, true), [GuardCharacter, SelectLeft, SelectLeft, SelectLeft]);
        assert_eq!(deletion_steps(1, false, true), [GuardCharacter, Backspace, Backspace]);
    }

    #[test]
    fn chunks_respect_the_limit() {
        let text: Vec<u16> = "abcdefghij".encode_utf16().collect();
        assert_eq!(text_chunks(&text, 20), vec![Range { start: 0, end: 10 }]);
        assert_eq!(text_chunks(&text, 4), [0..4, 4..8, 8..10]);
        assert_eq!(text_chunks(&text, 1).len(), 10);
        assert_eq!(text_chunks(&text, 10), vec![Range { start: 0, end: 10 }]);
        assert_eq!(text_chunks(&[], 20), []);
        // A limit of zero cannot make progress; it is treated as one.
        assert_eq!(text_chunks(&text, 0).len(), 10);
    }

    #[test]
    fn chunks_never_split_a_surrogate_pair() {
        let text: Vec<u16> = "a😀b😀".encode_utf16().collect(); // a, D83D DE00, b, D83D DE00
        assert_eq!(text_chunks(&text, 1), [0..1, 1..3, 3..4, 4..6]);
        assert_eq!(text_chunks(&text, 2), [0..3, 3..6]);
        assert_eq!(text_chunks(&text, 3), [0..3, 3..6]);
        assert_eq!(text_chunks(&text, 4), [0..4, 4..6]);
        assert_eq!(text_chunks(&text, 5), vec![Range { start: 0, end: 6 }]);
        // Every unit is sent exactly once, in order.
        for limit in 1..8 {
            let chunks = text_chunks(&text, limit);
            let joined: Vec<u16> = chunks.iter().flat_map(|range| text[range.clone()].to_vec()).collect();
            assert_eq!(joined, text, "limit {limit}");
            for range in &chunks {
                assert!(!is_lead_surrogate(text[range.end - 1]), "limit {limit}: chunk ends inside a pair");
            }
        }
        // A lone lead surrogate at the very end is sent as it is.
        assert_eq!(text_chunks(&[0x61, 0xD83D], 1), [0..1, 1..2]);
    }

    #[test]
    fn normal_apps_get_backspaces_then_text() {
        let p = plan_for(&edit(2, "ệt"), &state(AppKind::Normal));
        assert_eq!(p.steps, [Step::Backspace, Step::Backspace, Step::Text(0..2)]);
        assert!(!p.selected);
        assert_eq!(p.text_key, TextKey::Free);
        assert!(p.text_up);
    }

    #[test]
    fn electron_apps_select_then_type() {
        let p = plan_for(&edit(2, "ệt"), &state(AppKind::Electron));
        assert_eq!(p.steps, [Step::SelectLeft, Step::SelectLeft, Step::Text(0..2)]);
        assert!(p.selected);
    }

    #[test]
    fn browsers_clear_the_inline_completion_first() {
        let p = plan_for(&edit(1, "đ"), &state(AppKind::Browser));
        assert_eq!(p.steps, [Step::Guard, Step::SelectLeft, Step::SelectLeft, Step::Text(0..1)]);
        // Nothing to delete: nothing to clear either.
        let p = plan_for(&edit(0, "ab"), &state(AppKind::Browser));
        assert_eq!(p.steps, [Step::Text(0..2)]);
    }

    #[test]
    fn a_pure_deletion_uses_backspace_everywhere() {
        // Nothing would be typed over a selection, so it would stay selected.
        let p = plan_for(&edit(2, ""), &state(AppKind::Electron));
        assert_eq!(p.steps, [Step::Backspace, Step::Backspace]);
        assert!(!p.selected);
        let p = plan_for(&edit(2, ""), &state(AppKind::Browser));
        assert_eq!(p.steps, [Step::Guard, Step::Backspace, Step::Backspace, Step::Backspace]);
    }

    #[test]
    fn combining_marks_use_backspace() {
        let mut s = state(AppKind::Electron);
        s.combining = true;
        let p = plan_for(&edit(1, "a\u{301}"), &s);
        assert_eq!(p.steps, [Step::Backspace, Step::Text(0..2)]);
        assert!(!p.selected);
    }

    #[test]
    fn return_and_tab_follow_the_edit() {
        let s = state(AppKind::Normal);
        let p = plan(&edit(1, "ở"), effective_profile(&s, || false), &s, true);
        assert_eq!(p.steps, [Step::Backspace, Step::Text(0..1), Step::RepostOriginal]);
        // Even an edit that changes nothing lets the key through afterwards.
        let p = plan(&edit(0, ""), effective_profile(&s, || false), &s, true);
        assert_eq!(p.steps, [Step::RepostOriginal]);
    }

    #[test]
    fn long_text_is_split_in_events_of_twenty_units() {
        let long = "by the way, this is a long expansion";
        let p = plan_for(&edit(3, long), &state(AppKind::Normal));
        let texts: Vec<&Step> = p.steps.iter().filter(|step| matches!(step, Step::Text(_))).collect();
        assert_eq!(texts, [&Step::Text(0..20), &Step::Text(20..36)]);
    }

    #[test]
    fn google_docs_gets_one_unit_per_event_and_pauses() {
        let mut s = state(AppKind::Browser);
        s.site_profile = site_rule::profile_for_window_title("Untitled - Google Docs", false);
        let p = plan_for(&edit(1, "ab"), &s);
        assert_eq!(
            p.steps,
            [
                // No guard character: the site profile has no inline completion to clear.
                Step::SelectLeft,
                Step::Pause(2_000),
                Step::Pause(6_000),
                Step::Text(0..1),
                Step::Pause(2_000),
                Step::Text(1..2),
                Step::Pause(2_000),
            ]
        );
    }

    #[test]
    fn pauses_follow_the_profile() {
        let tuning = Tuning(vec![
            ("electron.step".to_string(), 100),
            ("electron.settle".to_string(), 200),
            ("electron.tail".to_string(), 300),
        ]);
        let s = TapState { profile: AppKind::Electron.profile(false, &tuning), ..state(AppKind::Electron) };
        let p = plan_for(&edit(1, "ab"), &s);
        assert_eq!(
            p.steps,
            [
                Step::SelectLeft,
                Step::Pause(100),
                Step::Pause(200),
                Step::Text(0..2),
                Step::Pause(100),
                Step::Pause(300)
            ]
        );
        // No deletion: no settling pause. No text: no tail pause.
        let p = plan_for(&edit(0, "ab"), &s);
        assert_eq!(p.steps, [Step::Text(0..2), Step::Pause(100), Step::Pause(300)]);
        let p = plan_for(&edit(1, ""), &s);
        assert_eq!(p.steps, [Step::Backspace, Step::Pause(100)]);
    }

    #[test]
    fn slow_machine_pause_comes_before_the_new_text() {
        let s = TapState { profile: AppKind::Electron.profile(true, &Tuning::default()), ..state(AppKind::Electron) };
        let p = plan_for(&edit(1, "à"), &s);
        assert_eq!(p.steps, [Step::SelectLeft, Step::Pause(2_000), Step::Text(0..1)]);
    }

    #[test]
    fn spotlight_is_treated_like_an_address_bar() {
        let s = state(AppKind::Normal);
        let profile = effective_profile(&s, || true);
        assert_eq!(profile, AppKind::Browser.profile(false, &Tuning::default()));
        let p = plan(&edit(1, "đ"), profile, &s, false);
        assert_eq!(p.steps, [Step::Guard, Step::SelectLeft, Step::SelectLeft, Step::Text(0..1)]);

        // Only asked for normal apps: a browser is never Spotlight.
        let browser = state(AppKind::Browser);
        let profile = effective_profile(&browser, || panic!("not asked for a browser"));
        assert_eq!(profile, browser.profile);
    }

    #[test]
    fn spotlight_keeps_a_pause_the_app_profile_has() {
        // Dokey's own panel and Spotlight share the normal profile; a tuned
        // settle time there carries over as the slow-machine pause.
        let tuning = Tuning(vec![("normal.settle".to_string(), 5_000)]);
        let s = TapState { profile: AppKind::Normal.profile(false, &tuning), ..state(AppKind::Normal) };
        assert_eq!(effective_profile(&s, || true).settle, 2_000);
    }

    #[test]
    fn korean_in_vs_code_uses_backspace() {
        let mut s = state(AppKind::Electron);
        s.korean = true;
        s.vs_code = true;
        let p = plan_for(&edit(1, "한"), &s);
        assert_eq!(p.steps, [Step::Backspace, Step::Text(0..1)]);
        assert_eq!(p.text_key, TextKey::SpaceUnlessHeld);
        // Vietnamese in VS Code still selects.
        s.korean = false;
        assert!(plan_for(&edit(1, "à"), &s).selected);
    }

    #[test]
    fn korean_in_browsers_skips_the_guard_and_types_on_space() {
        let mut s = state(AppKind::Browser);
        s.korean = true;
        let p = plan_for(&edit(1, "한"), &s);
        assert_eq!(p.steps, [Step::SelectLeft, Step::Text(0..1)]);
        assert_eq!(p.text_key, TextKey::SpaceUnlessHeld);
        // In normal apps Korean text rides on a free key like Vietnamese.
        let mut s = state(AppKind::Normal);
        s.korean = true;
        assert_eq!(plan_for(&edit(1, "한"), &s).text_key, TextKey::Free);
    }

    #[test]
    fn text_key_follows_the_tuning() {
        let with_key = |key: i64| {
            let tuning = Tuning(vec![("normal.textKey".to_string(), key), ("normal.textUp".to_string(), 0)]);
            let s = TapState { profile: AppKind::Normal.profile(false, &tuning), ..state(AppKind::Normal) };
            plan_for(&edit(0, "a"), &s)
        };
        assert_eq!(with_key(-1).text_key, TextKey::Typed);
        assert_eq!(with_key(-2).text_key, TextKey::Free);
        assert_eq!(with_key(49).text_key, TextKey::Fixed(49));
        assert_eq!(with_key(0).text_key, TextKey::Fixed(0));
        assert!(!with_key(0).text_up);
    }

    /// Replays a plan in a text box that completes like an address bar.
    fn apply(plan: &Plan, text: &[u16], field: &mut CompletingField) {
        for step in &plan.steps {
            match step {
                Step::Guard => field.type_units(&[SELECTION_GUARD]),
                Step::SelectLeft => field.shift_left(),
                Step::Backspace => field.backspace(),
                Step::Text(range) => field.type_units(&text[range.clone()]),
                Step::Pause(_) | Step::RepostOriginal => {}
            }
        }
    }

    const COMPLETIONS: [&str; 4] = ["dantri.com.vn", "thanhnien.vn", "duoc.vn", "vietnamnet.vn"];
    const WORDS: [(&str, &str); 4] =
        [("ddoox ", "đỗ "), ("thaayf ", "thầy "), ("dduowcj ", "được "), ("Vieetj ", "Việt ")];

    /// Ported from SelfTest.swift: the send path against a text box that
    /// selects an inline completion after the caret, like an address bar
    /// ("dd" used to give "dđ" there).
    #[test]
    fn deletion_steps_survive_an_inline_completion() {
        for (keys, expected) in WORDS {
            for (select, completes) in [(true, true), (false, true), (true, false), (false, false)] {
                let mut field = CompletingField::new(if completes { &COMPLETIONS } else { &[] });
                let engine = SharedEngine::new(Options::default());
                for ch in keys.chars() {
                    let Some(e) = engine.key(ch) else {
                        field.type_units(ch.encode_utf16(&mut [0; 2]));
                        continue;
                    };
                    for step in deletion_steps(e.backspaces, select && !e.text.is_empty(), true) {
                        match step {
                            GuardCharacter => field.type_units(&[SELECTION_GUARD]),
                            SelectLeft => field.shift_left(),
                            Backspace => field.backspace(),
                        }
                    }
                    if !e.text.is_empty() {
                        field.type_units(&e.text);
                    }
                }
                assert_eq!(field.typed_text(), expected, "completes: {completes}, select: {select}, keys: {keys}");
            }
        }
    }

    /// The same box, driven by the whole plan each kind of app gets.
    #[test]
    fn browser_plans_survive_an_inline_completion() {
        let docs = site_rule::profile_for_window_title("Google Docs", false);
        for (keys, expected) in WORDS {
            for completes in [true, false] {
                for (label, s) in [
                    ("browser", state(AppKind::Browser)),
                    ("google docs", TapState { site_profile: docs, ..state(AppKind::Browser) }),
                    ("spotlight", state(AppKind::Normal)),
                ] {
                    // Google Docs has no inline completion to fight with.
                    if label == "google docs" && completes {
                        continue;
                    }
                    let mut field = CompletingField::new(if completes { &COMPLETIONS } else { &[] });
                    let engine = SharedEngine::new(Options::default());
                    for ch in keys.chars() {
                        match engine.key(ch) {
                            Some(e) => {
                                let profile = effective_profile(&s, || label == "spotlight");
                                apply(&plan(&e, profile, &s, false), &e.text, &mut field);
                            }
                            None => field.type_units(ch.encode_utf16(&mut [0; 2])),
                        }
                    }
                    assert_eq!(field.typed_text(), expected, "{label}, completes: {completes}, keys: {keys}");
                }
            }
        }
    }

    /// Backspace-only apps (and a plain text box) never see the guard character.
    #[test]
    fn normal_and_electron_plans_in_a_plain_box() {
        for (keys, expected) in WORDS {
            for kind in [AppKind::Normal, AppKind::Electron] {
                let s = state(kind);
                let mut field = CompletingField::new(&[]);
                let engine = SharedEngine::new(Options::default());
                for ch in keys.chars() {
                    match engine.key(ch) {
                        Some(e) => {
                            let p = plan_for(&e, &s);
                            assert!(!p.steps.contains(&Step::Guard));
                            apply(&p, &e.text, &mut field);
                        }
                        None => field.type_units(ch.encode_utf16(&mut [0; 2])),
                    }
                }
                assert_eq!(field.typed_text(), expected, "{kind:?}: {keys}");
            }
        }
    }
}
