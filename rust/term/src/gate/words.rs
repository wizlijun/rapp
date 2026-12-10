//! The one plain sentence a card and a window line start with (card-plain-words spec): who wants to do what, where,
//! and the half sentence that says why it cannot be taken back. Pure; the tables are here and nowhere else.

use super::kind::{in_read_only, kind_of, value_option, Verdict};
use super::never::{unwrap, Never};
use super::split::{lex, prog_name};
use std::path::Path;

/// Most characters a headline may have.
const MAX: usize = 48;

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
    /// All but the first (the script of `sed -i`).
    Rest,
    /// Two words read as "from to"; else as All.
    Pair,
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
    ("mv", "移动", "改文件", Obj::Pair),
    ("cp", "复制", "改文件", Obj::Pair),
    ("mkdir", "建", "改文件", Obj::All),
    ("touch", "改", "改文件", Obj::All),
    ("tee", "改", "改文件", Obj::All),
    ("sed -i", "改", "改文件", Obj::Rest),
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

/// What is said of an always-asked line whose own words say nothing of why it is asked.
const ASKED: &str = "做一件永远要问的事";

/// The always-asked class a command's own danger belongs to.
fn danger_class(argv: &[String], kind: &str) -> Option<Never> {
    danger(argv, kind)?;
    Some(match full_kind(argv, kind).as_str() {
        "rm" | "git clean" | "git reset" => Never::Delete,
        // Only a forced push is what never.rs asks about.
        "git push" => {
            let forced = argv.iter().any(|a| matches!(a.as_str(), "-f" | "--force" | "--force-with-lease") || a.starts_with("--force-with-lease=") || (!a.starts_with('-') && a.starts_with('+')));
            return forced.then_some(Never::Delete);
        }
        _ => Never::Publish,
    })
}

/// Options of curl that take the next word.
const CURL_VALUE: [&str; 20] = [
    "-X", "--request", "-d", "-F", "--form", "-H", "--header", "-o", "--output", "-u", "--user", "-A", "-e", "--json", "--data", "--data-raw",
    "--data-binary", "--data-urlencode", "--data-ascii", "-x",
];

/// Whether a `curl` sends data.
fn curl_sends(argv: &[String]) -> bool {
    argv.iter().enumerate().any(|(i, x)| {
        matches!(x.as_str(), "-d" | "-F" | "--form" | "--json" | "-XPOST" | "-XPUT" | "-XPATCH" | "-XDELETE")
            || x.starts_with("--data")
            || (matches!(x.as_str(), "-X" | "--request") && argv.get(i + 1).is_some_and(|m| matches!(m.as_str(), "POST" | "PUT" | "PATCH" | "DELETE")))
            || matches!(x.as_str(), "--request=POST" | "--request=PUT" | "--request=PATCH" | "--request=DELETE")
    })
}

