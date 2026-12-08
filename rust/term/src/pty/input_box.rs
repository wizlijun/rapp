//! Whether Claude Code's input box is on the screen with nothing in it. What was typed there and deleted, or a menu that
//! was left, changes no status, so only the screen can tell that nothing waits to be sent.
//!
//! Only what was seen with Claude Code 2.1.339 counts; anything else is no empty box.

const PROMPT: &str = "❯";
/// Where the first character goes.
const START: u16 = 2;
/// The line above the box may have a name in it, behind this.
const RULE: &str = "──";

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
}
