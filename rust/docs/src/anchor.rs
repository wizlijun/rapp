//! Where the words of a note are, in a document that has changed since (spec 2026-12-21-rapp-live-doc-step2-design, §9.4).
//! What cannot be told for sure is not told: a note on the wrong words is worse than one that is on none.

use crate::marks::{self, Kind, Plain};
use std::ops::Range;

/// Words this long that are in the document once are the ones, whatever is around them.
pub const LONG: usize = 8;

pub struct Want<'a> {
    pub quote: &'a str,
    /// The heading they were under, "" for none or for not known.
    pub heading: &'a str,
    pub before: &'a str,
    pub after: &'a str,
    /// [line_hash] of the line they were in.
    pub line_hash: Option<&'a str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Where they are in the document, signs of marks left out at both ends.
    At(Range<usize>),
    /// In several places, and nothing says which.
    Tie,
    None,
}

/// A document, read once to find many notes in it.
pub struct Page<'a>(Seen<'a>);

impl<'a> Page<'a> {
    pub fn new(md: &'a str) -> Page<'a> {
        Page(Seen::new(md))
    }

    pub fn md(&self) -> &'a str {
        self.0.md
    }

    /// Where the words of `want` are.
    pub fn find(&self, want: &Want) -> Found {
        find_in(&self.0, want)
    }

    /// What is around `at`; no marks are in it.
    pub fn here(&self, at: &Range<usize>) -> Here {
        here_in(&self.0, at)
    }
}

/// Where the words of `want` are in `md`.
pub fn find(md: &str, want: &Want) -> Found {
    find_in(&Seen::new(md), want)
}

fn find_in(seen: &Seen, want: &Want) -> Found {
    if want.quote.is_empty() {
        return Found::None;
    }
    let md = seen.md;
    let there = seen.places(want.quote, false);
    match &there[..] {
        [] => Found::None,
        [one] => {
            let sure = want.quote.chars().count() >= LONG || seen.around(one, want).sure();
            if sure { Found::At(seen.plain.of(one, md)) } else { Found::None }
        }
        // The best of several can still be a stranger, when the right one has gone: it has to look like the one, too.
        _ => match seen.best(&there, want) {
            Some(at) if seen.known(&there, &at, want) => Found::At(seen.plain.of(&at, md)),
            Some(_) => Found::None,
            None => Found::Tie,
        },
    }
}

/// How much of what was around some words is around them now, in letters; spaces and line ends do not count.
pub(crate) struct Around {
    pub same: usize,
    pub of: usize,
}

impl Around {
    /// Eight of ten letters.
    pub fn sure(&self) -> bool {
        self.of > 0 && self.same * 10 >= self.of * 8
    }
}

/// A document, read once for many questions.
pub(crate) struct Seen<'a> {
    pub md: &'a str,
    pub plain: Plain,
    lines: Vec<marks::Line>,
    headings: Vec<Heading>,
}

impl<'a> Seen<'a> {
    pub fn new(md: &'a str) -> Self {
        Self { md, plain: marks::plain(md), lines: marks::lines(md), headings: headings(md) }
    }

    /// The line of `md` that the byte `at` is in.
    fn line(&self, at: usize) -> &marks::Line {
        &self.lines[self.lines.partition_point(|l| l.at.end < at).min(self.lines.len() - 1)]
    }

    pub fn in_code(&self, at: usize) -> bool {
        self.line(at).code
    }

    /// Where `words` are in the plain text; with `code`, in code and in the front matter too.
    pub fn places(&self, words: &str, code: bool) -> Vec<Range<usize>> {
        let (text, mut from, mut out) = (&self.plain.text, 0, vec![]);
        while let Some(at) = text[from..].find(words).map(|i| from + i) {
            let r = at..at + words.len();
            let md = self.plain.of(&r, self.md);
            if code || !self.in_code(md.start) && !self.in_code(md.end) {
                out.push(r);
            }
            from = at + words.chars().next().map_or(1, char::len_utf8);
        }
        out
    }

    pub fn around(&self, at: &Range<usize>, want: &Want) -> Around {
        let letters = |c: &char| !c.is_whitespace();
        let text = &self.plain.text;
        let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| a.zip(b).take_while(|(a, b)| a == b).count();
        let before = same(&mut text[..at.start].chars().rev().filter(letters), &mut want.before.chars().rev().filter(letters));
        let after = same(&mut text[at.end..].chars().filter(letters), &mut want.after.chars().filter(letters));
        let of = want.before.chars().chain(want.after.chars()).filter(letters).count();
        Around { same: before + after, of }
    }

