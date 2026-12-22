// Dokey for macOS - reads a GitHub release and decides whether it is newer.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

use crate::json::{self, Value};

/// The repository whose releases Dokey installs.
pub const REPOSITORY: &str = "dhtoan/Dokey";

/// A release as the GitHub API describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// "0.4.1"
    pub version: String,
    /// Release notes, plain text.
    pub notes: String,
    /// The release page.
    pub page: String,
    /// Dokey-<version>.dmg
    pub dmg: Option<String>,
    /// Size of the .dmg in bytes; 0 when GitHub did not say.
    pub size: u64,
    /// GitHub's digest of the .dmg (lower-case hex), when it has one.
    pub sha256: Option<String>,
}

fn https_url(value: Option<&Value>) -> Option<&str> {
    value?.as_str().filter(|url| url.starts_with("https://") && url.len() > "https://".len())
}

/// Reads the answer of `GET /repos/<repo>/releases/latest`.
pub fn parse_release(data: &[u8]) -> Option<Release> {
    let json = json::parse(data)?;
    let tag = json.get("tag_name")?.as_str()?;
    let page = https_url(json.get("html_url"))?;
    let mut release = Release {
        version: tag.trim_matches(['v', 'V']).to_string(),
        notes: plain_notes(json.get("body").and_then(Value::as_str).unwrap_or("")),
        page: page.to_string(),
        dmg: None,
        size: 0,
        sha256: None,
    };
    for asset in json.get("assets").and_then(Value::as_array).unwrap_or(&[]) {
        let Some(name) = asset.get("name").and_then(Value::as_str) else { continue };
        if !name.starts_with("Dokey-") || !name.ends_with(".dmg") {
            continue;
        }
        // Only ever download over https.
        let Some(link) = https_url(asset.get("browser_download_url")) else { continue };
        release.dmg = Some(link.to_string());
        release.size = asset.get("size").and_then(Value::as_i64).and_then(|size| u64::try_from(size).ok()).unwrap_or(0);
        // The digest belongs to this asset: one without a digest has none.
        release.sha256 = asset
            .get("digest")
            .and_then(Value::as_str)
            .and_then(|digest| digest.strip_prefix("sha256:"))
            .map(str::to_lowercase);
    }
    Some(release)
}

