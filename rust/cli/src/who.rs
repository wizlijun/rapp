//! `rapp who` (spec 2026-12-14-rapp-who-directory-design §7): the directory on the center service. The CLI talks
//! to the center service directly, its address from the local service (as `rapp center prefs`); `check` and `scan`
//! are the local service's, only passed on and printed here. The last whole directory read is kept in
//! `<local>/who-cache.json`, for `ls` and `show` while the center service cannot be reached.

use crate::center::{self, Why};
use crate::ipc;
use chrono::TimeZone;
use rapp_who::{base_check, check_duty, check_service, host_id, is_device, parse_id, render_ls, svc_id, Id, MAX_ENTRIES, MAX_ENTRY};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Spec §7's lines; the whole usage (`args::USAGE`) has them, a test holds the two the same.
#[cfg(test)]
const USAGE: &str = "\
rapp who ls [--device 设备] [--json]          当前整张目录
rapp who show <id> [--json]                    一条的全部字段和状态
rapp who log [<id>] [--since 日期] [--json]    改动历史，新的在前
rapp who put [--json] < 一条服务记录的 JSON    新加或改一条本机的服务（整条替换）
rapp who rm <id>                               删掉本机的一条服务
rapp who duty add <短名> <一句话> --approved YYYY-MM-DD
rapp who duty rm <短名>
rapp who check [--json]                        核对本机每个服务活着没有，报给目录
rapp who scan [--json]                         列出本机在监听、目录里还没记的端口";

const VERBS: &[&str] = &["ls", "show", "log", "put", "rm", "duty", "check", "scan"];

const OFFLINE_WRITE: &str = "中心服务连不上，没写进去，连上后再来一次";
const OLD: &str = "中心服务的版本还没有能力目录，要先升级中心服务那台";
const NO_HOST: &str = "这台没有 Host，服务没有主";
const STALE: &str = "目录刚被改过，再试一次";
const NO_COPY: &str = "中心服务连不上，本机也还没有目录的副本";
const NO_CENTER: &str = "没有在用中心服务";

/// `check` goes through every service (a port waits up to a second); `scan` lists the ports and asks who holds them.
const LOCAL_WAIT: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
pub enum What {
    Ls { device: Option<String> },
    Show { id: String },
    Log { id: Option<String>, since: Option<String> },
    Put,
    Rm { id: String },
    DutyAdd { name: String, text: String, approved: String },
    DutyRm { name: String },
    Check,
    Scan,
}

fn an_id(w: &str) -> Result<String, String> {
    parse_id(w).map(|_| w.to_string()).ok_or_else(|| format!("id 写成 host:<设备编号> 或 svc:<设备编号>:<短名>，不是：{w}"))
}

/// Local midnight of a `YYYY-MM-DD`, in milliseconds.
fn day_start(s: &str) -> Result<u64, String> {
    let bad = || format!("--since 写成 YYYY-MM-DD，比如 2026-12-01，不是：{s}");
    let d = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().filter(|_| s.len() == 10).ok_or_else(bad)?;
    let t = chrono::Local.from_local_datetime(&d.and_hms_opt(0, 0, 0).ok_or_else(bad)?).earliest().ok_or_else(bad)?;
    u64::try_from(t.timestamp_millis()).map_err(|_| bad())
}

/// `who ls|show|log|put|rm|duty|check|scan …`; the bool is `--json`. After `--` all is words.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let (sub, rest) = args.split_first().ok_or("要写 ls、show、log、put、rm、duty、check 或 scan")?;
    let sub = sub.as_str();
    if !VERBS.contains(&sub) {
        return Err(format!("不认识的命令：who {sub}"));
    }
    let takes: &[&str] = match sub {
        "ls" => &["--device"],
        "log" => &["--since"],
        "duty" => &["--approved"],
        _ => &[],
    };
    let (mut json, mut plain) = (false, false);
    let mut vals: Vec<(&str, String)> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            _ if plain => words.push(a.clone()),
            "--" => plain = true,
            "--json" => json = true,
            k if takes.contains(&k) => {
                let v = it.next().ok_or_else(|| format!("{k} 后面要写值"))?;
                vals.push((takes.iter().find(|t| **t == k).copied().unwrap_or_default(), v.clone()));
            }
            k if k.starts_with('-') && k.len() > 1 => return Err(format!("不认识的选项：{k}")),
            _ => words.push(a.clone()),
        }
    }
    let get = |k: &str| vals.iter().rev().find(|(n, _)| *n == k).map(|(_, v)| v.clone());
    let none_after = |n: usize| words.get(n).map_or(Ok(()), |w| Err(format!("多写了：{w}")));
    let what = match sub {
        "ls" => {
            none_after(0)?;
            What::Ls { device: get("--device") }
        }
        "show" => {
            let id = an_id(words.first().ok_or("要写条目的 id")?)?;
            none_after(1)?;
            What::Show { id }
        }
        "log" => {
            let id = words.first().map(|w| an_id(w)).transpose()?;
            none_after(1)?;
            let since = get("--since");
            if let Some(s) = &since {
                day_start(s)?;
            }
            What::Log { id, since }
        }
        "put" => {
            none_after(0)?;
            What::Put
        }
        "rm" => {
            let id = an_id(words.first().ok_or("要写条目的 id")?)?;
            none_after(1)?;
            What::Rm { id }
        }
        "duty" => match words.split_first() {
            None => return Err("要写 duty add 或 duty rm".into()),
            Some((v, rest)) if v == "add" => {
                let (name, text) = rest.split_first().ok_or("要写职责的短名和一句话")?;
                let text = text.join(" ");
                if text.trim().is_empty() {
                    return Err("要写一句话：这类事归我".into());
                }
                let approved = get("--approved").ok_or("要写 --approved YYYY-MM-DD：东家批准的日期")?;
                What::DutyAdd { name: name.clone(), text, approved }
            }
            Some((v, rest)) if v == "rm" => {
                let name = rest.first().ok_or("要写职责的短名")?.clone();
                if let Some(w) = rest.get(1) {
                    return Err(format!("多写了：{w}"));
                }
                if get("--approved").is_some() {
                    return Err("duty rm 不用写 --approved".into());
                }
                What::DutyRm { name }
            }
            Some((v, _)) => return Err(format!("不认识的命令：who duty {v}")),
        },
        "check" => {
            none_after(0)?;
            What::Check
        }
        _ => {
            none_after(0)?;
            What::Scan
        }
    };
    Ok((what, json))
}

