//! `rapp res` (session-resources spec §4.2): a program in a rApp terminal hands files over to the devices that look at
//! it (`add`), what a session of this device or another has handed over (`ls`), a copy of such a file (`get`), and a
//! file sent into a session of another device (`put`), through the local service's IPC.
//! What comes back goes through `plain` before people see it; `--json` has it as it is.

use crate::ipc::{self, Gone};
use crate::out::{error_json, exit_code, Out};
use crate::say::{columns, plain};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service takes to find out whether the session is running, or to get another device's list (25 s at
/// most, each).
const CALL: Duration = Duration::from_secs(30);

/// Most files one `add` hands over: what a session's list holds. The service refuses more.
const MAX_ADD: usize = 500;

#[derive(Debug, PartialEq)]
pub enum What {
    Add { files: Vec<String> },
    /// None: the session this runs in.
    Ls { at: Option<Target> },
    Get { addr: String },
    Put { files: Vec<String>, to: Target },
}

/// A session, of this device without `device`.
#[derive(Debug, PartialEq)]
pub struct Target {
    pub device: Option<String>,
    pub term: String,
}

/// `<会话>` (it starts with `term:`) or `<设备>/<会话>`.
fn target(s: &str) -> Result<Target, String> {
    if s.starts_with("term:") {
        return Ok(Target { device: None, term: s.into() });
    }
    match s.split_once('/') {
        Some((d, t)) if !d.is_empty() && !t.is_empty() => Ok(Target { device: Some(d.into()), term: t.into() }),
        _ => Err(format!("要写成 <设备>/<会话>：{s}")),
    }
}

/// `rapp res add <文件…>`, `rapp res ls [[<设备>/]<会话>]`, `rapp res get <地址>`, `rapp res put <文件…> --to <设备>/<会话>`,
/// each with `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let json = args.iter().any(|a| a == "--json");
    let mut words: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let mut to = None;
    if let Some(i) = words.iter().position(|a| *a == "--to") {
        let value = words.get(i + 1).filter(|t| !t.starts_with("--")).ok_or("--to 后面要写 <设备>/<会话>")?;
        to = Some(value.to_string());
        words.drain(i..i + 2);
    }
    if let Some(flag) = words.iter().find(|a| a.starts_with("--")) {
        return Err(format!("不认识的选项：{flag}"));
    }
    let Some((verb, rest)) = words.split_first() else { return Err("要写 add、ls、get 或 put".into()) };
    if to.is_some() && *verb != "put" {
        return Err("不认识的选项：--to".into());
    }
    let what = match (verb.as_str(), rest) {
        ("add" | "put", []) => return Err("要写文件".into()),
        ("add", files) => What::Add { files: files.iter().map(|f| f.to_string()).collect() },
        ("ls", []) => What::Ls { at: None },
        ("ls", [t]) => What::Ls { at: Some(target(t)?) },
        ("get", []) => return Err("要写地址".into()),
        ("get", [a]) => What::Get { addr: a.to_string() },
        ("put", files) => What::Put { files: files.iter().map(|f| f.to_string()).collect(), to: target(&to.ok_or("要写 --to <设备>/<会话>")?)? },
        ("ls" | "get", [_, extra, ..]) => return Err(format!("多写了：{extra}")),
        (other, _) => return Err(format!("不认识的命令：res {other}")),
    };
    Ok((what, json))
}

/// What a line calls this device.
const HERE: &str = "本机";

