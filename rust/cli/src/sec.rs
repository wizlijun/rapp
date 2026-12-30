//! `rapp sec scan [--since 24h] [--json] [--relay-audit <文件> [--tenant <id>]]` (security check spec 2026-12-28 §5.2,
//! phase 1): what the relay saw of this family, through the rules L1, L2, L4 and A3.
//!
//! Without `--relay-audit` it asks the service (`sec_scan`), which asks the relay. With it, it reads an admin's export
//! of the relay's audit (`rapp-relay audit`, one JSON line each) and runs the rules here: no service, no relay.
//!
//! Phase 2 (plan 2026-12-30 Task 11): `rapp sec on|off|status|ls|show|ok|quiet|mine`, each one IPC call to the service
//! (`sec_on`…); `on`, `off`, `ok`, `quiet` and `mine` change things and go with the owner's token.
//!
//! Phase 3: `rapp sec crew <会话>` / `--off` (the Host puts its security crew on duty) and `rapp sec note <编号> <说明>
//! [--push]` (that crew's note for a finding it was given); neither wants the owner's token: the service tells who asks by
//! the process.
//!
//! Phase 4: `rapp sec revoke <设备> [--yes]`: the owner revokes a device of the family through the relay (`sec_revoke`,
//! owner only); in a terminal it asks first, elsewhere it wants `--yes`.
//!
//! What it prints names full IP addresses and device names: for this machine's own terminal only.

use crate::ipc;
use crate::out::Out;
use rapp_sec::digest::{from_export, parse_lines, tenant_of, MAX_SINCE_MIN};
use rapp_sec::{scan, time, Known, Report};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long the service has to answer: it asks the relay, page by page.
const WAIT: Duration = Duration::from_secs(60);
/// `sec_on` from off learns from what there is: the relay's digest and every computer's 30 days (20 s each at most).
const ON_WAIT: Duration = Duration::from_secs(90);
/// The rest only read or write this machine's files.
const CALL: Duration = Duration::from_secs(10);
/// `--days` of `ls` (the service keeps 90 days) and of `ok`.
const LS_DAYS_MAX: u32 = 90;
const OK_DAYS_MAX: u32 = 365;
const USAGE_LINE: &str = "用法：rapp sec scan|on|off|status|ls|show|ok|quiet|mine|crew|note|revoke（rapp --help 里有每一条的写法）";
/// `sec_revoke` asks the relay.
const REVOKE_WAIT: Duration = Duration::from_secs(30);
const OLD_SERVICE: &str = "本机的 rApp 服务版本旧，还不会安全巡检";

/// `rapp sec …`: what was asked, and whether as JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct Sec {
    pub what: What,
    pub json: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Scan(Scan),
    /// `every_h`: hours between asking the other computers; `daily`: `HH:MM` of the morning report; `take`: from
    /// whoever sums up now.
    On { every_h: Option<u32>, daily: Option<String>, take: bool },
    Off,
    Status,
    /// `level`: 高, 中 or 低.
    Ls { level: Option<String>, days: Option<u32> },
    Show { id: String },
    Ok { id: String, days: Option<u32> },
    Quiet { id: String },
    Mine { fp8: String },
    /// `term`: the terminal to put on duty (its id, number or name); none with `--off`.
    Crew { term: Option<String> },
    Note { id: String, text: String, push: bool },
    /// `target`: the device's ID, name or fingerprint (prefix); `yes`: without asking first.
    Revoke { target: String, yes: bool },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scan {
    pub since_min: Option<u32>,
    pub json: bool,
    pub relay_audit: Option<PathBuf>,
    pub tenant: Option<String>,
}

/// `30m`, `24h`, `2d` in minutes, at most 48 hours.
pub fn parse_since(s: &str) -> Result<u32, String> {
    let bad = || format!("--since 要写成 30m、24h 或 2d 这样，最多 48h：{s}");
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit()).ok_or_else(bad)?);
    let n: u32 = n.parse().map_err(|_| bad())?;
    let min = match unit {
        "m" => n,
        "h" => n.checked_mul(60).ok_or_else(bad)?,
        "d" => n.checked_mul(1440).ok_or_else(bad)?,
        _ => return Err(bad()),
    };
    if min == 0 || min > MAX_SINCE_MIN {
        return Err(bad());
    }
    Ok(min)
}

/// `6h` in hours, 1 to 24: how often the other computers are asked.
pub fn parse_every(s: &str) -> Result<u32, String> {
    let bad = || format!("--every 要写成 6h 这样，1h 到 24h：{s}");
    let n: u32 = s.strip_suffix('h').filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).ok_or_else(bad)?.parse().map_err(|_| bad())?;
    if (1..=24).contains(&n) {
        Ok(n)
    } else {
        Err(bad())
    }
}

/// `08:30`: two digits each, as the service keeps it (`8:30` is not taken).
pub fn parse_daily(s: &str) -> Result<String, String> {
    let bad = || format!("--daily 要写成 08:30 这样，两位小时、两位分钟：{s}");
    let b = s.as_bytes();
    if b.len() != 5 || b[2] != b':' || ![0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit()) {
        return Err(bad());
    }
    let (h, m): (u32, u32) = (s[..2].parse().map_err(|_| bad())?, s[3..].parse().map_err(|_| bad())?);
    if h < 24 && m < 60 {
        Ok(s.to_string())
    } else {
        Err(bad())
    }
}

/// 高, 中 or 低, nothing else.
pub fn parse_level(s: &str) -> Result<String, String> {
    use rapp_sec::finding::{HIGH, LOW, MEDIUM};
    if [HIGH, MEDIUM, LOW].contains(&s) {
        Ok(s.to_string())
    } else {
        Err(format!("--level 只能是 高、中 或 低：{s}"))
    }
}

fn parse_days(s: &str, max: u32) -> Result<u32, String> {
    s.parse::<u32>().ok().filter(|d| (1..=max).contains(d)).ok_or_else(|| format!("--days 要在 1 到 {max} 之间：{s}"))
}

/// The first 8 hex digits of a fingerprint, in small letters.
pub fn parse_fp8(s: &str) -> Result<String, String> {
    if s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(s.to_ascii_lowercase())
    } else {
        Err(format!("要写指纹的前 8 位（0-9、a-f）：{s}"))
    }
}