    /// Whether the words at `at` are under the heading of `want`.
    pub fn under(&self, at: &Range<usize>, want: &Want) -> bool {
        let line = self.line(self.plain.of(at, self.md).start).at.start;
        let own = self.headings.iter().rev().find(|h| h.at <= line);
        !want.heading.is_empty() && own.is_some_and(|h| h.text == clean_heading(want.heading.trim_start_matches('#')))
    }

    /// Whether `at`, the best of several, is the one: long words with half of what was around them, or a third when they
    /// are the only ones under their heading; short ones with eight letters of ten, as when they are alone.
    fn known(&self, there: &[Range<usize>], at: &Range<usize>, want: &Want) -> bool {
        let around = self.around(at, want);
        let long = want.quote.chars().count() >= LONG;
        let only = || self.under(at, want) && there.iter().filter(|r| self.under(r, want)).count() == 1;
        if around.of == 0 {
            return long && (only() || want.line_hash.is_some_and(|h| self.hash(at) == h));
        }
        around.sure() || long && (around.same * 2 >= around.of || only() && around.same * 3 >= around.of)
    }

    /// [line_hash] of the line that `at` starts in.
    fn hash(&self, at: &Range<usize>) -> String {
        line_hash(&self.md[self.line(self.plain.of(at, self.md).start).at.clone()])
    }

    /// The one of several that is better than all others: under the same heading, then with the most around it unchanged, then in
    /// the same line.
    pub fn best(&self, there: &[Range<usize>], want: &Want) -> Option<Range<usize>> {
        let score = |r: &Range<usize>| (self.under(r, want), self.around(r, want).same);
        let top = there.iter().map(score).max()?;
        let first: Vec<&Range<usize>> = there.iter().filter(|r| score(r) == top).collect();
        if let [one] = first[..] {
            return Some(one.clone());
        }
        let hash = want.line_hash?;
        let mut same = first.iter().filter(|r| self.hash(r) == hash);
        same.next().filter(|_| same.next().is_none()).map(|r| (*r).clone())
    }
}

/// Whether `words` are in `md`, and only in code or in the front matter.
pub fn only_in_code(md: &str, words: &str) -> bool {
    let seen = Seen::new(md);
    seen.places(words, false).is_empty() && !seen.places(words, true).is_empty()
}

/// What is around some words, to find them by later.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Here {
    pub heading: String,
    pub before: String,
    pub after: String,
    /// From 1.
    pub line: u32,
    pub line_hash: String,
}

/// So many letters before and after some words are kept.
const AROUND: usize = 30;

/// What is around `at`, bytes of `md`; no marks are in it.
pub fn here(md: &str, at: &Range<usize>) -> Here {
    here_in(&Seen::new(md), at)
}

fn here_in(seen: &Seen, at: &Range<usize>) -> Here {
    let (md, plain, lines) = (seen.md, &seen.plain, &seen.lines);
    let (from, to) = (plain.map.partition_point(|p| *p < at.start), plain.map.partition_point(|p| *p < at.end));
    let line = lines.partition_point(|l| l.at.end < at.start).min(lines.len() - 1);
    Here {
        heading: seen.headings.iter().rev().find(|h| h.at <= at.start).map_or(String::new(), |h| h.text.clone()),
        before: last(&plain.text[..from], AROUND).into(),
        after: first(&plain.text[to..], AROUND).into(),
        line: line as u32 + 1,
        line_hash: line_hash(&md[lines[line].at.clone()]),
    }
}

/// The last `n` letters of `s`.
pub fn last(s: &str, n: usize) -> &str {
    s.char_indices().rev().take(n).last().map_or("", |(i, _)| &s[i..])
}

/// The first `n` letters of `s`.
pub fn first(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// The check value of a line without its marks.
pub fn line_hash(line: &str) -> String {
    crate::rev(marks::plain(line).text.trim_end_matches('\r').as_bytes())
}

/// A heading of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Heading {
    pub level: u8,
    /// Its words, with no signs of marks, highlights and [[pages]]: what note.md names its node.
    pub text: String,
    /// From 1.
    pub line: u32,
    /// Where its line starts.
    pub at: usize,
}

