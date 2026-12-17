//! The Host's scope (spec 2026-12-14-rapp-who-directory-design §5.5): the owner's sentence or two in the 「## 范围」
//! section of CORE.md, which the Host component copies into the directory. rApp reads and writes only that section;
//! every other byte of the file stays.

use crate::names::{read_in_use, DOCS};
use crate::profile::tag;
use crate::soul::target_of;
use crate::store::{write_atomic, Store};
use std::path::Path;

/// The section's heading.
pub const HEADING: &str = "## 范围";

const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// The scope as it is: the file in use (CORE.md, or its old name while only that is there), its revision (of the
/// whole file; of no content when there is none) and the section's text (empty when there is none).
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    pub file: &'static str,
    pub rev: String,
    pub text: String,
}

/// A heading of level 1 or 2 outside code and comments: where its line starts (after a BOM), its level and text, and
/// where the next line starts.
struct Heading<'a> {
    start: usize,
    level: usize,
    text: &'a str,
    next: usize,
}

/// The spaces a line starts with, when they are at most 3 (more makes it code, not a heading or a fence).
fn indent(line: &str) -> Option<usize> {
    Some(line.len() - line.trim_start_matches(' ').len()).filter(|n| *n <= 3)
}

/// `line` (without its end) as a heading of level 1 or 2: its level and text.
fn heading(line: &str) -> Option<(usize, &str)> {
    let l = &line[indent(line)?..];
    let n = l.len() - l.trim_start_matches('#').len();
    let rest = &l[n..];
    ((1..=2).contains(&n) && (rest.is_empty() || rest.starts_with([' ', '\t']))).then(|| (n, rest.trim()))
}

/// `line` as a code fence: its character, its length and what follows (CommonMark).
fn fence(line: &str) -> Option<(char, usize, &str)> {
    let l = &line[indent(line)?..];
    let c = l.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = l.len() - l.trim_start_matches(c).len();
    let info = &l[n..];
    (n >= 3 && !(c == '`' && info.contains('`'))).then_some((c, n, info))
}

/// The headings of level 1 and 2 of `core`, in order. Lines in code (a fence is closed only by one of its character, at
/// least as long, with nothing after it) and in HTML comments are not headings.
fn headings(core: &str) -> Vec<Heading<'_>> {
    let (mut at, mut out) = (0, Vec::new());
    let (mut code, mut comment): (Option<(char, usize)>, bool) = (None, false);
    for line in core.split_inclusive('\n') {
        let next = at + line.len();
        let skip = if at == 0 && line.starts_with('\u{feff}') { '\u{feff}'.len_utf8() } else { 0 };
        let bare = line[skip..].trim_end_matches(['\n', '\r']);
        at += skip;
        if let Some((c, n)) = code {
            if matches!(fence(bare), Some((d, m, info)) if d == c && m >= n && info.trim().is_empty()) {
                code = None;
            }
        } else if let (false, Some((c, n, _))) = (comment, fence(bare)) {
            code = Some((c, n));
        } else {
            if let (false, Some((level, text))) = (comment, heading(bare)) {
                out.push(Heading { start: at, level, text, next });
            }
            // Where comments open and close along the line.
            let mut rest = bare;
            loop {
                let (mark, open) = if comment { ("-->", false) } else { ("<!--", true) };
                let Some(i) = rest.find(mark) else { break };
                rest = &rest[i + mark.len()..];
                comment = open;
            }
        }
        at = next;
    }
    out
}

/// The section's body: from the line after its heading to the next heading of level 1 or 2 (or the end).
fn body(core: &str) -> Option<(usize, usize)> {
    let hs = headings(core);
    let i = hs.iter().position(|h| (h.level, h.text) == (2, &HEADING[3..]))?;
    Some((hs[i].next, hs.get(i + 1).map_or(core.len(), |h| h.start)))
}

/// The HTML comments of `s`, as they are written; one never closed runs to the end.
fn comments(s: &str) -> Vec<&str> {
    let (mut out, mut rest) = (Vec::new(), s);
    while let Some(a) = rest.find("<!--") {
        let end = rest[a + 4..].find("-->").map_or(rest.len(), |e| a + 4 + e + 3);
        out.push(&rest[a..end]);
        rest = &rest[end..];
    }
    out
}

/// The text the owner wrote: line ends made `\n`, no white space at either end.
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n").trim().to_string()
}

