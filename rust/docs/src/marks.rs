//! The marks of notes in the text of a document (spec 2026-12-21-rapp-live-doc-step2-design, §9.1, §9.3): {==words==}{>>note<<},
//! {>>note<<} at a place, ^^words^^. What is a mark, and what is none, goes by note.md's own expression
//! (its src/lib/outline/derive.ts): it takes them from the text on its own, and both must see the same.

use crate::anchor;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// {==words==}{>>note<<}
    Wrap,
    /// {>>note<<}
    Point,
    /// ^^words^^
    High,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub kind: Kind,
    /// Where it is, in bytes, with its signs.
    pub at: Range<usize>,
    /// The words it is on, with no spaces around them. Empty for a [Kind::Point].
    pub quote: String,
    /// What it says. Empty for a [Kind::High].
    pub note: String,
}

/// One mark, where its parts are.
#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub kind: Kind,
    pub at: Range<usize>,
    pub words: Range<usize>,
    pub note: Range<usize>,
}

impl Token {
    fn mark(&self, md: &str) -> Mark {
        let quote = md[self.words.clone()].trim().to_string();
        Mark { kind: self.kind, at: self.at.clone(), quote, note: md[self.note.clone()].to_string() }
    }
}

/// A line without its line end, and whether it is of the front matter or of a fenced code block: marks there are none.
pub(crate) struct Line {
    pub at: Range<usize>,
    pub code: bool,
}

pub(crate) fn lines(md: &str) -> Vec<Line> {
    let mut at = 0;
    let mut out: Vec<Line> = md
        .split('\n')
        .map(|l| {
            let line = Line { at: at..at + l.len(), code: false };
            at += l.len() + 1;
            line
        })
        .collect();
    let text = |l: &Line| md[l.at.clone()].trim_end_matches('\r');
    let mut from = 0;
    if text(&out[0]).trim_start_matches('\u{feff}') == "---" {
        from = out.iter().skip(1).position(|l| text(l) == "---").map_or(0, |i| i + 2);
    }
    let mut fence = false;
    for (i, line) in out.iter_mut().enumerate() {
        let t = md[line.at.clone()].trim();
        let mark = i >= from && (t.starts_with("```") || t.starts_with("~~~"));
        line.code = i < from || fence || mark;
        fence ^= mark;
    }
    out
}

