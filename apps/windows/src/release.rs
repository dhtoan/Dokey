// Dokey for Windows - a GitHub release and how versions compare (no Win32 calls).
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

/// A release as the GitHub API describes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Release {
    /// "0.5.2"
    pub version: String,
    /// The release notes as plain text.
    pub notes: String,
    /// The release page.
    pub page: String,
    /// https URL of `Dokey-<version>-Windows-Setup.exe`, empty when the release has none.
    pub installer: String,
    pub size: u64,
    /// Lower-case hex digest from GitHub, empty when it gave none.
    pub sha256: String,
}

// ---- versions ------------------------------------------------------------------------

/// Major, minor, patch of a version string ("v0.5.2-beta" -> 0, 5, 2).
/// A number too large for `u32` stays at `u32::MAX`.
pub fn version_parts(text: &str) -> [u32; 3] {
    let bytes = text.as_bytes();
    let mut parts = [0u32; 3];
    let mut at = usize::from(matches!(bytes.first(), Some(b'v' | b'V')));
    for part in &mut parts {
        if !bytes.get(at).is_some_and(u8::is_ascii_digit) {
            break;
        }
        while let Some(digit) = bytes.get(at).filter(|byte| byte.is_ascii_digit()) {
            *part = part.saturating_mul(10).saturating_add(u32::from(digit - b'0'));
            at += 1;
        }
        if bytes.get(at) != Some(&b'.') {
            break;
        }
        at += 1;
    }
    parts
}

/// "v0.5.2" > "0.5.1"? A pre-release suffix ("0.5.0-beta") is ignored.
pub fn is_newer_version(tag: &str, current: &str) -> bool {
    version_parts(tag) > version_parts(current)
}

/// The installer's file version must be the release's. `most` and `least`
/// are `dwFileVersionMS` and `dwFileVersionLS` of its version resource.
pub fn file_version_matches(most: u32, least: u32, version: &str) -> bool {
    version_parts(version) == [most >> 16, most & 0xFFFF, least >> 16]
}

// ---- small helpers of the updater ------------------------------------------------------

/// Lower-case hex of a digest.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The command line of the installer.
/// /SILENT shows only a progress window. /relaunch=1 starts the new Dokey afterwards.
pub fn installer_arguments(all_users: bool) -> String {
    let scope = if all_users { "/ALLUSERS" } else { "/CURRENTUSER" };
    format!("/SILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL /relaunch=1 {scope}")
}

// ---- a small JSON reader (objects, arrays, strings, numbers, literals) ---------------

#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool,
    Number(f64),
    Text(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The first member with this key, when this is an object that has one.
    fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The string member with this key, empty when there is none.
    fn text(&self, key: &str) -> &str {
        match self.get(key) {
            Some(Json::Text(text)) => text,
            _ => "",
        }
    }
}

/// Values nested deeper than this are refused: the reader calls itself for each level.
const MAX_DEPTH: u32 = 32;

