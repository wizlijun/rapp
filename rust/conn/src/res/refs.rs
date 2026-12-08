//! What a `.md` or `.html` refers to: the files there are (`refs`, on the device that has it), and those it names by its text
//! alone (`named`, on one that got a copy). Known are `](path)`, `src="path"` and `href="path"`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Most files `refs` and `named` give.
const MAX_REFS: usize = 200;
/// A file longer than this is not looked through.
const MAX_SCAN: u64 = 16 << 20;
/// Longest reference looked at, in characters.
const MAX_REF: usize = 4096;

/// Whether a file of that name can refer to others.
pub(super) fn known(file: &Path) -> bool {
    file.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("html"))
}

/// What is written in `file`, unless that is too long. Blocks.
pub(super) fn text(file: &Path) -> Option<String> {
    // Only a regular file is opened: a pipe would never end.
    std::fs::metadata(file).ok().filter(|m| m.is_file() && m.len() <= MAX_SCAN)?;
    std::fs::read(file).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The regular files a `.md` or `.html` refers to that are, links followed, in its directory or below: canonical,
/// in the order they are named, at most `MAX_REFS`.
pub fn refs(file: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let Some(file) = std::fs::canonicalize(file).ok().filter(|_| known(file)) else { return out };
    let (Some(dir), Some(text)) = (file.parent(), text(&file)) else { return out };
    for path in written(&text) {
        let Ok(path) = std::fs::canonicalize(dir.join(path)) else { continue };
        if path.starts_with(dir) && path != file && path.is_file() && !out.contains(&path) {
            out.push(path);
            if out.len() == MAX_REFS {
                break;
            }
        }
    }
    out
}

/// The files a document with `text` in the directory `dir` of another device names there, by the text alone: in that
/// directory or below, without `.` and `..`, in the order they are named, each once, at most `MAX_REFS`. `dir` is as that
/// device writes it, or as in an address (`/C:/a`), and so are they.
pub fn named(text: &str, dir: &str) -> Vec<String> {
    let bare = dir.strip_prefix(r"\\?\").or(dir.strip_prefix('/')).unwrap_or(dir);
    let windows = matches!(bare.as_bytes(), [d, b':', rest @ ..] if d.is_ascii_alphabetic() && matches!(rest, [] | [b'\\' | b'/', ..]));
    // Elsewhere a `\` is a letter of a name.
    let parts = |s: &str| s.split(|c| c == '/' || (windows && c == '\\')).map(String::from).collect::<Vec<_>>();
    let sep = if windows && dir.contains('\\') { "\\" } else { "/" };
    let dir = dir.trim_end_matches(sep);
    let top = parts(dir);
    let mut out: Vec<String> = Vec::new();
    for path in written(text) {
        let mut at = top.clone();
        for p in parts(&path) {
            match p.as_str() {
                "" | "." => {}
                ".." => drop(at.pop()),
                _ => at.push(p),
            }
        }
        let Some(below) = at.strip_prefix(&top[..]).filter(|b| !b.is_empty()) else { continue };
        let path = format!("{dir}{sep}{}", below.join(sep));
        if !out.contains(&path) {
            out.push(path);
            if out.len() == MAX_REFS {
                break;
            }
        }
    }
    out
}

/// The relative paths written in `text` as references, in their order, each way to write one once.
fn written(text: &str) -> impl Iterator<Item = String> + '_ {
    let mut seen = HashSet::new();
    text.match_indices(['(', '"']).filter_map(move |(i, open)| {
        let (head, rest) = text.split_at(i + open.len());
        let raw = if head.ends_with("](") {
            markdown_target(rest)
        } else if head.ends_with("src=\"") || head.ends_with("href=\"") {
            until(rest, |c| c == '"')
        } else {
            None
        };
        raw.filter(|r| seen.insert(*r)).and_then(relative)
    })
}

/// `s` up to the first character `end` takes; None when there is none within `MAX_REF`.
fn until(s: &str, mut end: impl FnMut(char) -> bool) -> Option<&str> {
    s.char_indices().take(MAX_REF).find(|&(_, c)| end(c)).map(|(i, _)| &s[..i])
}

/// The target right after `](`: `<in angle brackets>`, else up to a blank (a title follows) or the closing `)`.
fn markdown_target(s: &str) -> Option<&str> {
    let s = s.trim_start_matches(' ');
    if let Some(s) = s.strip_prefix('<') {
        return until(s, |c| c == '>');
    }
    let mut depth = 0;
    until(s, |c| {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => return true,
            ')' => depth -= 1,
            _ => {}
        }
        c.is_whitespace()
    })
}