/// The marks in one line that starts at `base`, and the other things in it (==words==, [[page]]) that a mark inside of is none.
fn scan(line: &str, base: usize) -> (Vec<Token>, Vec<Range<usize>>) {
    let (mut marks, mut others) = (vec![], vec![]);
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '=';
    // From the first `sign` after at least one letter from `from` on, when `whole` is there.
    let until = |from: usize, sign: char, whole: &str| {
        let end = from + line[from..].find(sign)?;
        (end > from && line[end..].starts_with(whole)).then_some(end)
    };
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let token = |kind, len: usize, words: Range<usize>, note: Range<usize>| Token {
            kind,
            at: base + i..base + i + len,
            words: base + words.start..base + words.end,
            note: base + note.start..base + note.end,
        };
        let found = if rest.starts_with("{==") {
            until(i + 3, '=', "==}{>>").and_then(|end| {
                let note = end + 6;
                let close = note + line[note..].find("<<}").filter(|&n| !line[note..note + n].contains(ENDS))?;
                Some((close + 3, Some(token(Kind::Wrap, close + 3 - i, i + 3..end, note..close))))
            })
        } else if rest.starts_with("{>>") {
            let note = i + 3;
            let close = line[note..].find("<<}").map(|n| note + n).filter(|&c| !line[note..c].contains(ENDS));
            close.map(|c| (c + 3, Some(token(Kind::Point, c + 3 - i, i..i, note..c))))
        } else if rest.starts_with("^^") {
            until(i + 2, '^', "^^").map(|e| (e + 2, Some(token(Kind::High, e + 2 - i, i + 2..e, e..e))))
        } else if let Some(words) = rest.strip_prefix("==") {
            let open = !line[..i].ends_with(word) && !words.starts_with(char::is_whitespace);
            let end = if open { until(i + 2, '=', "==") } else { None };
            end.filter(|e| !line[e + 2..].starts_with(word)).map(|e| (e + 2, None))
        } else if rest.starts_with("[[") {
            until(i + 2, ']', "]]").map(|e| (e + 2, None))
        } else {
            None
        };
        match found {
            Some((end, t)) => {
                match t {
                    // Nothing but spaces in it: note.md passes over it.
                    Some(t) if t.kind != Kind::Point && line[t.words.start - base..t.words.end - base].trim().is_empty() => {}
                    Some(t) => marks.push(t),
                    None => others.push(base + i..base + end),
                }
                i = end;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    (marks, others)
}

pub(crate) fn tokens(md: &str) -> Vec<Token> {
    lines(md).iter().filter(|l| !l.code).flat_map(|l| scan(&md[l.at.clone()], l.at.start).0).collect()
}

/// The ==words== and [[pages]] in one line.
pub(crate) fn others(line: &str) -> Vec<Range<usize>> {
    scan(line, 0).1
}

/// The marks in `md`, in their order; none of the front matter and of fenced code.
pub fn find(md: &str) -> Vec<Mark> {
    tokens(md).iter().map(|t| t.mark(md)).collect()
}

/// A text without the signs and the words of its notes. Highlights stay as they are.
pub struct Plain {
    pub text: String,
    /// Where each byte of it is in the text it is from.
    pub map: Vec<usize>,
}

impl Plain {
    /// Where `at`, some bytes of the plain text, is in the text it is from: from its first letter to its last one.
    pub fn of(&self, at: &Range<usize>, md: &str) -> Range<usize> {
        if at.is_empty() {
            let p = self.map.get(at.start).copied().unwrap_or(md.len());
            return p..p;
        }
        self.map[at.start]..self.map[at.end - 1] + 1
    }
}

pub fn plain(md: &str) -> Plain {
    strip(md, &tokens(md))
}

pub(crate) fn strip(md: &str, tokens: &[Token]) -> Plain {
    let mut out = Plain { text: String::with_capacity(md.len()), map: Vec::with_capacity(md.len()) };
    let mut add = |r: Range<usize>| {
        out.text.push_str(&md[r.clone()]);
        out.map.extend(r);
    };
    let mut from = 0;
    for t in tokens.iter().filter(|t| t.kind != Kind::High) {
        add(from..t.at.start);
        add(t.words.clone());
        from = t.at.end;
    }
    add(from..md.len());
    out
}

/// Line ends, in note.md's expression too: no note goes over one.
const ENDS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoMark {
    /// In code, in the front matter, in HTML; or a highlight that cannot be written.
    NoPlace,
    /// There is a note on these words already.
    Overlap,
}

/// A note's words as they can stand in a mark: on one line, and with nothing in them that ends it (as note.md cleans them).
/// In a table a bar would end the cell.
pub fn clean_note(s: &str, in_table: bool) -> String {
    let mut s = s.trim().replace("\r\n", " ").replace(ENDS, " ").replace("<<}", "< <}");
    if in_table {
        s = s.replace('|', "｜");
    }
    // In a companion file a line that starts so opens a fence, and all below it would be in it.
    if s.starts_with("```") {
        s.insert(0, ' ');
    }
    s
}

/// `md` with a mark on `quote` (bytes of `md`); see [place].
pub fn put(md: &str, quote: Range<usize>, kind: Kind, note: &str) -> Result<String, NoMark> {
    place(md, quote, kind, note).map(|(md, _)| md)
}

/// `md` with a mark on `quote`, and the mark. Words that cannot stand in a mark (spec §9.3), and words where the signs would
/// break what is around them, get a [Kind::Point] behind them.
pub fn place(md: &str, quote: Range<usize>, kind: Kind, note: &str) -> Result<(String, Mark), NoMark> {
    let words = md.get(quote.clone()).ok_or(NoMark::NoPlace)?;
    let start = quote.start + (words.len() - words.trim_start().len());
    let end = quote.start + words.trim_end().len();
    if start >= end {
        return Err(NoMark::NoPlace);
    }
    let all = tokens(md);
    let meets = |t: &&Token| t.at.start < end && start < t.at.end;
    if all.iter().filter(|t| t.kind != Kind::High || kind == Kind::High).any(|t| meets(&t)) {
        return Err(NoMark::Overlap);
    }
    let lines = lines(md);
    let line_of = |at: usize| lines.partition_point(|l| l.at.end < at);
    let (first, last) = (line_of(start), line_of(end));
    let shut = shut(md, &lines);
    if shut[first] || shut[last] {
        return Err(NoMark::NoPlace);
    }
    let line = &lines[last];
    let in_table = in_table(md, &lines, last);
    let text = &md[line.at.clone()];
    if in_table && is_delimiter(text) {
        return Err(NoMark::NoPlace);
    }
    let own = line.at.start + content(text);
    if end <= own {
        return Err(NoMark::NoPlace);
    }
    let whole = whole(text, line.at.start);
    let inside = |p: usize| whole.iter().find(|r| r.start < p && p < r.end);
    if kind == Kind::High {
        let start = if first == last { start.max(own) } else { start };
        let words = &md[start..end];
        let barred = words.contains('^') || words.contains(ENDS) || in_table && words.contains('|') || lone(words);
        if barred || inside(start).is_some() || inside(end).is_some() {
            return Err(NoMark::NoPlace);
        }
        let new = format!("{}^^{words}^^{}", &md[..start], &md[end..]);
        return made(md, new, start).ok_or(NoMark::NoPlace);
    }
    let note = clean_note(note, in_table);
    let words = &md[start..end];
    let wraps = kind == Kind::Wrap
        && start >= own
        && !words.contains('=')
        && !words.contains(ENDS)
        && !words.starts_with("```")
        && !(in_table && words.contains('|'))
        && !lone(words)
        && inside(start).is_none()
        && inside(end).is_none()
        && !all.iter().any(|t| meets(&t));
    if wraps {
        let new = format!("{}{{=={words}==}}{{>>{note}<<}}{}", &md[..start], &md[end..]);
        if let Some(done) = made(md, new, start) {
            return Ok(done);
        }
    }
    let mut at = end;
    while let Some(r) = inside(at) {
        at = r.end;
    }
    // Behind the last bar of a row there is no cell.
    if in_table && md[at..line.at.end].trim().is_empty() && md[..at].ends_with('|') {
        at -= 1;
    }
    let new = format!("{}{{>>{note}<<}}{}", &md[..at], &md[at..]);
    made(md, new, at).ok_or(NoMark::NoPlace)
}

/// `new`, which is `old` with one more mark at `at`, when that is what everyone will read in it.
fn made(old: &str, new: String, at: usize) -> Option<(String, Mark)> {
    let mut marks = find(&new);
    let i = marks.iter().position(|m| m.at.start == at)?;
    let own = marks.remove(i);
    let same = |a: &Mark, b: &Mark| a.kind == b.kind && a.quote == b.quote && a.note == b.note;
    let before = find(old);
    (before.len() == marks.len() && before.iter().zip(&marks).all(|(a, b)| same(a, b))).then_some((new, own))
}

/// One half of a pair is in `words` and the other is not: signs around them would break bold text or a link.
fn lone(words: &str) -> bool {
    let odd = |s: &str| words.matches(s).count() % 2 == 1;
    odd("**") || odd("__") || odd("~~") || odd("`") || odd("$$") || words.matches('[').count() != words.matches(']').count()
}

/// Which lines take no mark: code, front matter, HTML blocks, formulas on their own lines.
fn shut(md: &str, lines: &[Line]) -> Vec<bool> {
    let mut out: Vec<bool> = lines.iter().map(|l| l.code).collect();
    let text = |i: usize| &md[lines[i].at.clone()];
    let mut in_list = false;
    let mut i = 0;
    while i < lines.len() {
        let line = text(i);
        let t = line.trim();
        if out[i] || t.is_empty() {
            i += 1;
            continue;
        }
        let blank_before = i == 0 || text(i - 1).trim().is_empty();
        let deep = line.starts_with("    ") || line.starts_with('\t');
        if !deep && !line.starts_with(' ') {
            in_list = content(line) > 0 && !line.starts_with('#');
        }
        // Behind an empty line and outside a list, a line this deep is code, and so are the deep ones after it.
        if deep && !in_list && (blank_before || out[i - 1]) {
            out[i] = true;
            i += 1;
            continue;
        }
        let end = if t.starts_with("$$") && t.matches("$$").count() == 1 {
            Some("$$")
        } else {
            html_block(t, blank_before)
        };
        let Some(end) = end else {
            i += 1;
            continue;
        };
        let from = i;
        while i < lines.len() && !lines[i].code {
            let t = text(i).trim().to_ascii_lowercase();
            if end.is_empty() && t.is_empty() {
                break;
            }
            out[i] = true;
            i += 1;
            let rest = if i - 1 == from { &t[2..] } else { &t[..] };
            if !end.is_empty() && rest.contains(end) {
                break;
            }
        }
    }
    out
}

const HTML_BLOCKS: &str = " address article aside base basefont blockquote body caption center col colgroup dd details dialog dir div dl dt \
fieldset figcaption figure footer form frame frameset h1 h2 h3 h4 h5 h6 head header hr html iframe legend li link main menu menuitem nav \
noframes ol optgroup option p param search section summary table tbody td tfoot th thead title tr track ul ";

/// What ends the HTML block that `t` starts, "" for an empty line; none when it starts none (CommonMark §4.6).
fn html_block(t: &str, blank_before: bool) -> Option<&'static str> {
    let rest = t.strip_prefix('<')?;
    if rest.starts_with("!--") {
        return Some("-->");
    }
    if rest.starts_with('?') {
        return Some("?>");
    }
    if rest.starts_with('!') {
        return Some(">");
    }
    let name = rest.trim_start_matches('/');
    let name = &name[..name.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(name.len())];
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "" => return None,
        "pre" if !rest.starts_with('/') => return Some("</pre>"),
        "script" if !rest.starts_with('/') => return Some("</script>"),
        "style" if !rest.starts_with('/') => return Some("</style>"),
        "textarea" if !rest.starts_with('/') => return Some("</textarea>"),
        _ => {}
    }
    let block = HTML_BLOCKS.contains(&format!(" {name} "));
    // Any other tag, alone on its line. <https://example.com> is a link.
    let alone = blank_before && t.find('>') == Some(t.len() - 1) && !rest[name.len()..].starts_with([':', '@']);
    (block || alone).then_some("")
}

