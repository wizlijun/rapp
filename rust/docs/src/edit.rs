//! One changed paragraph (spec 2026-12-21-rapp-live-doc-step2-design, §7.3, §7.4): where it is in the document as it is now, and
//! the document with it. Line ends are \n here.

use crate::anchor::{self, Around, Seen, Want, first, last};
use crate::marks::{self, Kind, Mark, Token};
use std::collections::HashMap;
use std::ops::Range;

/// What someone changed: `old`, without the marks of notes, is now `new`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Edit {
    /// The nearest heading above it, "" for none or for not known.
    pub heading: String,
    pub old: String,
    pub new: String,
    /// What was right before it and right behind it.
    pub before: String,
    pub after: String,
}

impl Edit {
    fn want<'a>(&'a self, quote: &'a str) -> Want<'a> {
        Want { quote, heading: &self.heading, before: &self.before, after: &self.after, line_hash: None }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Applied {
    /// The document with the change in it, and the notes that were in `old` and have no place in `new`.
    New { text: String, lost: Vec<Mark> },
    /// It was in there already.
    Already,
    /// `old` is not in it, or in several places and nothing says which.
    Conflict,
}

/// `text` with the change `e`. Nothing else in it changes.
pub fn apply(text: &str, e: &Edit) -> Applied {
    apply_among(text, e, Among::default())
}

/// In how many places the `old` of a change was, as a whole, in the text that the change was made on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Among {
    pub all: usize,
    /// Under its heading.
    pub under: usize,
}

impl Among {
    /// Nobody knows how many there were: only one with the same around it is taken for the one that was meant.
    pub const UNKNOWN: Among = Among { all: usize::MAX, under: usize::MAX };

    pub fn most(self, o: Among) -> Among {
        Among { all: self.all.max(o.all), under: self.under.max(o.under) }
    }

