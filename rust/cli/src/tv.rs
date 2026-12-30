//! `rapp tv ls|show|meeting|add|rm|now` (rapp-tv spec 2026-12-30): what goes on the round table's TV. All of it is the
//! service's (`tv_*` of the IPC): here only what the words mean (an address, a channel, a file, R3.1), a file handed over
//! first (`res_add`, R4.2), and the lines people read. No address goes out with its query (A4) but `now --json`'s.

use crate::ipc::{self, Gone};
use crate::say::plain;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Longer than the service takes for the center service (10 s each way, twice) and a share table of another device.
const CALL: Duration = Duration::from_secs(40);
/// `now --fetch` waits 60 s for a file.
const NOW_CALL: Duration = Duration::from_secs(70);
/// `--for` (R3.3).
const FOR_MIN: u64 = 5;
const FOR_MAX: u64 = 86_400;
/// The longest `--title`, in characters.
const TITLE_MAX: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum As {
    Page,
    Video,
    Image,
}

impl As {
    fn parse(s: &str) -> Option<As> {
        match s {
            "page" => Some(As::Page),
            "video" => Some(As::Video),
            "image" => Some(As::Image),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            As::Page => "page",
            As::Video => "video",
            As::Image => "image",
        }
    }
}

/// How long a switch stays on (R3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Len {
    Default,
    For(u64),
    Stay,
}

#[derive(Debug, PartialEq)]
pub enum What {
    Ls,
    Show { arg: String, title: Option<String>, len: Len, as_: Option<As>, owner: bool },
    Meeting { if_seq: Option<u64>, owner: bool },
    Add { name: String, arg: String, as_: Option<As> },
    Rm { name: String },
    Now { fetch: bool },
}

/// The words after `rapp tv`, and `--json`.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (mut json, mut words) = (false, Vec::new());
    let (mut title, mut for_s, mut stay, mut as_, mut owner, mut if_seq, mut fetch) = (None, None, false, None, false, None, false);
    let mut seen: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| it.next().filter(|v| !v.starts_with("--")).cloned().ok_or(format!("{a} 后面要写{what}"));
        match a.as_str() {
            "--json" => json = true,
            "--title" => {
                let t = value("标题")?;
                if t.chars().count() > TITLE_MAX {
                    return Err(format!("--title 最多 {TITLE_MAX} 个字"));
                }
                title = Some(t);
            }
            "--for" => {
                let n = value("秒数")?;
                for_s = Some(n.parse::<u64>().ok().filter(|s| (FOR_MIN..=FOR_MAX).contains(s)).ok_or(format!("--for 要在 {FOR_MIN} 到 {FOR_MAX} 秒之间"))?);
            }
            "--stay" => stay = true,
            "--as" => as_ = Some(As::parse(&value("page、video 或 image")?).ok_or("--as 只能是 page、video、image")?),
            "--owner" => owner = true,
            "--if-seq" => if_seq = Some(value("号")?.parse::<u64>().map_err(|_| "--if-seq 后面要写号".to_string())?),
            "--fetch" => fetch = true,
            o if o.starts_with("--") => return Err(format!("不认识的选项：{o}")),
            _ => words.push(a.clone()),
        }
        if a.starts_with("--") && a != "--json" {
            seen.push(a.as_str());
        }
    }
    if for_s.is_some() && stay {
        return Err("--for 和 --stay 只能写一个".into());
    }
    let (verb, rest) = match words.split_first() {
        None => ("ls", &[][..]),
        Some((v, r)) => (v.as_str(), r),
    };
    let allowed: &[&str] = match verb {
        "show" => &["--title", "--for", "--stay", "--as", "--owner"],
        "meeting" => &["--if-seq", "--owner"],
        "add" => &["--as"],
        "now" => &["--fetch"],
        _ => &[],
    };
    if let Some(o) = seen.iter().find(|o| !allowed.contains(o)) {
        return Err(format!("不认识的选项：{o}"));
    }
    let extra = |r: &[String], n: usize| r.get(n).map(|x| format!("多写了：{x}"));
    let what = match verb {
        "ls" => match rest.first() {
            None => What::Ls,
            Some(x) => return Err(format!("多写了：{x}")),
        },
        "show" => match rest {
            [] => return Err("要写台的名字、文件或网址".into()),
            [arg] => {
                let len = match (for_s, stay) {
                    (Some(s), _) => Len::For(s),
                    (_, true) => Len::Stay,
                    _ => Len::Default,
                };
                What::Show { arg: arg.clone(), title, len, as_, owner }
            }
            r => return Err(extra(r, 1).unwrap_or_default()),
        },
        "meeting" => match rest.first() {
            None => What::Meeting { if_seq, owner },
            Some(x) => return Err(format!("多写了：{x}")),
        },
        "add" => match rest {
            [name, arg] => What::Add { name: name.clone(), arg: arg.clone(), as_ },
            [_, _, x, ..] => return Err(format!("多写了：{x}")),
            _ => return Err("要写名字和文件或网址：rapp tv add <名字> <文件或网址>".into()),
        },
        "rm" => match rest {
            [name] => What::Rm { name: name.clone() },
            [] => return Err("要写台的名字".into()),
            r => return Err(extra(r, 1).unwrap_or_default()),
        },
        "now" => match rest.first() {
            None => What::Now { fetch },
            Some(x) => return Err(format!("多写了：{x}")),
        },
        other => return Err(format!("不认识的命令：tv {other}")),
    };
    Ok((what, json))
}