/// The section's text: without its HTML comments and the white space at either end, line ends `\n`. None when there is
/// no section or nothing in it.
pub fn section(core: &str) -> Option<String> {
    let (s, e) = body(core)?;
    let mut text = core[s..e].to_string();
    for c in comments(&core[s..e]) {
        text = text.replacen(c, "", 1);
    }
    Some(clean(&text)).filter(|t| !t.is_empty())
}

/// `core` with the section's text made `text`; every byte outside the section stays. In the section its comments stay,
/// then the text, then a blank line before the next heading. Without the section, it goes in before the first `## `
/// (at the end without one). What rApp writes follows the file's line ends.
pub fn put(core: &str, text: &str) -> String {
    let nl = if core.contains("\r\n") { "\r\n" } else { "\n" };
    let text = clean(text).replace('\n', nl);
    if let Some((s, e)) = body(core) {
        let mut parts: Vec<&str> = comments(&core[s..e]);
        if !text.is_empty() {
            parts.push(&text);
        }
        let last = e == core.len();
        let mut body = if parts.is_empty() { String::new() } else { format!("{nl}{}{nl}", parts.join(nl)) };
        if !last {
            body += nl;
        }
        // The heading is the file's last line, without a line end.
        let head_end = if !core[..s].ends_with('\n') && !body.is_empty() { nl } else { "" };
        return format!("{}{head_end}{body}{}", &core[..s], &core[e..]);
    }
    let lines = if text.is_empty() { String::new() } else { format!("{nl}{text}{nl}") };
    if let Some(h) = headings(core).into_iter().find(|h| h.level == 2) {
        return format!("{}{HEADING}{nl}{lines}{nl}{}", &core[..h.start], &core[h.start..]);
    }
    let sep = if core.is_empty() || core.ends_with(&format!("{nl}{nl}")) {
        ""
    } else if core.ends_with('\n') {
        nl
    } else {
        &format!("{nl}{nl}")
    };
    format!("{core}{sep}{HEADING}{nl}{lines}")
}

fn scope_of(file: &'static str, core: &str) -> Scope {
    Scope { file, rev: tag(core.as_bytes()), text: section(core).unwrap_or_default() }
}

