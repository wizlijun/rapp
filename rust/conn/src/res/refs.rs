//! What a document (`known`) refers to: the files there are (`refs`, on the device that has it), and those it names by its
//! text alone (`named`, on one that got a copy). Known are `](path)`, `src="path"` and `href="path"`.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};

/// Most files `refs` and `named` give.
const MAX_REFS: usize = 200;
/// Most paths `refs` looks for on the disk: a document can name any number that are not there.
const MAX_TRIED: usize = 1000;
/// A file longer than this is not looked through.
const MAX_SCAN: u64 = 16 << 20;
/// Longest reference looked at, in characters.
const MAX_REF: usize = 4096;

/// Whether a file of that name can refer to others: what the app shows as Markdown or a web page (`viewKindOf` in
/// `gui/lib/view/show_copy.dart`).
pub(super) fn known(file: &Path) -> bool {
    file.extension().is_some_and(|e| ["md", "markdown", "html", "htm"].iter().any(|d| e.eq_ignore_ascii_case(d)))
}

/// What is written in `file`, unless that is too long. Blocks.
pub(super) fn text(file: &Path) -> Option<String> {
    // Only a regular file is opened: a pipe would never end.
    std::fs::metadata(file).ok().filter(|m| m.is_file())?;
    text_in(&File::open(file).ok()?)
}

/// `text` of an open file, from where it is read next.
fn text_in(file: &File) -> Option<String> {
    let size = file.metadata().ok()?.len();
    let mut bytes = Vec::new();
    // It may grow meanwhile.
    (size <= MAX_SCAN).then(|| file.take(MAX_SCAN).read_to_end(&mut bytes).ok())??;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The regular files a document refers to that are, links followed, in its directory or below: canonical,
/// in the order they are named, at most `MAX_REFS`.
pub fn refs(file: &Path) -> Vec<PathBuf> {
    let Some(canon) = std::fs::canonicalize(file).ok().filter(|_| known(file)) else { return Vec::new() };
    text(&canon).map_or_else(Vec::new, |text| refs_by(&canon, &text, |p| std::fs::canonicalize(p)))
}

/// `refs` of a file that is open, and at its start, where it is left; `file` is its path, links followed. What has since
/// taken its place there is not read.
pub fn refs_of(file: &Path, open: &File) -> Vec<PathBuf> {
    let text = known(file).then(|| text_in(open)).flatten();
    // Whoever sends it from another place goes there first, so a failure spoils nothing.
    let _ = (&*open).rewind();
    text.map_or_else(Vec::new, |text| refs_by(file, &text, |p| std::fs::canonicalize(p)))
}

/// The `refs` of `file` (links followed) with `text`. `resolve` follows the links of a reference: the first that touches the
/// disk for it.
fn refs_by(file: &Path, text: &str, mut resolve: impl FnMut(&Path) -> std::io::Result<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let Some(dir) = file.parent() else { return out };
    let top: Vec<String> = dir.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    // By the text first: merely asking for a path outside can make the system look for a server that the document names.
    for below in written(text).filter_map(|path| below(&top, &path, cfg!(windows))).take(MAX_TRIED) {
        let Ok(path) = resolve(&dir.join(below.iter().collect::<PathBuf>())) else { continue };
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
    let sep = if windows && dir.contains('\\') { "\\" } else { "/" };
    let dir = dir.trim_end_matches(sep);
    let top: Vec<String> = parts(dir, windows).map(String::from).collect();
    let mut out: Vec<String> = Vec::new();
    for path in written(text) {
        let Some(below) = below(&top, &path, windows) else { continue };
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

/// The names in the path `s`. Only Windows takes a `\` for more than a letter of one.
fn parts(s: &str, windows: bool) -> impl Iterator<Item = &str> {
    s.split(move |c| c == '/' || (windows && c == '\\'))
}

/// The way from the directory `top` (its names from the root on) down to what the relative `path` means there, by the text
/// alone, without `.` and `..`; None when that is not below it.
fn below(top: &[String], path: &str, windows: bool) -> Option<Vec<String>> {
    let mut at = top.to_vec();
    for p in parts(path, windows) {
        match p {
            "" | "." => {}
            ".." => drop(at.pop()),
            // Another drive to Windows, or a stream of a file.
            _ if windows && p.contains(':') => return None,
            _ => at.push(p.to_string()),
        }
    }
    at.strip_prefix(top).filter(|b| !b.is_empty()).map(<[String]>::to_vec)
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
        assert!(named(r"[](..\a.png) [](C:\t\a.png) [](D%3A\a.png) [](img/D%3Aa.png)", "/C:/t").is_empty());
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
        for name in ["a.markdown", "a.html", "a.htm", "A.HTM"] {
            assert!(refs_in(&d, name, text).contains(&d.join("img/1.png")), "{name}");
        }
        for name in ["a.txt", "a.xhtml", "md"] {
            assert_eq!(refs_in(&d, name, text), Vec::<PathBuf>::new(), "{name}");
        }
    }

    /// Merely asking for `/net/<name>` makes a Mac look for a server of that name.
    #[test]
    fn nothing_outside_is_touched_for_a_reference() {
        let (_t, d) = dirs();
        let up = "../".repeat(d.components().count() + 2);
        // Out, out on the way and back in, and out by what is encoded.
        let text = format!("![]({up}net/h/a.png) ![](img/../../up.png) ![](../d/../up.png) ![](%2E%2E/up.png) ![](..) ![](../d/img/1.png) ![](none/../../d/img/./1.png) ![](in.png)");
        fs::write(d.join("in.png"), "x").unwrap();
        let mut touched = Vec::new();
        let got = refs_by(&d.join("a.md"), &text, |p| {
            touched.push(p.to_path_buf());
            fs::canonicalize(p)
        });
        // As text: two paths with and without a `.` in them are equal.
        let text = |paths: &[PathBuf]| paths.iter().map(|p| p.to_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(text(&touched), text(&["img/1.png", "img/1.png", "in.png"].map(|n| d.join(n))));
        assert_eq!(got, [d.join("img/1.png"), d.join("in.png")]);
    }

    #[test]
    fn at_most_1000_paths_are_tried() {
        let (_t, d) = dirs();
        let missing = |n: usize| (0..n).map(|i| format!("![](../{i}.png) ![]({i}.png)")).collect::<String>();
        let tried = |text: String| {
            let mut n = 0;
            let got = refs_by(&d.join("a.md"), &text, |p| {
                n += 1;
                fs::canonicalize(p)
            });
            (n, got.len())
        };
        assert_eq!(tried(missing(999) + "![](img/1.png)"), (1000, 1));
        assert_eq!(tried(missing(5000) + "![](img/1.png)"), (1000, 0));
    }

    #[test]
    fn refs_of_an_open_file_are_those_in_it() {
        let (_t, d) = dirs();
        let (a, text) = (d.join("a.md"), "![](img/1.png)");
        fs::write(&a, text).unwrap();
        let open = File::open(&a).unwrap();
        fs::rename(&a, d.join("old.md")).unwrap();
        fs::write(&a, "![](old.md)").unwrap();
        for _ in 0..2 {
            assert_eq!(refs_of(&a, &open), [d.join("img/1.png")]);
        }
        assert_eq!(std::io::read_to_string(&open).unwrap(), text, "it is at its start again");
        assert!(refs_of(&d.join("a.png"), &open).is_empty());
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
