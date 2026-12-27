//! What OpenCode asks, read off its screen. Its reports only say that it asks ("Permission needs input"), so the box at
//! the bottom of the screen is the one place with the command, and with which button Enter would press.
//!
//! Only what was seen with OpenCode 2.4.5 is read (`docs/superpowers/measurements/2026-12-08-rapp-opencode-p0.md`);
//! anything else is nothing.

use serde::{Deserialize, Serialize};

/// What the box asks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Ask {
    /// `command`, `edit`, `question`, or `scope`: what "Always allow" would allow from now on, a pattern a row.
    pub kind: String,
    /// The command, the file, or the question, in the rows the box has it in.
    pub text: String,
    /// A question's answers; the digit of each picks it and answers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Whether `text` is sure to be all of it.
    pub whole: bool,
    /// The buttons of a request, in the words and the order of the box.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<String>,
    /// Of a `scope`: the command it is about, as it was read before. The screen alone does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<String>,
}

/// The box as it is on the screen.
#[derive(Debug, PartialEq)]
pub struct Seen {
    pub ask: Ask,
    /// The width it was drawn for.
    pub cols: u16,
    /// The button that Enter would press.
    pub focus: Option<usize>,
}

impl Ask {
    /// Whether `new`, read at `cols`, may be this one, read at `was`. At one width the rows are the same or it is
    /// another question. At another width they are wrapped elsewhere, and what was not whole may go on.
    pub fn may_be(&self, was: u16, new: &Ask, cols: u16) -> bool {
        use std::cmp::Ordering::*;
        self.kind == new.kind
            && self.options == new.options
            && self.buttons == new.buttons
            && match unwrap(&self.text, &new.text) {
                _ if was == cols => self.text == new.text,
                Some(Equal) => true,
                Some(Less) => !self.whole,
                Some(Greater) => !new.whole,
                None => false,
            }
    }

    pub fn is_scope(&self) -> bool {
        self.kind == "scope"
    }

