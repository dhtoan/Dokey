// Dokey for macOS - a small JSON reader for the GitHub release description.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

/// A parsed JSON value. Objects keep their members in document order.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(text) => Some(text),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    /// A number that is a whole number an `i64` can hold exactly.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Number(n) if n.fract() == 0.0 && n.abs() < 9.0e15 => Some(*n as i64),
            _ => None,
        }
    }
}

/// Deeper documents than this are refused instead of risking the stack; the
/// release description is four levels deep.
const MAX_DEPTH: usize = 64;

/// Parses a UTF-8 JSON document. `None` when it is not valid JSON.
pub fn parse(bytes: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(bytes).ok()?;
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut parser = Parser { bytes: text.as_bytes(), position: 0 };
    let value = parser.value(0)?;
    parser.skip_whitespace();
    (parser.position == parser.bytes.len()).then_some(value)
}

struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.position += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Option<()> {
        (self.peek() == Some(byte)).then(|| self.position += 1)
    }

    fn literal(&mut self, word: &str, value: Value) -> Option<Value> {
        let end = self.position.checked_add(word.len())?;
        (self.bytes.get(self.position..end)? == word.as_bytes()).then(|| {
            self.position = end;
            value
        })
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_whitespace();
        match self.peek()? {
            b'{' => self.object(depth),
            b'[' => self.array(depth),
            b'"' => self.string().map(Value::String),
            b't' => self.literal("true", Value::Bool(true)),
            b'f' => self.literal("false", Value::Bool(false)),
            b'n' => self.literal("null", Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    fn object(&mut self, depth: usize) -> Option<Value> {
        self.eat(b'{')?;
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.eat(b'}').is_some() {
            return Some(Value::Object(members));
        }
        loop {
            self.skip_whitespace();
            let name = self.string()?;
            self.skip_whitespace();
            self.eat(b':')?;
            members.push((name, self.value(depth + 1)?));
            self.skip_whitespace();
            if self.eat(b',').is_none() {
                self.eat(b'}')?;
                return Some(Value::Object(members));
            }
        }
    }

    fn array(&mut self, depth: usize) -> Option<Value> {
        self.eat(b'[')?;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.eat(b']').is_some() {
            return Some(Value::Array(items));
        }
        loop {
            items.push(self.value(depth + 1)?);
            self.skip_whitespace();
            if self.eat(b',').is_none() {
                self.eat(b']')?;
                return Some(Value::Array(items));
            }
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.position;
        let digits = |parser: &mut Self| {
            let from = parser.position;
            while matches!(parser.peek(), Some(b'0'..=b'9')) {
                parser.position += 1;
            }
            parser.position > from
        };
        let _ = self.eat(b'-');
        // No leading zeros: "0" or a digit from 1 to 9 followed by more.
        if self.eat(b'0').is_none() && !digits(self) {
            return None;
        }
        if self.eat(b'.').is_some() && !digits(self) {
            return None;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.position += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.position += 1;
            }
            if !digits(self) {
                return None;
            }
        }
        let text = std::str::from_utf8(self.bytes.get(start..self.position)?).ok()?;
        text.parse().ok().map(Value::Number)
    }

    fn hex4(&mut self) -> Option<u32> {
        let end = self.position.checked_add(4)?;
        let digits = std::str::from_utf8(self.bytes.get(self.position..end)?).ok()?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        self.position = end;
        u32::from_str_radix(digits, 16).ok()
    }

    /// `\uXXXX`, with the `\u` already read. Surrogate pairs make one character.
    fn unicode_escape(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if !(0xD800..=0xDBFF).contains(&first) {
            // A lone trail surrogate is not a character: `from_u32` refuses it.
            return char::from_u32(first);
        }
        self.eat(b'\\')?;
        self.eat(b'u')?;
        let second = self.hex4()?;
        if !(0xDC00..=0xDFFF).contains(&second) {
            return None;
        }
        char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
    }

    fn string(&mut self) -> Option<String> {
        self.eat(b'"')?;
        let mut out = String::new();
        loop {
            // Copy everything up to the next quote or backslash in one piece.
            // Both are ASCII, so the piece ends on a character boundary.
            let start = self.position;
            while !matches!(self.peek()?, b'"' | b'\\') {
                if self.peek()? < 0x20 {
                    return None; // control characters must be escaped
                }
                self.position += 1;
            }
            out.push_str(std::str::from_utf8(self.bytes.get(start..self.position)?).ok()?);
            if self.eat(b'"').is_some() {
                return Some(out);
            }
            self.eat(b'\\')?;
            let escape = self.peek()?;
            self.position += 1;
            out.push(match escape {
                b'"' => '"',
                b'\\' => '\\',
                b'/' => '/',
                b'b' => '\u{8}',
                b'f' => '\u{C}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => self.unicode_escape()?,
                _ => return None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(json: &str) -> Option<Value> {
        parse(json.as_bytes())
    }

    #[test]
    fn scalars() {
        assert_eq!(text("null"), Some(Value::Null));
        assert_eq!(text(" true "), Some(Value::Bool(true)));
        assert_eq!(text("false"), Some(Value::Bool(false)));
        assert_eq!(text("0"), Some(Value::Number(0.0)));
        assert_eq!(text("-12.5e2"), Some(Value::Number(-1250.0)));
        assert_eq!(text("1E+2"), Some(Value::Number(100.0)));
        assert_eq!(text("\"\""), Some(Value::String(String::new())));
    }

    #[test]
    fn strings_and_escapes() {
        assert_eq!(
            text(r#""a\"b\\c\/d\n\t\r\b\f""#).as_ref().and_then(Value::as_str),
            Some("a\"b\\c/d\n\t\r\u{8}\u{C}")
        );
        assert_eq!(text(r#""Vi\u1ec7t Nam""#).as_ref().and_then(Value::as_str), Some("Việt Nam"));
        assert_eq!(text(r#""\ud83d\ude00""#).as_ref().and_then(Value::as_str), Some("😀"));
        assert_eq!(text("\"Việt 한국 😀\"").as_ref().and_then(Value::as_str), Some("Việt 한국 😀"));
        // Broken escapes and raw control characters are errors.
        assert_eq!(text(r#""\ud83d""#), None);
        assert_eq!(text(r#""\ud83d\u0041""#), None);
        assert_eq!(text(r#""\ude00""#), None);
        assert_eq!(text(r#""\u12""#), None);
        assert_eq!(text(r#""\u+123""#), None);
        assert_eq!(text(r#""\x""#), None);
        assert_eq!(text("\"a\nb\""), None);
        assert_eq!(text("\"open"), None);
    }

    #[test]
    fn containers() {
        let value = text(r#" { "a" : [1, 2, {"b": null}], "c": {}, "d": [] } "#).expect("valid");
        assert_eq!(value.get("a").and_then(Value::as_array).map(<[Value]>::len), Some(3));
        assert_eq!(value.get("a").and_then(|a| a.as_array()?.get(2)?.get("b")), Some(&Value::Null));
        assert_eq!(value.get("c"), Some(&Value::Object(Vec::new())));
        assert_eq!(value.get("d"), Some(&Value::Array(Vec::new())));
        assert_eq!(value.get("missing"), None);
        assert_eq!(Value::Null.get("a"), None);
    }

    #[test]
    fn whole_numbers() {
        assert_eq!(text("1048576").as_ref().and_then(Value::as_i64), Some(1_048_576));
        assert_eq!(text("-3").as_ref().and_then(Value::as_i64), Some(-3));
        assert_eq!(text("1.5").as_ref().and_then(Value::as_i64), None);
        assert_eq!(text("1e300").as_ref().and_then(Value::as_i64), None);
        assert_eq!(text("\"12\"").as_ref().and_then(Value::as_i64), None);
    }

    #[test]
    fn invalid_documents() {
        for bad in [
            "",
            " ",
            "{",
            "[",
            "[1,]",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{a:1}",
            "[1 2]",
            "01",
            "1.",
            ".5",
            "-",
            "+1",
            "1e",
            "tru",
            "nul",
            "[]]",
            "{} {}",
            "'a'",
            "[\"a\":1]",
        ] {
            assert_eq!(text(bad), None, "{bad:?}");
        }
        assert_eq!(parse(&[0xFF, 0xFE]), None, "not UTF-8");
    }

    #[test]
    fn byte_order_mark_is_skipped() {
        assert_eq!(parse(b"\xEF\xBB\xBF[true]"), Some(Value::Array(vec![Value::Bool(true)])));
    }

    #[test]
    fn deep_nesting_is_refused_not_overflowed() {
        let deep = "[".repeat(100_000);
        assert_eq!(text(&deep), None);
        let ok = format!("{}{}", "[".repeat(60), "]".repeat(60));
        assert!(text(&ok).is_some());
    }
}
