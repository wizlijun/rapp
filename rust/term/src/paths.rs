//! What is written like a path on the current screen. The worker only guesses; the service keeps the ones that are
//! real files, so a wrong candidate costs one stat and a missed one costs the feature.

/// At most this many candidates.
const MAX: usize = 400;
/// A longer string is no path.
const MAX_LEN: usize = 1024;
/// At most this many rows are joined to a row: a boxed full-screen program fills every row, and a path rarely wraps more.
const MAX_ROWS: usize = 6;

/// The strings on `text` (the rows of a screen `cols` wide, joined by newlines) that look like paths, the lowest on the
/// screen first, each once. The text has no wrap marks, so a row that fills the screen is also tried with the next row
/// joined to it; the plain candidates stay too. `windows` adds drive paths and takes `\` as a separator.
pub fn written(text: &str, cols: u16, windows: bool) -> Vec<String> {
    written_if(text, cols, windows, |_| true)
}

/// [`written`], only the candidates whose last name is `name` (SF-261213-35: a tap on one in the history is checked
/// against the history, where many other paths would crowd it out of the `MAX`).
pub fn written_named(text: &str, cols: u16, windows: bool, name: &str) -> Vec<String> {
    written_if(text, cols, windows, |c| last_name(c, windows) == name)
}

/// The last name of the candidate `c`, a folder's without the separator at its end.
fn last_name(c: &str, windows: bool) -> &str {
    let sep = |ch: char| ch == '/' || (windows && ch == '\\');
    let c = c.trim_end_matches(sep);
    c.rsplit(sep).next().unwrap_or(c)
}

fn written_if(text: &str, cols: u16, windows: bool, keep: impl Fn(&str) -> bool) -> Vec<String> {
    let rows: Vec<&str> = text.split('\n').collect();
    let mut out: Vec<String> = Vec::new();
    // The guesses across a break come after every plain candidate, so a list of paths does not crowd those out.
    let mut later: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |s: String, out: &mut Vec<String>| {
        if out.len() < MAX && keep(&s) && seen.insert(s.clone()) {
            out.push(s);
        }
    };
    for i in (0..rows.len()).rev() {
        // The row alone, and with the rows that follow it as long as the row before them is full; longest first.
        let mut lines = vec![rows[i].to_string()];
        let (mut j, mut more) = (i, 0);
        while cols > 0 && j + 1 < rows.len() && is_full(rows[j], rows[j + 1], cols) && more <= MAX_LEN && j - i < MAX_ROWS {
            let mut joined = lines[lines.len() - 1].clone();
            joined.push_str(rows[j + 1]);
            more += rows[j + 1].chars().count();
            lines.push(joined);
            j += 1;
        }
        for line in lines.into_iter().rev() {
            for c in in_line(&line, windows) {
                add(c, &mut out);
            }
        }
        later.extend(broken(&rows[i..], windows));
        if out.len() >= MAX {
            break;
        }
    }
    for c in later {
        add(c, &mut out);
    }
    out
}

/// What a program that wraps its own text (Claude Code, Codex) left of a word too long for a row: it breaks the word
/// anywhere and indents the rest, so the row does not fill the screen and the rest does not start at the left. The last
/// word of `rows[0]` is tried with the first word of each next row, as long as that word was the whole row (a word
/// over three rows); blanks and a box's or a tree's lines around them are no part of it. A wrong guess costs a stat.
fn broken(rows: &[&str], windows: bool) -> Vec<String> {
    let mut out = Vec::new();
    let Some(mut joined) = rows.first().and_then(|r| tail(r)).map(str::to_string) else {
        return out;
    };
    for row in rows.iter().skip(1).take(MAX_ROWS) {
        let Some((word, whole)) = head(row) else { break };
        joined.push_str(word);
        if joined.len() > MAX_LEN {
            break;
        }
        for c in in_line(&joined, windows) {
            if !out.contains(&c) {
                out.push(c);
            }
        }
        if !whole {
            break;
        }
    }
    out
}

/// Blanks, and the lines a program draws around its text.
fn is_edge(c: char) -> bool {
    c.is_whitespace() || matches!(c, '│' | '┃' | '▎' | '▌' | '⎿' | '╎' | '┆')
}

