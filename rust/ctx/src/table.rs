//! CONTEXT.md entry table (context spec §3, canvas spec §7.4): parse, check, and template. Pure; no I/O.
//! Only the one shape in the spec is accepted; the body after the header is never parsed.

use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Dir,
    Git,
    Mcp,
    /// An HTTP interface; `where` is its address.
    Api,
}

/// What a row is for (canvas spec §7.4). A fixed set: records name it in `src`, templates filter by it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Code,
    Issues,
    Tickets,
    Wiki,
    Notes,
    Canvas,
    Other,
}

const CLASSES: &[(Class, &str)] = &[
    (Class::Code, "code"),
    (Class::Issues, "issues"),
    (Class::Tickets, "tickets"),
    (Class::Wiki, "wiki"),
    (Class::Notes, "notes"),
    (Class::Canvas, "canvas"),
    (Class::Other, "other"),
];

pub fn class_word(c: Class) -> &'static str {
    CLASSES.iter().find(|p| p.0 == c).map_or("other", |p| p.1)
}

pub fn class_of(s: &str) -> Option<Class> {
    CLASSES.iter().find(|p| p.1 == s).map(|p| p.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub use_: String,
    pub kind: Kind,
    pub where_: String,
    pub read_only: bool,
    pub note: String,
    pub class: Option<Class>,
}

#[derive(Debug, PartialEq)]
pub struct Table {
    pub entries: Vec<Entry>,
    pub notes: String,
}

/// `line` is 1-based in CONTEXT.md. `why` is Chinese for humans and never holds a value from the file.
#[derive(Debug, PartialEq)]
pub struct Bad {
    pub line: usize,
    pub why: String,
}

fn bad<T>(line: usize, why: &str) -> Result<T, Bad> {
    Err(Bad { line, why: why.to_string() })
}

/// How GitHub and GitLab tokens start. One of these alone before the `@` is a secret too.
const TOKENS: &[&str] = &["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat-"];

/// Where in `text` the user-info of an address (`://here@`) holds a password or a known token.
/// Only the authority part of each address is looked at.
fn secrets(text: &str) -> Vec<Range<usize>> {
    let mut out = vec![];
    let mut from = 0;
    while let Some(i) = text[from..].find("://") {
        from += i + 3;
        let rest = &text[from..];
        let end = rest
            .find(|c: char| c == '/' || c == '?' || c == '#' || c.is_whitespace())
            .unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@') {
            let user = &rest[..at];
            if user.contains(':') || TOKENS.iter().any(|t| user.starts_with(t)) {
                out.push(from..from + at);
            }
        }
    }
    out
}

/// True when an address has `://user:password@`, or a known token as the user name.
pub fn has_password(addr: &str) -> bool {
    !secrets(addr).is_empty()
}

/// `text` with the user-info of every address `has_password` flags as `***`; the rest stays as it is.
pub fn mask(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for r in secrets(text) {
        out.push_str(&text[from..r.start]);
        out.push_str("***");
        from = r.end;
    }
    out.push_str(&text[from..]);
    out
}

/// A dir path must stay inside the repo.
fn escapes_repo(p: &str) -> bool {
    let b = p.as_bytes();
    p.starts_with('/')
        || p.starts_with('\\')
        || p.starts_with('~')
        || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
        || p.split(['/', '\\']).any(|c| c == "..")
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    let b = v.as_bytes();
    if b.len() >= 2 && (b[0] == b'"' || b[0] == b'\'') && b[b.len() - 1] == b[0] {
        return v[1..v.len() - 1].to_string();
    }
    v.to_string()
}

#[derive(Default)]
struct Draft {
    start: usize,
    use_: Option<String>,
    kind: Option<Kind>,
    where_: Option<String>,
    where_line: usize,
    read_only: Option<bool>,
    note: Option<String>,
    class: Option<Class>,
    class_line: usize,
}

impl Draft {
    fn finish(self) -> Result<Entry, Bad> {
        let Draft { start, use_, kind, where_, where_line, read_only, note, class, class_line } = self;
        let (Some(use_), Some(kind), Some(where_)) = (use_, kind, where_) else {
            return bad(start, "这一项缺 use、kind 或 where");
        };
        if use_.is_empty() {
            return bad(start, "use 不能是空的");
        }
        if kind == Kind::Dir && escapes_repo(&where_) {
            return bad(where_line, "dir 的路径要在仓库里面，不能用 .. 、绝对路径或 ~");
        }
        if class == Some(Class::Canvas) && kind != Kind::Dir {
            return bad(class_line, "class: canvas 只能用在 kind: dir 的行");
        }
        Ok(Entry { use_, kind, where_, read_only: read_only.unwrap_or(false), note: note.unwrap_or_default(), class })
    }
}

