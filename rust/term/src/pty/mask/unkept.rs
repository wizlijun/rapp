//! The command lines that a timeline does not keep as they may hold a secret ([`clean_cmd`](super::super::saved::clean_cmd)), to
//! take them off the screens that it does keep. They are in memory only.
//!
//! A screen shows a command behind a prompt, broken over rows, with a prompt of its own before each further line, or again in
//! what `history` prints. bash reports the lines of one command as a single line with `;` between them. So blanks, borders,
//! `;` and `\` do not count when the two are compared, and a command may go on in the next row behind anything.

use super::flow::edge;
use crate::paths::cell_width;
use std::cell::Cell;
use std::collections::VecDeque;

/// How many are remembered, and how many bytes of them; the oldest go first.
const MAX_LINES: usize = 100;
const MAX_BYTES: usize = 64 << 10;
/// Of a longer one only the beginning and the end are remembered, half of this each.
pub const MAX_LINE: usize = 8 << 10;
/// Stands for what was left out between them.
const GAP: char = '\0';
/// A command of fewer characters that count is in many other words: it must stand alone at the end of its row.
const LONG: usize = 8;
/// One with even fewer holds no secret.
const SHORTEST: usize = 3;
/// How many short ones are remembered whose beginning is not known: they are at the end of many rows.
const MAX_RESTS: usize = 4;
/// How many characters one [`Unkept::find`] compares, about 1 ns each. Of one character over and over, a command can be at every
/// place of every row, and go on from each of its own.
const MAX_WORK: usize = 40_000_000;
/// What a place where a command may begin or go on costs besides.
const PLACE: usize = 10;
/// A row of at most so many characters may be an empty line of a command behind its prompt; so may one that ends with `>`
/// (zsh's `dquote>`).
const EMPTY: usize = 2;

/// What is remembered of `line`: all of it, unless it is too long.
pub fn short(line: &str) -> String {
    if line.len() <= MAX_LINE {
        return line.into();
    }
    let (mut head, mut tail) = (MAX_LINE / 2, line.len() - MAX_LINE / 2);
    while !line.is_char_boundary(head) {
        head -= 1;
    }
    while !line.is_char_boundary(tail) {
        tail += 1;
    }
    format!("{}{GAP}{}", &line[..head], &line[tail..])
}

#[derive(Default)]
pub struct Unkept {
    lines: VecDeque<Line>,
    bytes: usize,
}

#[derive(PartialEq)]
struct Line {
    /// It is the end of a line whose beginning is not known.
    rest: bool,
    /// The ways it can look, without what does not count; of a long line its beginning.
    looks: Vec<Vec<char>>,
    /// The end of a long line.
    tail: Option<Vec<char>>,
    bytes: usize,
}

impl Line {
    fn new(line: &str, rest: bool) -> Line {
        let (head, tail) = line.split_once(GAP).map_or((line, None), |(head, tail)| (head, Some(tail)));
        let mut looks = vec![counted(head, false)];
        // zsh's `history` prints a line break as `\n`.
        if head.contains(['\n', '\t']) {
            looks.push(counted(head, true));
        }
        Line { rest, looks, tail: tail.map(|t| counted(t, false)), bytes: line.len() }
    }

    fn is_short(&self) -> bool {
        self.looks[0].len() < LONG
    }
}

/// The characters of `s` that count, control characters as a terminal shows them. `escaped`: line breaks and tabs as well.
fn counted(s: &str, escaped: bool) -> Vec<char> {
    let mut out = Vec::new();
    for c in s.chars() {
        match c {
            '\n' if escaped => out.push('n'),
            '\t' if escaped => out.push('t'),
            c if counts(c) && !c.is_control() => out.push(c),
            c if c.is_ascii_control() && !c.is_whitespace() => out.extend(['^', char::from(c as u8 ^ 0x40)]),
            _ => {}
        }
    }
    out
}

fn counts(c: char) -> bool {
    !edge(c) && c != ';' && c != '\\' && cell_width(c) > 0
}

impl Unkept {
    /// Remembers `line`, as [`short`] gives it. `rest`: it stands behind something that is not known.
    pub fn add(&mut self, line: &str, rest: bool) {
        let line = Line::new(line, rest);
        if line.looks[0].len() < SHORTEST && line.tail.is_none() {
            return;
        }
        self.drop_if(|l| *l == line);
        self.bytes += line.bytes;
        self.lines.push_back(line);
        while self.lines.len() > MAX_LINES || self.bytes > MAX_BYTES {
            let Some(l) = self.lines.pop_front() else { break };
            self.bytes -= l.bytes;
        }
        let rests = |l: &Line| l.rest && l.is_short();
        let mut over = self.lines.iter().filter(|l| rests(l)).count().saturating_sub(MAX_RESTS);
        self.drop_if(|l| {
            let go = over > 0 && rests(l);
            over -= usize::from(go);
            go
        });
    }