    /// Whether every pattern of `scope` begins with words of this command, so that it can be about it. A row may have
    /// been wrapped between words or inside one.
    pub fn covered_by(&self, scope: &Ask) -> bool {
        let part = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
        let texts = [self.text.replace('\n', " "), self.text.replace('\n', "")];
        let has = |text: &str, words: &str| {
            text.match_indices(words).any(|(i, _)| {
                !text[..i].chars().next_back().is_some_and(part) && !text[i + words.len()..].chars().next().is_some_and(part)
            })
        };
        self.kind == "command"
            && scope.text.lines().all(|p| {
                let words = p.trim_end_matches('*').trim();
                !words.is_empty() && texts.iter().any(|t| has(t, words))
            })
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

/// What Gemini CLI (0.74.1) asks, read off its screen: its title says only that it waits
/// (`docs/superpowers/specs/2026-12-27-rapp-gemini-cli-design.md` §2). The box is the last thing on the screen while it
/// waits, framed with round corners:
///
/// ```text
/// ╭────────────────────────────────╮
/// │ ? Shell  touch a.txt           │   the tool, then what the model said of it
/// │ ╭────────────────────────────╮ │
/// │ │ touch a.txt                │ │   the command, wrapped; the rows that do not fit are left out, frame and all
/// │ ╰────────────────────────────╯ │
/// │ Allow execution of [Shell]?    │
/// │                                │
/// │ ● 1. Allow once                │   its options, by digit; `●` is where Enter is
/// │   2. Allow for this session    │
/// │   3. No, suggest changes (esc) │
/// ╰────────────────────────────────╯
/// ```
///
/// A command (`Allow execution of`) reads as `command`, whole only with the frame under it and at most [`CUT`] rows; a
/// change to a file (`Apply this change?`) as `edit`, with what the title says of it; the `Answer Questions` box of one
/// question as `question`. Anything else is nothing.
pub fn gemini(lines: &[String], cols: u16) -> Option<Seen> {
    let plain: Vec<String> = lines.iter().map(|l| crate::screen::strip_escapes(l).trim_end().to_string()).collect();
    let end = plain.iter().rposition(|l| !l.trim().is_empty())?;
    let edge = width(&plain[end]);
    let framed = |r: &str, a: char, b: char| r.starts_with(a) && r.ends_with(b) && width(r) == edge;
    if edge < 10 || !framed(&plain[end], '╰', '╯') {
        return None;
    }
    let top = plain[..end].iter().rposition(|r| !framed(r, '│', '│'))?;
    if !framed(&plain[top], '╭', '╮') {
        return None;
    }
    // Inside the frame, without the one space on each side.
    let rows: Vec<&str> = plain[top + 1..end].iter().map(|r| r.trim_start_matches('│').trim_end_matches('│')).map(|r| r.strip_prefix(' ').unwrap_or(r).trim_end()).collect();
    let mut said = rows.iter().enumerate().filter(|(_, r)| !r.is_empty());
    let (head_at, head) = said.next()?;
    if *head == GEMINI_QUESTIONS {
        return Some(Seen { ask: gemini_question(&rows[head_at + 1..], usize::from(cols))?, cols, focus: None });
    }
    let title = head.strip_prefix("? ")?;
    let (tool, about) = title.split_once("  ").map_or((title, ""), |(t, a)| (t.trim(), a.trim()));
    let first = rows.iter().position(|r| gemini_option(r).is_some_and(|(n, _, _)| n == 1))?;
    let mut buttons = vec![];
    let mut focus = None;
    for (i, r) in rows[first..].iter().enumerate() {
        let (n, focused, label) = gemini_option(r)?;
        if n != i + 1 {
            return None;
        }
        if focused {
            focus = Some(i);
        }
        buttons.push(label);
    }
    if buttons.first().map(String::as_str) != Some(ALLOW_ONCE) {
        return None;
    }
    let asks = rows[..first].iter().rposition(|r| !r.is_empty() && !r.starts_with("Redirection detected"))?;
    let ask = match rows[asks] {
        q if q.starts_with(GEMINI_RUN) && tool == "Shell" => {
            let (text, whole) = gemini_command(&rows[head_at + 1..asks])?;
            Ask { kind: "command".into(), text, options: vec![], whole, buttons, of: None }
        }
        GEMINI_EDIT => Ask { kind: "edit".into(), text: clean(if about.is_empty() { tool } else { about })?.0, options: vec![], whole: false, buttons, of: None },
        _ => return None,
    };
    Some(Seen { ask, cols, focus })
}

const GEMINI_QUESTIONS: &str = "Answer Questions";
const GEMINI_RUN: &str = "Allow execution of";
const GEMINI_EDIT: &str = "Apply this change?";
const GEMINI_FOCUS: char = '●';

/// A row of Gemini CLI's options, `● 1. Allow once` or `  2. …`: its number, whether Enter is on it, and its words.
fn gemini_option(row: &str) -> Option<(usize, bool, String)> {
    let focused = row.starts_with(GEMINI_FOCUS);
    // The mark's column, then a space.
    let rest = if focused { row.strip_prefix(GEMINI_FOCUS)? } else { row.strip_prefix(' ')? };
    let (n, label) = rest.strip_prefix(' ')?.split_once(". ")?;
    let label = label.trim();
    (!n.is_empty() && n.len() <= 2 && n.bytes().all(|b| b.is_ascii_digit()) && !label.is_empty()).then(|| (n.parse().ok().unwrap_or(0), focused, label.to_string()))
}

/// The command in the inner frame of Gemini CLI's box (`rows`: those between its title and what it asks), and whether all
/// of it is there: the frame closed under it, no more than [`CUT`] rows, and only characters drawn as themselves.
fn gemini_command(rows: &[&str]) -> Option<(String, bool)> {
    let open = rows.iter().position(|r| r.starts_with('╭') && r.ends_with('╮'))?;
    let inner = |r: &str| r.strip_prefix('│').and_then(|r| r.strip_suffix('│')).map(|r| r.trim().to_string());
    let mut text = vec![];
    let mut closed = false;
    for r in &rows[open + 1..] {
        if r.starts_with('╰') && r.ends_with('╯') {
            closed = true;
            break;
        }
        text.push(inner(r)?);
    }
    while text.last().is_some_and(|r| r.is_empty()) {
        text.pop();
    }
    let joined = text.join("\n");
    let (cleaned, all) = clean(&joined)?;
    let whole = closed && all && text.len() <= CUT && joined == cleaned && cleaned.chars().all(sure);
    Some((cleaned, whole))
}

/// Gemini CLI's `Answer Questions` box (`rows`: those under its title): one question, its options numbered from 1 with
/// what each means under it, between `▲` and `▼`, and `Enter to select` under them. Anything else is nothing.
fn gemini_question(rows: &[&str], cols: usize) -> Option<Ask> {
    let up = rows.iter().position(|r| *r == "▲")?;
    let down = rows.iter().position(|r| *r == "▼").filter(|&d| d > up)?;
    if !rows[down + 1..].iter().any(|r| r.starts_with("Enter to select")) {
        return None;
    }
    let question: Vec<&str> = rows[..up].iter().map(|r| r.trim()).filter(|r| !r.is_empty()).collect();
    let mut options = vec![];
    for r in &rows[up + 1..down] {
        match gemini_option(r) {
            Some((n, _, label)) if n == options.len() + 1 && !label.starts_with('[') => options.push(clean(&label)?.0),
            Some(_) => return None,
            // What an option means: under it, further in.
            None if r.starts_with("      ") || r.is_empty() => {}
            None => return None,
        }
    }
    if options.len() < 2 || question.is_empty() {
        return None;
    }
    let (text, all) = clean(&question.join("\n"))?;
    let whole = all && question.iter().all(|r| width(r) + 4 < cols);
    Some(Ask { kind: "question".into(), text, options, whole, buttons: vec![], of: None })
}

/// A row of the box with its colours, and whether a panel beside it was cut off.
type Raw<'a> = (&'a str, bool);

const BAR: char = '┃';
/// The first button of every box, the one that shows first what it would allow, and the last.
pub const ALLOW_ONCE: &str = "Allow once";
pub const ALWAYS_ALLOW: &str = "Always allow";
pub const REJECT: &str = "Reject";
const OWN_ANSWER: &str = "Type your own answer";
/// The rows around a command between the title and the buttons: one above, two below.
const AROUND: usize = 3;
/// A command of this many rows may go on: the box cuts it at 8 rows (6 when it is narrow), with no mark.
const CUT: usize = 6;
/// What is said above the patterns, and the rows between title and buttons that the box has at most: 9 when it is
/// narrow, else 11. With as many, patterns may be missing; 10 are only in a box that could have more.
const SCOPE: &str = "This will always allow the following patterns for this project.";
const FULL: [usize; 2] = [CUT + AROUND, CUT + 2 + AROUND];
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
    let (mut ask, focus) = match rows[title].trim() {
        PERMISSION => permission(&rows, title, &raw, cols >= MIN_SIZE.0 && lines.len() >= MIN_SIZE.1)?,
        "Questions" => (question(&rows[title + 1..], usize::from(cols))?, None),
        _ => return None,
    };
    // A row cut elsewhere than the title was not cut at the panel, and something of it may be missing.
    ask.whole &= raw.iter().all(|&(r, cut)| !cut || cells(r) == edge);
    Some(Seen { ask, cols, focus })
}