/// Splits `key: value` (or `key:` with nothing after it).
fn split_kv(s: &str) -> Option<(&str, &str)> {
    if let Some(i) = s.find(": ") {
        return Some((s[..i].trim(), &s[i + 2..]));
    }
    s.strip_suffix(':').map(|k| (k.trim(), ""))
}

pub fn parse(text: &str) -> Result<Table, Bad> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text).replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    if lines[0].trim_end() != "---" {
        return bad(1, "文件开头要有 --- 表头");
    }
    let Some(close) = lines.iter().enumerate().skip(1).find(|(_, l)| l.trim_end() == "---").map(|(i, _)| i) else {
        return bad(1, "表头没有用 --- 收尾");
    };

    let mut entries = Vec::new();
    let mut cur: Option<Draft> = None;
    let mut seen_entries = false;
    let mut closed = false;
    // The lines of `class: canvas`; a repo has at most one canvas directory.
    let mut canvas_lines = vec![];
    for (idx, raw) in lines.iter().enumerate().take(close).skip(1) {
        let n = idx + 1;
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let indent_part = &line[..line.len() - line.trim_start().len()];
        if indent_part.contains('\t') {
            return bad(n, "缩进要用空格，不能用 Tab");
        }
        if indent_part.is_empty() {
            if let Some(d) = cur.take() {
                entries.push(d.finish()?);
            }
            if t == "-" || t.starts_with("- ") {
                return bad(n, "每一项前面要缩进两个空格");
            }
            let Some((k, v)) = split_kv(t) else {
                return bad(n, "这一行的写法不对");
            };
            if k != "entries" {
                return bad(n, "不认识的顶层键，只认 entries");
            }
            if seen_entries {
                return bad(n, "entries 只能写一次");
            }
            seen_entries = true;
            let v = v.trim();
            if !v.is_empty() && v != "[]" {
                return bad(n, "entries 后面只能是空，或者 []");
            }
            closed = v == "[]";
            continue;
        }
        if !seen_entries {
            return bad(n, "缩进的行要放在 entries 下面");
        }
        if closed {
            return bad(n, "entries 写了 [] 就不能再有项目");
        }
        let body = if let Some(rest) = t.strip_prefix("- ") {
            if let Some(d) = cur.take() {
                entries.push(d.finish()?);
            }
            cur = Some(Draft { start: n, ..Draft::default() });
            rest.trim()
        } else {
            t
        };
        let Some(d) = cur.as_mut() else {
            return bad(n, "每一项要用 - 开头");
        };
        let Some((k, v)) = split_kv(body) else {
            return bad(n, "这一行的写法不对，要写成 键: 值");
        };
        let v = unquote(v);
        if has_password(&v) {
            return bad(n, "地址里不能带口令或令牌");
        }
        let dup = |present: bool| if present { bad(n, "这个键在同一项里写了两次") } else { Ok(()) };
        match k {
            "use" => {
                dup(d.use_.is_some())?;
                d.use_ = Some(v);
            }
            "kind" => {
                dup(d.kind.is_some())?;
                d.kind = Some(match v.as_str() {
                    "dir" => Kind::Dir,
                    "git" => Kind::Git,
                    "mcp" => Kind::Mcp,
                    "api" => Kind::Api,
                    _ => return bad(n, "kind 只能是 dir、git、mcp、api"),
                });
            }
            "where" => {
                dup(d.where_.is_some())?;
                d.where_ = Some(v);
                d.where_line = n;
            }
            "read-only" => {
                dup(d.read_only.is_some())?;
                d.read_only = Some(match v.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => return bad(n, "read-only 只能是 true 或 false"),
                });
            }
            "note" => {
                dup(d.note.is_some())?;
                d.note = Some(v);
            }
            "class" => {
                dup(d.class.is_some())?;
                let Some(c) = class_of(&v) else {
                    return bad(n, "class 只能是 code、issues、tickets、wiki、notes、canvas、other");
                };
                if c == Class::Canvas {
                    canvas_lines.push(n);
                }
                d.class = Some(c);
                d.class_line = n;
            }
            _ => return bad(n, "不认识的键，只认 use、kind、where、read-only、note、class"),
        }
    }
    if let Some(d) = cur.take() {
        entries.push(d.finish()?);
    }
    if let Some(&n) = canvas_lines.get(1) {
        return bad(n, "class: canvas 只能有一行");
    }
    let rest = &lines[close + 1..];
    let skip = rest.iter().take_while(|l| l.trim().is_empty()).count();
    let notes = rest[skip..].join("\n");
    Ok(Table { entries, notes })
}