    fn drop_if(&mut self, mut go: impl FnMut(&Line) -> bool) {
        self.lines.retain(|l| !go(l));
        self.bytes = self.lines.iter().map(|l| l.bytes).sum();
    }

    /// The rows that show one of them, from the first to the last of each; all rows when that takes more than [`MAX_WORK`] to tell.
    /// `rows`: the text of each, and whether the emulator had the next one go on with it.
    pub fn find(&self, rows: &[(String, bool)]) -> Vec<(usize, usize)> {
        if self.lines.is_empty() {
            return Vec::new();
        }
        let seen: Vec<Row> = rows.iter().map(|(text, _)| Row::new(text)).collect();
        let work = Work(Cell::new(MAX_WORK));
        let mut found = Vec::new();
        for line in &self.lines {
            let all = line.looks.iter().flat_map(|look| spans(look, line.rest, &seen, &work));
            let Some(tail) = &line.tail else {
                found.extend(all.map(|s| (s.first, s.last)));
                continue;
            };
            let (heads, tails): (Vec<Span>, _) = (all.collect(), spans(tail, true, &seen, &work));
            // What is between the two is not known. A beginning that is not there is above the rows.
            for t in &tails {
                let head = heads.iter().rev().find(|h| h.first <= t.first);
                found.push((head.map_or(0, |h| h.first), t.last));
            }
            let end = |h: &Span| if h.whole && tails.is_empty() { rows.len() - 1 } else { h.last };
            found.extend(heads.iter().map(|h| (h.first, end(h))));
        }
        if work.is_over() {
            return vec![(0, rows.len() - 1)];
        }
        // The whole lines they stand in.
        for (first, last) in &mut found {
            while *first > 0 && rows[*first - 1].1 {
                *first -= 1;
            }
            while *last + 1 < rows.len() && rows[*last].1 {
                *last += 1;
            }
        }
        found
    }
}

/// What is left of [`MAX_WORK`].
struct Work(Cell<usize>);

impl Work {
    fn take(&self, n: usize) {
        self.0.set(self.0.get().saturating_sub(n));
    }

    /// Then nothing is compared any more, and what was found does not count.
    fn is_over(&self) -> bool {
        self.0.get() == 0
    }
}

/// A row without what does not count.
struct Row {
    text: Vec<char>,
    /// For each character whether a letter, a digit or `_` is just before it.
    in_word: Vec<bool>,
    /// Where something begins that is at least two blanks behind the rest: it may be the prompt at the right.
    parts: Vec<usize>,
}

impl Row {
    fn new(s: &str) -> Row {
        let mut row = Row { text: Vec::new(), in_word: Vec::new(), parts: Vec::new() };
        let (mut before, mut blanks) = (' ', 0);
        for c in s.chars() {
            if counts(c) {
                if blanks > 1 && !row.text.is_empty() {
                    row.parts.push(row.text.len());
                }
                row.text.push(c);
                row.in_word.push(before.is_alphanumeric() || before == '_');
            }
            blanks = if c.is_whitespace() { blanks + 1 } else { 0 };
            before = c;
        }
        row
    }

    /// Whether what ends at `at` is the end of the row, but for a prompt at the right.
    fn ends(&self, at: usize) -> bool {
        at == self.text.len() || self.parts.binary_search(&at).is_ok()
    }

    /// How `line` goes on from `at`; `alone`: if it ends in this row, nothing else may be behind it.
    fn step(&self, at: usize, line: &[char], alone: bool, work: &Work) -> Step {
        let here = &self.text[at..];
        if here.first() != line.first() || line.is_empty() || work.is_over() {
            return Step::Not;
        }
        let same = here.iter().zip(line).take_while(|(a, b)| a == b).count();
        work.take(PLACE + same);
        if same == line.len() && (!alone || self.ends(at + same)) {
            return Step::Ends;
        }
        let to_end = std::iter::once(self.text.len()).chain(self.parts.last().copied().filter(|&p| p > at));
        to_end.map(|end| end - at).find(|&n| n <= same).map_or(Step::Not, Step::GoesOn)
    }
}