/// Whether the box is a request with its buttons, and nothing in it that [`opencode`] reads.
pub fn unread(lines: &[String]) -> bool {
    let Some((raw, rows)) = last_box(lines) else { return false };
    let title = rows.iter().position(|r| !r.trim().is_empty()).filter(|&i| rows[i].trim() == PERMISSION && drawn_to_its_edge(raw[i].0));
    let row = rows.iter().rposition(|r| r.trim_start().starts_with(ALLOW_ONCE));
    let focused = row.is_some_and(|i| buttons(&rows[i]).is_some_and(|b| focus(raw[i].0, &b).is_some()));
    title.is_some() && focused && opencode(lines, u16::MAX).is_none()
}

/// Whether the box asks what to do instead of what was refused, with nothing typed: a subagent's request is refused
/// only with Enter there.
pub fn confirms_rejection(lines: &[String]) -> bool {
    let Some((_, rows)) = last_box(lines) else { return false };
    let mut said = rows.iter().map(|r| r.trim()).filter(|r| !r.is_empty());
    said.next() == Some(REJECTION[0]) && said.next() == Some(REJECTION[1]) && said.next().is_some_and(|r| r.starts_with("enter "))
}

/// Codex 0.172.0's request to run a command (measured 2026-12-09, `docs/superpowers/measurements/2026-12-09-rapp-exec-permission-keys.md`):
/// its report says only that it asks, so the command is read off the screen. The request is the last thing on it:
///
/// ```text
///   Would you like to run the following command?
///   Environment: local
///   Reason: …
///   $ touch a.txt
/// › 1. Yes, proceed (y)
///   2. Yes, and don't ask again for commands that start with `touch a.txt` (p)
///   3. No, and tell Codex what to do differently (esc)
///   Press enter to confirm or esc to cancel
/// ```
///
/// The command is the rows from the first one that begins with `$ ` down to the options; it is whole only as one row
/// short of the edge. Anything else Codex asks (edits, the network) is not read.
pub fn codex(lines: &[String], cols: u16) -> Option<Seen> {
    let plain: Vec<String> = lines.iter().map(|l| crate::screen::strip_escapes(l).trim_end().to_string()).collect();
    let end = plain.iter().rposition(|l| !l.trim().is_empty())?;
    if plain[end].trim() != CODEX_END {
        return None;
    }
    let option = |r: &str| r.trim_start().trim_start_matches(CODEX_FOCUS).trim_start().to_string();
    let yes = plain[..end].iter().rposition(|r| option(r) == CODEX_YES)?;
    let title = plain[..yes].iter().rposition(|r| r.trim() == CODEX_TITLE)?;
    let first = (title + 1..yes).find(|&i| plain[i].trim_start().starts_with("$ "))?;
    let mut rows: Vec<&str> = plain[first..yes].iter().map(|r| r.trim()).collect();
    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
    let text = rows.join("\n");
    let text = text.strip_prefix("$ ").unwrap_or(&text).trim().to_string();
    if text.is_empty() || text.len() > MAX_TEXT {
        return None;
    }
    let whole = rows.len() == 1 && width(&plain[first]) < usize::from(cols) && !text.ends_with('…');
    Some(Seen { ask: Ask { kind: "command".into(), text, options: vec![], whole, buttons: vec![], of: None }, cols, focus: None })
}

const CODEX_TITLE: &str = "Would you like to run the following command?";
const CODEX_YES: &str = "1. Yes, proceed (y)";
const CODEX_END: &str = "Press enter to confirm or esc to cancel";
const CODEX_FOCUS: char = '›';

/// What dsh-tui (0.3.0-rc.3) asks, read off its screen. Its reports say `kind=question` for every box
/// (`docs/superpowers/specs/2026-12-18-rapp-dsh-tui-design.md` §3.1), so the box is the one place that tells a request
/// to run something from a question. The box is drawn inline at the bottom: the prompt row (`dsh> …`), a rule across
/// the window, the box, then the session row and the footer.
///
/// A request (`Approval required`) reads as `command`, with the command from the tool's card above the prompt row; a
/// question (`Question`) as `question`; a plan to approve (`Plan review`) as `plan`. Anything else is nothing.
pub fn dsh(lines: &[String], cols: u16) -> Option<Seen> {
    let plain: Vec<String> = lines.iter().map(|l| crate::screen::strip_escapes(l).trim_end().to_string()).collect();
    let rule = plain.iter().rposition(|l| l.chars().count() >= 20 && l.chars().all(|c| c == '─'))?;
    let prompt = rule.checked_sub(1)?;
    if !plain[prompt].starts_with(DSH_PROMPT) {
        return None;
    }
    let title = rule + 1;
    let head = plain.get(title)?.trim();
    let rows = &plain[title + 1..];
    let norm = |r: &str| r.split_whitespace().collect::<Vec<_>>().join(" ");
    // `Question`, with ` · ` and what it is about, and ` 1/2` when there are several.
    let progress = |r: &str| r.split_once('/').is_some_and(|(a, b)| [a, b].iter().all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())));
    let titled = |names: &[&str]| {
        names.iter().any(|n| head.strip_prefix(n).is_some_and(|r| r.is_empty() || r.starts_with(" · ") || r.strip_prefix(' ').is_some_and(progress)))
    };
    let ask = if DSH_APPROVAL.contains(&head) {
        let buttons = rows.iter().find_map(|r| DSH_BUTTONS.iter().find(|(row, _)| norm(r) == *row).map(|(_, b)| b))?;
        let (text, whole) = dsh_command(&plain[..prompt], cols)?;
        Ask { kind: "command".into(), text, options: vec![], whole, buttons: buttons.iter().map(|b| b.to_string()).collect(), of: None }
    } else if titled(&DSH_QUESTION) {
        let hint = rows.iter().position(|r| DSH_HINTS.contains(&r.trim()))?;
        let blank = rows[..hint].iter().position(|r| r.trim().is_empty())?;
        let text = rows[..blank].iter().map(|r| r.trim()).collect::<Vec<_>>().join("\n");
        // An option is ` ❯ x` or `   x`; what it says under it is dim, as is nothing else there.
        let raw = &lines[title + 1..];
        let options: Vec<String> = (blank + 1..hint)
            .filter(|&i| !rows[i].trim().is_empty())
            .filter(|&i| !raw[i].trim_start().starts_with("\x1b[0;2m"))
            .map(|i| rows[i].trim().trim_start_matches('❯').trim().to_string())
            .filter(|o| !DSH_OWN_ANSWER.contains(&o.as_str()))
            .collect();
        if text.is_empty() || text.len() > MAX_TEXT {
            return None;
        }
        let whole = rows[..blank].iter().all(|r| width(r) < usize::from(cols));
        Ask { kind: "question".into(), text, options, whole, buttons: vec![], of: None }
    } else if titled(&DSH_PLAN) {
        let text = rows.iter().take_while(|r| !r.trim().is_empty()).map(|r| r.trim()).collect::<Vec<_>>().join("\n");
        Ask { kind: "plan".into(), text: if text.is_empty() { head.to_string() } else { text }, options: vec![], whole: false, buttons: vec![], of: None }
    } else {
        return None;
    };
    Some(Seen { ask, cols, focus: None })
}

