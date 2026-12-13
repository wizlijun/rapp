//! `rapp res` (session-resources spec §4.2): a program in a rApp terminal hands files over to the devices that look at
//! it (`add`), what a session of this device or another has handed over (`ls`), a copy of such a file (`get`), and a
//! file sent into a session of another device (`put`), through the local service's IPC. `card` and `toc`: `res_beside`.
//! What comes back goes through `plain` before people see it; `--json` has it as it is.

use crate::ipc::{self, Gone};
use crate::out::{error_json, exit_code, Out};
use crate::res_beside::{self, Kind};
use crate::say::{columns, plain};
use rapp_conn::res::refs::refs;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service takes to find out whether the session is running, or to get another device's list (25 s at
/// most, each).
pub(crate) const CALL: Duration = Duration::from_secs(30);

/// Most files one `add` hands over: what a session's list holds. The service refuses more.
const MAX_ADD: usize = 500;

#[derive(Debug, PartialEq)]
pub enum What {
    Add { files: Vec<String> },
    /// `card` and `toc`: what stdin says about `file`.
    Beside { kind: Kind, file: String },
    /// None: the session this runs in.
    Ls { at: Option<Target> },
    Get { addr: String },
    Put { files: Vec<String>, to: Target },
    Link { file: String },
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

/// `rapp res add <文件…>`, `rapp res card <文件>`, `rapp res toc <文件>`, `rapp res ls [[<设备>/]<会话>]`, `rapp res get <地址>`,
/// `rapp res put <文件…> --to <设备>/<会话>`, each with `--json`.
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
    let Some((verb, rest)) = words.split_first() else { return Err("要写 add、card、toc、ls、get、put 或 link".into()) };
    if to.is_some() && *verb != "put" {
        return Err("不认识的选项：--to".into());
    }
    let what = match (verb.as_str(), rest) {
        ("add" | "card" | "toc" | "put" | "link", []) => return Err("要写文件".into()),
        ("add", files) => What::Add { files: files.iter().map(|f| f.to_string()).collect() },
        ("card", [f]) => What::Beside { kind: Kind::Card, file: f.to_string() },
        ("toc", [f]) => What::Beside { kind: Kind::Toc, file: f.to_string() },
        ("link", [f]) => What::Link { file: f.to_string() },
        ("ls", []) => What::Ls { at: None },
        ("ls", [t]) => What::Ls { at: Some(target(t)?) },
        ("get", []) => return Err("要写地址".into()),
        ("get", [a]) => What::Get { addr: a.to_string() },
        ("put", files) => What::Put { files: files.iter().map(|f| f.to_string()).collect(), to: target(&to.ok_or("要写 --to <设备>/<会话>")?)? },
        ("card" | "toc" | "ls" | "get" | "link", [_, extra, ..]) => return Err(format!("多写了：{extra}")),
        (other, _) => return Err(format!("不认识的命令：res {other}")),
    };
    Ok((what, json))
}

/// What a line calls this device.
pub(crate) const HERE: &str = "本机";

/// A refusal as `(code, line)`.
pub(crate) fn failure(error: &str, device: &str) -> (&'static str, String) {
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
        "password required" | "bad password" => ("refused", format!("{who}还没在本机登录过：在 rApp 里点开它，输一次它的设备密码（不是开机密码）")),
        "public device" => ("refused", format!("{who}是公共电脑，不让别的设备连进来")),
        "bad key" | "key changed" | "relay identity mismatch" => ("refused", "本机的 key 和中继对不上，在 rApp 里重新输入 key".into()),
        "not trusted" => ("refused", format!("{who}不认这台设备，看看两边的 key 是不是一样")),
        "host key mismatch" => ("refused", format!("{who}的设备密钥变了，在 rApp 里重新添加它")),
        "not available before login" => ("refused", format!("{who}还没登录")),
        "other user" => ("refused", format!("{who}现在是别的用户在用")),
        "no reply" => ("timeout", format!("{who}没有回应，等一会再试")),
        "bad reply" => ("failed", format!("{who}的回答看不懂")),
        e if e.starts_with("relay unreachable") => ("failed", "中继连不上".into()),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

/// Why a file was not handed over.
pub(crate) fn why_word(why: &str) -> &'static str {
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
        let size = match (i["dir"] == true, i["exists"] == true) {
            (true, true) => "文件夹".into(),
            (true, false) => "文件夹没了".into(),
            (false, true) => size_word(i["size"].as_u64().unwrap_or(0)),
            (false, false) => "文件没了".into(),
        };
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
pub(crate) fn own_term() -> Option<String> {
    std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty())
}

