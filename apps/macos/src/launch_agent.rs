// Dokey for macOS - the per-user LaunchAgent that starts Dokey at login on
// systems older than macOS 13.
// Copyright (c) 2026 Do Huy Toan. All rights reserved.

pub const LABEL: &str = "com.dhtoan.dokey.mac.launcher";

/// Where the agent lives, given the user's home folder.
pub fn path(home: &str) -> String {
    format!("{}/Library/LaunchAgents/{LABEL}.plist", home.trim_end_matches('/'))
}

/// The property list that makes launchd start `executable` when the user logs in.
pub fn plist(executable: &str) -> String {
    format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
            "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
            "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
            "<plist version=\"1.0\">\n",
            "<dict>\n",
            "\t<key>Label</key>\n",
            "\t<string>{label}</string>\n",
            "\t<key>ProcessType</key>\n",
            "\t<string>Interactive</string>\n",
            "\t<key>ProgramArguments</key>\n",
            "\t<array>\n",
            "\t\t<string>{executable}</string>\n",
            "\t</array>\n",
            "\t<key>RunAtLoad</key>\n",
            "\t<true/>\n",
            "</dict>\n",
            "</plist>\n",
        ),
        label = LABEL,
        executable = escape(executable),
    )
}

/// Text as it must be written between XML tags.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_is_in_the_users_launch_agents() {
        let expected = "/Users/an/Library/LaunchAgents/com.dhtoan.dokey.mac.launcher.plist";
        assert_eq!(path("/Users/an"), expected);
        assert_eq!(path("/Users/an/"), expected);
    }

    #[test]
    fn plist_starts_the_executable_at_login() {
        let text = plist("/Applications/Dokey.app/Contents/MacOS/Dokey");
        assert!(text.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist"));
        assert!(text.contains("<key>Label</key>\n\t<string>com.dhtoan.dokey.mac.launcher</string>"));
        assert!(text.contains("<array>\n\t\t<string>/Applications/Dokey.app/Contents/MacOS/Dokey</string>\n\t</array>"));
        assert!(text.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(text.contains("<key>ProcessType</key>\n\t<string>Interactive</string>"));
        assert!(text.ends_with("</dict>\n</plist>\n"));
    }

    #[test]
    fn special_characters_in_the_path_are_escaped() {
        let text = plist("/Users/a&b/<Dokey>.app/Contents/MacOS/Dokey");
        assert!(text.contains("<string>/Users/a&amp;b/&lt;Dokey&gt;.app/Contents/MacOS/Dokey</string>"));
    }
}
