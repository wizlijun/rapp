//! Three-way merge of a document (spec 2026-12-24-rapp-live-doc-step3-design, §4): what it was when a change was begun
//! (`base`), what it is now (`now`) and what comes (`mine`). Block by block first, then sentence by sentence in a block
//! both changed: only a sentence both changed, and not to the same, is a clash. The marks of notes are left out, and come
//! back from `now` only. Only computes, like [crate::edit]: it reads and writes no file.

use crate::{anchor, marks};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// What a merge makes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merged {
    /// The whole text, marks put back, with the line ends of `now`. Where it clashes it is as `now` has it.
    pub text: String,
    /// Where it did not come together, in the order of `now`. Empty: it did.
    pub clashes: Vec<Clash>,
    /// Marks of `now` whose words are not there any more: they hang, or are put back (step 2 spec §9.4).
    pub lost: Vec<marks::Mark>,
}

/// One place that did not come together. No marks are in any of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clash {
    /// The nearest heading above it in `now`, "" for none.
    pub heading: String,
    /// The sentence (or the block) in `base`.
    pub was: String,
    /// What came; empty: it went.
    pub mine: String,
    /// What the file has; empty: it went.
    pub now: String,
    /// At most [AROUND] letters of `now` before it and after it.
    pub before: String,
    pub after: String,
    /// For a sentence: the block it is in, as each of the three has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub para: Option<Para>,
    /// The whole block clashes: gone on one side and changed on the other, or code.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
}

impl Clash {
    /// Whether it is one the count found (spec §4.1 step 5): a sentence one side added is in nothing that came together.
    pub fn counted(&self) -> bool {
        self.whole && self.was.is_empty() && self.heading.is_empty() && self.para.is_none() && self.before.is_empty() && self.after.is_empty()
    }
}

/// One block as each of the three has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Para {
    pub was: String,
    pub mine: String,
    pub now: String,
}

/// So many letters around a clash are kept.
pub const AROUND: usize = 200;

/// `text` as merging wants it: without the mark at the beginning, and every line end one `\n`.
pub fn bare(text: &str) -> Cow<'_, str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.contains("\r\n") { Cow::Owned(text.replace("\r\n", "\n")) } else { Cow::Borrowed(text) }
}

/// `new`, made of [bare] of `orig`, as `orig` is: what is the same at both ends keeps its very bytes, and what is new gets
/// the line ends `orig` has.
pub fn dressed(orig: &str, new: &str) -> String {
    let head = orig.len() - orig.strip_prefix('\u{feff}').unwrap_or(orig).len();
    let was = bare(orig);
    if !orig.contains("\r\n") {
        return format!("{}{new}", &orig[..head]);
    }
    let same = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|(x, y)| x == y).count();
    let mut front = same(&mut was.bytes().zip(new.bytes()));
    // Not in the middle of a letter.
    while !new.is_char_boundary(front) || !was.is_char_boundary(front) {
        front -= 1;
    }
    let most = was.len().min(new.len()) - front;
    let mut back = same(&mut was.bytes().rev().zip(new.bytes().rev()).take(most));
    while !new.is_char_boundary(new.len() - back) || !was.is_char_boundary(was.len() - back) {
        back -= 1;
    }
    // Where in `orig` a place in `was` is: each `\r\n` before it is one longer.
    let place = |at: usize| {
        let (mut i, mut j) = (head, 0);
        let b = orig.as_bytes();
        while j < at {
            i += if b[i] == b'\r' && b.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
            j += 1;
        }
        i
    };
    let mut out = String::with_capacity(new.len() + new.len() / 16);
    out.push_str(&orig[..place(front)]);
    for c in new[front..new.len() - back].chars() {
        if c == '\n' {
            out.push('\r');
        }
        out.push(c);
    }
    out.push_str(&orig[place(was.len() - back)..]);
    out
}

// ---- blocks and sentences -------------------------------------------------------------------------------------------------

/// The top-level blocks of `text` (as [bare] leaves it, marks or none): each from the start of its first line to the end of
/// its last one, the line end left out. Empty lines are between them; a fenced code block and the front matter are one block,
/// empty lines and all.
pub fn blocks(text: &str) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    // Whether the line before was code; None: it was empty.
    let mut last: Option<bool> = None;
    for l in marks::lines(text) {
        if !l.code && text[l.at.clone()].trim().is_empty() {
            last = None;
            continue;
        }
        match out.last_mut() {
            Some(b) if last == Some(l.code) => b.end = l.at.end,
            _ => out.push(l.at.clone()),
        }
        last = Some(l.code);
    }
    out
}

/// Where the sentences of `block` are (spec §4.2), every byte in one, in order: code, the front matter, HTML, formulas and
/// tables by lines; other blocks by lines, and in a line after what ends a sentence.
pub fn units(block: &str) -> Vec<Range<usize>> {
    let (lines, mut out, mut at) = (by_lines(block), vec![], 0);
    for line in block.split_inclusive('\n') {
        if lines {
            out.push(at..at + line.len());
        } else {
            sentences(line, at, &mut out);
        }
        at += line.len();
    }
    out
}

/// Whether `block` is a fenced code block.
pub(crate) fn fenced(block: &str) -> bool {
    let t = block.trim_start();
    t.starts_with("```") || t.starts_with("~~~")
}

/// Whether `block` goes by lines only.
pub(crate) fn by_lines(block: &str) -> bool {
    let first = block.lines().next().unwrap_or("").trim_start_matches('\u{feff}');
    let t = first.trim_start();
    let front = first.trim_end() == "---" && block.lines().skip(1).any(|l| l.trim_end() == "---");
    let indented = block.lines().all(|l| l.starts_with("    ") || l.starts_with('\t'));
    fenced(block) || front || t.starts_with('<') || t.starts_with("$$") || indented || block.lines().any(delimiter)
}

