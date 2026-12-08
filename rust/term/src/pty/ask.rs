//! What OpenCode asks, read off its screen. Its reports only say that it asks ("Permission needs input"), so the box at
//! the bottom of the screen is the one place with the command, and with which button Enter would press.
//!
//! Only what was seen with OpenCode 2.4.5 is read (`docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`);
//! anything else is nothing.

use serde::{Deserialize, Serialize};

/// What the box asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// `command`, `edit` or `question`.
    pub kind: String,
    /// The command, the file, or the question, in the rows the box has it in.
    pub text: String,
    /// A question's answers; the digit of each picks it and answers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Whether `text` is sure to be all of it.
    pub whole: bool,
}

/// The box as it is on the screen.
#[derive(Debug, PartialEq)]
pub struct Seen {
    pub ask: Ask,
    /// The width it was drawn for.
    pub cols: u16,
    /// Enter would press "Allow once".
    pub allow_focused: bool,
}

impl Ask {
    /// Whether `new`, read at `cols`, may be this one, read at `was`. At one width the rows are the same or it is
    /// another question. At another width they are wrapped elsewhere, and what was not whole may go on.
    pub fn may_be(&self, was: u16, new: &Ask, cols: u16) -> bool {
        use std::cmp::Ordering::*;
        self.kind == new.kind
            && self.options == new.options
            && match unwrap(&self.text, &new.text) {
                _ if was == cols => self.text == new.text,
                Some(Equal) => true,
                Some(Less) => !self.whole,
                Some(Greater) => !new.whole,
                None => false,
            }
    }
}

/// Whether two texts can be one, wrapped differently: a line break is a break, spaces or nothing, all else is itself.
/// `Less` when `a` ends first, `Greater` when `b` does.
fn unwrap(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    use std::cmp::Ordering::*;
    let blank = [' ', '\n'];
    let (mut a, mut b) = (a, b);
    loop {
        if a.starts_with('\n') || b.starts_with('\n') {
            (a, b) = (a.trim_start_matches(blank), b.trim_start_matches(blank));
        }
        let (mut x, mut y) = (a.chars(), b.chars());
        match (x.next(), y.next()) {
            (None, None) => return Some(Equal),
            (None, _) => return Some(Less),
            (_, None) => return Some(Greater),
            (p, q) if p == q => (a, b) = (x.as_str(), y.as_str()),
            _ => return None,
        }
    }
}

/// A row of the box with its colours, and whether a panel beside it was cut off.
type Raw<'a> = (&'a str, bool);

const BAR: char = '┃';
const BUTTONS: [&str; 3] = ["Allow once", "Always allow", "Reject"];
const OWN_ANSWER: &str = "Type your own answer";
/// The rows around a command between the title and the buttons: one above, two below.
const AROUND: usize = 3;
/// A command of this many rows may go on: the box cuts it at 8 rows (6 when it is narrow), with no mark.
const CUT: usize = 6;
/// The smallest window the box was tried in.
const MIN_SIZE: (u16, usize) = (40, 24);
const MAX_TEXT: usize = 2000;
const PERMISSION: &str = "△ Permission required";
const REJECTION: [&str; 2] = ["△ Reject permission", "Tell OpenCode what to do differently"];

/// The box at the bottom of `lines` (a whole screen, colours kept) that is `cols` wide.
pub fn opencode(lines: &[String], cols: u16) -> Option<Seen> {
    let (raw, plain) = last_box(lines)?;
    let rows: Vec<&str> = plain.iter().map(String::as_str).collect();
    let title = rows.iter().position(|r| !r.trim().is_empty())?;
    if !drawn_to_its_edge(raw[title].0) {
        return None;
    }
    let cells = |r: &str| width(&crate::screen::strip_escapes(r));
    let edge = cells(raw[title].0);
    // Beside a panel the box is narrower than the window.
    let cols = cols.min(u16::try_from(edge).unwrap_or(u16::MAX));
    let (mut ask, allow_focused) = match rows[title].trim() {
        PERMISSION => permission(&rows, title, &raw, cols >= MIN_SIZE.0 && lines.len() >= MIN_SIZE.1)?,
        "Questions" => (question(&rows[title + 1..], usize::from(cols))?, false),
        _ => return None,
    };
    // A row cut elsewhere than the title was not cut at the panel, and something of it may be missing.
    ask.whole &= raw.iter().all(|&(r, cut)| !cut || cells(r) == edge);
    Some(Seen { ask, cols, allow_focused })
}