/// The last word of `row`, the edge after it left out.
fn tail(row: &str) -> Option<&str> {
    let row = row.trim_end_matches(is_edge);
    let start = row.char_indices().rev().find(|&(_, c)| is_edge(c)).map_or(0, |(i, c)| i + c.len_utf8());
    let word = &row[start..];
    (!word.is_empty()).then_some(word)
}

/// The first word of `row`, the edge before it left out, and whether it is all the row holds.
fn head(row: &str) -> Option<(&str, bool)> {
    let row = row.trim_start_matches(is_edge);
    let end = row.find(is_edge).unwrap_or(row.len());
    (end > 0).then(|| (&row[..end], row[end..].chars().all(is_edge)))
}

/// Does `row` fill the screen, so that `next` goes on where it ends: it takes all `cols` columns, or all but the last
/// when `next` begins with a wide character, which did not fit there and wrapped (the blank is not in the text).
fn is_full(row: &str, next: &str, cols: u16) -> bool {
    let w = width(row);
    w == cols as usize || (w + 1 == cols as usize && next.chars().next().is_some_and(|c| cell_width(c) == 2))
}

/// The candidates of one line, left to right.
fn in_line(line: &str, windows: bool) -> Vec<String> {
    let mut out = Vec::new();
    // Quoted: the whole inside, blanks and all.
    for q in ['`', '"', '\''] {
        // A quote opens only at the start of a token (so not the one in "it's"); the next one closes it.
        let (mut open, mut prev) = (None, None::<char>);
        for (i, c) in line.char_indices() {
            if c == q {
                match open.take() {
                    Some(from) => take(&line[from..i], windows, &mut out),
                    None if prev.is_none_or(|p| p.is_whitespace() || DELIMS.contains(p)) => open = Some(i + 1),
                    None => {}
                }
            }
            prev = Some(c);
        }
    }
    for tok in line.split(|c: char| c.is_whitespace() || DELIMS.contains(c)) {
        take(tok, windows, &mut out);
    }
    out
}

const DELIMS: &str = "\"'`<>|()[]{}（）「」『』《》【】，。；：、！？";

/// Clean `tok` and push it, and what is left of it without the Chinese around a path.
fn take(tok: &str, windows: bool, out: &mut Vec<String>) {
    let mut forms = vec![tok.to_string()];
    if !tok.is_ascii() {
        let lead = tok.trim_start_matches(|c: char| !c.is_ascii());
        let cut = cut_after_ext(tok);
        forms.push(lead.to_string());
        forms.push(cut.to_string());
        forms.push(cut_after_ext(lead).to_string());
    }
    for f in forms {
        let f = clean(&f);
        if keep(&f, windows) && !out.contains(&f) {
            out.push(f);
        }
    }
}

/// `s` up to the end of its last `.ext` (1 to 10 ASCII letters or digits); all of it when it has none.
fn cut_after_ext(s: &str) -> &str {
    for (i, _) in s.rmatch_indices('.') {
        let n = s[i + 1..].chars().take_while(|c| c.is_ascii_alphanumeric()).count();
        if (1..=10).contains(&n) {
            return &s[..i + 1 + n];
        }
    }
    s
}

/// Without the punctuation and the line number after a path.
fn clean(s: &str) -> String {
    let mut s = s;
    loop {
        let before = s.len();
        s = s.trim_end_matches(['.', ',', ';', ':', '!', '?']);
        if let Some(i) = s.rfind("#L") {
            let r = &s[i + 2..];
            let (a, b) = r.split_once("-L").unwrap_or((r, "1"));
            if [a, b].iter().all(|x| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit())) {
                s = &s[..i];
            }
        }
        // ":12" and ":12:5", but not the drive's "C:".
        for _ in 0..2 {
            if let Some(i) = s.rfind(':') {
                let r = &s[i + 1..];
                if !r.is_empty() && r.bytes().all(|c| c.is_ascii_digit()) {
                    s = &s[..i];
                }
            }
        }
        if s.len() == before {
            return s.to_string();
        }
    }
}