/// (name, use, kind, address), the 10 rows of the spec in table order.
pub const PRESETS: &[(&str, &str, Kind, &str)] = &[
    ("linear", "需求和缺陷", Kind::Mcp, "https://mcp.linear.app/mcp"),
    ("jira", "需求和缺陷", Kind::Mcp, "https://mcp.atlassian.com/v2/mcp"),
    ("confluence", "知识库", Kind::Mcp, "https://mcp.atlassian.com/v2/mcp"),
    ("notion", "知识库", Kind::Mcp, "https://mcp.notion.com/mcp"),
    ("github", "代码托管和 issues", Kind::Mcp, "https://api.githubcopilot.com/mcp/"),
    ("ones", "需求、缺陷和知识库", Kind::Mcp, ""),
    ("plain", "工单", Kind::Mcp, "https://mcp.plain.com/mcp"),
    ("intercom", "工单", Kind::Mcp, "https://mcp.intercom.com/mcp"),
    ("pylon", "工单", Kind::Mcp, "https://mcp.usepylon.com"),
    ("vault", "讨论稿和记录", Kind::Dir, "notes/"),
];

pub fn kind_word(k: Kind) -> &'static str {
    match k {
        Kind::Dir => "dir",
        Kind::Git => "git",
        Kind::Mcp => "mcp",
        Kind::Api => "api",
    }
}

/// `text` with a row for the canvas directory at `where_` (canvas spec §7.4, D32), or None when the
/// table already has a `class: canvas` row. The 4 lines go just before the closing `---`, in the
/// file's own line ending; nothing else changes, except that a table without items gets its
/// `entries:` line (added, or `entries: []` opened up). Err: the table, or the result, is not valid.
pub fn add_canvas_row(text: &str, where_: &str) -> Result<Option<String>, Bad> {
    if parse(text)?.entries.iter().any(|e| e.class == Some(Class::Canvas)) {
        return Ok(None);
    }
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    // Byte offset of each line's start; parse() has checked the header opens and closes.
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let line = |i: usize| text[starts[i]..starts.get(i + 1).copied().unwrap_or(text.len())].trim_end_matches(['\n', '\r']);
    let close = (1..starts.len()).find(|&i| line(i).trim_end() == "---").ok_or(Bad { line: 1, why: "表头没有用 --- 收尾".into() })?;
    let entries = (1..close).find(|&i| line(i).starts_with("entries:"));
    let rows = [format!("  - use: 画布{eol}"), format!("    class: canvas{eol}"), format!("    kind: dir{eol}"), format!("    where: {where_}{eol}")].concat();
    let mut out = String::with_capacity(text.len() + rows.len() + 16);
    match entries {
        Some(i) if line(i)[8..].trim() == "[]" => {
            out.push_str(&text[..starts[i]]);
            out.push_str(&format!("entries:{eol}"));
            out.push_str(&text[starts[i + 1]..starts[close]]);
            out.push_str(&rows);
        }
        Some(_) => {
            out.push_str(&text[..starts[close]]);
            out.push_str(&rows);
        }
        None => {
            out.push_str(&text[..starts[close]]);
            out.push_str(&format!("entries:{eol}"));
            out.push_str(&rows);
        }
    }
    out.push_str(&text[starts[close]..]);
    parse(&out)?;
    Ok(Some(out))
}