/// What an argument of `show` is (R3.1), in this order: an address, an address of another kind, a channel, a file.
#[derive(Debug, PartialEq)]
pub enum Arg {
    Url(String),
    Scheme(String),
    Channel(String),
    File(PathBuf),
}

/// The scheme of `s` when it starts with `<scheme>://`.
fn scheme_of(s: &str) -> Option<&str> {
    let (scheme, _) = s.split_once("://")?;
    let mut c = scheme.chars();
    (c.next().is_some_and(|f| f.is_ascii_alphabetic()) && c.all(|x| x.is_ascii_alphanumeric() || "+-.".contains(x))).then_some(scheme)
}

pub fn classify(arg: &str, channels: &[String], cwd: &Path) -> Arg {
    match scheme_of(arg) {
        Some(s) if s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https") => return Arg::Url(arg.into()),
        Some(s) => return Arg::Scheme(s.to_ascii_lowercase()),
        None => {}
    }
    if channels.iter().any(|c| c == arg) {
        return Arg::Channel(arg.into());
    }
    Arg::File(cwd.join(arg))
}

/// Why a source is not taken: an error code and the line (spec §9).
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub code: &'static str,
    pub line: String,
}

fn refusal(code: &'static str, line: String) -> Refusal {
    Refusal { code, line }
}

pub fn e_scheme(s: &str) -> Refusal {
    refusal("scheme", format!("电视放不了 {s}:// 的地址。先在这台机器上把它转成网页能放的地址（http://localhost:端口/…），再放。"))
}

fn e_http_other() -> Refusal {
    refusal("http_other", "电视放不了这个地址：不加密的地址只收本机的（http://localhost:端口/…）。别的机器上的画面，先在这台机器上转一道。".into())
}

/// The kind a path's end says it is (R4.4).
fn guess_as(path: &str) -> As {
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let ext = path.rsplit('/').next().and_then(|n| n.rsplit_once('.')).map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "m3u8" | "mp4" | "mov" | "m4v" => As::Video,
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "mjpg" | "mjpeg" => As::Image,
        _ => As::Page,
    }
}

/// An address as it is sent (§4.2): this device's port (`local`), or an `https` address as it is; and how it is told
/// (`本机 8080 端口`, or its host).
pub fn url_src(url: &str, as_: Option<As>) -> Result<(Value, String), Refusal> {
    let (scheme, rest) = url.split_once("://").ok_or_else(|| e_scheme(url))?;
    let scheme = scheme.to_ascii_lowercase();
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(cut);
    if authority.contains('@') {
        return Err(refusal("credentials", "电视不收带用户名和密码的地址（…@）。不要把带密码的页面放上去。".into()));
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((h, p)) => (format!("[{h}]"), p.strip_prefix(':')),
            None => return Err(e_http_other()),
        },
        None => match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (authority.to_string(), None),
        },
    };
    let host = host.to_ascii_lowercase();
    if host.is_empty() {
        return Err(e_http_other());
    }
    let port: u16 = match port {
        None | Some("") => if scheme == "https" { 443 } else { 80 },
        Some(p) => p.parse().map_err(|_| e_http_other())?,
    };
    let as_ = as_.unwrap_or_else(|| guess_as(path));
    let path = if path.starts_with('/') || path.is_empty() { path.to_string() } else { format!("/{path}") };
    let path = if path.is_empty() { "/".to_string() } else { path };
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
        let src = json!({"kind": "web", "as": as_.as_str(), "local": true, "port": port, "proto": scheme, "path": path});
        return Ok((src, format!("本机 {port} 端口")));
    }
    if scheme != "https" {
        return Err(e_http_other());
    }
    Ok((json!({"kind": "web", "as": as_.as_str(), "url": url}), host))
}