/// A refusal as `(code, line)`.
fn failure(error: &str, device: &str) -> (&'static str, String) {
    // A name is set off from the Chinese behind it; 「本机」 is not.
    let who = if device == HERE { device.to_string() } else { format!("{device} ") };
    match error {
        "old version" | "unknown op" => ("unsupported", format!("{who}的版本太旧，不支持资源")),
        "not supported" => ("unsupported", format!("{who}现在不支持资源")),
        "terminal sessions are off" => ("refused", format!("{who}没有打开终端")),
        "term.json is invalid" => ("failed", format!("{who}的终端设置坏了，读不出来")),
        "the terminal worker did not answer" => ("timeout", format!("{who}的终端没有回应，等一会再试")),
        "the terminal worker closed" | "bad reply from the terminal worker" => ("failed", format!("{who}的终端没有回应，等一会再试")),
        e if e.starts_with("terminal worker unreachable") => ("failed", format!("{who}的终端没有回应，等一会再试")),
        e if e.starts_with("rapp-term ") || e.starts_with("start rapp-term") => ("failed", format!("{who}的终端没有启动，重开 rApp 再试")),
        "no id yet" => ("failed", format!("{who}还没有编号，等 rApp 启动好再试")),
        "no data here" => ("unsupported", failure("not supported", HERE).1),
        // The second is the other device's word for the same.
        "no id here" | "no device id" => ("failed", failure("no id yet", HERE).1),
        "too many" => ("usage", format!("一次最多交出 {MAX_ADD} 个文件")),
        "failed" => ("failed", "没有成功，再试一次".into()),
        "bad address" => ("usage", "地址不对，要写 rapp res ls 列出的地址".into()),
        "not handed over" => ("refused", "这个文件没有交出来".into()),
        "denied" => ("refused", "这个位置的文件不能取".into()),
        "gone" => ("gone", "这个文件已经没有了".into()),
        "needs a person" => ("refused", "要先有人在 rApp 里点开这个文件".into()),
        "busy" => ("busy", "正在取这个文件，等它取完再试".into()),
        "changed" => ("changed", "对方正在写这个文件，等它写完再取".into()),
        "broken off" => ("broken_off", "传到一半断了，再取一次会接着传".into()),
        "no space" => ("no_space", "本机的磁盘满了，腾出空间再取，会接着传".into()),
        "cannot write" => ("failed", "写不进本机的数据目录".into()),
        "bad name" => ("failed", "这个文件名在本机存不了".into()),
        "cannot read" => ("failed", format!("{who}读不了这个文件")),
        "no session" => ("no_session", "没有这个会话，或者它已经结束".into()),
        "offline" => ("offline", format!("连不上 {device}")),
        "unknown name" => ("no_device", "没有这样的设备".into()),
        "no key" => ("failed", "这台设备还没有填 key".into()),
        "password required" | "bad password" => ("refused", format!("{who}要先登录：在 rApp 里打开它，输它的密码")),
        "bad key" | "key changed" | "relay identity mismatch" => ("refused", "本机的 key 和中继对不上，在 rApp 里重新输入 key".into()),
        "not trusted" => ("refused", format!("{who}不认这台设备，看看两边的 key 是不是一样")),
        "host key mismatch" => ("refused", format!("{who}的设备密钥变了，在 rApp 里重新添加它")),
        "not available before login" => ("refused", format!("{who}还没有人登录")),
        "other user" => ("refused", format!("{who}现在是别的用户在用")),
        "no reply" => ("timeout", format!("{who}没有回应，等一会再试")),
        "bad reply" => ("failed", format!("{who}的回答看不懂")),
        e if e.starts_with("relay unreachable") => ("failed", "中继连不上".into()),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

/// Why a file was not handed over.
fn why_word(why: &str) -> &'static str {
    match why {
        "no file" => "没有这个文件",
        "not a file" => "不是文件",
        "denied" => "这个位置的文件不能交出去",
        _ => "没有成功",
    }
}

/// Why a file was not sent to `device`.
fn put_word(why: &str, device: &str) -> String {
    match why {
        "denied" => "这个位置的文件不能送".into(),
        "no file" | "not a file" => why_word(why).into(),
        "cannot read" => "这个文件读不了".into(),
        "this device" => "这个会话就在本机，直接用文件的路径就行".into(),
        "busy" => "正在送这个文件，等它送完再试".into(),
        "changed" => "这个文件正在被改写，等它写完再送".into(),
        "broken off" => "传到一半断了，再送一次会接着传".into(),
        "no answer" => "送完了，但没等到对方回话。先用 rapp res ls 看看到了没有".into(),
        "no space" => format!("{device} 的磁盘满了，腾出空间再送，会接着传"),
        "cannot write" => format!("{device} 写不进它的数据目录"),
        "not running" => NOT_RUNNING.into(),
        // This device's own service, from before the command.
        "unknown cmd" => failure("old version", HERE).1,
        e => failure(e, device).1,
    }
}

fn how_word(how: &str) -> &'static str {
    match how {
        "said" => "交出的",
        "put" => "送来的",
        "screen" => "屏幕上的",
        _ => "—",
    }
}

fn size_word(n: u64) -> String {
    let (kb, mb) = (1024.0, 1024.0 * 1024.0);
    match n as f64 {
        x if x < kb => format!("{n} 字节"),
        x if x < mb => format!("{:.1} KB", x / kb),
        x => format!("{:.1} MB", x / mb),
    }
}

