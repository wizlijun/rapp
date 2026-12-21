//! The companion file of a document, `x.note.md` (spec 2026-12-21-rapp-live-doc-step2-design, §9.1, §9.3, §9.5): read as note.md
//! reads it (its src/lib/outline/markdown.ts), and changed line by line. What is not to change stays byte for byte, lines that
//! make no sense among it: people and other programs write in here too.

use crate::marks::clean_note;
use std::ops::Range;

/// What note.md writes for the words of a note that is at a place, and on no words.
pub const PLACE: &str = "※";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Toc,
    Highlight,
    Wikilink,
    Annotation,
    Note,
    Question,
    Answer,
    /// Without a type: written by hand, or taken off its place by note.md.
    Manual,
}

impl Type {
    const NAMES: [(&'static str, Type); 7] = [
        ("toc", Type::Toc),
        ("highlight", Type::Highlight),
        ("wikilink", Type::Wikilink),
        ("annotation", Type::Annotation),
        ("note", Type::Note),
        ("question", Type::Question),
        ("answer", Type::Answer),
    ];

    fn name(self) -> Option<&'static str> {
        Self::NAMES.iter().find(|(_, t)| *t == self).map(|(n, _)| *n)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub ty: Type,
    /// 0 for one with nothing above it.
    pub depth: usize,
    pub text: String,
    pub line: Option<u32>,
    pub status: Option<String>,
    pub created: Option<String>,
    pub updated: Option<String>,
    pub answered: Option<String>,
    pub by: Option<String>,
    /// Its number in [Outline::nodes].
    pub parent: Option<usize>,
    /// The lines of the file that are its own, from 0; those of its children are not.
    pub rows: Range<usize>,
}

pub struct Outline {
    pub nodes: Vec<Node>,
    /// No fence is left open, and no Git marks are in it. Otherwise nothing may be written.
    pub sound: bool,
}

/// The fields note.md knows, in the order it writes them. Any other `xxx:: ` is text to it.
const FIELDS: [&str; 9] = ["type", "line", "status", "created", "updated", "answered", "by", "id", "collapsed"];
const STATUSES: [&str; 4] = ["open", "answered", "closed", "adopted"];

/// The field in a line of a node, and its value.
fn field(body: &str) -> Option<(&'static str, &str)> {
    let (name, value) = body.split_once(":: ")?;
    let name = FIELDS.iter().find(|f| **f == name)?;
    (!value.contains(LINE_ENDS)).then(|| (*name, value.trim_end()))
}

/// Line ends to JavaScript, which has them end what `.` is.
const LINE_ENDS: [char; 2] = ['\u{2028}', '\u{2029}'];

fn ticks(s: &str) -> usize {
    s.len() - s.trim_start_matches('`').len()
}

/// How many lines the front matter takes, with its two rules.
fn head(rows: &[String]) -> usize {
    if rows.first().is_none_or(|r| r != "---") {
        return 0;
    }
    rows.iter().skip(1).position(|r| r == "---").map_or(0, |i| i + 2)
}

/// The rows of a text without their line ends, as note.md splits it.
fn rows(text: &str) -> Vec<String> {
    let mut rows: Vec<String> = text.split('\n').map(|r| r.replace('\r', "")).collect();
    if rows.last().is_some_and(String::is_empty) {
        rows.pop();
    }
    rows
}

pub fn parse(text: &str) -> Outline {
    let rows = rows(text);
    let mut nodes: Vec<Node> = vec![];
    // The last node of each depth.
    let mut stack: Vec<Option<usize>> = vec![];
    let mut fence = 0;
    for (i, raw) in rows.iter().enumerate().skip(head(&rows)) {
        let depth = nodes.last().map_or(0, |n| n.depth);
        if fence > 0 {
            let node = nodes.last_mut().expect("a fence is in a node");
            let spaces = raw.len() - raw.trim_start_matches(' ').len();
            let line = &raw[spaces.min(depth * 2 + 2)..];
            node.text.push('\n');
            node.text.push_str(line);
            node.rows.end = i + 1;
            if ticks(line) >= fence && line.trim_start_matches('`').trim().is_empty() {
                fence = 0;
            }
            continue;
        }
        if raw.trim().is_empty() {
            continue;
        }
        if let Some((depth, text)) = bullet(raw) {
            fence = if ticks(text) >= 3 { ticks(text) } else { 0 };
            push(&mut nodes, &mut stack, depth, text, i);
            continue;
        }
        let own = raw.strip_prefix(&" ".repeat(depth * 2 + 2)).filter(|_| !nodes.is_empty());
        let Some(body) = own else {
            // It is nothing note.md knows: a node of its own, so that it is not lost.
            push(&mut nodes, &mut stack, 0, raw.trim(), i);
            continue;
        };
        let node = nodes.last_mut().expect("just looked");
        node.rows.end = i + 1;
        match field(body) {
            None => {
                node.text.push('\n');
                node.text.push_str(body);
            }
            Some(("type", v)) => {
                if let Some((_, t)) = Type::NAMES.iter().find(|(n, _)| *n == v) {
                    node.ty = *t;
                }
            }
            Some(("line", v)) => node.line = v.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()),
            Some(("status", v)) => {
                if STATUSES.contains(&v) {
                    node.status = Some(v.into());
                    if matches!(node.ty, Type::Manual | Type::Note) {
                        node.ty = Type::Question;
                    }
                }
            }
            Some(("created", v)) => node.created = Some(v.into()),
            Some(("updated", v)) => node.updated = Some(v.into()),
            Some(("answered", v)) => node.answered = Some(v.into()),
            Some(("by", v)) => node.by = Some(v.into()),
            Some(_) => {}
        }
    }
    Outline { nodes, sound: fence == 0 && !crate::has_conflict_marks(text) }
}