/// The words after `rapp sec`.
pub fn parse(args: &[String]) -> Result<Sec, String> {
    let Some(sub) = args.first().map(String::as_str) else { return Err(USAGE_LINE.into()) };
    if sub == "scan" {
        let s = parse_scan(&args[1..])?;
        return Ok(Sec { json: s.json, what: What::Scan(s) });
    }
    if !["on", "off", "status", "ls", "show", "ok", "quiet", "mine", "crew", "note", "revoke"].contains(&sub) {
        return Err(format!("不认识的命令：sec {sub}\n{USAGE_LINE}"));
    }
    let (mut json, mut take, mut push, mut off, mut yes) = (false, false, false, false, false);
    let (mut every_h, mut daily, mut level, mut days) = (None, None, None, None);
    let mut words: Vec<&str> = Vec::new();
    let mut it = args[1..].iter();
    while let Some(a) = it.next() {
        let mut value = |what: &str| it.next().map(String::as_str).ok_or_else(|| format!("{a} 后面要写{what}"));
        match (sub, a.as_str()) {
            (_, "--json") => json = true,
            ("on", "--every") => every_h = Some(parse_every(value("间隔，比如 6h")?)?),
            ("on", "--daily") => daily = Some(parse_daily(value("早报的时刻，比如 08:30")?)?),
            ("on", "--take") => take = true,
            ("note", "--push") => push = true,
            ("crew", "--off") => off = true,
            ("revoke", "--yes") => yes = true,
            ("ls", "--level") => level = Some(parse_level(value("高、中 或 低")?)?),
            ("ls", "--days") => days = Some(parse_days(value("几天")?, LS_DAYS_MAX)?),
            ("ok", "--days") => days = Some(parse_days(value("几天")?, OK_DAYS_MAX)?),
            (_, o) if o.starts_with('-') => return Err(format!("不认识的选项：{o}")),
            (_, w) => words.push(w),
        }
    }
    let one = |what: &str| match words.as_slice() {
        [w] => Ok(w.to_string()),
        [] => Err(format!("rapp sec {sub} 后面要写{what}")),
        [_, extra, ..] => Err(format!("多写了：{extra}")),
    };
    let none = || match words.first() {
        Some(extra) => Err(format!("多写了：{extra}")),
        None => Ok(()),
    };
    let what = match sub {
        "on" => none().map(|_| What::On { every_h, daily, take })?,
        "off" => none().map(|_| What::Off)?,
        "status" => none().map(|_| What::Status)?,
        "ls" => none().map(|_| What::Ls { level, days })?,
        "show" => What::Show { id: one("发现编号")? },
        "ok" => What::Ok { id: one("发现编号")?, days },
        "quiet" => What::Quiet { id: one("发现编号")? },
        "mine" => What::Mine { fp8: parse_fp8(&one("指纹的前 8 位")?)? },
        "crew" if off => none().map(|_| What::Crew { term: None })?,
        "crew" => What::Crew { term: Some(one("终端（rapp term ls 里的编号或名字），或者 --off")?) },
        "revoke" => What::Revoke { target: one("设备（编号、名字或指纹前缀）")?, yes },
        _ => match words.split_first() {
            Some((id, text)) if !text.is_empty() => What::Note { id: id.to_string(), text: text.join(" "), push },
            Some(_) => return Err("rapp sec note 后面要写说明：rapp sec note <发现编号> <说明> [--push]".into()),
            None => return Err("rapp sec note 后面要写发现编号和说明".into()),
        },
    };
    Ok(Sec { what, json })
}

/// The words after `rapp sec scan`.
pub fn parse_scan(args: &[String]) -> Result<Scan, String> {
    let mut s = Scan::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => s.json = true,
            "--since" => s.since_min = Some(parse_since(it.next().ok_or("--since 后面要写多久，比如 24h")?)?),
            "--relay-audit" => s.relay_audit = Some(PathBuf::from(it.next().ok_or("--relay-audit 后面要写导出的审计文件")?)),
            "--tenant" => s.tenant = Some(it.next().ok_or("--tenant 后面要写是哪一家")?.clone()),
            other => return Err(format!("不认识的选项：{other}")),
        }
    }
    if s.tenant.is_some() && s.relay_audit.is_none() {
        return Err("--tenant 只和 --relay-audit 一起用".into());
    }
    Ok(s)
}