/// The command of the tool card that waits (`○ Tool / bash · …` and its `$ …` rows, then what it is for) at the end of
/// `above`; for another tool, its name and what the card says of it. Whether that is sure to be all of it.
fn dsh_command(above: &[String], cols: u16) -> Option<(String, bool)> {
    let card = above.iter().rposition(|r| r.starts_with(DSH_WAITING))?;
    let head = above[card].trim_start_matches(DSH_WAITING).trim();
    let tool = DSH_TOOL.iter().find_map(|t| head.strip_prefix(t))?;
    let (name, summary) = tool.split_once(" · ").unwrap_or((tool, ""));
    // A title of several lines may be drawn over, wrongly, by the rows after it: the command begins at the `$ `.
    let first = above[card + 1..].iter().position(|r| r.starts_with("  $ ")).map(|i| card + 1 + i);
    let rows: Vec<&str> = first.map(|f| above[f..].iter().map(String::as_str).collect()).unwrap_or_default();
    let Some(cmd) = rows.first().and_then(|r| r.strip_prefix("  $ ")) else {
        let text = if summary.is_empty() { name.trim().to_string() } else { format!("{} · {summary}", name.trim()) };
        return (!text.is_empty()).then_some((text, false));
    };
    let fits = |r: &str| width(r) < usize::from(cols);
    let (text, whole) = match rows.len() {
        // The command, maybe what it is for: one row, and the card's title says the same.
        1 | 2 => (cmd.trim().to_string(), fits(rows[0]) && summary == cmd.trim() && !summary.ends_with("...")),
        // Wrapped, or of several lines: the last row is what it is for.
        n => {
            let mut v = vec![cmd.trim()];
            v.extend(rows[1..n - 1].iter().map(|r| r.trim()));
            (v.join("\n"), false)
        }
    };
    (!text.is_empty() && text.len() <= MAX_TEXT).then_some((text, whole))
}

const DSH_PROMPT: &str = "dsh>";
const DSH_APPROVAL: [&str; 2] = ["Approval required", "需要审批"];
const DSH_QUESTION: [&str; 2] = ["Question", "问题"];
const DSH_PLAN: [&str; 2] = ["Plan review", "计划评审"];
/// The row of the request's keys, as words, and the buttons it has.
const DSH_BUTTONS: [(&str, [&str; 2]); 2] = [("[a] Allow once [r] Reject", ["Allow once", "Reject"]), ("[a] 允许一次 [r] 拒绝", ["允许一次", "拒绝"])];
/// The last row of a question's box: picking one, ticking several, or typing one's own.
const DSH_HINTS: [&str; 6] = [
    "↑/↓ move · Enter select · Esc cancel",
    "↑/↓ move · Space toggle · Enter confirm · Esc cancel",
    "Type an answer · Enter confirm · Esc back",
    "↑/↓ 移动 · Enter 选择 · Esc 取消",
    "↑/↓ 移动 · Space 切换 · Enter 确认 · Esc 取消",
    "输入答案 · Enter 确认 · Esc 返回",
];
const DSH_OWN_ANSWER: [&str; 2] = ["Other answer…", "其他答案…"];
/// A tool card that has not run yet, and how its title begins.
const DSH_WAITING: &str = "○ ";
const DSH_TOOL: [&str; 2] = ["Tool / ", "工具 / "];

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

fn permission(rows: &[&str], title: usize, raw: &[Raw], tried: bool) -> Option<(Ask, Option<usize>)> {
    // The last such row: one that the command shows is above it.
    let row = rows.iter().rposition(|r| r.trim_start().starts_with(ALLOW_ONCE))?;
    let buttons = buttons(rows[row])?;
    let focus = focus(raw[row].0, &buttons);
    let content = rows.get(title + 1..row)?;
    let first = content.iter().position(|r| !r.trim().is_empty());
    let lead = first.map_or("", |i| content[i].trim_start());
    let rest = first.map_or(&[][..], |i| &content[i + 1..]);
    let (kind, text, whole) = if let Some(cmd) = lead.strip_prefix("$ ") {
        let rest = rest.iter().map(|r| r.strip_prefix("  ").unwrap_or(r));
        let text = std::iter::once(cmd).chain(rest).collect::<Vec<_>>().join("\n");
        let whole = content.len() < CUT + AROUND && text.chars().all(sure);
        ("command", text, whole)
    } else if let Some(file) = lead.strip_prefix("→ Edit ") {
        // One request may change several files, and the box shows the first: never whole.
        let rest = rest.iter().map(|r| r.trim()).take_while(|r| !r.is_empty());
        ("edit", std::iter::once(file).chain(rest).collect::<Vec<_>>().join("\n"), false)
    } else {
        // Another button than the first and the last puts what it would allow in the place of the command.
        let on = focus.map(|f| buttons[f].as_str()).filter(|b| ![ALLOW_ONCE, REJECT].contains(b))?;
        let width = raw.get(title).map_or(0, |r| width(&crate::screen::strip_escapes(r.0)));
        let all = scope(content, width).filter(|t| on == ALWAYS_ALLOW && t.chars().all(sure));
        let some = || content.iter().filter_map(|r| r.trim().strip_prefix("- ")).collect::<Vec<_>>().join("\n");
        let whole = all.is_some();
        ("scope", all.unwrap_or_else(some), whole)
    };
    let (text, all) = match clean(&text) {
        None if kind == "scope" => (String::new(), false),
        t => t?,
    };
    let ask = Ask { kind: kind.into(), text, options: vec![], whole: whole && all && tried, buttons, of: None };
    Some((ask, focus))
}