pub(crate) async fn call(out: Out, cmd: Value, who: &str) -> Value {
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
        What::Beside { kind, file } => res_beside::run(out, kind, file).await,
        What::Ls { at } => {
            let Some(at) = at.or_else(|| own_term().map(|term| Target { device: None, term })) else {
                out.fail("usage", "不在 rApp 的终端里，要写会话", None)
            };
            let mut cmd = json!({"cmd":"res_ls","term":at.term,"dirs":true});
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
        What::Link { file } => link(out, file).await,
    }
}

const NO_SETTINGS: &str = "先在 rApp 的中心服务设置里填分享外链";
/// A link may take long: the service gives up after 280 s, this after 300.
const LINK_CALL: Duration = Duration::from_secs(300);

/// The 分享外链 settings the center document `share-link` holds, as the service takes them: base and key not empty,
/// days one of 0 (永久), 7, 30, 90.
pub(crate) fn settings_of(doc: &Value) -> Option<Value> {
    let text = |k: &str| doc[k].as_str().filter(|s| !s.is_empty());
    let days = doc["days"].as_u64().filter(|d| [0, 7, 30, 90].contains(d))?;
    Some(json!({"base": text("base")?, "key": text("key")?, "days": days}))
}

/// What is printed for a link: its address and, when it expires, in how many days.
fn link_lines(r: &Value, days: u64) -> String {
    let url = plain(r["url"].as_str().unwrap_or(""));
    if r["expires_at"].is_null() || days == 0 {
        url
    } else {
        format!("{url}\n{days} 天后失效")
    }
}

/// Why a link was not made, when it is about the link; `name` is the file that is too big.
fn link_word(error: &str, name: Option<&str>) -> Option<(&'static str, String)> {
    Some(match error {
        "unsupported kind" => ("unsupported", "这种文件还不能生成链接".into()),
        "too big" => {
            // A name is set off from the Chinese behind it; 「这个文件」 is not.
            let who = name.map(plain).filter(|n| !n.is_empty()).map_or_else(|| "这个文件".to_string(), |n| format!("{n} "));
            ("failed", format!("{who}太大了：网页最多 25 MB，图片和视频最多 50 MB"))
        }
        "bad key" => ("refused", "分享外链的密钥不对，在中心服务设置里改".into()),
        "unknown op" | "old version" => ("unsupported", "对方的 rApp 要升级才能生成外链".into()),
        "not a worker" => ("usage", "分享外链的服务地址不对，在中心服务设置里改".into()),
        "no worker" => ("offline", "连不上分享外链的服务".into()),
        "worker failed" => ("failed", "分享外链的服务出错了，等一会再试".into()),
        "bad settings" => ("usage", "分享外链的设置不对，在中心服务设置里改".into()),
        // The app's words for the same (open_file.dart).
        "not handed over" | "needs a person" => ("refused", "这个文件不在清单里了，等一下再点".into()),
        "gone" => ("gone", "文件已经不在了".into()),
        "denied" => ("refused", "这个位置的文件不能取".into()),
        "offline" => ("offline", "连不上对方".into()),
        "no session" => ("no_session", "那个终端已经结束".into()),
        _ => return None,
    })
}

/// `rapp res link <文件>`: the file as a link, with the settings of the center service.
async fn link(out: Out, file: String) {
    let url = match crate::center::url().await {
        Ok(u) => u,
        Err(crate::center::Why::NoService) => out.fail("not_running", NOT_RUNNING, None),
        Err(crate::center::Why::NoCenter | crate::center::Why::TooOld) => out.fail("usage", NO_SETTINGS, None),
        Err(e) => out.fail("failed", &e.to_string(), None),
    };
    let settings = match crate::center::get_doc(&url, "share-link").await {
        Ok((_, doc)) => settings_of(&doc),
        Err(crate::center::Why::TooOld) => None,
        Err(e) => out.fail("failed", &e.to_string(), None),
    };
    let Some(settings) = settings else { out.fail("usage", NO_SETTINGS, None) };
    let days = settings["days"].as_u64().unwrap_or(0);
    let mut cmd = json!({"cmd":"res_link","path":absolute(&file)});
    cmd.as_object_mut().unwrap().extend(settings.as_object().unwrap().clone());
    let r = match ipc::call(cmd, LINK_CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] != true {
        let e = r["error"].as_str().unwrap_or("");
        let (code, line) = match link_word(e, r["name"].as_str()) {
            Some(w) => w,
            // This device's own service, from before the command.
            None if e == "unknown cmd" => failure("old version", HERE),
            None => failure(e, HERE),
        };
        out.fail(code, &line, None);
    }
    let v = json!({"url": r["url"], "expires_at": r["expires_at"], "updated": r["updated"]});
    out.ok(v, &link_lines(&r, days))
}