/// The line under the head of a table.
fn delimiter(line: &str) -> bool {
    let t = line.trim().trim_start_matches(['>', ' ']);
    t.contains('-') && t.contains('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// What ends a sentence wherever it is.
const FULL: &str = "。！？；";
/// What ends one before a space.
const HALF: &str = "!?;";
/// What closes after the end of a sentence and goes with it.
const CLOSE: &str = "”’」』）)]】》〉\"'*_";

/// The sentences of `line`, which starts at `base`: each with the signs that end it, what closes after them, and the
/// spaces after.
fn sentences(line: &str, base: usize, out: &mut Vec<Range<usize>>) {
    let cs: Vec<(usize, char)> = line.char_indices().collect();
    let (mut start, mut k) = (0, 0);
    while k < cs.len() {
        let (at, c) = cs[k];
        let (full, half, dot) = (FULL.contains(c), HALF.contains(c), c == '.');
        if !(full || half || dot) {
            k += 1;
            continue;
        }
        let mut e = k + 1;
        while e < cs.len() && (FULL.contains(cs[e].1) || HALF.contains(cs[e].1) || cs[e].1 == '.' || CLOSE.contains(cs[e].1)) {
            e += 1;
        }
        let mut w = e;
        while w < cs.len() && cs[w].1.is_whitespace() {
            w += 1;
        }
        // Only spaces after it: the last one of the line.
        if w >= cs.len() {
            break;
        }
        let spaced = w > e;
        let next = cs[w].1;
        let cut = full
            || half && spaced
            || dot && spaced && (next.is_uppercase() || next.is_alphabetic() && next as u32 > 0x24f) && !numbered(&line[start..at]);
        if cut {
            out.push(base + start..base + cs[w].0);
            start = cs[w].0;
        }
        k = w.max(k + 1);
    }
    out.push(base + start..base + line.len());
}

/// Whether `s`, before a dot, is the number of a list item or of a heading: "1", "## 2", "> 3.1".
fn numbered(s: &str) -> bool {
    let t = s.trim_start_matches(|c: char| c.is_whitespace() || "#>-*+".contains(c));
    !t.is_empty() && t.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The sentences of `block`, without the spaces around them; none empty.
fn sentences_of(block: &str) -> impl Iterator<Item = &str> {
    units(block).into_iter().map(move |r| block[r].trim()).filter(|s| !s.is_empty())
}

// ---- what is the same -----------------------------------------------------------------------------------------------------

/// A text in parts: where each part's words are. What is between two is the tail of the one before.
pub(crate) struct Seq<'a> {
    pub text: &'a str,
    pub body: Vec<Range<usize>>,
}

impl<'a> Seq<'a> {
    pub fn blocks(text: &'a str) -> Self {
        Seq { text, body: blocks(text) }
    }

    /// The sentences of a block; the spaces after one are its tail.
    pub fn units(text: &'a str) -> Self {
        let body = units(text).into_iter().map(|r| r.start..r.start + text[r].trim_end().len()).collect();
        Seq { text, body }
    }

    pub fn len(&self) -> usize {
        self.body.len()
    }

    pub fn key(&self, k: usize) -> &'a str {
        &self.text[self.body[k].clone()]
    }

    pub fn keys(&self) -> Vec<&'a str> {
        (0..self.len()).map(|k| self.key(k)).collect()
    }

    /// What is between part `k` and the next; None for the last.
    fn tail(&self, k: usize) -> Option<&'a str> {
        self.body.get(k + 1).map(|n| &self.text[self.body[k].end..n.start])
    }

    fn head(&self) -> &'a str {
        self.body.first().map_or("", |b| &self.text[..b.start])
    }

    fn end(&self) -> &'a str {
        self.body.last().map_or(self.text, |b| &self.text[b.end..])
    }

    /// What is to follow part `k` when another comes after it: its tail, or for the last the one before it had.
    fn sep(&self, k: usize) -> Option<&'a str> {
        self.tail(k).or_else(|| k.checked_sub(1).and_then(|p| self.tail(p)))
    }
}

/// How another version has one part of the first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Got {
    /// As it was, its number there.
    Same(usize),
    /// Changed into that one.
    Changed(usize),
    Gone,
}

/// How `other` has each part of `base`, and what it has that is new.
pub(crate) struct Side {
    pub got: Vec<Got>,
    /// What is new before the part of `base` with the same number; the last, after all.
    pub ins: Vec<Vec<usize>>,
}

/// How `other` has each of `base`: those in both, in order, are the same; of those in between, what took the place of what.
/// With `strict`, a part is taken for another only when they are alike, as many as they are.
pub(crate) fn side(base: &[&str], other: &[&str], strict: bool) -> Side {
    let mut got = vec![Got::Gone; base.len()];
    let mut ins = vec![vec![]; base.len() + 1];
    let (mut i0, mut j0) = (0, 0);
    for (i, j) in same(base, other).into_iter().chain([(base.len(), other.len())]) {
        let paired = pair(&base[i0..i], &other[j0..j], strict);
        for &(a, b) in &paired {
            got[i0 + a] = Got::Changed(j0 + b);
        }
        let mut next = 0;
        for b in 0..j - j0 {
            while next < paired.len() && paired[next].1 < b {
                next += 1;
            }
            if paired.get(next).is_some_and(|p| p.1 == b) {
                continue;
            }
            ins[paired.get(next).map_or(i, |p| i0 + p.0)].push(j0 + b);
        }
        if i < base.len() {
            got[i] = Got::Same(j);
        }
        (i0, j0) = (i + 1, j + 1);
    }
    Side { got, ins }
}

/// Two parts this much alike, by [alike], may be one changed into the other.
const ALIKE: f64 = 0.3;
/// More pairs than this to weigh: none is taken for another.
const MOST_PAIRS: usize = 2500;