/// The table of `ls`, newest last; `time` turns milliseconds into a local time.
fn table(reply: &Value, time: &dyn Fn(u64) -> String) -> String {
    let Some(items) = reply["items"].as_array().filter(|l| !l.is_empty()) else { return "这个会话还没有交出文件".into() };
    let mut rows = vec![["时间", "来源", "大小", "地址"].map(String::from).to_vec()];
    for i in items {
        let size = if i["exists"] == true { size_word(i["size"].as_u64().unwrap_or(0)) } else { "文件没了".into() };
        rows.push(vec![time(i["at"].as_u64().unwrap_or(0)), how_word(i["how"].as_str().unwrap_or("")).into(), size, plain(i["addr"].as_str().unwrap_or(""))]);
    }
    columns(&rows).trim_end().to_string()
}

/// Why the path printed is that of an older copy; `time` as in `table`.
fn old_line(reply: &Value, time: &dyn Fn(u64) -> String) -> String {
    let why = match reply["why"].as_str() {
        Some("gone") => "对方那边已经没有这个文件",
        Some("no session") => "那个终端已经结束",
        _ => "连不上对方",
    };
    format!("{why}，这是 {} 取的", time(reply["at"].as_u64().unwrap_or(0)))
}

/// The session this runs in.
fn own_term() -> Option<String> {
    std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty())
}

async fn call(out: Out, cmd: Value, who: &str) -> Value {
    checked(out, ipc::call(cmd, CALL).await, who)
}

/// A reply that is `ok`; anything else is told and ends the program.
fn checked(out: Out, reply: Result<Value, Gone>, who: &str) -> Value {
    let r = match reply {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] != true {
        let (code, line) = match r["error"].as_str().unwrap_or("") {
            // This device's own service, from before the command.
            "unknown cmd" => failure("old version", HERE),
            e => failure(e, who),
        };
        out.fail(code, &line, None);
    }
    r
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    match what {
        What::Add { files } => add(out, files).await,
        What::Ls { at } => {
            let Some(at) = at.or_else(|| own_term().map(|term| Target { device: None, term })) else {
                out.fail("usage", "不在 rApp 的终端里，要写会话", None)
            };
            let mut cmd = json!({"cmd":"res_ls","term":at.term});
            if let Some(d) = &at.device {
                cmd["device"] = json!(d);
            }
            let r = call(out, cmd, at.device.as_deref().unwrap_or(HERE)).await;
            let mut v = json!({"device": r["device"], "term": r["term"], "items": r["items"]});
            if at.device.is_some() {
                v["name"] = r["name"].clone();
            }
            out.ok(v, &table(&r, &crate::center::local_time));
        }
        What::Get { addr } => {
            let device = rapp_net::res_addr::parse(&addr).map(|(d, ..)| plain(&d)).unwrap_or_default();
            // However long the file takes: a service that is gone closes the connection.
            let r = ipc::open(json!({"cmd":"res_get","addr":addr})).await.map(|(r, ..)| r);
            let r = checked(out, r, &device);
            if r["stale"] == true {
                out.progress(&old_line(&r, &crate::center::local_time));
            }
            let path = plain(r["path"].as_str().unwrap_or(""));
            out.ok(r, &path);
        }
        What::Put { files, to } => put(out, files, to).await,
    }
}

/// `f` from here as an absolute path: the service has another working directory.
fn absolute(f: &str) -> String {
    std::path::absolute(f).map_or_else(|_| f.to_string(), |p| p.to_string_lossy().into_owned())
}

/// Sends `files` one after another and prints where each is on the other device. One that fails is told, makes the exit
/// code 1 and does not stop the rest.
async fn put(out: Out, files: Vec<String>, to: Target) {
    let (mut sent, mut failed) = (Vec::new(), Vec::new());
    for f in files {
        let file = absolute(&f);
        let r = match &to.device {
            // However long the file takes, as for `get`.
            Some(d) => ipc::open(json!({"cmd":"res_put","to":format!("{d}/{}", to.term),"file":file})).await.map_or_else(|Gone| json!({"error":"not running"}), |(r, ..)| r),
            None => json!({"error":"this device"}),
        };
        if r["ok"] == true {
            if !out.json {
                println!("{}", plain(r["path"].as_str().unwrap_or("")));
            }
            sent.push(json!({"file": file, "path": r["path"], "addr": r["addr"]}));
        } else {
            let why = r["error"].as_str().unwrap_or("failed");
            out.progress(&format!("{}：{}", plain(&f), put_word(why, to.device.as_deref().unwrap_or(HERE))));
            failed.push(json!({"file": file, "why": why}));
        }
    }
    let code = if failed.is_empty() { 0 } else { exit_code("not_sent") };
    if out.json {
        let mut v = if failed.is_empty() { json!({"ok": true}) } else { error_json("not_sent", &format!("有 {} 个文件没有送到", failed.len()), None) };
        (v["sent"], v["failed"]) = (json!(sent), json!(failed));
        println!("{v}");
    }
    std::process::exit(code);
}

