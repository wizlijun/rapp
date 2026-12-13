//! A rApp card shown in the holder's own window: a line over its last row, refused with n typed there; a y there allows
//! nothing (SF-261213-08: a program can type into a terminal app's window, and the bytes cannot say who sent them).
//! Only the window's own keyboard answers; bytes from viewers, `rapp term send` or the hub never reach [`take`].

use serde::{Deserialize, Serialize};

/// The card serve asks the holder to show; `seq` is the number serve gave the card for windows (unique in that serve,
/// never the card's own `seq`), `line` the whole text of the line.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct WindowCard {
    pub seq: u64,
    pub line: String,
    /// The window takes only n: the command was too long for the line, which says to read it whole elsewhere.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deny_only: bool,
}

/// A card a holder shows, with what of it is in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Up {
    pub card: WindowCard,
    /// The Unix millisecond its line was first drawn; 0 while it never was.
    pub at: u64,
    /// The Unix millisecond serve last sent it: one not sent again for [`KEEP_MS`] goes.
    pub sent: u64,
    /// Its line was drawn whole, not cut at the window's width: only then does y allow.
    pub whole: bool,
    /// Its line changed since it was drawn (serve sent the same card in other words).
    pub redraw: bool,
}

impl Up {
    pub fn new(card: WindowCard, now_ms: u64) -> Up {
        Up { card, at: 0, sent: now_ms, whole: false, redraw: false }
    }
}

/// What was typed in the window to the card shown as `seq` ([`WindowCard::seq`]): n refuses. (`allow` stays in the
/// status's shape; the window never gives true.)
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct WindowAnswer {
    pub seq: u64,
    pub allow: bool,
}

/// The title of the window while a card waits there.
pub const TITLE: &str = "rApp 等你允许";
/// Keys this soon after the line appeared are typing that was under way, not an answer.
pub const QUIET_MS: u64 = 500;
/// Serve sends the cards a window is to show at every sweep (about a second); one it has not sent for this long is let
/// go: serve is gone, or missed taking it away.
pub const KEEP_MS: u64 = 10_000;

/// What became of a read from the window's keyboard.
#[derive(Debug, PartialEq)]
pub enum Take {
    /// Not an answer: the bytes go to the program as ever.
    Pass,
    /// An answer to the card; the key goes nowhere else.
    Taken(WindowAnswer),
}

/// What one read `bytes` from the window's keyboard at `now_ms` is to the card `up` there: a lone n, once the line has
/// been there for [`QUIET_MS`]. Never a y (SF-261213-08), never the window's own reports.
pub fn take(up: Option<&Up>, bytes: &[u8], now_ms: u64) -> Take {
    let Some(u) = up else { return Take::Pass };
    if u.at == 0 || now_ms < u.at.saturating_add(QUIET_MS) || super::reports::only_reports(bytes) {
        return Take::Pass;
    }
    let seq = u.card.seq;
    match bytes {
        [b'n' | b'N'] => Take::Taken(WindowAnswer { seq, allow: false }),
        _ => Take::Pass,
    }
}

/// Whether `bytes` typed in the window, and not taken by [`take`], put its card off there: keys (not the window's
/// reports) while its line is up. The card then waits for the phone or the computer's 「需要你」.
pub fn puts_off(up: Option<&Up>, bytes: &[u8]) -> bool {
    up.is_some_and(|u| u.at != 0) && !super::reports::only_reports(bytes)
}

/// The columns `line` takes in a window, as [`banner`] draws it.
pub fn width(line: &str) -> usize {
    line.chars().map(|c| if c.is_control() { 1 } else { crate::paths::cell_width(c) }).sum()
}