/// The kind of a file the TV takes (R4.1): `image` or `video`.
pub fn file_kind(p: &Path) -> Option<&'static str> {
    let name = p.file_name()?.to_str()?;
    if name.to_ascii_lowercase().ends_with(".gif") && name.len() > 4 {
        return Some("image");
    }
    rapp_conn::res::preview::kind_of(name).map(|k| k.as_str())
}

const E_FILE_KIND: &str = "电视放不了这种文件。照片：png jpg jpeg webp bmp heic gif；视频：mp4 mov m4v。";
const E_NOT_IN_TERM: &str = "放文件要在 rApp 的终端里运行。网址不受这个限制。";
const E_NO_CENTER: &str = "没有中心服务，电视用不了。运行 rapp center 看一下。";
const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
const OLD_SERVICE: &str = "本机的 rApp 服务太旧，还没有电视；先升级";
/// `--owner` where the owner's token is not to be had, or was refused (R3.5): as `rapp chat say --owner`.
const OWNER_LINE: &str =
    "没切 · --owner 只给东家本人在自己的圆桌窗口里用，这里拿不到 rApp 的东家凭据（Host、小弟和它们开的程序都拿不到）";

/// A failure: the line on stderr (or the JSON), and the exit code.
fn fail(json_out: bool, code: &str, line: &str, exit: i32) -> ! {
    if json_out {
        println!("{}", json!({"ok": false, "error": code, "message": line}));
    } else {
        eprintln!("{line}");
    }
    std::process::exit(exit)
}

/// The line for the service's refusal `r` (spec §9), its code, and the exit code.
pub fn refused(r: &Value) -> (String, String, i32) {
    let e = r["error"].as_str().unwrap_or("failed");
    let port = r["port"].as_u64().unwrap_or(0);
    let name = plain(r["name"].as_str().unwrap_or(""));
    let line = match e {
        "no_center" => E_NO_CENTER.to_string(),
        "not shared" => format!("{port} 端口还没分享，别的设备看不到。先运行 rapp share {port} --note 电视，再放。"),
        "not web" => format!("{port} 端口分享成了 {}，电视要网页。先运行 rapp share {port} --proto http，再放。", plain(r["proto"].as_str().unwrap_or(""))),
        "no channel" => format!("没有叫 {name} 的台。运行 rapp tv ls 看有哪些。"),
        "bad name" => format!("台的名字不行：{}", plain(r["why"].as_str().unwrap_or(""))),
        "too many" => "台已经有 32 个了。先用 rapp tv rm 删掉不用的。".into(),
        crate::ipc::OWNER_REFUSED => return (e.into(), OWNER_LINE.into(), 5),
        "center" => "中心服务没有回应，没切成。等一会再试。".into(),
        "unknown cmd" => OLD_SERVICE.into(),
        "no id yet" => "本机还没有编号，等 rApp 启动好再试".into(),
        e => format!("没有成功：{}", plain(e)),
    };
    (e.into(), line, 1)
}

async fn call(cmd: Value, wait: Duration, json_out: bool) -> Value {
    match ipc::call(cmd, wait).await {
        Ok(r) if r["ok"] == true => r,
        Ok(r) => {
            let (code, line, exit) = refused(&r);
            fail(json_out, &code, &line, exit)
        }
        Err(Gone) => fail(json_out, "not_running", NOT_RUNNING, 1),
    }
}

/// How a source is told: 照片, 视频, 网页 with where it is.
pub fn what_word(src: &Value, me: Option<&str>) -> String {
    match src["kind"].as_str() {
        Some("image") => "照片".into(),
        Some("video") => "视频".into(),
        Some("web") => match (src["url"].as_str(), src["port"].as_u64()) {
            (Some(u), _) => {
                let host = u.split_once("://").map_or(u, |(_, r)| r).split(['/', '?', '#']).next().unwrap_or_default();
                format!("网页，{}", plain(host))
            }
            (None, Some(p)) if src["device"].as_str() == me => format!("网页，本机 {p} 端口"),
            (None, Some(p)) => format!("网页，{} 的 {p} 端口", plain(src["device"].as_str().unwrap_or(""))),
            _ => "网页".into(),
        },
        _ => "这一版还放不了".into(),
    }
}

