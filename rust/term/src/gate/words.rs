//! The one plain sentence a card and a window line start with (card-plain-words spec): who wants to do what, where,
//! and the half sentence that says why it cannot be taken back. Pure; the tables are here and nowhere else.

use super::kind::{in_read_only, kind_of, Verdict};
use super::never::{unwrap, Never};
use super::split::{lex, prog_name};
use std::path::Path;

/// Most characters a headline may have.
const MAX: usize = 40;

/// Who asks: the Host Agent terminal, or a terminal by name.
pub struct Who<'a> {
    pub name: &'a str,
    pub host: bool,
}

/// The name of the directory holding .git at or above `cwd`, else the last part of `cwd`; None for `/`.
pub fn project_of(cwd: Option<&Path>) -> Option<String> {
    let cwd = cwd?;
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    cwd.ancestors().find(|a| a.join(".git").exists()).and_then(name).or_else(|| name(cwd))
}

/// Which words of the command are the objects.
#[derive(Clone, Copy)]
enum Obj {
    All,
    /// The first word after the sub-command (the remote of a push).
    First,
    None,
}

/// (kind prefix, what is done with an object, what is done without, objects). Programs that start a harness and the
/// like carry no objects.
const WHAT: &[(&str, &str, &str, Obj)] = &[
    ("rm", "删", "删文件", Obj::All),
    ("rmdir", "删", "删文件夹", Obj::All),
    ("unlink", "删", "删文件", Obj::All),
    ("git push", "把改动推到", "推改动", Obj::First),
    ("git commit", "提交改动", "提交改动", Obj::None),
    ("git clean", "清掉没跟踪的文件", "清掉没跟踪的文件", Obj::None),
    ("git reset", "重置改动", "重置改动", Obj::None),
    ("npm install", "装依赖", "装依赖", Obj::None),
    ("npm add", "装依赖", "装依赖", Obj::None),
    ("pnpm install", "装依赖", "装依赖", Obj::None),
    ("pnpm add", "装依赖", "装依赖", Obj::None),
    ("yarn install", "装依赖", "装依赖", Obj::None),
    ("yarn add", "装依赖", "装依赖", Obj::None),
    ("pip install", "装依赖", "装依赖", Obj::None),
    ("pip3 install", "装依赖", "装依赖", Obj::None),
    ("cargo install", "装依赖", "装依赖", Obj::None),
    ("cargo add", "装依赖", "装依赖", Obj::None),
    ("npm publish", "发布包", "发布包", Obj::None),
    ("cargo publish", "发布包", "发布包", Obj::None),
    ("gh pr merge", "合并 PR", "合并 PR", Obj::None),
    ("gh release", "发布版本", "发布版本", Obj::None),
    ("mv", "移动", "移动文件", Obj::All),
    ("cp", "复制", "复制文件", Obj::All),
    ("mkdir", "建文件夹", "建文件夹", Obj::All),
    ("touch", "新建", "新建文件", Obj::All),
    ("claude", "开一个 Claude Code", "开一个 Claude Code", Obj::None),
    ("codex", "开一个 Codex", "开一个 Codex", Obj::None),
    ("opencode", "开一个 OpenCode", "开一个 OpenCode", Obj::None),
    ("agy", "开一个 agy", "开一个 agy", Obj::None),
];

/// What is said of a line that is only looked at.
const LOOK: &str = "看看文件和状态";
const UNKNOWN: &str = "运行一条认不出的命令，先看命令再答";

const GONE: &str = "删了找不回来";

/// The half sentence of an always-asked kind.
fn never_half(n: Never) -> &'static str {
    match n {
        Never::Delete => GONE,
        Never::Money => "会花钱",
        Never::Publish => "会以你的名义发出去",
        Never::Security => "会改安全设置",
    }
}

/// What to say when the always-asked kind has no row of its own.
fn never_what(n: Never) -> &'static str {
    match n {
        Never::Delete => "删东西",
        Never::Money => "做一件花钱的事",
        Never::Publish => "对外发东西",
        Never::Security => "改安全设置",
    }
}

fn starts(argv: &[String], prefix: &str) -> bool {
    let p: Vec<&str> = prefix.split(' ').collect();
    argv.len() >= p.len() && argv.iter().zip(&p).all(|(a, b)| a == b)
}

/// Whether a `curl` sends data.
fn curl_sends(argv: &[String]) -> bool {
    argv.iter().enumerate().any(|(i, x)| {
        matches!(x.as_str(), "-d" | "-F") || x.starts_with("--data") || matches!(x.as_str(), "-XPOST" | "-XPUT" | "-XPATCH" | "-XDELETE")
            || (x == "-X" && argv.get(i + 1).is_some_and(|m| matches!(m.as_str(), "POST" | "PUT" | "PATCH" | "DELETE")))
    })
}