/// The words of `argv` that are no options (and no values of options), the sub-command of the kind taken out.
fn positional(argv: &[String], kind: &str) -> Vec<String> {
    let prog = argv.first().map(|p| prog_name(p)).unwrap_or("");
    let sub = kind.split_once(' ').map(|(_, s)| s);
    let mut dropped = sub.is_none();
    let mut out = Vec::new();
    let mut skip = false;
    for w in argv.iter().skip(1) {
        if std::mem::take(&mut skip) {
            continue;
        }
        if w.starts_with('-') {
            skip = value_option(prog, w)
                || (prog == "curl" && CURL_VALUE.contains(&w.as_str()))
                || (prog == "sed" && matches!(w.as_str(), "-e" | "-f" | "--expression" | "--file"));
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

/// The kind, made finer where the table needs it: `gh pr merge`, `sed -i`.
fn full_kind(argv: &[String], kind: &str) -> String {
    match kind {
        "gh pr" => match positional(argv, kind).first() {
            Some(s) => format!("gh pr {s}"),
            None => kind.into(),
        },
        "sed" if argv.iter().any(|a| a.starts_with("-i") || a == "--in-place") => "sed -i".into(),
        _ => kind.into(),
    }
}

/// The half sentence of what cannot be taken back, same words as the phone's reply table.
fn danger(argv: &[String], kind: &str) -> Option<&'static str> {
    let fk = full_kind(argv, kind);
    let rows: &[(&str, &str)] = &[
        ("rm", GONE),
        ("git clean", GONE),
        ("git push", "推上去收不回来"),
        ("npm publish", "发布出去就收不回来"),
        ("cargo publish", "发布出去就收不回来"),
        ("gh pr merge", "合并以后要另做一次才能撤"),
        ("gh release", "发布了别人马上能看到"),
    ];
    if let Some((_, h)) = rows.iter().find(|(p, _)| fk == *p) {
        return Some(h);
    }
    if fk == "git reset" && argv.iter().any(|w| w == "--hard") {
        return Some(GONE);
    }
    if fk == "curl" && curl_sends(argv) {
        return Some("请求发出去就收不回来");
    }
    None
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

/// What is done: (with its objects, without them). None when the table has no row.
fn what(argv: &[String], kind: &str) -> Option<(String, String)> {
    let pos = positional(argv, kind);
    let fk = full_kind(argv, kind);
    if fk == "curl" {
        let sends = curl_sends(argv);
        let host = pos.iter().find(|u| u.contains("://")).or(pos.first()).map(|u| host_of(u).to_string());
        return Some(match (host, sends) {
            (Some(h), true) => (format!("往 {h} 发请求"), "发请求".into()),
            (Some(h), false) => (format!("访问 {h}"), "访问网址".into()),
            (None, true) => ("发请求".into(), "发请求".into()),
            (None, false) => ("访问网址".into(), "访问网址".into()),
        });
    }
    let (_, verb, bare, obj) = WHAT.iter().find(|(p, ..)| fk == *p || fk.starts_with(&format!("{p} ")))?;
    let objs = match obj {
        Obj::All => objects(&pos),
        // With -e or -f the script is not a word of its own.
        Obj::Rest if argv.iter().any(|a| matches!(a.as_str(), "-e" | "-f" | "--expression" | "--file")) => objects(&pos),
        Obj::Rest => objects(pos.get(1..).unwrap_or(&[])),
        Obj::First => pos.first().cloned().unwrap_or_default(),
        Obj::Pair if pos.len() == 2 => return Some((format!("{verb} {} 到 {}", pos[0], pos[1]), bare.to_string())),
        Obj::Pair => objects(&pos),
        Obj::None => String::new(),
    };
    let verb = if matches!(obj, Obj::Pair) { "改" } else { verb };
    Some(if objs.is_empty() { (bare.to_string(), bare.to_string()) } else { (format!("{verb} {objs}"), bare.to_string()) })
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// One plain sentence for `line`: who, in which project, what, and why it cannot be undone. At most 48 characters:
/// objects go first, then the project; the half sentence about danger stays.
pub fn headline(who: &Who, project: Option<&str>, line: &str, verdict: &Verdict) -> String {
    let name = if who.host { "Host" } else { who.name };
    let build = |name: &str, proj: Option<&str>, act: &str, half: Option<&str>| {
        let at = proj.map(|p| format!("在 {p} 里")).unwrap_or_default();
        let mut s = format!("{name} 要{at}{act}");
        if let Some(h) = half {
            s.push('，');
            s.push_str(h);
        }
        s
    };
    // Objects first, then the project, the name last of all; the half sentence about danger stays.
    let fit = |act: &str, bare: &str, half: Option<&str>| {
        for (proj, a) in [(project, act), (project, bare), (None, act), (None, bare)] {
            let s = build(name, proj, a, half);
            if len(&s) <= MAX {
                return s;
            }
        }
        let rest = len(&build("", None, bare, half));
        let keep = MAX.saturating_sub(rest).saturating_sub(1);
        let cut: String = name.chars().take(keep).collect();
        build(&format!("{cut}…"), None, bare, half)
    };

    let unknown = || fit(UNKNOWN, UNKNOWN, None);
    let cmds = lex(line).cmds;
    let segs: Vec<(&Vec<String>, String)> = cmds.iter().map(|c| (c, kind_of(c))).filter(|(_, k)| !k.is_empty() && k != "cd").collect();
    let never = match verdict {
        Verdict::Never(n) => Some(*n),
        Verdict::Kinds(_) => None,
        Verdict::Literal { .. } => return unknown(),
    };
    // What is only looked at is passed over when something else is in the line; echo and printf are filters, not acts.
    let acts: Vec<&(&Vec<String>, String)> = segs.iter().filter(|(_, k)| !in_read_only(k)).collect();
    let real: Vec<&&(&Vec<String>, String)> = acts.iter().filter(|(_, k)| k != "echo" && k != "printf").collect();
    if let Some(n) = never {
        // The act is named only when a command of the line is itself of the class that is asked.
        return match real.iter().find(|(c, k)| danger_class(unwrap(c), k) == Some(n)) {
            Some((c, k)) => match what(unwrap(c), k) {
                Some((act, bare)) => fit(&act, &bare, Some(never_half(n))),
                None => fit(ASKED, ASKED, Some(never_half(n))),
            },
            None => fit(ASKED, ASKED, Some(never_half(n))),
        };
    }
    if acts.is_empty() {
        return if segs.is_empty() { unknown() } else { fit(LOOK, LOOK, None) };
    }
    // One command that is not recognised makes the whole line unknown.
    if real.is_empty() || real.iter().any(|(c, k)| what(unwrap(c), k).is_none()) {
        return unknown();
    }
    let pick = real.iter().find(|(c, k)| danger(unwrap(c), k).is_some()).or(real.first());
    let Some((c, k)) = pick.map(|p| (p.0, &p.1)) else { return unknown() };
    let argv = unwrap(c);
    match what(argv, k) {
        Some((act, bare)) => fit(&act, &bare, danger(argv, k)),
        None => unknown(),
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
            ("curl -X POST https://api.example.com/x", k(&["curl"]), "Host 要在 rapp 里往 api.example.com 发请求，请求发出去就收不回来"),
            ("curl https://api.example.com/x", k(&["curl"]), "Host 要在 rapp 里访问 api.example.com"),
            ("claude", k(&["claude"]), "Host 要在 rapp 里开一个 Claude Code"),
            ("echo $(date)", literal("echo $(date)"), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
            ("frobnicate --x", k(&["frobnicate"]), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
            ("git reset --hard", k(&["git reset"]), "Host 要在 rapp 里重置改动，删了找不回来"),
            ("git -C dir push origin main", k(&["git push"]), "Host 要在 rapp 里把改动推到 origin，推上去收不回来"),
            ("git -C x reset --hard", k(&["git reset"]), "Host 要在 rapp 里重置改动，删了找不回来"),
            ("git -C x clean -fd", k(&["git clean"]), "Host 要在 rapp 里清掉没跟踪的文件，删了找不回来"),
            ("npm --prefix x publish", k(&["npm publish"]), "Host 要在 rapp 里发布包，发布出去就收不回来"),
            ("gh -R o/r pr merge 3", k(&["gh pr"]), "Host 要在 rapp 里合并 PR，合并以后要另做一次才能撤"),
            ("git status && git commit -m x", k(&["git status", "git commit"]), "Host 要在 rapp 里提交改动"),
            ("ls && npm install", k(&["ls", "npm install"]), "Host 要在 rapp 里装依赖"),
            ("touch a b", k(&["touch"]), "Host 要在 rapp 里改 a、b"),
            ("mkdir out", k(&["mkdir"]), "Host 要在 rapp 里建 out"),
            ("cp a b", k(&["cp"]), "Host 要在 rapp 里复制 a 到 b"),
            ("mv a b c", k(&["mv"]), "Host 要在 rapp 里改 a、b 等 3 个"),
            ("echo x | tee log.txt", k(&["echo", "tee"]), "Host 要在 rapp 里改 log.txt"),
            ("frob && npm install", k(&["frob", "npm install"]), "Host 要在 rapp 里运行一条认不出的命令，先看命令再答"),
            ("echo hi && npm install", k(&["echo", "npm install"]), "Host 要在 rapp 里装依赖"),
            ("sed -e s/a/b/ -i f.txt", k(&["sed"]), "Host 要在 rapp 里改 f.txt"),
            ("curl --data-raw hi example.com", k(&["curl"]), "Host 要在 rapp 里往 example.com 发请求，请求发出去就收不回来"),
            ("sed -f script.sed -i f.txt", k(&["sed"]), "Host 要在 rapp 里改 f.txt"),
            ("sed -i s/a/b/ f.txt", k(&["sed"]), "Host 要在 rapp 里改 f.txt"),
            ("curl --request POST https://x.io/a", k(&["curl"]), "Host 要在 rapp 里往 x.io 发请求，请求发出去就收不回来"),
            ("curl --data-raw hi https://x.io/a", k(&["curl"]), "Host 要在 rapp 里往 x.io 发请求，请求发出去就收不回来"),
            ("gh pr merge 3", k(&["gh pr"]), "Host 要在 rapp 里合并 PR，合并以后要另做一次才能撤"),
        ];
        for (line, v, want) in rows {
            let got = host(line, &v);
            assert_eq!(got, want, "{line}");
            assert!(len(&got) <= MAX, "{line}");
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
    fn never_names_its_own_act() {
        for line in ["npm install && opencode --auto", "git push origin x && opencode --auto", "rm x && opencode --auto"] {
            let s = host(line, &Verdict::Never(Never::Security));
            assert_eq!(s, "Host 要在 rapp 里做一件永远要问的事，会改安全设置", "{line}");
        }
        assert_eq!(host("git push origin x && rm -rf /", &Verdict::Never(Never::Delete)), "Host 要在 rapp 里删 /，删了找不回来");
        assert_eq!(host("git push --force origin main", &Verdict::Never(Never::Delete)), "Host 要在 rapp 里把改动推到 origin，删了找不回来");
        // The act is named when the command itself is of the asked class.
        assert_eq!(host("ls && rm -rf /", &Verdict::Never(Never::Delete)), "Host 要在 rapp 里删 /，删了找不回来");
    }

    #[test]
    fn long_name_is_cut_last() {
        let name = "n".repeat(60);
        for line in ["rm -rf x", "npm install", "frob"] {
            let v = if line == "frob" { k(&["frob"]) } else if line.starts_with("rm") { k(&["rm"]) } else { k(&["npm install"]) };
            let s = headline(&Who { name: &name, host: false }, Some("rapp"), line, &v);
            assert!(len(&s) <= MAX, "{s}");
            assert!(s.contains('…'), "{s}");
        }
        let s = headline(&Who { name: &name, host: false }, Some("rapp"), "rm -rf x", &k(&["rm"]));
        assert!(s.ends_with("，删了找不回来"), "{s}");
    }

    #[test]
    fn many_files_stay_short() {
        let line = format!("rm {}", (0..60).map(|i| format!("file{i}.txt")).collect::<Vec<_>>().join(" "));
        let s = host(&line, &k(&["rm"]));
        assert_eq!(s, "Host 要在 rapp 里删文件，删了找不回来");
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