fn kind_word(c: &Value) -> &'static str {
    match c["kind"].as_str() {
        Some("image") => "照片",
        Some("video") => "视频",
        Some("web") => "网页",
        _ => "这一版放不了",
    }
}

/// A span of seconds in words: 30 秒, 2 分钟, 1 小时.
fn span(s: u64) -> String {
    match s {
        s if s >= 3600 && s % 3600 == 0 => format!("{} 小时", s / 3600),
        s if s >= 60 && s % 60 == 0 => format!("{} 分钟", s / 60),
        s => format!("{s} 秒"),
    }
}

/// The line `show` prints (spec §3).
pub fn shown_line(on: &Value, me: Option<&str>, len: Len) -> String {
    let what = what_word(&on["src"], me);
    let when = match (on["until"].as_u64(), on["at"].as_u64()) {
        (None, _) => "一直放到有人切走。".to_string(),
        (Some(_), _) if len == Len::Default && on["src"]["kind"] == "video" => "放完回会议，最长 30 分钟。".into(),
        (Some(u), Some(a)) => format!("{}后回会议。", span(u.saturating_sub(a) / 1000)),
        _ => String::new(),
    };
    format!("电视切到了：{}（{what}）。{when}", plain(on["title"].as_str().unwrap_or("")))
}

fn who(by: &Value) -> String {
    if by["owner"] == true { "你".into() } else { plain(by["name"].as_str().unwrap_or("")) }
}

/// `HH:MM` of a time in milliseconds, here.
fn clock(ms: u64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms as i64).single().map_or_else(String::new, |t| t.format("%H:%M").to_string())
}

/// What `ls` prints (spec §3); `clock` makes a time of day.
pub fn ls_lines(tv: &Value, clock: &dyn Fn(u64) -> String) -> String {
    let mut out = match tv["on"].is_object() {
        true => format!("现在放的：{}　{} {} 切的", plain(tv["on"]["title"].as_str().unwrap_or("")), who(&tv["on"]["by"]), clock(tv["on"]["at"].as_u64().unwrap_or(0))),
        false => "现在放的：会议".into(),
    };
    let list = tv["channels"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        out.push_str("\n登记的台：还没有。用 rapp tv add <名字> <网址> 登记");
        return out;
    }
    out.push_str("\n登记的台：");
    for c in &list {
        out.push_str(&format!("\n  {}　　{}　{}", plain(c["name"].as_str().unwrap_or("")), kind_word(c), plain(c["by"]["name"].as_str().unwrap_or(""))));
    }
    out
}

/// What `now` prints without `--json`: never the address's query.
pub fn now_line(r: &Value) -> String {
    if r["on"] != true {
        return "会议".into();
    }
    let title = plain(r["title"].as_str().unwrap_or(""));
    match (&r["play"]["url"], &r["play"]["file"]) {
        (Value::String(u), _) => format!("{title}：{}", plain(u.split(['?', '#']).next().unwrap_or_default())),
        (_, Value::String(f)) => format!("{title}：{}", plain(f)),
        _ => format!("{title}：这台放不了（{}）", plain(r["why"].as_str().unwrap_or(""))),
    }
}

fn ok_out(json_out: bool, r: &Value, line: &str) -> ! {
    if json_out {
        println!("{r}");
    } else {
        println!("{line}");
    }
    std::process::exit(0)
}

/// With `--owner`, the owner's token in `cmd`, or the program ends with 5 (R3.5).
fn as_owner(mut cmd: Value, owner: bool, json_out: bool) -> Value {
    if !owner {
        return cmd;
    }
    cmd["as_owner"] = json!(true);
    match ipc::with_owner(cmd) {
        Ok(c) => c,
        Err(_) => fail(json_out, crate::ipc::OWNER_REFUSED, OWNER_LINE, 5),
    }
}

/// A file handed over from this terminal (R4.2): its source.
async fn file_src(path: &Path, json_out: bool) -> Value {
    let kind = file_kind(path);
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file());
    let Some(meta) = meta else { fail(json_out, "no_file", &format!("没有这个文件，也没有叫这个名字的台：{}", plain(&path.to_string_lossy())), 1) };
    let Some(kind) = kind else { fail(json_out, "file_kind", E_FILE_KIND, 1) };
    let Some(term) = crate::res::own_term() else { fail(json_out, "not_in_term", E_NOT_IN_TERM, 1) };
    let abs = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let r = call(json!({"cmd": "res_add", "term": term, "paths": [abs.to_string_lossy()]}), CALL, json_out).await;
    let Some(addr) = r["added"][0]["addr"].as_str() else {
        let why = r["skipped"][0]["why"].as_str().unwrap_or("");
        fail(json_out, "not_handed", &format!("这个文件交不出去：{}", crate::res::why_word(why)), 1)
    };
    let name = abs.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    json!({"kind": kind, "addr": addr, "name": name, "size": meta.len()})
}