/// The headings of `md`, as note.md sees them: lines that start with # signs, none in code.
pub fn headings(md: &str) -> Vec<Heading> {
    let lines = marks::lines(md);
    let heading = |(i, l): (usize, &marks::Line)| {
        let text = md[l.at.clone()].trim_end_matches('\r');
        let level = text.len() - text.trim_start_matches('#').len();
        let is = !l.code && (1..=6).contains(&level) && text[level..].starts_with(char::is_whitespace);
        is.then(|| Heading { level: level as u8, text: clean_heading(&text[level..]), line: i as u32 + 1, at: l.at.start })
    };
    lines.iter().enumerate().filter_map(heading).collect()
}

/// The nearest heading before the byte `at` of `md` (or in its line), and its line from 1; ("", 0) for none.
pub fn heading_at(md: &str, at: usize) -> (String, u32) {
    headings(md).into_iter().rev().find(|h| h.at <= at).map_or((String::new(), 0), |h| (h.text, h.line))
}

/// The words of a heading as note.md's cleanHeading leaves them.
pub(crate) fn clean_heading(text: &str) -> String {
    let mut s = marks::plain(text).text;
    for m in marks::tokens(&s).iter().rev().filter(|t| t.kind == Kind::High) {
        s = format!("{}{}{}", &s[..m.at.start], &s[m.words.clone()], &s[m.at.end..]);
    }
    for r in marks::others(&s).iter().rev() {
        s = format!("{}{}{}", &s[..r.start], &s[r.start + 2..r.end - 2], &s[r.end..]);
    }
    // Two spaces and more are one.
    let mut out = String::new();
    for word in s.split_inclusive(char::is_whitespace) {
        if !word.trim().is_empty() || !out.ends_with(char::is_whitespace) {
            out.push_str(word);
        } else if !out.ends_with(' ') {
            out.pop();
            out.push(' ');
        }
    }
    out.trim().trim_end_matches('#').trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn want<'a>(quote: &'a str, before: &'a str, after: &'a str) -> Want<'a> {
        Want { quote, heading: "", before, after, line_hash: None }
    }

    fn at(md: &str, words: &str, nth: usize) -> Found {
        let (start, _) = md.match_indices(words).nth(nth).unwrap();
        Found::At(start..start + words.len())
    }

    #[test]
    fn one_long_enough_is_it() {
        let md = "# T\n\nAll is new here, wait {==a whole==}{>>n<<} day, and go.\n";
        assert_eq!(find(md, &want("and go.", "x", "y")), Found::None, "seven");
        assert_eq!(find(md, &want("here, wait", "", "")), at(md, "here, wait", 0));
        // Over a mark: the signs in it are no part of the words, those in the middle are in between.
        let Found::At(r) = find(md, &want("wait a whole day", "", "")) else { panic!() };
        assert_eq!(&md[r], "wait {==a whole==}{>>n<<} day");
        let Found::At(r) = find("x {==eight letters==}{>>n<<} y", &want("eight letters", "", "")) else { panic!() };
        assert_eq!(r, 5..18);
        assert_eq!(find(md, &want("not in there", "", "")), Found::None);
        assert_eq!(find(md, &want("", "", "")), Found::None);
    }

    #[test]
    fn a_short_one_needs_its_neighbours() {
        let md = "这次分两步上：先换缓存，再换数据库，都能单独退回。\n";
        assert_eq!(find(md, &want("先换缓存", "这次分两步上：", "，再换数据库")), at(md, "先换缓存", 0));
        assert_eq!(find(md, &want("先换缓存", "我们昨天说好：", "，然后回家吃饭")), Found::None);
        assert_eq!(find(md, &want("先换缓存", "", "")), Found::None, "nothing is known of it");
        // A line end more or less is no other neighbour.
        assert_eq!(find("分两步上：\n先换缓存，\n再换", &want("先换缓存", "分两步上：", "，再换")), at("分两步上：\n先换缓存", "先换缓存", 0));
    }

    #[test]
    fn two_alike_are_told_by_what_is_around() {
        let md = "One: check the logs first. Two: check the logs first and go.\n";
        assert_eq!(find(md, &want("check the logs first", "Two: ", " and go.")), at(md, "check the logs first", 1));
        assert_eq!(find(md, &want("check the logs first", "One: ", ". Two")), at(md, "check the logs first", 0));
    }

    #[test]
    fn the_heading_comes_first() {
        let md = "# A\n\nso check the logs first now\n\n## B ^^b^^\n\ncheck the logs first now and\n";
        let one = |heading| Want { heading, ..want("check the logs first", "so ", " now or") };
        assert_eq!(find(md, &one("B b")), at(md, "check the logs first", 1));
        assert_eq!(find(md, &one("A")), at(md, "check the logs first", 0));
        assert_eq!(find(md, &one("C")), at(md, "check the logs first", 0), "no such heading: by what is around");
        // It has gone, and the others are strangers.
        assert_eq!(find(md, &Want { heading: "B b", ..want("check the logs first", "we never ", ", or do we?") }), Found::None);
    }

    #[test]
    fn a_tie_is_nobody() {
        let md = "- check the logs\n- check the logs\n- check the logs\n";
        assert_eq!(find(md, &want("check the logs", "- ", "\n- ")), Found::Tie);
        assert_eq!(find(md, &Want { line_hash: Some(&line_hash("- check the logs")), ..want("check the logs", "", "") }), Found::Tie);
    }

    #[test]
    fn a_tie_is_settled_by_the_line() {
        let md = "x\n\n- check the logs, then a\n\nx\n\n- check the logs, then {==b==}{>>n<<}\n";
        let hash = line_hash("- check the logs, then b");
        assert_eq!(find(md, &Want { line_hash: Some(&hash), ..want("check the logs", "", "") }), at(md, "check the logs", 1));
        assert_eq!(find(md, &want("check the logs", "", "")), Found::Tie);
    }

    #[test]
    fn code_does_not_count() {
        let md = "---\nt: check the logs\n---\n```\ncheck the logs\n```\ncheck the logs\n";
        assert_eq!(find(md, &want("check the logs", "", "")), at(md, "check the logs", 2));
        assert_eq!(find("```\ncheck the logs\n```\n", &want("check the logs", "", "")), Found::None);
    }

    #[test]
    fn headings_are_what_note_md_calls_them() {
        let md = "---\n# no\n---\n# One\n```\n# no\n```\n#no\n##  Two {==a==}{>>n<<}  ^^b^^ ==c== [[d]]\ntext\n";
        let all: Vec<(u8, String, u32)> = headings(md).into_iter().map(|h| (h.level, h.text, h.line)).collect();
        assert_eq!(all, [(1, "One".to_string(), 4), (2, "Two a b c d".to_string(), 9)]);
        assert_eq!(heading_at(md, md.len()), ("Two a b c d".into(), 9));
        assert_eq!(heading_at(md, md.find("Two").unwrap()), ("Two a b c d".into(), 9), "in its own line");
        assert_eq!(heading_at("text", 2), (String::new(), 0));
        assert_eq!(line_hash("a {==b==}{>>n<<}"), crate::rev(b"a b"));
    }

    /// Fifty documents, each changed twenty times over: nothing is found at the wrong place.
    #[test]
    #[ignore = "slow; prints how many"]
    fn shifted_a_thousand_times() {
        let mut seed = 20261221u64;
        let mut roll = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as usize
        };
        const WORDS: &[&str] = &["cache", "先换缓存", "database", "数据库", "wait", "观察一天", "logs", "回滚", "then", "以后", "a day", "上线", "check", "一次", "both", "负载", "slow", "再说"];
        let (mut right, mut wrong, mut hangs, mut last_alike, mut same_place, mut gone) = ([0, 0], 0, [0, 0], 0, 0, 0);
        for _ in 0..50 {
            // Each line has a number of its own that the document does not show: where the words went is known.
            let mut next = 0;
            let mut line = |roll: &mut dyn FnMut(usize) -> usize| {
                next += 1;
                let text = match roll(12) {
                    0 => format!("## {} {}", WORDS[roll(WORDS.len())], roll(9)),
                    1 => "- check the logs once more".to_string(),
                    _ => (0..4 + roll(8)).map(|_| WORDS[roll(WORDS.len())]).collect::<Vec<_>>().join(" "),
                };
                (next, text)
            };
            let lines: Vec<(u64, String)> = (0..40).map(|_| line(&mut roll)).collect();
            let text = |lines: &[(u64, String)]| lines.iter().map(|l| l.1.clone() + "\n\n").collect::<String>();
            let md = text(&lines);
            // Words of twenty lines, with what is around them.
            let start = |lines: &[(u64, String)], i: usize| lines[..i].iter().map(|l| l.1.len() + 2).sum::<usize>();
            let mut wants = vec![];
            for _ in 0..20 {
                let i = roll(lines.len());
                let (id, l) = &lines[i];
                let words: Vec<(usize, &str)> = l.split(' ').map(|w| (w.as_ptr() as usize - l.as_ptr() as usize, w)).collect();
                let a = roll(words.len());
                let b = a + roll((words.len() - a).min(5));
                let from = words[a].0;
                let to = words[b].0 + words[b].1.len();
                let base = start(&lines, i);
                let around = (last(&md[..base + from], 30).to_string(), first(&md[base + to..], 30).to_string());
                wants.push((*id, from, l[from..to].to_string(), heading_at(&md, base + from).0, around, line_hash(l)));
            }
            let first_lines = lines;
            let beside = |now: &[(u64, String)], k: usize, id: u64| {
                let i = first_lines.iter().position(|l| l.0 == id).unwrap();
                let id_of = |lines: &[(u64, String)], i: usize| lines.get(i).map(|l| l.0);
                k > 0 && i > 0 && now[k - 1].0 == first_lines[i - 1].0 || k + 1 < now.len() && id_of(now, k + 1) == id_of(&first_lines, i + 1)
            };
            for _ in 0..20 {
                // From one change to about a third of the lines.
                let mut lines = first_lines.clone();
                for _ in 0..1 + roll(13) {
                    let i = roll(lines.len());
                    match roll(4) {
                        0 => lines.insert(i, line(&mut roll)),
                        1 => drop(lines.remove(i)),
                        2 => lines[i] = line(&mut roll),
                        _ => lines[i].1.push_str(" ok"),
                    }
                }
                let md = text(&lines);
                for (id, from, quote, heading, (before, after), hash) in &wants {
                    let want = Want { quote, heading, before, after, line_hash: Some(hash) };
                    let truth = lines.iter().position(|l| l.0 == *id).map(|i| start(&lines, i) + from);
                    let copies = md.matches(quote.as_str()).count();
                    let long = quote.chars().count() >= LONG;
                    match (find(&md, &want), truth) {
                        (Found::At(r), Some(t)) if r.start == t => right[usize::from(long)] += 1,
                        // The line is gone, and the same words are in just one other: that is the rule of the spec.
                        (Found::At(_), None) if copies == 1 && long => last_alike += 1,
                        // Another line has come to where it was, beside one of its neighbours, and has the words: the place is right.
                        (Found::At(r), None) if beside(&lines, md[..r.start].matches("\n\n").count(), *id) => same_place += 1,
                        (Found::At(r), t) => {
                            wrong += 1;
                            println!("{copies} copies, gone {}, {quote:?} under {heading:?} | {before:?} | {after:?} -> {:?}", t.is_none(), last(&md[..r.end], 60));
                        }
                        (_, Some(_)) => hangs[usize::from(long)] += 1,
                        (_, None) => gone += 1,
                    }
                }
            }
        }
        println!("right (short, long) {right:?}, wrong {wrong}, hangs {hangs:?}, line gone and none told {gone}, on the last one alike {last_alike}, on what took its place {same_place}");
        assert_eq!(wrong, 0);
        assert!(hangs[1] * 50 <= right[1] + hangs[1]);
    }

    #[test]
    fn what_is_here_finds_it_again() {
        let md = "# A\n\nzero {==one==}{>>n<<} two\n\n## B\n\nthree one four\n\n```\nonly here\n```\n";
        let m = &marks::find(md)[0];
        let at = m.at.start + 3..m.at.start + 6;
        let h = here(md, &at);
        assert_eq!((h.heading.as_str(), h.before.as_str(), h.line), ("A", "# A\n\nzero ", 3));
        assert!(h.after.starts_with(" two\n"), "{h:?}");
        let want = |h: &Here| find(md, &Want { quote: "one", heading: &h.heading, before: &h.before, after: &h.after, line_hash: Some(&h.line_hash) });
        assert_eq!(want(&h), Found::At(at));
        let other = md.rfind("one").unwrap();
        assert_eq!(want(&here(md, &(other..other + 3))), Found::At(other..other + 3));
        assert!(only_in_code(md, "only here") && !only_in_code(md, "one") && !only_in_code(md, "nowhere"));
        // At the end, and in nothing.
        assert_eq!(here("ab", &(2..2)).before, "ab");
        assert_eq!(here("", &(0..0)).line, 1);
    }
}
