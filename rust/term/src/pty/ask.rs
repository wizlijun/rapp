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
    /// Enter would press "Allow once".
    pub allow_focused: bool,
}

impl Ask {
    /// Whether `o` is the same question, if perhaps wrapped for another width.
    pub fn same(&self, o: &Ask) -> bool {
        self.kind == o.kind && self.options == o.options && self.flat() == o.flat()
    }

    /// Whether this may be the beginning of `o`, cut short by the box.
    pub fn begins(&self, o: &Ask) -> bool {
        !self.whole && self.kind == o.kind && self.options == o.options && o.flat().starts_with(&self.flat())
    }

    fn flat(&self) -> String {
        self.text.split_whitespace().collect()
    }
}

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

/// The box at the bottom of `lines` (a whole screen, colours kept) that is `cols` wide.
pub fn opencode(lines: &[String], cols: u16) -> Option<Seen> {
    let plain: Vec<String> = lines.iter().map(|l| crate::screen::strip_escapes(l).trim_end().to_string()).collect();
    let end = plain.iter().rposition(|l| !l.is_empty())?;
    // The rows behind the bar, down to the end of the screen. What the program itself shows in the box has the bar in
    // front as well, so nothing it shows can begin a box: the title is the first thing in there.
    let start = plain[..=end].iter().rposition(|l| !l.trim_start().starts_with(BAR)).map_or(0, |i| i + 1);
    let rows: Vec<&str> = plain[start..=end].iter().map(|l| l.trim_start().trim_start_matches(BAR)).collect();
    let title = rows.iter().position(|r| !r.trim().is_empty())?;
    if !drawn_to_its_edge(&lines[start + title]) {
        return None;
    }
    match rows[title].trim() {
        "△ Permission required" => permission(&rows, title, &lines[start..=end], cols >= MIN_SIZE.0 && lines.len() >= MIN_SIZE.1),
        "Questions" => question(&rows[title + 1..], usize::from(cols)),
        _ => None,
    }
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

fn permission(rows: &[&str], title: usize, raw: &[String], tried: bool) -> Option<Seen> {
    // The last such row: one that the command shows is above it.
    let buttons = rows.iter().rposition(|r| at(r).is_some())?;
    let content = rows.get(title + 1..buttons)?;
    let first = content.iter().position(|r| !r.trim().is_empty())?;
    let lead = content[first].trim_start();
    let (kind, text, whole) = if let Some(cmd) = lead.strip_prefix("$ ") {
        let mut text = cmd.to_string();
        for r in &content[first + 1..] {
            text.push('\n');
            text.push_str(r.strip_prefix("  ").unwrap_or(r));
        }
        ("command", text, content.len() < CUT + AROUND)
    } else {
        let file = lead.strip_prefix("→ Edit ")?;
        let rest = content[first + 1..].iter().take_while(|r| !r.trim().is_empty());
        let text = rest.fold(file.to_string(), |t, r| t + r.trim());
        let whole = !text.contains('…');
        ("edit", text, whole)
    };
    let (text, all) = clean(&text)?;
    let ask = Ask { kind: kind.into(), text, options: vec![], whole: whole && all && tried };
    Some(Seen { ask, allow_focused: allow_focused(&raw[buttons]) })
}

/// Where the buttons are in a row that has them, and nothing before them.
fn at(row: &str) -> Option<[usize; 3]> {
    let once = row.find(BUTTONS[0])?;
    let always = once + row[once..].find(BUTTONS[1])?;
    let reject = always + row[always..].find(BUTTONS[2])?;
    row[..once].trim().is_empty().then_some([once, always, reject])
}

/// The button with the focus has another background, and nothing else tells them apart.
fn allow_focused(raw: &str) -> bool {
    let colour = |b: &str| raw.find(b).and_then(|i| Some(&raw[raw[..i].rfind("\x1b[")?..i])).and_then(|s| s.split_once('m')).map(|s| s.0);
    let [once, always, reject] = BUTTONS.map(colour);
    once.is_some() && once != always && always.is_some() && always == reject
}

/// One question with one answer, sent as soon as it is picked. Several questions, several answers, or a list that is
/// not all there have no options to show.
fn question(rows: &[&str], cols: usize) -> Option<Seen> {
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
    Some(Seen { ask: Ask { kind: "question".into(), text, options, whole }, allow_focused: false })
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
    s.chars().map(|c| if c as u32 >= 0x1100 && !('─'..='▟').contains(&c) { 2 } else { 1 }).sum()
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
    fn an_edit_is_its_file() {
        let s = seen("edit-120").unwrap();
        assert_eq!((s.ask, s.allow_focused), (ask("edit", "note.txt", &[], true), true));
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
    fn what_cannot_be_seen_is_taken_out() {
        assert_eq!(opencode(&boxed(&["$ ls \u{202e}a\u{200b}b"]), 120).unwrap().ask.text, "ls ab");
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
    fn the_same_text_wrapped_elsewhere_is_the_same() {
        let a = ask("command", "git commit -m 'a b'", &[], true);
        assert!(a.same(&ask("command", "git commit\n-m 'a\nb'", &[], false)));
        assert!(!a.same(&ask("command", "git commit -m 'a c'", &[], true)));
        assert!(!a.same(&ask("edit", "git commit -m 'a b'", &[], true)));
    }
}
