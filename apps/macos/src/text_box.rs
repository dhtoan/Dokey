// Dokey for macOS - a model of a text box with inline completion, for
// checking the send path without a window (`--self-test` and the unit tests).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

/// A one-line text box that, like a browser address bar, fills in the rest of a
/// known word after each typed letter and selects it (anchor at the caret).
#[derive(Clone, Debug, Default)]
pub struct CompletingField {
    text: Vec<u16>,
    anchor: usize,
    focus: usize,
    words: Vec<Vec<u16>>,
}

impl CompletingField {
    pub fn new(words: &[&str]) -> CompletingField {
        CompletingField {
            words: words.iter().map(|word| word.encode_utf16().collect()).collect(),
            ..CompletingField::default()
        }
    }

    /// What the user typed: the text up to the selection (the completion is not theirs).
    pub fn typed_text(&self) -> String {
        let end = self.anchor.min(self.focus).min(self.text.len());
        String::from_utf16_lossy(self.text.get(..end).unwrap_or(&[]))
    }

    fn replace_selection(&mut self, units: &[u16]) {
        let low = self.anchor.min(self.focus);
        let high = self.anchor.max(self.focus);
        self.text.splice(low..high, units.iter().copied());
        self.anchor = low + units.len();
        self.focus = self.anchor;
    }

    pub fn type_units(&mut self, units: &[u16]) {
        self.replace_selection(units);
        // Inline completion of what is typed so far. Like Chrome, it skips U+200B.
        let typed: Vec<u16> = self.text.iter().copied().filter(|unit| *unit != 0x200B).map(lower).collect();
        if self.anchor != self.text.len() || typed.is_empty() {
            return;
        }
        let completion = self.words.iter().find(|word| word.len() > typed.len() && word.starts_with(&typed));
        if let Some(word) = completion {
            self.text.extend_from_slice(word.get(typed.len()..).unwrap_or(&[]));
            self.focus = self.text.len();
        }
    }

    /// Shift+←.
    pub fn shift_left(&mut self) {
        self.focus = self.focus.saturating_sub(1);
    }

    pub fn backspace(&mut self) {
        if self.anchor != self.focus {
            self.replace_selection(&[]);
        } else if self.focus > 0 {
            self.text.remove(self.focus - 1);
            self.focus -= 1;
            self.anchor = self.focus;
        }
    }
}

fn lower(unit: u16) -> u16 {
    if (0x41..=0x5A).contains(&unit) {
        unit + 32
    } else {
        unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn completes_and_selects_the_rest() {
        let mut field = CompletingField::new(&["dantri.com.vn"]);
        field.type_units(&units("d"));
        assert_eq!(field.typed_text(), "d");
        assert_eq!(String::from_utf16_lossy(&field.text), "dantri.com.vn");
        // Typing replaces the selected completion and completes again.
        field.type_units(&units("a"));
        assert_eq!(field.typed_text(), "da");
        // A letter that no word starts with ends the completion.
        field.type_units(&units("x"));
        assert_eq!(String::from_utf16_lossy(&field.text), "dax");
    }

    #[test]
    fn backspace_spends_itself_on_the_completion() {
        // This is why a plain Backspace is not enough in an address bar.
        let mut field = CompletingField::new(&["dantri.com.vn"]);
        field.type_units(&units("d"));
        field.backspace();
        assert_eq!(String::from_utf16_lossy(&field.text), "d");
        field.backspace();
        assert_eq!(String::from_utf16_lossy(&field.text), "");
    }

    #[test]
    fn shift_left_shrinks_the_completion_selection() {
        // ... and why Shift+← alone is not enough either ("dd" gave "dđ").
        let mut field = CompletingField::new(&["dantri.com.vn"]);
        field.type_units(&units("d"));
        field.shift_left();
        field.type_units(&units("đ"));
        assert_eq!(field.typed_text(), "dđ");
        assert_eq!(String::from_utf16_lossy(&field.text), "dđn");
    }

    #[test]
    fn zero_width_space_does_not_end_a_completion() {
        let mut field = CompletingField::new(&["dantri.com.vn"]);
        field.type_units(&units("d"));
        field.type_units(&[0x200B]);
        assert!(field.text.len() > 2, "the completion came back");
        // U+00B7 does end it.
        let mut field = CompletingField::new(&["dantri.com.vn"]);
        field.type_units(&units("d"));
        field.type_units(&[0x00B7]);
        assert_eq!(field.text, [0x64, 0x00B7]);
    }

    #[test]
    fn completion_ignores_case() {
        let mut field = CompletingField::new(&["vietnamnet.vn"]);
        field.type_units(&units("V"));
        assert_eq!(String::from_utf16_lossy(&field.text), "Vietnamnet.vn");
        assert_eq!(field.typed_text(), "V");
    }

    #[test]
    fn plain_box_edits() {
        let mut field = CompletingField::new(&[]);
        field.type_units(&units("abc"));
        field.shift_left();
        field.shift_left();
        field.type_units(&units("x"));
        assert_eq!(field.typed_text(), "ax");
        field.backspace();
        field.backspace();
        field.backspace(); // nothing left: no panic
        field.shift_left();
        assert_eq!(field.typed_text(), "");
    }
}