fn title_cut(t: &str) -> String {
    t.chars().take(TITLE_MAX).collect()
}

/// The source of an address or a file (`add`, and `show` of what is no channel), and its default title.
async fn src_of(arg: &Arg, as_: Option<As>, json_out: bool) -> (Value, String) {
    match arg {
        Arg::Url(u) => match url_src(u, as_) {
            Ok((src, _)) => {
                let host = u.split_once("://").map_or(u.as_str(), |(_, r)| r).split(['/', '?', '#']).next().unwrap_or_default();
                let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
                let host = if host.starts_with('[') { host.split(']').next().map(|h| format!("{h}]")).unwrap_or_default() } else { host.split(':').next().unwrap_or_default().to_string() };
                (src, title_cut(&host))
            }
            Err(r) => fail(json_out, r.code, &r.line, 1),
        },
        Arg::Scheme(s) => {
            let r = e_scheme(s);
            fail(json_out, r.code, &r.line, 1)
        }
        Arg::File(p) => {
            if as_.is_some() {
                fail(json_out, "usage", "--as 只对网址有用", 2)
            }
            let src = file_src(p, json_out).await;
            let t = title_cut(src["name"].as_str().unwrap_or(""));
            (src, t)
        }
        Arg::Channel(_) => unreachable!("not asked for a channel"),
    }
}