/// The relative path a reference names, without `#…` and `?…`; None for one with a scheme, an absolute one, or none.
fn relative(raw: &str) -> Option<String> {
    let path = raw.split(['#', '?']).next()?;
    let scheme = path.split_once(':').is_some_and(|(s, _)| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)));
    // A stray `%` is part of the name.
    let path = rapp_net::res_addr::decode(path).unwrap_or_else(|| path.to_string());
    (!scheme && !path.is_empty() && !path.starts_with(['/', '\\'])).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// `<tmp>/d` with `img/1.png` in it and `up.png` beside it; `d` is canonical.
    fn dirs() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap().join("d");
        fs::create_dir_all(d.join("img")).unwrap();
        fs::write(d.join("img/1.png"), "1").unwrap();
        fs::write(d.join("../up.png"), "u").unwrap();
        (t, d)
    }

    fn refs_in(d: &Path, name: &str, text: &str) -> Vec<PathBuf> {
        fs::write(d.join(name), text).unwrap();
        refs(&d.join(name))
    }

    #[test]
    fn named_goes_by_the_text_alone() {
        let text = "![a](img/a.png) [b](../x.md) <img src=\"/etc/passwd\"> ![c](./img/../c.png) ![u](https://h/x.png)";
        assert_eq!(named(text, "/t/docs"), ["/t/docs/img/a.png", "/t/docs/c.png"]);
        assert_eq!(named(text, r"C:\t\docs"), [r"C:\t\docs\img\a.png", r"C:\t\docs\c.png"]);
        assert_eq!(named(text, r"\\?\C:\t\docs"), [r"\\?\C:\t\docs\img\a.png", r"\\?\C:\t\docs\c.png"]);
        assert_eq!(named(text, "/C:/t/docs"), ["/C:/t/docs/img/a.png", "/C:/t/docs/c.png"]);
        // In the root.
        for (root, want) in [("", "/a.png"), ("/", "/a.png"), (r"C:\", r"C:\a.png"), ("/C:", "/C:/a.png")] {
            assert_eq!(named("![](a.png)", root), [want], "{root}");
        }
    }

    #[test]
    fn named_table() {
        for (written, want) in [
            ("a%20b.png", Some("/t/docs/a b.png")),
            ("%E5%9B%BE.png?v=1", Some("/t/docs/图.png")),
            ("100%.png", Some("/t/docs/100%.png")),
            ("a//b.png", Some("/t/docs/a/b.png")),
            (r"img\a.png", Some(r"/t/docs/img\a.png")),
            // Out and back in, and out by what was encoded or looks like the directory.
            ("../docs/a.png", Some("/t/docs/a.png")),
            ("%2E%2E/a.png", None),
            ("../docs2/a.png", None),
            ("../../../../a.png", None),
            ("img/..", None),
            (".", None),
            ("#top", None),
        ] {
            assert_eq!(named(&format!("[]({written})"), "/t/docs"), want.into_iter().collect::<Vec<_>>(), "{written}");
        }
        for (written, want) in [(r"img\a.png", "/C:/t/img/a.png"), (r"img\..\a.png", "/C:/t/a.png")] {
            assert_eq!(named(&format!("[]({written})"), "/C:/t"), [want], "{written}");
        }
        assert!(named(r"[](..\a.png) [](C:\t\a.png)", "/C:/t").is_empty());
    }

    #[test]
    fn named_gives_each_once_and_at_most_200() {
        assert_eq!(named("![](a.png) ![](./a.png) ![](a.png#x)", "/d"), ["/d/a.png"]);
        let text: String = (0..MAX_REFS + 5).map(|i| format!("![]({i}.png)")).collect();
        assert_eq!(named(&text, "/d").len(), 200);
    }

    #[test]
    fn refs_stay_under_the_file() {
        let (_t, d) = dirs();
        let text = "![](img/1.png) ![](../up.png) ![](https://x/y.png)\n[h](/etc/hosts) ![](missing.png) ![](img/1.png) [d](img) [me](a.md)";
        assert_eq!(refs_in(&d, "a.md", text), [d.join("img/1.png")]);
        assert_eq!(refs_in(&d, "a.txt", text), Vec::<PathBuf>::new());
    }

    #[test]
    fn refs_know_the_ways_to_write_one() {
        let (_t, d) = dirs();
        for f in ["a b.png", "t.png", "p(1).png", "x.html", "图.png", "c#.png"] {
            fs::write(d.join(f), "x").unwrap();
        }
        let md = "![](t.png \"title\") ![](<a b.png>) ![](p(1).png) [x](x.html#top) ![](%E5%9B%BE.png?v=1) ![](c%23.png) ](";
        assert_eq!(refs_in(&d, "a.md", md), ["t.png", "a b.png", "p(1).png", "x.html", "图.png", "c#.png"].map(|f| d.join(f)));
        let html = "<img src=\"./img/1.png\"><a href=\"a%20b.png\"> <img src=\"data:image/png;base64,AA\"> <a href=\"%2Fetc/hosts\"> src=\"t.png";
        assert_eq!(refs_in(&d, "A.HTML", html), [d.join("img/1.png"), d.join("a b.png")]);
    }

    #[test]
    fn refs_are_at_most_200_and_a_huge_file_is_not_scanned() {
        let (_t, d) = dirs();
        let mut text = String::new();
        for i in 0..MAX_REFS + 5 {
            fs::write(d.join(format!("{i}.png")), "x").unwrap();
            text += &format!("![]({i}.png)\n");
        }
        assert_eq!(refs_in(&d, "a.md", &text).len(), 200);
        fs::File::options().write(true).open(d.join("a.md")).unwrap().set_len(MAX_SCAN + 1).unwrap();
        assert!(refs(&d.join("a.md")).is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_that_leaves_the_directory_does_not_count() {
        let (_t, d) = dirs();
        std::os::unix::fs::symlink(d.join("../up.png"), d.join("out.png")).unwrap();
        std::os::unix::fs::symlink(d.join("img/1.png"), d.join("in.png")).unwrap();
        assert_eq!(refs_in(&d, "a.md", "![](out.png) ![](in.png)"), [d.join("img/1.png")]);
    }
}