/// The half sentence of what cannot be taken back, same words as the phone's reply table.
fn danger(argv: &[String]) -> Option<&'static str> {
    let mut a: Vec<String> = argv.to_vec();
    if let Some(f) = a.first_mut() {
        *f = prog_name(f).to_string();
    }
    let hard = a.iter().any(|w| w == "--hard");
    let rows: &[(&str, &str)] = &[
        ("rm", GONE),
        ("git clean", GONE),
        ("git push", "推上去收不回来"),
        ("npm publish", "发布出去就收不回来"),
        ("cargo publish", "发布出去就收不回来"),
        ("gh pr merge", "合并以后要另做一次才能撤"),
        ("gh release", "发布了别人马上能看到"),
    ];
    if let Some((_, h)) = rows.iter().find(|(p, _)| starts(&a, p)) {
        return Some(h);
    }
    if hard && starts(&a, "git reset") {
        return Some(GONE);
    }
    if starts(&a, "curl") && curl_sends(&a) {
        return Some("请求发出去就收不回来");
    }
    None
}

/// The words of `argv` that are no options, the sub-command of the kind taken out.
fn positional(argv: &[String], kind: &str) -> Vec<String> {
    let sub = kind.split_once(' ').map(|(_, s)| s);
    let mut dropped = sub.is_none();
    let mut out = Vec::new();
    // Options of curl that take the next word.
    let curl = argv.first().is_some_and(|p| prog_name(p) == "curl");
    let mut skip = false;
    for w in argv.iter().skip(1) {
        if std::mem::take(&mut skip) || w.starts_with('-') {
            skip = curl && matches!(w.as_str(), "-X" | "-d" | "-F" | "-H" | "-o" | "-u" | "-A" | "-e" | "--data" | "--header" | "--output");
            continue;
        }
        if !dropped && Some(w.as_str()) == sub {
            dropped = true;
            continue;
        }
        out.push(w.clone());
    }
    out
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

/// `a、b`, or `a、b 等 N 个` past two.
fn objects(o: &[String]) -> String {
    match o.len() {
        0 => String::new(),
        1 | 2 => o.join("、"),
        n => format!("{}、{} 等 {n} 个", o[0], o[1]),
    }
}

/// What is done: (with its objects, without them).
fn what(argv: &[String], kind: &str) -> Option<(String, String)> {
    let pos = positional(argv, kind);
    if prog_name(&argv[0]) == "curl" {
        let sends = curl_sends(argv);
        let host = pos.first().map(|u| host_of(u).to_string());
        let (verb, bare) = if sends { ("往", "发请求") } else { ("访问", "访问网址") };
        return Some(match (host, sends) {
            (Some(h), true) => (format!("往 {h} 发请求"), bare.into()),
            (Some(h), false) => (format!("访问 {h}"), bare.into()),
            (None, _) => (bare.into(), format!("{verb}{bare}")),
        });
    }
    let mut words = argv.to_vec();
    words[0] = prog_name(&words[0]).to_string();
    let (_, verb, bare, obj) = WHAT.iter().find(|(p, ..)| kind == *p || kind.starts_with(&format!("{p} ")) || starts(&words, p))?;
    let objs = match obj {
        Obj::All => objects(&pos),
        Obj::First => pos.first().cloned().unwrap_or_default(),
        Obj::None => String::new(),
    };
    Some(if objs.is_empty() { (bare.to_string(), bare.to_string()) } else { (format!("{verb} {objs}"), bare.to_string()) })
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// One plain sentence for `line`: who, in which project, what, and why it cannot be undone. At most 40 characters:
/// objects go first, then the project; the half sentence about danger stays.
pub fn headline(who: &Who, project: Option<&str>, line: &str, verdict: &Verdict) -> String {
    let who = if who.host { "Host" } else { who.name };
    let build = |proj: Option<&str>, act: &str, half: Option<&str>| {
        let at = proj.map(|p| format!("在 {p} 里")).unwrap_or_default();
        let mut s = format!("{who} 要{at}{act}");
        if let Some(h) = half {
            s.push('，');
            s.push_str(h);
        }
        s
    };
    let fit = |act: &str, bare: &str, half: Option<&str>| {
        for (proj, a) in [(project, act), (project, bare), (None, act), (None, bare)] {
            let s = build(proj, a, half);
            if len(&s) <= MAX {
                return s;
            }
        }
        build(None, bare, half)
    };

    let unknown = || fit(UNKNOWN, UNKNOWN, None);
    let cmds = lex(line).cmds;
    let segs: Vec<(&Vec<String>, String)> = cmds.iter().map(|c| (c, kind_of(c))).filter(|(_, k)| !k.is_empty()).collect();
    let never = match verdict {
        Verdict::Never(n) => Some(*n),
        Verdict::Kinds(_) => None,
        Verdict::Literal { .. } => return unknown(),
    };
    let real: Vec<&(&Vec<String>, String)> = segs.iter().filter(|(_, k)| k != "cd").collect();
    if never.is_none() && !real.is_empty() && real.iter().all(|(_, k)| in_read_only(k)) {
        return fit(LOOK, LOOK, None);
    }
    let pick = real.iter().find(|(c, _)| danger(unwrap(c)).is_some()).or(real.first());
    let Some((c, k)) = pick.map(|p| (p.0, &p.1)) else {
        return match never {
            Some(n) => fit(never_what(n), never_what(n), Some(never_half(n))),
            None => unknown(),
        };
    };
    let argv = unwrap(c);
    let half = match never {
        Some(n) => Some(never_half(n)),
        None => danger(argv),
    };
    match what(argv, k) {
        Some((act, bare)) => fit(&act, &bare, half),
        None => match never {
            Some(n) => fit(never_what(n), never_what(n), half),
            None => unknown(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gate::kind::literal;

    fn k(ks: &[&str]) -> Verdict {
        Verdict::Kinds(ks.iter().map(|s| s.to_string()).collect())
    }

    fn host(line: &str, v: &Verdict) -> String {
        headline(&Who { name: "x", host: true }, Some("rapp"), line, v)
    }

    #[test]
    fn rows() {
        let rows: Vec<(&str, Verdict, &str)> = vec![
            ("rm -rf rust/target", k(&["rm"]), "Host 要在 rapp 里删 rust/target，删了找不回来"),
            ("git push origin main", k(&["git push"]), "Host 要在 rapp 里把改动推到 origin，推上去收不回来"),
            ("git commit -m x", k(&["git commit"]), "Host 要在 rapp 里提交改动"),
            ("npm install", k(&["npm install"]), "Host 要在 rapp 里装依赖"),
            ("ls -la && git status", k(&["ls", "git status"]), "Host 要在 rapp 里看看文件和状态"),
            ("cd sub && rm -rf build", k(&["cd", "rm"]), "Host 要在 rapp 里删 build，删了找不回来"),
            ("rm a b c d e", k(&["rm"]), "Host 要在 rapp 里删 a、b 等 5 个，删了找不回来"),
            ("rm -rf /", Verdict::Never(Never::Delete), "Host 要在 rapp 里删 /，删了找不回来"),
            // The brief's expected text is 46 characters; objects are cut first to stay within 40.
            ("curl -X POST https://api.example.com/x", k(&["curl"]), "Host 要在 rapp 里发请求，请求发出去就收不回来"),
            ("curl https://api.example.com/x", k(&["curl"]), "Host 要在 rapp 里访问 api.example.com"),
            ("claude", k(&["claude"]), "Host 要在 rapp 里开一个 Claude Code"),
            ("echo $(date)", literal("echo $(date)"), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
            ("frobnicate --x", k(&["frobnicate"]), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
            ("git reset --hard", k(&["git reset"]), "Host 要在 rapp 里重置改动，删了找不回来"),
            ("gh pr merge 3", k(&["gh pr"]), "Host 要在 rapp 里合并 PR，合并以后要另做一次才能撤"),
        ];
        for (line, v, want) in rows {
            let got = host(line, &v);
            assert_eq!(got, want, "{line}");
            assert!(len(&got) <= MAX || line.contains("echo") || line.contains("frob"), "{line}");
        }
    }

    #[test]
    fn name_and_project() {
        let v = k(&["npm install"]);
        let s = headline(&Who { name: "acc-1", host: false }, Some("rapp"), "npm install", &v);
        assert!(s.starts_with("acc-1 要"), "{s}");
        assert_eq!(headline(&Who { name: "acc-1", host: false }, None, "npm install", &v), "acc-1 要装依赖");
    }

    #[test]
    fn never_halves() {
        let rows = [
            (Never::Delete, "删了找不回来"),
            (Never::Money, "会花钱"),
            (Never::Publish, "会以你的名义发出去"),
            (Never::Security, "会改安全设置"),
        ];
        for (n, half) in rows {
            let s = host("frob", &Verdict::Never(n));
            assert!(s.ends_with(half), "{s}");
            assert!(len(&s) <= MAX, "{s}");
        }
    }

    #[test]
    fn many_files_stay_short() {
        let line = format!("rm {}", (0..60).map(|i| format!("file{i}.txt")).collect::<Vec<_>>().join(" "));
        let s = host(&line, &k(&["rm"]));
        assert!(len(&s) <= MAX && s.ends_with("删了找不回来"), "{s}");
    }

    #[test]
    fn project_of_dirs() {
        let t = std::env::temp_dir().join(format!("rapp-words-{}", std::process::id()));
        let sub = t.join("proj/src/deep");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::create_dir_all(t.join("proj/.git")).unwrap();
        std::fs::create_dir_all(t.join("plain/x")).unwrap();
        assert_eq!(project_of(Some(&sub)).as_deref(), Some("proj"));
        assert_eq!(project_of(Some(&t.join("plain/x"))).as_deref(), Some("x"));
        assert_eq!(project_of(Some(Path::new("/"))), None);
        assert_eq!(project_of(None), None);
        std::fs::remove_dir_all(&t).unwrap();
    }
}
