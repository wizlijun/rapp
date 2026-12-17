//! Whether Claude Code's input box is on the screen with nothing in it. What was typed there and deleted, or a menu that
//! was left, changes no status, so only the screen can tell that nothing waits to be sent.
//!
//! Only what was seen with Claude Code 2.1.339 counts; anything else is no empty box.

const PROMPT: &str = "❯";
/// Where the first character goes.
const START: u16 = 2;
/// The line above the box may have a name in it, behind this.
const RULE: &str = "──";

/// How far from the cursor the rules of the box are looked for: a long draft takes many rows.
const REACH: usize = 40;

/// `text` is a screen as [`super::grid::Page`] has it, with no history: what the program only suggests is left out
/// there. `cx` and `cy` are the cursor's.
pub fn is_empty(text: &str, cx: u16, cy: u16) -> bool {
    let rows: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let cy = usize::from(cy);
    let row = |i: Option<usize>| i.and_then(|i| rows.get(i)).copied().unwrap_or_default();
    cx == START
        && row(Some(cy)) == PROMPT
        && row(cy.checked_sub(1)).starts_with(RULE)
        && row(Some(cy + 1)).starts_with(RULE)
        && row(Some(cy + 1)).chars().all(|c| c == '─')
}

/// Whether somebody left words in Claude Code's input box (`text`, `cx`, `cy` as for [`is_empty`]): `Some(false)`
/// when it is empty, `Some(true)` when the cursor is in it and something is there (half a line, a command, a menu in the
/// box), none when no such box is around the cursor (another program, a screen of its own, a redraw): that cannot tell.
pub fn draft(text: &str, cx: u16, cy: u16) -> Option<bool> {
    if is_empty(text, cx, cy) {
        return Some(false);
    }
    let rows: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let cy = usize::from(cy);
    if cy >= rows.len() {
        return None;
    }
    let rule = |r: &str| r.starts_with(RULE);
    let bottom = |r: &str| r.chars().count() >= 2 && r.chars().all(|c| c == '─');
    // The rule above the box, the box's first row behind it.
    let top = (cy.saturating_sub(REACH)..cy).rev().find(|&i| rule(rows[i]))?;
    let first = rows.get(top + 1)?;
    if !(first.starts_with(PROMPT) || first.starts_with('!')) {
        return None;
    }
    // Between the cursor and the rule under the box, no other rule: the cursor is in it.
    let under = (cy + 1..rows.len().min(cy + 1 + REACH)).find(|&i| rule(rows[i]))?;
    bottom(rows[under]).then_some(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::grid::Emu;

    /// A screen of 30 columns with `rows` at its top, and the cursor then put at `cx` of row `cy`.
    fn empty(rows: &[&str], cx: u16, cy: u16) -> bool {
        let mut e = Emu::new(30, 12);
        e.feed(rows.join("\r\n").as_bytes());
        e.feed(format!("\x1b[{};{}H", cy + 1, cx + 1).as_bytes());
        let p = e.page(0);
        is_empty(&p.text, p.cx, p.cy)
    }

    /// The rows as Claude Code 2.1.339 drew them.
    #[test]
    fn only_claude_codes_box_with_nothing_in_it() {
        let rule = "─".repeat(30);
        let named = format!("{} host ──", "─".repeat(22));
        let boxed = |rows: &[&str], cx: u16, cy: u16| {
            let all: Vec<&str> = ["said", &rule].into_iter().chain(rows.iter().copied()).chain([&*rule, "", "  ⏵⏵ auto mode on"]).collect();
            empty(&all, cx, cy + 2)
        };
        assert!(boxed(&["❯ "], 2, 0));
        assert!(boxed(&["❯\u{a0}"], 2, 0));
        assert!(boxed(&["❯ \x1b[2mTry \"fix typecheck errors\"\x1b[0m"], 2, 0), "a suggestion");
        assert!(empty(&[&named, "❯ ", &rule], 2, 1), "a name in the line above");

        for (what, rows, cx, cy) in [
            ("typed", &["❯ half a line"][..], 13, 0),
            ("typed, the cursor at its start", &["❯ half a line"], 2, 0),
            ("a command", &["❯ /resume"], 9, 0),
            ("spaces", &["❯    "], 5, 0),
            ("pasted", &["❯ [Pasted text #1 +19 lines]"], 2, 0),
            ("a second line", &["❯ ", "  second"], 8, 1),
            ("a second line, the cursor in the first", &["❯ ", "  second"], 2, 0),
            ("a shell command", &["! "], 2, 0),
            ("a menu", &["❯ 1. Yes", "  2. No"], 2, 0),
        ] {
            assert!(!boxed(rows, cx, cy), "{what}");
        }
        assert!(!empty(&["❯ ", &rule], 2, 0), "nothing above");
        assert!(!empty(&[&rule, "❯ "], 2, 1), "nothing below");
        assert!(!empty(&["", "  ❯ a session", "    main"], 2, 1), "the list of /resume");
        assert!(!empty(&[&rule, "❯ ", &rule, "", "x"], 1, 4), "the cursor is elsewhere");
        assert!(!is_empty("", 2, 0) && !is_empty("", 2, u16::MAX));
    }

    /// Of a screen of 30 columns as `empty` makes it: whether words are left in the box.
    fn draft_of(rows: &[&str], cx: u16, cy: u16) -> Option<bool> {
        let mut e = Emu::new(30, 12);
        e.feed(rows.join("\r\n").as_bytes());
        e.feed(format!("\x1b[{};{}H", cy + 1, cx + 1).as_bytes());
        let p = e.page(0);
        draft(&p.text, p.cx, p.cy)
    }

    /// Half a line is somebody typing; an empty box is nobody; what is no such box cannot tell.
    #[test]
    fn a_draft_is_only_told_in_claude_codes_box() {
        let rule = "─".repeat(30);
        let boxed = |rows: &[&str], cx: u16, cy: u16| {
            let all: Vec<&str> = ["said", &rule].into_iter().chain(rows.iter().copied()).chain([&*rule, "", "  ⏵⏵ auto mode on"]).collect();
            draft_of(&all, cx, cy + 2)
        };
        assert_eq!(boxed(&["❯ "], 2, 0), Some(false));
        assert_eq!(boxed(&["❯ \x1b[2mTry \"fix typecheck errors\"\x1b[0m"], 2, 0), Some(false), "a suggestion");
        for (what, rows, cx, cy) in [
            ("typed", &["❯ half a line"][..], 13, 0),
            ("typed, the cursor at its start", &["❯ half a line"], 2, 0),
            ("a command", &["❯ /resume"], 9, 0),
            ("spaces", &["❯    "], 5, 0),
            ("pasted", &["❯ [Pasted text #1 +19 lines]"], 2, 0),
            ("a second line", &["❯ ", "  second"], 8, 1),
            ("a shell command", &["! ls"], 4, 0),
        ] {
            assert_eq!(boxed(rows, cx, cy), Some(true), "{what}");
        }
        // No box: a shell, another program, the list of /resume, the cursor out of the box.
        assert_eq!(draft_of(&["$ ls", "a b", "$ "], 2, 2), None);
        assert_eq!(draft_of(&["", "  ❯ a session", "    main"], 2, 1), None);
        assert_eq!(draft_of(&[&rule, "❯ x", &rule, "", "x"], 1, 4), None, "the cursor is elsewhere");
        assert_eq!(draft_of(&["❯ x", &rule], 3, 0), None, "nothing above");
        assert_eq!(draft_of(&[&rule, "❯ x"], 3, 1), None, "nothing below");
        assert_eq!(draft("", 0, 5), None);
    }
}