/// What this machine knows of the family's devices: the names by ID (the center's list, the hub's hosts) and the
/// fingerprints of the hosts added here.
pub fn known_here(local: &Path) -> Known {
    let read = |f: &str| -> Value { std::fs::read(local.join(f)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
    let mut names: HashMap<String, String> = HashMap::new();
    let mut mine: HashSet<String> = HashSet::new();
    for h in read("hosts.json").as_array().into_iter().flatten() {
        if let (Some(id), Some(name)) = (h["id"].as_str(), h["name"].as_str()) {
            names.insert(id.into(), name.into());
        }
        if let Some(fp) = h["fp"].as_str() {
            mine.insert(fp.into());
        }
    }
    if let Some(m) = read("device-names.json")["names"].as_object() {
        for (id, e) in m {
            if let Some(n) = e["name"].as_str() {
                names.insert(id.clone(), n.into());
            }
        }
    }
    Known { names, mine, since: None }
}

/// The report of an export's text. Without `tenant`, an export of several families is read as the one `own_fp` (this
/// machine) is in.
pub fn from_file(text: &str, tenant: Option<&str>, own_fp: Option<&str>, since_min: Option<u32>, known: Known) -> Result<Report, String> {
    let lines = parse_lines(text);
    let mine = match (tenant, own_fp) {
        (None, Some(fp)) => tenant_of(&lines, fp),
        _ => None,
    };
    let (mut d, _) = from_export(&lines, tenant.or(mine.as_deref()))?;
    let mut known = known;
    if let Some(m) = since_min {
        let since = time::now().saturating_sub(u64::from(m) * 60);
        d.keep_since(since);
        known.since = Some(since);
    }
    Ok(scan(&d, &known, "中继审计（管理员导出）"))
}

/// A stored UTC time as this machine's local time.
fn local_time(t: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(t) {
        Ok(d) => d.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string(),
        Err(_) => t.to_string(),
    }
}

pub async fn run(s: Sec) {
    match s.what {
        What::Scan(scan) => run_scan(scan).await,
        what => ask(what, s.json).await,
    }
}

/// The IPC command for one of phase 2's (`scan` is not one): without the owner's token.
pub fn request(w: &What) -> Value {
    let mut c = match w {
        What::Scan(_) => json!({"cmd": "sec_scan"}),
        What::On { .. } => json!({"cmd": "sec_on"}),
        What::Off => json!({"cmd": "sec_off"}),
        What::Status => json!({"cmd": "sec_status"}),
        What::Ls { .. } => json!({"cmd": "sec_ls"}),
        What::Show { id } => json!({"cmd": "sec_show", "id": id}),
        What::Ok { id, .. } => json!({"cmd": "sec_ok", "id": id}),
        What::Quiet { id } => json!({"cmd": "sec_quiet", "id": id}),
        What::Mine { fp8 } => json!({"cmd": "sec_mine", "fp8": fp8}),
        What::Crew { term: Some(t) } => json!({"cmd": "sec_crew", "term": t}),
        What::Crew { term: None } => json!({"cmd": "sec_crew", "off": true}),
        What::Note { id, text, push } => json!({"cmd": "sec_note", "id": id, "text": text, "push": push}),
        What::Revoke { target, .. } => json!({"cmd": "sec_revoke", "target": target}),
    };
    match w {
        What::On { every_h, daily, take } => {
            if let Some(h) = every_h {
                c["every_h"] = json!(h);
            }
            if let Some(d) = daily {
                c["daily"] = json!(d);
            }
            if *take {
                c["take"] = json!(true);
            }
        }
        What::Ls { level, days } => {
            if let Some(l) = level {
                c["level"] = json!(l);
            }
            if let Some(d) = days {
                c["days"] = json!(d);
            }
        }
        What::Ok { days: Some(d), .. } => c["days"] = json!(d),
        _ => {}
    }
    c
}

/// The commands that change things: the service takes them only with the owner's token.
pub fn owner_only(w: &What) -> bool {
    matches!(w, What::On { .. } | What::Off | What::Ok { .. } | What::Quiet { .. } | What::Mine { .. } | What::Revoke { .. })
}

/// Why the service's reply is a failure, in words, with the error code and what else goes into `--json`.
pub fn failure(v: &Value) -> Option<(&'static str, String, Value)> {
    if v["ok"] == true {
        return None;
    }
    let e = v["error"].as_str().unwrap_or("服务没有回答");
    // `sec_revoke`'s codes come with the service's own words.
    const REVOKE: [&str; 8] = ["old_relay", "no_relay", "not_computer", "own_device", "unknown_device", "ambiguous", "limit", "failed"];
    if let (Some(code), Some(msg)) = (REVOKE.iter().find(|c| **c == e), v["msg"].as_str()) {
        return Some((code, msg.to_string(), json!({})));
    }
    Some(match e {
        "unknown cmd" | "unknown command" => ("failed", OLD_SERVICE.into(), json!({})),
        ipc::OWNER_REFUSED => ("not_owner", ipc::OWNER_ONLY_LINE.into(), json!({})),
        "held" => ("held", held_line(&v["summarizer"]), json!({"summarizer": v["summarizer"]})),
        "busy" => ("busy", "安全巡检正在跑，等一会儿再试".into(), json!({})),
        "not_host" => ("not_host", "只有 Host 能登记安全巡检小弟（你自己在 rApp 里或自己的终端里也行）".into(), json!({})),
        "risk" => ("risk", "这个终端标了外部风险，不能当安全巡检小弟".into(), json!({})),
        "not_summarizer" => match v["summarizer"].is_object() {
            true => ("not_summarizer", format!("这台不在汇总。到 {} 上登记", who_name(&v["summarizer"])), json!({"summarizer": v["summarizer"]})),
            false => ("not_summarizer", "这台不在汇总。先在这台打开定时巡检：rapp sec on".into(), json!({})),
        },
        "no_term" => ("no_term", "找不到这个终端。rapp term ls 看看它的编号".into(), json!({})),
        "is_host" => ("is_host", "Host 自己不能当安全巡检小弟。先开一个小弟，再登记它".into(), json!({})),
        "not_crew" => ("not_crew", "只有当班的安全巡检小弟能交说明（Host 用 rapp sec crew 登记）".into(), json!({})),
        "not_given" => ("not_given", "这条发现没交给过你，或者已经过了 7 天".into(), json!({})),
        "text" => ("failed", "说明是空的".into(), json!({})),
        _ => ("failed", format!("没有成功：{e}"), json!({})),
    })
}

/// `sec_on` without `--take` while another computer holds the lease.
pub fn held_line(who: &Value) -> String {
    format!("现在是 {} 在查。要换到这台，加 --take", who_name(who))
}

/// A `{device, name}`: its name, else its ID.
fn who_name(who: &Value) -> String {
    match (who["name"].as_str().filter(|n| !n.is_empty()), who["device"].as_str()) {
        (Some(n), _) => n.to_string(),
        (None, Some(d)) => format!("编号 {d}"),
        (None, None) => "另一台电脑".into(),
    }
}

/// 「1 件高、2 件中、5 件低」 of a `{high, medium, low}`.
fn counts_line(c: &Value) -> String {
    let n = |k: &str| c[k].as_u64().unwrap_or(0);
    format!("{} 件高、{} 件中、{} 件低", n("high"), n("medium"), n("low"))
}

/// The status, whole (`sec_status`) or under `status` (`sec_ls`, and `sec_on` may put it there).
fn status_of(v: &Value) -> &Value {
    if v["status"].is_object() {
        &v["status"]
    } else {
        v
    }
}

/// `rapp sec status`: who sums up, when each part last ran, what was not looked at.
pub fn status_text(s: &Value, at: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut line = |l: String| {
        out.push_str(&l);
        out.push('\n');
    };
    let summer = &s["summarizer"];
    if s["me"] == true {
        line("安全巡检：这台在汇总".into());
    } else if summer.is_object() {
        line(format!("安全巡检：{} 在汇总", who_name(summer)));
        if s["on"] == true {
            line("这台也开着定时巡检，等那台停了就接手".into());
        }
    } else {
        line("安全巡检：谁也没在查。要这台来查：rapp sec on".into());
    }
    let both: Vec<&str> = s["both"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if let Some((last, rest)) = both.split_last().filter(|(_, rest)| !rest.is_empty()) {
        line(format!("{} 和 {last} 都在查，关掉一台", rest.join("、")));
    }
    if s["learning"] == true {
        line("还在熟悉：学满 14 天以前，新情况只记「低」".into());
    }
    for (k, label) in [("digest", "上次问中继"), ("collect", "上次收各台"), ("daily", "上次早报")] {
        if let Some(t) = s["last"][k].as_str().filter(|t| !t.is_empty()) {
            line(format!("{label}：{}", at(t)));
        }
    }
    if let Some(n) = s["fails"].as_u64().filter(|&n| n > 0) {
        line(format!("连着 {n} 次没跑成"));
    }
    if s["crew"].is_object() {
        let c = &s["crew"];
        let name = c["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("一个终端");
        let mut l = format!("安全巡检小弟：{name} 在当班，今天叫了 {}/{} 次", c["used"].as_u64().unwrap_or(0), c["max"].as_u64().unwrap_or(0));
        if let Some(n) = c["waiting"].as_u64().filter(|&n| n > 0) {
            l.push_str(&format!("，{n} 条在等它的说明"));
        }
        if c["missed"].as_u64().unwrap_or(0) >= 2 {
            l.push_str("，最近两次没回");
        }
        line(l);
    }
    if s["open"].is_object() {
        line(format!("还没处理：{}", counts_line(&s["open"])));
    }
    if s["yesterday"].is_object() {
        line(format!("昨天：{}", counts_line(&s["yesterday"])));
    }
    for c in s["coverage"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        line(format!("没查全：{c}"));
    }
    out
}

/// Only the findings at `level` (the service is asked for them too).
fn keep_level(v: &mut Value, level: Option<&str>) {
    if let (Some(l), Some(fs)) = (level, v["findings"].as_array_mut()) {
        fs.retain(|f| f["level"] == l);
    }
}

/// `rapp sec ls`: one line a finding, newest first as the service gives them.
pub fn ls_text(v: &Value, level: Option<&str>, days: u32, at: &dyn Fn(&str) -> String) -> String {
    let fs: Vec<&Value> = v["findings"].as_array().into_iter().flatten().filter(|f| level.is_none_or(|l| f["level"] == l)).collect();
    let mut out = String::new();
    let of = level.map(|l| format!("「{l}」的")).unwrap_or_default();
    if fs.is_empty() {
        out.push_str(&format!("安全巡检：最近 {days} 天没有{of}发现\n"));
    } else {
        out.push_str(&format!("安全巡检：最近 {days} 天{of}发现 {} 件\n", fs.len()));
    }
    for f in &fs {
        let who = serde_json::from_value::<rapp_sec::finding::Subject>(f["subject"].clone()).map(|s| s.who()).unwrap_or_default();
        let s = |k: &str| f[k].as_str().unwrap_or("").to_string();
        let mut row = format!("{}  {}  {}  {}：{}  {}", s("id"), s("level"), s("state"), who, s("title"), at(&s("last")));
        if let Some(h) = f["hint"].as_str() {
            row.push_str(&format!("（{h}）"));
        }
        if let Some(q) = f["quiet_until"].as_str() {
            row.push_str(&format!("（{} 以前别报）", at(q)));
        }
        out.push_str(&row);
        out.push('\n');
    }
    let allow = v["allow"].as_array().map_or(0, Vec::len);
    if allow > 0 {
        out.push_str(&format!("「正常」名单 {allow} 条\n"));
    }
    if !fs.is_empty() {
        out.push_str("看一条的全部证据：rapp sec show <发现编号>\n");
    }
    out
}

/// `rapp sec show`: one finding in full, as phase 1's report prints it, with its state and note.
pub fn show_text(f: &Value, at: &dyn Fn(&str) -> String) -> Result<String, String> {
    let f: rapp_sec::Finding = serde_json::from_value(f.clone()).map_err(|e| format!("服务的回答看不懂：{e}"))?;
    let mut out = Report { findings: vec![f.clone()], coverage: vec![] }.text(at).trim_end().to_string();
    out.push_str(&format!("\n\n- 状态：{}", f.state));
    if let Some(q) = &f.quiet_until {
        out.push_str(&format!("\n- 30 天别报：到 {} 为止，照样记，只是不提醒", at(q)));
    }
    if let Some(n) = &f.note {
        out.push_str(&format!("\n- 说明：{n}"));
    }
    out.push('\n');
    Ok(out)
}

/// What the terminal says for a reply that is `ok`.
pub fn reply_text(w: &What, v: &Value, at: &dyn Fn(&str) -> String) -> Result<String, String> {
    let id_of = |id: &str| v["finding"]["id"].as_str().unwrap_or(id).to_string();
    Ok(match w {
        What::Scan(_) => String::new(),
        What::Status => status_text(status_of(v), at),
        What::On { .. } => format!("定时巡检开了。\n{}", status_text(status_of(v), at)),
        What::Off => format!("定时巡检关了。\n{}", status_text(status_of(v), at)),
        What::Ls { level, days } => ls_text(v, level.as_deref(), days.unwrap_or(7), at),
        What::Show { id } => match &v["finding"] {
            f if f.is_object() => show_text(f, at)?,
            _ => return Err(format!("没有这个发现编号：{id}")),
        },
        What::Ok { id, days } => format!("记成正常：{}，{} 天内同样的事不再报\n", id_of(id), days.unwrap_or(90)),
        What::Quiet { id } => format!("{}：30 天别报。照样记，只是不提醒\n", id_of(id)),
        What::Mine { fp8 } => format!("记下了：{fp8} 是你加的设备\n"),
        What::Crew { term: Some(_) } => {
            let name = v["crew"]["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("这个终端");
            format!("安全巡检小弟登记好了：{name}。有新的「中」「高」时会叫它\n")
        }
        What::Crew { term: None } => "安全巡检小弟撤下了\n".into(),
        What::Note { id, push, .. } => match (*push, v["finding"]["level"].as_str()) {
            (true, Some("中")) => format!("说明交上了：{}。这条「中」会推给东家（一天最多一次）\n", id_of(id)),
            (true, _) => format!("说明交上了：{}。只有「中」才会因为 --push 推出去\n", id_of(id)),
            _ => format!("说明交上了：{}\n", id_of(id)),
        },
        What::Revoke { target, .. } => match v["msg"].as_str() {
            Some(m) => format!("{m}\n"),
            None if v["changed"] == true => format!("已吊销 {target}。它要重新添加才能再用\n"),
            None => format!("{target} 已经吊销过了\n"),
        },
    })
}

/// Whether `rapp sec revoke` asks first: not with `--yes`; in a terminal it does; elsewhere it cannot, and refuses.
pub fn confirm(yes: bool, terminal: bool) -> Result<bool, String> {
    match (yes, terminal) {
        (true, _) => Ok(false),
        (false, true) => Ok(true),
        (false, false) => Err("不在终端里，问不了要不要吊销。确定的话加 --yes".into()),
    }
}

pub fn revoke_question(target: &str) -> String {
    format!("吊销 {target}？吊销以后它要重新添加才能再用。[y/N] ")
}

pub fn said_yes(answer: &str) -> bool {
    matches!(answer.trim(), "y" | "Y" | "yes")
}

/// Control characters out of what goes to the terminal: device names and reasons are written by whoever connects.
pub fn plain(s: &str) -> String {
    s.chars().map(|c| if c.is_control() && c != '\n' { ' ' } else { c }).collect()
}

async fn ask(w: What, json: bool) {
    let out = Out { json };
    let mut cmd = request(&w);
    if owner_only(&w) {
        cmd = match ipc::with_owner(cmd) {
            Ok(c) => c,
            Err(e) if e == ipc::OWNER_ONLY_LINE => out.fail("not_owner", &e, None),
            Err(e) => out.fail("failed", &e, None),
        };
    }
    // The owner may put a crew on duty from anywhere: with their token when this program can read it (the Host cannot;
    // the service knows the Host by its terminal).
    if matches!(w, What::Crew { .. }) {
        if let Ok(c) = ipc::with_owner(cmd.clone()) {
            cmd = c;
        }
    }
    if let What::Revoke { target, yes } = &w {
        match confirm(*yes, std::io::stdin().is_terminal()) {
            Err(e) => out.fail("needs_confirm", &e, None),
            Ok(false) => {}
            Ok(true) => {
                eprint!("{}", plain(&revoke_question(target)));
                let _ = std::io::stderr().flush();
                let mut answer = String::new();
                let _ = std::io::stdin().lock().read_line(&mut answer);
                if !said_yes(&answer) {
                    out.fail("cancelled", "没有吊销", None);
                }
            }
        }
    }
    let wait = match w {
        What::On { .. } | What::Crew { .. } => ON_WAIT,
        What::Revoke { .. } => REVOKE_WAIT,
        _ => CALL,
    };
    let mut v = match ipc::call(cmd, wait).await {
        Ok(v) => v,
        Err(ipc::Gone) => out.fail("not_running", crate::NOT_RUNNING, None),
    };
    if let Some((code, msg, extra)) = failure(&v) {
        out.fail_with(code, &plain(&msg), extra);
    }
    if let What::Ls { level, .. } = &w {
        keep_level(&mut v, level.as_deref());
    }
    match reply_text(&w, &v, &local_time) {
        Ok(t) => out.ok(v, plain(&t).trim_end()),
        Err(e) => out.fail("not_found", &e, None),
    }
}

async fn run_scan(s: Scan) {
    let out = Out { json: s.json };
    let report: Report = match &s.relay_audit {
        Some(path) => {
            let text = match std::fs::read_to_string(path) {
                Ok(t) => t,
                Err(e) => out.fail("failed", &format!("读不了 {}：{e}", path.display()), None),
            };
            // This machine's own fingerprint, from the service when it runs: it tells which family is this one.
            let own = match s.tenant {
                Some(_) => None,
                None => crate::ipc::call(json!({"cmd": "status"}), Duration::from_secs(2)).await.ok().and_then(|v| v["fp"].as_str().map(String::from)),
            };
            match from_file(&text, s.tenant.as_deref(), own.as_deref(), s.since_min, known_here(&crate::ipc::local_dir())) {
                Ok(r) => r,
                Err(e) => out.fail("failed", &e, None),
            }
        }
        None => {
            let mut cmd = json!({"cmd": "sec_scan"});
            if let Some(m) = s.since_min {
                cmd["since"] = m.into();
            }
            let v = match crate::ipc::call(cmd, WAIT).await {
                Ok(v) => v,
                Err(crate::ipc::Gone) => out.fail("not_running", crate::NOT_RUNNING, None),
            };
            if v["ok"] != true {
                let e = v["error"].as_str().unwrap_or("服务没有回答");
                let why = if e == "unknown cmd" || e == "unknown command" { OLD_SERVICE } else { e };
                out.fail("failed", why, None);
            }
            match serde_json::from_value(v["report"].clone()) {
                Ok(r) => r,
                Err(e) => out.fail("failed", &format!("服务的回答看不懂：{e}"), None),
            }
        }
    };
    let text = report.text(&local_time);
    out.ok(serde_json::to_value(&report).unwrap_or_default(), text.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<Scan, String> {
        match parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())? {
            Sec { what: What::Scan(s), json } => {
                assert_eq!(json, s.json);
                Ok(s)
            }
            other => Err(format!("not a scan: {other:?}")),
        }
    }

    fn q(args: &[&str]) -> Result<Sec, String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn w(args: &[&str]) -> What {
        q(args).unwrap().what
    }

    /// Times as they are stored, for tests that do not care about this machine's zone.
    fn raw(t: &str) -> String {
        t.to_string()
    }

    #[test]
    fn every_daily_level_fp8() {
        assert_eq!(parse_every("6h"), Ok(6));
        assert_eq!(parse_every("1h"), Ok(1));
        assert_eq!(parse_every("24h"), Ok(24));
        for bad in ["", "6", "h", "0h", "25h", "6m", "1d", "-1h", "6 h", "+6h"] {
            assert!(parse_every(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_daily("08:30"), Ok("08:30".into()));
        assert_eq!(parse_daily("23:59"), Ok("23:59".into()));
        for bad in ["8:30", "08:3", "24:00", "08:60", "0830", "08-30", "08:30 ", "ab:cd", "+8:30", "０8:30"] {
            assert!(parse_daily(bad).is_err(), "{bad}");
        }
        for l in ["高", "中", "低"] {
            assert_eq!(parse_level(l), Ok(l.to_string()));
        }
        for bad in ["high", "高高", "", "H", "危"] {
            assert!(parse_level(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_fp8("90B4B70C"), Ok("90b4b70c".into()));
        for bad in ["90b4b70", "90b4b70cd", "90b4b70g", ""] {
            assert!(parse_fp8(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn subcommands_parse() {
        assert_eq!(w(&["on"]), What::On { every_h: None, daily: None, take: false });
        assert_eq!(
            q(&["on", "--every", "6h", "--daily", "08:30", "--take", "--json"]),
            Ok(Sec { what: What::On { every_h: Some(6), daily: Some("08:30".into()), take: true }, json: true })
        );
        assert!(q(&["on", "--daily", "8:30"]).is_err(), "8:30 is not taken");
        assert!(q(&["on", "--every"]).is_err());
        assert_eq!(w(&["off"]), What::Off);
        assert_eq!(w(&["status"]), What::Status);
        assert!(q(&["status", "--json"]).unwrap().json);
        assert_eq!(w(&["ls"]), What::Ls { level: None, days: None });
        assert_eq!(w(&["ls", "--level", "高", "--days", "30"]), What::Ls { level: Some("高".into()), days: Some(30) });
        assert!(q(&["ls", "--level", "high"]).is_err());
        assert!(q(&["ls", "--days", "91"]).is_err(), "90 days are kept");
        assert!(q(&["ls", "--days", "0"]).is_err());
        assert_eq!(w(&["show", "a1b2c3d4e5f6"]), What::Show { id: "a1b2c3d4e5f6".into() });
        assert!(q(&["show"]).is_err());
        assert!(q(&["show", "a", "b"]).is_err());
        assert_eq!(w(&["ok", "a1b2c3d4e5f6"]), What::Ok { id: "a1b2c3d4e5f6".into(), days: None });
        assert_eq!(w(&["ok", "a1b2c3d4e5f6", "--days", "30"]), What::Ok { id: "a1b2c3d4e5f6".into(), days: Some(30) });
        assert_eq!(w(&["quiet", "a1b2c3d4e5f6"]), What::Quiet { id: "a1b2c3d4e5f6".into() });
        assert_eq!(w(&["mine", "90B4B70C"]), What::Mine { fp8: "90b4b70c".into() });
        assert!(q(&["mine", "90b4"]).is_err());
        // Options are only where they belong.
        for bad in [&["off", "--take"][..], &["status", "--level", "高"], &["quiet", "x", "--days", "3"], &["ls", "--every", "6h"], &["off", "x"]] {
            assert!(q(bad).is_err(), "{bad:?}");
        }
        assert!(q(&["crew"]).is_err(), "which terminal");
        assert_eq!(w(&["crew", "安全巡检"]), What::Crew { term: Some("安全巡检".into()) });
        assert_eq!(w(&["crew", "--off"]), What::Crew { term: None });
        assert!(q(&["crew", "--off", "x"]).is_err());
        assert!(q(&["crew", "a", "b"]).is_err());
        assert_eq!(w(&["note", "a1", "是东家换了网"]), What::Note { id: "a1".into(), text: "是东家换了网".into(), push: false });
        assert_eq!(w(&["note", "a1", "像是", "扫编号", "--push"]), What::Note { id: "a1".into(), text: "像是 扫编号".into(), push: true });
        assert!(q(&["note", "a1"]).is_err(), "no note");
        assert!(q(&["note"]).is_err());
        assert!(q(&["ok", "a1", "--push"]).is_err(), "--push is the note's");
        assert!(q(&[]).is_err());
    }

    #[test]
    fn revoke_parses_asks_the_owner_and_says_what_the_service_said() {
        assert_eq!(w(&["revoke", "Duo"]), What::Revoke { target: "Duo".into(), yes: false });
        assert_eq!(q(&["revoke", "938893344", "--yes", "--json"]), Ok(Sec { what: What::Revoke { target: "938893344".into(), yes: true }, json: true }));
        assert!(q(&["revoke"]).is_err(), "which device");
        assert!(q(&["revoke", "a", "b"]).is_err());
        assert!(q(&["ok", "a", "--yes"]).is_err(), "--yes is revoke's");
        assert_eq!(request(&w(&["revoke", "Duo"])), json!({"cmd": "sec_revoke", "target": "Duo"}));
        assert!(owner_only(&w(&["revoke", "Duo"])));
        // The service's words, as they are.
        let (code, msg, _) = failure(&json!({"ok": false, "error": "old_relay", "msg": "中继还没升级，吊销不了"})).unwrap();
        assert_eq!((code, msg.as_str()), ("old_relay", "中继还没升级，吊销不了"));
        for c in ["no_relay", "not_computer", "own_device", "unknown_device", "ambiguous", "limit"] {
            assert_eq!(failure(&json!({"ok": false, "error": c, "msg": "x"})).unwrap().0, c);
        }
        assert_eq!(failure(&json!({"ok": false, "error": "failed", "msg": "吊销没成：relay unreachable"})).unwrap().1, "吊销没成：relay unreachable");
        let t = reply_text(&w(&["revoke", "Duo"]), &json!({"ok": true, "changed": true, "msg": "已吊销 Duo。它要重新添加才能再用"}), &raw).unwrap();
        assert_eq!(t, "已吊销 Duo。它要重新添加才能再用\n");
        let t = reply_text(&w(&["revoke", "Duo"]), &json!({"ok": true, "changed": false}), &raw).unwrap();
        assert_eq!(t, "Duo 已经吊销过了\n");
    }

    #[test]
    fn revoke_asks_first_in_a_terminal_only() {
        assert_eq!(confirm(true, false), Ok(false), "--yes: no question");
        assert_eq!(confirm(true, true), Ok(false));
        assert_eq!(confirm(false, true), Ok(true), "a terminal: asked");
        let e = confirm(false, false).unwrap_err();
        assert!(e.contains("--yes"), "{e}");
        assert_eq!(revoke_question("Duo"), "吊销 Duo？吊销以后它要重新添加才能再用。[y/N] ");
        for yes in ["y", "Y", "yes", " y\n"] {
            assert!(said_yes(yes), "{yes:?}");
        }
        for no in ["", "n", "N", "no", "是", "yy"] {
            assert!(!said_yes(no), "{no:?}");
        }
    }

    #[test]
    fn crew_and_note_requests() {
        assert_eq!(request(&w(&["crew", "7"])), json!({"cmd": "sec_crew", "term": "7"}));
        assert_eq!(request(&w(&["crew", "--off"])), json!({"cmd": "sec_crew", "off": true}));
        assert_eq!(request(&w(&["note", "a1", "说明", "--push"])), json!({"cmd": "sec_note", "id": "a1", "text": "说明", "push": true}));
        assert!(!owner_only(&w(&["crew", "7"])) && !owner_only(&w(&["note", "a1", "x"])), "the Host and its crew run them");
        for (e, code) in [("not_host", "not_host"), ("no_term", "no_term"), ("is_host", "is_host"), ("not_crew", "not_crew"), ("not_given", "not_given")] {
            assert_eq!(failure(&json!({"ok": false, "error": e})).unwrap().0, code);
        }
        let (_, msg, _) = failure(&json!({"ok": false, "error": "not_summarizer", "summarizer": {"device": "2", "name": "PodcastMan"}})).unwrap();
        assert_eq!(msg, "这台不在汇总。到 PodcastMan 上登记");
        let at = |t: &str| t.to_string();
        let on = reply_text(&w(&["crew", "7"]), &json!({"ok": true, "crew": {"name": "安全巡检"}}), &at).unwrap();
        assert_eq!(on, "安全巡检小弟登记好了：安全巡检。有新的「中」「高」时会叫它\n");
        let mid = reply_text(&w(&["note", "a1", "x", "--push"]), &json!({"ok": true, "finding": {"id": "a1", "level": "中"}}), &at).unwrap();
        assert!(mid.contains("会推给东家"), "{mid}");
        let high = reply_text(&w(&["note", "a1", "x", "--push"]), &json!({"ok": true, "finding": {"id": "a1", "level": "高"}}), &at).unwrap();
        assert!(high.contains("只有「中」"), "{high}");
    }

    #[test]
    fn status_says_the_crew() {
        let s = json!({"me": true, "crew": {"name": "安全巡检", "used": 2, "max": 6, "waiting": 3, "missed": 2}});
        let t = status_text(&s, &|t: &str| t.to_string());
        assert!(t.contains("安全巡检小弟：安全巡检 在当班，今天叫了 2/6 次，3 条在等它的说明，最近两次没回"), "{t}");
        assert!(!status_text(&json!({"me": true, "crew": null}), &|t: &str| t.to_string()).contains("小弟"));
    }

    #[test]
    fn requests_and_owner_only() {
        assert_eq!(request(&w(&["status"])), json!({"cmd": "sec_status"}));
        assert_eq!(request(&w(&["ls"])), json!({"cmd": "sec_ls"}));
        assert_eq!(request(&w(&["ls", "--level", "中", "--days", "3"])), json!({"cmd": "sec_ls", "level": "中", "days": 3}));
        assert_eq!(request(&w(&["show", "abc"])), json!({"cmd": "sec_show", "id": "abc"}));
        assert_eq!(request(&w(&["on"])), json!({"cmd": "sec_on"}));
        assert_eq!(
            request(&w(&["on", "--every", "3h", "--daily", "07:00", "--take"])),
            json!({"cmd": "sec_on", "every_h": 3, "daily": "07:00", "take": true})
        );
        assert_eq!(request(&w(&["off"])), json!({"cmd": "sec_off"}));
        assert_eq!(request(&w(&["ok", "abc"])), json!({"cmd": "sec_ok", "id": "abc"}));
        assert_eq!(request(&w(&["ok", "abc", "--days", "30"])), json!({"cmd": "sec_ok", "id": "abc", "days": 30}));
        assert_eq!(request(&w(&["quiet", "abc"])), json!({"cmd": "sec_quiet", "id": "abc"}));
        assert_eq!(request(&w(&["mine", "90b4b70c"])), json!({"cmd": "sec_mine", "fp8": "90b4b70c"}));
        for (args, owner) in [
            (&["on"][..], true),
            (&["off"], true),
            (&["ok", "a"], true),
            (&["quiet", "a"], true),
            (&["mine", "90b4b70c"], true),
            (&["status"], false),
            (&["ls"], false),
            (&["show", "a"], false),
            (&["scan"], false),
        ] {
            assert_eq!(owner_only(&w(args)), owner, "{args:?}");
        }
    }

    #[test]
    fn failures_in_words() {
        assert!(failure(&json!({"ok": true})).is_none());
        let (code, msg, extra) = failure(&json!({"ok": false, "error": "held", "summarizer": {"device": "222222222", "name": "PodcastMan"}})).unwrap();
        assert_eq!((code, msg.as_str()), ("held", "现在是 PodcastMan 在查。要换到这台，加 --take"));
        assert_eq!(extra["summarizer"]["device"], "222222222");
        let (_, msg, _) = failure(&json!({"ok": false, "error": "held", "summarizer": {"device": "222222222", "name": ""}})).unwrap();
        assert_eq!(msg, "现在是 编号 222222222 在查。要换到这台，加 --take");
        assert_eq!(failure(&json!({"ok": false, "error": "owner only"})).unwrap().0, "not_owner");
        assert_eq!(failure(&json!({"ok": false, "error": "unknown cmd"})).unwrap().1, OLD_SERVICE);
        assert_eq!(failure(&json!({"ok": false, "error": "no such finding"})).unwrap().1, "没有成功：no such finding");
        assert_eq!(failure(&json!({})).unwrap().0, "failed");
    }

    fn status() -> Value {
        json!({"on": true, "me": true, "summarizer": {"device": "123456789", "name": "Brece M4"}, "both": [],
            "last": {"digest": "2026-12-30T01:15:00Z", "collect": "2026-12-30T00:00:00Z"}, "fails": 0,
            "coverage": ["PodcastMan 没查到（关机了）"], "yesterday": {"high": 0, "medium": 2, "low": 5},
            "open": {"high": 1, "medium": 2, "low": 5}, "learning": true})
    }

    #[test]
    fn status_says_who_when_and_what_was_missed() {
        let t = status_text(&status(), &raw);
        for want in [
            "安全巡检：这台在汇总",
            "还在熟悉",
            "上次问中继：2026-12-30T01:15:00Z",
            "上次收各台：2026-12-30T00:00:00Z",
            "还没处理：1 件高、2 件中、5 件低",
            "昨天：0 件高、2 件中、5 件低",
            "没查全：PodcastMan 没查到（关机了）",
        ] {
            assert!(t.contains(want), "{want}: {t}");
        }
        assert!(!t.contains("上次早报") && !t.contains("没跑成"), "{t}");
        let mut s = status();
        s["me"] = json!(false);
        s["summarizer"] = json!({"device": "222222222", "name": "PodcastMan"});
        s["fails"] = json!(2);
        let t = status_text(&s, &raw);
        assert!(t.starts_with("安全巡检：PodcastMan 在汇总\n这台也开着定时巡检"), "{t}");
        assert!(t.contains("连着 2 次没跑成"), "{t}");
        let t = status_text(&json!({"on": false, "me": false, "summarizer": null}), &raw);
        assert_eq!(t, "安全巡检：谁也没在查。要这台来查：rapp sec on\n");
        let t = status_text(&json!({"on": true, "me": true, "summarizer": null, "both": ["Brece M4", "PodcastMan"]}), &raw);
        assert!(t.contains("Brece M4 和 PodcastMan 都在查，关掉一台"), "{t}");
        // `sec_ls` and `sec_on` may carry it under `status`.
        let t = reply_text(&What::On { every_h: None, daily: None, take: false }, &json!({"ok": true, "status": status()}), &raw).unwrap();
        assert!(t.starts_with("定时巡检开了。\n安全巡检：这台在汇总"), "{t}");
        let t = reply_text(&What::Status, &json!({"ok": true, "summarizer": null}), &raw).unwrap();
        assert!(t.contains("谁也没在查"), "{t}");
    }

    fn finding(id: &str, level: &str, name: &str) -> Value {
        json!({"id": id, "rule": ["A2"], "level": level, "title": "第一次开了终端", "subject": {"fp8": "90b4b70c", "name": name, "mine": true},
            "from": {"ip": "27.38.1.2", "ip2": "27.38.x.x"}, "count": 3, "first": "2026-12-30T01:00:00Z", "last": "2026-12-30T02:00:00Z",
            "evidence": [{"source": "123456789", "date": "2026-12-30", "n": 3}], "fix": "是你就点「正常」", "actions": ["正常", "30 天别报"],
            "state": "新", "scope": "term"})
    }

    #[test]
    fn ls_one_line_each_and_level_filter() {
        let mut low = finding("bbbbbbbbbbbb", "低", "PodcastMan");
        low["hint"] = json!("还在熟悉");
        low["quiet_until"] = json!("2027-01-29T00:00:00Z");
        let v = json!({"ok": true, "findings": [finding("aaaaaaaaaaaa", "高", "iPhoneDuo"), low], "allow": [{"rule": "L8"}], "status": status()});
        let t = ls_text(&v, None, 7, &raw);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "安全巡检：最近 7 天发现 2 件");
        assert_eq!(lines[1], "aaaaaaaaaaaa  高  新  iPhoneDuo：第一次开了终端  2026-12-30T02:00:00Z");
        assert!(lines[2].starts_with("bbbbbbbbbbbb  低  新  PodcastMan") && lines[2].contains("（还在熟悉）") && lines[2].contains("2027-01-29T00:00:00Z 以前别报"), "{t}");
        assert!(t.contains("「正常」名单 1 条") && t.contains("rapp sec show"), "{t}");
        let t = ls_text(&v, Some("中"), 30, &raw);
        assert_eq!(t, "安全巡检：最近 30 天没有「中」的发现\n「正常」名单 1 条\n");
        let mut v2 = v.clone();
        keep_level(&mut v2, Some("高"));
        assert_eq!(v2["findings"].as_array().unwrap().len(), 1);
        assert_eq!(ls_text(&json!({"ok": true}), None, 7, &raw), "安全巡检：最近 7 天没有发现\n");
    }

    #[test]
    fn show_is_the_whole_finding() {
        let mut f = finding("aaaaaaaaaaaa", "高", "iPhoneDuo");
        f["note"] = json!("小弟说：是东家换了网");
        f["quiet_until"] = json!("2027-01-29T00:00:00Z");
        let t = reply_text(&What::Show { id: "aaaaaaaaaaaa".into() }, &json!({"ok": true, "finding": f}), &raw).unwrap();
        for want in ["安全巡检 · 高", "第一次开了终端", "iPhoneDuo", "27.38.1.2", "发现编号：aaaaaaaaaaaa（A2）", "- 状态：新", "到 2027-01-29T00:00:00Z 为止", "- 说明：小弟说：是东家换了网"] {
            assert!(t.contains(want), "{want}: {t}");
        }
        let e = reply_text(&What::Show { id: "nope".into() }, &json!({"ok": true, "finding": null}), &raw).unwrap_err();
        assert_eq!(e, "没有这个发现编号：nope");
        assert!(show_text(&json!({"id": 1}), &raw).is_err());
    }

    #[test]
    fn done_lines() {
        let f = json!({"ok": true, "finding": finding("aaaaaaaaaaaa", "高", "iPhoneDuo")});
        assert_eq!(reply_text(&w(&["ok", "aaaaaaaaaaaa"]), &f, &raw).unwrap(), "记成正常：aaaaaaaaaaaa，90 天内同样的事不再报\n");
        assert_eq!(reply_text(&w(&["ok", "aaaaaaaaaaaa", "--days", "30"]), &f, &raw).unwrap(), "记成正常：aaaaaaaaaaaa，30 天内同样的事不再报\n");
        assert_eq!(reply_text(&w(&["quiet", "aaaaaaaaaaaa"]), &f, &raw).unwrap(), "aaaaaaaaaaaa：30 天别报。照样记，只是不提醒\n");
        assert_eq!(reply_text(&w(&["mine", "90b4b70c"]), &json!({"ok": true}), &raw).unwrap(), "记下了：90b4b70c 是你加的设备\n");
        assert!(reply_text(&w(&["off"]), &json!({"ok": true, "on": false, "summarizer": null}), &raw).unwrap().starts_with("定时巡检关了。\n"));
    }

    #[test]
    fn control_characters_do_not_reach_the_terminal() {
        assert_eq!(plain("a\u{1b}[2Jb\nc\rd\te"), "a [2Jb\nc d e");
    }

    #[test]
    fn parse_since_and_flags() {
        assert_eq!(parse_since("30m"), Ok(30));
        assert_eq!(parse_since("24h"), Ok(1440));
        assert_eq!(parse_since("2d"), Ok(2880));
        for bad in ["", "3", "0h", "49h", "3d", "1w", "h", "-1h"] {
            assert!(parse_since(bad).is_err(), "{bad}");
        }
        assert_eq!(p(&["scan"]), Ok(Scan::default()));
        let s = p(&["scan", "--since", "6h", "--json", "--relay-audit", "a.jsonl", "--tenant", "default"]).unwrap();
        assert_eq!(s, Scan { since_min: Some(360), json: true, relay_audit: Some("a.jsonl".into()), tenant: Some("default".into()) });
        assert!(p(&[]).is_err());
        assert!(p(&["nope"]).is_err());
        assert!(p(&["scan", "--tenant", "x"]).is_err(), "--tenant alone");
        assert!(p(&["scan", "--nope"]).is_err());
    }

    #[test]
    fn known_here_reads_hosts_and_names() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("hosts.json"), r#"[{"id":"111111111","name":"Brece M4","fp":"bb"},{"id":"2"}]"#).unwrap();
        std::fs::write(d.path().join("device-names.json"), r#"{"names":{"938893344":{"name":"iPhoneDuo"}}}"#).unwrap();
        let k = known_here(d.path());
        assert_eq!(k.names["111111111"], "Brece M4");
        assert_eq!(k.names["938893344"], "iPhoneDuo");
        assert!(k.mine.contains("bb"));
        assert!(known_here(&d.path().join("none")).names.is_empty());
    }

    #[test]
    fn since_cuts_an_export() {
        // The sample is of 2026-12-28; a window of the last hour from now leaves none of it.
        let r = from_file(&rapp_sec::sample::today_text(), None, None, Some(60), Known::default()).unwrap();
        assert!(r.findings.is_empty());
        let r = from_file(&rapp_sec::sample::today_text(), None, None, None, Known::default()).unwrap();
        assert_eq!(r.findings.len(), 1);
    }

    #[test]
    fn own_fingerprint_picks_the_family() {
        let other = r#"{"t":"2026-12-28T06:00:00Z","ev":"connect","tenant":"bbbb","fp":"x","from":"1.1.1.1:1","to":"1","result":"ok"}"#;
        let text = format!("{}{other}\n", rapp_sec::sample::today_text());
        assert!(from_file(&text, None, None, None, Known::default()).is_err(), "two families, none named");
        let r = from_file(&text, None, Some(&rapp_sec::sample::duo_fp()), None, Known::default()).unwrap();
        assert_eq!(r.findings.len(), 1);
        assert!(from_file(&text, Some("bbbb"), None, None, Known::default()).unwrap().findings.is_empty());
    }
}