/// `f` from here as an absolute path: the service has another working directory.
pub(crate) fn absolute(f: &str) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        assert_eq!(p("add a.md b.md --json"), Ok((What::Add { files: vec!["a.md".into(), "b.md".into()] }, true)));
        assert_eq!(p("add"), Err("要写文件".into()));
        for (verb, kind) in [("card", Kind::Card), ("toc", Kind::Toc)] {
            assert_eq!(p(&format!("{verb} a.md --json")), Ok((What::Beside { kind, file: "a.md".into() }, true)));
            assert_eq!(p(verb), Err("要写文件".into()));
            assert_eq!(p(&format!("{verb} a.md b.md")), Err("多写了：b.md".into()));
        }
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
        assert_eq!(p(""), Err("要写 add、card、toc、ls、get、put 或 link".into()));
        assert_eq!(p("rm x"), Err("不认识的命令：res rm".into()));
        assert_eq!(p("add --bad"), Err("不认识的选项：--bad".into()));
    }

    #[test]
    fn link_parses() {
        assert_eq!(p("link a.md"), Ok((What::Link { file: "a.md".into() }, false)));
        assert_eq!(p("link a.md --json"), Ok((What::Link { file: "a.md".into() }, true)));
        assert_eq!(p("link"), Err("要写文件".into()));
        assert_eq!(p("link a b"), Err("多写了：b".into()));
    }

    #[test]
    fn settings_come_from_the_center_document() {
        let doc = json!({"base":"https://s","key":"k","days":30,"set":1});
        assert_eq!(settings_of(&doc), Some(json!({"base":"https://s","key":"k","days":30})));
        for no in [json!(null), json!({}), json!({"base":"","key":"k","days":30}), json!({"base":"https://s","key":"k","days":5})] {
            assert_eq!(settings_of(&no), None, "{no}");
        }
    }

    #[test]
    fn what_is_printed() {
        assert_eq!(link_lines(&json!({"ok":true,"url":"https://s/x","expires_at":1}), 30), "https://s/x\n30 天后失效");
        assert_eq!(link_lines(&json!({"ok":true,"url":"https://s/x","expires_at":null}), 0), "https://s/x");
        assert_eq!(link_word("unsupported kind", None).unwrap().1, "这种文件还不能生成链接");
        assert_eq!(link_word("too big", Some("a.png")).unwrap().1, "a.png 太大了：网页最多 25 MB，图片和视频最多 50 MB");
        assert_eq!(link_word("bad key", None).unwrap().1, "分享外链的密钥不对，在中心服务设置里改");
        assert_eq!(link_word("unknown op", None).unwrap().1, "对方的 rApp 要升级才能生成外链");
        assert_eq!(link_word("old version", None).unwrap().1, "对方的 rApp 要升级才能生成外链");
        for name in [None, Some("")] {
            assert_eq!(link_word("too big", name).unwrap().1, "这个文件太大了：网页最多 25 MB，图片和视频最多 50 MB");
        }
        for (e, code, line) in [
            ("not a worker", "usage", "分享外链的服务地址不对，在中心服务设置里改"),
            ("no worker", "offline", "连不上分享外链的服务"),
            ("worker failed", "failed", "分享外链的服务出错了，等一会再试"),
            ("bad settings", "usage", "分享外链的设置不对，在中心服务设置里改"),
            ("not handed over", "refused", "这个文件不在清单里了，等一下再点"),
            ("needs a person", "refused", "这个文件不在清单里了，等一下再点"),
            ("gone", "gone", "文件已经不在了"),
            ("denied", "refused", "这个位置的文件不能取"),
            ("offline", "offline", "连不上对方"),
            ("no session", "no_session", "那个终端已经结束"),
        ] {
            assert_eq!(link_word(e, None), Some((code, line.to_string())), "{e}");
        }
        assert!(link_word("zzz", None).is_none());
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
        let r = json!({"items":[
            {"addr":"rapp://1/t/docs","how":"screen","at":1,"size":null,"exists":true,"dir":true},
            {"addr":"rapp://1/t/out","how":"said","at":2,"size":null,"exists":false,"dir":true},
        ]});
        assert_eq!(
            table(&r, &|ms| format!("T{ms}")),
            "时间  来源      大小        地址\nT1    屏幕上的  文件夹      rapp://1/t/docs\nT2    交出的    文件夹没了  rapp://1/t/out"
        );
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
            ("password required", "小屋 还没在本机登录过：在 rApp 里点开它，输一次它的设备密码（不是开机密码）"),
            ("public device", "小屋 是公共电脑，不让别的设备连进来"),
            ("not trusted", "小屋 不认这台设备，看看两边的 key 是不是一样"),
            ("host key mismatch", "小屋 的设备密钥变了，在 rApp 里重新添加它"),
            ("not available before login", "小屋 还没登录"),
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
}