/// Where the words of a line start: behind the signs of quotes, lists, tasks and headings.
fn content(line: &str) -> usize {
    let mut at = 0;
    loop {
        let rest = &line[at..];
        let t = rest.trim_start_matches([' ', '\t']);
        let skipped = rest.len() - t.len();
        let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let hashes = t.len() - t.trim_start_matches('#').len();
        let spaced = |n: usize| t[n..].starts_with([' ', '\t']);
        let sign = if t.starts_with('>') {
            1
        } else if t.starts_with(['-', '*', '+']) && spaced(1) {
            2
        } else if (1..=9).contains(&digits) && t[digits..].starts_with(['.', ')']) && spaced(digits + 1) {
            digits + 2
        } else if (1..=6).contains(&hashes) && spaced(hashes) {
            hashes + 1
        } else if at > 0 && ["[ ] ", "[x] ", "[X] "].iter().any(|b| t.starts_with(b)) {
            4
        } else {
            return at + skipped;
        };
        at += skipped + sign;
    }
}

fn is_delimiter(line: &str) -> bool {
    let t = line.trim().trim_start_matches(['>', ' ']);
    t.contains('-') && t.contains('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn in_table(md: &str, lines: &[Line], i: usize) -> bool {
    let text = |i: usize| &md[lines[i].at.clone()];
    let row = |i: usize| !lines[i].code && text(i).contains('|');
    if !row(i) {
        return false;
    }
    let from = (0..i).rev().take_while(|&k| row(k)).last().unwrap_or(i);
    (from..lines.len()).take_while(|&k| row(k)).any(|k| is_delimiter(text(k)) && k <= i + 1)
}

/// What in a line is one thing, and falls apart with signs in it: code, formulas, links' addresses, tags, highlights, [[page]].
fn whole(line: &str, base: usize) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    let mut i = 0;
    while i < line.len() {
        let rest = &line[i..];
        let run = |c: char| rest.len() - rest.trim_start_matches(c).len();
        let end = if let Some(escaped) = rest.strip_prefix('\\') {
            i += 1 + escaped.chars().next().map_or(0, char::len_utf8);
            continue;
        } else if rest.starts_with('`') {
            let n = run('`');
            let mut from = n;
            let close = loop {
                let Some(at) = rest[from..].find('`').map(|k| from + k) else { break None };
                let m = rest[at..].len() - rest[at..].trim_start_matches('`').len();
                if m == n {
                    break Some(at + n);
                }
                from = at + m;
            };
            if close.is_none() {
                i += n;
                continue;
            }
            close
        } else if rest.starts_with('$') {
            let n = run('$').min(2);
            let sign = &rest[..n];
            rest[n..].find(sign).filter(|&k| k > 0).map(|k| n + k + n).filter(|&e| {
                let next = rest[e..].chars().next();
                next.is_none_or(|c| c.is_whitespace() || "?!.,:？！。，：".contains(c))
            })
        } else if rest.starts_with("](") {
            let mut deep = 0;
            rest.char_indices().skip(1).find_map(|(k, c)| {
                deep += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                (deep == 0).then_some(k + 1)
            })
        } else if rest.starts_with('<') && rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            rest.find('>').map(|k| k + 1)
        } else if rest.starts_with("http://") || rest.starts_with("https://") {
            let stop = |c: char| c.is_whitespace() || !c.is_ascii() || "<>()[]{}|\"'".contains(c);
            rest.find(stop).or(Some(rest.len()))
        } else {
            None
        };
        match end {
            Some(e) => {
                out.push(base + i..base + i + e);
                i += e;
            }
            None => i += line[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    let (marks, others) = scan(line, base);
    out.extend(marks.into_iter().map(|t| t.at));
    out.extend(others);
    out
}

/// The notes that were in `old` put back into `new_plain`, the words that take its place: each on the words it was on. Second:
/// those whose words are not there any more, or which could be on several.
pub fn put_back(new_plain: &str, old: &str) -> (String, Vec<Mark>) {
    let all = tokens(old);
    restore(new_plain, old, &all)
}

/// [put_back] with the marks of `old` known: `tokens`' ranges are bytes of `old`.
pub(crate) fn restore(new_plain: &str, old: &str, tokens: &[Token]) -> (String, Vec<Mark>) {
    let was = strip(old, tokens);
    let (old_plain, map) = (was.text.as_str(), &was.map);
    let head: usize = old_plain.chars().zip(new_plain.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    let most = old_plain.len().min(new_plain.len()) - head;
    let mut tail = 0;
    for (a, b) in old_plain.chars().rev().zip(new_plain.chars().rev()) {
        if a != b || tail + a.len_utf8() > most {
            break;
        }
        tail += a.len_utf8();
    }
    let mut placed: Vec<(Range<usize>, &Token)> = vec![];
    let mut lost = vec![];
    let own = find(new_plain).iter().filter(|m| m.kind != Kind::High).count();
    let write = |placed: &[(Range<usize>, &Token)]| {
        let mut out = String::new();
        let mut from = 0;
        for (r, t) in placed {
            out.push_str(&new_plain[from..r.start]);
            let note = &old[t.note.clone()];
            match t.kind {
                Kind::Wrap => out.push_str(&format!("{{=={}==}}{{>>{note}<<}}", &new_plain[r.clone()])),
                _ => out.push_str(&format!("{{>>{note}<<}}")),
            }
            from = r.end;
        }
        out.push_str(&new_plain[from..]);
        out
    };
    for t in tokens.iter().filter(|t| t.kind != Kind::High) {
        // Where its words were in the old plain text; a place, for a point.
        let from = map.partition_point(|&m| m < if t.kind == Kind::Wrap { t.words.start } else { t.at.start });
        let was = from..from + t.words.len();
        let spot = if was.end <= head {
            Some(was.clone())
        } else if was.start + usize::from(t.kind == Kind::Wrap) > old_plain.len() - tail {
            // A place belongs to what is before it: that must be the same too.
            let by = |p: usize| p + new_plain.len() - old_plain.len();
            Some(by(was.start)..by(was.end))
        } else if t.kind == Kind::Wrap {
            by_words(new_plain, old_plain, &was)
        } else {
            None
        };
        let kept = spot.and_then(|r| {
            let at = placed.partition_point(|(p, _)| p.start <= r.start);
            let free = (at == 0 || placed[at - 1].0.end <= r.start) && placed.get(at).is_none_or(|(p, _)| r.end <= p.start);
            let mut next = placed.clone();
            next.insert(at, (r, t));
            let found = find(&write(&next));
            let n = found.iter().filter(|m| m.kind != Kind::High).count();
            (free && n == own + next.len()).then_some(next)
        });
        match kept {
            Some(next) => placed = next,
            None => lost.push(t.mark(old)),
        }
    }
    (write(&placed), lost)
}

/// Where the words at `was` of `old` are in `new`, another version of the same paragraph.
fn by_words(new: &str, old: &str, was: &Range<usize>) -> Option<Range<usize>> {
    const NEIGHBOURS: usize = 30;
    let words = &old[was.clone()];
    let mut there = new.match_indices(words);
    let only = there.next().filter(|_| there.next().is_none() && old.matches(words).count() == 1);
    // Four letters that are in both just once are the same ones: it is one paragraph. No part of a longer English word.
    if let Some((at, _)) = only {
        let letter = |c: char| c.is_ascii_alphanumeric();
        let cut = |a: &str, b: &str| a.ends_with(letter) && b.starts_with(letter);
        let end = at + words.len();
        if words.trim().chars().count() >= 4 && !cut(&new[..at], words) && !cut(words, &new[end..]) {
            return Some(at..end);
        }
    }
    let want = anchor::Want {
        quote: words,
        heading: "",
        before: anchor::last(&old[..was.start], NEIGHBOURS),
        after: anchor::first(&old[was.end..], NEIGHBOURS),
        line_hash: None,
    };
    match anchor::find(new, &want) {
        anchor::Found::At(r) => Some(r),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Sample {
        name: String,
        md: String,
        plain: String,
        marks: Vec<Given>,
    }
    #[derive(serde::Deserialize, Debug, PartialEq)]
    struct Given {
        kind: String,
        quote: String,
        note: String,
    }

    fn given(m: &Mark) -> Given {
        let kind = match m.kind {
            Kind::Wrap => "wrap",
            Kind::Point => "point",
            Kind::High => "high",
        };
        Given { kind: kind.into(), quote: m.quote.clone(), note: m.note.clone() }
    }

    fn at(md: &str, words: &str) -> Range<usize> {
        let start = md.find(words).unwrap_or_else(|| panic!("{words} is not in {md}"));
        start..start + words.len()
    }

    #[test]
    fn every_sample() {
        let samples: Vec<Sample> = serde_json::from_str(include_str!("../tests/fixtures/marks.json")).unwrap();
        assert!(samples.len() >= 20);
        for s in samples {
            assert_eq!(find(&s.md).iter().map(given).collect::<Vec<_>>(), s.marks, "{}", s.name);
            let p = plain(&s.md);
            assert_eq!(p.text, s.plain, "{}", s.name);
            assert_eq!(p.map.len(), p.text.len());
            assert!(p.text.bytes().zip(&p.map).all(|(b, &i)| s.md.as_bytes()[i] == b), "{}", s.name);
            for m in find(&s.md) {
                assert!(s.md[m.at.clone()].contains(&m.quote) && s.md[m.at].ends_with(['}', '^']), "{}", s.name);
            }
        }
    }

    #[test]
    fn put_then_find() {
        let mut md = "# T\n\n先换缓存，再换数据库。Then wait a day.\n\n- one\n- two **bold** three\n".to_string();
        let given = [("再换数据库", "能不能\r\n再拆小？"), ("wait a day", "a <<} b"), ("one", ""), ("**bold** three", "n|m")];
        for (words, note) in given {
            let (new, mark) = place(&md, at(&md, words), Kind::Wrap, note).unwrap();
            assert_eq!((mark.kind, mark.quote.as_str()), (Kind::Wrap, words));
            assert_eq!(&new[mark.at.clone()], format!("{{=={words}==}}{{>>{}<<}}", mark.note));
            md = new;
        }
        let notes: Vec<(String, String)> = find(&md).into_iter().map(|m| (m.quote, m.note)).collect();
        let want = [("再换数据库", "能不能 再拆小？"), ("wait a day", "a < <} b"), ("one", ""), ("**bold** three", "n|m")];
        assert_eq!(notes, want.map(|(a, b)| (a.to_string(), b.to_string())));
        assert_eq!(plain(&md).text, "# T\n\n先换缓存，再换数据库。Then wait a day.\n\n- one\n- two **bold** three\n");
        assert_eq!(put("a b c", 2..3, Kind::High, "").unwrap(), "a ^^b^^ c");
        assert_eq!(put("a b c", 1..4, Kind::Wrap, "n").unwrap(), "a {==b==}{>>n<<} c", "no spaces in it");
        // A note that ends in its own sign, or starts as a fence does.
        for note in ["a <", "a <<", "```js x"] {
            let (_, m) = place("one word", 4..8, Kind::Wrap, note).unwrap();
            assert_eq!(m.note.trim(), note);
            assert!(!m.note.starts_with("```"));
        }
    }

    #[test]
    fn equals_and_line_ends_go_to_a_point() {
        assert_eq!(put("x a=b y\n", 2..5, Kind::Wrap, "n").unwrap(), "x a=b{>>n<<} y\n");
        assert_eq!(put("one\n\ntwo three\n", 0..8, Kind::Wrap, "n").unwrap(), "one\n\ntwo{>>n<<} three\n");
        assert_eq!(put("a b", 0..1, Kind::Point, "n").unwrap(), "a{>>n<<} b");
    }

    /// Signs there would break the text for whoever reads it next.
    #[test]
    fn what_is_one_thing_stays_whole() {
        for (md, words, want) in [
            ("run `make all` now", "make", "run `make all`{>>n<<} now"),
            ("run `make all` now", "`make all`", "run {==`make all`==}{>>n<<} now"),
            ("see [a page](http://x.y/z) ok", "page](http://x", "see [a page](http://x.y/z){>>n<<} ok"),
            ("see http://x.y/z ok", "x.y", "see http://x.y/z{>>n<<} ok"),
            ("a **b c** d", "c** d", "a **b c** d{>>n<<}"),
            ("a [[page one]] b", "page", "a [[page one]]{>>n<<} b"),
            ("a ^^b c^^ d", "b", "a ^^b c^^{>>n<<} d"),
            ("a ^^b c^^ d", "a ^^b c^^", "a ^^b c^^{>>n<<} d"),
            ("- one\n- two", "- two", "- one\n- two{>>n<<}"),
            ("## A title", "## A title", "## A title{>>n<<}"),
            ("so $x+y$ is", "x+y", "so $x+y${>>n<<} is"),
        ] {
            assert_eq!(put(md, at(md, words), Kind::Wrap, "n").as_deref(), Ok(want), "{words}");
        }
        assert_eq!(put("`make all`", 1..5, Kind::High, ""), Err(NoMark::NoPlace));
        assert_eq!(put("a^b", 0..3, Kind::High, ""), Err(NoMark::NoPlace));
        assert_eq!(put("a\nb", 0..3, Kind::High, ""), Err(NoMark::NoPlace));
    }

    #[test]
    fn a_bar_in_a_table() {
        let md = "| a | b |\n| --- | --- |\n| one | two |\n\nx | y\n";
        assert_eq!(put(md, at(md, "one"), Kind::Wrap, "p|q").unwrap(), md.replace("one", "{==one==}{>>p｜q<<}"));
        assert_eq!(put(md, at(md, "one | two"), Kind::Wrap, "n").unwrap(), md.replace("two", "two{>>n<<}"));
        assert_eq!(put(md, at(md, "one | two |"), Kind::Wrap, "n").unwrap(), md.replace("two ", "two {>>n<<}"));
        assert_eq!(put(md, at(md, "| --- |"), Kind::Wrap, "n"), Err(NoMark::NoPlace));
        // No table: a bar is a bar.
        assert_eq!(put(md, at(md, "y"), Kind::Wrap, "p|q").unwrap(), md.replace('y', "{==y==}{>>p|q<<}"));
    }

    #[test]
    fn no_place_in_code_or_front_matter() {
        let md = "---\ntitle: one\n---\n\n```\ntwo\n```\n\n<div>\nthree\n</div>\n\n    four\n\n$$\nfive\n$$\n\n<!-- six\n\nsix2 -->\n\n- a\n\n    seven\n\n<b>eight</b> it is\n\n<https://x.y> nine\n";
        for words in ["one", "two", "three", "four", "five", "six", "six2"] {
            assert_eq!(put(md, at(md, words), Kind::Wrap, "n"), Err(NoMark::NoPlace), "{words}");
            assert_eq!(put(md, at(md, words), Kind::Point, "n"), Err(NoMark::NoPlace), "{words}");
        }
        for words in ["seven", "eight", "nine"] {
            assert_eq!(put(md, at(md, words), Kind::Wrap, "n").unwrap(), md.replace(words, &format!("{{=={words}==}}{{>>n<<}}")));
        }
        assert_eq!(put("a  b", 1..3, Kind::Wrap, "n"), Err(NoMark::NoPlace), "only spaces");
        assert_eq!(put("aé", 0..2, Kind::Wrap, "n"), Err(NoMark::NoPlace), "in the middle of a letter");
    }

    #[test]
    fn over_another_is_overlap() {
        let md = "a {==b c==}{>>1<<} d{>>2<<} e";
        for words in ["b", "a {==b", "c==}{>>1<<} d", "d{>>2<<} e"] {
            assert_eq!(put(md, at(md, words), Kind::Wrap, "n"), Err(NoMark::Overlap), "{words}");
        }
        assert_eq!(put(md, at(md, "d"), Kind::Wrap, "n").unwrap(), "a {==b c==}{>>1<<} {==d==}{>>n<<}{>>2<<} e");
        assert_eq!(put("^^a^^", 2..3, Kind::High, ""), Err(NoMark::Overlap));
    }

    #[test]
    fn marks_go_back_around_their_words() {
        let back = |new: &str, old: &str| {
            let (text, lost) = put_back(new, old);
            assert_eq!(plain(&text).text, new, "only marks are added");
            (text, lost.into_iter().map(|m| m.note).collect::<Vec<_>>())
        };
        // Still there, and more behind it.
        let old = "{==先换缓存==}{>>1<<}。";
        assert_eq!(back("先换缓存，观察一天。", old), ("{==先换缓存==}{>>1<<}，观察一天。".into(), vec![]));
        // Not there any more: it is told, and nothing of it is left in the text.
        assert_eq!(back("先换数据库。", old), ("先换数据库。".into(), vec!["1".to_string()]));
        // Something else before and behind.
        let old = "Now {==wait a day==}{>>1<<} please.";
        assert_eq!(back("First wait a day, then go!", old), ("First {==wait a day==}{>>1<<}, then go!".into(), vec![]));
        // Places, and several on one line.
        let old = "one{>>1<<} {==two==}{>>2<<} three{>>3<<}{>>4<<}";
        assert_eq!(back("one {==two==}{>>2<<}".replace("{==two==}{>>2<<}", "two and three").as_str(), old).0, "one{>>1<<} {==two==}{>>2<<} and three{>>3<<}{>>4<<}");
        // One small word that is in there twice, or in a longer one.
        assert_eq!(back("x concat y", "a {==cat==}{>>1<<} b"), ("x concat y".into(), vec!["1".to_string()]));
        assert_eq!(back("x cat, cat y", "a {==cat==}{>>1<<} b"), ("x cat, cat y".into(), vec!["1".to_string()]));
        // A highlight is text.
        assert_eq!(back("a ^^b^^ c d", "a ^^b^^ c{>>1<<}"), ("a ^^b^^ c{>>1<<} d".into(), vec![]));
        assert_eq!(back("", "{==a==}{>>1<<}"), (String::new(), vec!["1".to_string()]));
    }
}