#[derive(PartialEq)]
enum Step {
    Not,
    /// So many of its characters are in the row, up to its end.
    GoesOn(usize),
    Ends,
}

struct Span {
    first: usize,
    last: usize,
    /// How many of its characters are there, and whether that is all.
    len: usize,
    whole: bool,
}

/// Where `line` is in `rows`.
fn spans(line: &[char], rest: bool, rows: &[Row], work: &Work) -> Vec<Span> {
    let alone = line.len() < LONG;
    let mut found = Vec::new();
    if line.len() < SHORTEST || work.is_over() {
        return found;
    }
    for (n, row) in rows.iter().enumerate() {
        let begins = (0..row.text.len()).filter(|&at| !alone || rest || !row.in_word[at]);
        // A long part of it in several rows is not there by chance: the terminal driver may not have taken more.
        let there = |s: &Span| s.whole || s.last > n && s.len >= LONG;
        found.extend(begins.filter_map(|at| follow(line, 0, rows, n, at, alone, work)).filter(there).max_by_key(|s| s.last));
    }
    // Its beginning may be above the first row.
    if let Some(row) = rows.first() {
        for at in 0..row.text.len() {
            let left = row.text.len() - at;
            if left >= LONG || at == 0 && left >= SHORTEST {
                let goes_on = |&from: &usize| line[from] == row.text[at];
                let spans = (1..line.len()).filter(goes_on).filter_map(|from| follow(line, from, rows, 0, at, true, work));
                found.extend({ spans }.find(|s| s.whole));
            }
        }
    }
    found
}

/// Follows `line` from its character `from`, at `at` in the row `first`, as far as it goes.
fn follow(line: &[char], from: usize, rows: &[Row], first: usize, at: usize, alone: bool, work: &Work) -> Option<Span> {
    let whole = |last| Some(Span { first, last, len: line.len() - from, whole: true });
    let (mut last, mut to) = (first, from);
    match rows[first].step(at, &line[from..], alone, work) {
        Step::Not => return None,
        Step::Ends => return whole(first),
        Step::GoesOn(n) => to += n,
    }
    for (n, row) in rows.iter().enumerate().skip(first + 1) {
        // Behind a prompt it is the last thing in its row.
        let step = (0..row.text.len()).map(|at| row.step(at, &line[to..], alone || at > 0, work)).find(|s| *s != Step::Not);
        work.take(row.text.len());
        match step {
            Some(Step::Ends) => return whole(n),
            Some(Step::GoesOn(some)) => (to, last) = (to + some, n),
            _ if row.text.len() <= EMPTY || row.text.last() == Some(&'>') => {}
            _ => break,
        }
    }
    Some(Span { first, last, len: to - from, whole: false })
}

#[cfg(test)]
mod tests {
    use super::super::super::{grid::Emu, hist};
    use super::*;

    /// What is kept of a screen of `cols` × 24 after `bytes` when `lines` were not kept.
    fn seen(lines: &[&str], cols: u16, bytes: &str) -> String {
        let mut e = Emu::new(cols, 24);
        e.feed(bytes.as_bytes());
        let (rows, above) = e.plain();
        hist::shot(rows, above, &unkept(lines)).0
    }

    fn unkept(lines: &[&str]) -> Unkept {
        let mut u = Unkept::default();
        lines.iter().for_each(|l| u.add(&short(l), false));
        u
    }

    const SQL: &str = "mysql -uroot -hdb.example.com -phunter2 shop";

    #[test]
    fn the_whole_line_goes_wherever_the_command_stands() {
        for (shown, want) in [
            (format!("$ {SQL}\r\nERROR 1045\r\n$ claude"), "‹密钥›\nERROR 1045\n$ claude"),
            (format!("me@host ~/x (main) ❯ {SQL}       12:00:01\r\nERROR"), "‹密钥›\nERROR"),
            (format!("  499  ls\r\n  500  {SQL}\r\n  501  ls"), "  499  ls\n‹密钥›\n  501  ls"),
            (format!("+ {SQL}\r\n\r\n│ {SQL} │ x"), "‹密钥›\n\n‹密钥›"),
            ("$ mysql -uroot shop\r\n$ mysql\r\nmysql: no shop".into(), "$ mysql -uroot shop\n$ mysql\nmysql: no shop"),
        ] {
            assert_eq!(seen(&[SQL], 100, &shown), want);
        }
    }

