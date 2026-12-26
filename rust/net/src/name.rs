//! Names shown on one line: a Host's, a device's, a terminal's (spec 2026-12-10-rapp-host-profile-p1-design §4.1).
//!
//! [`one_line`] is the one rule, here and in the app (`gui/lib/name_line.dart`): a line break (`\r`, `\n`, U+2028,
//! U+2029), a tab, any other control character (Unicode Cc) and any other white space each count as a space; a run of
//! them is one space; none at either end. The characters that turn text around (bidi) are dropped. Lengths are each
//! caller's own.
//!
//! A device's name follows the center service's `clean_name` (`services/center/src/devices/mod.rs`) as well: 1 to 64
//! characters, no control characters, which [`one_line`] already sees to.

pub const NAME_MAX: usize = 64;

/// What turns the text around it: they could hide the GUI's "（自称）" marker.
pub fn is_bidi(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// `s` as one line of a name (the module's rule): no line breaks, tabs, control or bidi characters, single spaces, trimmed.
pub fn one_line(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars().filter(|&c| !is_bidi(c)) {
        if c.is_whitespace() || c.is_control() {
            space = !out.is_empty();
        } else {
            if space {
                out.push(' ');
                space = false;
            }
            out.push(c);
        }
    }
    out
}

/// The name as it is stored: [`one_line`], then 1 to [`NAME_MAX`] characters; None when it does not pass.
pub fn clean_device_name(s: &str) -> Option<String> {
    let t = one_line(s);
    (1..=NAME_MAX).contains(&t.chars().count()).then_some(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_breaks_tabs_runs_ends_and_bidi() {
        assert_eq!(one_line("小三\u{2028}xi 小加"), "小三 xi 小加");
        assert_eq!(one_line("a\u{2029}b"), "a b");
        assert_eq!(one_line("a\r\nb\nc\rd"), "a b c d");
        assert_eq!(one_line("a\tb"), "a b");
        assert_eq!(one_line("a  \t \u{2028}\u{3000} b"), "a b");
        assert_eq!(one_line("  \n 办公室 \u{2029} "), "办公室");
        assert_eq!(one_line("a\u{7}b\u{1b}c\u{85}d\u{9f}e"), "a b c d e");
        assert_eq!(one_line("\u{202e}ev\u{2066}il\u{200f}"), "evil");
        assert_eq!(one_line("a\u{200e} \u{202a} b"), "a b");
        for blank in ["", " ", "\n\r\t", "\u{2028}\u{2029}", "\u{3000}\u{a0}", "\u{202e}"] {
            assert_eq!(one_line(blank), "", "{blank:?}");
        }
        // Not white space, not control: kept, as the center keeps it.
        assert_eq!(one_line(" \u{feff}书房\u{feff} "), "\u{feff}书房\u{feff}");
        assert_eq!(one_line("😀 书房"), "😀 书房");
        let once = one_line("x\u{2028}\u{2028}y\n");
        assert_eq!(one_line(&once), once);
    }

    #[test]
    fn matches_the_shared_samples() {
        // The center refuses a name with a line break; this side sends it with a space instead (`one_line`), which
        // the center takes. Every name made here passes the center's rule.
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../services/center/api/samples/device-names.json");
        let cases: Vec<serde_json::Value> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert!(cases.len() >= 9);
        for c in cases {
            let input = c["in"].as_str().unwrap();
            let got = clean_device_name(input);
            if let Some(want) = c["out"].as_str() {
                assert_eq!(got.as_deref(), Some(want), "{input:?}");
            }
            if let Some(n) = &got {
                assert!(n.trim() == n && (1..=NAME_MAX).contains(&n.chars().count()) && !n.chars().any(char::is_control), "{input:?}");
            }
        }
        assert_eq!(clean_device_name("a\nb").as_deref(), Some("a b"));
        assert_eq!(clean_device_name("小三\u{2028}xi 小加").as_deref(), Some("小三 xi 小加"));
        assert_eq!(clean_device_name(" \u{2028} "), None);
    }
}