/// Hands over `files` and, as far as there is room, what they refer to. A named file that was skipped is told and makes
/// the exit code 1; a skipped reference is nobody's mistake.
async fn add(out: Out, files: Vec<String>) {
    let Some(term) = own_term() else { out.fail("usage", "只能在 rApp 的终端里用", None) };
    // (as typed, absolute), each file once.
    let mut named: Vec<(String, String)> = Vec::new();
    for f in files {
        let abs = absolute(&f);
        if !named.iter().any(|(_, a)| *a == abs) {
            named.push((f, abs));
        }
    }
    if named.len() > MAX_ADD {
        let (code, line) = failure("too many", HERE);
        out.fail(code, &line, None);
    }
    let own: HashSet<PathBuf> = named.iter().filter_map(|(_, a)| std::fs::canonicalize(a).ok()).collect();
    let (mut seen, mut paths, room) = (own.clone(), Vec::new(), MAX_ADD - named.len());
    for (_, abs) in &named {
        if paths.len() >= room {
            break;
        }
        // An address is text: a name that is not UTF-8 cannot have one.
        paths.extend(refs(Path::new(abs)).into_iter().filter(|r| seen.insert(r.clone())).filter_map(|r| r.into_os_string().into_string().ok()));
    }
    paths.truncate(room);
    // Last, so they are the newest on the list: the references go before them when it is full.
    paths.extend(named.iter().map(|(_, a)| a.clone()));
    let r = call(out, json!({"cmd":"res_add","term":term,"paths":paths}), HERE).await;
    let typed = |s: &Value| named.iter().find(|(_, a)| s["path"] == a.as_str()).map(|(f, _)| f);
    let skipped: Vec<&Value> = r["skipped"].as_array().into_iter().flatten().filter(|s| typed(s).is_some()).collect();
    // Told the other way round: the named files first.
    let mut added: Vec<&Value> = r["added"].as_array().into_iter().flatten().collect();
    added.sort_by_key(|a| !a["path"].as_str().is_some_and(|p| own.contains(Path::new(p))));
    if out.json {
        let mut v = if skipped.is_empty() { json!({"ok": true}) } else { error_json("skipped", &format!("有 {} 个文件没有交出去", skipped.len()), None) };
        (v["added"], v["skipped"]) = (json!(added), json!(skipped));
        println!("{v}");
    } else {
        for a in added {
            println!("{}", plain(a["addr"].as_str().unwrap_or("")));
        }
        for s in &skipped {
            eprintln!("{}：{}", typed(s).map(|f| plain(f)).unwrap_or_default(), why_word(s["why"].as_str().unwrap_or("")));
        }
    }
    std::process::exit(if skipped.is_empty() { 0 } else { exit_code("skipped") });
}

/// Most files `refs` gives.
const MAX_REFS: usize = 200;
/// A file longer than this is not looked through.
const MAX_SCAN: u64 = 16 << 20;
/// Longest reference looked at, in characters.
const MAX_REF: usize = 4096;