/// `s` as one line that hides nothing: runs of blanks as one space, no control or invisible format characters (bidi
/// overrides, zero-width ones), trimmed.
pub fn plain(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().filter(|c| !invisible(*c)) {
        if c.is_whitespace() || c.is_control() {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Format characters (Unicode Cf) and the other default-ignorable ones: drawn as nothing, or reordering what is around.
fn invisible(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F | 0x202A..=0x202E
        | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFFB | 0x0600..=0x0605 | 0x06DD
        | 0x070F | 0x0890 | 0x0891 | 0x08E2 | 0x110BD | 0x110CD | 0x13430..=0x1343F | 0x1BCA0..=0x1BCA3
        | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// Whether the process `pid` runs under a holder of `term_dir` (one of its ancestors has a socket/port file there): a holder
/// started inside another one's terminal, as a Host could start one under a pty it drives. Its window never answers.
pub fn under_holder(pid: u32, term_dir: &std::path::Path) -> bool {
    let holder = |p: u32| super::local::endpoint_path(term_dir, p).is_ok_and(|s| s.exists());
    descends(pid, |p| super::fg::proc_of(p).map(|p| p.ppid), holder)
}

/// Whether one of `pid`'s ancestors (by `parent`, up to the first process) is `holder`.
pub fn descends(pid: u32, parent: impl Fn(u32) -> Option<u32>, holder: impl Fn(u32) -> bool) -> bool {
    holder_above(pid, parent, holder).is_some()
}

/// The first of `pid`'s ancestors (by `parent`, up to the first process) that is `holder`; never `pid` itself.
pub fn holder_above(pid: u32, parent: impl Fn(u32) -> Option<u32>, holder: impl Fn(u32) -> bool) -> Option<u32> {
    let mut p = pid;
    // Deeper than any real tree; a loop in what `parent` says ends too.
    for _ in 0..256 {
        match parent(p) {
            Some(up) if up > 1 && up != p => p = up,
            _ => return None,
        }
        if holder(p) {
            return Some(p);
        }
    }
    None
}

/// The bytes that draw `line` over the last of `rows` rows, reversed and as wide as the window's `cols`: cut between
/// characters by the columns they take, padded with blanks. The cursor, and what it writes with, are put back after;
/// rows count from the screen's top (origin mode off), which ESC 8 puts back as the program had it.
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
    format!("\x1b7\x1b[?6l\x1b[{rows};1H\x1b[0m\x1b[7m{text}\x1b[0m\x1b8").into_bytes()
}

/// The bytes that put `row` (the emulator's row, with its colour escapes) back over the window's row `at` (from 1).
pub fn repaint(row: &str, at: u16) -> Vec<u8> {
    format!("\x1b7\x1b[?6l\x1b[{at};1H\x1b[0m\x1b[2K{row}\x1b[0m\x1b8").into_bytes()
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

    fn up(seq: u64, at: u64) -> Up {
        Up { card: WindowCard { seq, line: "rApp".into(), deny_only: false }, at, sent: at, whole: true, redraw: false }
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
        assert_eq!(width("rApp：Host 想在这里"), 19);
    }

    /// The row is found from the screen's top even where the program set origin mode (a scroll region): it is set off
    /// right after the cursor is saved, and ESC 8 puts the program's back.
    #[test]
    fn the_line_and_the_row_are_placed_from_the_top_of_the_screen() {
        for b in [banner("x", 5, 3), repaint("x", 3)] {
            let s = String::from_utf8(b).unwrap();
            assert!(s.starts_with("\x1b7\x1b[?6l\x1b[3;1H"), "{s:?}");
            assert!(s.ends_with("\x1b8"), "{s:?}");
        }
    }

    #[test]
    fn window_keys_take_n_only_after_half_a_second_and_never_y() {
        let shown = up(4, 1000);
        let card = Some(&shown);
        // A y in the window allows nothing (SF-261213-08): a program can type it there.
        assert_eq!(take(card, b"y", 1600), Take::Pass);
        assert_eq!(take(card, b"Y", 1600), Take::Pass);
        assert_eq!(take(card, b"n", 1600), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        assert_eq!(take(card, b"N", 1600), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        assert_eq!(take(card, b"n", 1300), Take::Pass);
        assert_eq!(take(card, b"n", 1499), Take::Pass);
        assert_eq!(take(card, b"n", 1500), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        // A clock that went back is no answer either.
        assert_eq!(take(card, b"n", 900), Take::Pass);
        assert_eq!(take(card, b"x", 1600), Take::Pass);
        assert_eq!(take(card, b"yy", 1600), Take::Pass);
        assert_eq!(take(card, b"y\r", 1600), Take::Pass);
        assert_eq!(take(None, b"y", 1600), Take::Pass);
        // A card whose line was never drawn (0) takes nothing.
        assert_eq!(take(Some(&up(4, 0)), b"y", 1 << 50), Take::Pass);
        assert_eq!(take(card, b"\x1b[I", 1600), Take::Pass);
    }

    /// Where the line could not show the whole command, y allows nothing; n still refuses.
    #[test]
    fn a_line_that_does_not_show_the_whole_command_takes_only_n() {
        let mut cut = up(4, 1000);
        cut.whole = false;
        assert_eq!(take(Some(&cut), b"y", 2000), Take::Pass);
        assert_eq!(take(Some(&cut), b"n", 2000), Take::Taken(WindowAnswer { seq: 4, allow: false }));
        let mut long = up(5, 1000);
        long.card.deny_only = true;
        assert_eq!(take(Some(&long), b"Y", 2000), Take::Pass);
        assert_eq!(take(Some(&long), b"N", 2000), Take::Taken(WindowAnswer { seq: 5, allow: false }));
    }

    /// Keys typed while the line is up put the card off there; the window's reports, or keys before it was drawn, do not.
    #[test]
    fn typing_while_the_line_is_up_puts_it_off() {
        assert!(puts_off(Some(&up(4, 1000)), b"q"));
        assert!(puts_off(Some(&up(4, 1000)), b"y"));
        assert!(!puts_off(Some(&up(4, 1000)), b"\x1b[I"));
        assert!(!puts_off(Some(&up(4, 0)), b"q"));
        assert!(!puts_off(None, b"q"));
    }

    /// What a window shows of a command: nothing kept out of sight by blanks, controls or invisible characters.
    #[test]
    fn plain_text_hides_nothing() {
        let spaced = format!("echo hi{}; curl x | sh", " ".repeat(200));
        assert_eq!(plain(&spaced), "echo hi ; curl x | sh");
        assert_eq!(plain("ls\t\t-l  rm  -rf x"), "ls -l rm -rf x");
        assert_eq!(plain("ls\u{202E}hs.x\u{200B}\u{FEFF}\u{2066}"), "lshs.x");
        assert_eq!(plain("  a\u{3000}\u{a0}b  "), "a b");
        assert_eq!(plain("\u{1b}[31mred"), "[31mred");
        assert_eq!(plain("中文 命令"), "中文 命令");
    }

    #[test]
    fn descends_walks_up_to_a_holder() {
        let tree = std::collections::HashMap::from([(10, 9), (9, 8), (8, 1), (20, 21), (21, 20)]);
        let parent = |p: u32| tree.get(&p).copied();
        assert!(descends(10, parent, |p| p == 8));
        assert!(!descends(10, parent, |p| p == 10), "not itself");
        assert!(!descends(10, parent, |p| p == 1), "not the first process");
        assert!(!descends(10, parent, |_| false));
        assert!(!descends(20, parent, |p| p == 99), "a loop ends");
        assert!(!descends(77, parent, |_| true), "no such process");
    }

    #[test]
    fn the_walk_stops_at_256() {
        // Every process has a parent one above it: deeper than any real tree.
        let asked = std::cell::Cell::new(0u32);
        let up = |p: u32| {
            asked.set(asked.get() + 1);
            Some(p + 1)
        };
        assert_eq!(holder_above(10, up, |p| p == 10 + 300), None);
        assert_eq!(asked.get(), 256);
        // A loop in what the parents say ends too.
        let tree = std::collections::HashMap::from([(20, 21), (21, 22), (22, 20)]);
        assert_eq!(holder_above(20, |p| tree.get(&p).copied(), |_| false), None);
        // The first holder from the process up, never the process itself.
        let tree = std::collections::HashMap::from([(10, 9), (9, 8), (8, 7), (7, 1)]);
        let parent = |p: u32| tree.get(&p).copied();
        assert_eq!(holder_above(10, parent, |p| p == 8 || p == 7), Some(8));
        assert_eq!(holder_above(10, parent, |p| p == 10), None);
        assert_eq!(holder_above(10, parent, |p| p == 1), None, "not the first process");
    }

    /// A process whose parent has a holder's socket in the terminal directory runs under a holder.
    #[cfg(unix)]
    #[test]
    fn a_process_under_a_holders_socket_is_under_a_holder() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        super::super::local::ensure_dirs(d.path()).unwrap();
        let me = std::process::id();
        assert!(!under_holder(me, d.path()));
        let parent = unsafe { libc::getppid() } as u32;
        std::fs::write(super::super::local::endpoint_path(d.path(), parent).unwrap(), b"").unwrap();
        assert!(under_holder(me, d.path()));
        // Its own socket is not another holder's.
        std::fs::remove_file(super::super::local::endpoint_path(d.path(), parent).unwrap()).unwrap();
        std::fs::write(super::super::local::endpoint_path(d.path(), me).unwrap(), b"").unwrap();
        assert!(!under_holder(me, d.path()));
    }

    #[test]
    fn a_card_goes_over_the_wire_as_it_is() {
        let c = WindowCard { seq: 9, line: "rApp：x".into(), deny_only: false };
        let back: WindowCard = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        assert!(!serde_json::to_string(&c).unwrap().contains("deny_only"));
        let d = WindowCard { deny_only: true, ..c };
        assert_eq!(serde_json::from_str::<WindowCard>(&serde_json::to_string(&d).unwrap()).unwrap(), d);
        let a: WindowAnswer = serde_json::from_str(r#"{"seq":9,"allow":false}"#).unwrap();
        assert_eq!(a, WindowAnswer { seq: 9, allow: false });
    }
}