pub fn read(dir: &Path) -> Result<Scope, String> {
    let (name, core) = read_in_use(dir, DOCS[1])?;
    Ok(scope_of(name, &core))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Write {
    /// Written (or nothing to change); the scope now.
    Done(Scope),
    /// CORE.md changed since the revision given: nothing written; as it is now.
    Stale(Scope),
}

/// Make the scope `text` in the CORE.md of `dir`, which the caller read at `rev`. A line of `text` that is a heading
/// or a code fence is refused: it would end the section, or hide the headings after it. So is a file that would not
/// read back as `text` (a comment left open in it, or in `text`): nothing written.
pub fn set(dir: &Path, rev: &str, text: &str) -> Result<Write, String> {
    let text = clean(text);
    if text.lines().any(|l| heading(l).is_some() || fence(l).is_some()) {
        return Err("有一行开头是 #、``` 或 ~~~，会打乱 CORE.md 后面的内容；改掉这一行再写入".into());
    }
    let _lock = Store::of(dir).lock_wait(LOCK_WAIT)?;
    let (name, core) = read_in_use(dir, DOCS[1])?;
    let now = scope_of(name, &core);
    if now.rev != rev {
        return Ok(Write::Stale(now));
    }
    if now.text == text {
        return Ok(Write::Done(now));
    }
    let new = put(&core, &text);
    if section(&new).unwrap_or_default() != text {
        return Err(format!("{name} 里「范围」这一节认不准，没写进去；请直接改文件"));
    }
    let target = target_of(dir, name)?;
    let perms = std::fs::metadata(&target).ok().map(|m| m.permissions());
    write_atomic(&target, new.as_bytes())?;
    // The new file has the old one's permissions.
    if let Some(p) = perms {
        let _ = std::fs::set_permissions(&target, p);
    }
    Ok(Write::Done(scope_of(name, &new)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_reads_text_without_comment() {
        let core = "# 责任\n\n开头。\n\n## 范围\n\n<!-- 写什么 -->\n公司电脑\n跑项目\n\n## 东家的习惯\n\n- x\n";
        assert_eq!(section(core).as_deref(), Some("公司电脑\n跑项目"));
        // Only the comment, or nothing: no scope.
        assert_eq!(section("# 责任\n\n## 范围\n\n<!-- 写什么 -->\n\n## 习惯\n"), None);
        assert_eq!(section("# 责任\n\n## 范围\n"), None);
        assert_eq!(section("# 责任\n\n## 习惯\n\n范围\n"), None);
        // A comment of more lines, one in the middle, CRLF, a heading further down inside the section.
        let core = "## 范围\r\n<!--\r\n写什么\r\n-->\r\n公司<!-- 注 -->电脑\r\n\r\n### 细一点\r\n只跑 A\r\n# 下一章\r\n";
        assert_eq!(section(core).as_deref(), Some("公司电脑\n\n### 细一点\n只跑 A"));
        // A comment never closed hides the rest.
        assert_eq!(section("## 范围\n公司\n<!-- 没收尾\n电脑\n").as_deref(), Some("公司"));
        // Inside code it is not the heading; nor is the next heading inside code the end.
        assert_eq!(section("# 责任\n\n```\n## 范围\n不是这个\n```\n"), None);
        assert_eq!(section("## 范围\n公司\n~~~\n## 不是标题\n~~~\n## 下一节\n").as_deref(), Some("公司\n~~~\n## 不是标题\n~~~"));
    }

    /// CORE.md without the section: it goes in before the first `## `, every other byte the same.
    #[test]
    fn set_keeps_other_bytes_without_section() {
        let core = "# 责任\n\n开头。\n\n三条底线。\n\n```\n## 代码里的\n```\n\n## 东家的习惯\n\n- x\n";
        let out = put(core, "  公司电脑\n");
        assert_eq!(
            out,
            "# 责任\n\n开头。\n\n三条底线。\n\n```\n## 代码里的\n```\n\n## 范围\n\n公司电脑\n\n## 东家的习惯\n\n- x\n"
        );
        assert_eq!(section(&out).as_deref(), Some("公司电脑"));
        // No `## ` at all: at the end, after a blank line.
        assert_eq!(put("# 责任\n\n开头。", "公司"), "# 责任\n\n开头。\n\n## 范围\n\n公司\n");
        assert_eq!(put("# 责任\n\n开头。\n", "公司"), "# 责任\n\n开头。\n\n## 范围\n\n公司\n");
        assert_eq!(put("# 责任\n\n", "公司"), "# 责任\n\n## 范围\n\n公司\n");
        assert_eq!(put("", "公司"), "## 范围\n\n公司\n");
        // Empty text: only the heading.
        assert_eq!(put("# 责任\n\n## 习惯\n", ""), "# 责任\n\n## 范围\n\n## 习惯\n");

        // On disk, through set.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        let s = read(t.path()).unwrap();
        assert_eq!((s.file, s.text.as_str()), ("CORE.md", ""));
        let Write::Done(now) = set(t.path(), &s.rev, "公司电脑").unwrap() else { panic!() };
        let file = std::fs::read_to_string(t.path().join("CORE.md")).unwrap();
        assert_eq!(file, put(core, "公司电脑"));
        assert_eq!(now, Scope { file: "CORE.md", rev: tag(file.as_bytes()), text: "公司电脑".into() });
        assert_eq!(read(t.path()).unwrap(), now);
    }

    /// A CRLF file: what rApp writes ends its lines in CRLF too; the section's comment stays, the rest is the text.
    #[test]
    fn set_keeps_other_bytes_crlf() {
        let core = "\u{feff}# 责任\r\n\r\n开头。\r\n\r\n## 范围\r\n\r\n<!-- 写什么 -->\r\n旧的\r\n\r\n\r\n## 习惯\r\n\r\n- x\r\n";
        let out = put(core, "公司\n电脑\r\n");
        assert_eq!(out, "\u{feff}# 责任\r\n\r\n开头。\r\n\r\n## 范围\r\n\r\n<!-- 写什么 -->\r\n公司\r\n电脑\r\n\r\n## 习惯\r\n\r\n- x\r\n");
        assert!(!out.replace("\r\n", "").contains('\n'), "{out:?}");
        assert_eq!(section(&out).as_deref(), Some("公司\n电脑"));
        // Written again with the same text: the same bytes.
        assert_eq!(put(&out, "公司\n电脑"), out);
        // Cleared: the comment stays.
        assert_eq!(put(&out, ""), "\u{feff}# 责任\r\n\r\n开头。\r\n\r\n## 范围\r\n\r\n<!-- 写什么 -->\r\n\r\n## 习惯\r\n\r\n- x\r\n");
        // Inserted into a CRLF file without the section.
        assert_eq!(put("# 责任\r\n\r\n## 习惯\r\n", "公司"), "# 责任\r\n\r\n## 范围\r\n\r\n公司\r\n\r\n## 习惯\r\n");
    }

    /// The section at the end of the file: it runs to the end, with or without a last line end.
    #[test]
    fn set_keeps_other_bytes_section_at_end() {
        let head = "# 责任\n\n开头。\n\n## 习惯\n\n- x\n\n";
        assert_eq!(put(&format!("{head}## 范围\n\n旧的\n\n\n"), "新的"), format!("{head}## 范围\n\n新的\n"));
        assert_eq!(put(&format!("{head}## 范围\n旧的"), "新的"), format!("{head}## 范围\n\n新的\n"));
        assert_eq!(put(&format!("{head}## 范围"), "新的"), format!("{head}## 范围\n\n新的\n"));
        assert_eq!(put(&format!("{head}## 范围"), ""), format!("{head}## 范围"));
        assert_eq!(put(&format!("{head}## 范围\n\n旧的\n"), ""), format!("{head}## 范围\n"));
        assert_eq!(section(&format!("{head}## 范围\n旧的")).as_deref(), Some("旧的"));
    }

    #[test]
    fn set_stale_rev() {
        let t = tempfile::tempdir().unwrap();
        let core = "# 责任\n\n## 范围\n\n公司\n";
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        match set(t.path(), "nope", "私事").unwrap() {
            Write::Stale(s) => assert_eq!(s, Scope { file: "CORE.md", rev: tag(core.as_bytes()), text: "公司".into() }),
            o => panic!("{o:?}"),
        }
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), core);
    }

    #[test]
    fn set_same_text_or_bad_text_writes_nothing() {
        let t = tempfile::tempdir().unwrap();
        let core = "# 责任\n\n## 范围\n公司\n";
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        let r = read(t.path()).unwrap().rev;
        let Write::Done(s) = set(t.path(), &r, " 公司\n").unwrap() else { panic!() };
        assert_eq!(s.rev, r);
        // A heading or a code fence would end the section, or hide the ones after it.
        for bad in ["公司\n## 私事", "# 私事", "公司\n```\n", "公司\n~~~"] {
            assert_eq!(set(t.path(), &r, bad).unwrap_err(), "有一行开头是 #、``` 或 ~~~，会打乱 CORE.md 后面的内容；改掉这一行再写入", "{bad}");
        }
        // A heading further down is fine, and so is a # that does not start a heading.
        let Write::Done(s) = set(t.path(), &r, "公司\n### 细一点\n#1 要紧").unwrap() else { panic!() };
        assert_eq!(s.text, "公司\n### 细一点\n#1 要紧");
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), core);
    }

    /// A `## ` inside a comment of more lines is not a heading: the section runs past it, and set writes after the
    /// comment, not into it.
    #[test]
    fn heading_inside_comment_is_not_one() {
        let core = "# 责任\n\n## 范围\n<!--\n## 示例\n-->\n公司\n\n## 习惯\n\n- x\n";
        assert_eq!(section(core).as_deref(), Some("公司"));
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        let Write::Done(s) = set(t.path(), &read(t.path()).unwrap().rev, "私事").unwrap() else { panic!() };
        assert_eq!(s.text, "私事");
        let file = std::fs::read_to_string(t.path().join("CORE.md")).unwrap();
        assert_eq!(file, "# 责任\n\n## 范围\n\n<!--\n## 示例\n-->\n私事\n\n## 习惯\n\n- x\n");
        // A one-line comment, then a heading: that heading ends the section.
        assert_eq!(section("## 范围\n<!-- 注 --> 公司\n## 习惯\n- x\n").as_deref(), Some("公司"));
        // Without the section, the first `## ` outside a comment is where it goes in.
        assert_eq!(put("# 责任\n<!--\n## 示例\n-->\n## 习惯\n", "公司"), "# 责任\n<!--\n## 示例\n-->\n## 范围\n\n公司\n\n## 习惯\n");
    }

    /// Text that would not read back as written (a comment in it) is refused, the file as it was.
    #[test]
    fn text_with_comment_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let core = "# 责任\n\n## 范围\n\n公司\n\n## 习惯\n";
        std::fs::write(t.path().join("CORE.md"), core).unwrap();
        let r = read(t.path()).unwrap().rev;
        for bad in ["公司 <!-- 注", "公司 <!-- 注 --> 电脑"] {
            let e = set(t.path(), &r, bad).unwrap_err();
            assert!(e.contains("认不准"), "{e}");
        }
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), core);
    }

    /// A fence is closed only by one of its character, at least as long, with nothing after it.
    #[test]
    fn fences_close_like_commonmark() {
        assert_eq!(
            section("## 范围\n````\n```\n## 不是\n````\n公司\n## 下一节\n").as_deref(),
            Some("````\n```\n## 不是\n````\n公司")
        );
        assert_eq!(section("## 范围\n~~~\n```\n## 不是\n~~~\n## 下一节\n").as_deref(), Some("~~~\n```\n## 不是\n~~~"));
        assert_eq!(section("## 范围\n```\n```rust\n## 不是\n```\n## 下一节\n").as_deref(), Some("```\n```rust\n## 不是\n```"));
        // Four spaces in is code, not a fence.
        assert_eq!(section("## 范围\n    ```\n公司\n## 下一节\n").as_deref(), Some("```\n公司"));
    }

    /// The heading is known with more spaces after `##`, or up to 3 before it; it keeps its bytes when written.
    #[test]
    fn heading_spacing() {
        assert_eq!(section("#  责任\n\n##  范围\n公司\n").as_deref(), Some("公司"));
        assert_eq!(section(" ## 范围\n公司\n   ## 习惯\nx\n").as_deref(), Some("公司"));
        assert_eq!(section("##\t范围  \n公司\n").as_deref(), Some("公司"));
        assert_eq!(section("    ## 范围\n公司\n"), None);
        assert_eq!(section("##范围\n公司\n"), None);
        assert_eq!(put("# 责任\n\n ##  范围\n旧的\n\n## 习惯\n", "新的"), "# 责任\n\n ##  范围\n\n新的\n\n## 习惯\n");
    }

    /// The old name while only it is there; no file: empty, and set makes one.
    #[test]
    fn old_name_and_no_file() {
        let t = tempfile::tempdir().unwrap();
        let s = read(t.path()).unwrap();
        assert_eq!(s, Scope { file: "CORE.md", rev: tag(b""), text: String::new() });
        set(t.path(), &s.rev, "公司").unwrap();
        assert_eq!(std::fs::read_to_string(t.path().join("CORE.md")).unwrap(), "## 范围\n\n公司\n");

        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("责任清单.md"), "# 责任\n").unwrap();
        let s = read(t.path()).unwrap();
        assert_eq!(s.file, "责任清单.md");
        let Write::Done(s) = set(t.path(), &s.rev, "公司").unwrap() else { panic!() };
        assert_eq!(s.file, "责任清单.md");
        assert_eq!(std::fs::read_to_string(t.path().join("责任清单.md")).unwrap(), "# 责任\n\n## 范围\n\n公司\n");
        assert!(!t.path().join("CORE.md").exists());
    }

    /// A CORE.md that links inside the Host's directory is written where it links; one that links out is not written.
    #[cfg(unix)]
    #[test]
    fn links_and_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let host = t.path().join("h");
        std::fs::create_dir_all(host.join("docs")).unwrap();
        let real = host.join("docs/core.md");
        std::fs::write(&real, "# 责任\n").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink("docs/core.md", host.join("CORE.md")).unwrap();
        set(&host, &read(&host).unwrap().rev, "公司").unwrap();
        assert!(std::fs::symlink_metadata(host.join("CORE.md")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "# 责任\n\n## 范围\n\n公司\n");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);

        let notes = t.path().join("notes.md");
        std::fs::write(&notes, "# 责任\n").unwrap();
        let out = t.path().join("o");
        std::fs::create_dir(&out).unwrap();
        std::os::unix::fs::symlink(&notes, out.join("CORE.md")).unwrap();
        assert!(set(&out, &read(&out).unwrap().rev, "公司").is_err());
        assert_eq!(std::fs::read_to_string(&notes).unwrap(), "# 责任\n");
    }
}