pub async fn run(what: What, json_out: bool) -> ! {
    // A card marked 外部风险 does none of this, whatever it asks (R6.2): 6, before anything is looked at.
    ipc::risk_check().await;
    match what {
        What::Ls => {
            let r = call(json!({"cmd": "tv_ls"}), CALL, json_out).await;
            ok_out(json_out, &r, &ls_lines(&r["tv"], &clock))
        }
        What::Now { fetch } => {
            let r = match ipc::call(json!({"cmd": "tv_now", "fetch": fetch}), NOW_CALL).await {
                Ok(r) if r["ok"] == true => r,
                // No service, or one from before the TV: the meeting (R3.9), as the round table is without one.
                _ => json!({"ok": true, "seq": 0, "on": false, "channel": null, "title": null, "kind": null, "by": null, "at": null, "until": null, "play": null, "why": null}),
            };
            ok_out(json_out, &r, &now_line(&r))
        }
        What::Meeting { if_seq, owner } => {
            let cmd = as_owner(json!({"cmd": "tv_meeting", "if_seq": if_seq}), owner, json_out);
            let r = call(cmd, CALL, json_out).await;
            let line = if r["changed"] == true { "电视回到会议。" } else { "电视已经换了台，没有动。" };
            ok_out(json_out, &r, line)
        }
        What::Rm { name } => {
            let r = call(json!({"cmd": "tv_rm", "name": name}), CALL, json_out).await;
            let mut line = format!("删掉了台：{}。", plain(&name));
            if r["was_on"] == true {
                line.push_str("电视回到会议。");
            }
            ok_out(json_out, &r, &line)
        }
        What::Add { name, arg, as_ } => {
            let arg = match scheme_of(&arg) {
                Some(_) => classify(&arg, &[], Path::new(".")),
                None => Arg::File(PathBuf::from(&arg)),
            };
            // Whether there is a center service at all, before a file is handed over for nothing.
            call(json!({"cmd": "tv_ls"}), CALL, json_out).await;
            let (src, _) = src_of(&arg, as_, json_out).await;
            let r = call(json!({"cmd": "tv_add", "name": name, "src": src}), CALL, json_out).await;
            let me = r["me"].as_str();
            let row = r["tv"]["channels"].as_array().into_iter().flatten().find(|c| c["name"] == name.as_str()).cloned().unwrap_or_default();
            let what = what_word(&row["src"], me);
            let line = match r["new"] == true {
                true => format!("登记了台：{}（{what}）。用 rapp tv show {} 切过去。", plain(&name), plain(&name)),
                false => format!("改了台：{}（{what}）。", plain(&name)),
            };
            ok_out(json_out, &r, &line)
        }
        What::Show { arg, title, len, as_, owner } => {
            let (for_s, stay) = match len {
                Len::For(s) => (Some(s), false),
                Len::Stay => (None, true),
                Len::Default => (None, false),
            };
            let mut cmd = json!({"cmd": "tv_show", "for": for_s, "stay": stay});
            let kind = match scheme_of(&arg) {
                Some(_) => classify(&arg, &[], Path::new(".")),
                None => {
                    let ls = call(json!({"cmd": "tv_ls"}), CALL, json_out).await;
                    let names: Vec<String> = ls["tv"]["channels"].as_array().into_iter().flatten().filter_map(|c| c["name"].as_str().map(String::from)).collect();
                    classify(&arg, &names, Path::new(""))
                }
            };
            match &kind {
                Arg::Channel(name) => {
                    if as_.is_some() {
                        fail(json_out, "usage", "--as 只对网址有用", 2)
                    }
                    cmd["channel"] = json!(name);
                    cmd["title"] = json!(title);
                }
                _ => {
                    let (src, t) = src_of(&kind, as_, json_out).await;
                    cmd["src"] = src;
                    cmd["title"] = json!(title.unwrap_or(t));
                }
            }
            let cmd = as_owner(cmd, owner, json_out);
            let r = call(cmd, CALL, json_out).await;
            let on = &r["tv"]["on"];
            ok_out(json_out, &r, &shown_line(on, r["me"].as_str(), len))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn show(arg: &str) -> What {
        What::Show { arg: arg.into(), title: None, len: Len::Default, as_: None, owner: false }
    }

    #[test]
    fn parse_each() {
        assert_eq!(p(""), Ok((What::Ls, false)));
        assert_eq!(p("ls --json"), Ok((What::Ls, true)));
        assert_eq!(p("show 鱼缸"), Ok((show("鱼缸"), false)));
        assert_eq!(
            p("show http://localhost:8080/cam --title 鱼缸 --for 30 --as video --owner --json"),
            Ok((What::Show { arg: "http://localhost:8080/cam".into(), title: Some("鱼缸".into()), len: Len::For(30), as_: Some(As::Video), owner: true }, true))
        );
        assert_eq!(p("show a.png --stay"), Ok((What::Show { arg: "a.png".into(), title: None, len: Len::Stay, as_: None, owner: false }, false)));
        assert_eq!(p("meeting"), Ok((What::Meeting { if_seq: None, owner: false }, false)));
        assert_eq!(p("meeting --if-seq 17 --owner --json"), Ok((What::Meeting { if_seq: Some(17), owner: true }, true)));
        assert_eq!(p("add 鱼缸 https://a.b/live --as page"), Ok((What::Add { name: "鱼缸".into(), arg: "https://a.b/live".into(), as_: Some(As::Page) }, false)));
        assert_eq!(p("rm 鱼缸 --json"), Ok((What::Rm { name: "鱼缸".into() }, true)));
        assert_eq!(p("now --fetch --json"), Ok((What::Now { fetch: true }, true)));
        assert_eq!(p("now"), Ok((What::Now { fetch: false }, false)));
    }

    #[test]
    fn usage_errors() {
        for bad in [
            "show a --for 4",
            "show a --for 86401",
            "show a --for x",
            "show a --for",
            "show a --for 30 --stay",
            "show a b",
            "show",
            "show a --as film",
            "meeting x",
            "meeting --if-seq x",
            "meeting --title a",
            "add a",
            "add a b c",
            "add a b --owner",
            "rm",
            "rm a b",
            "now x",
            "now --owner",
            "ls x",
            "ls --fetch",
            "play a",
            "show a --nope",
        ] {
            assert!(p(bad).is_err(), "{bad}");
        }
        assert_eq!(p("show a --for 5").unwrap().0, What::Show { arg: "a".into(), title: None, len: Len::For(5), as_: None, owner: false });
        assert!(p("show a --for 86400").is_ok());
        assert_eq!(p(&format!("show a --title {}", "字".repeat(21))), Err("--title 最多 20 个字".into()));
        assert!(p(&format!("show a --title {}", "字".repeat(20))).is_ok());
    }

    #[test]
    fn classify_order() {
        let ch = vec!["鱼缸".to_string(), "http".to_string()];
        let cwd = Path::new("/w");
        assert_eq!(classify("https://a.b/x", &ch, cwd), Arg::Url("https://a.b/x".into()));
        assert_eq!(classify("HTTP://localhost:1/", &ch, cwd), Arg::Url("HTTP://localhost:1/".into()));
        assert_eq!(classify("rtsp://cam/1", &ch, cwd), Arg::Scheme("rtsp".into()));
        assert_eq!(classify("file:///a.png", &ch, cwd), Arg::Scheme("file".into()));
        assert_eq!(classify("鱼缸", &ch, cwd), Arg::Channel("鱼缸".into()));
        assert_eq!(classify("./鱼缸", &ch, cwd), Arg::File(PathBuf::from("/w/./鱼缸")), "a file of the same name");
        assert_eq!(classify("a.png", &ch, cwd), Arg::File(PathBuf::from("/w/a.png")));
        assert_eq!(classify("/x/a.png", &ch, cwd), Arg::File(PathBuf::from("/x/a.png")));
    }

    #[test]
    fn url_table() {
        let (src, place) = url_src("https://example.com/live?k=1", None).unwrap();
        assert_eq!((src, place.as_str()), (json!({"kind": "web", "as": "page", "url": "https://example.com/live?k=1"}), "example.com"));
        let (src, place) = url_src("http://localhost:8080/cam/index.m3u8?k=s", None).unwrap();
        assert_eq!(src, json!({"kind": "web", "as": "video", "local": true, "port": 8080, "proto": "http", "path": "/cam/index.m3u8?k=s"}));
        assert_eq!(place, "本机 8080 端口");
        assert_eq!(url_src("https://127.0.0.1:9443/", None).unwrap().0["proto"], "https");
        assert_eq!(url_src("http://192.168.1.5:8080/", None).unwrap_err().code, "http_other");
        assert_eq!(url_src("http://example.com/", None).unwrap_err().code, "http_other");
        assert_eq!(e_scheme("rtsp").line, "电视放不了 rtsp:// 的地址。先在这台机器上把它转成网页能放的地址（http://localhost:端口/…），再放。");
    }

    #[test]
    fn local_hosts_in_any_case() {
        for u in ["http://LOCALHOST:8080/", "http://[::1]:8080/", "http://127.0.0.1:8080"] {
            let (src, _) = url_src(u, None).unwrap();
            assert_eq!((&src["local"], &src["port"]), (&json!(true), &json!(8080)), "{u}");
        }
        assert_eq!(url_src("http://127.0.0.1:8080", None).unwrap().0["path"], "/");
        assert_eq!(url_src("http://localhost/", None).unwrap().0["port"], 80);
        assert_eq!(url_src("https://localhost/x", None).unwrap().0["port"], 443);
        assert!(url_src("http://localhost:99999/", None).is_err());
    }

    #[test]
    fn credentials_in_a_url_are_refused() {
        assert_eq!(url_src("https://user:pass@example.com/", None).unwrap_err().code, "credentials");
        assert_eq!(url_src("http://u@localhost:8080/", None).unwrap_err().code, "credentials");
    }

    #[test]
    fn as_by_extension() {
        for (path, want) in [
            ("/i.m3u8", As::Video),
            ("/a.MP4", As::Video),
            ("/a.mov?x=1", As::Video),
            ("/a.m4v", As::Video),
            ("/a.jpg", As::Image),
            ("/a.jpeg", As::Image),
            ("/a.png", As::Image),
            ("/a.gif", As::Image),
            ("/a.webp", As::Image),
            ("/cam.mjpg", As::Image),
            ("/cam.mjpeg", As::Image),
            ("/", As::Page),
            ("/live", As::Page),
            ("/a.html", As::Page),
            ("/v.mp4.html", As::Page),
            ("/x?f=a.mp4", As::Page),
        ] {
            assert_eq!(url_src(&format!("https://a.b{path}"), None).unwrap().0["as"], want.as_str(), "{path}");
        }
    }

    #[test]
    fn as_given_wins() {
        assert_eq!(url_src("https://a.b/x.mp4", Some(As::Page)).unwrap().0["as"], "page");
        assert_eq!(url_src("http://localhost:1/live", Some(As::Video)).unwrap().0["as"], "video");
    }

    #[test]
    fn file_kinds() {
        for (f, want) in [
            ("a.png", Some("image")),
            ("a.JPG", Some("image")),
            ("a.jpeg", Some("image")),
            ("a.webp", Some("image")),
            ("a.bmp", Some("image")),
            ("a.heic", Some("image")),
            ("a.gif", Some("image")),
            ("a.mp4", Some("video")),
            ("a.mov", Some("video")),
            ("a.m4v", Some("video")),
            ("a.pdf", None),
            ("a.html", None),
            (".gif", None),
            ("noext", None),
        ] {
            assert_eq!(file_kind(Path::new(f)), want, "{f}");
        }
    }

    #[test]
    fn refusals_say_the_spec_words() {
        let (_, line, code) = refused(&json!({"ok": false, "error": "not shared", "port": 8080}));
        assert_eq!((line.as_str(), code), ("8080 端口还没分享，别的设备看不到。先运行 rapp share 8080 --note 电视，再放。", 1));
        assert_eq!(refused(&json!({"error": "no_center"})).1, "没有中心服务，电视用不了。运行 rapp center 看一下。");
        assert_eq!(refused(&json!({"error": "no channel", "name": "门口"})).1, "没有叫 门口 的台。运行 rapp tv ls 看有哪些。");
        assert_eq!(refused(&json!({"error": "bad name", "why": "最多 20 个字"})).1, "台的名字不行：最多 20 个字");
        assert_eq!(refused(&json!({"error": "too many"})).1, "台已经有 32 个了。先用 rapp tv rm 删掉不用的。");
        assert_eq!(refused(&json!({"error": "owner only"})).2, 5);
        assert_eq!(E_FILE_KIND, "电视放不了这种文件。照片：png jpg jpeg webp bmp heic gif；视频：mp4 mov m4v。");
        assert_eq!(E_NOT_IN_TERM, "放文件要在 rApp 的终端里运行。网址不受这个限制。");
    }

    #[test]
    fn printed_lines() {
        let on = json!({"title": "鱼缸", "src": {"kind": "web", "as": "page", "device": "1", "port": 8080, "proto": "http", "path": "/cam"}, "at": 0, "until": null});
        assert_eq!(shown_line(&on, Some("1"), Len::Default), "电视切到了：鱼缸（网页，本机 8080 端口）。一直放到有人切走。");
        let on = json!({"title": "截图.png", "src": {"kind": "image"}, "at": 1000, "until": 121_000});
        assert_eq!(shown_line(&on, Some("1"), Len::Default), "电视切到了：截图.png（照片）。2 分钟后回会议。");
        let on = json!({"title": "录屏.mp4", "src": {"kind": "video"}, "at": 0, "until": 1_800_000});
        assert_eq!(shown_line(&on, None, Len::Default), "电视切到了：录屏.mp4（视频）。放完回会议，最长 30 分钟。");
        assert_eq!(shown_line(&on, None, Len::For(1800)), "电视切到了：录屏.mp4（视频）。30 分钟后回会议。");
        let on = json!({"title": "页", "src": {"kind": "web", "as": "page", "url": "https://a.b/live"}, "at": 0, "until": 45_000});
        assert_eq!(shown_line(&on, None, Len::For(45)), "电视切到了：页（网页，a.b）。45 秒后回会议。");
        let tv = json!({"seq": 3, "on": {"title": "鱼缸", "by": {"device": "1", "name": "小庇", "owner": false}, "at": 5},
            "channels": [{"name": "鱼缸", "kind": "web", "by": {"name": "小庇"}}, {"name": "门口", "kind": "video", "by": {"name": "小庇"}}]});
        assert_eq!(ls_lines(&tv, &|_| "16:42".into()), "现在放的：鱼缸　小庇 16:42 切的\n登记的台：\n  鱼缸　　网页　小庇\n  门口　　视频　小庇");
        let tv = json!({"seq": 3, "on": {"title": "鱼缸", "by": {"device": "1", "name": "小庇", "owner": true}, "at": 5}, "channels": []});
        assert_eq!(ls_lines(&tv, &|_| "16:42".into()), "现在放的：鱼缸　你 16:42 切的\n登记的台：还没有。用 rapp tv add <名字> <网址> 登记");
        assert!(ls_lines(&json!({"on": null, "channels": []}), &|_| String::new()).starts_with("现在放的：会议"));
        let r = json!({"on": true, "title": "鱼缸", "play": {"as": "page", "url": "http://127.0.0.1:1/cam?k=s3cret"}});
        assert_eq!(now_line(&r), "鱼缸：http://127.0.0.1:1/cam");
        assert_eq!(now_line(&json!({"on": true, "title": "a", "play": null, "why": "not fetched"})), "a：这台放不了（not fetched）");
        assert_eq!(now_line(&json!({"on": false})), "会议");
    }
}