    /// By the emulator, and by a shell that puts each row where it wants it, so that the emulator knows of no wrapped row.
    #[test]
    fn a_command_over_several_rows_leaves_no_piece() {
        for cols in 4..70 {
            for prompt in ["", "$ ", "me ❯ "] {
                let line: Vec<char> = format!("{prompt}{SQL}").chars().collect();
                let rows: Vec<String> = line.chunks(cols).map(|r| r.iter().collect()).collect();
                for rows in [rows.concat(), rows.join("\r\n")] {
                    let got = seen(&[SQL], cols as u16, &format!("one\r\n{rows}\r\ntwo"));
                    assert!(got.starts_with("one\n") && got.ends_with("‹密钥›\ntwo"), "{cols} {prompt:?}: {got}");
                    // A prompt that fills rows of its own may stay.
                    assert!(!got.contains("sql") && !got.contains("hun") && !got.contains("er2") && !got.contains("shop"), "{cols} {prompt:?}: {got}");
                }
            }
        }
    }

    #[test]
    fn a_command_of_several_lines() {
        let typed = "for i in 1 2\ndo\n\n\tmysql -phunter2 $i\ndone";
        for (line, shown) in [
            // zsh, fish and bash with their prompts for a further line.
            (typed, "% for i in 1 2        12:00\r\nfor> do\r\nfor> \r\nfor>     mysql -phunter2 $i\r\nfor> done"),
            (typed, "> for i in 1 2\r\n  do\r\n\r\n      mysql -phunter2 $i\r\n  done"),
            // bash reports one line.
            ("for i in 1 2; do mysql -phunter2 $i; done", "$ for i in 1 2\r\n> do\r\n> \r\n> \tmysql -phunter2 $i\r\n> done"),
            ("mysql -uroot -phunter2", "$ mysql -uroot \\\r\n> -phunter2"),
            ("mysql -uroot \\\n-phunter2", "% mysql -uroot \\\r\n> -phunter2"),
            // zsh's `history`.
            (typed, "   12  for i in 1 2\\ndo\\n\\n\\tmysql -phunter2 $i\\ndone"),
            ("mysql -uroot \\\n-phunter2", "   12  mysql -uroot \\\\\\n-phunter2"),
        ] {
            assert_eq!(seen(&[line], 80, &format!("all done\r\n{shown}\r\nit is done")), "all done\n‹密钥›\nit is done", "{shown}");
        }
    }

    #[test]
    fn a_command_of_a_few_characters_must_stand_alone() {
        let screen = "$ K=1\r\nK=1 is set, K=12 and MK=1\r\n   12  K=1\r\n$ K=1      12:00\r\nK=123\r\nXK=1";
        assert_eq!(seen(&["K=1"], 80, screen), "‹密钥›\nK=1 is set, K=12 and MK=1\n‹密钥›\n‹密钥›\nK=123\nXK=1");
        // Too short for a secret.
        assert_eq!(seen(&["a\n", "ls", "", " \n;"], 80, "$ ls\r\na\r\n;"), "$ ls\na\n;");
    }

    /// What it stands behind was typed, or is in another text.
    #[test]
    fn the_rest_of_a_line() {
        let mut u = Unkept::default();
        u.add("hunter", true);
        let rows = |s: &str| s.split('\n').map(|r| (r.to_string(), false)).collect::<Vec<_>>();
        assert_eq!(u.find(&rows("$ mysql -phunter\nthe hunter is\nhunter")), [(0, 0), (2, 2)]);
        // Only the last few, and the others are not pushed out by them.
        u.add(SQL, false);
        ["one1", "two2", "three3", "four4"].iter().for_each(|r| u.add(r, true));
        assert_eq!(u.find(&rows(&format!("-phunter\nxone1\n{SQL}"))), [(2, 2), (1, 1)]);
    }

    /// Of a line that scrolled off there is no beginning.
    #[test]
    fn a_command_half_scrolled_off_leaves_no_piece() {
        let long = format!("mysql -phunter2 {}", (0..400).map(|i| format!("word{i}")).collect::<Vec<_>>().join(" "));
        for behind in [0, 1, 5, 20] {
            let got = seen(&[&long], 30, &format!("$ {long}\r\n{}end", "x\r\n".repeat(behind)));
            assert_eq!(got, format!("‹密钥›\n{}end", "x\n".repeat(behind)), "{behind}");
        }
    }