/// A line that starts a node: how deep, and its text.
fn bullet(raw: &str) -> Option<(usize, &str)> {
    let t = raw.trim_start_matches(' ');
    let spaces = raw.len() - t.len();
    let rest = t.strip_prefix('-')?;
    let text = if rest.is_empty() { "" } else { rest.strip_prefix(' ')? };
    (spaces.is_multiple_of(2) && !text.contains(LINE_ENDS)).then_some((spaces / 2, text))
}

fn push(nodes: &mut Vec<Node>, stack: &mut Vec<Option<usize>>, depth: usize, text: &str, row: usize) {
    let parent = if depth > 0 { stack.get(depth - 1).copied().flatten() } else { None };
    stack.resize(depth, None);
    stack.push(Some(nodes.len()));
    nodes.push(Node {
        ty: Type::Manual,
        depth,
        text: text.into(),
        line: None,
        status: None,
        created: None,
        updated: None,
        answered: None,
        by: None,
        parent,
        rows: row..row + 1,
    });
}

/// What a node is called by the phones and the command: when it was made and its text. The second of two alike has |2 behind it.
pub fn key(nodes: &[Node], i: usize) -> String {
    let own = |n: &Node| format!("{}|{}", n.created.as_deref().unwrap_or_default(), n.text);
    let key = own(&nodes[i]);
    match nodes[..i].iter().filter(|n| own(n) == key).count() {
        0 => key,
        n => format!("{key}|{}", n + 1),
    }
}

/// The nodes right below `i`.
pub fn children(nodes: &[Node], i: usize) -> impl Iterator<Item = usize> + '_ {
    (i + 1..nodes.len()).take_while(move |&k| nodes[k].depth > nodes[i].depth).filter(move |&k| nodes[k].parent == Some(i))
}

/// What an answer says: without the fence around it, and with what was written below it as a list (note.md's answerMarkdownOf).
pub fn answer_text(nodes: &[Node], i: usize) -> String {
    fn plain(text: &str) -> String {
        let t = text.trim_start_matches([' ', '\t']);
        t.strip_prefix('✦').map_or(text, |t| t.trim_start_matches([' ', '\t'])).to_string()
    }
    let text = &nodes[i].text;
    let open = ticks(text);
    let body = if open >= 3 {
        let mut rows: Vec<&str> = text.split('\n').skip(1).collect();
        rows.pop_if(|l| ticks(l) >= open && l.trim_start_matches('`').trim().is_empty());
        rows.join("\n")
    } else {
        text.clone()
    };
    let mut out = plain(&body).trim_end().to_string();
    for (n, k) in (i + 1..nodes.len()).take_while(|&k| nodes[k].depth > nodes[i].depth).enumerate() {
        let indent = "  ".repeat(nodes[k].depth - nodes[i].depth - 1);
        for (row, line) in plain(&nodes[k].text).split('\n').enumerate() {
            let sign = if row == 0 { "- " } else { "  " };
            out.push_str(if n == 0 && row == 0 && !out.is_empty() { "\n\n" } else if out.is_empty() { "" } else { "\n" });
            if !line.is_empty() || row == 0 {
                out.push_str(&format!("{indent}{sign}{line}"));
            }
        }
    }
    out
}

/// Whether the words of a note ask something: note.md makes them a question then.
pub fn asks(text: &str) -> bool {
    text.contains(['?', '？'])
}

/// A heading a note is under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Under<'a> {
    pub text: &'a str,
    pub line: u32,
}