/// Picked presets become real rows, the others comment lines. Err is the unknown name.
pub fn template(with: &[String]) -> Result<String, String> {
    for w in with {
        if !PRESETS.iter().any(|p| p.0 == w) {
            return Err(w.clone());
        }
    }
    // The how-to is in header comments: `ls` prints the body as the project's conventions.
    let mut out = String::from("---\n# 这张表列出项目的资料放在哪。想用哪一行，就去掉前面的 # 。\n# 约定写在表的下面，比如需求先在哪里建、想法记在哪里。\nentries:\n");
    for (name, use_, kind, addr) in PRESETS {
        let on = with.iter().any(|w| w == name);
        let pre = if on { "  " } else { "  # " };
        let where_line = if addr.is_empty() { "where:".to_string() } else { format!("where: {addr}") };
        out.push_str(&format!("{pre}- use: {use_}\n"));
        out.push_str(&format!("{pre}  kind: {}\n", kind_word(*kind)));
        out.push_str(&format!("{pre}  {where_line}\n"));
    }
    out.push_str("---\n\n# 项目的上下文\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = "---\nentries:\n  - use: 代码\n    kind: git\n    where: git@github.com:acme/hemory.git\n  - use: 工单\n    kind: mcp\n    where: https://mcp.plain.com/mcp\n    read-only: true\n    note: 见 #12\n  - use: 记录\n    kind: dir\n    where: notes/\n---\n\n# 约定\n- 一\n";

    #[test]
    fn reads_the_three_kinds() {
        let t = parse(GOOD).unwrap();
        assert_eq!(t.entries.len(), 3);
        assert_eq!(t.entries[0], Entry { use_: "代码".into(), kind: Kind::Git, where_: "git@github.com:acme/hemory.git".into(), read_only: false, note: "".into(), class: None });
        assert!(t.entries[1].read_only);
        assert_eq!(t.entries[1].note, "见 #12");
        assert_eq!(t.entries[1].where_, "https://mcp.plain.com/mcp");
        assert_eq!(t.notes, "# 约定\n- 一\n");
    }
    #[test]
    fn crlf_and_bom_are_fine() {
        let t = parse(&format!("\u{feff}{}", GOOD.replace('\n', "\r\n"))).unwrap();
        assert_eq!(t.entries.len(), 3);
    }
    #[test]
    fn empty_table() {
        assert_eq!(parse("---\nentries: []\n---\n").unwrap().entries, vec![]);
        assert_eq!(parse("---\n---\n正文\n").unwrap().entries, vec![]);
    }
    #[test]
    fn comments_and_blank_lines_inside() {
        let t = parse("---\nentries:\n  # - use: 知识库\n\n  - use: 代码\n    kind: git\n    where: x\n---\n").unwrap();
        assert_eq!(t.entries.len(), 1);
    }
    #[test]
    fn quoted_values_lose_their_quotes() {
        let t = parse("---\nentries:\n  - use: \"a: b\"\n    kind: dir\n    where: 'notes/'\n---\n").unwrap();
        assert_eq!((t.entries[0].use_.as_str(), t.entries[0].where_.as_str()), ("a: b", "notes/"));
    }
    #[test]
    fn empty_value_with_bare_colon() {
        let t = parse("---\nentries:\n  - use: a\n    kind: mcp\n    where:\n    note:\n---\n").unwrap();
        assert_eq!(t.entries[0].where_, "");
    }
    #[test]
    fn items_after_an_empty_list_are_refused() {
        assert_eq!(bad("---\nentries: []\n  - use: a\n    kind: git\n    where: x\n---\n"), 3);
    }
    fn bad(text: &str) -> usize {
        parse(text).unwrap_err().line
    }
    #[test]
    fn refusals_name_the_line() {
        assert_eq!(bad("没有表头\n"), 1);
        assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    token: abc\n---\n"), 6);
        assert_eq!(bad("---\nowner: me\nentries: []\n---\n"), 2);
        assert_eq!(bad("---\nentries:\n  - use: a\n    kind: web\n    where: x\n---\n"), 4);
        assert_eq!(parse("---\nentries:\n  - use: a\n    kind: web\n    where: x\n---\n").unwrap_err().why, "kind 只能是 dir、git、mcp、api");
        assert_eq!(parse("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    token: abc\n---\n").unwrap_err().why, "不认识的键，只认 use、kind、where、read-only、note、class");
        assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n---\n"), 3);
        assert_eq!(bad("---\nentries:\n  - use: a\n    use: b\n    kind: git\n    where: x\n---\n"), 4);
        assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    read-only: yes\n---\n"), 6);
        assert_eq!(bad("---\nentries:\n\t- use: a\n---\n"), 3);
        assert_eq!(bad("---\nentries:\n  - use: a\n    kind: git\n    where: x\n"), 1);
    }
    #[test]
    fn secrets_and_escapes_are_refused_without_echo() {
        let e = parse("---\nentries:\n  - use: a\n    kind: git\n    where: https://bruce:hunter2@github.com/a/b.git\n---\n").unwrap_err();
        assert_eq!(e.line, 5);
        assert!(!e.why.contains("hunter2"));
        let e = parse("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    note: https://u:hunter2@h/\n---\n").unwrap_err();
        assert_eq!(e.line, 6);
        for w in ["../x", "a/../../x", "a\\..\\x", "/etc", "~/x", "C:\\x"] {
            assert_eq!(bad(&format!("---\nentries:\n  - use: a\n    kind: dir\n    where: {w}\n---\n")), 5, "{w}");
        }
    }
    #[test]
    fn unknown_key_is_not_echoed() {
        let e = parse("---\nentries:\n  - use: a\n    kind: git\n    where: x\n    hunter2: 1\n---\n").unwrap_err();
        assert!(!e.why.contains("hunter2"));
    }
    #[test]
    fn has_password_cases() {
        assert!(has_password("https://u:p@h/x"));
        assert!(!has_password("git@github.com:a/b.git"));
        assert!(!has_password("https://h/x?a=b:c@d"));
        assert!(!has_password("https://u@h/x"));
    }
    #[test]
    fn known_tokens_in_the_user_name_count_as_a_password() {
        for p in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "glpat-"] {
            assert!(has_password(&format!("https://{p}x1@github.com/a/b.git")), "{p}");
        }
        for clean in ["https://u@h/x", "https://org@dev.azure.com/x", "git@github.com:a/b.git", "ssh://git@github.com/a/b.git", "https://github.com/ghp_x/b@c"] {
            assert!(!has_password(clean), "{clean}");
        }
        let e = parse("---\nentries:\n  - use: a\n    kind: git\n    where: https://ghp_hunter2@github.com/a/b.git\n---\n").unwrap_err();
        assert_eq!(e.line, 5);
        assert!(!e.why.contains("hunter2"));
    }
    #[test]
    fn mask_hides_only_the_user_info_of_flagged_addresses() {
        assert_eq!(mask("postgres://u:p@db/x"), "postgres://***@db/x");
        assert_eq!(mask("见 https://ghp_x1@h/a，和 http://u:p@q@h:80?x 。\r\n"), "见 https://***@h/a，和 http://***@h:80?x 。\r\n");
        for same in ["", "git@h:a/b.git\n\n\thttps://u@h/x  ", "https://h/x?a=b:c@d", "a://b://c"] {
            assert_eq!(mask(same), same);
        }
        assert!(!has_password(&mask("https://u:p@h/x https://u:p@h/y")));
    }
    #[test]
    fn an_item_at_column_0_is_told_to_indent() {
        for text in ["---\nentries:\n- use: a\n  kind: git\n  where: x\n---\n", "---\nentries:\n-\n---\n"] {
            let e = parse(text).unwrap_err();
            assert_eq!(e.line, 3);
            assert!(e.why.contains("缩进") && e.why.contains("两个空格"), "{}", e.why);
        }
    }
    #[test]
    fn the_template_explains_itself_in_the_header_and_leaves_only_a_title_below() {
        for with in [vec![], vec!["plain".to_string()]] {
            let t = template(&with).unwrap();
            let how = t.lines().position(|l| l.starts_with('#') && l.contains("想用哪一行，就去掉前面的 # ")).unwrap();
            let first = t.lines().position(|l| l.contains("- use:")).unwrap();
            assert!(how < first, "{t}");
            assert_eq!(parse(&t).unwrap().notes, "# 项目的上下文\n");
        }
    }
    #[test]
    fn template_round_trips() {
        let t = template(&["ones".into(), "plain".into()]).unwrap();
        let p = parse(&t).unwrap();
        assert_eq!(p.entries.iter().map(|e| e.where_.as_str()).collect::<Vec<_>>(), ["", "https://mcp.plain.com/mcp"]);
        assert_eq!(parse(&template(&[]).unwrap()).unwrap().entries, vec![]);
        assert!(template(&[]).unwrap().contains("# - use:"));
        assert_eq!(template(&["nope".into()]), Err("nope".into()));
        assert_eq!(PRESETS.len(), 10);
    }
    #[test]
    fn template_dedups_and_uncomments_cleanly() {
        let t = template(&["vault".into(), "vault".into()]).unwrap();
        assert_eq!(parse(&t).unwrap().entries.len(), 1);
        // Deleting "# " from every comment row yields a table with all 10 presets.
        let all = t.replace("  # ", "  ");
        assert_eq!(parse(&all).unwrap().entries.len(), 10);
    }
#[test]
    fn class_and_api_are_read() {
        let t = parse("---\nentries:\n  - use: 画布\n    class: canvas\n    kind: dir\n    where: canvas/\n  - use: 需求\n    kind: api\n    where: https://ones.example/api\n---\n").unwrap();
        assert_eq!(t.entries[0].class, Some(Class::Canvas));
        assert_eq!((t.entries[0].kind, t.entries[0].where_.as_str()), (Kind::Dir, "canvas/"));
        assert_eq!((t.entries[1].kind, t.entries[1].class), (Kind::Api, None));
        assert_eq!(t.entries[1].where_, "https://ones.example/api");
    }
    #[test]
    fn every_class_word_round_trips() {
        for c in [Class::Code, Class::Issues, Class::Tickets, Class::Wiki, Class::Notes, Class::Canvas, Class::Other] {
            assert_eq!(class_of(class_word(c)), Some(c));
        }
        assert_eq!(class_of("board"), None);
        assert_eq!(kind_word(Kind::Api), "api");
    }
    #[test]
    fn bad_class_names_the_line() {
        let e = parse("---\nentries:\n  - use: a\n    kind: dir\n    class: board\n    where: x/\n---\n").unwrap_err();
        assert_eq!(e, Bad { line: 5, why: "class 只能是 code、issues、tickets、wiki、notes、canvas、other".into() });
        assert_eq!(bad("---\nentries:\n  - use: a\n    class: code\n    class: code\n    kind: git\n    where: x\n---\n"), 5);
    }
    #[test]
    fn two_canvas_rows_refused() {
        let e = parse("---\nentries:\n  - use: a\n    class: canvas\n    kind: dir\n    where: a/\n  - use: b\n    kind: dir\n    class: canvas\n    where: b/\n---\n").unwrap_err();
        assert_eq!(e, Bad { line: 9, why: "class: canvas 只能有一行".into() });
    }
    #[test]
    fn canvas_class_needs_a_dir_row() {
        let e = parse("---\nentries:\n  - use: 画布\n    class: canvas\n    kind: git\n    where: git@h:a/b.git\n---\n").unwrap_err();
        assert_eq!(e, Bad { line: 4, why: "class: canvas 只能用在 kind: dir 的行".into() });
        let e = parse("---\nentries:\n  - use: 画布\n    kind: api\n    where: https://h/api\n    class: canvas\n---\n").unwrap_err();
        assert_eq!(e.line, 6);
    }
    #[test]
    fn old_tables_still_parse() {
        let t = parse(GOOD).unwrap();
        assert_eq!(t.entries.len(), 3);
        assert!(t.entries.iter().all(|e| e.class.is_none()));
    }
    #[test]
    fn api_with_a_password_is_refused() {
        let e = parse("---\nentries:\n  - use: a\n    kind: api\n    where: https://u:p@h/api\n---\n").unwrap_err();
        assert_eq!(e.line, 5);
        assert!(!e.why.contains("u:p"));
    }
    #[test]
    fn add_canvas_row_inserts_before_the_close() {
        let t = add_canvas_row(GOOD, "canvas/").unwrap().unwrap();
        let p = parse(&t).unwrap();
        assert_eq!(p.entries.len(), 4);
        let c = &p.entries[3];
        assert_eq!((c.use_.as_str(), c.class, c.kind, c.where_.as_str()), ("画布", Some(Class::Canvas), Kind::Dir, "canvas/"));
        assert_eq!(&p.entries[..3], &parse(GOOD).unwrap().entries[..]);
        let after = |s: &str| s[s.find("\n---\n").unwrap()..].to_string();
        assert_eq!(after(&t), after(GOOD));
        assert_eq!(&t[..GOOD.find("\n---\n").unwrap()], &GOOD[..GOOD.find("\n---\n").unwrap()]);
        assert_eq!(add_canvas_row(&t, "canvas/"), Ok(None));
    }
    #[test]
    fn add_canvas_row_keeps_crlf_and_fills_an_empty_table() {
        let crlf = GOOD.replace('\n', "\r\n");
        let t = add_canvas_row(&crlf, "canvas/").unwrap().unwrap();
        assert!(!t.replace("\r\n", "").contains('\n'), "{t:?}");
        assert_eq!(parse(&t).unwrap().entries.len(), 4);
        for empty in ["---\nentries: []\n---\n正文\n", "---\n---\n正文\n", "---\nentries:\n---\n"] {
            let t = add_canvas_row(empty, "canvas/").unwrap().unwrap();
            let p = parse(&t).unwrap();
            assert_eq!((p.entries.len(), p.entries[0].class), (1, Some(Class::Canvas)), "{t}");
            assert!(t.ends_with(&empty[empty.rfind("---").unwrap()..]), "{t}");
        }
        assert_eq!(add_canvas_row("没有表头\n", "canvas/").unwrap_err().line, 1);
    }
}