    #[test]
    fn of_one_that_is_too_long_the_middle_goes_as_well() {
        let words = |n: usize| (0..n).map(|i| format!("w{i}")).collect::<Vec<_>>();
        for sep in [" ", "\n"] {
            let long = format!("mysql -phunter2{sep}{}", words(3000).join(sep));
            assert!(long.len() > MAX_LINE && short(&long).len() <= MAX_LINE + 1);
            for cols in [40, 300, 1000] {
                let got = seen(&[&long], cols, &format!("$ {}\r\nend", long.replace('\n', "\r\n")));
                assert_eq!(got, "‹密钥›\nend", "{cols} {sep:?}");
            }
        }
        // The terminal driver did not take all of it.
        let long = format!("mysql -phunter2 {}", words(900).join(" "));
        assert_eq!(seen(&[&long], 80, &format!("ready\r\n{}\r\nover", &long[..1024])), "ready\n‹密钥›\nover");
        // In the middle of a character.
        assert!(short(&"修".repeat(MAX_LINE)).chars().all(|c| c == '修' || c == GAP));
    }

    #[test]
    fn the_last_ones_are_remembered() {
        let mut u = Unkept::default();
        (0..MAX_LINES + 5).for_each(|i| u.add(&format!("K={i:08}"), false));
        u.add("K=00000005", false);
        assert_eq!((u.lines.len(), u.bytes), (MAX_LINES, MAX_LINES * 10));
        assert!(u.find(&[("$ K=00000004".into(), false)]).is_empty() && !u.find(&[("$ K=00000005".into(), false)]).is_empty());
        (0..50).for_each(|i| u.add(&short(&format!("{i} {}", "x".repeat(2 * MAX_LINE))), false));
        assert!(u.bytes <= MAX_BYTES && u.lines.len() == 7, "{} {}", u.bytes, u.lines.len());
    }

    /// The time this thread has been running: what the work cost, however busy the machine is with other things.
    #[cfg(unix)]
    fn cpu_time() -> std::time::Duration {
        let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) }, 0);
        std::time::Duration::new(ts.tv_sec as u64, ts.tv_nsec as u32)
    }

    /// With one character over and over there are too many ways to tell where the command is: nothing of the screen is kept.
    #[test]
    fn a_search_that_takes_too_long_masks_all() {
        let rows = |row: String, n: usize| (0..n).map(|_| (row.clone(), false)).collect::<Vec<_>>();
        for (cols, n) in [(200, 600), (1000, 200), (20, 600)] {
            for (line, row) in [("x".repeat(MAX_LINE), "x".repeat(cols)), ("xy".repeat(MAX_LINE / 2), "xy".repeat(cols / 2))] {
                let mut u = Unkept::default();
                // It ends nowhere on the screen.
                (0..7).for_each(|i| u.add(&format!("{}{i}", &line[i + 1..]), false));
                #[cfg(unix)]
                let t = cpu_time();
                let found = u.find(&rows(row, n));
                assert_eq!(found, [(0, n - 1)]);
                // Timed where the thread's own time can be read.
                #[cfg(unix)]
                {
                    let took = cpu_time() - t;
                    println!("{cols} × {n}: {took:?}");
                    assert!(took.as_secs() < 5, "{took:?}");
                }
            }
        }
        // Not so with a screen full of other things, and as many commands as are remembered.
        let mut u = Unkept::default();
        (1..MAX_LINES).for_each(|i| u.add(&format!("curl -H 'X-Key: {i}' https://example.com/a/b/c{}", "/d".repeat(200)), false));
        u.add(SQL, false);
        let mut screen = rows("curl: (6) could not resolve host example.com; see https://curl.se/c".repeat(3), 300);
        screen[200].0 = format!("$ {SQL}");
        let t = std::time::Instant::now();
        assert_eq!(u.find(&screen), [(200, 200)]);
        println!("a full screen: {:?}", t.elapsed());
    }

    /// The screens of a program that stops each second must not keep the thread busy.
    #[test]
    fn many_commands_and_a_full_screen_take_no_time() {
        let mut u = Unkept::default();
        (0..MAX_LINES).for_each(|i| u.add(&format!("K={i} {}", "ab ".repeat(200)), false));
        let rows: Vec<(String, bool)> = (0..250).map(|_| ("ab ".repeat(66), true)).collect();
        #[cfg(unix)]
        let t = cpu_time();
        u.find(&rows);
        #[cfg(unix)]
        {
            let took = cpu_time() - t;
            assert!(took.as_secs() < 5, "{took:?}");
        }
    }
}