fn is_newline(c: char) -> bool {
    matches!(c, '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Spaces and tabs, but not line breaks.
fn is_blank(c: char) -> bool {
    c == '\t' || (c.is_whitespace() && !is_newline(c))
}

/// "[text](link)" becomes "text".
fn strip_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after_open = &rest[open + 1..];
        let link = after_open.find(']').and_then(|close| {
            let target = after_open[close + 1..].strip_prefix('(')?;
            let end = target.find(')')?;
            Some((&after_open[..close], &target[end + 1..]))
        });
        match link {
            Some((label, remainder)) => {
                out.push_str(&rest[..open]);
                out.push_str(label);
                rest = remainder;
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after_open;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Release notes are Markdown; the dialog shows them as plain text.
pub fn plain_notes(markdown: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    // GitHub sends release notes with CR LF line ends: one line break, not two.
    for raw in markdown.replace("\r\n", "\n").split(is_newline) {
        let mut line = raw.trim_matches(is_blank);
        if line.starts_with("```") || line.starts_with('<') || line.starts_with("![") {
            continue;
        }
        line = line.trim_start_matches('#');
        let bulleted = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).map(|item| format!("• {item}"));
        let line = bulleted.as_deref().unwrap_or(line).replace("**", "").replace('`', "");
        let line = strip_links(&line);
        let line = line.trim_matches(is_blank);
        if line.is_empty() && lines.last().is_none_or(String::is_empty) {
            continue;
        }
        lines.push(line.to_string());
    }
    let joined = lines.join("\n");
    let text = joined.trim();
    if text.chars().count() > 900 {
        let mut short: String = text.chars().take(900).collect();
        short.push('…');
        return short;
    }
    text.to_string()
}

/// "v0.4.1" > "0.4.0"?
pub fn is_newer(tag: &str, current: &str) -> bool {
    fn parts(version: &str) -> Vec<u64> {
        version.trim_matches(['v', 'V']).split('.').map(|part| part.parse().unwrap_or(0)).collect()
    }
    let (a, b) = (parts(tag), parts(current));
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Whether the app bundle at `path` can be replaced in place: it must be an
/// .app that is not running from a disk image or a translocated copy.
/// (Whether its folder is writable is asked of the file system separately.)
pub fn is_replaceable_bundle_path(path: &str) -> bool {
    path.ends_with(".app") && !path.starts_with("/Volumes/") && !path.contains("/AppTranslocation/")
}

/// Run as `bash -c SCRIPT dokey-update <pid> <staged app> <installed app> <work folder>`:
/// waits for this copy to quit, swaps the app (restoring the old one if
/// anything fails) and opens the new one. The old app is only touched again
/// when it was really moved aside: if that move fails, it is still in place.
pub const SWAP_SCRIPT: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done
if mv "$3" "$4/old.app"; then
    if /usr/bin/ditto "$2" "$3"; then
        rm -rf "$4/old.app"
    else
        rm -rf "$3"; mv "$4/old.app" "$3"
    fi
fi
/usr/bin/open "$3"
rm -rf "$4""#;

/// "12.3 MB"
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// Lower-case hexadecimal, two digits per byte.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shortened answer of the GitHub API, with the fields in their real shape.
    const LATEST: &str = r###"{
      "url": "https://api.github.com/repos/dhtoan/Dokey/releases/1",
      "html_url": "https://github.com/dhtoan/Dokey/releases/tag/v0.6.0",
      "id": 1,
      "author": { "login": "dhtoan", "id": 2, "site_admin": false },
      "tag_name": "v0.6.0",
      "name": "Dokey 0.6.0",
      "draft": false,
      "prerelease": false,
      "created_at": "2026-12-01T00:00:00Z",
      "assets": [
        {
          "name": "install-macos.sh",
          "size": 2652,
          "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111",
          "browser_download_url": "https://github.com/dhtoan/Dokey/releases/download/v0.6.0/install-macos.sh"
        },
        {
          "name": "Dokey-0.6.0.dmg",
          "label": null,
          "content_type": "application/x-apple-diskimage",
          "state": "uploaded",
          "size": 3145728,
          "digest": "sha256:ABCDEF0123456789abcdef0123456789abcdef0123456789abcdef0123456789",
          "download_count": 12,
          "browser_download_url": "https://github.com/dhtoan/Dokey/releases/download/v0.6.0/Dokey-0.6.0.dmg"
        },
        {
          "name": "Dokey-0.6.0-Windows-Setup.exe",
          "size": 99,
          "browser_download_url": "https://github.com/dhtoan/Dokey/releases/download/v0.6.0/Dokey-0.6.0-Windows-Setup.exe"
        }
      ],
      "body": "## C\u00f3 g\u00ec m\u1edbi\r\n\r\n- **G\u00f5 t\u1eaft** nhanh h\u01a1n\r\n- Xem [h\u01b0\u1edbng d\u1eabn](https://example.com/a)\r\n"
    }"###;

    #[test]
    fn reads_the_latest_release() {
        let release = parse_release(LATEST.as_bytes()).expect("a release");
        assert_eq!(release.version, "0.6.0");
        assert_eq!(release.page, "https://github.com/dhtoan/Dokey/releases/tag/v0.6.0");
        assert_eq!(
            release.dmg.as_deref(),
            Some("https://github.com/dhtoan/Dokey/releases/download/v0.6.0/Dokey-0.6.0.dmg")
        );
        assert_eq!(release.size, 3_145_728);
        assert_eq!(release.sha256.as_deref(), Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789"));
        assert_eq!(release.notes, "Có gì mới\n\n• Gõ tắt nhanh hơn\n• Xem hướng dẫn");
    }

    #[test]
    fn a_release_without_a_disk_image_is_still_a_release() {
        let json = r#"{"tag_name":"V1.2","html_url":"https://github.com/dhtoan/Dokey/releases/tag/V1.2"}"#;
        let release = parse_release(json.as_bytes()).expect("a release");
        assert_eq!(release.version, "1.2");
        assert_eq!((release.dmg, release.size, release.sha256, release.notes.as_str()), (None, 0, None, ""));
    }

    #[test]
    fn refuses_what_is_not_a_release() {
        assert_eq!(parse_release(b""), None);
        assert_eq!(parse_release(b"not json"), None);
        assert_eq!(parse_release(b"[]"), None);
        assert_eq!(parse_release(br#"{"message":"Not Found"}"#), None);
        assert_eq!(parse_release(br#"{"tag_name":"v1","html_url":5}"#), None);
        assert_eq!(parse_release(br#"{"tag_name":5,"html_url":"https://github.com/x"}"#), None);
        // The release page is opened in the browser: nothing but https.
        assert_eq!(parse_release(br#"{"tag_name":"v1","html_url":"file:///etc/passwd"}"#), None);
        assert_eq!(parse_release(br#"{"tag_name":"v1","html_url":"https://"}"#), None);
    }

    fn with_assets(assets: &str) -> Release {
        let json = format!(r#"{{"tag_name":"v1.0","html_url":"https://github.com/r","assets":{assets}}}"#);
        parse_release(json.as_bytes()).expect("a release")
    }

    #[test]
    fn only_https_disk_images_named_dokey_count() {
        let release = with_assets(
            r#"[
            {"name":"Dokey-1.0.dmg","size":5,"browser_download_url":"http://example.com/Dokey-1.0.dmg"},
            {"name":"Other-1.0.dmg","size":5,"browser_download_url":"https://example.com/Other-1.0.dmg"},
            {"name":"Dokey-1.0.zip","size":5,"browser_download_url":"https://example.com/Dokey-1.0.zip"},
            {"name":"Dokey-1.0.dmg","size":5},
            {"size":5,"browser_download_url":"https://example.com/Dokey-1.0.dmg"}
        ]"#,
        );
        assert_eq!((release.dmg, release.size), (None, 0));
    }

    #[test]
    fn size_and_digest_are_optional_or_ignored_when_odd() {
        let release = with_assets(
            r#"[{"name":"Dokey-1.0.dmg","size":-4,"digest":"md5:abc","browser_download_url":"https://e.com/Dokey-1.0.dmg"}]"#,
        );
        assert_eq!(release.dmg.as_deref(), Some("https://e.com/Dokey-1.0.dmg"));
        assert_eq!((release.size, release.sha256), (0, None));
        let release = with_assets(
            r#"[{"name":"Dokey-1.0.dmg","size":"big","digest":null,"browser_download_url":"https://e.com/Dokey-1.0.dmg"}]"#,
        );
        assert_eq!((release.size, release.sha256), (0, None));
    }

    #[test]
    fn the_digest_is_the_one_of_the_chosen_asset() {
        // Like the Swift app, the last matching asset wins; its digest must not
        // be inherited from an earlier one.
        let release = with_assets(
            r#"[
            {"name":"Dokey-1.0.dmg","size":1,"digest":"sha256:aa","browser_download_url":"https://e.com/a/Dokey-1.0.dmg"},
            {"name":"Dokey-1.0-b.dmg","size":2,"browser_download_url":"https://e.com/b/Dokey-1.0-b.dmg"}
        ]"#,
        );
        assert_eq!(release.dmg.as_deref(), Some("https://e.com/b/Dokey-1.0-b.dmg"));
        assert_eq!((release.size, release.sha256), (2, None));
    }

    #[test]
    fn version_comparison() {
        assert!(is_newer("v0.4.1", "0.4.0"));
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(is_newer("0.4.0.1", "0.4.0"));
        assert!(is_newer("V2", "v1.9"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("v0.4.0", "0.4"));
        assert!(!is_newer("0.4", "0.4.0"));
        assert!(!is_newer("0.3.9", "0.4.0"));
        assert!(!is_newer("", "0.4.0"));
        // A part that is not a number counts as zero.
        assert!(!is_newer("0.4.beta", "0.4.0"));
        assert!(is_newer("0.5.beta", "0.4.9"));
    }

    #[test]
    fn notes_lose_their_markdown() {
        let markdown =
            "# Dokey 0.6\n\n\n## Mới\n- **Nhanh** hơn\n* Sửa `lỗi` nhỏ\n```\ncode\n```\n<img src=x>\n![ảnh](a.png)\n\
                        Xem [trang này](https://e.com/x) và [kia](b).\n\n";
        assert_eq!(plain_notes(markdown), "Dokey 0.6\n\nMới\n• Nhanh hơn\n• Sửa lỗi nhỏ\ncode\nXem trang này và kia.");
    }

    #[test]
    fn notes_edge_cases() {
        assert_eq!(plain_notes(""), "");
        assert_eq!(plain_notes("\n\n  \n"), "");
        assert_eq!(plain_notes("a\r\nb"), "a\nb", "CR LF is one line break");
        assert_eq!(plain_notes("a\rb\u{2028}c\r\n\r\nd"), "a\nb\nc\n\nd");
        assert_eq!(plain_notes("[a] (b) [c](d"), "[a] (b) [c](d");
        assert_eq!(plain_notes("[[a]](b)"), "[[a]](b)");
        assert_eq!(plain_notes("x [a](b) y [c](d) z"), "x a y c z");
        assert_eq!(plain_notes("[](b)"), "");
        assert_eq!(plain_notes("-not a bullet"), "-not a bullet");
    }

    #[test]
    fn long_notes_are_cut() {
        let long = "ệ".repeat(2_000);
        let notes = plain_notes(&long);
        assert_eq!(notes.chars().count(), 901);
        assert!(notes.ends_with('…'));
        let exact = "a".repeat(900);
        assert_eq!(plain_notes(&exact), exact);
    }

    #[test]
    fn where_an_update_can_be_installed() {
        assert!(is_replaceable_bundle_path("/Applications/Dokey.app"));
        assert!(is_replaceable_bundle_path("/Users/a/Applications/Dokey.app"));
        assert!(!is_replaceable_bundle_path("/Volumes/Dokey 0.6.0/Dokey.app"));
        assert!(!is_replaceable_bundle_path("/private/var/folders/x/AppTranslocation/ABC/d/Dokey.app"));
        assert!(!is_replaceable_bundle_path("/Users/a/Dokey/target/release"));
        assert!(!is_replaceable_bundle_path(""));
    }

    #[test]
    fn swap_script_restores_the_old_app_on_failure() {
        assert!(SWAP_SCRIPT.starts_with("while kill -0 \"$1\""));
        assert!(SWAP_SCRIPT.contains("rm -rf \"$3\"; mv \"$4/old.app\" \"$3\""));
        // The old app is removed and restored only after it was moved aside.
        let moved = SWAP_SCRIPT.find("if mv \"$3\" \"$4/old.app\"; then").expect("the move is checked on its own");
        let restore = SWAP_SCRIPT.find("rm -rf \"$3\"").expect("the restore step");
        assert!(moved < restore);
        assert!(SWAP_SCRIPT.contains("/usr/bin/open \"$3\""));
        // Every path is quoted: the app may live in a folder with spaces.
        assert!(!SWAP_SCRIPT.contains(" $1") && !SWAP_SCRIPT.contains(" $2") && !SWAP_SCRIPT.contains(" $3"));
    }

    #[test]
    fn formatting() {
        assert_eq!(megabytes(0), "0.0 MB");
        assert_eq!(megabytes(1_048_576), "1.0 MB");
        assert_eq!(megabytes(3_302_490), "3.1 MB");
        assert_eq!(hex(&[0x00, 0x0f, 0xa5, 0xff]), "000fa5ff");
        assert_eq!(hex(&[]), "");
    }
}