struct JsonReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl JsonReader<'_> {
    /// The whole text as one value, `None` when it is not JSON.
    fn read(bytes: &[u8]) -> Option<Json> {
        let mut reader = JsonReader { bytes, at: 0 };
        let value = reader.value(0)?;
        reader.space();
        (reader.at == bytes.len()).then_some(value)
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    /// Steps over `byte` when it is next.
    fn eat(&mut self, byte: u8) -> bool {
        let found = self.peek() == Some(byte);
        self.at += usize::from(found);
        found
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Option<Json> {
        if !self.bytes[self.at..].starts_with(word.as_bytes()) {
            return None;
        }
        self.at += word.len();
        Some(value)
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = self.bytes.get(self.at..self.at + 4)?;
        let mut value = 0;
        for &digit in digits {
            value = (value << 4) | char::from(digit).to_digit(16)?;
        }
        self.at += 4;
        Some(value)
    }

    fn string(&mut self) -> Option<String> {
        if !self.eat(b'"') {
            return None;
        }
        let mut out = Vec::new();
        let push = |out: &mut Vec<u8>, c: char| out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        loop {
            let byte = self.peek()?; // the end of the text: no closing quote
            self.at += 1;
            match byte {
                b'"' => break,
                b'\\' => {
                    let escape = self.peek()?;
                    self.at += 1;
                    match escape {
                        b'"' | b'\\' | b'/' => out.push(escape),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            // A high surrogate and the low one after it are one character.
                            if (0xD800..0xDC00).contains(&code) && self.bytes[self.at..].starts_with(b"\\u") {
                                let back = self.at;
                                self.at += 2;
                                let low = self.hex4()?;
                                if (0xDC00..0xE000).contains(&low) {
                                    code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                                } else {
                                    self.at = back; // not a pair: read that escape on its own
                                }
                            }
                            // A surrogate without its other half is not a character.
                            push(&mut out, char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
                        }
                        _ => return None,
                    }
                }
                _ => out.push(byte),
            }
        }
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn value(&mut self, depth: u32) -> Option<Json> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.space();
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                self.space();
                if self.eat(b'}') {
                    return Some(Json::Object(members));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.space();
                    if !self.eat(b':') {
                        return None;
                    }
                    members.push((key, self.value(depth + 1)?));
                    self.space();
                    if self.eat(b'}') {
                        return Some(Json::Object(members));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.eat(b']') {
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.space();
                    if self.eat(b']') {
                        return Some(Json::Array(items));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'"' => self.string().map(Json::Text),
            b't' => self.literal("true", Json::Bool),
            b'f' => self.literal("false", Json::Bool),
            b'n' => self.literal("null", Json::Null),
            _ => {
                let start = self.at;
                while self.peek().is_some_and(|byte| byte.is_ascii_digit() || b"+-.eE".contains(&byte)) {
                    self.at += 1;
                }
                (self.at > start).then(|| Json::Number(leading_number(&self.bytes[start..self.at])))
            }
        }
    }
}

/// The number at the start of text made of digits and "+-.eE", as C's
/// `strtod` reads it: the longest prefix that is a number, 0 when none is.
fn leading_number(text: &[u8]) -> f64 {
    let digits =
        |from: usize| text.get(from..).map_or(0, |rest| rest.iter().take_while(|byte| byte.is_ascii_digit()).count());
    let sign = usize::from(matches!(text.first(), Some(b'+' | b'-')));
    let whole = digits(sign);
    let mut end = sign + whole;
    let mut fraction = 0;
    if text.get(end) == Some(&b'.') {
        fraction = digits(end + 1);
        if whole + fraction > 0 {
            end += 1 + fraction;
        }
    }
    if whole + fraction == 0 {
        return 0.0;
    }
    if matches!(text.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + usize::from(matches!(text.get(end + 1), Some(b'+' | b'-')));
        if digits(exponent) > 0 {
            end = exponent + digits(exponent);
        }
    }
    std::str::from_utf8(&text[..end]).ok().and_then(|number| number.parse().ok()).unwrap_or(0.0)
}

// ---- release notes -----------------------------------------------------------------------

/// The dialog shows this much of the notes, counted in UTF-16 units.
const NOTES_LIMIT: usize = 1500;

/// Takes "**" and "`" out of a line: every "**" first (also one that two
/// others leave behind), then every "`".
fn strip_marks(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if c == '*' && out.ends_with('*') {
            out.pop();
        } else {
            out.push(c);
        }
    }
    out.retain(|c| c != '`');
    out
}

/// Release notes are Markdown; the dialog shows them as plain text.
fn plain_notes(markdown: &str) -> String {
    let mut out = String::new();
    let (mut last_empty, mut in_code) = (true, false);
    for raw in markdown.split('\n') {
        let mut line = raw.trim_end_matches(['\r', ' ']).trim_start_matches(' ').to_string();
        if line.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if line.starts_with('<') || line.starts_with("![") {
            continue;
        }
        if !in_code {
            line = line.trim_start_matches(['#', '>']).to_string();
            if line.starts_with("- ") || line.starts_with("* ") {
                line = format!("• {}", &line[2..]);
            }
            line = strip_marks(&line);
            // [text](link) -> text
            let mut from = 0; // there is no '[' before this
            while let Some(open) = line[from..].find('[').map(|at| at + from) {
                let Some(close) = line[open..].find("](").map(|at| at + open) else {
                    break;
                };
                let Some(paren) = line[close..].find(')').map(|at| at + close) else {
                    break;
                };
                line = format!("{}{}{}", &line[..open], &line[open + 1..close], &line[paren + 1..]);
                from = open;
            }
            line = line.trim_start_matches(' ').to_string();
        }
        if line.is_empty() && last_empty {
            continue;
        }
        last_empty = line.is_empty();
        out.push_str(&line);
        out.push('\n');
    }
    out.truncate(out.trim_end_matches('\n').len());
    if out.encode_utf16().count() > NOTES_LIMIT {
        // Cut where the C++ did, but never between the halves of a surrogate pair.
        let (mut units, mut end) = (0, out.len());
        for (at, c) in out.char_indices() {
            units += c.len_utf16();
            if units > NOTES_LIMIT {
                end = at;
                break;
            }
        }
        out.truncate(end);
        out.push('…');
    }
    out
}

// ---- the release ---------------------------------------------------------------------------

/// Reads a GitHub "release" JSON object. `None` when it is not one.
pub fn parse_release(json: &str) -> Option<Release> {
    let root = JsonReader::read(json.as_bytes())?;
    if !matches!(root, Json::Object(_)) {
        return None;
    }
    let tag = root.text("tag_name");
    let version = tag.strip_prefix(['v', 'V']).unwrap_or(tag);
    // The version becomes part of the installer's file name: nothing in it
    // may lead out of the update folder.
    if version.is_empty() || !version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-+_".contains(&byte)) {
        return None;
    }
    let mut release = Release {
        version: version.to_string(),
        notes: plain_notes(root.text("body")),
        page: root.text("html_url").to_string(),
        ..Release::default()
    };
    if let Some(Json::Array(assets)) = root.get("assets") {
        for asset in assets {
            let (name, link) = (asset.text("name"), asset.text("browser_download_url"));
            if !name.starts_with("Dokey-") || !name.ends_with("-Windows-Setup.exe") || !link.starts_with("https://") {
                continue;
            }
            release.installer = link.to_string();
            release.size = match asset.get("size") {
                Some(Json::Number(size)) if *size > 0.0 => *size as u64,
                _ => 0,
            };
            // When several assets are installers the last one wins. A digest
            // found earlier is kept on purpose when this one has none: the
            // download then fails its check instead of going unchecked.
            let digest = asset.text("digest");
            if let Some(digits) = digest.strip_prefix("sha256:").filter(|digits| digits.len() == 64) {
                release.sha256 = digits.to_ascii_lowercase();
            }
        }
    }
    Some(release)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The shape of https://api.github.com/repos/dhtoan/Dokey/releases/latest.
    const RELEASE: &str = r###"{
  "tag_name": "v0.5.2",
  "html_url": "https://github.com/dhtoan/Dokey/releases/tag/v0.5.2",
  "prerelease": false,
  "body": "## Dokey 0.5.2\r\n\r\n### Tự cập nhật\r\n- **Bấm Cập nhật** là xong: `tesst` → test\r\n- [README](https://github.com/dhtoan/Dokey) 🚀\r\n```bash\r\ngh release download\r\n```\r\n",
  "assets": [
    {"name": "Dokey-0.5.2.dmg", "size": 5285508, "digest": "sha256:c0eb73c74ed60000000000000000000000000000000000000000000000000000",
     "browser_download_url": "https://github.com/dhtoan/Dokey/releases/download/v0.5.2/Dokey-0.5.2.dmg"},
    {"name": "Dokey-0.5.2-Windows-Setup.exe", "size": 2485542, "uploader": {"login": "github-actions[bot]", "id": 41898282},
     "digest": "sha256:8E2D0487726E2000000000000000000000000000000000000000000000000ABC",
     "browser_download_url": "https://github.com/dhtoan/Dokey/releases/download/v0.5.2/Dokey-0.5.2-Windows-Setup.exe"},
    {"name": "SHA256SUMS.txt", "size": 667, "digest": null, "browser_download_url": "https://example.com/x"}
  ]
}"###;

    const DIGEST: &str = "8e2d0487726e2000000000000000000000000000000000000000000000000abc";

    /// A release with one asset, built from its name, link and extra members.
    fn with_asset(name: &str, link: &str, extra: &str) -> String {
        format!(r#"{{"tag_name":"v0.6.0","assets":[{{"name":"{name}","browser_download_url":"{link}"{extra}}}]}}"#)
    }

    const SETUP: &str = "Dokey-0.6.0-Windows-Setup.exe";
    const LINK: &str = "https://github.com/dhtoan/Dokey/releases/download/v0.6.0/Dokey-0.6.0-Windows-Setup.exe";

    // ---- the cases carried over from the C++ updater tests ----

    #[test]
    fn newer_versions() {
        assert!(is_newer_version("v0.5.2", "0.5.1"));
        assert!(is_newer_version("0.10.0", "0.9.9"));
        assert!(is_newer_version("1.0.0", "0.99.99"));
        assert!(!is_newer_version("v0.5.1", "0.5.1"));
        assert!(!is_newer_version("0.5.0", "0.5.1"));
        assert!(!is_newer_version("0.5.0", "0.5.0-beta"));
        assert!(!is_newer_version("garbage", "0.5.1"));
    }

    #[test]
    fn parses_a_release() {
        let release = parse_release(RELEASE).expect("parse release");
        assert_eq!(release.version, "0.5.2");
        assert_eq!(release.page, "https://github.com/dhtoan/Dokey/releases/tag/v0.5.2");
        assert_eq!(
            release.installer,
            "https://github.com/dhtoan/Dokey/releases/download/v0.5.2/Dokey-0.5.2-Windows-Setup.exe"
        );
        assert_eq!(release.size, 2_485_542);
        assert_eq!(release.sha256, DIGEST, "sha256 lower-cased");
        assert!(release.notes.contains("Tự cập nhật"), "notes keep Vietnamese");
        assert!(release.notes.contains("• Bấm Cập nhật là xong: tesst → test"), "notes: bullet, no ** or `");
        assert!(release.notes.contains("README \u{1F680}"), "notes: link text and surrogate pair");
        assert!(!release.notes.contains("##") && !release.notes.contains("]("), "notes: no markdown");
        assert_eq!(
            release.notes,
            "Dokey 0.5.2\n\nTự cập nhật\n• Bấm Cập nhật là xong: tesst → test\n• README 🚀\ngh release download"
        );
    }

    #[test]
    fn replies_that_are_not_a_release() {
        assert_eq!(parse_release(r#"{"message": "Not Found"}"#), None, "an error reply is not a release");
        assert_eq!(parse_release(r#"{"tag_name": "v1""#), None, "truncated JSON");
        assert_eq!(parse_release(""), None, "empty reply");
    }

    #[test]
    fn a_release_without_a_windows_installer() {
        let json =
            r#"{"tag_name":"v0.6.0","assets":[{"name":"Dokey-0.6.0.dmg","browser_download_url":"https://x/y.dmg"}]}"#;
        let release = parse_release(json).expect("a release");
        assert_eq!(release.version, "0.6.0");
        assert_eq!(release.installer, "");
    }

    #[test]
    fn only_https_downloads() {
        let json = r#"{"tag_name":"v0.6.0","assets":[{"name":"Dokey-0.6.0-Windows-Setup.exe","browser_download_url":"http://x/y.exe"}]}"#;
        let release = parse_release(json).expect("a release");
        assert_eq!(release.installer, "");
    }

    // ---- versions ----

    #[test]
    fn version_parts_of_odd_strings() {
        assert_eq!(version_parts("v0.5.2-beta"), [0, 5, 2]);
        assert_eq!(version_parts("V1.2.3"), [1, 2, 3]);
        assert_eq!(version_parts("1"), [1, 0, 0]);
        assert_eq!(version_parts("1.2"), [1, 2, 0]);
        assert_eq!(version_parts("1.2.3.4"), [1, 2, 3]);
        assert_eq!(version_parts("1.2.3.4.5.6"), [1, 2, 3]);
        assert_eq!(version_parts(""), [0, 0, 0]);
        assert_eq!(version_parts("v"), [0, 0, 0]);
        assert_eq!(version_parts("vv1.2.3"), [0, 0, 0], "only one v");
        assert_eq!(version_parts("1..2"), [1, 0, 0]);
        assert_eq!(version_parts("1.x.3"), [1, 0, 0]);
        assert_eq!(version_parts("1.2x.3"), [1, 2, 0]);
        assert_eq!(version_parts("1.2.3rc1"), [1, 2, 3]);
        assert_eq!(version_parts(" 1.2.3"), [0, 0, 0]);
        assert_eq!(version_parts("-1.2.3"), [0, 0, 0]);
        assert_eq!(version_parts("+1.2.3"), [0, 0, 0]);
        assert_eq!(version_parts("１.２.３"), [0, 0, 0], "only ASCII digits");
        assert_eq!(version_parts("007.08.0009"), [7, 8, 9]);
        assert_eq!(version_parts("1.2."), [1, 2, 0]);
    }

    #[test]
    fn very_large_version_numbers_do_not_overflow() {
        assert_eq!(version_parts("4294967295.0.1"), [u32::MAX, 0, 1]);
        assert_eq!(version_parts("4294967296.0.1"), [u32::MAX, 0, 1]);
        assert_eq!(version_parts("99999999999999999999999999999999999999.5.6"), [u32::MAX, 5, 6]);
        let endless = "9".repeat(100_000);
        assert_eq!(version_parts(&endless), [u32::MAX, 0, 0]);
        assert!(is_newer_version(&endless, "0.6.0"));
        assert!(!is_newer_version("0.6.0", &endless));
        assert!(!is_newer_version(&endless, &endless));
    }

    #[test]
    fn version_comparisons() {
        assert!(is_newer_version("V1.0.0", "v0.9.0"));
        assert!(is_newer_version("0.6", "0.5.9"), "a missing part is 0");
        assert!(is_newer_version("1", "0.99"));
        assert!(!is_newer_version("0.6", "0.6.0"));
        assert!(!is_newer_version("0.6.0", "0.6"));
        assert!(!is_newer_version("0.6.0.1", "0.6.0"), "the fourth part does not count");
        assert!(!is_newer_version("0.6.0-rc2", "0.6.0-rc1"), "the suffix does not count");
        assert!(is_newer_version("0.6.1-beta", "0.6.0"));
        assert!(!is_newer_version("", "0.0.0"));
        assert!(!is_newer_version("", ""));
        assert!(is_newer_version("0.0.1", ""));
        assert!(!is_newer_version("x.9.9", "0.0.1"), "a part that is not a number ends the version");
        assert!(is_newer_version("2.x", "1.9.9"));
        assert!(!is_newer_version("0.5.2", "0.5.10"), "parts compare as numbers");
        assert!(is_newer_version("0.5.10", "0.5.9"));
    }

    #[test]
    fn installer_file_versions() {
        let (most, least) = ((5 << 16) | 2, (7 << 16) | 99); // 5.2.7.99
        assert!(file_version_matches(most, least, "5.2.7"));
        assert!(file_version_matches(most, least, "v5.2.7-beta"));
        assert!(!file_version_matches(most, least, "5.2.8"));
        assert!(!file_version_matches(most, least, "5.3.7"));
        assert!(!file_version_matches(most, least, "6.2.7"));
        assert!(!file_version_matches(most, least, "5.2"));
        assert!(!file_version_matches(most, least, ""));
        assert!(file_version_matches(0, 0, "garbage"), "as in the C++: both are 0.0.0");
        assert!(file_version_matches(u32::MAX, u32::MAX, "65535.65535.65535"));
        assert!(!file_version_matches(u32::MAX, u32::MAX, "65536.65535.65535"));
        assert!(!file_version_matches(0, 0, "4294967296.0.0"), "no wrap-around to 0");
    }

    // ---- small helpers ----

    #[test]
    fn hex_digits() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00, 0x0f, 0xa0, 0xff]), "000fa0ff");
        assert_eq!(hex(&[0xAB; 32]).len(), 64);
    }

    #[test]
    fn installer_command_line() {
        assert_eq!(installer_arguments(true), "/SILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL /relaunch=1 /ALLUSERS");
        assert_eq!(
            installer_arguments(false),
            "/SILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL /relaunch=1 /CURRENTUSER"
        );
    }

    // ---- JSON ----

    fn read(json: &str) -> Option<Json> {
        JsonReader::read(json.as_bytes())
    }

    fn text(json: &str) -> Option<String> {
        match read(json) {
            Some(Json::Text(text)) => Some(text),
            _ => None,
        }
    }

    #[test]
    fn json_values() {
        assert_eq!(read("null"), Some(Json::Null));
        assert_eq!(read(" true "), Some(Json::Bool));
        assert_eq!(read("\r\n\tfalse\n"), Some(Json::Bool));
        assert_eq!(read("12"), Some(Json::Number(12.0)));
        assert_eq!(read("-1.5e3"), Some(Json::Number(-1500.0)));
        assert_eq!(read("[]"), Some(Json::Array(vec![])));
        assert_eq!(read("[ ]"), Some(Json::Array(vec![])));
        assert_eq!(read("{}"), Some(Json::Object(vec![])));
        assert_eq!(read("{ }"), Some(Json::Object(vec![])));
        assert_eq!(
            read(r#"[1, "a", [null], {"b": true}]"#),
            Some(Json::Array(vec![
                Json::Number(1.0),
                Json::Text("a".into()),
                Json::Array(vec![Json::Null]),
                Json::Object(vec![("b".into(), Json::Bool)]),
            ]))
        );
        let object = read(r#"{"a": 1, "a": 2, "b": "x"}"#).expect("an object");
        assert_eq!(object.get("a"), Some(&Json::Number(1.0)), "the first of two equal keys");
        assert_eq!(object.text("b"), "x");
        assert_eq!(object.text("a"), "", "not a string");
        assert_eq!(object.text("c"), "");
        assert_eq!(Json::Array(vec![]).get("a"), None);
    }

    #[test]
    fn json_that_is_malformed_or_truncated() {
        for bad in [
            "",
            " ",
            "{",
            "}",
            "[",
            "]",
            "{]",
            "[}",
            "[1,]",
            "[,1]",
            "[1 2]",
            "{\"a\"}",
            "{\"a\":}",
            "{\"a\":1,}",
            "{\"a\" 1}",
            "{a:1}",
            "{1:1}",
            "{\"a\":1 \"b\":2}",
            "\"abc",
            "\"abc\\",
            "\"\\x\"",
            "\"\\u12\"",
            "\"\\u12G4\"",
            "\"\\ud83d\\u12\"",
            "tru",
            "True",
            "nul",
            "falsy",
            "nulll",
            "1 2",
            "{} {}",
            "[] x",
            "'a'",
            "\u{FEFF}{}",
            "{\"tag_name\": \"v1\"",
            "{\"tag_name\": \"v1\",",
            "{\"tag_name\": \"v1",
            "{\"tag_name\": ",
            "{\"tag_name\"",
            "{\"tag_na",
        ] {
            assert_eq!(read(bad), None, "{bad:?}");
            assert_eq!(parse_release(bad), None, "{bad:?}");
        }
        // Every proper prefix of a release is refused.
        for end in 0..RELEASE.len() {
            if RELEASE.is_char_boundary(end) {
                assert_eq!(parse_release(&RELEASE[..end]), None, "prefix of {end} bytes");
            }
        }
        assert!(parse_release(&format!(" \r\n\t{RELEASE}\n ")).is_some(), "space around it is fine");
    }

    #[test]
    fn json_nesting_has_a_limit() {
        let nested = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        assert!(read(&nested(33)).is_some());
        assert_eq!(read(&nested(34)), None);
        assert_eq!(read(&"[".repeat(1_000_000)), None, "no stack overflow");
        assert_eq!(read(&"{\"a\":".repeat(1_000_000)), None);
        let deep = format!(r#"{{"tag_name":"v1","x":{}}}"#, nested(40));
        assert_eq!(parse_release(&deep), None);
    }

    #[test]
    fn json_string_escapes() {
        assert_eq!(text(r#""a\"b\\c\/d""#).as_deref(), Some("a\"b\\c/d"));
        assert_eq!(text(r#""\b\f\n\r\t""#).as_deref(), Some("\u{8}\u{c}\n\r\t"));
        assert_eq!(text(r#""\u0041\u00e9\u1EA1\uD55C""#).as_deref(), Some("Aéạ한"));
        assert_eq!(text(r#""\u00E9""#).as_deref(), Some("é"), "upper-case hex digits");
        assert_eq!(text(r#""\u0000""#).as_deref(), Some("\0"));
        assert_eq!(text("\"Tiếng Việt 한국어 🚀\"").as_deref(), Some("Tiếng Việt 한국어 🚀"), "raw UTF-8");
        assert_eq!(text("\"a\nb\"").as_deref(), Some("a\nb"), "a raw line break is let through");
        assert_eq!(text(r#""""#).as_deref(), Some(""));
    }

    #[test]
    fn json_surrogate_pairs() {
        assert_eq!(text(r#""\ud83d\ude80""#).as_deref(), Some("🚀"));
        assert_eq!(text(r#""\uD83D\uDE80!""#).as_deref(), Some("🚀!"));
        assert_eq!(text(r#""x\ud83d\ude80\ud83d\ude80y""#).as_deref(), Some("x🚀🚀y"));
        // Halves without their partner become U+FFFD; nothing else is lost.
        assert_eq!(text(r#""\ud83d""#).as_deref(), Some("\u{FFFD}"));
        assert_eq!(text(r#""\ude80""#).as_deref(), Some("\u{FFFD}"));
        assert_eq!(text(r#""\ud83dA""#).as_deref(), Some("\u{FFFD}A"));
        assert_eq!(text(r#""\ud83d\u0041""#).as_deref(), Some("\u{FFFD}A"));
        assert_eq!(text(r#""\ud83d\ud83d\ude80""#).as_deref(), Some("\u{FFFD}🚀"));
        assert_eq!(text(r#""\ude80\ud83d""#).as_deref(), Some("\u{FFFD}\u{FFFD}"));
        assert_eq!(text(r#""\ud83d\n""#).as_deref(), Some("\u{FFFD}\n"));
        assert_eq!(text(r#""\ud83d\u""#), None);
        assert_eq!(text(r#""\ud83d\ude8""#), None);
    }

    #[test]
    fn json_numbers_like_strtod() {
        assert_eq!(leading_number(b"0"), 0.0);
        assert_eq!(leading_number(b"2485542"), 2_485_542.0);
        assert_eq!(leading_number(b"-12.5"), -12.5);
        assert_eq!(leading_number(b"+3"), 3.0);
        assert_eq!(leading_number(b"1e3"), 1000.0);
        assert_eq!(leading_number(b"1E+3"), 1000.0);
        assert_eq!(leading_number(b"25e-1"), 2.5);
        assert_eq!(leading_number(b".5"), 0.5);
        assert_eq!(leading_number(b"5."), 5.0);
        assert_eq!(leading_number(b"1.2.3"), 1.2, "the longest prefix that is a number");
        assert_eq!(leading_number(b"1e"), 1.0);
        assert_eq!(leading_number(b"1e+"), 1.0);
        assert_eq!(leading_number(b"12-3"), 12.0);
        assert_eq!(leading_number(b"1ee5"), 1.0);
        for none in [&b""[..], b"+", b"-", b".", b"e", b"e5", b"+-1", b"--1", b"+.e1", b".e", b"-."] {
            assert_eq!(leading_number(none), 0.0, "{:?}", std::str::from_utf8(none));
        }
        assert_eq!(leading_number(b"1e999"), f64::INFINITY);
        assert_eq!(leading_number(b"-1e999"), f64::NEG_INFINITY);
        assert_eq!(leading_number(b"1e-999"), 0.0);
        let long = "9".repeat(5000);
        assert_eq!(leading_number(long.as_bytes()), f64::INFINITY);
        assert_eq!(read("--"), Some(Json::Number(0.0)), "as lenient as the C++ reader");
        assert_eq!(read("-x"), None);
    }

    // ---- the wanted keys ----

    #[test]
    fn keys_after_nested_objects_and_arrays() {
        let json = format!(
            r#"{{
              "author": {{"login": "x", "tag_name": "v9.9.9", "assets": [{{"name": "{SETUP}", "browser_download_url": "https://evil/a.exe"}}]}},
              "reactions": [[1, 2, [3, {{"tag_name": "v8.8.8"}}]], {{"body": "wrong"}}, "tag_name", null, true, false, -1.5e3],
              "empty": {{}}, "none": [], "draft": false, "id": 123456789012,
              "assets": [
                [{{"name": "{SETUP}", "browser_download_url": "https://evil/b.exe"}}],
                {{"nested": {{"name": "{SETUP}", "browser_download_url": "https://evil/c.exe"}}}},
                {{"uploader": {{"name": "u", "browser_download_url": "https://evil/d.exe", "size": 1}}, "labels": [1, [2]],
                  "name": "{SETUP}", "size": 77, "digest": "sha256:{DIGEST}", "browser_download_url": "{LINK}"}}
              ],
              "body": "notes",
              "html_url": "https://github.com/dhtoan/Dokey/releases/tag/v0.6.0",
              "tag_name": "v0.6.0"
            }}"#
        );
        let release = parse_release(&json).expect("a release");
        assert_eq!(
            release,
            Release {
                version: "0.6.0".into(),
                notes: "notes".into(),
                page: "https://github.com/dhtoan/Dokey/releases/tag/v0.6.0".into(),
                installer: LINK.into(),
                size: 77,
                sha256: DIGEST.into(),
            }
        );
    }

    #[test]
    fn tags() {
        let version = |tag: &str| parse_release(&format!(r#"{{"tag_name":{tag}}}"#)).map(|release| release.version);
        assert_eq!(version(r#""v0.6.0""#).as_deref(), Some("0.6.0"));
        assert_eq!(version(r#""V0.6.0""#).as_deref(), Some("0.6.0"));
        assert_eq!(version(r#""0.6.0""#).as_deref(), Some("0.6.0"));
        assert_eq!(version(r#""v0.6.0-beta.1+build_7""#).as_deref(), Some("0.6.0-beta.1+build_7"));
        assert_eq!(version(r#""vv1""#).as_deref(), Some("v1"), "only one v goes");
        assert_eq!(version(r#""nightly""#).as_deref(), Some("nightly"));
        assert_eq!(version(r#""\u0076\u0031""#).as_deref(), Some("1"));
        for none in [r#""""#, r#""v""#, r#""V""#, "null", "1", "true", r#"["v1"]"#, r#"{"tag_name":"v1"}"#] {
            assert_eq!(version(none), None, "{none}");
        }
        // The version is put in a file name.
        for unsafe_tag in [
            r#""v1/../../x""#,
            r#""v1\\..\\x""#,
            r#""C:1""#,
            r#""v1 2""#,
            r#""v1\u0000""#,
            r#""v1\n""#,
            r#""v1*""#,
            r#""v1é""#,
            r#""v1\"""#,
            r#""v1%TEMP%""#,
        ] {
            assert_eq!(version(unsafe_tag), None, "{unsafe_tag}");
        }
        assert_eq!(parse_release(r#"["tag_name", "v1"]"#), None, "not an object");
        assert_eq!(parse_release(r#""tag_name""#), None);
        assert_eq!(parse_release(r#"{"TAG_NAME":"v1"}"#), None, "keys are case-sensitive");
        assert_eq!(parse_release(r#"{"tag_name":"v1","tag_name":""}"#).map(|r| r.version).as_deref(), Some("1"));
    }

    #[test]
    fn missing_or_odd_members() {
        let release = parse_release(r#"{"tag_name":"v1.2.3"}"#).expect("a release");
        assert_eq!(release, Release { version: "1.2.3".into(), ..Release::default() });
        for assets in ["null", "{}", "[]", "\"x\"", "7", "[null]", "[[]]", "[1, \"a\", true, {}]", "{\"name\": 1}"] {
            let json = format!(r#"{{"tag_name":"v1.2.3","html_url":7,"body":["x"],"assets":{assets}}}"#);
            let release = parse_release(&json).expect("a release");
            assert_eq!(release, Release { version: "1.2.3".into(), ..Release::default() }, "{assets}");
        }
    }

    #[test]
    fn wrong_asset_names_and_links() {
        let installer =
            |name: &str, link: &str| parse_release(&with_asset(name, link, "")).expect("a release").installer;
        assert_eq!(installer(SETUP, LINK), LINK);
        assert_eq!(installer("Dokey-Windows-Setup.exe", LINK), LINK, "as in the C++: the two ends may share the dash");
        for name in [
            "",
            "Dokey-0.6.0.dmg",
            "dokey-0.6.0-Windows-Setup.exe",
            "Dokey-0.6.0-windows-setup.exe",
            "Dokey-0.6.0-Windows-Setup.EXE",
            "Dokey-0.6.0-Windows-Setup.exe.sig",
            "Dokey-0.6.0-Windows-Setup.exe ",
            " Dokey-0.6.0-Windows-Setup.exe",
            "XDokey-0.6.0-Windows-Setup.exe",
            "Dokey_0.6.0-Windows-Setup.exe",
            "Dokey-0.6.0-Windows-Setup.msi",
            "Dokey-0.6.0-macOS-Setup.exe",
            "Dokey-",
            "-Windows-Setup.exe",
            "SHA256SUMS.txt",
        ] {
            assert_eq!(installer(name, LINK), "", "{name:?}");
        }
        for link in [
            "",
            "http://github.com/x.exe",
            "HTTPS://github.com/x.exe",
            "Https://github.com/x.exe",
            " https://github.com/x.exe",
            "https:/github.com/x.exe",
            "https:\\\\\\\\github.com\\\\x.exe",
            "ftp://github.com/x.exe",
            "file:///C:/x.exe",
            "//github.com/x.exe",
            "javascript:https://",
        ] {
            assert_eq!(installer(SETUP, link), "", "{link:?}");
        }
        // The name or the link is not a string, or is missing.
        for asset in [
            format!(r#"{{"name":"{SETUP}"}}"#),
            format!(r#"{{"browser_download_url":"{LINK}"}}"#),
            format!(r#"{{"name":["{SETUP}"],"browser_download_url":"{LINK}"}}"#),
            format!(r#"{{"name":"{SETUP}","browser_download_url":null}}"#),
            format!(r#"{{"name":"{SETUP}","url":"{LINK}"}}"#),
            format!(r#"["{SETUP}","{LINK}"]"#),
        ] {
            let release = parse_release(&format!(r#"{{"tag_name":"v0.6.0","assets":[{asset}]}}"#)).expect("a release");
            assert_eq!(release.installer, "", "{asset}");
        }
    }

    #[test]
    fn asset_sizes() {
        let size = |size: &str| parse_release(&with_asset(SETUP, LINK, &format!(r#","size":{size}"#))).map(|r| r.size);
        assert_eq!(size("2485542"), Some(2_485_542));
        assert_eq!(size("1e3"), Some(1000));
        assert_eq!(size("1.9"), Some(1), "cut, not rounded");
        assert_eq!(size("0.5"), Some(0));
        assert_eq!(size("0"), Some(0));
        assert_eq!(size("-5"), Some(0));
        assert_eq!(size("\"2485542\""), Some(0), "a string is not a size");
        assert_eq!(size("null"), Some(0));
        assert_eq!(size("[1]"), Some(0));
        assert_eq!(size("9007199254740993"), Some(9_007_199_254_740_992), "a double");
        assert_eq!(size("18446744073709551616"), Some(u64::MAX), "too large: the largest size, never wrapped");
        assert_eq!(size("1e999"), Some(u64::MAX));
        assert_eq!(size("-1e999"), Some(0));
        assert_eq!(parse_release(&with_asset(SETUP, LINK, "")).map(|r| r.size), Some(0), "no size");
    }

    #[test]
    fn asset_digests() {
        let sha256 = |digest: &str| {
            parse_release(&with_asset(SETUP, LINK, &format!(r#","digest":{digest}"#))).expect("a release").sha256
        };
        assert_eq!(sha256(&format!("\"sha256:{DIGEST}\"")), DIGEST);
        assert_eq!(sha256(&format!("\"sha256:{}\"", DIGEST.to_uppercase())), DIGEST);
        assert_eq!(sha256("null"), "");
        assert_eq!(sha256("\"\""), "");
        assert_eq!(sha256("7"), "");
        assert_eq!(sha256(&format!("\"{DIGEST}\"")), "", "no algorithm");
        assert_eq!(sha256(&format!("\"SHA256:{DIGEST}\"")), "");
        assert_eq!(sha256(&format!("\"sha512:{DIGEST}\"")), "");
        assert_eq!(sha256(&format!("\"sha256:{}\"", &DIGEST[1..])), "", "too short");
        assert_eq!(sha256(&format!("\"sha256:{DIGEST}0\"")), "", "too long");
        assert_eq!(sha256(&format!("\"sha256: {}\"", &DIGEST[1..])).len(), 64, "as in the C++: only the length counts");
        assert_eq!(
            sha256(&format!("\"sha256:{}\"", "é".repeat(32))),
            "é".repeat(32),
            "64 bytes that no file hashes to"
        );
        assert_eq!(parse_release(&with_asset(SETUP, LINK, "")).expect("a release").sha256, "", "no digest");
    }

    #[test]
    fn several_installers() {
        let asset = |name: &str, link: &str, extra: &str| {
            format!(r#"{{"name":"{name}","browser_download_url":"{link}"{extra}}}"#)
        };
        let parse = |assets: &[String]| {
            parse_release(&format!(r#"{{"tag_name":"v0.6.0","assets":[{}]}}"#, assets.join(","))).expect("a release")
        };
        let first = asset(SETUP, "https://a/1.exe", &format!(r#","size":1,"digest":"sha256:{DIGEST}""#));
        let other = "f".repeat(64);
        let second =
            asset("Dokey-x-Windows-Setup.exe", "https://a/2.exe", &format!(r#","size":2,"digest":"sha256:{other}""#));
        let bare = asset("Dokey-y-Windows-Setup.exe", "https://a/3.exe", "");
        let insecure = asset("Dokey-z-Windows-Setup.exe", "http://a/4.exe", r#","size":4"#);

        let release = parse(&[first.clone(), second.clone()]);
        assert_eq!(
            (release.installer.as_str(), release.size, release.sha256.as_str()),
            ("https://a/2.exe", 2, other.as_str())
        );
        let release = parse(&[second.clone(), insecure, first.clone()]);
        assert_eq!((release.installer.as_str(), release.size, release.sha256.as_str()), ("https://a/1.exe", 1, DIGEST));
        // The last one has no digest: the earlier digest stays, so that the download fails its check.
        let release = parse(&[first, bare]);
        assert_eq!((release.installer.as_str(), release.size, release.sha256.as_str()), ("https://a/3.exe", 0, DIGEST));
    }

    // ---- release notes ----

    #[test]
    fn notes_as_plain_text() {
        assert_eq!(plain_notes(""), "");
        assert_eq!(plain_notes("\n\n\r\n  \n"), "");
        assert_eq!(plain_notes("one"), "one");
        assert_eq!(plain_notes("  one  \r\n\r\n\r\n\r\ntwo\r\n"), "one\n\ntwo", "one empty line at most");
        assert_eq!(plain_notes("# Title\n## Sub\n###### Deep\n#hash"), "Title\nSub\nDeep\nhash");
        assert_eq!(plain_notes("> quote\n>> more\n>#> mixed"), "quote\nmore\nmixed");
        assert_eq!(plain_notes("- a\n* b\n-c\n*d\n  - e"), "• a\n• b\n-c\n*d\n• e");
        assert_eq!(
            plain_notes("> - quoted"),
            "- quoted",
            "as in the C++: the bullet is looked for before the space goes"
        );
        assert_eq!(plain_notes("**bold** and `code` and *italic*"), "bold and code and *italic*");
        assert_eq!(plain_notes("***x***"), "*x*");
        assert_eq!(plain_notes("a****b*`*c"), "ab**c", "` goes after **");
        assert_eq!(plain_notes("see [the page](https://x/y) and [other](z)."), "see the page and other.");
        assert_eq!(plain_notes("[[a]](x)(y)"), "a");
        assert_eq!(plain_notes("[a] (b) [c"), "[a] (b) [c", "not a link");
        assert_eq!(plain_notes("[a](b"), "[a](b");
        assert_eq!(plain_notes("a](b) [c](d)"), "a](b) c");
        assert_eq!(plain_notes("<img src=x>\n![shot](a.png)\ntext\n  <br>"), "text");
        assert_eq!(
            plain_notes("```\n# not a title\n- [x](y) **z**\n```\n# title"),
            "# not a title\n- [x](y) **z**\ntitle"
        );
        assert_eq!(plain_notes("```rust\n<T>\n  indented\n```"), "indented", "as in the C++: tags go even inside code");
        assert_eq!(plain_notes("a\n```\nb"), "a\nb", "code that never ends");
        assert_eq!(plain_notes("Tiếng Việt\r\n한국어 🚀"), "Tiếng Việt\n한국어 🚀");
        assert_eq!(plain_notes("a\tb\u{a0}"), "a\tb\u{a0}", "only spaces are trimmed");
    }

    /// The C++ loop: take the first mark out until there is none.
    fn strip_marks_one_by_one(line: &str) -> String {
        let mut line = line.to_string();
        for mark in ["**", "`"] {
            while let Some(at) = line.find(mark) {
                line.replace_range(at..at + mark.len(), "");
            }
        }
        line
    }

    /// The C++ loop: always look for the first '[' of the whole line again.
    fn strip_links_from_the_start(line: &str) -> String {
        let mut line = line.to_string();
        while let Some(open) = line.find('[') {
            let Some(close) = line[open..].find("](").map(|at| at + open) else {
                break;
            };
            let Some(paren) = line[close..].find(')').map(|at| at + close) else {
                break;
            };
            line = format!("{}{}{}", &line[..open], &line[open + 1..close], &line[paren + 1..]);
        }
        line
    }

    #[test]
    fn notes_match_the_loops_of_the_cpp() {
        let mut random = Random(0x2545_F491_4F6C_DD1D);
        for _ in 0..20_000 {
            let line: String = (0..random.below(24)).map(|_| random.pick(&['*', '*', '`', 'a', ' '])).collect();
            assert_eq!(strip_marks(&line), strip_marks_one_by_one(&line), "{line:?}");
        }
        for _ in 0..20_000 {
            let line: String = (0..random.below(24)).map(|_| random.pick(&['[', ']', '(', ')', 'a', 'é'])).collect();
            // Starting with a letter: no bullet, heading, tag or space is touched.
            assert_eq!(plain_notes(&format!("x{line}")), format!("x{}", strip_links_from_the_start(&line)), "{line:?}");
        }
    }

    #[test]
    fn long_notes_are_cut() {
        let units = |text: &str| text.encode_utf16().count();
        assert_eq!(plain_notes(&"a".repeat(1500)), "a".repeat(1500));
        assert_eq!(plain_notes(&"a".repeat(1501)), format!("{}…", "a".repeat(1500)));
        assert_eq!(plain_notes(&"ệ".repeat(1500)), "ệ".repeat(1500), "counted in UTF-16 units, not bytes");
        assert_eq!(plain_notes(&"ệ".repeat(1501)), format!("{}…", "ệ".repeat(1500)));
        // A rocket is two units: 750 fill the limit exactly.
        assert_eq!(plain_notes(&"🚀".repeat(750)), "🚀".repeat(750));
        assert_eq!(plain_notes(&"🚀".repeat(751)), format!("{}…", "🚀".repeat(750)));
        // The cut would fall inside a rocket: the whole rocket goes.
        assert_eq!(plain_notes(&format!("a{}", "🚀".repeat(750))), format!("a{}…", "🚀".repeat(749)));
        let many_lines = "line\n".repeat(5000);
        let notes = plain_notes(&many_lines);
        assert_eq!(units(&notes), 1501);
        assert!(notes.starts_with("line\nline\n") && notes.ends_with('…'));
        let release = parse_release(&format!(r#"{{"tag_name":"v1","body":"{}"}}"#, "0123456789".repeat(1000)))
            .expect("a release");
        assert_eq!(units(&release.notes), 1501);
    }

    // ---- nothing makes the reader panic ----

    /// A small deterministic generator (xorshift64).
    struct Random(u64);

    impl Random {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }

        fn below(&mut self, limit: usize) -> usize {
            (self.next() % limit.max(1) as u64) as usize
        }

        fn pick<T: Copy>(&mut self, items: &[T]) -> T {
            items[self.below(items.len())]
        }

        fn bytes(&mut self, length: usize) -> Vec<u8> {
            (0..length).map(|_| self.next() as u8).collect()
        }
    }

    /// Reads whatever the bytes are and checks what must hold for every release.
    fn feed(bytes: &[u8]) -> Option<Release> {
        let _ = JsonReader::read(bytes); // raw bytes, as they come from the network
        let release = parse_release(&String::from_utf8_lossy(bytes))?;
        assert!(!release.version.is_empty());
        assert!(release.version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b".-+_".contains(&byte)));
        assert!(release.installer.is_empty() || release.installer.starts_with("https://"));
        assert!(release.sha256.is_empty() || release.sha256.len() == 64);
        assert!(!release.sha256.bytes().any(|byte| byte.is_ascii_uppercase()));
        assert!(release.notes.encode_utf16().count() <= NOTES_LIMIT + 1);
        let _ = is_newer_version(&release.version, "0.6.0");
        let _ = file_version_matches(0x0006_0000, 0, &release.version);
        Some(release)
    }

    #[test]
    fn random_bytes_never_panic() {
        let mut random = Random(0x9E37_79B9_7F4A_7C15);
        for _ in 0..4000 {
            let length = random.below(200);
            feed(&random.bytes(length));
        }
        // Bytes that look like JSON get further into the reader.
        let pieces: &[&[u8]] = &[
            b"{",
            b"}",
            b"[",
            b"]",
            b":",
            b",",
            b"\"",
            b"\\",
            b"\\u",
            b"\\ud83d",
            b"\\ude80",
            b"\\n",
            b"\\\"",
            b" ",
            b"\n",
            b"true",
            b"false",
            b"null",
            b"0",
            b"12",
            b"-",
            b"+",
            b".",
            b"e",
            b"E",
            b"a",
            b"tag_name",
            b"assets",
            b"name",
            b"body",
            b"size",
            b"digest",
            b"sha256:",
            b"browser_download_url",
            b"https://",
            b"Dokey-",
            b"-Windows-Setup.exe",
            b"v",
            b"\"tag_name\":\"v1\"",
            b"\xff",
            b"\xed\xa0\x80",
            b"\xf0\x9f",
            b"\0",
            b"**",
            b"`",
            b"](",
            b")",
            b"#",
            b"```",
        ];
        for _ in 0..4000 {
            let mut bytes = Vec::new();
            for _ in 0..random.below(40) {
                bytes.extend_from_slice(random.pick(pieces));
            }
            feed(&bytes);
            let _ = version_parts(&String::from_utf8_lossy(&bytes));
            let _ = plain_notes(&String::from_utf8_lossy(&bytes));
            let _ = leading_number(&bytes);
        }
    }

    #[test]
    fn mutated_releases_never_panic() {
        let mut random = Random(0xD1B5_4A32_D192_ED03);
        let original = RELEASE.as_bytes();
        let (mut parsed, mut refused) = (0, 0);
        for _ in 0..6000 {
            let mut bytes = original.to_vec();
            for _ in 0..1 + random.below(4) {
                let at = random.below(bytes.len() + 1);
                match random.below(7) {
                    0 if at < bytes.len() => bytes[at] = random.next() as u8,
                    1 if at < bytes.len() => bytes[at] ^= 1 << random.below(8),
                    2 => {
                        let length = random.below(8);
                        bytes.splice(at..at, random.bytes(length));
                    }
                    3 => {
                        let end = (at + random.below(40)).min(bytes.len());
                        bytes.drain(at..end);
                    }
                    4 => bytes.truncate(at),
                    5 => {
                        let end = (at + random.below(60)).min(bytes.len());
                        let copy = bytes[at..end].to_vec();
                        let to = random.below(bytes.len() + 1);
                        bytes.splice(to..to, copy);
                    }
                    _ if at < bytes.len() => bytes[at] = random.pick(b"{}[]\":,\\u0e-+. \n"),
                    _ => {}
                }
            }
            match feed(&bytes) {
                Some(_) => parsed += 1,
                None => refused += 1,
            }
        }
        // Both happen: some changes leave a release, some break it.
        assert!(parsed > 100 && refused > 100, "{parsed} parsed, {refused} refused");
    }
}