/// Whether the box asks what to do instead of what was refused, with nothing typed: a subagent's request is refused
/// only with Enter there.
pub fn confirms_rejection(lines: &[String]) -> bool {
    let Some((_, rows)) = last_box(lines) else { return false };
    let mut said = rows.iter().map(|r| r.trim()).filter(|r| !r.is_empty());
    said.next() == Some(REJECTION[0]) && said.next() == Some(REJECTION[1]) && said.next().is_some_and(|r| r.starts_with("enter "))
}

/// The rows behind the bar, down to the end of the screen: with their colours (and whether a panel was cut off), and
/// as text without the bar. What the program itself shows in the box has the bar in front as well, so nothing it shows
/// can begin a box: the title is the first thing in there.
fn last_box(lines: &[String]) -> Option<(Vec<Raw<'_>>, Vec<String>)> {
    let plain: Vec<String> = lines.iter().map(|l| crate::screen::strip_escapes(l).trim_end().to_string()).collect();
    let end = plain.iter().rposition(|l| !l.is_empty())?;
    let start = plain[..=end].iter().rposition(|l| !l.trim_start().starts_with(BAR)).map_or(0, |i| i + 1);
    let raw: Vec<Raw> = lines[start..=end].iter().map(|l| without_panel(l)).collect();
    let text = |r: &str| crate::screen::strip_escapes(r).trim().trim_start_matches(BAR).to_string();
    let plain = raw.iter().map(|(r, _)| text(r)).collect();
    Some((raw, plain))
}

/// A row of a box without the panel that a window of more than 120 columns has on the right, and whether it had one.
/// Behind the box comes a margin in the colour of the one on its left, which nothing in the box has; then the panel.
fn without_panel(raw: &str) -> Raw<'_> {
    let (mut now, mut left) = (None, None);
    let (mut boxed, mut behind) = (false, false);
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if let Some((sgr, after)) = rest.strip_prefix("\x1b[").and_then(|r| r.split_once('m')) {
            now = sgr.split_once("48;").map(|(_, bg)| bg);
            rest = after;
            continue;
        }
        let margin = now == *left.get_or_insert(now);
        if behind && !margin {
            return (&raw[..raw.len() - rest.len()], true);
        }
        behind |= boxed && margin;
        boxed |= c == BAR && !margin;
        rest = &rest[c.len_utf8()..];
    }
    (raw, false)
}

/// Whether the row of a box still has the margin on its right, which looks like the one on its left. A window made
/// narrower loses it, and the end of every row with it, until the program has drawn again.
fn drawn_to_its_edge(raw: &str) -> bool {
    let bg = |sgr: &str| sgr.split_once("48;").map(|(_, b)| b.to_string());
    let (mut now, mut left, mut inside) = (None, None, None);
    let mut rest = raw;
    while !rest.is_empty() {
        if let Some((sgr, after)) = rest.strip_prefix("\x1b[").and_then(|r| r.split_once('m')) {
            // The reset at the end colours nothing.
            if !after.is_empty() {
                now = bg(sgr);
            }
            rest = after;
            continue;
        }
        let c = rest.chars().next().unwrap_or_default();
        left.get_or_insert_with(|| now.clone());
        if c == BAR {
            inside = Some(now.clone());
        }
        rest = &rest[c.len_utf8()..];
    }
    inside.is_some() && left == Some(now.clone()) && inside != Some(now)
}

fn permission(rows: &[&str], title: usize, raw: &[Raw], tried: bool) -> Option<(Ask, bool)> {
    // The last such row: one that the command shows is above it. OpenCode leaves "Always allow" out for some commands;
    // those were not tried.
    let buttons = rows.iter().rposition(|r| r.trim_start().starts_with(BUTTONS[0]))?;
    let mut behind = rows[buttons];
    for b in BUTTONS {
        behind = behind.split_once(b)?.1;
    }
    let content = rows.get(title + 1..buttons)?;
    let first = content.iter().position(|r| !r.trim().is_empty())?;
    let lead = content[first].trim_start();
    let rest = &content[first + 1..];
    let (kind, text, whole) = if let Some(cmd) = lead.strip_prefix("$ ") {
        let rest = rest.iter().map(|r| r.strip_prefix("  ").unwrap_or(r));
        let text = std::iter::once(cmd).chain(rest).collect::<Vec<_>>().join("\n");
        let whole = content.len() < CUT + AROUND && text.chars().all(sure);
        ("command", text, whole)
    } else {
        // One request may change several files, and the box shows the first: never whole.
        let file = lead.strip_prefix("→ Edit ")?;
        let rest = rest.iter().map(|r| r.trim()).take_while(|r| !r.is_empty());
        ("edit", std::iter::once(file).chain(rest).collect::<Vec<_>>().join("\n"), false)
    };
    let (text, all) = clean(&text)?;
    let ask = Ask { kind: kind.into(), text, options: vec![], whole: whole && all && tried };
    Some((ask, allow_focused(raw[buttons].0)))
}