/// Does `s` look like a path.
fn keep(s: &str, windows: bool) -> bool {
    if s.is_empty() || s.len() > MAX_LEN || s.contains("://") || s.starts_with("//") {
        return false;
    }
    let sep = |c: char| c == '/' || (windows && c == '\\');
    // Only a prefix (or only separators) names nothing.
    if matches!(s.trim_end_matches(sep), "" | "~" | "." | "..") {
        return false;
    }
    if windows {
        let b = s.as_bytes();
        if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') {
            // A bare drive root is no folder worth listing.
            return b.len() > 3;
        }
    }
    // A prefix or a separator anywhere: files and folders alike, the service decides what is real.
    s.contains(sep)
}

/// The columns `s` takes on a screen.
fn width(s: &str) -> usize {
    s.chars().map(cell_width).sum()
}

pub(crate) fn cell_width(c: char) -> usize {
    match c as u32 {
        0x0300..=0x036F | 0x200B..=0x200F | 0xFE00..=0xFE0F => 0,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1F64F
        | 0x1F900..=0x1F9FF
        | 0x20000..=0x3FFFD => 2,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(t: &str) -> Vec<String> {
        written(t, 80, false)
    }

    /// SF-261213-35: only the ones of one name, and a crowd of others does not push it past `MAX`.
    #[test]
    fn written_named_keeps_one_name() {
        let mut text = String::from("old docs/a.md and out/a.md/ and ./b.md\n");
        for i in 0..MAX + 50 {
            text.push_str(&format!("x/{i}.md\n"));
        }
        assert!(!written(&text, 80, false).contains(&"docs/a.md".to_string()), "the plain one is crowded out");
        assert_eq!(written_named(&text, 80, false, "a.md"), ["docs/a.md", "out/a.md/"]);
        assert_eq!(written_named("see C:\\w\\a.md", 80, true, "a.md"), ["C:\\w\\a.md"]);
        assert!(written_named("see ./b.md", 80, false, "a.md").is_empty());
    }
    #[test]
    fn the_four_ways_to_write_a_path() {
        for p in ["/tmp/a.md", "~/x", "./run", "../b/c", "docs/a.md"] {
            assert_eq!(w(&format!("see {p} now")), [p]);
        }
        for no in ["a.md", "https://x.com/a.md", "//a/b.md"] {
            assert!(w(no).is_empty(), "{no}");
        }
    }
    #[test]
    fn folders_are_written_four_ways() {
        for p in ["docs/", "out/images", "/tmp/x", "~/proj", "out/images/"] {
            assert_eq!(w(&format!("see {p} now")), [p]);
        }
        for t in ["docs/.", "(docs/)"] {
            assert_eq!(w(t), ["docs/"], "{t}");
        }
        for no in ["reports", "a.md", "/", "~/", "./", "../", "//a/b", "https://x.com/a/"] {
            assert!(w(no).is_empty(), "{no}");
        }
        assert_eq!(written(r"C:\a\b\", 80, true), [r"C:\a\b\"]);
        assert_eq!(written(r"out\img", 80, true), [r"out\img"]);
    }
    #[test]
    fn line_numbers_and_punctuation_go() {
        for t in ["src/a.rs:12", "src/a.rs:12:5", "src/a.rs#L3-L9", "(src/a.rs)", "src/a.rs.", "`src/a.rs`,", "Update(src/a.rs)"] {
            assert_eq!(w(t), ["src/a.rs"], "{t}");
        }
    }
    #[test]
    fn a_quoted_path_may_have_blanks() {
        assert!(w("open 'my docs/a b.md' now").contains(&"my docs/a b.md".to_string()));
    }
    #[test]
    fn chinese_next_to_a_path() {
        assert!(w("写到docs/a.md了").contains(&"docs/a.md".to_string()));
        assert!(w("看 文档/说明.md").contains(&"文档/说明.md".to_string()));
        // SF-261213-30: the full-width brackets are no part of it.
        let p = "stat/2026-12-13-writing-structure-report.md";
        assert_eq!(w(&format!("（{p}）")), [p]);
        assert_eq!(w(&format!("报告写好了（{p}）。")), [p]);
        assert_eq!(w("（stat/）"), ["stat/"]);
    }
    #[test]
    fn a_path_over_two_rows() {
        assert!(written("/tmp/abcd\nefg.md x", 9, false).contains(&"/tmp/abcdefg.md".to_string()));
        // A row short of the edge is tried both ways: a program may have broken the word there.
        let got = written("/tmp/abcd\nefg.md x", 20, false);
        assert!(got.contains(&"/tmp/abcd".to_string()) && got.contains(&"/tmp/abcdefg.md".to_string()), "{got:?}");
    }
    #[test]
    fn a_path_over_three_rows() {
        let got = written("/tmp/ab\ncdefghi\njk.md x", 7, false);
        assert!(got.contains(&"/tmp/abcdefghijk.md".to_string()), "{got:?}");
        // Full rows with a whole path each give both.
        let got = written("/a/bcde\n/f/ghij", 7, false);
        assert!(got.contains(&"/a/bcde".to_string()) && got.contains(&"/f/ghij".to_string()), "{got:?}");
        // A screen of full rows stays cheap.
        let screen = vec!["abcdefghij"; 200].join("\n");
        assert!(written(&screen, 10, false).is_empty());
    }
    #[test]
    fn a_path_broken_by_the_program_and_indented() {
        // Claude Code: the row ends short of the screen's edge, the rest is indented.
        let got = written("  - 图在 /Users/me/proj/out/im\n    ages/a.png，看看", 80, false);
        assert!(got.contains(&"/Users/me/proj/out/images/a.png".to_string()), "{got:?}");
        // Over three rows, the middle one the word alone, a tree's line before it.
        let got = written("  ⎿  /a/bbbbbbbb\n     cccccccccc\n     dd.md done", 80, false);
        assert!(got.contains(&"/a/bbbbbbbbccccccccccdd.md".to_string()), "{got:?}");
        // In a box: its sides are no part of the path; the join over two rows counts though the word goes on.
        let got = written("│ docs/lo │\n│ ng.md   │\nx y", 80, false);
        assert!(got.contains(&"docs/long.md".to_string()), "{got:?}");
        // The plain words stay too: the service keeps whichever is a real file.
        let got = written("see src/a.rs\nand more", 80, false);
        assert!(got.contains(&"src/a.rs".to_string()), "{got:?}");
        // Only the word right after the break: a later word of the next row is not joined.
        assert!(!written("a/b\nc d/e", 80, false).iter().any(|c| c.ends_with("d/e") && c != "d/e"));
    }
    #[test]
    fn a_wide_character_that_did_not_fit() {
        assert!(written("/tmp/abc\n文.md", 9, false).contains(&"/tmp/abc文.md".to_string()));
        // Not full, so only a guess, after the plain ones.
        assert_eq!(written("/tmp/abc\nx.md", 9, false)[0], "/tmp/abc");
    }
    #[test]
    fn a_quote_opens_only_at_a_token() {
        assert!(w("it's 'a b/c.md'").contains(&"a b/c.md".to_string()));
    }
    #[test]
    fn a_wide_row_is_full_by_its_width() {
        // Four wide characters fill 8 columns.
        assert!(written("文档说明/a\nb.md", 10, false).contains(&"文档说明/ab.md".to_string()));
    }
    #[test]
    fn lowest_first_once_and_at_most_400() {
        assert_eq!(w("/a/1\n/a/2\n/a/1")[..2], ["/a/1", "/a/2"]);
        let many: String = (0..500).map(|i| format!("/a/{i}\n")).collect();
        let got = w(&many);
        assert_eq!(got.len(), 400);
        // A list of paths: the guesses across rows never push out a plain one.
        assert!(got.iter().all(|c| c.matches('/').count() == 2), "{:?}", &got[..5]);
    }
    #[test]
    fn windows_paths() {
        assert_eq!(written(r"in C:\a\b.md:3", 80, true), [r"C:\a\b.md"]);
        assert_eq!(written(r"src\a.rs", 80, true), [r"src\a.rs"]);
    }
}