/// The labels on the button row, up to "Reject"; the keys that are explained behind it are none.
fn buttons(row: &str) -> Option<Vec<String>> {
    let mut labels: Vec<String> = row.split("  ").map(|b| b.trim().to_string()).filter(|b| !b.is_empty()).collect();
    labels.truncate(labels.iter().position(|b| b == REJECT)? + 1);
    labels.iter().all(|b| b.chars().all(sure)).then_some(labels)
}

/// The one button with another background than the row has; nothing else tells them apart.
fn focus(raw: &str, buttons: &[String]) -> Option<usize> {
    // The row as text, and where in it each background begins.
    let (mut text, mut grounds) = (String::new(), vec![(0, None)]);
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        if let Some((sgr, after)) = rest.strip_prefix("\x1b[").and_then(|r| r.split_once('m')) {
            grounds.push((text.len(), sgr.split_once("48;").map(|(_, bg)| bg)));
            rest = after;
            continue;
        }
        text.push(c);
        rest = &rest[c.len_utf8()..];
    }
    let at = |i: usize| grounds.iter().rev().find(|(from, _)| *from <= i).and_then(|g| g.1);
    let mut from = text.find(BAR)? + BAR.len_utf8();
    let row = at(from);
    let mut on = vec![];
    for (i, b) in buttons.iter().enumerate() {
        let start = from + text[from..].find(b.as_str())?;
        from = start + b.len();
        if at(start) != row {
            on.push(i);
        }
    }
    (on.len() == 1).then(|| on[0])
}

/// The patterns that "Always allow" would allow, one a row, when they are sure to be all: the words, then each pattern
/// in a row of its own with one empty row in front, and two at the end. OpenCode leaves out rows that do not fit, and
/// what is left then has other gaps or fills the box.
fn scope(content: &[&str], cols: usize) -> Option<String> {
    let rows: Vec<&str> = content.iter().map(|r| r.trim()).collect();
    let rows = rows.strip_prefix(&[""])?.strip_suffix(&["", ""])?;
    let words = rows.iter().position(|r| r.is_empty())?;
    if FULL[0] == content.len() || content.len() >= FULL[1] || rows[..words].join(" ") != SCOPE {
        return None;
    }
    let patterns = rows[words..].chunks(2).map(|two| match two {
        ["", p] if width(p) + 12 <= cols => p.strip_prefix("- "),
        _ => None,
    });
    Some(patterns.collect::<Option<Vec<_>>>()?.join("\n"))
}