/// One change of the file. `of` and the like are numbers in [Outline::nodes] as the changes before it have left it.
pub enum Change<'a> {
    /// A note on `quote` ([PLACE] for one on no words) below the headings `under`, the topmost first; those with no node yet get
    /// one. `kind` is what `text` is, a note or a question; a highlight has none.
    Add { under: &'a [Under<'a>], quote: &'a str, line: u32, kind: Type, text: &'a str },
    /// One more question below the annotation `of`.
    Ask { of: usize, text: &'a str },
    /// Other words for the note or the question `of`. A question is open again.
    Text { of: usize, text: &'a str },
    /// The annotation `of` is on other words now.
    Quote { of: usize, text: &'a str },
    Status { of: usize, to: &'a str },
    /// The answer to the question `of`; the one it had goes.
    Answer { of: usize, body: &'a str, by: &'a str },
    Line { of: usize, line: u32 },
    /// A node that note.md took off its place is again what it was.
    Raise { of: usize, ty: Type, line: Option<u32>, status: Option<&'a str> },
    /// There are two of one annotation: what is below `from` goes to `into`, and `from` goes.
    Merge { from: usize, into: usize },
}

/// `text` with the changes, one after the other. None when the file makes no sense, or a change does not fit it.
pub fn change(text: &str, changes: &[Change], now_iso: &str) -> Option<String> {
    if !parse(text).sound {
        return None;
    }
    let mut file = File {
        // With their line ends: what does not change is not touched.
        rows: text.split_inclusive('\n').map(String::from).collect(),
        end: if text.contains("\r\n") { "\r\n" } else { "\n" },
        now: now_iso,
    };
    for c in changes {
        file.apply(c)?;
    }
    let out = file.rows.concat();
    if out == text {
        return Some(out);
    }
    let plain = rows(&out);
    if let Some(i) = (1..head(&plain)).find(|&i| plain[i].starts_with("updated:")) {
        file.rows[i] = format!("updated: {now_iso}{}", file.end);
    }
    let out = file.rows.concat();
    parse(&out).sound.then_some(out)
}

struct File<'a> {
    rows: Vec<String>,
    end: &'static str,
    now: &'a str,
}

impl File<'_> {
    fn nodes(&self) -> Vec<Node> {
        parse(&self.rows.concat()).nodes
    }

    fn insert(&mut self, at: usize, lines: Vec<String>) {
        if let Some(last) = at.checked_sub(1).and_then(|i| self.rows.get_mut(i)).filter(|r| !r.ends_with('\n')) {
            last.push_str(self.end);
        }
        let lines = lines.into_iter().map(|l| l + self.end);
        self.rows.splice(at..at, lines);
    }

    fn apply(&mut self, c: &Change) -> Option<()> {
        let nodes = self.nodes();
        let is = |of: usize, types: &[Type]| nodes.get(of).filter(|n| types.contains(&n.ty));
        match *c {
            Change::Add { under, quote, line, kind, text } => {
                let parent = self.heading(under);
                let nodes = self.nodes();
                let depth = parent.map_or(0, |p| nodes[p].depth + 1);
                let kind = if kind == Type::Highlight { kind } else { Type::Annotation };
                let mut lines = node(depth, &one_line(quote), &[("type", kind.name()?), ("line", &line.to_string()), ("created", self.now)]);
                if kind == Type::Annotation {
                    lines.extend(self.words(depth + 1, text));
                }
                let at = self.spot(&nodes, parent, line);
                self.insert(at, lines);
            }
            Change::Ask { of, text } => {
                let n = is(of, &[Type::Annotation])?;
                let lines = self.words(n.depth + 1, text);
                self.insert(end(&nodes, of), lines);
            }
            Change::Text { of, text } => {
                is(of, &[Type::Note, Type::Question])?;
                let text = clean_note(text, false);
                self.set_text(&nodes[of], &text);
                let ty = if asks(&text) { Type::Question } else { Type::Note };
                self.set(of, "type", ty.name());
                self.set(of, "status", asks(&text).then_some("open"));
                self.set(of, "updated", Some(self.now));
            }
            Change::Quote { of, text } => {
                is(of, &[Type::Annotation, Type::Manual])?;
                self.set_text(&nodes[of], &one_line(text));
                self.set(of, "updated", Some(self.now));
            }
            Change::Status { of, to } => {
                is(of, &[Type::Question])?;
                STATUSES.contains(&to).then_some(())?;
                self.set(of, "status", Some(to));
            }
            Change::Answer { of, body, by } => {
                let n = is(of, &[Type::Question])?;
                let had: Vec<usize> = children(&nodes, of).filter(|&k| nodes[k].ty == Type::Answer).collect();
                let by = one_line(by);
                let mut lines = answer(n.depth + 1, body);
                let pad = "  ".repeat(n.depth + 2);
                lines.push(format!("{pad}type:: answer"));
                lines.push(format!("{pad}answered:: {}", self.now));
                lines.push(format!("{pad}by:: {by}"));
                let at = match had[..] {
                    [] => n.rows.end,
                    [first, ref more @ ..] => {
                        // Only one answer to a question.
                        for &k in more.iter().rev() {
                            self.rows.drain(nodes[k].rows.start..end(&nodes, k));
                        }
                        let own = nodes[first].rows.clone();
                        // What others point at it with.
                        lines.extend(self.fields(&nodes[first]).into_iter().filter(|f| f.0 == "id").map(|f| format!("{pad}id:: {}", f.2)));
                        self.rows.drain(own.clone());
                        own.start
                    }
                };
                self.insert(at, lines);
                self.set(of, "status", Some("answered"));
            }
            Change::Line { of, line } => {
                nodes.get(of)?;
                self.set(of, "line", Some(&line.to_string()));
            }
            Change::Raise { of, ty, line, status } => {
                is(of, &[Type::Manual, ty])?;
                self.set(of, "type", Some(ty.name()?));
                if let Some(line) = line {
                    self.set(of, "line", Some(&line.to_string()));
                }
                if let Some(status) = status {
                    self.set(of, "status", Some(status));
                }
            }
            Change::Merge { from, into } => self.merge(&nodes, from, into)?,
        }
        Some(())
    }

    /// The lines of a note or a question.
    fn words(&self, depth: usize, text: &str) -> Vec<String> {
        let text = clean_note(text, false);
        if asks(&text) {
            node(depth, &text, &[("type", "question"), ("status", "open"), ("created", self.now)])
        } else {
            node(depth, &text, &[("type", "note"), ("created", self.now)])
        }
    }

    /// The node of the last heading of `under`; those that are missing are made.
    fn heading(&mut self, under: &[Under]) -> Option<usize> {
        let mut parent = None;
        for h in under {
            let nodes = self.nodes();
            let same = |&k: &usize| nodes[k].ty == Type::Toc && nodes[k].text == h.text;
            let near = |&k: &usize| nodes[k].line.map_or(u32::MAX, |l| l.abs_diff(h.line));
            parent = below(&nodes, parent).into_iter().filter(same).min_by_key(near).or_else(|| {
                let depth = parent.map_or(0, |p: usize| nodes[p].depth + 1);
                let at = self.spot(&nodes, parent, h.line);
                self.insert(at, node(depth, &one_line(h.text), &[("type", "toc"), ("line", &h.line.to_string())]));
                self.nodes().iter().position(|n| n.rows.start == at)
            });
        }
        parent
    }

    /// The row where a node for the line `line` of the document goes, below `parent`: by its line, and before those without one.
    fn spot(&self, nodes: &[Node], parent: Option<usize>, line: u32) -> usize {
        let there: Vec<usize> = below(nodes, parent).into_iter().filter(|&k| nodes[k].line.is_some()).collect();
        if let Some(&next) = there.iter().find(|&&k| nodes[k].line > Some(line)) {
            return nodes[next].rows.start;
        }
        match (there.last(), parent) {
            (Some(&last), _) => end(nodes, last),
            (None, Some(p)) => nodes[p].rows.end,
            (None, None) => nodes.first().map_or(self.rows.len(), |n| n.rows.start),
        }
    }

    /// The fields in the rows of `n`: the name, the row, the value.
    fn fields(&self, n: &Node) -> Vec<(&'static str, usize, String)> {
        let pad = n.depth * 2 + 2;
        // Those in a fence are text.
        let text = n.text.split('\n').count();
        let fenced = if ticks(&n.text) >= 3 { text } else { 1 };
        let of = |i: usize| {
            let row = self.rows[i].replace(['\r', '\n'], "");
            field(row.get(pad..)?).map(|(name, value)| (name, i, value.to_string()))
        };
        (n.rows.start + fenced.min(n.rows.len())..n.rows.end).filter_map(of).collect()
    }

    /// The field `name` of the node `of` is `to`, or is not there. Which nodes there are does not change.
    fn set(&mut self, of: usize, name: &'static str, to: Option<&str>) {
        let n = self.nodes().swap_remove(of);
        let fields = self.fields(&n);
        let rank = |name: &str| FIELDS.iter().position(|f| *f == name);
        let own: Vec<usize> = fields.iter().filter(|f| f.0 == name).map(|f| f.1).collect();
        let Some(to) = to else {
            for i in own.into_iter().rev() {
                self.rows.remove(i);
            }
            return;
        };
        let line = format!("{}{name}:: {}", "  ".repeat(n.depth + 1), one_line(to));
        if let Some(&i) = own.last() {
            let row = &self.rows[i];
            let end = &row[row.trim_end_matches(['\r', '\n']).len()..];
            self.rows[i] = line + end;
            return;
        }
        let before = fields.iter().rfind(|f| rank(f.0) < rank(name)).map(|f| f.1 + 1);
        let at = before.or(fields.first().map(|f| f.1)).unwrap_or(n.rows.end);
        self.insert(at, vec![line]);
    }

    /// Other words for a node: its first row, and none of the rows that were text.
    fn set_text(&mut self, n: &Node, text: &str) {
        let fields: Vec<usize> = self.fields(n).iter().map(|f| f.1).collect();
        for i in n.rows.clone().skip(1).rev().filter(|i| !fields.contains(i)) {
            self.rows.remove(i);
        }
        let row = &self.rows[n.rows.start];
        let end = row[row.trim_end_matches(['\r', '\n']).len()..].to_string();
        self.rows[n.rows.start] = format!("{}- {text}{end}", "  ".repeat(n.depth));
    }

    fn merge(&mut self, nodes: &[Node], from: usize, into: usize) -> Option<()> {
        let (f, i) = (nodes.get(from)?, nodes.get(into)?);
        let apart = |a: usize, b: usize| end(nodes, a) <= nodes[b].rows.start;
        (apart(from, into) || apart(into, from)).then_some(())?;
        // What is below the words that both have goes below them there; all other goes below the annotation.
        let mut moves: Vec<(Range<usize>, usize, usize, usize)> = vec![];
        let mut taken = vec![];
        for k in children(nodes, from) {
            let twin = children(nodes, into).find(|&t| nodes[t].text == nodes[k].text && !taken.contains(&t));
            match twin {
                Some(t) => {
                    taken.push(t);
                    if end(nodes, k) > nodes[k].rows.end {
                        moves.push((nodes[k].rows.end..end(nodes, k), nodes[k].depth, end(nodes, t), nodes[t].depth));
                    }
                }
                None => moves.push((nodes[k].rows.start..end(nodes, k), f.depth, end(nodes, into), i.depth)),
            }
        }
        let mut puts: Vec<(usize, Vec<String>)> = moves
            .into_iter()
            .map(|(rows, was, at, is)| {
                let deeper = |row: &String| {
                    let row = row.trim_end_matches(['\r', '\n']);
                    let spaces = row.len() - row.trim_start_matches(' ').len();
                    let bare = &row[spaces.min(was * 2)..];
                    if bare.is_empty() { String::new() } else { "  ".repeat(is) + bare }
                };
                (at, self.rows[rows].iter().map(deeper).collect())
            })
            .collect();
        let gone = f.rows.start..end(nodes, from);
        // From the end of the file up, so that the rows before keep their numbers.
        puts.sort_by_key(|p| p.0);
        let mut done = false;
        for (at, lines) in puts.into_iter().rev() {
            if !done && at <= gone.start {
                self.rows.drain(gone.clone());
                done = true;
            }
            self.insert(at, lines);
        }
        if !done {
            self.rows.drain(gone);
        }
        Some(())
    }
}

/// The nodes right below `parent`, or those with nothing above them.
fn below(nodes: &[Node], parent: Option<usize>) -> Vec<usize> {
    (0..nodes.len()).filter(|&k| nodes[k].parent == parent).collect()
}

/// The row behind the last one of `i` and of all below it.
fn end(nodes: &[Node], i: usize) -> usize {
    let deeper = nodes[i + 1..].iter().take_while(|n| n.depth > nodes[i].depth);
    deeper.last().unwrap_or(&nodes[i]).rows.end
}

/// The lines of a node, without line ends.
fn node(depth: usize, text: &str, fields: &[(&str, &str)]) -> Vec<String> {
    let pad = "  ".repeat(depth);
    let own = fields.iter().map(|(name, value)| format!("{pad}  {name}:: {value}"));
    std::iter::once(format!("{pad}- {text}")).chain(own).collect()
}

/// An answer in a fence longer than any in it, so that nothing in it is read as a node (sotvault's agent-rules/note-qa.md).
fn answer(depth: usize, body: &str) -> Vec<String> {
    let body = body.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.trim_matches('\n');
    let longest = body.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat((longest + 1).max(3));
    let pad = "  ".repeat(depth);
    let mut out = vec![format!("{pad}- {fence}markdown")];
    out.extend(body.split('\n').map(|l| if l.is_empty() { String::new() } else { format!("{pad}  {l}") }));
    out.push(format!("{pad}  {fence}"));
    out
}

fn one_line(s: &str) -> String {
    s.replace(['\r', '\n', LINE_ENDS[0], LINE_ENDS[1]], " ")
}

/// A new companion file: its front matter alone.
pub fn fresh(title: &str, now_iso: &str) -> String {
    format!("---\ntype: Outline Note\ntitle: {}\ncreated: {now_iso}\nupdated: {now_iso}\n---\n", yaml(title))
}

/// `s` as YAML reads it back the same: as it is when that is sure, or in quotes.
fn yaml(s: &str) -> String {
    let s = one_line(s);
    let starts = |c: char| c.is_alphanumeric() || c == '_';
    let word = ["true", "false", "null", "yes", "no", "on", "off"].contains(&s.to_ascii_lowercase().as_str());
    let number = s.chars().all(|c| c.is_ascii_digit() || "+-.:_eExXoOTZabcdfABCDF".contains(c));
    let plain = s.starts_with(starts) && !word && !number && !s.contains(": ") && !s.contains(" #") && !s.ends_with([':', ' ']);
    let plain = plain && !s.contains(char::is_control);
    if plain { s } else { serde_json::to_string(&s).expect("a string") }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-21T03:10:22.481Z";
    const BASIC: &str = include_str!("../tests/fixtures/notes/basic.note.md");
    const FENCE: &str = include_str!("../tests/fixtures/notes/fence.note.md");
    const SAMPLES: [(&str, &str); 8] = [
        ("basic", BASIC),
        ("crlf", include_str!("../tests/fixtures/notes/crlf.note.md")),
        ("empty bullet", include_str!("../tests/fixtures/notes/empty-bullet.note.md")),
        ("fence", FENCE),
        ("fence, indented", include_str!("../tests/fixtures/notes/fence-indent.note.md")),
        ("prose", include_str!("../tests/fixtures/notes/prose.note.md")),
        ("more lines", include_str!("../tests/fixtures/notes/more-lines.note.md")),
        ("no line end", include_str!("../tests/fixtures/notes/no-line-end.note.md")),
    ];

    /// The nodes in short: depth, type, text.
    fn short(text: &str) -> Vec<(usize, Type, String)> {
        parse(text).nodes.into_iter().map(|n| (n.depth, n.ty, n.text)).collect()
    }

    fn at(text: &str, words: &str) -> usize {
        parse(text).nodes.iter().position(|n| n.text == words).unwrap_or_else(|| panic!("no node {words}"))
    }

    fn one(text: &str, c: Change) -> String {
        change(text, &[c], NOW).expect("it can be changed")
    }

    fn sub(lines: &str, of: &str) -> bool {
        let mut of = of.split_inclusive('\n');
        lines.split_inclusive('\n').all(|l| of.any(|o| o.trim_end_matches(['\r', '\n']) == l.trim_end_matches(['\r', '\n'])))
    }

    #[test]
    fn reads_what_note_md_reads() {
        use Type::*;
        let nodes = parse(BASIC).nodes;
        let q = &nodes[2];
        assert_eq!((q.ty, q.depth, q.parent, q.status.as_deref()), (Question, 2, Some(1), Some("answered")));
        assert_eq!((q.text.as_str(), q.created.as_deref()), ("can this step be smaller?", Some("2026-12-01T08:00:01.000Z")));
        assert_eq!((nodes[1].line, nodes[1].parent, nodes[1].rows.clone()), (Some(7), Some(0), 13..17));
        let a = &nodes[3];
        assert_eq!((a.ty, a.by.as_deref(), a.answered.as_deref()), (Answer, Some("claude/opus"), Some("2026-12-01T09:00:00Z")));
        assert_eq!(a.text, "```markdown\nYes, in two.\n\n- first the reads\n```");
        assert_eq!(answer_text(&nodes, 3), "Yes, in two.\n\n- first the reads");
        assert_eq!(nodes.iter().map(|n| n.ty).collect::<Vec<_>>(), [Toc, Annotation, Question, Answer, Highlight, Toc, Wikilink, Toc, Annotation, Note, Manual, Manual]);
        assert_eq!(key(&nodes, 1), "2026-12-01T08:00:01.000Z|swap the cache first");

        // The same on another system.
        assert_eq!(short(SAMPLES[1].1), short(BASIC));
        // A bullet that lost its space is an empty node, not a line of the one before it.
        let empty = short(SAMPLES[2].1);
        assert_eq!(empty, [(0, Manual, "top".into()), (0, Annotation, "".into()), (1, Note, "".into()), (1, Manual, "under the empty one".into())]);
        // In a fence nothing is a node or a field, till one as long ends it.
        let fence = parse(FENCE);
        assert_eq!(fence.nodes.len(), 4);
        assert_eq!(fence.nodes[3].text, "````markdown\n- no node\ntype:: toc\n```sh\nls\n```\n\nless deep than it should be\n````");
        assert_eq!(fence.nodes[3].by.as_deref(), Some("x"));
        let indent = short(SAMPLES[4].1);
        assert_eq!(indent[1].2, "```\nfn main() {\n    let x = 1;\n}\n```");
        assert_eq!(indent[2..], [(1, Manual, "a\n```".into()), (2, Manual, "not in a fence: this one is text, and that is a node".into())]);
        // What is no line of a node is a node.
        let prose = short(SAMPLES[5].1);
        assert_eq!(prose[0], (0, Manual, "Some words before any node".into()));
        assert_eq!(prose[3..], [(0, Manual, "three spaces".into()), (0, Manual, "no sign at all".into()), (0, Manual, "last".into())]);
        // A node goes on, over its fields too.
        let more = parse(SAMPLES[6].1).nodes;
        assert_eq!(more[0].text, "one\ngoes on\nhere: and here\nand after its fields\nanchor:: x");
        assert_eq!((more[1].ty, more[1].status.as_deref()), (Question, Some("open")), "a status makes a question");
        assert_eq!(more[2].text, "deep\n  deeper than it needs");
        assert!(SAMPLES.iter().all(|(_, s)| parse(s).sound));
        assert_eq!(parse("").nodes.len(), 0);
    }

    #[test]
    fn an_unknown_field_is_text() {
        let n = &parse("- a\n  type:: annotation\n  anchor:: x\n  Type:: toc\n").nodes[0];
        assert_eq!((n.text.as_str(), n.ty), ("a\nanchor:: x\nType:: toc", Type::Annotation));
    }

    #[test]
    fn two_alike_have_two_keys() {
        let nodes = parse("- a\n  created:: 1\n- a\n  created:: 1\n- a\n- a\n  created:: 1\n").nodes;
        assert_eq!((0..4).map(|i| key(&nodes, i)).collect::<Vec<_>>(), ["1|a", "1|a|2", "|a", "1|a|3"]);
    }

    /// Every change on every sample: the rows it is not about are there as they were, and what is read is what was asked for.
    #[test]
    fn a_change_touches_only_its_lines() {
        for (name, text) in SAMPLES {
            assert_eq!(change(text, &[], NOW).as_deref(), Some(text), "{name}");
            let nodes = parse(text).nodes;
            let head_ends = head(&rows(text));
            let old: Vec<&str> = text.split_inclusive('\n').collect();
            // The rows of the file without those of some nodes, and without the date in its head.
            let without = |gone: &[Range<usize>]| -> String {
                let date = |i: usize| i < head_ends && old[i].starts_with("updated:");
                old.iter().enumerate().filter(|(i, _)| !date(*i) && !gone.iter().any(|r| r.contains(i))).map(|(_, l)| *l).collect()
            };
            let under = [Under { text: "1. Prepare", line: 5 }, Under { text: "New one", line: 8 }];
            let add = |kind, text| Change::Add { under: &under, quote: "some words", line: 8, kind, text };
            for c in [add(Type::Note, "a note"), add(Type::Question, "why?"), add(Type::Highlight, "")] {
                let new = one(text, c);
                assert!(sub(&without(&[]), &new), "{name}\n{new}");
                assert_eq!(parse(&new).nodes.iter().filter(|n| n.text == "some words" && n.line == Some(8)).count(), 1, "{name}");
                assert_eq!(new.contains("\r\n"), text.contains("\r\n"));
                assert!(new.split_inclusive('\n').all(|l| l.ends_with("\r\n") == text.contains("\r\n")), "{name}: one kind of line end");
            }
            for (i, n) in nodes.iter().enumerate() {
                let own = std::slice::from_ref(&n.rows);
                let mut all = vec![Change::Line { of: i, line: 77 }];
                match n.ty {
                    Type::Annotation => all.extend([Change::Ask { of: i, text: "and then?" }, Change::Quote { of: i, text: "others" }]),
                    Type::Question => all.extend([
                        Change::Text { of: i, text: "or how?" },
                        Change::Status { of: i, to: "closed" },
                    ]),
                    Type::Note => all.push(Change::Text { of: i, text: "or so" }),
                    Type::Manual => all.push(Change::Raise { of: i, ty: Type::Annotation, line: Some(9), status: None }),
                    _ => {}
                }
                for c in all {
                    let asks = matches!(c, Change::Ask { .. });
                    let new = one(text, c);
                    assert!(sub(&without(own), &new), "{name} {i}\n{new}");
                    assert_eq!(parse(&new).nodes.len(), nodes.len() + usize::from(asks), "{name} {i}\n{new}");
                }
                if n.ty == Type::Question {
                    let answers: Vec<Range<usize>> = children(&nodes, i).filter(|&k| nodes[k].ty == Type::Answer).map(|k| nodes[k].rows.clone()).collect();
                    let new = one(text, Change::Answer { of: i, body: "so", by: "me" });
                    assert!(sub(&without(&[&answers[..], own].concat()), &new), "{name} {i}\n{new}");
                }
            }
        }
    }

    #[test]
    fn what_it_writes_note_md_would_write() {
        let under = [Under { text: "1. Prepare", line: 5 }, Under { text: "Steps", line: 6 }];
        let new = one(BASIC, Change::Add { under: &under, quote: "the reads", line: 8, kind: Type::Question, text: "all of\nthem?" });
        let want = "\
  - Steps
    type:: toc
    line:: 6
    - the reads
      type:: annotation
      line:: 8
      created:: 2026-12-21T03:10:22.481Z
      - all of them?
        type:: question
        status:: open
        created:: 2026-12-21T03:10:22.481Z
  - swap the cache first
";
        assert!(new.contains(want), "{new}");
        assert!(new.contains("\n  line:: 5\n  - Steps\n"));
        // Between the others, by its line; behind the last of them, and before what is written by hand.
        let add = |line, under: &[Under]| {
            let new = one(BASIC, Change::Add { under, quote: "x y", line, kind: Type::Note, text: "n" });
            let nodes = parse(&new).nodes;
            let i = nodes.iter().position(|n| n.text == "x y").unwrap();
            (nodes[i.max(1) - 1].text.clone(), nodes[i + 2].text.clone(), nodes[i].depth)
        };
        assert_eq!(add(8, &under[..1]), ("```markdown\nYes, in two.\n\n- first the reads\n```".into(), "the database".into(), 1));
        assert_eq!(add(30, &[]), ("write this up".into(), "a line of my own".into(), 0));
        assert_eq!(add(1, &[]).1, "1. Prepare");
        assert_eq!(parse(&one("", Change::Add { under: &under, quote: "q", line: 7, kind: Type::Highlight, text: "" })).nodes.len(), 3);
        // A new file.
        let new = one(&fresh("Release plan", NOW), Change::Add { under: &[], quote: PLACE, line: 1, kind: Type::Note, text: "n" });
        assert_eq!(new, "---\ntype: Outline Note\ntitle: Release plan\ncreated: 2026-12-21T03:10:22.481Z\nupdated: 2026-12-21T03:10:22.481Z\n---\n- ※\n  type:: annotation\n  line:: 1\n  created:: 2026-12-21T03:10:22.481Z\n  - n\n    type:: note\n    created:: 2026-12-21T03:10:22.481Z\n");
        for (title, want) in [("a: b", "\"a: b\""), ("2026-12-21", "\"2026-12-21\""), ("true", "\"true\""), ("- x", "\"- x\""), ("2026-12-21-计划", "2026-12-21-计划"), ("he said \"x\"", "he said \"x\"")] {
            assert!(fresh(title, NOW).contains(&format!("title: {want}\n")), "{title}");
        }
    }

    #[test]
    fn an_answer_is_fenced() {
        let q = at(BASIC, "can this step be smaller?");
        let body = "Because:\r\n\r\n- type:: toc\n```sh\nls\n```\n";
        let new = one(BASIC, Change::Answer { of: q, body, by: "codex\nx" });
        let nodes = parse(&new).nodes;
        let answers: Vec<usize> = children(&nodes, q).collect();
        assert_eq!(answers.len(), 1, "the one it had has gone");
        assert_eq!(answer_text(&nodes, answers[0]), "Because:\n\n- type:: toc\n```sh\nls\n```");
        assert!(new.contains("      - ````markdown\n        Because:\n\n        - type:: toc\n"), "{new}");
        assert!(new.contains("        ````\n        type:: answer\n        answered:: 2026-12-21T03:10:22.481Z\n        by:: codex x\n  - the database\n"), "{new}");
        assert_eq!(nodes[q].status.as_deref(), Some("answered"));
        // To one that is open, with something of its own below it.
        let text = "- q?\n  type:: question\n  status:: open\n  - mine\n";
        let new = one(text, Change::Answer { of: 0, body: "yes", by: "a" });
        assert_eq!(new, "- q?\n  type:: question\n  status:: answered\n  - ```markdown\n    yes\n    ```\n    type:: answer\n    answered:: 2026-12-21T03:10:22.481Z\n    by:: a\n  - mine\n");
        // Two answers were in there: one stays.
        let two = "- q?\n  type:: question\n  - a\n    type:: answer\n    id:: 9\n    - below\n  - b\n    type:: answer\n";
        let new = one(two, Change::Answer { of: 0, body: "c", by: "a" });
        assert_eq!(short(&new).len(), 3, "{new}");
        assert!(new.contains("by:: a\n    id:: 9\n    - below\n"), "{new}");
        assert!(change(text, &[Change::Answer { of: 1, body: "x", by: "a" }], NOW).is_none(), "no question");
    }

    #[test]
    fn a_question_and_a_note_turn_into_each_other() {
        let q = at(BASIC, "can this step be smaller?");
        let new = one(BASIC, Change::Text { of: q, text: "smaller, please" });
        assert!(new.contains("    - smaller, please\n      type:: note\n      created:: 2026-12-01T08:00:01.000Z\n      updated:: 2026-12-21T03:10:22.481Z\n      - ```"), "{new}");
        let new = one(&new, Change::Text { of: q, text: "smaller?" });
        assert!(new.contains("    - smaller?\n      type:: question\n      status:: open\n      created:: "), "{new}");
        // One over several rows is on one again.
        let new = one("- a\n  b\n  type:: note\n  c\n  created:: 1\n  - d\n", Change::Text { of: 0, text: "e" });
        assert_eq!(new, "- e\n  type:: note\n  created:: 1\n  updated:: 2026-12-21T03:10:22.481Z\n  - d\n");
        assert!(change(BASIC, &[Change::Status { of: q, to: "done" }], NOW).is_none());
        assert!(change(BASIC, &[Change::Line { of: 99, line: 1 }], NOW).is_none());
    }

    #[test]
    fn only_updated_changes_in_the_head() {
        for text in [BASIC, SAMPLES[1].1] {
            let new = one(text, Change::Line { of: 0, line: 6 });
            let want = text.replace("updated: 2026-12-02T08:00:00.000Z", &format!("updated: {NOW}")).replacen("line:: 5", "line:: 6", 1);
            assert_eq!(new, want);
        }
        assert_eq!(one(BASIC, Change::Line { of: 0, line: 5 }), BASIC, "nothing changed");
    }

    #[test]
    fn an_open_fence_is_not_touched() {
        let add = || [Change::Add { under: &[], quote: "x", line: 1, kind: Type::Note, text: "n" }];
        for text in ["- a\n  - ```markdown\n    never closed\n", "- a\n<<<<<<< HEAD\n- b\n=======\n- c\n>>>>>>> other\n"] {
            assert!(!parse(text).sound);
            assert!(change(text, &add(), NOW).is_none());
        }
        // Words that would open one.
        let new = one("- a\n", Change::Add { under: &[], quote: "x", line: 1, kind: Type::Note, text: "```js x" });
        assert_eq!(parse(&new).nodes.len(), 3, "{new}");
    }

    #[test]
    fn two_of_one_note_become_one() {
        // note.md took the first off its place and made the second.
        let text = "- T\n  type:: toc\n  line:: 1\n  - words\n    created:: 1\n    - why?\n      created:: 1\n      - ```markdown\n        so\n\n        it is\n        ```\n        type:: answer\n        by:: a\n    - and then?\n      created:: 2\n- words\n  type:: annotation\n  line:: 2\n  created:: 3\n  - why?\n    type:: question\n    status:: open\n    created:: 3\n- end\n";
        let new = one(text, Change::Merge { from: 1, into: 5 });
        assert_eq!(new, "- T\n  type:: toc\n  line:: 1\n- words\n  type:: annotation\n  line:: 2\n  created:: 3\n  - why?\n    type:: question\n    status:: open\n    created:: 3\n    - ```markdown\n      so\n\n      it is\n      ```\n      type:: answer\n      by:: a\n  - and then?\n    created:: 2\n- end\n");
        // The other way round, the one to go is the later one.
        let new = one(text, Change::Merge { from: 5, into: 1 });
        assert!(new.contains("      created:: 2\n- end\n") && !new.contains("line:: 2"), "{new}");
        assert!(change(text, &[Change::Merge { from: 1, into: 2 }], NOW).is_none(), "one is in the other");
        // Its state comes back.
        let again = [Change::Raise { of: 2, ty: Type::Annotation, line: Some(4), status: None }, Change::Raise { of: 3, ty: Type::Question, line: None, status: Some("answered") }];
        let new = change("- a\n- b\n- words\n  created:: 1\n  - why?\n", &again, NOW).unwrap();
        assert_eq!(new, "- a\n- b\n- words\n  type:: annotation\n  line:: 4\n  created:: 1\n  - why?\n    type:: question\n    status:: answered\n");
    }

    /// Real files, only read: RAPP_NOTES_DIR is the directory they are in.
    #[test]
    #[ignore = "needs RAPP_NOTES_DIR"]
    fn real_ones() {
        let mut dirs = vec![std::path::PathBuf::from(std::env::var("RAPP_NOTES_DIR").expect("RAPP_NOTES_DIR"))];
        let (mut files, mut nodes, mut unsound, mut other) = (0, 0, 0, 0);
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let kind = e.file_type().unwrap();
                // What is in .notemd is the business of note.md alone, and some of it is private.
                if kind.is_dir() && ![".git", ".notemd"].iter().any(|d| e.file_name() == *d) {
                    dirs.push(e.path());
                } else if kind.is_file() && e.file_name().to_string_lossy().ends_with(".note.md") {
                    let Ok(text) = std::fs::read_to_string(e.path()) else {
                        other += 1;
                        continue;
                    };
                    files += 1;
                    let out = parse(&text);
                    nodes += out.nodes.len();
                    if !out.sound {
                        unsound += 1;
                        continue;
                    }
                    assert!(change(&text, &[], NOW).as_deref() == Some(&text), "file {files} is not the same");
                    let under = [Under { text: "a heading that is in none", line: 3 }];
                    let new = one(&text, Change::Add { under: &under, quote: "words", line: 4, kind: Type::Question, text: "why?" });
                    let head = head(&rows(&text));
                    let old: String = text.split_inclusive('\n').enumerate().filter(|(i, l)| *i >= head || !l.starts_with("updated:")).map(|(_, l)| l).collect();
                    assert!(sub(&old, &new), "file {files}: a row went");
                    assert_eq!(parse(&new).nodes.len(), out.nodes.len() + 3, "file {files}");
                }
            }
        }
        println!("{files} files, {nodes} nodes; {unsound} not to be written to, {other} no UTF-8");
    }
}