/// Which of `a` became which of `b`, none of them being in the other: one for one when they are as many, else the most
/// alike, in order: by the sentences they both have, then by their letters.
fn pair(a: &[&str], b: &[&str], strict: bool) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return vec![];
    }
    if n == m && !strict {
        return (0..n).map(|k| (k, k)).collect();
    }
    if n * m > MOST_PAIRS {
        return vec![];
    }
    fn seen<'s>(s: &&'s str) -> (HashMap<(char, char), u32>, HashSet<&'s str>) {
        (pairs(s), sentences_of(s).collect())
    }
    let (pa, pb): (Vec<_>, Vec<_>) = (a.iter().map(seen).collect(), b.iter().map(seen).collect());
    // Sentences they both have count first: a short one alike in its letters is no match for one that kept a sentence.
    let like: Vec<f64> = (0..n * m)
        .map(|x| {
            let ((la, sa), (lb, sb)) = (&pa[x / m], &pb[x % m]);
            let (letters, both) = (dice(la, lb), sa.intersection(sb).count());
            if both == 0 && letters < ALIKE { 0.0 } else { letters + 2.0 * both as f64 / (sa.len() + sb.len()) as f64 }
        })
        .collect();
    let w = m + 1;
    let mut best = vec![0.0f64; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let l = like[i * m + j];
            let with = if l > 0.0 { l + best[(i + 1) * w + j + 1] } else { 0.0 };
            best[i * w + j] = best[(i + 1) * w + j].max(best[i * w + j + 1]).max(with);
        }
    }
    let (mut i, mut j, mut out) = (0, 0, vec![]);
    while i < n && j < m {
        let l = like[i * m + j];
        if l > 0.0 && best[i * w + j] == l + best[(i + 1) * w + j + 1] {
            out.push((i, j));
            (i, j) = (i + 1, j + 1);
        } else if best[i * w + j] == best[(i + 1) * w + j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The pairs of letters in `s`, spaces left out, and how often each is there.
fn pairs(s: &str) -> HashMap<(char, char), u32> {
    let letters: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut out = HashMap::new();
    for w in letters.windows(2) {
        *out.entry((w[0], w[1])).or_default() += 1;
    }
    out
}

/// How much two texts have in common, by their pairs of letters: 1.0 is all.
fn dice(a: &HashMap<(char, char), u32>, b: &HashMap<(char, char), u32>) -> f64 {
    let all: u32 = a.values().chain(b.values()).sum();
    let (small, big) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let both: u32 = small.iter().map(|(k, n)| big.get(k).map_or(0, |m| *n.min(m))).sum();
    if all == 0 { 0.0 } else { 2.0 * both as f64 / all as f64 }
}

/// More cells than this in the table of [table]: the parts that are once in each tell what is the same.
const MOST_CELLS: usize = 1_000_000;

/// Pairs of the parts that are in both, in order: the longest such run, or one near it when there are too many to compare.
pub(crate) fn same(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut out = vec![];
    run(a, b, 0, 0, 0, &mut out);
    out
}

fn run(a: &[&str], b: &[&str], ia: usize, ib: usize, deep: usize, out: &mut Vec<(usize, usize)>) {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    out.extend((0..head).map(|k| (ia + k, ib + k)));
    let (a, b, ia, ib) = (&a[head..], &b[head..], ia + head, ib + head);
    let tail = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[..a.len() - tail], &b[..b.len() - tail]);
    if !ma.is_empty() && !mb.is_empty() {
        if ma.len() * mb.len() <= MOST_CELLS {
            table(ma, mb, ia, ib, out);
        } else if deep < 40 {
            let (mut pa, mut pb) = (0, 0);
            for (x, y) in once_in_each(ma, mb) {
                run(&ma[pa..x], &mb[pb..y], ia + pa, ib + pb, deep + 1, out);
                out.push((ia + x, ib + y));
                (pa, pb) = (x + 1, y + 1);
            }
            if pa > 0 {
                run(&ma[pa..], &mb[pb..], ia + pa, ib + pb, deep + 1, out);
            }
        }
    }
    out.extend((0..tail).map(|k| (ia + ma.len() + k, ib + mb.len() + k)));
}

/// The longest common run of `a` and `b` by a table of all pairs.
fn table(a: &[&str], b: &[&str], ia: usize, ib: usize, out: &mut Vec<(usize, usize)>) {
    let (n, m) = (a.len(), b.len());
    let w = m + 1;
    let mut len = vec![0u32; (n + 1) * w];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            len[i * w + j] = if a[i] == b[j] { len[(i + 1) * w + j + 1] + 1 } else { len[(i + 1) * w + j].max(len[i * w + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((ia + i, ib + j));
            (i, j) = (i + 1, j + 1);
        } else if len[(i + 1) * w + j] >= len[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// The parts that are once in `a` and once in `b`, as many as can be in the same order.
fn once_in_each(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<&str, (u32, u32, usize, usize)> = HashMap::new();
    for (i, s) in a.iter().enumerate() {
        let e = seen.entry(s).or_insert((0, 0, i, 0));
        e.0 += 1;
    }
    for (j, s) in b.iter().enumerate() {
        if let Some(e) = seen.get_mut(s) {
            e.1 += 1;
            e.3 = j;
        }
    }
    let mut both: Vec<(usize, usize)> = seen.values().filter(|e| e.0 == 1 && e.1 == 1).map(|e| (e.2, e.3)).collect();
    both.sort_unstable();
    // The longest rising run of their places in `b`.
    let (mut ends, mut prev): (Vec<usize>, Vec<Option<usize>>) = (vec![], vec![None; both.len()]);
    for (i, &(_, y)) in both.iter().enumerate() {
        let k = ends.partition_point(|&t| both[t].1 < y);
        if k > 0 {
            prev[i] = Some(ends[k - 1]);
        }
        if k == ends.len() { ends.push(i) } else { ends[k] = i }
    }
    let mut out = vec![];
    let mut at = ends.last().copied();
    while let Some(i) = at {
        out.push(both[i]);
        at = prev[i];
    }
    out.reverse();
    out
}

// ---- the merge ------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Src {
    Base,
    Now,
    Mine,
}

/// What one part of the merged text is.
#[derive(Clone, Copy, Debug)]
enum Step {
    /// A part of one side, as it is there.
    Take(Src, usize),
    /// Part `i` of base, changed on both sides, not to the same.
    Both { i: usize, now: usize, mine: usize },
    /// Gone on one side, changed on the other: now's stays, or nothing.
    Clash { i: usize, now: Option<usize>, mine: Option<usize> },
}

struct Out {
    step: Step,
    /// The part of base it is; None for a new one.
    i: Option<usize>,
    /// Whose tail follows it.
    tail: (Src, usize),
}

/// Three versions of one text, in parts.
struct Three<'a> {
    base: Seq<'a>,
    now: Seq<'a>,
    mine: Seq<'a>,
}

impl<'a> Three<'a> {
    fn seq(&self, s: Src) -> &Seq<'a> {
        match s {
            Src::Base => &self.base,
            Src::Now => &self.now,
            Src::Mine => &self.mine,
        }
    }

    /// The parts of what is merged, in order, and how each side has the parts of base.
    fn plan(&self) -> (Vec<Out>, Side, Side) {
        let (bk, nk, mk) = (self.base.keys(), self.now.keys(), self.mine.keys());
        let (sn, sm) = (side(&bk, &nk, false), side(&bk, &mk, false));
        let mut out = vec![];
        for i in 0..=bk.len() {
            for &j in &sn.ins[i] {
                out.push(Out { step: Step::Take(Src::Now, j), i: None, tail: (Src::Now, j) });
            }
            for &j in sm.ins[i].iter().filter(|&&j| !sn.ins[i].iter().any(|&k| nk[k] == mk[j])) {
                out.push(Out { step: Step::Take(Src::Mine, j), i: None, tail: (Src::Mine, j) });
            }
            if i == bk.len() {
                break;
            }
            let of = |g: Got| match g {
                Got::Same(j) | Got::Changed(j) => Some(j),
                Got::Gone => None,
            };
            let (n, m) = (of(sn.got[i]), of(sm.got[i]));
            let bt = self.base.tail(i);
            let tail = match (n, m) {
                (Some(n), _) if self.now.tail(n) != bt => (Src::Now, n),
                (_, Some(m)) if self.mine.tail(m) != bt => (Src::Mine, m),
                (Some(n), _) => (Src::Now, n),
                _ => (Src::Base, i),
            };
            let step = match (sn.got[i], sm.got[i]) {
                (Got::Same(n) | Got::Changed(n), Got::Same(_)) => Step::Take(Src::Now, n),
                (Got::Same(_), Got::Changed(m)) => Step::Take(Src::Mine, m),
                (Got::Changed(n), Got::Changed(m)) if nk[n] == mk[m] => Step::Take(Src::Now, n),
                (Got::Changed(n), Got::Changed(m)) => Step::Both { i, now: n, mine: m },
                (Got::Gone, Got::Changed(m)) => Step::Clash { i, now: None, mine: Some(m) },
                (Got::Changed(n), Got::Gone) => Step::Clash { i, now: Some(n), mine: None },
                (Got::Gone | Got::Same(_), Got::Gone) | (Got::Gone, Got::Same(_)) => continue,
            };
            out.push(Out { step, i: Some(i), tail });
        }
        (out, sn, sm)
    }

    /// Which side's text before the first part, or after the last, stays: the one that changed it.
    fn pick(&self, f: impl Fn(&Seq<'a>) -> &'a str) -> Src {
        let b = f(&self.base);
        if f(&self.now) == b && f(&self.mine) != b { Src::Mine } else { Src::Now }
    }
}

/// `parts` one after the other: each a body, the tail chosen for it, and what is to follow it when that is none.
fn join(head: &str, parts: &[(Cow<str>, Option<&str>, Option<&str>)], end: &str, dflt: &dyn Fn(&str) -> &'static str) -> String {
    if parts.is_empty() {
        return end.to_string();
    }
    let mut out = String::with_capacity(parts.iter().map(|p| p.0.len() + 2).sum::<usize>() + head.len() + end.len());
    out.push_str(head);
    for (k, (body, tail, sep)) in parts.iter().enumerate() {
        out.push_str(body);
        out.push_str(if k + 1 == parts.len() { end } else { tail.or(*sep).unwrap_or_else(|| dflt(body)) });
    }
    out
}

/// One block both changed, merged sentence by sentence.
struct Inner {
    text: String,
    /// What it was, what came and what is there, and where that is in the block of `now`.
    clashes: Vec<(String, String, String, Range<usize>)>,
}

fn inner(base: &str, now: &str, mine: &str) -> Inner {
    let t = Three { base: Seq::units(base), now: Seq::units(now), mine: Seq::units(mine) };
    let lines = by_lines(now);
    let (plan, _, _) = t.plan();
    let (mut parts, mut clashes, mut cursor) = (vec![], vec![], 0);
    for o in &plan {
        let body = match o.step {
            Step::Take(s, j) => Some((s, j)),
            Step::Both { i, now, mine } => {
                clashes.push((t.base.key(i).into(), t.mine.key(mine).into(), t.now.key(now).into(), t.now.body[now].clone()));
                Some((Src::Now, now))
            }
            Step::Clash { i, now, mine } => {
                let at = now.map_or(cursor..cursor, |n| t.now.body[n].clone());
                let (n, m) = (now.map_or("", |n| t.now.key(n)), mine.map_or("", |m| t.mine.key(m)));
                clashes.push((t.base.key(i).into(), m.into(), n.into(), at));
                now.map(|n| (Src::Now, n))
            }
        };
        if let Some((s, j)) = body {
            if s == Src::Now {
                cursor = t.now.body[j].end;
            }
            let seq = t.seq(s);
            parts.push((Cow::Borrowed(seq.key(j)), t.seq(o.tail.0).tail(o.tail.1), seq.sep(j)));
        }
    }
    let dflt = |body: &str| match body.chars().last() {
        _ if lines => "\n",
        Some(c) if c as u32 >= 0x2e80 => "",
        _ => " ",
    };
    let (head, end) = (t.seq(t.pick(|s| s.head())).head(), t.seq(t.pick(|s| s.end())).end());
    Inner { text: join(head, &parts, end, &dflt), clashes }
}

/// Merges `mine` into `now`, both made of `base` (spec §4.1). Any of them may have marks of notes, a mark at the beginning and
/// `\r\n` line ends.
pub fn merge(base: &str, now: &str, mine: &str) -> Merged {
    let md = bare(now);
    let seen = marks::plain(&md);
    let (was, came) = (marks::plain(&bare(base)).text, marks::plain(&bare(mine)).text);
    let t = Three { base: Seq::blocks(&was), now: Seq::blocks(&seen.text), mine: Seq::blocks(&came) };
    // The blocks of now with their marks: from the start of the first line to the line end after the last.
    let body = t.now.body.iter().map(|r| {
        let start = if r.start == 0 { 0 } else { seen.map[r.start - 1] + 1 };
        start..seen.map.get(r.end).copied().unwrap_or(md.len())
    });
    let marked = Seq { text: &md, body: body.collect() };
    let (plan, sn, sm) = t.plan();
    let headings = anchor::headings(&seen.text);
    let text_of = &seen.text;
    let clash = |was: &str, mine: &str, now: &str, at: Range<usize>, para: Option<Para>, whole: bool| Clash {
        heading: headings[..headings.partition_point(|h| h.at <= at.start)].last().map_or(String::new(), |h| h.text.clone()),
        was: was.into(),
        mine: mine.into(),
        now: now.into(),
        before: anchor::last(&text_of[..at.start], AROUND).into(),
        after: anchor::first(&text_of[at.end..], AROUND).into(),
        para,
        whole,
    };
    let now_of = |i: usize| match sn.got[i] {
        Got::Same(n) | Got::Changed(n) => Some(n),
        Got::Gone => None,
    };
    let (mut parts, mut clashes, mut lost, mut fresh) = (vec![], vec![], vec![], Vec::<String>::new());
    let mut cursor = 0;
    for o in &plan {
        // The words, with marks, and what is to follow them when the tail is none.
        let (body, sep): (Option<Cow<str>>, Option<&str>) = match o.step {
            Step::Take(Src::Now, j) => {
                cursor = t.now.body[j].end;
                if o.i.is_none_or(|i| matches!(sn.got[i], Got::Changed(_))) {
                    fresh.push(t.now.key(j).into());
                }
                (Some(Cow::Borrowed(marked.key(j))), marked.sep(j))
            }
            Step::Take(s, j) => {
                let plain = t.seq(s).key(j);
                fresh.push(plain.into());
                let text = match o.i.and_then(now_of) {
                    Some(n) => {
                        let (text, gone) = marks::put_back(plain, marked.key(n));
                        lost.extend(gone);
                        Cow::Owned(text)
                    }
                    None => Cow::Borrowed(plain),
                };
                (Some(text), t.seq(s).sep(j))
            }
            Step::Both { i, now: n, mine: m } => {
                let (b, w, c) = (t.base.key(i), t.now.key(n), t.mine.key(m));
                let merged = inner(b, w, c);
                let at = t.now.body[n].clone();
                cursor = at.end;
                fresh.push(merged.text.clone());
                if !merged.clashes.is_empty() && fenced(w) {
                    clashes.push(clash(b, c, w, at, None, true));
                    (Some(Cow::Borrowed(marked.key(n))), marked.sep(n))
                } else {
                    for (x, y, z, r) in merged.clashes {
                        let para = Para { was: b.into(), mine: c.into(), now: w.into() };
                        clashes.push(clash(&x, &y, &z, at.start + r.start..at.start + r.end, Some(para), false));
                    }
                    if merged.text == w {
                        (Some(Cow::Borrowed(marked.key(n))), marked.sep(n))
                    } else if merged.text.trim().is_empty() {
                        (None, None)
                    } else {
                        let (text, gone) = marks::put_back(&merged.text, marked.key(n));
                        lost.extend(gone);
                        (Some(Cow::Owned(text)), marked.sep(n))
                    }
                }
            }
            Step::Clash { i, now, mine } => {
                let at = now.map_or(cursor..cursor, |n| t.now.body[n].clone());
                cursor = at.end;
                let (w, c) = (now.map_or("", |n| t.now.key(n)), mine.map_or("", |m| t.mine.key(m)));
                fresh.push(w.into());
                clashes.push(clash(t.base.key(i), c, w, at, None, true));
                (now.map(|n| Cow::Borrowed(marked.key(n))), now.and_then(|n| marked.sep(n)))
            }
        };
        if let Some(body) = body {
            let tail = match o.tail {
                (Src::Now, j) => marked.tail(j),
                (s, j) => t.seq(s).tail(j),
            };
            parts.push((body, tail, sep));
        }
    }
    let ends = |s: Src| if s == Src::Now { &marked } else { t.seq(s) };
    let (head, end) = (ends(t.pick(|s| s.head())).head(), ends(t.pick(|s| s.end())).end());
    let text = join(head, &parts, end, &|_| "\n\n");
    // Every sentence either side added is in it, or in a clash (spec §4.1 step 5).
    let fresh: Vec<&str> = fresh.iter().map(String::as_str).collect();
    for (seq, side, src) in [(&t.now, &sn, Src::Now), (&t.mine, &sm, Src::Mine)] {
        let added = added(&t.base, seq, side);
        for s in missing(&added, &fresh, &clashes) {
            let (now, mine) = if src == Src::Now { (s, "") } else { ("", s) };
            clashes.push(Clash { now: now.into(), mine: mine.into(), whole: true, ..Clash::default() });
        }
    }
    Merged { text: dressed(now, &text), clashes, lost }
}

/// The sentences of `seq` that are not in what they were in `base`: those of the blocks it changed, and of the blocks it added.
fn added<'a>(base: &Seq, seq: &Seq<'a>, side: &Side) -> Vec<&'a str> {
    let mut out = vec![];
    for (i, g) in side.got.iter().enumerate() {
        if let Got::Changed(j) = *g {
            let was: HashSet<&str> = sentences_of(base.key(i)).collect();
            out.extend(sentences_of(seq.key(j)).filter(|s| !was.contains(s)));
        }
    }
    for &j in side.ins.iter().flatten() {
        out.extend(sentences_of(seq.key(j)));
    }
    out
}

/// Which of `added` are neither in one of the `fresh` blocks of what is merged, nor in a clash.
fn missing<'a>(added: &[&'a str], fresh: &[&str], clashes: &[Clash]) -> Vec<&'a str> {
    if added.is_empty() {
        return vec![];
    }
    let have: HashSet<&str> = fresh.iter().flat_map(|b| sentences_of(b)).collect();
    let in_clash = |s: &str| clashes.iter().any(|c| c.mine.contains(s) || c.now.contains(s));
    added.iter().copied().filter(|s| !have.contains(s) && !fresh.iter().any(|b| b.contains(s)) && !in_clash(s)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(block: &str) -> Vec<&str> {
        units(block).into_iter().map(|r| &block[r]).collect()
    }

    /// A clash the count found (spec §4.1 step 5) is told apart from the others: what came together is not written then
    /// (review of the merge, item 3).
    #[test]
    fn a_counted_clash_is_known() {
        let counted = Clash { now: "Gamma.".into(), whole: true, ..Clash::default() };
        assert!(counted.counted());
        let m = merge("A one. A two.\n", "A one. A three.\n", "A one. A four.\n");
        assert!(!m.clashes.is_empty() && m.clashes.iter().all(|c| !c.counted()), "{m:?}");
        let gone = merge("A one.\n\nB one.\n", "A one.\n", "A one.\n\nB two.\n");
        assert!(!gone.clashes.is_empty() && gone.clashes.iter().all(|c| !c.counted()), "{gone:?}");
    }

    #[test]
    fn sentences_join_back_as_they_were() {
        assert_eq!(joined("先换缓存。再换数据库！好吗？"), ["先换缓存。", "再换数据库！", "好吗？"]);
        assert_eq!(joined("Do this. Then that."), ["Do this. ", "Then that."]);
        assert_eq!(joined("Use it, e.g. foo. 然后走"), ["Use it, e.g. foo. ", "然后走"]);
        assert_eq!(joined("Wait! ok; and a;b?no"), ["Wait! ", "ok; ", "and a;b?no"]);
        assert_eq!(joined("他说：“好。”然后走了。"), ["他说：“好。”", "然后走了。"]);
        assert_eq!(joined("**Note.** Then go."), ["**Note.** ", "Then go."]);
        assert_eq!(joined("1. Install it. Then run"), ["1. Install it. ", "Then run"]);
        assert_eq!(joined("## 2. Steps"), ["## 2. Steps"]);
        assert_eq!(joined("one\ntwo. Three\n  - four"), ["one\n", "two. ", "Three\n", "  - four"]);
        // Code, tables, the front matter and HTML: one line is one.
        assert_eq!(joined("```\na. B\n\nc\n```"), ["```\n", "a. B\n", "\n", "c\n", "```"]);
        assert_eq!(joined("| a. B | c |\n|---|---|\n| d | e |"), ["| a. B | c |\n", "|---|---|\n", "| d | e |"]);
        assert_eq!(joined("---\nt: A. B\n---"), ["---\n", "t: A. B\n", "---"]);
        assert_eq!(joined("<div>A. B</div>"), ["<div>A. B</div>"]);
        for block in ["", "a", "。", "。。", "a.  B", "x\n", "先。 后", "e.g.\u{3000}好", "\u{feff}A. B"] {
            assert_eq!(joined(block).concat(), block);
        }
    }

    #[test]
    fn blocks_are_parted_by_empty_lines_but_code_is_one() {
        let md = "# T\n\nA. B\nC\n\n\n```\nx\n\ny\n```\ntext\n\n- a\n\n- b\n";
        let all: Vec<&str> = blocks(md).into_iter().map(|r| &md[r]).collect();
        assert_eq!(all, ["# T", "A. B\nC", "```\nx\n\ny\n```", "text", "- a", "- b"]);
        assert!(blocks("\n\n  \n").is_empty());
        let fm = "---\na: 1\n\nb: 2\n---\n\nText\n";
        assert_eq!(blocks(fm).into_iter().map(|r| &fm[r]).collect::<Vec<_>>(), ["---\na: 1\n\nb: 2\n---", "Text"]);
    }

    const BASE: &str = "# Plan\n\n先换缓存。再换数据库。都能退回。\n\n## 2. Steps\n\nCheck the logs. Then wait a day.\n\nDone.\n";

    fn clean(m: &Merged) -> &str {
        assert!(m.clashes.is_empty(), "{:#?}", m.clashes);
        &m.text
    }

    #[test]
    fn what_did_not_change_on_one_side_is_the_other() {
        let now = BASE.replace("Done.", "Done, all of it.");
        assert_eq!(clean(&merge(BASE, &now, BASE)), now);
        assert_eq!(clean(&merge(BASE, BASE, &now)), now);
        assert_eq!(clean(&merge(BASE, &now, &now)), now);
        assert_eq!(clean(&merge(BASE, BASE, BASE)), BASE);
        assert_eq!(clean(&merge("", "", "")), "");
        assert_eq!(clean(&merge("", "a\n", "")), "a\n");
    }

    #[test]
    fn two_sentences_of_one_paragraph_come_together() {
        let now = BASE.replace("先换缓存。", "先换缓存，观察一天。");
        let mine = BASE.replace("都能退回。", "都能单独退回。");
        assert_eq!(clean(&merge(BASE, &now, &mine)), BASE.replace("先换缓存。", "先换缓存，观察一天。").replace("都能退回。", "都能单独退回。"));
        // Latin, one added at the end, one changed at the start.
        let now = BASE.replace("Check the logs.", "Check the logs twice.");
        let mine = BASE.replace("Then wait a day.", "Then wait a day. Then go.");
        assert_eq!(clean(&merge(BASE, &now, &mine)), BASE.replace("Check the logs. Then wait a day.", "Check the logs twice. Then wait a day. Then go."));
        // Blocks apart, and one gone on one side.
        let now = BASE.replace("Done.", "Done!");
        let mine = BASE.replace("# Plan\n\n", "");
        assert_eq!(clean(&merge(BASE, &now, &mine)), BASE.replace("# Plan\n\n", "").replace("Done.", "Done!"));
    }

    #[test]
    fn the_same_sentence_changed_twice_is_a_clash() {
        let now = BASE.replace("再换数据库。", "再换两个数据库。");
        let mine = BASE.replace("再换数据库。", "再换数据库，下周。").replace("Done.", "Done, all.");
        let m = merge(BASE, &now, &mine);
        assert_eq!(m.clashes.len(), 1, "{:#?}", m.clashes);
        let c = &m.clashes[0];
        assert_eq!((c.heading.as_str(), c.was.as_str(), c.mine.as_str(), c.now.as_str(), c.whole), ("Plan", "再换数据库。", "再换数据库，下周。", "再换两个数据库。", false));
        assert!(c.before.ends_with("先换缓存。") && c.after.starts_with("都能退回。"), "{c:?}");
        let para = c.para.as_ref().unwrap();
        assert_eq!(para.was, "先换缓存。再换数据库。都能退回。");
        assert_eq!(para.mine, "先换缓存。再换数据库，下周。都能退回。");
        assert_eq!(para.now, "先换缓存。再换两个数据库。都能退回。");
        // Now's stays there, and what else came is in.
        assert_eq!(m.text, now.replace("Done.", "Done, all."));
    }

    #[test]
    fn gone_on_one_side_changed_on_the_other_is_a_clash_of_the_block() {
        let now = BASE.replace("Done.", "Done, all.");
        let mine = BASE.replace("\n\nDone.", "");
        let m = merge(BASE, &now, &mine);
        assert_eq!(m.clashes.len(), 1);
        let c = &m.clashes[0];
        assert_eq!((c.was.as_str(), c.mine.as_str(), c.now.as_str(), c.whole, c.heading.as_str()), ("Done.", "", "Done, all.", true, "2. Steps"));
        assert_eq!(m.text, now);
        // The other way round: nothing of it is there.
        let m = merge(BASE, &mine, &now);
        assert_eq!((m.clashes[0].now.as_str(), m.clashes[0].mine.as_str()), ("", "Done, all."));
        assert_eq!(m.text, mine);
    }

    #[test]
    fn blocks_added_at_one_place_are_both_kept() {
        let now = BASE.replace("Done.", "Done.\n\nNow one.");
        let mine = BASE.replace("Done.", "Done.\n\nMine one.");
        assert_eq!(clean(&merge(BASE, &now, &mine)), BASE.replace("Done.", "Done.\n\nNow one.\n\nMine one."));
        assert_eq!(clean(&merge(BASE, &now, &now)), now, "the same once");
    }

    #[test]
    fn code_changed_in_one_line_on_both_sides_is_a_clash_of_the_block() {
        let base = "Run:\n\n```\na = 1\nb = 2\nc = 3\n```\n";
        let now = base.replace("a = 1", "a = 10");
        let mine = base.replace("c = 3", "c = 30");
        assert_eq!(clean(&merge(base, &now, &mine)), base.replace("a = 1", "a = 10").replace("c = 3", "c = 30"));
        let m = merge(base, &now, &base.replace("a = 1", "a = 11"));
        assert_eq!(m.clashes.len(), 1);
        assert!(m.clashes[0].whole && m.clashes[0].para.is_none());
        assert_eq!(m.clashes[0].mine, "```\na = 11\nb = 2\nc = 3\n```");
        assert_eq!(m.text, now);
    }

    #[test]
    fn marks_come_back_from_now_only() {
        let base = "# T\n\nAlpha one. Beta two.\n\nGamma three.\n";
        let now = "# T\n\nAlpha {==one==}{>>why<<}. Beta two.\n\nGamma ^^three^^.{>>ok<<}\n";
        // The agent lost the marks, changed a sentence, wrote one of its own.
        let mine = "# T\n\nAlpha one. Beta two, more.\n\nGamma three. {>>mine<<}Delta.\n";
        let m = merge(base, now, mine);
        assert_eq!(clean(&m), "# T\n\nAlpha {==one==}{>>why<<}. Beta two, more.\n\nGamma ^^three^^.{>>ok<<} Delta.\n");
        assert!(m.lost.is_empty());
        // A mark on words that went is left out, and told.
        let mine = "# T\n\nAlpha two. Beta two.\n\nGamma three.\n";
        let m = merge(base, now, mine);
        assert_eq!(clean(&m), "# T\n\nAlpha two. Beta two.\n\nGamma ^^three^^.{>>ok<<}\n");
        assert_eq!(m.lost.len(), 1);
        assert_eq!(m.lost[0].note, "why");
    }

    #[test]
    fn line_ends_and_the_mark_at_the_start_are_now_s() {
        let base = "# T\n\nOne. Two.\n\nThree.\n";
        let now = "\u{feff}# T\r\n\r\nOne. Two!\r\n\r\nThree.\r\n";
        let mine = "# T\n\nOne. Two.\n\nThree, four.\n\nFive.\n";
        assert_eq!(clean(&merge(base, now, mine)), "\u{feff}# T\r\n\r\nOne. Two!\r\n\r\nThree, four.\r\n\r\nFive.\r\n");
        // Came with them itself: the same.
        let mine = "\u{feff}# T\r\n\r\nOne. Two.\r\n\r\nThree, four.\r\n";
        assert_eq!(clean(&merge(base, now, mine)), "\u{feff}# T\r\n\r\nOne. Two!\r\n\r\nThree, four.\r\n");
        assert_eq!(clean(&merge(now, now, now)), now);
    }

    #[test]
    fn a_sentence_that_is_nowhere_is_a_clash() {
        let fresh = ["Alpha one. Beta two."];
        let clash = Clash { mine: "Gamma.".into(), ..Clash::default() };
        assert!(missing(&["Alpha one.", "Beta two.", "Gamma."], &fresh, std::slice::from_ref(&clash)).is_empty());
        assert_eq!(missing(&["Alpha one.", "Delta."], &fresh, &[clash]), ["Delta."]);
    }

    /// A small random document: blocks of sentences, each with a number of its own.
    pub(crate) struct Gen {
        pub seed: u64,
        pub next: u32,
    }

    impl Gen {
        pub fn roll(&mut self, n: usize) -> usize {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            (self.seed % n as u64) as usize
        }

        pub fn sentence(&mut self) -> String {
            self.next += 1;
            let n = self.next;
            match self.roll(3) {
                0 => format!("第{n}句先换缓存。"),
                1 => format!("Alpha{n} checks the logs."),
                _ => format!("Beta{n} waits; "),
            }
        }

        /// Blocks, each a list of sentences; the number says how it is drawn.
        fn doc(&mut self) -> Vec<(u8, Vec<String>)> {
            (0..2 + self.roll(8))
                .map(|_| {
                    let kind = self.roll(6) as u8;
                    let n = if kind == 0 { 1 } else { 1 + self.roll(4) };
                    (kind, (0..n).map(|_| self.sentence()).collect())
                })
                .collect()
        }
    }

    fn text(doc: &[(u8, Vec<String>)]) -> String {
        let block = |(kind, s): &(u8, Vec<String>)| match kind {
            0 => format!("## {}", s[0].trim_end_matches(['。', '.', ';', ' '])),
            1 => s.iter().map(|s| format!("- {}", s.trim_end())).collect::<Vec<_>>().join("\n"),
            2 => format!("```\n{}\n```", s.iter().map(|s| s.trim_end()).collect::<Vec<_>>().join("\n")),
            _ => s.iter().map(|s| s.trim_end()).collect::<Vec<_>>().join(" "),
        };
        doc.iter().map(block).collect::<Vec<_>>().join("\n\n") + "\n"
    }

    /// Changes some of the sentences that are `own`; with `same`, that one only. The sentences added and gone.
    fn change(g: &mut Gen, doc: &mut Vec<(u8, Vec<String>)>, own: &dyn Fn(&str) -> bool, same: Option<&str>) -> (Vec<String>, Vec<String>) {
        let (mut added, mut gone) = (vec![], vec![]);
        if let Some(s) = same {
            for b in doc.iter_mut() {
                for t in b.1.iter_mut().filter(|t| t.as_str() == s) {
                    let new = g.sentence();
                    gone.push(std::mem::replace(t, new.clone()));
                    added.push(new);
                }
            }
            return (added, gone);
        }
        for _ in 0..1 + g.roll(4) {
            let b = g.roll(doc.len());
            let k = g.roll(doc[b].1.len());
            if !own(&doc[b].1[k]) {
                continue;
            }
            match g.roll(4) {
                0 if doc[b].0 != 0 => {
                    let new = g.sentence();
                    doc[b].1.insert(k, new.clone());
                    added.push(new);
                }
                1 if doc[b].1.len() > 1 => gone.push(doc[b].1.remove(k)),
                2 => {
                    let new = (3, vec![g.sentence()]);
                    added.push(new.1[0].clone());
                    doc.insert(b + g.roll(2), new);
                }
                _ => {
                    let new = g.sentence();
                    gone.push(std::mem::replace(&mut doc[b].1[k], new.clone()));
                    added.push(new);
                }
            }
        }
        (added, gone)
    }

    /// The numbers in `text`, in order of size.
    fn numbers(text: &str) -> Vec<u32> {
        let mut out: Vec<u32> = text.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect();
        out.sort();
        out
    }

    fn number(s: &str) -> u32 {
        numbers(s)[0]
    }

    /// Text of any kind, with marks, line ends of both kinds and a mark at the beginning: nothing breaks, and what one side
    /// left as it was is the other's to the byte.
    #[test]
    fn anything_merges_and_one_unchanged_side_is_the_other() {
        const BITS: &[&str] = &[
            "a", "B", "先", "。", ". ", "! ", ";", " ", "\n", "\n\n", "\r\n", "\r\n\r\n", "- ", "# ", "```", "|", "---", "e.g. ",
            "{==x==}{>>n<<}", "{>>p<<}", "^^h^^", "  ", "\t", "1. ", "”", "é", "😀",
        ];
        let mut g = Gen { seed: 99, next: 0 };
        let some = |g: &mut Gen| {
            let mut s: String = (0..g.roll(40)).map(|_| BITS[g.roll(BITS.len())]).collect();
            if g.roll(4) == 0 {
                s.insert(0, '\u{feff}');
            }
            s
        };
        for round in 0..3000 {
            let (base, now, mine) = (some(&mut g), some(&mut g), some(&mut g));
            let m = merge(&base, &now, &mine);
            assert!(m.clashes.iter().all(|c| !c.was.is_empty() || !c.mine.is_empty() || !c.now.is_empty()), "round {round}");
            assert_eq!(merge(&base, &now, &base).text, now, "round {round}: {base:?} {now:?}");
            assert_eq!(merge(&base, &now, &now).text, now, "round {round}: {base:?} {now:?}");
            for b in blocks(&bare(&now)) {
                assert_eq!(units(&bare(&now)[b.clone()]).into_iter().map(|r| r.len()).sum::<usize>(), b.len());
            }
        }
    }

    /// Spec §15.1 item 6: two sides change different sentences, it always comes together with all of both; the same one,
    /// it always clashes.
    #[test]
    fn a_thousand_random_merges() {
        let mut g = Gen { seed: 20261224, next: 0 };
        for round in 0..1000 {
            let base = g.doc();
            let base_text = text(&base);
            let pick = g.roll(2) as u32;
            let mine_of = move |s: &str| number(s) % 2 == pick;
            let (mut now, mut mine) = (base.clone(), base.clone());
            let (na, ng) = change(&mut g, &mut now, &|s| !mine_of(s), None);
            let (ma, mg) = change(&mut g, &mut mine, &mine_of, None);
            let (now, mine) = (text(&now), text(&mine));
            let m = merge(&base_text, &now, &mine);
            assert!(m.clashes.is_empty(), "round {round}\n{base_text}\n--- now\n{now}\n--- mine\n{mine}\n{:#?}", m.clashes);
            let gone: Vec<u32> = ng.iter().chain(&mg).map(|s| number(s)).collect();
            // One added and then changed again is gone too.
            let mut want: Vec<u32> = numbers(&base_text).into_iter().chain(na.iter().chain(&ma).map(|s| number(s))).filter(|n| !gone.contains(n)).collect();
            want.sort();
            assert_eq!(numbers(&m.text), want, "round {round}\n{base_text}\n--- now\n{now}\n--- mine\n{mine}\n--- merged\n{}", m.text);
            // The same sentence on both sides.
            let all: Vec<String> = base.iter().flat_map(|b| b.1.clone()).collect();
            let one = all[g.roll(all.len())].clone();
            let (mut now, mut mine) = (base.clone(), base.clone());
            change(&mut g, &mut now, &|_| true, Some(&one));
            change(&mut g, &mut mine, &|_| true, Some(&one));
            let (now, mine) = (text(&now), text(&mine));
            let m = merge(&base_text, &now, &mine);
            assert!(!m.clashes.is_empty(), "round {round}: {one}\n{base_text}");
            assert_eq!(m.text, now, "round {round}: now's stays");
            assert!(!crate::has_conflict_marks(&m.text));
        }
    }

    /// Spec §4.3: 2 MB, fifty changes on each side, in under 200 ms in a release build.
    #[test]
    #[ignore = "slow in a debug build: cargo test --release -p rapp-docs -- --ignored two_megabytes"]
    fn two_megabytes() {
        let mut g = Gen { seed: 7, next: 0 };
        let mut base = String::new();
        while base.len() < 2 << 20 {
            let n = 1 + g.roll(5);
            base.push_str(&(0..n).map(|_| g.sentence()).collect::<String>());
            base.push_str("\n\n");
        }
        let paras: Vec<&str> = base.split("\n\n").collect();
        let edit = |g: &mut Gen, odd: usize| {
            let mut p: Vec<String> = paras.iter().map(|s| s.to_string()).collect();
            for _ in 0..50 {
                let i = g.roll(p.len() / 2) * 2 + odd;
                p[i].push_str(" Changed.");
            }
            p.join("\n\n")
        };
        let (now, mine) = (edit(&mut g, 0), edit(&mut g, 1));
        let t = std::time::Instant::now();
        let m = merge(&base, &now, &mine);
        let took = t.elapsed();
        println!("{} bytes, {:?}", base.len(), took);
        assert!(m.clashes.is_empty());
        assert!(took.as_millis() < 200, "{took:?}");
    }
}
