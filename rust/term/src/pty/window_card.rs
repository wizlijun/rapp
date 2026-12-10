//! A rApp card shown in the holder's own window: a line over its last row, answered with y or n typed there. Only
//! the window's own keyboard answers; bytes from viewers, `rapp term send` or the hub never reach [`take`].

use serde::{Deserialize, Serialize};

/// The card serve asks the holder to show; `seq` is the number serve gave the card for windows (unique in that serve,
/// never the card's own `seq`), `line` the whole text of the line.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WindowCard {
    pub seq: u64,
    pub line: String,
}

/// What was typed in the window to the card shown as `seq` ([`WindowCard::seq`]): y allows this once, n refuses.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct WindowAnswer {
    pub seq: u64,
    pub allow: bool,
}

/// The title of the window while a card waits there.
pub const TITLE: &str = "rApp 等你允许";
/// Keys this soon after the line appeared are typing that was under way, not an answer.
pub const QUIET_MS: u64 = 500;

/// What became of a read from the window's keyboard.
#[derive(Debug, PartialEq)]
pub enum Take {
    /// Not an answer: the bytes go to the program as ever.
    Pass,
    /// An answer to the card; the key goes nowhere else.
    Taken(WindowAnswer),
}

/// What one read `bytes` from the window's keyboard at `now_ms` is to `card` (the card, and the Unix millisecond its line
/// was first drawn in the window; 0 while it never was): a lone y or n, once the line has been there for [`QUIET_MS`].
/// Never the window's own reports.
pub fn take(card: Option<&(WindowCard, u64)>, bytes: &[u8], now_ms: u64) -> Take {
    let Some((c, at)) = card else { return Take::Pass };
    if *at == 0 || now_ms < at.saturating_add(QUIET_MS) || super::reports::only_reports(bytes) {
        return Take::Pass;
    }
    match bytes {
        [b'y' | b'Y'] => Take::Taken(WindowAnswer { seq: c.seq, allow: true }),
        [b'n' | b'N'] => Take::Taken(WindowAnswer { seq: c.seq, allow: false }),
        _ => Take::Pass,
    }
}

/// The bytes that draw `line` over the last of `rows` rows, reversed and as wide as the window's `cols`: cut between
/// characters by the columns they take, padded with blanks. The cursor, and what it writes with, are put back after.
/// Control characters in the line are drawn as blanks: none of its text may act on the window.
pub fn banner(line: &str, cols: u16, rows: u16) -> Vec<u8> {
    let (mut text, mut width) = (String::new(), 0);
    for c in line.chars() {
        let c = if c.is_control() { ' ' } else { c };
        let w = crate::paths::cell_width(c);
        if width + w > usize::from(cols) {
            break;
        }
        text.push(c);
        width += w;
    }
    text.extend(std::iter::repeat_n(' ', usize::from(cols) - width));
    format!("\x1b7\x1b[{rows};1H\x1b[0m\x1b[7m{text}\x1b[0m\x1b8").into_bytes()
}

/// The bytes that put `row` (the emulator's row, with its colour escapes) back over the window's row `at` (from 1).
pub fn repaint(row: &str, at: u16) -> Vec<u8> {
    format!("\x1b7\x1b[{at};1H\x1b[0m\x1b[2K{row}\x1b[0m\x1b8").into_bytes()
}

/// The bytes that set the window's title to `title`.
pub fn title(title: &str) -> Vec<u8> {
    let t: String = title.chars().filter(|c| !c.is_control()).collect();
    format!("\x1b]2;{t}\x07").into_bytes()
}

/// What of a card is in the window, kept with it: the card whose title and bell went out, whether its line is up, and
/// the window's size it was drawn for (its row is the last of `rows`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    pub seq: Option<u64>,
    pub up: bool,
    pub cols: u16,
    pub rows: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(b: &[u8]) -> String {
        crate::screen::strip_escapes(std::str::from_utf8(b).unwrap())
    }

    #[test]
    fn banner_is_cut_by_display_width() {
        let b = banner("rApp：Host 想在这里运行 ls —— 按 y…", 20, 24);
        let s = String::from_utf8(b.clone()).unwrap();
        for part in ["\x1b7", "\x1b[24;1H", "\x1b[7m", "\x1b8"] {
            assert!(s.contains(part), "{part:?} in {s:?}");
        }
        let v = visible(&b);
        let w: usize = v.chars().map(crate::paths::cell_width).sum();
        assert!(w <= 20, "{v:?} is {w} wide");
        // The cut is between characters: "rApp：" (6) "Host " (5) "想在这里" (8) is 19, the next is 2 wide.
        assert_eq!(v.trim_end(), "rApp：Host 想在这里");
        // A short line is padded to the window's width, so the whole row is reversed.
        assert_eq!(visible(&banner("ab", 5, 3)), "ab   ");
        // Escapes in the text never reach the window.
        assert!(!visible(&banner("a\x1b]0;x\x07b", 10, 3)).contains('\x07'));
    }

    #[test]
    fn window_keys_take_y_and_n_only_after_half_a_second() {
        let shown = (WindowCard { seq: 4, line: "rApp".into() }, 1000);
        let card = Some(&shown);
        assert_eq!(take(card, b"y", 1600), Take::Taken(WindowAnswer { seq: 4, allow: true }));
        assert_eq!(take(card, b"Y", 1600), Take::Taken(WindowAnswer { seq: 4, allow: true }));
        assert_eq!(take(card, b"n", 1600), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        assert_eq!(take(card, b"N", 1600), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        assert_eq!(take(card, b"y", 1300), Take::Pass);
        assert_eq!(take(card, b"y", 1499), Take::Pass);
        assert_eq!(take(card, b"y", 1500), Take::Taken(WindowAnswer { seq: 4, allow: true }));
        // A clock that went back is no answer either.
        assert_eq!(take(card, b"y", 900), Take::Pass);
        assert_eq!(take(card, b"x", 1600), Take::Pass);
        assert_eq!(take(card, b"yy", 1600), Take::Pass);
        assert_eq!(take(card, b"y\r", 1600), Take::Pass);
        assert_eq!(take(None, b"y", 1600), Take::Pass);
        // A card whose line was never drawn (0) takes nothing.
        assert_eq!(take(Some(&(shown.0.clone(), 0)), b"y", 1 << 50), Take::Pass);
        assert_eq!(take(card, b"\x1b[I", 1600), Take::Pass);
    }

    #[test]
    fn a_card_goes_over_the_wire_as_it_is() {
        let c = WindowCard { seq: 9, line: "rApp：x".into() };
        let back: WindowCard = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        let a: WindowAnswer = serde_json::from_str(r#"{"seq":9,"allow":false}"#).unwrap();
        assert_eq!(a, WindowAnswer { seq: 9, allow: false });
    }
}