/// The regular files a `.md` or `.html` refers to that are, links followed, in its directory or below: canonical,
/// in the order they are named, at most `MAX_REFS`. Known are `](path)`, `src="path"` and `href="path"`.
pub fn refs(file: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let known = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("html"));
    // Only a regular file is opened: a pipe would never end.
    let Some(file) = std::fs::canonicalize(file).ok().filter(|f| known && std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() <= MAX_SCAN)) else { return out };
    let (Some(dir), Ok(bytes)) = (file.parent(), std::fs::read(&file)) else { return out };
    let text = String::from_utf8_lossy(&bytes);
    let mut seen = HashSet::new();
    for (i, open) in text.match_indices(['(', '"']) {
        let (head, rest) = text.split_at(i + open.len());
        let raw = if head.ends_with("](") {
            markdown_target(rest)
        } else if head.ends_with("src=\"") || head.ends_with("href=\"") {
            until(rest, |c| c == '"')
        } else {
            continue;
        };
        let Some(path) = raw.filter(|r| seen.insert(*r)).and_then(relative) else { continue };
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

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        assert_eq!(p("add a.md b.md --json"), Ok((What::Add { files: vec!["a.md".into(), "b.md".into()] }, true)));
        assert_eq!(p("add"), Err("要写文件".into()));
        assert_eq!(p("ls"), Ok((What::Ls { at: None }, false)));
        let ls = |device: Option<&str>, term: &str| Ok((What::Ls { at: Some(Target { device: device.map(String::from), term: term.into() }) }, false));
        assert_eq!(p("ls term:pty:a/b"), ls(None, "term:pty:a/b"));
        assert_eq!(p("ls mini/term:pty:a/b"), ls(Some("mini"), "term:pty:a/b"));
        for bad in ["mini", "mini/", "/term:pty:a"] {
            assert_eq!(p(&format!("ls {bad}")), Err(format!("要写成 <设备>/<会话>：{bad}")));
        }
        assert_eq!(p("ls term:pty:a x"), Err("多写了：x".into()));
        assert_eq!(p("get rapp://1/t/a --json"), Ok((What::Get { addr: "rapp://1/t/a".into() }, true)));
        assert_eq!(p("get"), Err("要写地址".into()));
        assert_eq!(p("get a b"), Err("多写了：b".into()));
        let put = |files: &[&str], device: Option<&str>| {
            Ok((What::Put { files: files.iter().map(|f| f.to_string()).collect(), to: Target { device: device.map(String::from), term: "term:pty:a/b".into() } }, true))
        };
        for s in ["put a b --to mini/term:pty:a/b --json", "put --json --to mini/term:pty:a/b a b", "put a --to mini/term:pty:a/b --json b"] {
            assert_eq!(p(s), put(&["a", "b"], Some("mini")), "{s}");
        }
        assert_eq!(p("put a --to term:pty:a/b --json"), put(&["a"], None));
        assert_eq!(p("put --to mini/t"), Err("要写文件".into()));
        assert_eq!(p("put a"), Err("要写 --to <设备>/<会话>".into()));
        assert_eq!(p("put a --to"), Err("--to 后面要写 <设备>/<会话>".into()));
        assert_eq!(p("put a --to --json"), Err("--to 后面要写 <设备>/<会话>".into()));
        assert_eq!(p("put a --to mini"), Err("要写成 <设备>/<会话>：mini".into()));
        assert_eq!(p("add a --to mini/t"), Err("不认识的选项：--to".into()));
        assert_eq!(p(""), Err("要写 add、ls、get 或 put".into()));
        assert_eq!(p("rm x"), Err("不认识的命令：res rm".into()));
        assert_eq!(p("add --bad"), Err("不认识的选项：--bad".into()));
    }

    #[test]
    fn the_table_is_readable() {
        let r = json!({"items":[
            {"addr":"rapp://1/t/a.md","how":"said","at":1,"size":12,"exists":true},
            {"addr":"rapp://1/t/\u{1b}b.md","how":"put","at":2,"size":1536,"exists":true},
            {"addr":"rapp://1/t/c.md","how":"screen","at":3,"size":null,"exists":false},
        ]});
        assert_eq!(
            table(&r, &|ms| format!("T{ms}")),
            "时间  来源      大小      地址\nT1    交出的    12 字节   rapp://1/t/a.md\nT2    送来的    1.5 KB    rapp://1/t/b.md\nT3    屏幕上的  文件没了  rapp://1/t/c.md"
        );
        assert_eq!(size_word(5 << 20), "5.0 MB");
        assert_eq!(table(&json!({"items":[]}), &|_| String::new()), "这个会话还没有交出文件");
    }

    #[test]
    fn refusals_have_their_exit_codes() {
        for (e, code) in [("old version", 5), ("not supported", 5), ("offline", 4), ("unknown name", 4), ("no session", 1), ("x", 1)] {
            assert_eq!(exit_code(failure(e, "mini").0), code, "{e}");
        }
    }

    #[test]
    fn known_refusals_are_told_in_the_users_words() {
        for (e, line) in [
            ("term.json is invalid", "小屋 的终端设置坏了，读不出来"),
            ("no id yet", "小屋 还没有编号，等 rApp 启动好再试"),
            ("no id here", "本机还没有编号，等 rApp 启动好再试"),
            ("no data here", "本机现在不支持资源"),
            ("not supported", "小屋 现在不支持资源"),
            ("offline", "连不上 小屋"),
            ("bad key", "本机的 key 和中继对不上，在 rApp 里重新输入 key"),
            ("the terminal worker did not answer", "小屋 的终端没有回应，等一会再试"),
            ("the terminal worker closed", "小屋 的终端没有回应，等一会再试"),
            ("terminal worker unreachable: Connection refused (os error 61)", "小屋 的终端没有回应，等一会再试"),
            ("bad reply from the terminal worker", "小屋 的终端没有回应，等一会再试"),
            ("rapp-term not found", "小屋 的终端没有启动，重开 rApp 再试"),
            ("rapp-term did not start", "小屋 的终端没有启动，重开 rApp 再试"),
            ("start rapp-term: Permission denied (os error 13)", "小屋 的终端没有启动，重开 rApp 再试"),
            ("no key", "这台设备还没有填 key"),
            ("password required", "小屋 要先登录：在 rApp 里打开它，输它的密码"),
            ("not trusted", "小屋 不认这台设备，看看两边的 key 是不是一样"),
            ("host key mismatch", "小屋 的设备密钥变了，在 rApp 里重新添加它"),
            ("not available before login", "小屋 还没有人登录"),
            ("other user", "小屋 现在是别的用户在用"),
            ("no reply", "小屋 没有回应，等一会再试"),
            ("bad reply", "小屋 的回答看不懂"),
            ("relay unreachable: timed out", "中继连不上"),
            ("too many", "一次最多交出 500 个文件"),
            ("bad address", "地址不对，要写 rapp res ls 列出的地址"),
            ("not handed over", "这个文件没有交出来"),
            ("denied", "这个位置的文件不能取"),
            ("gone", "这个文件已经没有了"),
            ("needs a person", "要先有人在 rApp 里点开这个文件"),
            ("busy", "正在取这个文件，等它取完再试"),
            ("changed", "对方正在写这个文件，等它写完再取"),
            ("broken off", "传到一半断了，再取一次会接着传"),
            ("no space", "本机的磁盘满了，腾出空间再取，会接着传"),
            ("cannot write", "写不进本机的数据目录"),
            ("bad name", "这个文件名在本机存不了"),
            ("cannot read", "小屋 读不了这个文件"),
            ("failed", "没有成功，再试一次"),
        ] {
            assert_eq!(failure(e, "小屋").1, line, "{e}");
        }
        for (e, line) in [("old version", "本机的版本太旧，不支持资源"), ("not supported", "本机现在不支持资源"), ("terminal sessions are off", "本机没有打开终端"), ("cannot read", "本机读不了这个文件")] {
            assert_eq!(failure(e, HERE).1, line, "{e}");
        }
        assert_eq!(failure("odd\u{1b}[31m", "小屋").1, "没有成功：odd[31m");
    }

    #[test]
    fn why_a_file_was_not_sent_is_told_in_the_users_words() {
        for (e, line) in [
            ("no file", "没有这个文件"),
            ("not a file", "不是文件"),
            ("denied", "这个位置的文件不能送"),
            ("cannot read", "这个文件读不了"),
            ("this device", "这个会话就在本机，直接用文件的路径就行"),
            ("busy", "正在送这个文件，等它送完再试"),
            ("changed", "这个文件正在被改写，等它写完再送"),
            ("broken off", "传到一半断了，再送一次会接着传"),
            ("no answer", "送完了，但没等到对方回话。先用 rapp res ls 看看到了没有"),
            ("no id here", "本机还没有编号，等 rApp 启动好再试"),
            ("no data here", "本机现在不支持资源"),
            ("no space", "小屋 的磁盘满了，腾出空间再送，会接着传"),
            ("cannot write", "小屋 写不进它的数据目录"),
            ("no device id", "本机还没有编号，等 rApp 启动好再试"),
            ("unknown op", "小屋 的版本太旧，不支持资源"),
            ("unknown cmd", "本机的版本太旧，不支持资源"),
            ("not running", "本机的 rApp 服务没有在运行"),
            ("offline", "连不上 小屋"),
            ("no session", "没有这个会话，或者它已经结束"),
        ] {
            assert_eq!(put_word(e, "小屋"), line, "{e}");
        }
    }

    #[test]
    fn an_old_copy_is_told_with_its_reason() {
        let line = |why: &str| old_line(&json!({"why": why, "at": 5}), &|ms| format!("<{ms}>"));
        assert_eq!(line("offline"), "连不上对方，这是 <5> 取的");
        assert_eq!(line("gone"), "对方那边已经没有这个文件，这是 <5> 取的");
        assert_eq!(line("no session"), "那个终端已经结束，这是 <5> 取的");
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