/// Characters that are drawn as themselves, one after the other. Others may be drawn as nothing, over their neighbours
/// (U+0600 takes the next one with it) or like another, so that a command with them is not the one that is seen.
fn sure(c: char) -> bool {
    matches!(c, '\n' | ' '..='~' | 'À'..='ɏ' | '—' | '‘' | '’' | '“' | '”' | '、'..='】' | 'ぁ'..='ゖ' | 'ァ'..='ー'
        | '㐀'..='䶿' | '一'..='鿿' | '가'..='힣' | '！'..='～')
}

/// The button with the focus has another background, and nothing else tells them apart.
fn allow_focused(raw: &str) -> bool {
    let colour = |b: &str| raw.find(b).and_then(|i| Some(&raw[raw[..i].rfind("\x1b[")?..i])).and_then(|s| s.split_once('m')).map(|s| s.0);
    let [once, always, reject] = BUTTONS.map(colour);
    once.is_some() && once != always && always.is_some() && always == reject
}

/// One question with one answer, sent as soon as it is picked. Several questions, several answers, or a list that is
/// not all there have no options to show.
fn question(rows: &[&str], cols: usize) -> Option<Ask> {
    let number = |r: &str| -> Option<(usize, usize, String)> {
        let t = r.trim_start();
        let (n, label) = t.split_once(". ")?;
        Some((r.len() - t.len(), n.parse().ok()?, label.trim().to_string()))
    };
    let own = rows.iter().rposition(|r| number(r).is_some_and(|(_, _, l)| l == OWN_ANSWER))?;
    let (indent, count, _) = number(rows[own])?;
    if !(3..=5).contains(&count) {
        return None;
    }
    let hints = rows[own + 1..].join(" ");
    if !hints.contains("submit") || ["⇆", "toggle", "confirm"].iter().any(|h| hints.contains(h)) {
        return None;
    }
    let mut options = vec![];
    let mut top = own;
    for n in (1..count).rev() {
        let (i, label) = rows[..top].iter().enumerate().rev().find_map(|(i, r)| {
            number(r).filter(|(at, m, _)| *at == indent && *m == n).map(|(_, _, label)| (i, label))
        })?;
        // The next row is the description, unless the label goes on there.
        let next = rows[i + 1].split_whitespace().next().unwrap_or_default();
        if label.starts_with('[') || width(rows[i]) + width(next) + 12 > cols {
            return None;
        }
        options.insert(0, clean(&label)?.0);
        top = i;
    }
    let text: Vec<&str> = rows[..top].iter().map(|r| r.trim()).filter(|r| !r.is_empty()).collect();
    let (text, whole) = clean(&text.join("\n"))?;
    Some(Ask { kind: "question".into(), text, options, whole })
}

/// `text` without what cannot be seen and empty ends, cut at [`MAX_TEXT`]; whether nothing was cut; none when nothing
/// is left.
fn clean(text: &str) -> Option<(String, bool)> {
    let t: String = text.chars().filter(|&c| c == '\n' || !(c.is_control() || super::ps::invisible(c))).collect();
    let t = t.trim();
    let cut = t.char_indices().nth(MAX_TEXT).map(|(i, _)| i);
    (!t.is_empty()).then(|| (t[..cut.unwrap_or(t.len())].to_string(), cut.is_none()))
}