    /// Whether one of them is gone or another by now. One that is alone may have got another heading.
    fn fewer(self, now: Among) -> bool {
        now.all < self.all || self.under > 1 && now.under < self.under
    }
}

pub fn places(text: &str, e: &Edit) -> Among {
    let old = e.old.replace("\r\n", "\n");
    let seen = Seen::new(text);
    let (words, there) = whole_places(&seen, old.trim_matches('\n'), e);
    Among { all: there.len(), under: alike_places(&seen, &there, &e.want(&words)) }
}

fn alike_places(seen: &Seen, there: &[Range<usize>], want: &Want) -> usize {
    there.iter().filter(|r| want.heading.is_empty() || seen.under(r, want)).count()
}

/// [`apply`] for a change that was made where [`places`] was `among`: with fewer of them left, one of the others is not taken for
/// the one that was meant.
pub fn apply_among(text: &str, e: &Edit, among: Among) -> Applied {
    let old = e.old.replace("\r\n", "\n");
    let old = old.trim_matches('\n');
    let new = e.new.replace("\r\n", "\n");
    let new = new.trim_matches('\n');
    if old.trim().is_empty() {
        return Applied::Conflict;
    }
    let seen = Seen::new(text);
    let Some((at, _)) = the_place(&seen, old, e, among) else {
        return if already(&seen, new, e) { Applied::Already } else { Applied::Conflict };
    };
    if added(&seen, &at, &marks::plain(new).text, e) {
        return Applied::Already;
    }
    let tokens = marks::tokens(text);
    let raw = seen.plain.of(&at, text);
    let raw = cover(&tokens, raw);
    // Marks that only began or ended in it: the words of them outside of it stay.
    let near = |md: usize| seen.plain.map.partition_point(|&m| m < md);
    let kept = near(raw.start)..near(raw.end);
    let plain = &seen.plain.text;
    let words = format!("{}{new}{}", &plain[kept.start..at.start], &plain[at.end..kept.end]);
    let own: Vec<Token> = tokens
        .iter()
        .filter(|t| raw.start <= t.at.start && t.at.end <= raw.end)
        .map(|t| {
            let by = |r: &Range<usize>| r.start - raw.start..r.end - raw.start;
            Token { kind: t.kind, at: by(&t.at), words: by(&t.words), note: by(&t.note) }
        })
        .collect();
    let (words, lost) = marks::restore(&words, &text[raw.clone()], &own);
    let (mut head, mut tail) = (&text[..raw.start], &text[raw.end..]);
    let alone = (head.is_empty() || head.ends_with('\n')) && (tail.is_empty() || tail.starts_with('\n'));
    if words.is_empty() && alone {
        // Its line end goes too, and one of the empty lines that were around it.
        tail = tail.strip_prefix('\n').unwrap_or(tail);
        if head.is_empty() || head.ends_with("\n\n") {
            match tail.strip_prefix('\n') {
                Some(rest) => tail = rest,
                None if tail.is_empty() => head = head.strip_suffix('\n').unwrap_or(head),
                None => {}
            }
        }
    }
    Applied::New { text: format!("{head}{words}{tail}"), lost }
}

/// The words of `old` as they are looked for, and all the places in the plain text that they are in.
fn whole_places(seen: &Seen, old: &str, e: &Edit) -> (String, Vec<Range<usize>>) {
    let mut words = old.to_string();
    if words.trim().is_empty() {
        return (words, vec![]);
    }
    let mut there = seen.places(&words, true);
    if there.is_empty() {
        words = marks::plain(old).text;
        if words.trim().is_empty() {
            return (words, vec![]);
        }
        there = seen.places(&words, true);
    }
    // What was a whole paragraph is not a part of a line: that is another text by now, whoever wrote it.
    let (starts, ends) = (e.before.ends_with('\n'), e.after.starts_with('\n'));
    there.retain(|r| (!starts || starts_line(seen, r)) && (!ends || ends_line(seen, r)));
    (words, there)
}

/// Where `old` is in the plain text, and whether there was just one place. `among`: as [`apply_among`].
fn the_place(seen: &Seen, old: &str, e: &Edit, among: Among) -> Option<(Range<usize>, bool)> {
    let (first, last) = (|r: &Range<usize>| starts_line(seen, r), |r: &Range<usize>| ends_line(seen, r));
    let (words, there) = whole_places(seen, old, e);
    let want = e.want(&words);
    let around_it = !(e.before.trim().is_empty() && e.after.trim().is_empty());
    if !there.is_empty() && around_it && among.fewer(Among { all: there.len(), under: alike_places(seen, &there, &want) }) {
        // Perhaps it is the one that is gone.
        let best = if let [one] = &there[..] { one.clone() } else { seen.best(&there, &want)? };
        return seen.around(&best, &want).sure().then_some((best, there.len() == 1));
    }
    let known = !(e.heading.is_empty() && e.before.trim().is_empty() && e.after.trim().is_empty());
    match &there[..] {
        [] => None,
        [one] => {
            // A few letters can be in another paragraph too, after their own has changed.
            let around = seen.around(one, &want);
            // Long ones can be in two, of which one is another by now: then the other has nothing of what was around this one.
            let long = words.chars().count() >= anchor::LONG && (seen.under(one, &want) || around.same > 0 || around.of == 0 && e.heading.is_empty());
            let sure = !known
                || long
                || first(one) && last(one) && (e.heading.is_empty() || seen.under(one, &want))
                || around.sure();
            sure.then(|| (one.clone(), true))
        }
        _ => {
            let best = seen.best(&there, &want)?;
            let Around { same, of } = seen.around(&best, &want);
            (seen.under(&best, &want) || same * 2 >= of && same > 0).then_some((best, false))
        }
    }
}

fn starts_line(seen: &Seen, r: &Range<usize>) -> bool {
    r.start == 0 || seen.plain.text[..r.start].ends_with('\n')
}

fn ends_line(seen: &Seen, r: &Range<usize>) -> bool {
    r.end == seen.plain.text.len() || seen.plain.text[r.end..].starts_with('\n')
}

/// Whether what `new` has besides `old`, which is at `at`, is around it already: then what was around `old` is around all of it.
fn added(seen: &Seen, at: &Range<usize>, new: &str, e: &Edit) -> bool {
    let text = &seen.plain.text;
    let old = &text[at.clone()];
    if new.len() <= old.len() {
        return false;
    }
    let fits = |r: &Range<usize>| {
        let (begins, ends) = (e.before.trim().is_empty() && text[..r.start].trim().is_empty(), e.after.trim().is_empty() && text[r.end..].trim().is_empty());
        (seen.around(r, &e.want(new)).same, usize::from(begins) + usize::from(ends))
    };
    let was = fits(at);
    new.match_indices(old).any(|(i, _)| {
        let Some(from) = at.start.checked_sub(i) else { return false };
        let r = from..from + new.len();
        text.get(r.clone()) == Some(new) && fits(&r) > was
    })
}

/// Whether `new` is already where `old` was.
fn already(seen: &Seen, new: &str, e: &Edit) -> bool {
    const NEAR: usize = 30;
    let letters = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let (before, after) = (letters(&e.before), letters(&e.after));
    let (before, after) = (last(&before, NEAR), first(&after, NEAR));
    let text = &seen.plain.text;
    let words = marks::plain(new).text;
    if words.trim().is_empty() {
        // It was taken out: what was around it is side by side.
        let both = format!("{before}{after}");
        return !before.is_empty() && !after.is_empty() && letters(text).contains(&both);
    }
    let there = seen.places(&words, true);
    let whole = |r: &Range<usize>| starts_line(seen, r) && ends_line(seen, r);
    if before.is_empty() && after.is_empty() {
        return there.len() == 1 && whole(&there[0]);
    }
    let lines = e.before.ends_with('\n') && e.after.starts_with('\n');
    there.iter().any(|r| {
        let ends = !before.is_empty() && letters(last(&text[..r.start], 4 * NEAR)).ends_with(before);
        let starts = !after.is_empty() && letters(first(&text[r.end..], 4 * NEAR)).starts_with(after);
        // A part of what somebody else has written there is not it.
        if whole(r) { ends || starts } else { !lines && ends && starts }
    })
}

/// `at` with all of the marks it begins or ends in, and the notes right at its ends.
fn cover(tokens: &[Token], at: Range<usize>) -> Range<usize> {
    let (mut from, mut to) = (at.start, at.end);
    for t in tokens.iter().filter(|t| t.kind != Kind::High) {
        if t.at.start < to && from < t.at.end || t.kind == Kind::Point && t.at.start == to {
            from = from.min(t.at.start);
            to = to.max(t.at.end);
        }
    }
    for t in tokens.iter().rev().filter(|t| t.kind == Kind::Point) {
        if t.at.end == from {
            from = t.at.start;
        }
    }
    from..to
}

/// What the paragraph `old` of `base` is in `now`, without marks. None when nothing is left of it.
pub fn region(base: &str, now: &str, old: &str) -> Option<String> {
    let at = region_of(base, now, &Edit { old: old.into(), ..Edit::default() })?;
    Some(marks::plain(&now[at]).text)
}

/// Where in `now` the paragraph `e.old` of `base` is, whatever it says now, by the lines around it that are in both. The rest of
/// `e` tells which one it is when `base` has several.
pub fn region_of(base: &str, now: &str, e: &Edit) -> Option<Range<usize>> {
    let old = e.old.replace("\r\n", "\n");
    let (was, is) = (Seen::new(base), Seen::new(now));
    let (at, _) = the_place(&was, old.trim_matches('\n'), e, Among::default())?;
    let (a, b) = (full(&was.plain.text), full(&is.plain.text));
    let pairs = same_lines(&a, &b);
    // The lines of it, and between which lines that did not change they are.
    let from = a.partition_point(|l| l.0.end < at.start);
    let to = a.partition_point(|l| l.0.start < at.end);
    let k = pairs.partition_point(|p| p.0 < from);
    let l = pairs.partition_point(|p| p.0 < to);
    let edges = |i: usize, j: usize| {
        let start = if i == 0 { (0, 0) } else { (pairs[i - 1].0 + 1, pairs[i - 1].1 + 1) };
        (start, pairs.get(j).copied().unwrap_or((a.len(), b.len())))
    };
    let ((a0, b0), (a1, b1)) = edges(k, l);
    let (own, there) = (paragraphs(&was.plain.text, &a[a0..a1]), paragraphs(&is.plain.text, &b[b0..b1]));
    let first_own = own.partition_point(|p| p.end <= at.start);
    let n = own[first_own..].iter().take_while(|p| p.start < at.end).count().max(1);
    let found = if there.is_empty() {
        return None;
    } else if own.len() == there.len() {
        there[first_own].start..there[first_own + n - 1].end
    } else {
        // Paragraphs came or went beside it: the one most like it, or all when it was alone there.
        let text = &was.plain.text[at.clone()];
        let n = n.min(there.len());
        let windows = there.windows(n).map(|w| w[0].start..w[n - 1].end);
        let (best, much) = windows.map(|r| (r.clone(), alike(text, &is.plain.text[r]))).fold((0..0, -1.0), |x, y| if y.1 > x.1 { y } else { x });
        if much >= 0.3 {
            best
        } else if own.len() == n && there.len() > n {
            there[0].start..there[there.len() - 1].end
        } else {
            return None;
        }
    };
    Some(cover(&marks::tokens(now), is.plain.of(&found, now)))
}

/// The lines that are not empty: where, and what.
fn full(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut at = 0;
    let mut out = vec![];
    for l in text.split('\n') {
        if !l.trim().is_empty() {
            out.push((at..at + l.len(), l.trim_end()));
        }
        at += l.len() + 1;
    }
    out
}

/// `lines` of `text` in paragraphs: an empty line is between two.
fn paragraphs(text: &str, lines: &[(Range<usize>, &str)]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    for (r, _) in lines {
        match out.last_mut() {
            Some(p) if text[p.end..r.start].matches('\n').count() < 2 => p.end = r.end,
            _ => out.push(r.clone()),
        }
    }
    out
}

/// The longest run of lines that are in both, in the same order: pairs of their numbers.
fn same_lines(a: &[(Range<usize>, &str)], b: &[(Range<usize>, &str)]) -> Vec<(usize, usize)> {
    const MOST: usize = 4_000_000;
    let same = |i: usize, j: usize| a[i].1 == b[j].1;
    let head = (0..a.len().min(b.len())).take_while(|&i| same(i, i)).count();
    let left = a.len().min(b.len()) - head;
    let tail = (1..=left).take_while(|&i| same(a.len() - i, b.len() - i)).count();
    let mut out: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    let (n, m) = (a.len() - head - tail, b.len() - head - tail);
    if n * m <= MOST {
        let mut len = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                len[i * (m + 1) + j] = if same(head + i, head + j) {
                    len[(i + 1) * (m + 1) + j + 1] + 1
                } else {
                    len[(i + 1) * (m + 1) + j].max(len[i * (m + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if same(head + i, head + j) {
                out.push((head + i, head + j));
                i += 1;
                j += 1;
            } else if len[(i + 1) * (m + 1) + j] >= len[i * (m + 1) + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..tail).rev().map(|i| (a.len() - 1 - i, b.len() - 1 - i)));
    out
}

/// How much two texts have in common, by their pairs of letters: 1.0 is all.
fn alike(a: &str, b: &str) -> f64 {
    let pairs = |s: &str| {
        let letters: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
        let mut out: HashMap<(char, char), i64> = HashMap::new();
        for w in letters.windows(2) {
            *out.entry((w[0], w[1])).or_default() += 1;
        }
        out
    };
    let (a, b) = (pairs(a), pairs(b));
    let all: i64 = a.values().chain(b.values()).sum();
    let both: i64 = a.iter().map(|(k, n)| b.get(k).map_or(0, |m| *n.min(m))).sum();
    if all == 0 { 0.0 } else { 2.0 * both as f64 / all as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "# 上线\n\n总共两步。\n\n## 1. 准备\n\n先看日志。\n\n先换缓存。\n\n再换数据库。\n\n## 2. 收尾\n\n先看日志。\n\n写总结。\n";

    fn edit(old: &str, new: &str) -> Edit {
        Edit { old: old.into(), new: new.into(), ..Edit::default() }
    }

    fn text(a: Applied) -> String {
        match a {
            Applied::New { text, lost } if lost.is_empty() => text,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn replaces_one() {
        assert_eq!(text(apply(DOC, &edit("先换缓存。", "先换缓存，观察一天。\n"))), DOC.replace("先换缓存。", "先换缓存，观察一天。"));
        // Two alike: under which heading, or beside what.
        let two = Edit { heading: "2. 收尾".into(), ..edit("先看日志。", "看两遍日志。") };
        let want = DOC.replace("先看日志。\n\n写", "看两遍日志。\n\n写");
        assert_eq!(text(apply(DOC, &two)), want);
        let near = Edit { after: "\n\n写总结。\n".into(), ..edit("先看日志。", "看两遍日志。") };
        assert_eq!(text(apply(DOC, &near)), want);
        assert_eq!(apply(DOC, &edit("先看日志。", "x")), Applied::Conflict, "nothing says which");
        // Lines end as they do on another system.
        assert_eq!(text(apply("a\n\nb one\nb two\n", &edit("b one\r\nb two", "c\r\nd"))), "a\n\nc\nd\n");
    }

    #[test]
    fn an_empty_new_takes_it_out() {
        assert_eq!(text(apply(DOC, &edit("先换缓存。", ""))), DOC.replace("先换缓存。\n\n", ""));
        assert_eq!(text(apply("a\n\nb\n", &edit("b", ""))), "a\n");
        assert_eq!(text(apply("a\n\nb", &edit("a", ""))), "b");
        assert_eq!(text(apply("a\nb\n\nc\n", &edit("b", ""))), "a\n\nc\n", "a line of a paragraph");
        assert_eq!(text(apply("some words here\n", &edit(" words", ""))), "some here\n");
    }

    #[test]
    fn not_there_is_a_conflict() {
        assert_eq!(apply(DOC, &edit("先换网络。", "x")), Applied::Conflict);
        assert_eq!(apply(DOC, &edit("", "x")), Applied::Conflict);
        assert_eq!(apply(DOC, &edit("\n", "x")), Applied::Conflict);
        // It has changed, and its few letters are in another one: that is not the one.
        let now = "# T\n\ndone\n\nlooks ok to me\n";
        let e = Edit { heading: "T".into(), before: "T\n\n".into(), after: "\n\nlooks ok to me".into(), ..edit("ok", "fine") };
        assert_eq!(apply(now, &e), Applied::Conflict);
        // More of them: it was a paragraph, and is now a part of one that somebody else wrote.
        let e = Edit { before: "T\n\n".into(), after: "\n\nend".into(), ..edit("the first step", "the 1st step") };
        assert_eq!(apply("# T\n\nnow the first step comes later\n\nend\n", &e), Applied::Conflict);
        assert_eq!(text(apply("# T\n\nx\n\nthe first step\n\ny\n", &e)), "# T\n\nx\n\nthe 1st step\n\ny\n");
        // The same, and what is new is by chance what another one says.
        let e = Edit { before: "总共两步。\n\n## 1. 准备\n\n".into(), after: "\n\n先换缓存。".into(), ..edit("看日志吧。", "写总结。") };
        assert_eq!(apply(DOC, &e), Applied::Conflict);
    }

    #[test]
    fn already_there() {
        let e = Edit { before: "先看日志。\n\n".into(), after: "\n\n再换数据库。".into(), ..edit("先停机。", "先换缓存。") };
        assert_eq!(apply(DOC, &e), Applied::Already);
        assert_eq!(apply(DOC, &Edit { before: "改过了。\n\n".into(), ..e.clone() }), Applied::Already, "one side is enough");
        assert_eq!(apply(DOC, &edit("先停机。", "先换缓存。")), Applied::Already, "a command that says nothing else");
        // Taken out.
        assert_eq!(apply(DOC, &Edit { after: "\n\n先换缓存。".into(), ..edit("停一下。", "") }), Applied::Conflict);
        assert_eq!(apply(DOC, &Edit { before: "先看日志。\n\n".into(), after: "\n\n先换缓存。".into(), ..edit("停一下。", "") }), Applied::Already);
        assert_eq!(text(apply(DOC, &edit("先换缓存。", "先换缓存。"))), DOC);
    }

    #[test]
    fn a_part_of_what_they_wrote_is_not_what_was_to_be_written() {
        // It was made shorter here, and longer there: both began the same.
        let e = Edit { before: "先看日志。\n\n".into(), after: "\n\n再换数据库。".into(), ..edit("先换缓存，观察一天。", "先换缓存") };
        let now = DOC.replace("先换缓存。", "先换缓存，再压测。");
        assert_eq!(apply(&now, &e), Applied::Conflict);
        assert_eq!(apply(&DOC.replace("先换缓存。", "先换缓存"), &e), Applied::Already);
        let e = Edit { new: "观察一天。".into(), ..e };
        assert_eq!(apply(&DOC.replace("先换缓存。", "还是观察一天。"), &e), Applied::Conflict);
        // In a line, or with nothing said of what is around it.
        let e = Edit { before: "x ".into(), after: " y".into(), ..edit("one two three", "one") };
        assert_eq!(apply("x one more y\n", &e), Applied::Conflict);
        assert_eq!(apply("x one y\n", &e), Applied::Already);
        assert_eq!(apply("one more\n", &edit("one two three", "one")), Applied::Conflict);
    }

    #[test]
    fn what_was_added_to_it_is_added_once() {
        let more = |before: &str, after: &str| Edit { before: before.into(), after: after.into(), ..edit("- a\n- b", "- a\n- b\n- c") };
        for (before, after, was) in [("T\n\n", "\n\nend", "T\n\n- a\n- b\n\nend\n"), ("T\n\n", "\n", "T\n\n- a\n- b\n"), ("T\n\n", "", "T\n\n- a\n- b\n"), ("", "\n\nend", "- a\n- b\n\nend\n")] {
            let now = text(apply(was, &more(before, after)));
            assert_eq!(now, was.replace("- b", "- b\n- c"));
            assert_eq!(apply(&now, &more(before, after)), Applied::Already, "{was}");
        }
        // In front of it.
        let e = Edit { before: "T\n\n".into(), after: "\n\nend".into(), ..edit("- b", "- a\n- b") };
        assert_eq!(apply("T\n\n- a\n- b\n\nend\n", &e), Applied::Already);
        // The same line twice is what somebody may want.
        let e = Edit { before: "T\n\n".into(), after: "\n\n- a\n\nend".into(), ..edit("- a", "- a\n\n- a") };
        assert_eq!(text(apply("T\n\n- a\n\n- a\n\nend\n", &e)), "T\n\n- a\n\n- a\n\n- a\n\nend\n");
    }

    #[test]
    fn one_of_two_alike_is_not_the_other() {
        let two = "# A\n\nask the owner first\n\nx one\n\n# B\n\nask the owner first\n\ny two\n";
        let e = Edit { heading: "A".into(), before: "A\n\n".into(), after: "\n\nx one".into(), ..edit("ask the owner first", "do not ask") };
        assert_eq!(text(apply(two, &e)), two.replacen("ask the owner first", "do not ask", 1));
        assert_eq!(apply(&two.replacen("ask the owner first", "ask them all", 1), &e), Applied::Conflict);
        // It went to another place with what was beside it, or its heading has another name.
        assert!(matches!(apply("# C\n\nask the owner first\n\nx one\n", &e), Applied::New { .. }));
    }

    /// The same under one heading: only what is around them tells them apart.
    #[test]
    fn one_of_two_under_one_heading_is_not_the_other() {
        let two = "## A\n\nx one\n\nto be said\n\ny two\n\nto be said\n\nz three\n";
        let e = Edit { heading: "A".into(), before: "## A\n\nx one\n\n".into(), after: "\n\ny two\n\nto be".into(), ..edit("to be said", "mine") };
        assert_eq!(places(two, &e), Among { all: 2, under: 2 });
        assert_eq!(text(apply_among(two, &e, places(two, &e))), two.replacen("to be said", "mine", 1));
        assert_eq!(apply_among(&two.replacen("to be said", "theirs", 1), &e, places(two, &e)), Applied::Conflict);
        // The other one is another by now: this is still it.
        assert_eq!(text(apply_among("## A\n\nx one\n\nto be said\n\ny two\n\nto be sure\n\nz three\n", &e, places(two, &e))), "## A\n\nx one\n\nmine\n\ny two\n\nto be sure\n\nz three\n");
    }

    /// The heading above has another number by now; the paragraph is the only one that says this, as it always was.
    #[test]
    fn a_heading_that_was_renamed_is_no_reason_to_ask() {
        let was = "# Plan\n\nabout it\n\n## 2. Steps\n\nshort\n\nfirst the cache, then the rest\n\nmore\n";
        let e = Edit { heading: "2. Steps".into(), before: "# Plan\n\nabout it\n\n## 2. Steps\n\nshort\n\n".into(), after: "\n\nmore\n".into(), ..edit("first the cache, then the rest", "mine") };
        let now = was.replace("## 2. Steps", "## 2. Before\n\nnew words of an agent\n\n## 3. Steps");
        assert_eq!(text(apply_among(&now, &e, places(was, &e))), now.replace("first the cache, then the rest", "mine"));
    }

    #[test]
    fn marks_in_the_old_do_not_matter() {
        let now = DOC.replace("先换缓存。", "{==先换==}{>>1<<}缓存{>>2<<}。{>>3<<}");
        let want = DOC.replace("先换缓存。", "{==先换==}{>>1<<}缓存{>>2<<}，再等。{>>3<<}");
        assert_eq!(text(apply(&now, &edit("先换缓存。", "先换缓存，再等。"))), want);
        assert_eq!(text(apply(&now, &edit("{==先换==}{>>old<<}缓存。", "先换缓存，再等。"))), want);
        let Applied::New { text: new, lost } = apply(&now, &edit("先换缓存。", "停机。")) else { panic!() };
        assert_eq!(new, DOC.replace("先换缓存。", "停机。{>>3<<}"));
        assert_eq!(lost.iter().map(|m| m.note.as_str()).collect::<Vec<_>>(), ["1", "2"]);
        // Taken out with all that was on it.
        let Applied::New { text: new, lost } = apply(&now, &edit("先换缓存。", "")) else { panic!() };
        assert_eq!((new, lost.len()), (DOC.replace("先换缓存。\n\n", ""), 3));
        // Only a part of what a note is on: the rest of its words stay.
        let Applied::New { text: new, lost } = apply("a {==one two==}{>>n<<} b\n", &edit("two b", "three")) else { panic!() };
        assert_eq!((new.as_str(), lost.len()), ("a one three\n", 1));
        // In code they are no marks.
        let code = "```\n{==a==}{>>n<<}\n```\n";
        assert_eq!(text(apply(code, &edit("{==a==}{>>n<<}", "{>>m<<}"))), "```\n{>>m<<}\n```\n");
        assert_eq!(text(apply(code, &edit(code, "```\nx\n```"))), "```\nx\n```\n");
    }

    #[test]
    fn region_of_a_paragraph_that_changed() {
        let now = DOC.replace("先换缓存。", "先换缓存，{==再压测==}{>>n<<}。").replace("总共两步", "总共三步").replace("写总结。", "写总结。\n\n散会。");
        assert_eq!(region(DOC, &now, "先换缓存。").as_deref(), Some("先换缓存，再压测。"));
        assert_eq!(region(DOC, DOC, "先换缓存。").as_deref(), Some("先换缓存。"));
        // The one beside it changed too, and one more came.
        let now = DOC.replace("先看日志。\n\n先换缓存。\n\n再换数据库。", "先看看日志。\n\n先换大缓存。\n\n还有别的。\n\n再换数据库了。");
        assert_eq!(region(DOC, &now, "先换缓存。").as_deref(), Some("先换大缓存。"));
        // A list, one line of it.
        let (base, now) = ("a\n\n- one\n- two\n- three\n\nb\n", "a\n\n- one\n- 2\n- three\n\nb\n");
        assert_eq!(region(base, now, "- one\n- two\n- three").as_deref(), Some("- one\n- 2\n- three"));
        // Several alike in the old one: which it was is told by the rest of the change.
        let e = Edit { heading: "2. 收尾".into(), ..edit("先看日志。", "") };
        let now = DOC.replace("先看日志。\n\n写", "先看监控。\n\n写");
        assert_eq!(region_of(DOC, &now, &e).map(|r| &now[r]), Some("先看监控。"));
        assert_eq!(region(DOC, &now, "先看日志。"), None);
    }

    #[test]
    fn region_of_one_that_is_gone() {
        assert_eq!(region(DOC, &DOC.replace("先换缓存。\n\n", ""), "先换缓存。"), None);
        assert_eq!(region(DOC, "", "先换缓存。"), None);
        assert_eq!(region(DOC, DOC, "从来没有。"), None);
        assert_eq!((region(DOC, DOC, ""), region(DOC, DOC, "\n")), (None, None));
    }
}