/// What a command came to: stdout, the line for stderr, the exit code, and the error's code for `--json`.
#[derive(Debug, Default)]
struct Said {
    code: i32,
    out: String,
    err: String,
    why: &'static str,
}

fn ok(out: String) -> Said {
    Said { out, ..Default::default() }
}

fn fail(why: &'static str, err: impl Into<String>) -> Said {
    Said { code: 1, err: err.into(), why, ..Default::default() }
}

fn not_running() -> Said {
    Said { code: crate::out::exit_code("not_running"), err: crate::NOT_RUNNING.into(), why: "not_running", ..Default::default() }
}

/// A write done: `{"ok":true,"id","v"}` with `--json`, else the line.
fn done(json: bool, id: &str, v: u64, line: String) -> Said {
    ok(if json { format!("{}\n", json!({"ok": true, "id": id, "v": v})) } else { format!("{line}\n") })
}

/// This device, as the local service knows it. `host` is the Host's name, None when there is no Host.
struct Me {
    device: String,
    device_name: String,
    host: Option<String>,
}

async fn me() -> Result<Me, Said> {
    let st = ipc::call(json!({"cmd":"status"}), Duration::from_secs(3)).await.map_err(|_| not_running())?;
    let device = st["id"].as_str().filter(|d| is_device(d)).ok_or_else(|| fail("failed", "本机的 rApp 服务没有给出设备编号"))?;
    // The profile carries the avatar's bytes too; only the name is used.
    let profile = ipc::call(json!({"cmd":"host_profile"}), Duration::from_secs(10)).await.ok();
    let host = profile.filter(|r| r["ok"] == true).map(|r| r["name"].as_str().unwrap_or("").to_string());
    Ok(Me { device: device.to_string(), device_name: st["name"].as_str().unwrap_or("").to_string(), host })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub async fn run(what: What, json: bool) -> i32 {
    let local = ipc::local_dir();
    let said = match what {
        What::Ls { device } => ls(&center::url().await, device.as_deref(), json, &local, now_ms()).await,
        What::Show { id } => show(&center::url().await, &id, json, &local, now_ms()).await,
        What::Log { id, since } => log(&center::url().await, id.as_deref(), since.as_deref(), json).await,
        What::Check => local_cmd(&local, "who_check", json, said_check).await,
        What::Scan => local_cmd(&local, "who_scan", json, said_scan).await,
        What::Put => match me().await {
            Err(s) => s,
            Ok(me) => {
                let mut text = String::new();
                match std::io::Read::read_to_string(&mut std::io::stdin(), &mut text) {
                    Ok(_) => put(&center::url().await, &me, &text, json).await,
                    Err(e) => fail("failed", format!("读不了标准输入：{e}")),
                }
            }
        },
        What::Rm { id } => match me().await {
            Err(s) => s,
            Ok(me) => rm(&center::url().await, &me, &id, json).await,
        },
        What::DutyAdd { name, text, approved } => match me().await {
            Err(s) => s,
            Ok(me) => duty_add(&center::url().await, &me, &name, &text, &approved, chrono::Local::now().date_naive(), json).await,
        },
        What::DutyRm { name } => match me().await {
            Err(s) => s,
            Ok(me) => duty_rm(&center::url().await, &me, &name, json).await,
        },
    };
    print!("{}", said.out);
    if said.code != 0 && json {
        println!("{}", crate::out::error_json(said.why, &said.err, None));
    } else if !said.err.is_empty() {
        eprintln!("{}", said.err);
    }
    said.code
}

/// One line of plain text: control characters (a line break, an escape) become spaces.
fn one(t: &str) -> String {
    rapp_net::name::one_line(t)
}

/// The Host's and the device's name of each entry on one line (rapp_net::name), for the list and `--json` both: an
/// entry written before the names were cleaned can have a line break in them. The center's copy is left as it is.
fn names_on_one_line(all: &mut Value) {
    for e in all.get_mut("entries").and_then(Value::as_object_mut).into_iter().flat_map(|m| m.values_mut()) {
        let Some(rec) = e.get_mut("rec").and_then(Value::as_object_mut) else { continue };
        for k in ["name", "device_name"] {
            if let Some(Value::String(s)) = rec.get_mut(k) {
                *s = one(s);
            }
        }
    }
}

/// `YYYY-MM-DD HH:MM`, local.
fn when(ms: u64) -> String {
    chrono::Local.timestamp_millis_opt(ms as i64).single().map_or_else(|| ms.to_string(), |t| t.format("%Y-%m-%d %H:%M").to_string())
}

fn copy_line(at: u64) -> String {
    format!("中心服务连不上，这是 {} 的副本", when(at))
}

// --- The copy ---

fn cache_path(local: &Path) -> PathBuf {
    local.join("who-cache.json")
}

/// `{"at","all"}`, written whole or not at all. Failing to keep it is not the command's failure.
fn save_cache(local: &Path, at: u64, all: &Value) {
    let tmp = local.join(format!("who-cache.json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, json!({"at": at, "all": all}).to_string()).is_err() || std::fs::rename(&tmp, cache_path(local)).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn load_cache(local: &Path) -> Option<(u64, Value)> {
    let v: Value = serde_json::from_slice(&std::fs::read(cache_path(local)).ok()?).ok()?;
    let at = v["at"].as_u64()?;
    v["all"]["entries"].is_object().then(|| (at, v["all"].clone()))
}

// --- Reading ---

/// The whole directory, and when the copy was taken if it is the copy. The copy is used when the center service
/// cannot be reached (or the local service, which knows where it is), never when it answers.
async fn read_all(url: &Result<String, Why>, local: &Path, now: u64) -> Result<(Value, Option<u64>), Said> {
    let got = match url {
        Ok(u) => center::request("GET", u, "/who/v1/all", None).await.ok(),
        Err(Why::NoCenter) => return Err(fail("no_center", NO_CENTER)),
        Err(_) => None,
    };
    match got {
        Some((200, all)) if all["entries"].is_object() => {
            save_cache(local, now, &all);
            Ok((all, None))
        }
        Some((200, _)) => Err(fail("failed", "中心服务回的不是目录")),
        Some((404, _)) => Err(fail("old_center", OLD)),
        Some((code, _)) => Err(fail("failed", format!("中心服务回了 {code}"))),
        None => load_cache(local).map(|(at, all)| (all, Some(at))).ok_or_else(|| fail("offline", NO_COPY)),
    }
}

/// The device numbers `d` names: a number in the directory, or a Host entry's device name or Host name.
fn devices_named(all: &Value, d: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (id, e) in all["entries"].as_object().into_iter().flatten() {
        let Some(pid) = parse_id(id) else { continue };
        let is = |k: &str| e["rec"][k].as_str().is_some_and(|n| one(n) == one(d));
        let named = matches!(pid, Id::Host { .. }) && (is("device_name") || is("name"));
        if (pid.device() == d || named) && !out.iter().any(|o| o == pid.device()) {
            out.push(pid.device().to_string());
        }
    }
    out
}

fn keep_devices(all: &mut Value, devices: &[String]) {
    let mine = |id: &String| parse_id(id).is_some_and(|p| devices.iter().any(|d| d == p.device()));
    for k in ["entries", "seen"] {
        if let Some(m) = all[k].as_object_mut() {
            m.retain(|id, _| mine(id));
        }
    }
}

async fn ls(url: &Result<String, Why>, device: Option<&str>, json: bool, local: &Path, now: u64) -> Said {
    let (mut all, copy) = match read_all(url, local, now).await {
        Ok(x) => x,
        Err(s) => return s,
    };
    names_on_one_line(&mut all);
    if let Some(d) = device {
        let devices = devices_named(&all, d);
        if devices.is_empty() {
            return fail("not_found", format!("目录里没有这台设备：{d}"));
        }
        keep_devices(&mut all, &devices);
    }
    if !json {
        return ok(render_ls(&all, now, copy));
    }
    let mut s = ok(format!("{all}\n"));
    s.err = copy.map(copy_line).unwrap_or_default();
    s
}

fn seen_words(seen: &Value) -> String {
    let at = seen["at"].as_u64().map(when).unwrap_or_default();
    match seen["state"].as_str() {
        Some("up") => format!("在跑（{at} 核对）"),
        Some("down") => format!("停了（{at} 核对）"),
        _ => "没核对过".into(),
    }
}

fn field(v: &Value) -> String {
    v.as_str().map_or_else(|| v.to_string(), one)
}

async fn show(url: &Result<String, Why>, id: &str, json: bool, local: &Path, now: u64) -> Said {
    let (all, copy) = match read_all(url, local, now).await {
        Ok(x) => x,
        Err(s) => return s,
    };
    let e = &all["entries"][id];
    let Some(rec) = e["rec"].as_object() else { return fail("not_found", format!("目录里没有这条：{id}")) };
    let seen = &all["seen"][id];
    if json {
        let mut s = ok(format!("{}\n", json!({"id": id, "v": e["v"], "at": e["at"], "rec": rec, "seen": seen})));
        s.err = copy.map(copy_line).unwrap_or_default();
        return s;
    }
    let mut out: Vec<String> = copy.map(copy_line).into_iter().collect();
    out.push(format!("{id}  第 {} 版，{} 写的", e["v"].as_u64().unwrap_or(0), when(e["at"].as_u64().unwrap_or(0))));
    if id.starts_with("svc:") {
        out.push(format!("状态：{}", seen_words(seen)));
    }
    for (k, v) in rec {
        out.push(format!("{k}: {}", field(v)));
    }
    ok(out.join("\n") + "\n")
}

fn log_line(it: &Value) -> String {
    let head = format!("{}  {}", when(it["at"].as_u64().unwrap_or(0)), one(it["id"].as_str().unwrap_or("")));
    if let Some(s) = it["seen"].as_str() {
        return format!("{head}  {}", if s == "up" { "在跑了" } else { "停了" });
    }
    let v = it["v"].as_u64().unwrap_or(0);
    match it["rec"].as_object() {
        None => format!("{head}  第 {v} 版：删掉了"),
        Some(r) => {
            let name = ["title", "name"].iter().find_map(|f| r.get(*f).and_then(Value::as_str).filter(|s| !s.trim().is_empty())).unwrap_or("");
            format!("{head}  第 {v} 版  {}", one(name)).trim_end().to_string()
        }
    }
}

async fn log(url: &Result<String, Why>, id: Option<&str>, since: Option<&str>, json: bool) -> Said {
    let u = match url {
        Ok(u) => u,
        Err(Why::NoCenter) => return fail("no_center", NO_CENTER),
        Err(_) => return fail("offline", "中心服务连不上，看不了历史"),
    };
    let mut q = Vec::new();
    if let Some(i) = id {
        q.push(format!("id={i}"));
    }
    if let Some(s) = since {
        match day_start(s) {
            // `since` keeps what is later: midnight itself too.
            Ok(ms) => q.push(format!("since={}", ms.saturating_sub(1))),
            Err(e) => return fail("usage", e),
        }
    }
    let path = if q.is_empty() { "/who/v1/log".to_string() } else { format!("/who/v1/log?{}", q.join("&")) };
    let v = match center::request("GET", u, &path, None).await {
        Ok((200, v)) => v,
        Ok((404, _)) => return fail("old_center", OLD),
        Ok((code, _)) => return fail("failed", format!("中心服务回了 {code}")),
        Err(_) => return fail("offline", "中心服务连不上，看不了历史"),
    };
    if json {
        return ok(format!("{v}\n"));
    }
    let items = v["items"].as_array().map_or(&[][..], Vec::as_slice);
    if items.is_empty() {
        return ok("没有改动\n".into());
    }
    ok(items.iter().map(log_line).collect::<Vec<_>>().join("\n") + "\n")
}

// --- Writing ---

fn write_url(url: &Result<String, Why>) -> Result<&str, Said> {
    match url {
        Ok(u) => Ok(u),
        Err(Why::NoService) => Err(not_running()),
        Err(Why::NoCenter) => Err(fail("no_center", format!("{NO_CENTER}，没写进去"))),
        Err(_) => Err(fail("offline", OFFLINE_WRITE)),
    }
}

/// A write the center service did not take.
fn write_failed(code: u16, body: &Value, id: &str) -> Said {
    match code {
        404 => fail("old_center", OLD),
        409 => fail("conflict", STALE),
        413 if body["error"] == "too many entries" => {
            fail("full", format!("目录满了：已经有 {MAX_ENTRIES} 条，没写进去。先删掉用不着的"))
        }
        413 => too_large(id),
        400 => fail("refused", format!("中心服务不收这条：{}", body["error"].as_str().unwrap_or("格式不对"))),
        c => fail("failed", format!("中心服务回了 {c}，没写进去")),
    }
}

fn too_large(id: &str) -> Said {
    fail("too_large", format!("{id} 这条太大了，超过 {} KiB，没写进去。写短一点", MAX_ENTRY / 1024))
}

/// The whole directory for a read-change-write: no copy, a write needs what is there now.
async fn all_for_write(u: &str) -> Result<Value, Said> {
    match center::request("GET", u, "/who/v1/all", None).await {
        Ok((200, all)) if all["entries"].is_object() => Ok(all),
        Ok((200, _)) => Err(fail("failed", "中心服务回的不是目录，没写进去")),
        Ok((404, _)) => Err(fail("old_center", OLD)),
        Ok((code, _)) => Err(fail("failed", format!("中心服务回了 {code}，没写进去"))),
        Err(_) => Err(fail("offline", OFFLINE_WRITE)),
    }
}

/// `put`: one service record on stdin. `device` is filled in (one naming another device is refused), the id is made
/// of it and `name`; nothing is sent until the record passes.
async fn put(url: &Result<String, Why>, me: &Me, text: &str, json: bool) -> Said {
    if me.host.is_none() {
        return fail("no_host", NO_HOST);
    }
    let mut rec: Map<String, Value> = match serde_json::from_str(text.trim()) {
        Ok(Value::Object(m)) => m,
        _ => return fail("usage", "标准输入要是一条服务记录的 JSON（一个对象）"),
    };
    match rec.get("device") {
        Some(d) if d.as_str() != Some(me.device.as_str()) => {
            return fail("refused", format!("只能写本机的服务：这台是 {}，记录里写的是 {}", me.device, field(d)));
        }
        _ => {}
    }
    rec.insert("device".into(), json!(me.device));
    if let Err(e) = check_service(&rec) {
        return fail("refused", format!("没写进去：{e}"));
    }
    let id = svc_id(&me.device, rec["name"].as_str().unwrap_or(""));
    if let Err(e) = base_check(&id, &rec) {
        return fail("refused", format!("没写进去：{e}"));
    }
    let body = Value::Object(rec);
    if body.to_string().len() > MAX_ENTRY {
        return too_large(&id);
    }
    let u = match write_url(url) {
        Ok(u) => u,
        Err(s) => return s,
    };
    match center::request("PUT", u, &format!("/who/v1/entry/{id}"), Some(&body)).await {
        Ok((200, r)) => {
            let v = r["v"].as_u64().unwrap_or(0);
            done(json, &id, v, format!("已写进目录：{id}（第 {v} 版）"))
        }
        Ok((code, r)) => write_failed(code, &r, &id),
        Err(_) => fail("offline", OFFLINE_WRITE),
    }
}

/// `rm`: one of this device's services; a Host entry stays (its duties go one by one).
async fn rm(url: &Result<String, Why>, me: &Me, id: &str, json: bool) -> Said {
    match parse_id(id) {
        Some(Id::Svc { device, .. }) if device == me.device => {}
        Some(Id::Svc { device, .. }) => return fail("refused", format!("只能删本机的服务：这台是 {}，{id} 是 {device} 的", me.device)),
        Some(Id::Host { .. }) => return fail("refused", "Host 条目不能删；职责用 rapp who duty rm 一条一条删"),
        None => return fail("usage", format!("id 写成 svc:<设备编号>:<短名>，不是：{id}")),
    }
    let u = match write_url(url) {
        Ok(u) => u,
        Err(s) => return s,
    };
    match center::request("DELETE", u, &format!("/who/v1/entry/{id}"), None).await {
        Ok((200, r)) => {
            let v = r["v"].as_u64().unwrap_or(0);
            done(json, id, v, format!("已从目录删掉：{id}"))
        }
        // No such entry, or no directory at all: an old center service answers 404 to everything.
        Ok((404, _)) => match center::request("GET", u, "/who/v1/all", None).await {
            Ok((404, _)) => fail("old_center", OLD),
            _ => fail("not_found", format!("目录里没有这条：{id}")),
        },
        Ok((code, r)) => write_failed(code, &r, id),
        Err(_) => fail("offline", OFFLINE_WRITE),
    }
}

/// Read this device's Host entry, change its duties, write it back with `base`; on 409 once more from a fresh read.
/// The first write makes the entry, with the device's and the Host's names.
async fn edit_host(url: &Result<String, Why>, me: &Me, change: &dyn Fn(&mut Vec<Value>) -> Result<(), Said>) -> Result<u64, Said> {
    let u = write_url(url)?;
    let id = host_id(&me.device);
    for _ in 0..2 {
        let all = all_for_write(u).await?;
        let e = &all["entries"][&id];
        let base = e["v"].as_u64().unwrap_or(0);
        let mut rec = e["rec"].as_object().cloned().unwrap_or_default();
        rec.insert("device".into(), json!(me.device));
        rec.entry("device_name").or_insert_with(|| json!(me.device_name));
        rec.entry("name").or_insert_with(|| json!(me.host.clone().unwrap_or_default()));
        let mut duties = rec.get("duties").and_then(Value::as_array).cloned().unwrap_or_default();
        change(&mut duties)?;
        rec.insert("duties".into(), Value::Array(duties));
        let body = Value::Object(rec);
        if body.to_string().len() > MAX_ENTRY {
            return Err(too_large(&id));
        }
        match center::request("PUT", u, &format!("/who/v1/entry/{id}?base={base}"), Some(&body)).await {
            Ok((200, r)) => return Ok(r["v"].as_u64().unwrap_or(0)),
            Ok((409, _)) => continue,
            Ok((code, r)) => return Err(write_failed(code, &r, &id)),
            Err(_) => return Err(fail("offline", OFFLINE_WRITE)),
        }
    }
    Err(fail("conflict", STALE))
}

/// `duty add`: a new duty, or the same short name's again.
async fn duty_add(url: &Result<String, Why>, me: &Me, name: &str, text: &str, approved: &str, today: chrono::NaiveDate, json: bool) -> Said {
    if me.host.is_none() {
        return fail("no_host", NO_HOST);
    }
    if let Err(e) = check_duty(name, text, approved, today) {
        return fail("refused", format!("没写进去：{e}"));
    }
    let duty = json!({"id": name, "text": text, "approved": approved});
    let change = |ds: &mut Vec<Value>| {
        match ds.iter_mut().find(|d| d["id"] == name) {
            Some(d) => *d = duty.clone(),
            None => ds.push(duty.clone()),
        }
        Ok(())
    };
    match edit_host(url, me, &change).await {
        Ok(v) => done(json, &host_id(&me.device), v, format!("已写进目录：职责 {name}（{approved} 批准）")),
        Err(s) => s,
    }
}

/// `duty rm`: one duty off this device's Host entry.
async fn duty_rm(url: &Result<String, Why>, me: &Me, name: &str, json: bool) -> Said {
    let change = |ds: &mut Vec<Value>| {
        let n = ds.len();
        ds.retain(|d| d["id"] != name);
        if ds.len() == n {
            return Err(fail("not_found", format!("目录里没有这条职责：{name}")));
        }
        Ok(())
    };
    match edit_host(url, me, &change).await {
        Ok(v) => done(json, &host_id(&me.device), v, format!("已从目录删掉职责 {name}")),
        Err(s) => s,
    }
}

// --- check and scan: the local service's ---

async fn local_cmd(local: &Path, cmd: &str, json: bool, say: fn(&Value) -> Said) -> Said {
    match ipc::call_why(local, json!({"cmd": cmd}), LOCAL_WAIT).await {
        Err(ipc::Silence::NoOne) => not_running(),
        Err(ipc::Silence::Hung) => fail("timeout", format!("本机的 rApp 服务 {} 秒没回话", LOCAL_WAIT.as_secs())),
        Ok(r) if r["error"] == "unknown cmd" => fail("unsupported", "本机的 rApp 服务还不会做这件事，先升级本机的 rApp"),
        Ok(r) if r["ok"] != true => fail("failed", format!("没有成功：{}", one(r["error"].as_str().unwrap_or("")))),
        Ok(r) if json => ok(format!("{r}\n")),
        Ok(r) => say(&r),
    }
}

/// Why the local service reported nothing: its codes, in words.
fn not_reported(why: Option<&str>) -> &'static str {
    match why {
        Some("no_center") => NO_CENTER,
        Some("offline") => "中心服务连不上，下一轮再报",
        Some("too_old") => OLD,
        _ => "",
    }
}

/// `{"rows":[{"id","title","up":true|false|null,"note"}],"reported":bool,"why"?}`: a line each, then whether it went to
/// the directory. `up` null is a service that could not be told this time; its note says why.
fn said_check(r: &Value) -> Said {
    let rows = r["rows"].as_array().map_or(&[][..], Vec::as_slice);
    let reported = r["reported"] == true;
    let why = not_reported(r["why"].as_str());
    if rows.is_empty() {
        return ok(match (reported, why) {
            (false, w) if !w.is_empty() => format!("没核对：{w}\n"),
            _ => "目录里本机还没有服务，没有要核对的\n".into(),
        });
    }
    let mut out: Vec<String> = rows
        .iter()
        .map(|it| {
            let title = [&it["title"], &it["id"]].into_iter().find_map(|v| v.as_str().filter(|s| !s.is_empty())).unwrap_or("");
            let note = it["note"].as_str().map(one).filter(|n| !n.trim().is_empty());
            let said = match (it["up"].as_bool(), note) {
                (Some(up), Some(n)) => format!("{}（{n}）", if up { "在跑" } else { "停了" }),
                (Some(up), None) => (if up { "在跑" } else { "停了" }).to_string(),
                (None, Some(n)) => n,
                (None, None) => "认不准".into(),
            };
            format!("{}  {said}", one(title))
        })
        .collect();
    out.push(match (reported, why) {
        (true, _) => "已报给目录".into(),
        (false, "") => "没报给目录".into(),
        (false, w) => format!("没报给目录：{w}"),
    });
    ok(out.join("\n") + "\n")
}

/// `{"supported":bool,"ports":[{"port","pid","comm","term":name|null,"app":name|null}]}`: a line a port.
fn said_scan(r: &Value) -> Said {
    if r["supported"] == false {
        return ok("这台还不支持\n".into());
    }
    let ports = r["ports"].as_array().map_or(&[][..], Vec::as_slice);
    if ports.is_empty() {
        return ok("没有目录里还没记的端口\n".into());
    }
    let lines: Vec<String> = ports
        .iter()
        .map(|p| {
            let mut l = format!(":{}  {} ({})", p["port"].as_u64().unwrap_or(0), one(p["comm"].as_str().unwrap_or("?")), p["pid"].as_u64().unwrap_or(0));
            if let Some(t) = p["term"].as_str().filter(|t| !t.is_empty()) {
                l.push_str(&format!("  终端「{}」", one(t)));
            } else if let Some(a) = p["app"].as_str().filter(|a| !a.is_empty()) {
                l.push_str(&format!("  app「{}」", one(a)));
            }
            l
        })
        .collect();
    ok(lines.join("\n") + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::center::testsrv::*;
    use serde_json::json;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn me() -> Me {
        Me { device: "250068177".into(), device_name: "MacBook Pro".into(), host: Some("森·太一".into()) }
    }

    const SVC: &str = r#"{"name":"asr","title":"语音转文字","does":"把录音转成文字","runs_in":{"term":"asr"},"check":{"port":8790}}"#;

    fn day(s: &str) -> chrono::NaiveDate {
        chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn all_with(v: u64, duties: Value) -> String {
        json!({"store":"s","seq":v,"entries":{"host:250068177":{"v":v,"at":1,"rec":{
            "device":"250068177","device_name":"MacBook Pro","name":"森·太一","duties":duties}}},"seen":{}})
        .to_string()
    }

    #[test]
    fn parse_all_subcommands() {
        assert_eq!(p("ls"), Ok((What::Ls { device: None }, false)));
        assert_eq!(p("ls --device 250068177 --json"), Ok((What::Ls { device: Some("250068177".into()) }, true)));
        assert_eq!(p("show svc:250068177:asr --json"), Ok((What::Show { id: "svc:250068177:asr".into() }, true)));
        assert_eq!(p("log"), Ok((What::Log { id: None, since: None }, false)));
        assert_eq!(
            p("log host:250068177 --since 2026-12-01 --json"),
            Ok((What::Log { id: Some("host:250068177".into()), since: Some("2026-12-01".into()) }, true))
        );
        assert_eq!(p("put --json"), Ok((What::Put, true)));
        assert_eq!(p("rm svc:250068177:asr"), Ok((What::Rm { id: "svc:250068177:asr".into() }, false)));
        assert_eq!(
            p("duty add terms 这台的终端归我管 --approved 2026-12-10"),
            Ok((What::DutyAdd { name: "terms".into(), text: "这台的终端归我管".into(), approved: "2026-12-10".into() }, false))
        );
        assert_eq!(p("duty rm terms"), Ok((What::DutyRm { name: "terms".into() }, false)));
        assert_eq!(p("check --json"), Ok((What::Check, true)));
        assert_eq!(p("scan"), Ok((What::Scan, false)));
        // Wrong.
        assert!(p("duty add terms 这台的终端归我管").is_err(), "--approved is a must");
        assert!(p("").is_err());
        assert!(p("push").is_err());
        assert!(p("show").is_err());
        assert!(p("show nope").is_err());
        assert!(p("rm").is_err());
        assert!(p("log --since 12/01").is_err());
        assert!(p("ls --device").is_err());
        assert!(p("ls --nope").is_err());
        assert!(p("put x").is_err());
        assert!(p("duty").is_err());
        assert!(p("duty rm").is_err());
        assert!(p("check x").is_err());
        // The usage has spec §7's nine lines, and the whole usage has them too.
        assert_eq!(USAGE.lines().count(), 9);
        assert!(crate::args::USAGE.contains(USAGE));
    }

    #[tokio::test]
    async fn put_refuses_other_device() {
        let (url, seen) = serve(vec![ok_json(r#"{"v":1}"#)]).await;
        let mut rec: Value = serde_json::from_str(SVC).unwrap();
        rec["device"] = json!("111111111");
        let s = put(&Ok(url), &me(), &rec.to_string(), false).await;
        assert_eq!(s.code, 1);
        assert!(s.err.contains("本机"), "{}", s.err);
        assert!(seen.lock().unwrap().is_empty(), "nothing is sent");
    }

    #[tokio::test]
    async fn put_fills_device_and_sends_whole_record() {
        let (url, seen) = serve(vec![ok_json(r#"{"v":3}"#)]).await;
        let s = put(&Ok(url), &me(), SVC, false).await;
        assert_eq!(s.code, 0, "{}", s.err);
        assert!(s.out.contains("svc:250068177:asr") && s.out.contains('3'), "{}", s.out);
        let req = seen.lock().unwrap()[0].clone();
        assert!(req.starts_with("PUT /who/v1/entry/svc:250068177:asr HTTP/1.1\r\n"), "{req}");
        assert_eq!(body_of(&req)["device"], json!("250068177"));
        // No Host: no owner.
        let no_host = Me { host: None, ..me() };
        let s = put(&Ok("http://127.0.0.1:1".into()), &no_host, SVC, false).await;
        assert_eq!((s.code, s.err.as_str()), (1, "这台没有 Host，服务没有主"));
        // A record missing a field is said so, and not sent.
        let s = put(&Ok("http://127.0.0.1:1".into()), &me(), r#"{"name":"asr"}"#, false).await;
        assert!(s.code == 1 && s.err.contains("title"), "{}", s.err);
    }

    #[tokio::test]
    async fn ls_falls_back_to_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(vec![ok_json(&all_with(1, json!([])))]).await;
        let s = ls(&Ok(url), None, false, dir.path(), 1_797_218_400_000).await;
        assert_eq!(s.code, 0, "{}", s.err);
        assert!(s.out.contains("森·太一"), "{}", s.out);
        assert!(!s.out.starts_with("中心服务连不上"));
        // Then the center service is gone: the copy, said so on the first line.
        let s = ls(&Ok("http://127.0.0.1:1".into()), None, false, dir.path(), 1_797_218_500_000).await;
        assert_eq!(s.code, 0, "{}", s.err);
        assert!(s.out.starts_with("中心服务连不上，这是"), "{}", s.out);
        assert!(s.out.contains("森·太一"));
        // The local service not answering is the same.
        let s = ls(&Err(Why::NoService), None, false, dir.path(), 1_797_218_500_000).await;
        assert!(s.code == 0 && s.out.starts_with("中心服务连不上，这是"));
        // No copy: a failure.
        let empty = tempfile::tempdir().unwrap();
        let s = ls(&Ok("http://127.0.0.1:1".into()), None, false, empty.path(), 1).await;
        assert_eq!(s.code, 1);
        assert!(s.out.is_empty() && !s.err.is_empty());
    }

    #[tokio::test]
    async fn ls_device_filters_before_rendering() {
        let all = json!({"store":"s","seq":2,"entries":{
            "host:250068177":{"v":1,"at":1,"rec":{"device":"250068177","device_name":"MacBook Pro","name":"森·太一","duties":[]}},
            "host:111111111":{"v":1,"at":1,"rec":{"device":"111111111","device_name":"公司 Mac","name":"小林","duties":[]}}},"seen":{}});
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(vec![ok_json(&all.to_string()), ok_json(&all.to_string()), ok_json(&all.to_string())]).await;
        let u = Ok(url);
        let s = ls(&u, Some("111111111"), false, dir.path(), 2).await;
        assert!(s.out.contains("小林") && !s.out.contains("森·太一"), "{}", s.out);
        let s = ls(&u, Some("公司 Mac"), true, dir.path(), 2).await;
        let v: Value = serde_json::from_str(&s.out).unwrap();
        assert_eq!(v["entries"].as_object().unwrap().keys().collect::<Vec<_>>(), ["host:111111111"]);
        let s = ls(&u, Some("222222222"), false, dir.path(), 2).await;
        assert_eq!(s.code, 1);
    }

    /// name-line: an entry whose names have a line break in them (U+2028) is listed on one line, `--json` too, and
    /// found by the name as it shows.
    #[tokio::test]
    async fn ls_shows_names_on_one_line() {
        let all = json!({"store":"s","seq":2,"entries":{
            "host:785642303":{"v":1,"at":1,"rec":{"device":"785642303","device_name":"Mac\u{2028}mini","name":"小三\u{2028}xi 小加","duties":[]}}},"seen":{}});
        let dir = tempfile::tempdir().unwrap();
        let (url, _) = serve(vec![ok_json(&all.to_string()), ok_json(&all.to_string())]).await;
        let u = Ok(url);
        let s = ls(&u, None, false, dir.path(), 2).await;
        assert!(s.out.contains("小三 xi 小加") && s.out.contains("Mac mini"), "{}", s.out);
        assert!(!s.out.contains(['\u{2028}', '\u{2029}']), "{:?}", s.out);
        let s = ls(&u, Some("小三 xi 小加"), true, dir.path(), 2).await;
        assert_eq!(s.code, 0, "{}", s.err);
        assert!(!s.out.contains('\u{2028}') && !s.out.contains(&format!("{}u2028", '\\')), "{}", s.out);
        let v: Value = serde_json::from_str(&s.out).unwrap();
        assert_eq!(v["entries"]["host:785642303"]["rec"]["name"], "小三 xi 小加");
    }

    #[tokio::test]
    async fn put_offline_fails() {
        for url in [Ok("http://127.0.0.1:1".to_string()), Err(Why::Offline("x".into()))] {
            let s = put(&url, &me(), SVC, false).await;
            assert_eq!(s.code, 1);
            assert_eq!(s.err, "中心服务连不上，没写进去，连上后再来一次");
            let s = duty_add(&url, &me(), "terms", "终端归我管", "2026-12-10", day("2026-12-14"), false).await;
            assert_eq!(s.code, 1);
            assert_eq!(s.err, "中心服务连不上，没写进去，连上后再来一次");
        }
    }

    #[tokio::test]
    async fn duty_add_retries_once_on_409() {
        let a = json!({"id":"terms","text":"终端归我管","approved":"2026-12-10"});
        let b = json!({"id":"notes","text":"笔记归我管","approved":"2026-12-11"});
        let (url, seen) =
            serve(vec![ok_json(&all_with(1, json!([a]))), conflict(r#"{"v":2}"#), ok_json(&all_with(2, json!([a, b]))), ok_json(r#"{"v":3}"#)])
                .await;
        let s = duty_add(&Ok(url), &me(), "asr", "转文字归我管", "2026-12-14", day("2026-12-14"), false).await;
        assert_eq!(s.code, 0, "{}", s.err);
        let reqs = seen.lock().unwrap().clone();
        assert_eq!(reqs.len(), 4);
        assert!(reqs[1].starts_with("PUT /who/v1/entry/host:250068177?base=1 "), "{}", reqs[1]);
        assert!(reqs[3].starts_with("PUT /who/v1/entry/host:250068177?base=2 "), "{}", reqs[3]);
        let ids: Vec<Value> = body_of(&reqs[3])["duties"].as_array().unwrap().iter().map(|d| d["id"].clone()).collect();
        assert_eq!(ids, [json!("terms"), json!("notes"), json!("asr")]);
    }

    #[tokio::test]
    async fn duty_add_gives_up_after_two_409() {
        let (url, _) = serve(vec![ok_json(&all_with(1, json!([]))), conflict(r#"{"v":2}"#), ok_json(&all_with(2, json!([]))), conflict(r#"{"v":3}"#)]).await;
        let s = duty_add(&Ok(url), &me(), "asr", "转文字归我管", "2026-12-14", day("2026-12-14"), false).await;
        assert_eq!((s.code, s.err.as_str()), (1, "目录刚被改过，再试一次"));
    }

    #[tokio::test]
    async fn first_duty_builds_the_host_entry() {
        let empty = json!({"store":"s","seq":0,"entries":{},"seen":{}}).to_string();
        let (url, seen) = serve(vec![ok_json(&empty), ok_json(r#"{"v":1}"#)]).await;
        let s = duty_add(&Ok(url), &me(), "terms", "终端归我管", "2026-12-14", day("2026-12-14"), false).await;
        assert_eq!(s.code, 0, "{}", s.err);
        let req = seen.lock().unwrap()[1].clone();
        assert!(req.starts_with("PUT /who/v1/entry/host:250068177?base=0 "), "{req}");
        assert_eq!(
            body_of(&req),
            json!({"device":"250068177","device_name":"MacBook Pro","name":"森·太一",
                   "duties":[{"id":"terms","text":"终端归我管","approved":"2026-12-14"}]})
        );
        // A date after today is refused before anything is sent.
        let s = duty_add(&Ok("http://127.0.0.1:1".into()), &me(), "terms", "终端归我管", "2026-12-15", day("2026-12-14"), false).await;
        assert!(s.code == 1 && s.err.contains("不能晚于今天"), "{}", s.err);
    }

    #[tokio::test]
    async fn old_center_says_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let nf = || reply("404 Not Found", r#"{"error":"not found"}"#);
        let (url, _) = serve(vec![nf(), nf(), nf()]).await;
        let u = Ok(url);
        let s = ls(&u, None, false, dir.path(), 1).await;
        assert_eq!(s.code, 1);
        assert!(s.err.contains("先升级中心服务"), "{}", s.err);
        let s = put(&u, &me(), SVC, false).await;
        assert!(s.code == 1 && s.err.contains("先升级中心服务"), "{}", s.err);
        let s = duty_add(&u, &me(), "asr", "转文字归我管", "2026-12-14", day("2026-12-14"), false).await;
        assert!(s.code == 1 && s.err.contains("先升级中心服务"), "{}", s.err);
    }

    #[tokio::test]
    async fn too_large_and_full_are_told_apart() {
        let (url, _) = serve(vec![reply("413 Payload Too Large", r#"{"error":"too large"}"#), reply("413 Payload Too Large", r#"{"error":"too many entries"}"#)]).await;
        let u = Ok(url);
        let s = put(&u, &me(), SVC, false).await;
        assert!(s.code == 1 && s.err.contains("太大") && s.err.contains("svc:250068177:asr"), "{}", s.err);
        let s = put(&u, &me(), SVC, false).await;
        assert!(s.code == 1 && s.err.contains("目录满了"), "{}", s.err);
    }

    #[test]
    fn check_and_scan_lines() {
        // The local service's reply: `up` null is what could not be told this time.
        let r = json!({"ok":true,"rows":[
            {"id":"svc:250068177:asr","title":"语音转文字","up":true,"note":"端口 8790 连得上"},
            {"id":"svc:250068177:ocr","title":"识字","up":false,"note":"没有叫「ocr」的终端"},
            {"id":"svc:250068177:web","title":"网页","up":null,"note":"有 2 个终端叫「web」，认不准"},
            {"id":"svc:250068177:x","title":"","up":null,"note":""}],"reported":true});
        assert_eq!(
            said_check(&r).out,
            "语音转文字  在跑（端口 8790 连得上）\n识字  停了（没有叫「ocr」的终端）\n网页  有 2 个终端叫「web」，认不准\nsvc:250068177:x  认不准\n已报给目录\n"
        );
        let r = json!({"ok":true,"rows":[{"id":"svc:250068177:asr","title":"语音转文字","up":true,"note":""}],"reported":false,"why":"offline"});
        assert_eq!(said_check(&r).out, "语音转文字  在跑\n没报给目录：中心服务连不上，下一轮再报\n");
        let r = json!({"ok":true,"rows":[{"id":"svc:250068177:asr","title":"语音转文字","up":true,"note":""}],"reported":false,"why":"too_old"});
        assert!(said_check(&r).out.ends_with("没报给目录：中心服务的版本还没有能力目录，要先升级中心服务那台\n"));
        let s = said_check(&json!({"ok":true,"rows":[],"reported":true}));
        assert_eq!((s.code, s.out.as_str()), (0, "目录里本机还没有服务，没有要核对的\n"));
        let s = said_check(&json!({"ok":true,"rows":[],"reported":false,"why":"no_center"}));
        assert_eq!((s.code, s.out.as_str()), (0, "没核对：没有在用中心服务\n"));
        let r = json!({"ok":true,"supported":true,"ports":[
            {"port":8790,"pid":4242,"comm":"python3","term":"asr","app":null},
            {"port":5173,"pid":77,"comm":"node","term":null,"app":"Code"},
            {"port":9000,"pid":1,"comm":"x","term":null,"app":null}]});
        assert_eq!(said_scan(&r).out, ":8790  python3 (4242)  终端「asr」\n:5173  node (77)  app「Code」\n:9000  x (1)\n");
        assert_eq!(said_scan(&json!({"ok":true,"supported":true,"ports":[]})).out, "没有目录里还没记的端口\n");
        let s = said_scan(&json!({"ok":true,"supported":false,"ports":[]}));
        assert_eq!((s.code, s.out.as_str()), (0, "这台还不支持\n"));
    }

    #[tokio::test]
    async fn rm_only_this_devices_services() {
        let (url, seen) = serve(vec![ok_json(r#"{"v":4}"#)]).await;
        let u = Ok(url);
        assert_eq!(rm(&u, &me(), "svc:111111111:asr", false).await.code, 1);
        assert_eq!(rm(&u, &me(), "host:250068177", false).await.code, 1);
        assert!(seen.lock().unwrap().is_empty());
        let s = rm(&u, &me(), "svc:250068177:asr", false).await;
        assert_eq!(s.code, 0, "{}", s.err);
        assert!(seen.lock().unwrap()[0].starts_with("DELETE /who/v1/entry/svc:250068177:asr HTTP/1.1\r\n"));
    }
}