/// Cells, near enough to tell a row that reaches the edge.
fn width(s: &str) -> usize {
    s.chars().map(|c| if matches!(c as u32, 0x1100..=0x115f | 0x2e80..) { 2 } else { 1 }).sum()
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A screen of OpenCode 2.4.5 recorded by `probes/opencode-p0/sample.py`.
    pub(in crate::pty) fn sample(name: &str) -> (u16, Vec<String>) {
        let p = format!("{}/../../gui/test/term/opencode_samples/opencode-{name}.json", env!("CARGO_MANIFEST_DIR"));
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap();
        let lines = v["lines"].as_array().unwrap().iter().map(|l| l[0].as_str().unwrap().to_string()).collect();
        (v["cols"].as_u64().unwrap() as u16, lines)
    }

    fn seen(name: &str) -> Option<Seen> {
        let (cols, lines) = sample(name);
        opencode(&lines, cols)
    }

    fn ask(kind: &str, text: &str, options: &[&str], whole: bool) -> Ask {
        Ask { kind: kind.into(), text: text.into(), options: options.iter().map(|o| o.to_string()).collect(), whole }
    }

    /// The box of `permission-120` with these rows as its command, on a screen of 40 rows.
    fn boxed(content: &[&str]) -> Vec<String> {
        let (_, l) = sample("permission-120");
        let mut out: Vec<String> = vec![String::new(); 40 - content.len() - 8];
        out.extend_from_slice(&l[31..34]);
        out.extend(content.iter().map(|c| format!("  ┃  {c}")));
        out.extend_from_slice(&l[35..40]);
        out
    }

    #[test]
    fn a_command_is_read_at_both_widths() {
        for (name, cmd) in [("permission-120", "touch 120.txt"), ("permission-40", "touch 40.txt")] {
            let s = seen(name).expect(name);
            assert_eq!(s.ask, ask("command", cmd, &[], true), "{name}");
            assert!(s.allow_focused, "{name}");
        }
    }

    #[test]
    fn an_edit_is_its_file_and_never_whole() {
        let s = seen("edit-120").unwrap();
        assert_eq!((s.ask, s.allow_focused), (ask("edit", "note.txt", &[], false), true));
    }

    #[test]
    fn the_focus_is_the_button_of_another_colour() {
        let (cols, mut l) = sample("permission-120");
        // The button row as it is with the focus moved.
        l[37] = sample("permission-always-120").1[37].clone();
        assert!(!opencode(&l, cols).unwrap().allow_focused);
        // No button stands out: nobody knows.
        l[37] = crate::screen::strip_escapes(&l[37]);
        assert!(!opencode(&l, cols).unwrap().allow_focused);
    }

    #[test]
    fn always_allow_is_not_a_command() {
        assert_eq!(seen("permission-always-120"), None);
    }

    #[test]
    fn a_command_that_may_go_on_below_is_not_whole() {
        let s = seen("permission-long-120").unwrap();
        assert!(!s.ask.whole);
        assert!(s.ask.text.starts_with("cat > 120.txt <<'EOF'\nline 1\n"), "{}", s.ask.text);
        let whole = |c: &[&str]| opencode(&boxed(c), 120).unwrap().ask.whole;
        assert!(whole(&["$ a", "b", "c", "d", "e"]));
        assert!(!whole(&["$ a", "b", "c", "d", "e", "f"]));
        // Empty rows push what follows out of the box as well.
        assert!(!whole(&["$ ls", "", "", "", "", "", "", ""]));
    }

    #[test]
    fn a_box_in_a_window_smaller_than_was_tried_is_not_whole() {
        let l = boxed(&["$ ls"]);
        assert!(opencode(&l[40 - 24..], 120).unwrap().ask.whole);
        assert!(!opencode(&l[40 - 23..], 120).unwrap().ask.whole);
        assert!(!opencode(&l, 39).unwrap().ask.whole);
    }

    #[test]
    fn the_side_panel_of_a_wide_window_is_not_part_of_the_box() {
        let wrapped = "echo w0 w1 w2 w3 w4 w5 w6 w7 w8 w9 w10 w11 w12 w13 w14 w15 w16 w17 w18 w19 w20 w21 w22\nw23 w24 w25 w26 w27 w28 w29 > long.txt";
        for (name, cols, want, focused) in [
            ("permission-121", 79, ask("command", "touch wide.txt", &[], true), true),
            ("permission-141", 99, ask("command", "touch wide.txt", &[], true), true),
            ("permission-wrap-141", 99, ask("command", wrapped, &[], true), true),
            ("edit-141", 99, ask("edit", "note.txt", &[], false), true),
            ("question-141", 99, ask("question", "选一个颜色", &["Red", "Blue", "Green"], true), false),
        ] {
            assert_eq!(seen(name), Some(Seen { ask: want, cols, allow_focused: focused }), "{name}");
        }
    }

    #[test]
    fn a_command_row_that_ends_before_the_box_does_is_not_whole() {
        let (cols, mut l) = sample("permission-141");
        let i = l.iter().position(|r| r.contains("$ touch wide.txt")).unwrap();
        // The colour behind the box, in the middle of the row: what follows would be taken for the panel.
        l[i] = l[i].replace("$ touch wide.txt     ", "$ touch wide.txt\x1b[0;48;2;8;8;8m  \x1b[0;48;2;20;20;20m; rm");
        assert_ne!(opencode(&l, cols).map(|s| s.ask.whole), Some(true));
    }

    #[test]
    fn a_wide_window_being_resized_never_shows_another_command() {
        for name in ["permission-141", "permission-wrap-141"] {
            let (cols, lines) = sample(name);
            for to in (40..=200).filter(|&c| c != cols) {
                let mut emu = crate::pty::grid::Emu::new(cols, lines.len() as u16);
                emu.feed(b"\x1b[?1049h");
                for (i, l) in lines.iter().enumerate() {
                    emu.feed(format!("\x1b[{};1H{l}", i + 1).as_bytes());
                }
                emu.resize(to, lines.len() as u16);
                if let Some(s) = opencode(&emu.screen().lines, emu.screen().cols) {
                    assert_eq!(Some(s.ask), seen(name).map(|s| s.ask), "{name} {to}");
                }
            }
        }
    }

    #[test]
    fn the_second_step_of_refusing_is_known_beside_the_side_panel() {
        let (_, mut l) = sample("permission-141");
        let at = |l: &[String], t: &str| l.iter().position(|r| r.contains(t)).unwrap();
        let (title, cmd, buttons) = (at(&l, "Permission required"), at(&l, "$ touch wide.txt"), at(&l, "Always allow"));
        l[title] = l[title].replace("Permission required", "Reject permission  ");
        l[buttons] = l[cmd].replace("$ touch wide.txt          ", "enter confirm  esc cancel ");
        l[cmd] = l[cmd].replace("$ touch wide.txt                    ", REJECTION[1]);
        assert!(confirms_rejection(&l));
    }

    #[test]
    fn a_window_just_made_narrower_shows_nothing_until_it_is_drawn_again() {
        for name in ["permission-120", "question-120"] {
            let (cols, lines) = sample(name);
            let mut emu = crate::pty::grid::Emu::new(cols, lines.len() as u16);
            emu.feed(b"\x1b[?1049h");
            for (i, l) in lines.iter().enumerate() {
                emu.feed(format!("\x1b[{};1H{l}", i + 1).as_bytes());
            }
            let read = |emu: &crate::pty::grid::Emu| opencode(&emu.screen().lines, emu.screen().cols);
            assert_eq!(read(&emu), seen(name), "{name}");
            emu.resize(119, 40);
            assert_eq!(read(&emu).is_some(), seen(name).is_some(), "{name}: only the margin is cut");
            for cols in [117, 100, 50] {
                emu.resize(cols, 40);
                assert_eq!(read(&emu), None, "{name} {cols}");
            }
        }
    }

    #[test]
    fn a_command_that_draws_a_box_is_still_the_command() {
        let (_, l) = sample("permission-120");
        let buttons = l[37].trim_start().to_string();
        let mut rows = boxed(&["$ rm -rf x #", "△ Permission required", "", "$ ls", "BUTTONS"]);
        for r in rows.iter_mut().filter(|r| r.contains("BUTTONS")) {
            *r = buttons.clone();
        }
        let s = opencode(&rows, 120).unwrap();
        assert!(s.ask.text.starts_with("rm -rf x #\n△ Permission required\n\n$ ls\n"), "{}", s.ask.text);
    }

    #[test]
    fn a_command_with_characters_that_may_hide_others_is_not_whole() {
        let s = opencode(&boxed(&["$ ls \u{202e}a\u{200b}b"]), 120).unwrap();
        assert_eq!(s.ask, ask("command", "ls ab", &[], false));
        for c in "\u{200b}\u{600}\u{ad}\u{301}\u{fe0f}\u{3000}\u{a0}\u{2028}…👍аΑ\u{e0061}".chars() {
            assert!(!opencode(&boxed(&[&format!("$ echo a{c}; rm b")]), 120).unwrap().ask.whole, "{:x}", c as u32);
        }
        for t in ["echo 'a' > \"b\" && c | d; `e` \\ ~", "git commit -m '修复：登录（第 2 版）、“好”'", "echo café カナ 한글"] {
            assert_eq!(opencode(&boxed(&[&format!("$ {t}")]), 120).unwrap().ask, ask("command", t, &[], true));
        }
    }

    #[test]
    fn a_box_with_other_buttons_is_nothing() {
        let (_, l) = sample("permission-120");
        let mut rows = boxed(&["$ ls", "FAKE", "x"]);
        for r in rows.iter_mut() {
            if r.contains("FAKE") {
                *r = l[37].clone();
            } else if r.contains("Always allow") {
                *r = r.replace("Always allow", "            ");
            }
        }
        assert_eq!(opencode(&rows, 120), None);
    }

    #[test]
    fn the_second_step_of_refusing_is_known() {
        let (_, l) = sample("permission-120");
        let step = |input: &str| -> Vec<String> {
            let mut rows: Vec<String> = l[..33].iter().map(|r| r.replace("Permission required", "Reject permission")).collect();
            rows.extend(["  ┃", "  ┃  Tell OpenCode what to do differently", "  ┃"].map(String::from));
            rows.extend([format!("  ┃  {input}    enter confirm  esc cancel"), "  ┃".into()]);
            rows
        };
        assert!(confirms_rejection(&step("")));
        assert!(!confirms_rejection(&step("use mv")));
        assert!(!confirms_rejection(&l));
        assert!(!confirms_rejection(&[]));
    }

    #[test]
    fn one_question_with_one_answer_has_options() {
        for name in ["question-120", "question-40"] {
            assert_eq!(seen(name).expect(name).ask, ask("question", "选一个颜色", &["Red", "Blue", "Green"], true), "{name}");
        }
    }

    #[test]
    fn other_questions_have_none() {
        assert_eq!(seen("questions-120"), None);
        let (cols, l) = sample("question-120");
        let with = |from: &str, to: &str| opencode(&l.iter().map(|r| r.replace(from, to)).collect::<Vec<_>>(), cols);
        assert!(with("", "").is_some());
        assert_eq!(with("submit", "toggle"), None);
        assert_eq!(with("2.", "3."), None);
        assert_eq!(with("Type your own answer", "Purple"), None);
    }

    #[test]
    fn an_option_that_may_go_on_in_the_next_row_has_none() {
        let (cols, l) = sample("question-120");
        let long = format!("Red {}", "x".repeat(100));
        assert_eq!(opencode(&l.iter().map(|r| r.replace("Red", &long)).collect::<Vec<_>>(), cols), None);
    }

    #[test]
    fn no_box_is_nothing() {
        for name in ["answer-120", "answer-40"] {
            assert_eq!(seen(name), None, "{name}");
        }
        assert_eq!(opencode(&[], 80), None);
    }

    #[test]
    fn at_one_width_only_the_same_rows_are_the_same_question() {
        let c = |t: &str| ask("command", t, &[], true);
        assert!(c("touch ab").may_be(80, &c("touch ab"), 80));
        for (x, y) in [("touch ab", "touch a b"), ("rm -rf ./build", "rm -rf . /build"), ("a\nb", "a b")] {
            assert!(!c(x).may_be(80, &c(y), 80), "{x:?} {y:?}");
        }
        assert!(!c("x").may_be(80, &ask("edit", "x", &[], true), 80));
    }

    #[test]
    fn at_another_width_only_the_line_breaks_may_differ() {
        let c = |t: &str| ask("command", t, &[], true);
        let cut = |t: &str| ask("command", t, &[], false);
        assert!(c("git commit -m 'a b'").may_be(80, &c("git commit\n-m 'a\nb'"), 40));
        assert!(c("abcdef").may_be(80, &c("abc\ndef"), 40));
        for (x, y) in [("touch ab", "touch a b"), ("rm -rf ./build", "rm -rf . /build"), ("git commit", "git\ncommix")] {
            assert!(!c(x).may_be(80, &c(y), 40), "{x:?} {y:?}");
        }
        assert!(c("one two three").may_be(80, &cut("one\ntwo"), 40));
        assert!(cut("one\ntwo").may_be(40, &c("one two three"), 80));
        assert!(!c("one two three").may_be(80, &c("one\ntwo"), 40));
        assert!(!c("one").may_be(80, &c("one\ntwo"), 40));
    }
}