/// Characters that are drawn as themselves, one after the other. Others may be drawn as nothing, over their neighbours
/// (U+0600 takes the next one with it) or like another, so that a command with them is not the one that is seen.
fn sure(c: char) -> bool {
    matches!(c, '\n' | ' '..='~' | 'À'..='ɏ' | '—' | '‘' | '’' | '“' | '”' | '、'..='】' | 'ぁ'..='ゖ' | 'ァ'..='ー'
        | '㐀'..='䶿' | '一'..='鿿' | '가'..='힣' | '！'..='～')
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
    Some(Ask { kind: "question".into(), text, options, whole, buttons: vec![], of: None })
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

    /// Codex 0.172.0's request as it was on the screen (2026-12-09), above a few blank rows; `cmd` in place of the
    /// command's rows.
    fn codex_screen(cmd: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = ["• Running touch a.txt", "", "  Would you like to run the following command?", "", "  Environment: local", "", "  Reason: 沙箱阻止在当前工作目录创建 a.txt。是否允许提权运行 touch a.txt？", ""]
            .iter()
            .map(|s| s.to_string())
            .collect();
        v.extend(cmd.iter().map(|s| format!("  {s}")));
        v.extend(
            ["", "\x1b[36m› 1. Yes, proceed (y)\x1b[0m", "  2. Yes, and don't ask again for commands that start with `touch a.txt` (p)", "  3. No, and tell Codex what to do differently (esc)", "", "  Press enter to confirm or esc to cancel", "", ""]
                .iter()
                .map(|s| s.to_string()),
        );
        v
    }

    fn dsh_sample(name: &str) -> (u16, Vec<String>) {
        let p = format!("{}/../../gui/test/term/dsh_samples/dsh-{name}-120.json", env!("CARGO_MANIFEST_DIR"));
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap();
        let lines = v["lines"].as_array().unwrap().iter().map(|l| l[0].as_str().unwrap().to_string()).collect();
        (v["cols"].as_u64().unwrap() as u16, lines)
    }

    fn dsh_seen(name: &str) -> Option<Ask> {
        let (cols, lines) = dsh_sample(name);
        dsh(&lines, cols).map(|s| s.ask)
    }

    /// Replaces the row that is `from` (as text) with `to`.
    fn dsh_with(name: &str, from: &str, to: &str) -> Vec<String> {
        let (_, mut l) = dsh_sample(name);
        let i = l.iter().position(|r| crate::screen::strip_escapes(r).trim() == from).unwrap_or_else(|| panic!("{from}"));
        l[i] = to.to_string();
        l
    }

    #[test]
    fn dsh_reads_a_request_with_its_command() {
        let buttons = |b: [&str; 2]| b.map(String::from).to_vec();
        let en = dsh_seen("approval-en").unwrap();
        assert_eq!((en.kind.as_str(), en.text.as_str(), en.whole, en.buttons), ("command", "echo approval-probe", true, buttons(["Allow once", "Reject"])));
        let zh = dsh_seen("approval-zh").unwrap();
        assert_eq!((zh.kind.as_str(), zh.text.as_str(), zh.whole, zh.buttons), ("command", "echo approval-probe", true, buttons(["允许一次", "拒绝"])));
        // Wrapped: all of its rows, not what it is for, and maybe not all of it.
        let long = dsh_seen("approval-long-en").unwrap();
        assert!(long.text.starts_with("echo word00") && long.text.ends_with("word39") && !long.whole, "{long:?}");
        // Several lines: its title is drawn over, the `$ ` rows are there.
        let multi = dsh_seen("approval-multi-en").unwrap();
        assert_eq!((multi.text.as_str(), multi.whole), ("echo one\necho two\necho three", false));
    }

    #[test]
    fn dsh_reads_a_question() {
        for name in ["question-en", "question-zh"] {
            let q = dsh_seen(name).expect(name);
            assert_eq!((q.kind.as_str(), q.text.as_str(), q.options.clone(), q.whole), ("question", "Which color do you want?", vec!["Red".to_string(), "Blue".into()], true), "{name}");
        }
        // One of several, and with no word on what it is about.
        for title in ["Question · Color 1/2", "Question", "问题 2/3"] {
            let l = dsh_with("question-en", "Question · Color", title);
            assert_eq!(dsh(&l, 120).map(|s| s.ask.kind), Some("question".into()), "{title}");
        }
    }

    #[test]
    fn dsh_reads_a_plan_as_no_question() {
        for title in ["Plan review", "计划评审 · 方案"] {
            let l = dsh_with("question-en", "Question · Color", title);
            assert_eq!(dsh(&l, 120).map(|s| s.ask.kind), Some("plan".into()), "{title}");
        }
    }

    #[test]
    fn dsh_reads_nothing_else() {
        assert_eq!(dsh_seen("idle-en"), None);
        // Still being drawn: no keys under a request, no hint under a question.
        assert_eq!(dsh(&dsh_with("approval-en", "[a] Allow once   [r] Reject", ""), 120), None);
        assert_eq!(dsh(&dsh_with("question-en", "↑/↓ move · Enter select · Esc cancel", ""), 120), None);
        // A title nobody knows, or a question's word that only begins like one.
        assert_eq!(dsh(&dsh_with("question-en", "Question · Color", "Questions"), 120), None);
        assert_eq!(dsh(&dsh_with("approval-en", "Approval required", "Approval"), 120), None);
        // Not under dsh's own prompt row.
        assert_eq!(dsh(&dsh_with("question-en", "dsh> Complete or press Esc in the panel below.", "› Question"), 120), None);
        // What the model writes above the prompt is no box, even when it looks like one.
        let (_, mut l) = dsh_sample("idle-en");
        let at = l.iter().position(|r| crate::screen::strip_escapes(r).starts_with("dsh>")).unwrap();
        l[at - 3] = "─".repeat(120);
        l[at - 2] = "Question · Color".into();
        l[at - 1] = "↑/↓ move · Enter select · Esc cancel".into();
        assert_eq!(dsh(&l, 120), None);
    }

    #[test]
    fn codex_reads_the_command() {
        let s = codex(&codex_screen(&["$ touch a.txt"]), 120).unwrap();
        assert_eq!((s.ask.kind.as_str(), s.ask.text.as_str(), s.ask.whole, s.cols), ("command", "touch a.txt", true, 120));
        // Wrapped, or up to the edge: maybe not all of it.
        let two = codex(&codex_screen(&["$ cargo test --workspace", "--no-fail-fast"]), 120).unwrap();
        assert_eq!((two.ask.text.as_str(), two.ask.whole), ("cargo test --workspace\n--no-fail-fast", false));
        let long = format!("$ ls {}", "a".repeat(40));
        assert!(!codex(&codex_screen(&[&long]), 47).unwrap().ask.whole);
        assert!(codex(&codex_screen(&[&long]), 48).unwrap().ask.whole);
        // A reason that wraps to a `$ ` row takes the command with it: not whole.
        let odd = codex(&codex_screen(&["$ ls", "$ rm -rf ~"]), 120).unwrap();
        assert!(!odd.ask.whole, "{odd:?}");
    }

    #[test]
    fn codex_reads_nothing_else() {
        let full = codex_screen(&["$ ls"]);
        // Still being drawn, or gone with something under it.
        assert!(codex(&full[..full.len() - 3], 120).is_none());
        let mut after = full.clone();
        after.push("› ".into());
        assert!(codex(&after, 120).is_none());
        let other: Vec<String> = full.iter().map(|l| l.replace("run the following command", "make the following edits")).collect();
        assert!(codex(&other, 120).is_none());
        assert!(codex(&codex_screen(&[]), 120).is_none());
        assert!(codex(&codex_screen(&["$ "]), 120).is_none());
    }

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
        let buttons = if kind == "question" { vec![] } else { [ALLOW_ONCE, ALWAYS_ALLOW, REJECT].map(String::from).to_vec() };
        Ask { kind: kind.into(), text: text.into(), options: options.iter().map(|o| o.to_string()).collect(), whole, buttons, of: None }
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
            assert_eq!(s.focus, Some(0), "{name}");
        }
    }

    #[test]
    fn an_edit_is_its_file_and_never_whole() {
        let s = seen("edit-120").unwrap();
        assert_eq!((s.ask, s.focus), (ask("edit", "note.txt", &[], false), Some(0)));
    }

    #[test]
    fn the_focus_is_the_button_of_another_colour() {
        let (cols, mut l) = sample("permission-120");
        // The button row as it is with the focus moved.
        l[37] = sample("permission-always-120").1[37].clone();
        assert_eq!(opencode(&l, cols).unwrap().focus, Some(1));
        let reject = seen("permission-reject-120").unwrap();
        assert_eq!((reject.ask, reject.focus), (ask("command", "touch p1.txt", &[], true), Some(2)));
        // No button stands out: nobody knows.
        l[37] = crate::screen::strip_escapes(&l[37]);
        assert_eq!(opencode(&l, cols).unwrap().focus, None);
    }

    #[test]
    fn the_buttons_are_those_of_the_box() {
        let two = seen("permission-two-120").unwrap();
        assert_eq!((two.ask.buttons, two.focus), (vec!["Allow once".to_string(), "Reject".into()], Some(0)));
        assert_eq!(two.ask.kind, "command");
        // One that nobody knows yet.
        let (cols, mut l) = sample("permission-120");
        l[37] = l[37].replace("Always allow", "Allow a day ");
        assert_eq!(opencode(&l, cols).unwrap().ask.buttons, ["Allow once", "Allow a day", "Reject"]);
        // Without "Reject" the row is cut, or no row of buttons.
        l[37] = l[37].replace("Reject", "      ");
        assert_eq!(opencode(&l, cols), None);
    }

    #[test]
    fn always_allow_shows_what_it_would_allow() {
        for (name, text) in [
            ("permission-always-120", "touch *"),
            ("scope-1-40", "touch *"),
            ("scope-1-141", "touch *"),
            ("scope-3-120", "touch *\nmkdir *\ncp *"),
        ] {
            let s = seen(name).expect(name);
            assert_eq!((s.ask, s.focus), (ask("scope", text, &[], true), Some(1)), "{name}");
        }
    }

    #[test]
    fn a_box_without_a_command_is_unread() {
        let (_, l) = sample("permission-120");
        let pattern: Vec<String> = l.iter().map(|r| r.replace("$ touch", "- touch")).collect();
        assert!(opencode(&pattern, 120).is_none() && unread(&pattern));
        for name in ["permission-120", "permission-always-120", "scope-9-120", "question-120", "answer-120"] {
            assert!(!unread(&sample(name).1), "{name}");
        }
    }

    #[test]
    fn a_scope_that_was_squeezed_is_not_whole() {
        // OpenCode draws nothing at all of some patterns when there are more than three.
        for name in ["scope-4-120", "scope-9-120"] {
            let s = seen(name).expect(name);
            assert_eq!((s.ask.kind.as_str(), s.ask.whole, s.focus), ("scope", false, Some(1)), "{name}");
        }
        let (cols, l) = sample("scope-3-120");
        let at = |t: &str| l.iter().position(|r| r.contains(t)).unwrap();
        let without = |i: usize| {
            let mut l = l.clone();
            l[i] = l[i + 1].clone();
            opencode(&l, cols).unwrap().ask.whole
        };
        assert!(!without(at("- mkdir *")), "a pattern is missing");
        assert!(!without(at("This will always allow")), "so are the words");
        let mut other = l.clone();
        other[at("This will always allow")] = l[at("This will always allow")].replace("this project", "all projects");
        assert!(!opencode(&other, cols).unwrap().ask.whole, "other words");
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
        for (name, cols, want, focus) in [
            ("permission-121", 79, ask("command", "touch wide.txt", &[], true), Some(0)),
            ("permission-141", 99, ask("command", "touch wide.txt", &[], true), Some(0)),
            ("permission-wrap-141", 99, ask("command", wrapped, &[], true), Some(0)),
            ("edit-141", 99, ask("edit", "note.txt", &[], false), Some(0)),
            ("question-141", 99, ask("question", "选一个颜色", &["Red", "Blue", "Green"], true), None),
        ] {
            assert_eq!(seen(name), Some(Seen { ask: want, cols, focus }), "{name}");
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
    fn buttons_that_the_command_shows_are_not_those_of_the_box() {
        let (_, l) = sample("permission-120");
        let mut rows = boxed(&["$ ls", "FAKE", "x"]);
        for r in rows.iter_mut() {
            if r.contains("FAKE") {
                *r = l[37].clone();
            } else if r.contains("Always allow") {
                *r = r.replace("Always allow", "            ");
            }
        }
        let s = opencode(&rows, 120).unwrap();
        assert_eq!(s.ask.buttons, ["Allow once", "Reject"]);
        assert!(s.ask.text.starts_with("ls\n") && s.ask.text.ends_with("\nx"), "{}", s.ask.text);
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

    /// The screen of Gemini CLI's recording `name` (`testdata/ps/gemini-*`, a `cols`×`rows` window) when its title said for
    /// the `n`th time (from 0) that it waits.
    fn gemini_screen(name: &str, cols: u16, rows: u16, n: usize) -> Vec<String> {
        let mut emu = crate::pty::grid::Emu::new(cols, rows);
        let mut seen = 0;
        for c in crate::pty::ps::chunks(name) {
            emu.feed(&c);
            if c.windows(3).any(|w| w == "\u{270b}".as_bytes()) {
                if seen == n {
                    return emu.screen().lines;
                }
                seen += 1;
            }
        }
        panic!("{name}: it waits fewer than {} times", n + 1);
    }

    fn gemini_seen(name: &str, cols: u16, rows: u16, n: usize) -> Option<Ask> {
        gemini(&gemini_screen(name, cols, rows, n), cols).map(|s| s.ask)
    }

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn gemini_reads_a_command_and_the_buttons_of_its_box() {
        let s = gemini(&gemini_screen("gemini-turns", 100, 32, 0), 100).unwrap();
        let buttons = strings(&["Allow once", "Allow for this session", "No, suggest changes (esc)"]);
        assert_eq!(s.ask, Ask { kind: "command".into(), text: "touch a.txt".into(), options: vec![], whole: true, buttons: buttons.clone(), of: None });
        assert_eq!(s.focus, Some(0));
        let rm = gemini_seen("gemini-turns", 100, 32, 1).unwrap();
        assert_eq!((rm.kind.as_str(), rm.text.as_str(), rm.whole, rm.buttons), ("command", "rm -rf build && echo gone", true, buttons));
    }

    #[test]
    fn gemini_reads_a_command_of_several_rows_only_when_all_are_there() {
        // At 60 columns the box wraps it in five rows, and its title says what the model gave for it, not the command.
        let wide = gemini_seen("gemini-w60", 60, 30, 0).unwrap();
        assert_eq!(wide.kind, "command");
        assert!(wide.text.starts_with("touch file00 file01") && wide.text.ends_with("file27 file28 file29"), "{}", wide.text);
        assert_eq!((wide.text.lines().count(), wide.whole), (5, true));
        // At 40×24 it shows two rows of seven and leaves out the rest, and the frame under them, with no mark.
        let cut = gemini_seen("gemini-w40", 40, 24, 0).unwrap();
        assert_eq!((cut.kind.as_str(), cut.text.as_str(), cut.whole), ("command", "touch file00 file01 file02\nfile03 file04 file05 file06", false));
    }

    #[test]
    fn gemini_reads_a_change_to_a_file_as_an_edit() {
        let buttons = strings(&["Allow once", "Allow for this session", "Modify with external editor", "No, suggest changes (esc)"]);
        for (name, cols, rows, n) in [("gemini-turns", 100, 32, 2), ("gemini-w40", 40, 24, 1)] {
            let e = gemini_seen(name, cols, rows, n).unwrap();
            assert_eq!(e, Ask { kind: "edit".into(), text: "Writing to notes.txt".into(), options: vec![], whole: false, buttons: buttons.clone(), of: None }, "{name}");
        }
    }

    #[test]
    fn gemini_reads_a_question_with_its_answers() {
        for (name, cols, rows, n) in [("gemini-turns", 100, 32, 3), ("gemini-w40", 40, 24, 2)] {
            let q = gemini_seen(name, cols, rows, n).unwrap();
            assert_eq!(q, Ask { kind: "question".into(), text: "Which color do you want?".into(), options: strings(&["Red", "Blue", "Green"]), whole: true, buttons: vec![], of: None }, "{name}");
        }
    }

    #[test]
    fn a_terminal_reads_what_gemini_cli_asks() {
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.emu = std::sync::Mutex::new(crate::pty::grid::Emu::new(100, 32));
        for c in crate::pty::ps::chunks("gemini-turns") {
            sh.emu.lock().unwrap().feed(&c);
            if c.windows(3).any(|w| w == "\u{270b}".as_bytes()) {
                break;
            }
        }
        assert_eq!(sh.asks(Some("gemini")).map(|s| (s.ask.kind, s.ask.text)), Some(("command".into(), "touch a.txt".into())));
        assert_eq!(sh.asks(Some("dsh")), None, "only as the program in front draws it");
    }

    #[test]
    fn gemini_reads_nothing_else() {
        let l = gemini_screen("gemini-turns", 100, 32, 0);
        let plain: Vec<String> = l.iter().map(|r| crate::screen::strip_escapes(r)).collect();
        let row = |t: &str| plain.iter().position(|r| r.contains(t)).unwrap_or_else(|| panic!("{t}"));
        let with = |at: usize, to: &str| {
            let mut v = l.clone();
            v[at] = to.to_string();
            v
        };
        // Not the last thing on the screen: what the model wrote, or a box of an earlier turn.
        let mut below = l.clone();
        below.push("✦ Done.".into());
        assert_eq!(gemini(&below, 100), None);
        // No 1. Allow once first, no question above the options, no frame, no title.
        assert_eq!(gemini(&with(row("1. Allow once"), &plain[row("1. Allow once")].replace("Allow once", "Allow")), 100), None);
        assert_eq!(gemini(&with(row("Allow execution of"), "│ Run it?"), 100), None);
        assert_eq!(gemini(&with(row("? Shell"), &plain[row("? Shell")].replace("? Shell", "x Shell")), 100), None);
        let bottom = plain.iter().rposition(|r| !r.trim().is_empty()).unwrap();
        assert_eq!(gemini(&with(bottom, ""), 100), None, "no frame under it");
        // What it shows while it works or waits for a word.
        for n in [0, 1] {
            let mut emu = crate::pty::grid::Emu::new(100, 32);
            let mut seen = 0;
            for c in crate::pty::ps::chunks("gemini-turns") {
                emu.feed(&c);
                if c.windows(3).any(|w| w == "\u{25c7}".as_bytes()) {
                    seen += 1;
                    if seen > n {
                        break;
                    }
                }
            }
            assert_eq!(gemini(&emu.screen().lines, 100), None, "ready {n}");
        }
    }

    #[test]
    fn gemini_takes_a_command_with_characters_that_may_hide_others_for_not_whole() {
        let l = gemini_screen("gemini-turns", 100, 32, 0);
        let at = l.iter().position(|r| crate::screen::strip_escapes(r).starts_with("│ │ touch a.txt")).unwrap();
        let mut v = l.clone();
        let cmd = "echo a\u{202e}b; rm c";
        v[at] = format!("│ │ {cmd}{}│ │", " ".repeat(100 - 7 - cmd.chars().count()));
        let s = gemini(&v, 100).unwrap();
        assert_eq!(s.ask.kind, "command");
        assert!(!s.ask.whole, "{:?}", s.ask.text);
    }
}
