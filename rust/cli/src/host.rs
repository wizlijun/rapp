//! `rapp host …` (spec 2026-12-10-rapp-host-cli-design §6): the Host's patrol by hand. The logic is `rapp-patrol`'s; the
//! terminals come from the local IPC's `term_ls`, the reports go out as `rapp emit` sends them.

use crate::ipc::{self, Gone};
use crate::out::Out;
use rapp_patrol::config::{Config, NO_CONFIG};
use rapp_patrol::install::{self, Harness};
use rapp_patrol::rename::{self, Applied, ApplyError, Move, Plan};
use rapp_patrol::tools::PROGRAM_RULE;
use rapp_patrol::round::{self, Emit, Patrol};
use rapp_patrol::summary;
use rapp_patrol::{terms, Now, Row};
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CALL: Duration = Duration::from_secs(30);
/// How long `rapp host send` waits for the service: for another device it takes up to 97 s, after it looked up the
/// terminal it was run in (`far.rs`'s `HOST_SEND_ALL`).
pub(crate) const HOST_SEND_CALL: Duration = Duration::from_secs(110);
/// How long the Host's name is asked of the service.
const NAME_WAIT: Duration = Duration::from_secs(2);
/// The exit code of a patrol after which the Host is to look (as bin/host's).
pub const WAKE: i32 = 10;

#[derive(Debug, PartialEq)]
pub enum What {
    Init,
    Status,
    Diff,
    Decide,
    Rules,
    Emit { key: String, text: String, level: String, force: bool },
    Patrol { dry: bool },
    Install { harness: Harness },
    Profile,
    Cron(crate::host_cron::Cmd),
    /// `rapp host rename` (english-names spec §4.3): without `yes` only the list.
    Rename { yes: bool },
    /// `rapp host lessons` (lesson-used spec §4): how often each numbered lesson was used.
    Lessons,
    /// `rapp host send` (host-send spec §2): `text` to the Host of this device, or of `on`; `wait`: for how many seconds
    /// a Host that cannot take it now is waited for.
    /// `project`: to the Host of that project's project manager instead (`rapp ctx pm`).
    Send { on: Option<String>, project: Option<String>, wait: Option<u64>, text: String },
    /// `rapp host queue` (SF-261217-03): the lines that wait for the Host of this device, or of `on`, while somebody types,
    /// and those that left the queue lately.
    Queue { on: Option<String> },
    /// `rapp host adopt` / `release` (adopt-term spec §2.3): this device's terminal `term` handed to its Host, or (`off`) taken
    /// back; `hold`: how long a person is waited for when one has to allow it.
    Adopt { term: String, off: bool, hold: Option<u64> },
    /// `rapp host tally` (self-appearance spec §10.1): how many things the Host of this device, or of `on`, finished for the
    /// owner, and the list of the last `days` days.
    Tally { on: Option<String>, days: u64 },
    /// `rapp host look` (self-appearance spec §10.3): the switches of the night round and the level lines.
    Look(LookCmd),
    /// `rapp host face` (host-face spec §8.1): the identity cards.
    Face(crate::face::Cmd),
    /// `rapp host onboard` (host-onboard spec §4): the owner starts a Host's onboarding; the Host reads its task sheet.
    Onboard(crate::onboard::Cmd),
    /// `rapp host wear` (round-table data spec 2026-12-31 §3.2): the wardrobes.
    Wear(crate::wear::Cmd, crate::wear::Opts),
}

#[derive(Debug, PartialEq)]
pub enum LookCmd {
    Show,
    /// This device's Host's switch, or (`all`) everybody's: the owner's.
    Night { on: bool, all: bool },
    /// How many things levels 2 to 5 take; none: not set. The owner's.
    Lines(Option<Vec<u64>>),
}

#[derive(Debug, PartialEq, Default)]
pub struct Opts {
    pub dir: Option<PathBuf>,
    pub json: bool,
}

pub const VERBS: &str = "init、status、diff、decide、rules、emit、patrol、install、profile、lessons、rename、send、queue、adopt、release、tally、look、face、wear、onboard 或 cron";

pub fn parse(args: &[String]) -> Result<(What, Opts), String> {
    let Some((verb, rest)) = args.split_first() else { return Err(format!("要写 {VERBS}")) };
    let mut o = Opts::default();
    if verb == "cron" {
        let (cmd, dir, json) = crate::host_cron::parse(rest)?;
        return Ok((What::Cron(cmd), Opts { dir: dir.map(PathBuf::from), json }));
    }
    if verb == "face" {
        let (cmd, json) = crate::face::parse(rest)?;
        return Ok((What::Face(cmd), Opts { dir: None, json }));
    }
    if verb == "onboard" {
        let (cmd, json) = crate::onboard::parse(rest)?;
        return Ok((What::Onboard(cmd), Opts { dir: None, json }));
    }
    if verb == "wear" {
        let (cmd, opts) = crate::wear::parse(rest)?;
        return Ok((What::Wear(cmd, opts), Opts::default()));
    }
    if verb == "send" {
        let (what, json) = parse_send(rest)?;
        return Ok((what, Opts { dir: None, json }));
    }
    if verb == "adopt" || verb == "release" {
        let (mut term, mut hold, mut json) = (None, None, false);
        let mut it = rest.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--json" => json = true,
                "--hold" => {
                    let h = it.next().ok_or("--hold 后面要写秒数")?;
                    hold = Some(h.parse::<u64>().map_err(|_| format!("--hold 后面要写秒数：{h}"))?);
                }
                "--on" => return Err("只能交给本机的 Host，没有 --on".into()),
                f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
                w if term.is_none() => term = Some(w.to_string()),
                w => return Err(format!("多写了：{w}")),
            }
        }
        let term = term.filter(|t| !t.is_empty()).ok_or("要写会话（编号、id 或名字）")?;
        return Ok((What::Adopt { term, off: verb == "release", hold }, Opts { dir: None, json }));
    }
    if verb == "tally" {
        let (mut on, mut days, mut json) = (None, TALLY_DAYS, false);
        let mut it = rest.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--json" => json = true,
                "--days" => {
                    let d = it.next().ok_or("--days 后面要写天数")?;
                    days = d.parse::<u64>().ok().filter(|n| (1..=TALLY_DAYS_MAX).contains(n)).ok_or_else(|| format!("--days 要在 1 到 {TALLY_DAYS_MAX} 天之间：{d}"))?;
                }
                f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
                w if on.is_none() => on = Some(w.to_string()),
                w => return Err(format!("多写了：{w}")),
            }
        }
        return Ok((What::Tally { on, days }, Opts { dir: None, json }));
    }
    if verb == "look" {
        let (mut all, mut json, mut words) = (false, false, Vec::new());
        for a in rest {
            match a.as_str() {
                "--json" => json = true,
                "--all" => all = true,
                f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
                w => words.push(w),
            }
        }
        let cmd = match words.as_slice() {
            [] if !all => LookCmd::Show,
            ["on"] => LookCmd::Night { on: true, all },
            ["off"] => LookCmd::Night { on: false, all },
            ["lines", "off"] if !all => LookCmd::Lines(None),
            ["lines", l] if !all => LookCmd::Lines(Some(parse_lines(l)?)),
            ["lines"] => return Err("lines 后面要写 4 个数，比如 10,30,60,100；不要线写 off".into()),
            [w, ..] => return Err(format!("look 后面写 on、off 或 lines，不认识：{w}")),
            [] => return Err("--all 要和 on 或 off 一起写".into()),
        };
        return Ok((What::Look(cmd), Opts { dir: None, json }));
    }
    if verb == "queue" {
        let (mut on, mut json) = (None, false);
        let mut it = rest.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--json" => json = true,
                "--on" => on = Some(it.next().filter(|d| !d.is_empty()).ok_or("--on 后面要写设备")?.clone()),
                f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
                w => return Err(format!("多写了：{w}")),
            }
        }
        return Ok((What::Queue { on }, Opts { dir: None, json }));
    }
    let (mut dry, mut force, mut level, mut harness, mut words) = (false, false, None, None, Vec::new());
    let mut yes = false;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => o.json = true,
            "--dir" => o.dir = Some(it.next().ok_or("--dir 后面要写目录")?.into()),
            "--dry-run" if verb == "patrol" => dry = true,
            "--yes" if verb == "rename" => yes = true,
            "--force" if verb == "emit" => force = true,
            "--level" if verb == "emit" => level = Some(it.next().ok_or("--level 后面要写 info、ask 或 clear")?.clone()),
            "--harness" if verb == "install" => harness = Some(it.next().ok_or("--harness 后面要写 AI 工具的程序名，比如 claude")?.clone()),
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let none = |what: What, words: &[String]| match words.first() {
        Some(w) => Err(format!("多写了：{w}")),
        None => Ok(what),
    };
    let what = match verb.as_str() {
        "init" => none(What::Init, &words)?,
        "status" => none(What::Status, &words)?,
        "diff" => none(What::Diff, &words)?,
        "decide" => none(What::Decide, &words)?,
        "rules" => none(What::Rules, &words)?,
        "patrol" => none(What::Patrol { dry }, &words)?,
        "profile" => none(What::Profile, &words)?,
        "lessons" => none(What::Lessons, &words)?,
        "rename" => none(What::Rename { yes }, &words)?,
        "install" => {
            let h = harness.ok_or("要写 --harness <程序名>，比如 --harness claude")?;
            let harness = Harness::parse(&h).ok_or(format!("{PROGRAM_RULE}：{h}"))?;
            none(What::Install { harness }, &words)?
        }
        "emit" => {
            let level = level.unwrap_or_else(|| "info".into());
            if !["info", "ask", "clear"].contains(&level.as_str()) {
                return Err("--level 只能是 info、ask 或 clear".into());
            }
            let mut w = words.into_iter();
            let key = w.next().ok_or("要写键和文字")?;
            if !key.chars().next().is_some_and(|c| c.is_ascii_lowercase()) || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(format!("键只能用小写字母开头，由字母、数字、- 和 _ 组成：{key}"));
            }
            let text = w.next().unwrap_or_default();
            if text.is_empty() && level != "clear" {
                return Err("要写文字".into());
            }
            if let Some(extra) = w.next() {
                return Err(format!("多写了：{extra}"));
            }
            What::Emit { key, text, level, force }
        }
        v => return Err(format!("不认识的命令：host {v}")),
    };
    Ok((what, o))
}

/// The days `rapp host tally` lists, unless told; and the most.
const TALLY_DAYS: u64 = 7;
const TALLY_DAYS_MAX: u64 = 90;
/// How long `rapp host tally` waits: another device's history comes 48 KB a request.
const TALLY_CALL: Duration = Duration::from_secs(180);

/// `10,30,60,100`: four numbers, each above the one before, the first above 0.
fn parse_lines(s: &str) -> Result<Vec<u64>, String> {
    let v: Vec<u64> = s.split([',', '，']).map(|n| n.trim().parse::<u64>()).collect::<Result<_, _>>().map_err(|_| format!("要写 4 个数，用逗号隔开：{s}"))?;
    if v.len() != 4 || v[0] == 0 || v.windows(2).any(|w| w[1] <= w[0]) {
        return Err(format!("要写 4 个数，升到 2、3、4、5 级各要多少件，一个比一个大：{s}"));
    }
    Ok(v)
}

/// The most seconds `rapp host send --wait` takes.
const SEND_WAIT_MAX: u64 = 3600;
/// How often `rapp host send --wait` asks again.
pub(crate) const SEND_AGAIN: Duration = Duration::from_secs(2);

/// `rapp host send [--on 设备|--project 项目] [--wait 秒] [--json] [--] <一句话>`: after `--` all is words; the words are one
/// argument.
fn parse_send(args: &[String]) -> Result<(What, bool), String> {
    let (mut on, mut project, mut wait, mut json, mut words) = (None, None, None, false, Vec::new());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" => {
                words.extend(it.by_ref().cloned());
                break;
            }
            "--json" => json = true,
            "--on" => on = Some(it.next().filter(|d| !d.is_empty()).ok_or("--on 后面要写设备")?.clone()),
            "--project" => project = Some(it.next().filter(|p| !p.is_empty() && !p.starts_with("--")).ok_or("--project 后面要写项目")?.clone()),
            "--wait" => {
                let s = it.next().ok_or("--wait 后面要写秒数")?;
                let range = || format!("--wait 要在 1 到 {SEND_WAIT_MAX} 秒之间");
                wait = Some(s.parse::<u64>().ok().filter(|n| (1..=SEND_WAIT_MAX).contains(n)).ok_or_else(range)?);
            }
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    if on.is_some() && project.is_some() {
        return Err("--on 和 --project 只能写一个".into());
    }
    let mut w = words.into_iter();
    let text = w.next().ok_or("要写一句话")?;
    if let Some(extra) = w.next() {
        return Err(format!("只能写一句话，多写了：{extra}；有空格的话整句加引号"));
    }
    Ok((What::Send { on, project, wait, text }, json))
}

/// The exit code of `rapp host send` for the error `code` (host-send spec §4): those of `rapp term`, but for a Host.
pub fn send_exit(code: &str) -> i32 {
    match code {
        "usage" | "empty" | "too long" => 2,
        "no host" | "down" => 1,
        // `--project`: no project manager, no center service, no such project.
        "no_pm" | "no_center" | "center_unreachable" | "failed" => 1,
        "self" => 5,
        "starting" | "blocked" | "working" | "typed" | "busy" | "changed" | "not_running" => 3,
        // SF-261217-03: the queue there is full; `--wait`: it waited in the queue too long, or the queue lost it.
        "queue full" | "expired" | "lost" => 3,
        c => crate::term::exit(c),
    }
}

/// Whether `--wait` waits out the refusal `code`: the Host is there and cannot take a line now (spec §4, rules 5–9).
pub(crate) fn waits_out(code: &str) -> bool {
    matches!(code, "starting" | "blocked" | "working" | "typed" | "busy" | "changed" | "queue full")
}

/// The code and the line for the refusal `r` of `host_send`: the spec's words, with the other device's name in front;
/// what is not the Host's as `rapp term send` says it.
pub(crate) fn sent_not(r: &Value) -> (String, String) {
    let code = r["error"].as_str().unwrap_or_default();
    let line = match code {
        "no host" => "没有在岗的 Host；在「Host」设置里打开它，或者用 rapp term send 送给具体的终端".to_string(),
        "self" => "这是 Host 自己的终端，不能给自己送".into(),
        "starting" => "Host 刚启动，过一会再送".into(),
        "down" => "Host 的程序没在跑；在「Host」设置里点「重新上岗」，或者看看那台电脑".into(),
        "blocked" => "Host 在等人回答，现在不收；等它答完再送".into(),
        "working" => at_work(r),
        "typed" => "有人正在 Host 的终端里打字，现在不送，免得插话".into(),
        "queue full" => format!("有人正在 Host 的终端里打字，排着的已经有 {QUEUE_MAX} 句，这句没排上；过一会再送"),
        "expired" => "排了 30 分钟，那边一直有人在打字，这句话没送，已经丢掉了".into(),
        "lost" => "排着的这句话不见了（那边的 rApp 可能重启过），没有送；再送一次".into(),
        "changed" | "busy" => "Host 的状态刚变了，没送；再试一次".into(),
        "too long" => format!("太长，没有送；连同句尾的来源最多 {} 字节", crate::term::MAX_TEXT),
        "empty" => "没有东西可送；写一句话".into(),
        "unsure" => "没有等到回应，这句话可能已经送到了；先看看 Host 的终端，再决定要不要重送".into(),
        _ => {
            let (code, line) = crate::term::failure("send", r);
            return (code.into(), line);
        }
    };
    (code.into(), crate::term::named(r, &line))
}

/// Why the Host at work does not take a line now: how long its turn has been at work and the line it began with, when the
/// service says them (reliability step 1 §6.2; an older one does not).
fn at_work(r: &Value) -> String {
    let Some(secs) = r["working_secs"].as_u64() else { return "Host 在忙，现在不收；加 --wait 秒 可以等它停下".into() };
    let long = if secs < 60 { "不到 1 分钟".to_string() } else { format!(" {} 分钟", secs / 60) };
    let cause = r["working_on"].as_str().map(|c| format!("，起因是「{}」", crate::say::plain(c))).unwrap_or_default();
    format!("Host 在忙，现在不收：这一轮已经{long}{cause}。加 --wait 秒 可以等它停下")
}

/// What a person reads when the line went: to which device's Host, its terminal's name and number.
fn sent_to(r: &Value) -> String {
    let device = r["device_name"].as_str().map(|d| format!("{} ", crate::say::plain(d))).unwrap_or_default();
    let [name, term] = [&r["name"], &r["term"]].map(|v| crate::say::plain(v.as_str().unwrap_or_default()));
    format!("送到了 Host（{device}{name} #{term}）")
}

/// Ends `rapp host send` with the refusal `r`: as `rapp term` ends one (one line on stderr; with `--json`, the object).
fn send_failed(json: bool, r: &Value) -> ! {
    let (code, line) = sent_not(r);
    if json {
        crate::term::put(&crate::term::one_line(&failed_json(&code, &line, r)));
    }
    eprintln!("{line}");
    std::process::exit(send_exit(&code))
}

/// What `--json` prints of the refusal `r`, its `code` and `line`: the device it was, and how long the Host's turn has been
/// at work and why (`working_secs`, `working_on`), as they came.
fn failed_json(code: &str, line: &str, r: &Value) -> Value {
    let mut v = json!({"ok": false, "error": code, "message": line});
    for k in ["device", "device_name"] {
        if !r[k].is_null() {
            v[k] = r[k].clone();
        }
    }
    if r.get("working_secs").is_some() {
        for k in ["working_secs", "working_on"] {
            v[k] = r[k].clone();
        }
    }
    v
}

/// `rapp host send`: asks the service until the Host takes the line, or says why not; with `wait`, a Host that cannot
/// take it now is asked again every 2 seconds until then.
async fn send_line(json: bool, on: Option<String>, project: Option<String>, wait: Option<u64>, text: String) -> ! {
    if text.trim().is_empty() {
        send_failed(json, &json!({"error": "empty"}));
    }
    if text.len() > crate::term::MAX_TEXT {
        send_failed(json, &json!({"error": "too long"}));
    }
    let to = match project {
        Some(word) => Some(project_pm(json, &word).await),
        None => None,
    };
    let on = to.as_ref().map(|(_, d)| d.clone()).or(on);
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    let mut cmd = json!({"cmd": "host_send", "device": on, "caller": caller, "text": text});
    let until = std::time::Instant::now() + Duration::from_secs(wait.unwrap_or(0));
    loop {
        let mut r = answer_of(&cmd["device"], ipc::ask(cmd.clone(), HOST_SEND_CALL).await);
        // Somebody types there: it waits in the queue; `--wait` waits until it went.
        if r["ok"] == true && r["queued"] == true && wait.is_some() {
            r = wait_queued(&cmd["device"], &text, r, until).await;
        }
        if r["ok"] == true && r["queued"] == true {
            if json {
                crate::term::put(&crate::term::one_line(&r));
            } else {
                println!("{}", queued_line(&r));
            }
            std::process::exit(0)
        }
        if r["ok"] == true {
            let mut r = r;
            if let Some((p, d)) = &to {
                (r["project"], r["pm"]) = (json!({"id": p.id, "name": p.name}), json!(d));
            }
            if json {
                crate::term::put(&crate::term::one_line(&r));
            } else {
                match &to {
                    Some((p, _)) => println!("{}，{} 的项目经理", sent_to(&r), crate::say::plain(&p.name)),
                    None => println!("{}", sent_to(&r)),
                }
            }
            std::process::exit(0)
        }
        let left = until.saturating_duration_since(std::time::Instant::now());
        if !waits_out(r["error"].as_str().unwrap_or_default()) || left.is_zero() {
            send_failed(json, &r);
        }
        tokio::time::sleep(left.min(SEND_AGAIN)).await;
        again(&mut cmd);
    }
}

/// The most lines that wait in a Host's queue (the service's `QUEUE_MAX`).
const QUEUE_MAX: usize = 8;

/// What a person reads when the line waits in the queue (SF-261217-03): which place, and why.
fn queued_line(r: &Value) -> String {
    let device = r["device_name"].as_str().map(|d| format!(" {} 的", crate::say::plain(d))).unwrap_or_default();
    let pos = r["pos"].as_u64().unwrap_or(1);
    let again = if r["already"] == true { "这句话已经在排了，" } else { "" };
    format!("{again}排上了，第 {pos} 个：有人正在{device} Host 的终端里打字，空下来就送（最多等 30 分钟；rapp host queue 看排队）")
}

/// `--wait` for the line `text` that the answer `r` put in the queue of the Host of `on`: asked every 2 seconds until it went
/// (the answer of a line that went), it was given up or lost (an error), or `until` (`r`, with its place now).
async fn wait_queued(on: &Value, text: &str, mut r: Value, until: std::time::Instant) -> Value {
    let id = r["id"].as_u64();
    let look = json!({"cmd": "host_send", "look": true, "device": on});
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return r;
        }
        tokio::time::sleep(left.min(SEND_AGAIN)).await;
        let Ok(Some(l)) = ipc::ask(look.clone(), HOST_SEND_CALL).await else { continue };
        if l["ok"] != true {
            continue;
        }
        let ours = |v: &&Value| v["id"].as_u64() == id && v["text"].as_str().is_some_and(|t| t.starts_with(text));
        if let Some(q) = l["queue"].as_array().and_then(|q| q.iter().find(ours)) {
            r["pos"] = q["pos"].clone();
            continue;
        }
        let ended = l["done"].as_array().and_then(|d| d.iter().find(ours).cloned());
        let mut out = match ended.as_ref().and_then(|d| d["result"].as_str()) {
            Some("sent") => json!({"ok": true, "term": r["term"], "name": r["name"], "waited": true}),
            Some("expired") => json!({"ok": false, "error": "expired"}),
            Some(_) => json!({"ok": false, "error": "unsure"}),
            None => json!({"ok": false, "error": "lost"}),
        };
        for k in ["device", "device_name"] {
            if !r[k].is_null() {
                out[k] = r[k].clone();
            }
        }
        return out;
    }
}

/// What a refusal of `host_tally` or `host_look` says.
fn tally_failed(r: &Value) -> String {
    match r["error"].as_str().unwrap_or("") {
        "no host" => "这台设备上没有 Host".into(),
        "unknown device" => "不认识这台设备：写设备的名字或编号（rapp hosts 看）".into(),
        "not_running" => "rApp 服务没在运行".into(),
        "unsure" => "等太久了，不知道数完没有：过一会儿再运行一次".into(),
        "no_center" => "这台没有接中心服务：开关和每级的线放在中心服务里".into(),
        "owner only" => crate::ipc::OWNER_ONLY_LINE.into(),
        e => format!("没数成：{e}"),
    }
}

/// `rapp host tally`: how many things the Host of this device, or of `on`, finished for the owner.
async fn show_tally(json_out: bool, on: Option<String>, days: u64) -> ! {
    let cmd = json!({"cmd": "host_tally", "device": on, "days": days});
    let mut r = answer_of(&cmd["device"], ipc::ask(cmd.clone(), TALLY_CALL).await);
    if r["ok"] != true {
        eprintln!("{}", tally_failed(&r));
        std::process::exit(1)
    }
    if json_out {
        if let Some(o) = r.as_object_mut() {
            o.remove("ok");
        }
        crate::term::put(&crate::term::one_line(&r));
        std::process::exit(0)
    }
    println!("{}", tally_lines(&r).join("
"));
    std::process::exit(0)
}

/// The local time of unix seconds `at`, as `12-27 09:10`.
fn clock_of(at: &Value) -> String {
    at.as_i64().and_then(|s| chrono::DateTime::from_timestamp(s, 0)).map(|t| t.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string()).unwrap_or_default()
}

/// The lines `rapp host tally` prints for the answer `r`.
fn tally_lines(r: &Value) -> Vec<String> {
    let name = crate::say::plain(r["name"].as_str().unwrap_or("Host"));
    let Some(_) = r["since"].as_u64() else { return vec![format!("{name}：还没有终端历史，数不出来")] };
    let mut head = format!("{name}：从 {} 数起，给东家做完 {} 件", clock_of(&r["since"]), r["total"]);
    let (waiting, returned) = (r["waiting"].as_u64().unwrap_or(0), r["returned"].as_u64().unwrap_or(0));
    let mut also = vec![];
    if waiting > 0 {
        also.push(format!("{waiting} 件交差不到一天"));
    }
    if returned > 0 {
        also.push(format!("{returned} 件被退回"));
    }
    if !also.is_empty() {
        head += &format!("（另有 {}）", also.join("，"));
    }
    head += &match r["level"].as_u64() {
        Some(l) => format!("，第 {l} 级"),
        None => "；每级的线还没定，谁都不升级".into(),
    };
    let mut out = vec![head];
    if r["unread"].as_u64().is_some_and(|n| n > 0) {
        out.push(format!("有 {} 个终端的历史没读到，数可能偏少", r["unread"]));
    }
    if r["cut"] == true {
        out.push("有的终端历史太长，只读了前面一部分".into());
    }
    let none = Vec::new();
    let recent = r["recent"].as_array().unwrap_or(&none);
    out.push(format!("最近 {} 天做完的 {} 件：", r["days"], recent.len()));
    for i in recent {
        let from = match i["from"]["kind"].as_str() {
            Some("owner") => "东家".to_string(),
            Some("relayed") => format!("{} 转来的东家的活", crate::say::plain(i["from"]["label"].as_str().unwrap_or(""))),
            _ => format!("{} 派的", crate::say::plain(i["from"]["label"].as_str().unwrap_or(""))),
        };
        let mark = match i["mark"].as_str() {
            Some("waiting") => "（交差不到一天）",
            Some("returned") => "（退回了）",
            Some("for_others") => "（不算）",
            _ => "",
        };
        out.push(format!("  {} {from} · {}{mark}", clock_of(&i["at"]), crate::say::plain(i["head"].as_str().unwrap_or(""))));
    }
    out
}

/// `rapp host look`: the switches and the lines; changing them is the owner's.
async fn look(json_out: bool, cmd: LookCmd) -> ! {
    let ask = match cmd {
        LookCmd::Show => Ok(json!({"cmd": "host_look"})),
        LookCmd::Night { on, all } => ipc::with_owner(json!({"cmd": "host_look_set", "night": on, "all": all})),
        LookCmd::Lines(l) => ipc::with_owner(json!({"cmd": "host_look_set", "lines": l})),
    };
    let ask = match ask {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1)
        }
    };
    let mut r = answer_of(&Value::Null, ipc::ask(ask, CALL).await);
    if r["ok"] != true {
        eprintln!("{}", tally_failed(&r));
        std::process::exit(1)
    }
    if json_out {
        if let Some(o) = r.as_object_mut() {
            o.remove("ok");
        }
        crate::term::put(&crate::term::one_line(&r));
        std::process::exit(0)
    }
    println!("{}", look_lines(&r).join("
"));
    std::process::exit(0)
}

/// The lines `rapp host look` prints for the answer `r`.
fn look_lines(r: &Value) -> Vec<String> {
    let on = |v: &Value| if *v == true { "开" } else { "关" };
    let mut out = vec![format!("夜里换装回顾：所有 Host {}，这台的 Host {}（两个都开才走）", on(&r["night_all"]), on(&r["night_here"]))];
    out.push(match r["lines"].as_array() {
        Some(l) => format!("每级的线：{}", l.iter().enumerate().map(|(n, v)| format!("{} 级 {v} 件", n + 2)).collect::<Vec<_>>().join("、")),
        None => "每级的线：还没定，谁都不升级".into(),
    });
    if r["center"] == false {
        out.push("读不到中心服务：全部按关算".into());
    }
    out
}

/// `rapp host queue`: what waits for the Host of this device, or of `on`, and what left the queue lately.
async fn show_queue(json_out: bool, on: Option<String>) -> ! {
    let cmd = json!({"cmd": "host_send", "look": true, "device": on});
    let r = answer_of(&cmd["device"], ipc::ask(cmd.clone(), HOST_SEND_CALL).await);
    if r["ok"] != true {
        send_failed(json_out, &r);
    }
    if json_out {
        crate::term::put(&crate::term::one_line(&r));
        std::process::exit(0)
    }
    println!("{}", queue_lines(&r, chrono::Local::now()).join("\n"));
    std::process::exit(0)
}

/// The lines `rapp host queue` prints for the answer `r`, at `now`.
fn queue_lines(r: &Value, now: chrono::DateTime<chrono::Local>) -> Vec<String> {
    let device = r["device_name"].as_str().map(|d| format!(" {} 的", crate::say::plain(d))).unwrap_or_default();
    let clock = |ms: &Value| {
        let at = ms.as_i64().and_then(chrono::DateTime::from_timestamp_millis).map(|t| t.with_timezone(&chrono::Local));
        at.map(|t| if t.date_naive() == now.date_naive() { t.format("%H:%M").to_string() } else { t.format("%m-%d %H:%M").to_string() })
            .unwrap_or_default()
    };
    let none = Vec::new();
    let (queue, done) = (r["queue"].as_array().unwrap_or(&none), r["done"].as_array().unwrap_or(&none));
    let mut out = Vec::new();
    if queue.is_empty() {
        out.push(format!("给{device} Host 排着的话：没有"));
    } else {
        let why = match queue.iter().any(|q| q["held"] == true) {
            // `rapp chat say --queue` for a program with no way for it: rApp keeps it for the end of the turn.
            true => "有人打字的空下来送，排到后面的这一轮做完再送",
            false => "有人在它的终端里打字，空下来按顺序送",
        };
        out.push(format!("给{device} Host 排着 {} 句（{why}）：", queue.len()));
        for q in queue {
            let mins = q["left_secs"].as_u64().unwrap_or(0).div_ceil(60);
            let text = crate::say::plain(q["text"].as_str().unwrap_or_default());
            let held = if q["held"] == true { format!(" · 这一轮做完再送 · 号 {}（rapp chat unsay 可撤）", q["id"]) } else { String::new() };
            out.push(format!("  第 {} 个 · {} 排上{held} · 再过 {mins} 分钟没送就丢掉 · {text}", q["pos"], clock(&q["at"])));
        }
    }
    if !done.is_empty() {
        out.push("最近离开队列的：".into());
        for d in done {
            let how = match d["result"].as_str() {
                Some("sent") => "送到了",
                Some("expired") if d["held"] == true => "排了 4 小时还没轮到，没送，丢掉了",
                Some("expired") => "排满 30 分钟没送，丢掉了",
                Some("restarted") => "设备重启了，排着的没送，作废了",
                Some("host changed") => "Host 换了终端，排着的没送，作废了",
                Some("cancelled") => "撤回了，没送",
                _ => "可能送到了，没有再送",
            };
            let text = crate::say::plain(d["text"].as_str().unwrap_or_default());
            out.push(format!("  {} {how} · {text}", clock(&d["ended"])));
        }
    }
    out
}

/// The project `word` names and its project manager's device; when it has none, or it cannot be known, ends
/// `rapp host send` saying why and how to set one.
async fn project_pm(json: bool, word: &str) -> (crate::ctx_store::Project, String) {
    use crate::ctx_pm::{none_yet, pm_of, project_at, Refusal};
    let what = "不知道这个项目的项目经理是谁，没有送";
    let failed = |r: Refusal| -> ! {
        if json {
            let mut v = json!({"ok": false, "error": r.code, "message": r.line});
            if let Some(p) = &r.project {
                v["project"] = json!({"id": p.id, "name": p.name});
            }
            crate::term::put(&crate::term::one_line(&v));
        }
        eprintln!("{}", r.line);
        std::process::exit(send_exit(r.code))
    };
    let (url, p) = project_at(word, what).await.unwrap_or_else(|r| failed(r));
    match pm_of(&url, &p, what).await {
        Ok(Some(d)) => (p, d),
        Ok(None) => failed(none_yet(&p)),
        Err(r) => failed(r),
    }
}

/// Marks `cmd` as asked once more: the services record such a try only when it says something new, so that `--wait`
/// does not fill the audit with the same refusal every 2 seconds.
fn again(cmd: &mut Value) {
    cmd["again"] = json!(true);
}

/// The answer to `host_send` for the device `on` (as it was given; null for this one): none at all is `unsure`, and names
/// that device as `rapp term send` names it.
fn answer_of(on: &Value, asked: Result<Option<Value>, Gone>) -> Value {
    match asked {
        Ok(Some(r)) => r,
        Ok(None) if on.is_null() => json!({"ok": false, "error": "unsure"}),
        Ok(None) => json!({"ok": false, "error": "unsure", "device": on, "device_name": on}),
        Err(Gone) => json!({"ok": false, "error": "not_running"}),
    }
}

/// The Host's directory: `--dir`, then `$RAPP_HOST_DIR`, then where it is run.
pub fn dir_of(given: Option<PathBuf>, env: Option<OsString>, cwd: PathBuf) -> PathBuf {
    let d = given.or_else(|| env.filter(|v| !v.is_empty()).map(PathBuf::from)).unwrap_or(cwd);
    std::path::absolute(&d).unwrap_or(d)
}

/// The terminals of this device, as `rapp term ls` has them, and whether some did not answer; the error says why not.
async fn terms_busy() -> Result<(Vec<Row>, bool, terms::Notes), String> {
    match ipc::call(json!({"cmd": "term_ls"}), CALL).await {
        Ok(r) if r["ok"] == true => {
            if r["busy"] == true && r["terms"].as_array().is_none_or(Vec::is_empty) {
                return Err("有终端没有回应，看不清有哪些终端".into());
            }
            Ok((terms::rows_from_ls(&r), r["busy"] == true, terms::notes_from_ls(&r)))
        }
        Ok(r) => Err(format!("没有成功：{}", crate::say::plain(r["error"].as_str().unwrap_or("")))),
        Err(Gone) => Err(crate::NOT_RUNNING.into()),
    }
}

async fn terms() -> Result<Vec<Row>, String> {
    terms_busy().await.map(|(rows, ..)| rows)
}

/// Whether this device's Host component runs the patrol: then a round run here queues its reasons for it to send.
async fn component_patrols() -> bool {
    match ipc::call(json!({"cmd": "components"}), CALL).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().any(|c| c["id"] == "host" && c["on"] == true && c["config"]["patrol"] == true),
        Err(Gone) => false,
    }
}

/// The Host's name when its profile has none: the Host component's `name` (`host` when its settings have none, or the
/// service does not answer).
async fn component_name() -> String {
    let named = match ipc::call(json!({"cmd": "components"}), NAME_WAIT).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().find(|c| c["id"] == "host").and_then(|c| c["config"]["name"].as_str().map(String::from)),
        Err(Gone) => None,
    };
    named.filter(|n| !n.is_empty()).unwrap_or_else(|| "host".into())
}

/// Sends one report as `rapp emit` does: whether the center service has it, and what it said, as `--json` prints it.
async fn send(level: &str, key: &str, text: &str) -> (bool, String) {
    let mut c = json!({"cmd": "emit", "level": level, "text": text, "key": key});
    if let Some(s) = std::env::var("RAPP_TERM").ok().filter(|s| !s.is_empty()) {
        c["session"] = json!(s);
    }
    match ipc::call(c, CALL).await {
        Ok(r) if r["ok"] == true => {
            let sink = r["sink"] == true;
            (sink, json!({"sink": sink, "why": if sink { "queued" } else { "no_center" }}).to_string())
        }
        Ok(r) => (false, json!({"sink": false, "why": "failed", "error": r["error"]}).to_string()),
        Err(Gone) => (false, json!({"sink": false, "why": "no_service"}).to_string()),
    }
}

/// Sends `e`, once more when it was not taken; what came of it is put in.
async fn send_twice(e: &mut Emit) {
    let mut last = (false, String::new());
    for _ in 0..Emit::TRIES {
        last = send(&e.level, &e.key, &e.text).await;
        if last.0 {
            break;
        }
    }
    e.sent(last.0, last.1);
}

fn fail_of(out: Out, e: &str) -> ! {
    out.fail(if e == NO_CONFIG { "usage" } else { "failed" }, e, None)
}

fn needs_config(out: Out, dir: &Path) -> Config {
    Config::load(dir).unwrap_or_else(|e| fail_of(out, &e))
}

fn names(v: &Value) -> String {
    let s: Vec<String> = v.as_array().into_iter().flatten().map(|x| x.as_str().map_or_else(|| x.to_string(), String::from)).collect();
    if s.is_empty() {
        "无".into()
    } else {
        s.join("、")
    }
}

pub async fn run(what: What, o: Opts) {
    let out = Out { json: o.json };
    let cwd = std::env::current_dir().unwrap_or_default();
    let dir = dir_of(o.dir, std::env::var_os("RAPP_HOST_DIR"), cwd);
    match what {
        What::Send { on, project, wait, text } => send_line(o.json, on, project, wait, text).await,
        What::Queue { on } => show_queue(o.json, on).await,
        What::Tally { on, days } => show_tally(o.json, on, days).await,
        What::Look(cmd) => look(o.json, cmd).await,
        What::Face(cmd) => crate::face::run(cmd, o.json).await,
        What::Onboard(cmd) => crate::onboard::run(cmd, o.json).await,
        What::Wear(cmd, opts) => crate::wear::run(cmd, opts).await,
        What::Adopt { term, off, hold } => crate::term::adopt(o.json, term, off, hold).await,
        What::Init => {
            if !dir.is_dir() {
                out.fail("usage", &format!("{} 不是目录", dir.display()), None);
            }
            let rows = terms().await.unwrap_or_else(|e| out.fail("failed", &format!("没看成终端：{e}"), None));
            let name = component_name().await;
            let i = round::init(&dir, &rows, &name, chrono::Local::now().date_naive()).unwrap_or_else(|e| fail_of(out, &e));
            let mut lines = Vec::new();
            if i.config_written {
                lines.push(format!("已写出默认配置：{}", dir.join(rapp_patrol::config::FILE).display()));
            }
            lines.push(format!("已存下：{} 个终端，{} 条待定（ASK.md），{} 个规则文件", i.terms, i.decide, i.rules));
            if let Some((f, n)) = &i.imported {
                lines.push(format!("已从 {f} 导入 {n} 个汇报 key 的发送记录"));
            }
            if !i.old_names.is_empty() {
                lines.push(format!("这个目录还在用中文文件名（{}）。想换成英文名，运行 rapp host rename 先看要改什么", i.old_names.join("、")));
            }
            let imported = i.imported.as_ref().map(|(f, n)| json!({"file": f, "keys": n}));
            out.ok(
                json!({"dir": dir, "config_written": i.config_written, "terms": i.terms, "decide": i.decide, "rules": i.rules, "imported": imported, "old_names": i.old_names}),
                &lines.join("\n"),
            )
        }
        What::Status => status(out, &dir).await,
        What::Cron(cmd) => crate::host_cron::run(out, &dir, cmd).await,
        What::Diff => {
            needs_config(out, &dir);
            let rows = terms().await.unwrap_or_else(|e| out.fail("failed", &format!("没看成终端：{e}"), None));
            let v = round::view_diff(&dir, &rows).unwrap_or_else(|e| fail_of(out, &e));
            let changes = v["changes"].as_array().map(|c| c.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("；")).unwrap_or_default();
            let text = format!(
                "{} 个终端：{}\n变化：{}\n停在 blocked 或 error 的：{}\n恢复的：{}",
                v["count"],
                v["counts"].as_str().unwrap_or(""),
                if changes.is_empty() { "和上轮一样".into() } else { changes },
                names(&v["bad"]),
                names(&v["recovered"])
            );
            out.ok(v, &text)
        }
        What::Decide => {
            let v = round::view_decide(&dir).unwrap_or_else(|e| fail_of(out, &e));
            let text = format!("待定：{}\n新出现的：{}\n新答复的：{}", names(&v["pending"]), names(&v["new"]), names(&v["answered"]));
            out.ok(v, &text)
        }
        What::Rules => {
            let c = round::view_rules(&dir).unwrap_or_else(|e| fail_of(out, &e));
            let text = if c.is_empty() { "规则文件和上一轮一样".to_string() } else { c.join("\n") };
            out.ok(json!({"changes": c}), &text)
        }
        What::Emit { key, text, level, force } => {
            let now = Now::local();
            let e = round::emit_prepare(&dir, &key, &level, &text, force, &now).unwrap_or_else(|e| fail_of(out, &e));
            let Some(mut e) = e else { out.ok(json!({"sent": false}), "和上次一样，上次也送到了，没发") };
            send_twice(&mut e).await;
            let (sink, said) = sent_of(&e);
            if let Err(er) = round::emit_record(&dir, &e, sink, &said, &now) {
                // It went out all the same: not a failure, or it would be sent again.
                eprintln!("发了，但没记下（{er}）：同样的话下次还会再发");
            }
            if !sink {
                out.fail_with("not_running", &format!("没送到：{said}"), json!({"sent": true, "result": said}));
            }
            out.ok(json!({"sent": true, "result": said}), &said)
        }
        What::Patrol { dry } => {
            let mut p = Patrol::begin(&dir, Now::local(), "cli").unwrap_or_else(|e| fail_of(out, &e));
            if !p.has_snapshot() {
                drop(p);
                say_wake(out, "", &["还没有上一轮的快照，先运行 rapp host init".into()]);
            }
            let rows = terms_busy().await.map(|(mut rows, busy, notes)| {
                if busy {
                    p.fill_missing(&mut rows);
                }
                p.set_notes(notes);
                rows
            });
            let queue = !dry && component_patrols().await;
            let mut r = p.round(rows);
            if !dry {
                for e in &mut r.emits {
                    send_twice(e).await;
                }
            }
            let o = p.finish(r, dry, queue).unwrap_or_else(|e| fail_of(out, &e));
            if o.wakes.is_empty() {
                out.ok(json!({"line": o.line, "wakes": o.wakes}), &o.line)
            }
            say_wake(out, &o.line, &o.wakes)
        }
        What::Profile => {
            let cfg = needs_config(out, &dir);
            let name = match cfg.profile.and_then(|p| p.name) {
                Some(n) => n,
                None => component_name().await,
            };
            let now = chrono::Local::now();
            let v = summary::build(&dir, now.date_naive(), now.timestamp().max(0) as u64, &name).unwrap_or_else(|e| fail_of(out, &e));
            let text = summary::text(&v);
            out.ok(v, &text)
        }
        What::Rename { yes } => rename_cmd(out, &dir, yes),
        What::Lessons => {
            let (t, rules) = rapp_patrol::lessons::report(&dir, rapp_patrol::lessons::today()).unwrap_or_else(|e| fail_of(out, &e));
            let rules = json!({"uses": rules.uses, "days": rules.days, "demote_days": rules.demote_days, "ask": rules.ask});
            let text = rapp_patrol::lessons::text(&t);
            out.ok(json!({"lessons": t.lessons, "ends": t.ends, "none": t.none, "rules": rules}), text.trim_end())
        }
        What::Install { harness } => {
            // The `local/` this rapp reads its token from and reaches the service through.
            let local = crate::ipc::local_dir();
            let w = install::install(&dir, &harness, Some(&local)).unwrap_or_else(|e| out.fail("failed", &e, None));
            let lines: Vec<String> = w
                .wrote
                .iter()
                .map(|p| format!("已写：{}", p.display()))
                .chain(w.removed.iter().map(|p| format!("已去掉旧工具的技能：{}", p.display())))
                .chain(w.guarded.iter().map(|p| format!("已补好 Host 工具的权限设置：{}", p.display())))
                .chain(w.warnings.iter().map(|s| format!("提醒：{s}")))
                .collect();
            out.ok(json!({"wrote": w.wrote, "removed": w.removed, "guarded": w.guarded, "warnings": w.warnings}), &lines.join("\n"))
        }
    }
}

fn moves_json(m: &[Move]) -> Value {
    json!(m.iter().map(|m| json!({"from": m.from, "to": m.to})).collect::<Vec<_>>())
}

fn plan_json(p: &Plan) -> Value {
    json!({
        "moves": moves_json(&p.moves),
        "edits": p.edits.iter().map(|e| json!({"file": e.file, "to": e.to, "count": e.count})).collect::<Vec<_>>(),
        "unknown": moves_json(&p.unknown),
        "conflicts": moves_json(&p.conflicts),
        "links": p.links,
    })
}

fn move_line(m: &Move) -> String {
    if m.from == m.to {
        format!("  {}", m.from)
    } else {
        format!("  {} → {}", m.from, m.to)
    }
}

/// The lines of the names not in the table, when there are any.
fn unknown_lines(p: &Plan, head: &str) -> Vec<String> {
    if p.unknown.is_empty() {
        return Vec::new();
    }
    std::iter::once(head.to_string()).chain(p.unknown.iter().map(move_line)).collect()
}

/// What `rapp host rename` without `--yes` prints.
fn rename_preview(p: &Plan) -> String {
    if p.is_empty() {
        let mut l = vec!["没有要改的：这个目录已经用英文名了。".to_string()];
        l.extend(unknown_lines(p, "认不出的中文名，留着没动："));
        return l.join("\n");
    }
    let mut l = Vec::new();
    if !p.moves.is_empty() {
        l.push(format!("要改名 {} 个：", p.moves.len()));
        l.extend(p.moves.iter().map(move_line));
    }
    if !p.edits.is_empty() {
        l.push(format!("要改引用 {} 处，在 {} 个文件里：", p.replaced(), p.edits.len()));
        l.extend(p.edits.iter().map(|e| format!("  {}：{} 处", e.file, e.count)));
    }
    l.extend(unknown_lines(p, "认不出的中文名，只挪位置、不改名："));
    if !p.conflicts.is_empty() {
        l.push("这些新名字已经有了（大小写不同也算），不能改：".into());
        l.extend(p.conflicts.iter().map(move_line));
    }
    if !p.links.is_empty() {
        l.push("这些是链接，不会跟着改：".into());
        l.extend(p.links.iter().map(|f| format!("  {f}")));
    }
    if p.blocked() {
        l.push("只是列出来，没有改动。先处理上面这几个（合并内容、删掉一个，链接换成普通文件），再运行 rapp host rename --yes".into());
    } else {
        l.push("只是列出来，没有改动。确认后运行：rapp host rename --yes".into());
        l.push("改的时候最好等 Host 空下来：它正在写的文件变了，rename 会停下并恢复原样。".into());
    }
    l.join("\n")
}

/// What `rapp host rename --yes` prints when it is done.
fn rename_done(p: &Plan, backup: &Path, warnings: &[String]) -> String {
    let mut l = vec![format!("改了 {} 个名、{} 处引用。", p.moves.len(), p.replaced()), format!("备份在：{}", backup.display())];
    l.extend(unknown_lines(p, "认不出的中文名还在："));
    l.push("Host 下一轮巡检会收到通知，重读 CLAUDE.md 和技能。".into());
    l.extend(warnings.iter().cloned());
    l.join("\n")
}

fn rename_cmd(out: Out, dir: &Path, yes: bool) -> ! {
    needs_config(out, dir);
    if !yes {
        let p = rename::plan(dir).unwrap_or_else(|e| out.fail("failed", &e, None));
        let mut v = plan_json(&p);
        v["done"] = json!(false);
        if p.blocked() {
            out.fail_with("conflict", &rename_preview(&p), v);
        }
        out.ok(v, &rename_preview(&p))
    }
    let tag = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    match rename::apply(dir, &tag) {
        Ok(Applied::Nothing) => {
            let p = rename::plan(dir).unwrap_or_default();
            let mut v = plan_json(&p);
            v["done"] = json!(false);
            out.ok(v, &rename_preview(&p))
        }
        Ok(Applied::Done { plan, backup, warnings }) => {
            let mut v = plan_json(&plan);
            v["done"] = json!(true);
            v["backup"] = json!(backup);
            v["warnings"] = json!(warnings);
            out.ok(v, &rename_done(&plan, &backup, &warnings))
        }
        Err(ApplyError::Conflicts(p)) => {
            let mut v = plan_json(&p);
            v["done"] = json!(false);
            out.fail_with("conflict", &rename_preview(&p), v)
        }
        Err(ApplyError::Failed(e)) => fail_of(out, &e),
    }
}

/// What `Emit::sent` was told, read back through the record `emit_record` keeps.
fn sent_of(e: &Emit) -> (bool, String) {
    e.result().unwrap_or((false, String::new()))
}

/// Prints the line and why the Host is to look, and exits 10.
fn say_wake(out: Out, line: &str, wakes: &[String]) -> ! {
    if out.json {
        println!("{}", json!({"ok": true, "line": line, "wakes": wakes}));
    } else {
        if !line.is_empty() {
            println!("{line}");
        }
        println!("要叫醒 Host：{}", wakes.join("；"));
    }
    std::process::exit(WAKE)
}

/// The files the Host uses, by the names in use in `dir` (an old Chinese name when that is what is there).
fn files_line(c: &Config, dir: &Path) -> String {
    let f = |n: &Option<String>| c.file_name(dir, n).unwrap_or_else(|| "（不用）".into());
    format!("日志文件：{}；待定：{}；现状：{}", f(&c.files.log), f(&c.files.decide), f(&c.files.status))
}

/// The terminals handed to the Host, as `rapp host status --json` has them, from the service's `adopted` answer `r`: each
/// with its id, name, state (`working` and the like while alive; `parked`, `waiting` to be opened again, `stopped`).
fn adopted_of(r: &Value) -> Vec<Value> {
    let state = |a: &Value| match (a["alive"] == true, a["parked"] == true, a["stopped"] == true) {
        (true, ..) => a["st"]["state"].as_str().unwrap_or("alive").to_string(),
        (_, true, _) => "parked".into(),
        (_, _, true) => "stopped".into(),
        _ => "waiting".into(),
    };
    r["adopted"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            json!({"id": a["id"], "name": a["name"], "state": state(a), "alive": a["alive"] == true, "parked": a["parked"] == true,
                "restarted": a["restarted"], "stopped": a["stopped"] == true})
        })
        .collect()
}

/// The section of `rapp host status` on the terminals handed to the Host; `None`: the service could not say.
fn adopted_lines(adopted: Option<&[Value]>) -> String {
    let Some(adopted) = adopted else { return "接管的终端：看不到（本机的 rApp 服务没有在运行）".into() };
    if adopted.is_empty() {
        return "接管的终端：无".into();
    }
    let line = |a: &Value| {
        let state = match a["state"].as_str().unwrap_or_default() {
            "parked" => "放起来了".to_string(),
            "waiting" => "等着重开".to_string(),
            "stopped" => "停了，要你恢复".to_string(),
            s => s.to_string(),
        };
        let [id, name] = [&a["id"], &a["name"]].map(|v| crate::say::plain(v.as_str().unwrap_or_default()));
        format!("  {id} {name}：{state}")
    };
    let mut lines = vec![format!("接管的终端（东家交给你的，{} 个）：", adopted.len())];
    lines.extend(adopted.iter().map(line));
    lines.join("\n")
}

async fn status(out: Out, dir: &Path) {
    let cfg = Config::load(dir);
    let last = round::last_round(dir);
    let wakes = round::wakes(dir);
    // Whether the component patrols: its settings, as `rapp components` has them.
    let comp = match ipc::call(json!({"cmd": "components"}), CALL).await {
        Ok(r) => r["components"].as_array().into_iter().flatten().find(|c| c["id"] == "host").cloned(),
        Err(Gone) => None,
    };
    let mut lines = vec![format!("Host 目录：{}", dir.display())];
    match &cfg {
        Ok(c) => {
            lines.push(format!("配置：{}，每 {} 分钟一轮", rapp_patrol::config::FILE, c.every_minutes));
            lines.push(files_line(c, dir));
        }
        Err(e) => lines.push(format!("配置：{e}")),
    }
    match &last {
        Some(l) if !l.line.is_empty() => lines.push(format!("上一轮：{}（{}）\n  {}", l.at, if l.who == "component" { "组件" } else { "命令" }, l.line)),
        _ => lines.push("上一轮：还没有".into()),
    }
    if let Some(e) = last.as_ref().and_then(|l| l.last_error.as_ref()) {
        lines.push(format!("上一轮的错误：{e}"));
    }
    lines.push(if wakes.is_empty() { "排着的叫醒：无".into() } else { format!("排着的叫醒：{}", wakes.join("；")) });
    let patrol_on = comp.as_ref().map(|c| c["on"] == true && c["config"]["patrol"] == true);
    lines.push(match (&comp, patrol_on) {
        (None, _) => "组件巡检：看不到（本机的 rApp 服务没有在运行，或没有 Host 组件）".into(),
        (Some(_), Some(true)) => "组件巡检：开着".into(),
        (Some(c), _) if c["on"] != true => "组件巡检：没开（Host 组件关着）".into(),
        _ => "组件巡检：没开（Host 组件的设置里没有 \"patrol\": true）".into(),
    });
    // Whether the owner confirmed MODELS.md: which models the Host may give its crew (model tier spec §5).
    let (models_line, models) = rapp_patrol::models::status(dir);
    lines.push(models_line);
    // The terminals the owner handed to the Host (adopt-term spec §2.3).
    let adopted = match ipc::call(json!({"cmd": "host_adopt", "look": true}), CALL).await {
        Ok(r) if r["ok"] == true => Some(adopted_of(&r)),
        _ => None,
    };
    lines.push(adopted_lines(adopted.as_deref()));
    // The skills, as this version has them or not (reliability step 1 §8.3).
    let health = ipc::call(json!({"cmd": "host_health"}), CALL).await.ok().filter(|r| r["ok"] == true);
    let skills = health.as_ref().map(|h| h["skills"].clone()).unwrap_or(Value::Null);
    let program = health.as_ref().and_then(|h| h["host"]["program"].as_str().map(String::from));
    lines.push(skills_lines(&skills, program.as_deref()));
    let v = json!({
        "dir": dir,
        "config_ok": cfg.is_ok(),
        "config_error": cfg.as_ref().err(),
        "log": cfg.as_ref().ok().and_then(|c| c.files.log.clone()),
        "every_minutes": cfg.as_ref().ok().map(|c| c.every_minutes),
        "last": last.as_ref().map(|l| json!({"at": l.at, "epoch": l.epoch, "who": l.who, "line": l.line, "error": l.last_error})),
        "wakes": wakes,
        "component_patrol": patrol_on,
        "models": models,
        "adopted": adopted,
        "skills": skills,
    });
    out.ok(v, &lines.join("\n"))
}

/// The 「技能」 part of `rapp host status` (reliability step 1 §8.3): one line a skill. `program`: the Host's, for the command
/// that puts this version's in place of one the user changed.
pub fn skills_lines(skills: &Value, program: Option<&str>) -> String {
    let Some(rows) = skills.as_array().filter(|a| !a.is_empty()) else {
        return "技能：看不到（Host 组件没开，或本机的 rApp 服务没有在运行）".into();
    };
    let mut out = vec!["技能：".to_string()];
    let mut changed = false;
    for r in rows {
        let state = match r["state"].as_str().unwrap_or("") {
            "current" => "是这个版本的",
            "old" => "是旧的，rApp 下次启动时会换",
            "changed" => {
                changed = true;
                "是旧的，你改过所以没换"
            }
            "deleted" => "被删了，没补",
            "missing" => "没装，rApp 下次启动时会装",
            _ => "看不出来",
        };
        out.push(format!("  {}：{state}", crate::say::plain(r["name"].as_str().unwrap_or(""))));
    }
    if changed {
        let p = program.filter(|p| !p.is_empty()).unwrap_or("<程序名>");
        out.push(format!("  要换成新的，运行 rapp host install --harness {p}（会盖掉你的改动）"));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, Opts), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn adopt_parses() {
        let a = |term: &str, off, hold| What::Adopt { term: term.into(), off, hold };
        assert_eq!(p("adopt 3").unwrap(), (a("3", false, None), Opts::default()));
        assert_eq!(p("release build --json").unwrap(), (a("build", true, None), Opts { dir: None, json: true }));
        assert_eq!(p("adopt term:pty:k --hold 5").unwrap().0, a("term:pty:k", false, Some(5)));
        for (bad, why) in [
            ("adopt", "要写会话"),
            ("adopt a b", "多写了"),
            ("adopt a --on mini", "没有 --on"),
            ("release a --hold x", "秒数"),
            ("adopt a --force", "不认识的选项"),
        ] {
            assert!(p(bad).unwrap_err().contains(why), "{bad}");
        }
    }

    #[test]
    fn skills_in_status() {
        let s = json!([
            {"name": "rapp-host-patrol", "state": "current"},
            {"name": "rapp-host-dispatch", "state": "changed"},
            {"name": "rapp-host-who", "state": "deleted"},
            {"name": "rapp-host-maze", "state": "missing"}
        ]);
        assert_eq!(
            skills_lines(&s, Some("claude")),
            "技能：\n  rapp-host-patrol：是这个版本的\n  rapp-host-dispatch：是旧的，你改过所以没换\n  rapp-host-who：被删了，没补\n  rapp-host-maze：没装，rApp 下次启动时会装\n  要换成新的，运行 rapp host install --harness claude（会盖掉你的改动）"
        );
        assert!(!skills_lines(&json!([{"name": "a", "state": "current"}]), None).contains("install"));
        assert!(skills_lines(&Value::Null, None).contains("看不到"));
    }

    #[test]
    fn adopted_in_status() {
        let r = json!({"ok": true, "adopted": [
            {"id": "term:pty:a", "name": "build", "alive": true, "parked": false, "st": {"state": "working", "seq": 3}},
            {"id": "term:pty:b", "name": "web", "alive": false, "parked": true},
            {"id": "term:pty:c", "name": "db", "alive": false, "parked": false, "stopped": true},
            {"id": "term:pty:d", "name": "ssh", "alive": false, "parked": false, "stopped": false},
        ]});
        let a = adopted_of(&r);
        let states: Vec<&str> = a.iter().map(|x| x["state"].as_str().unwrap()).collect();
        assert_eq!(states, ["working", "parked", "stopped", "waiting"]);
        assert_eq!(
            adopted_lines(Some(&a)),
            "接管的终端（东家交给你的，4 个）：\n  term:pty:a build：working\n  term:pty:b web：放起来了\n  term:pty:c db：停了，要你恢复\n  term:pty:d ssh：等着重开"
        );
        assert_eq!(adopted_lines(Some(&[])), "接管的终端：无");
        assert!(adopted_lines(None).contains("看不到"));
    }

    #[test]
    fn parse_commands() {
        assert_eq!(p("init").unwrap().0, What::Init);
        assert_eq!(p("status --json").unwrap(), (What::Status, Opts { dir: None, json: true }));
        assert_eq!(p("diff --dir /h").unwrap().1.dir, Some(PathBuf::from("/h")));
        assert_eq!(p("patrol --dry-run").unwrap().0, What::Patrol { dry: true });
        let h = |s: &str| What::Install { harness: Harness::parse(s).unwrap() };
        assert_eq!(p("install --harness codex").unwrap().0, h("codex"));
        assert_eq!(p("install --harness agy").unwrap().0, h("agy"));
        assert_eq!(p("install --harness gemini").unwrap().0, h("gemini"), "one the table does not have");
        assert_eq!(p("profile").unwrap().0, What::Profile);
        assert_eq!(p("lessons --json --dir x").unwrap(), (What::Lessons, Opts { dir: Some(PathBuf::from("x")), json: true }));
        assert!(p("lessons 3").is_err());
        assert_eq!(p("rename").unwrap().0, What::Rename { yes: false });
        assert_eq!(p("onboard task --json").unwrap(), (What::Onboard(crate::onboard::Cmd::Task), Opts { dir: None, json: true }));
        assert_eq!(p("onboard again a face").unwrap().0, What::Onboard(crate::onboard::Cmd::Again { on: "a".into(), which: "face".into(), words: None }));
        assert_eq!(p("face pick a 4 --voice").unwrap().0, What::Face(crate::face::Cmd::Pick { on: "a".into(), n: 4, words: None, voice: true }));
        assert_eq!(p("rename --yes --json --dir x").unwrap(), (What::Rename { yes: true }, Opts { dir: Some(PathBuf::from("x")), json: true }));
        assert_eq!(p("profile --json --dir x").unwrap(), (What::Profile, Opts { dir: Some(PathBuf::from("x")), json: true }));
        assert_eq!(
            p("emit decide-7 问题 --level ask --force").unwrap().0,
            What::Emit { key: "decide-7".into(), text: "问题".into(), level: "ask".into(), force: true }
        );
        assert_eq!(p("emit decide-7 --level clear").unwrap().0, What::Emit { key: "decide-7".into(), text: String::new(), level: "clear".into(), force: false });
        for (bad, why) in [
            ("", "要写"),
            ("zq", "不认识的命令"),
            ("install", "--harness"),
            ("install --harness x;rm", "程序名只能用字母"),
            ("install --harness -x", "程序名只能用字母"),
            ("patrol --force", "不认识的选项"),
            ("diff x", "多写了"),
            ("profile zq", "多写了"),
            ("rename x", "多写了"),
            ("patrol --yes", "不认识的选项"),
            ("emit Key t", "键只能"),
            ("emit k", "要写文字"),
            ("emit k t --level done", "--level 只能"),
            ("status --dir", "--dir 后面"),
        ] {
            let e = p(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn a_try_again_says_so() {
        let mut cmd = json!({"cmd": "host_send", "text": "x"});
        again(&mut cmd);
        assert_eq!(cmd, json!({"cmd": "host_send", "text": "x", "again": true}));
    }

    #[test]
    fn send_parses() {
        let send = |on: Option<&str>, wait: Option<u64>, text: &str| What::Send { on: on.map(String::from), project: None, wait, text: text.into() };
        assert_eq!(p("send x").unwrap(), (send(None, None, "x"), Opts::default()));
        assert_eq!(p("send -- --x").unwrap().0, send(None, None, "--x"));
        assert_eq!(p("send --json --on b --wait 60 -- x").unwrap(), (send(Some("b"), Some(60), "x"), Opts { dir: None, json: true }));
        assert_eq!(p("send --on b x").unwrap().0, send(Some("b"), None, "x"));
        assert_eq!(p("send --wait 3600 x").unwrap().0, send(None, Some(3600), "x"));
        let one = ["send".to_string(), "写 一个 ok.txt".into()];
        assert_eq!(parse(&one).unwrap().0, send(None, None, "写 一个 ok.txt"));
        assert_eq!(
            p("send --project hemory --wait 5 -- x").unwrap().0,
            What::Send { on: None, project: Some("hemory".into()), wait: Some(5), text: "x".into() }
        );
        for (bad, why) in [
            ("send", "要写一句话"),
            ("send a b", "只能写一句话"),
            ("send -- a b", "只能写一句话"),
            ("send --wait 0 x", "--wait 要在 1 到 3600"),
            ("send --wait 3601 x", "--wait 要在 1 到 3600"),
            ("send --wait x y", "--wait 要在 1 到 3600"),
            ("send x --wait", "--wait 后面"),
            ("send x --on", "--on 后面"),
            ("send --dir d x", "不认识的选项"),
            ("send --on b --project p x", "只能写一个"),
            ("send --project --json x", "--project 后面"),
            ("send x --project", "--project 后面"),
        ] {
            let e = p(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    #[test]
    fn parse_queue() {
        assert_eq!(p("queue").unwrap(), (What::Queue { on: None }, Opts::default()));
        assert_eq!(p("queue --on b --json").unwrap(), (What::Queue { on: Some("b".into()) }, Opts { dir: None, json: true }));
        for (bad, why) in [("queue x", "多写了"), ("queue --on", "--on 后面"), ("queue --dir d", "不认识的选项")] {
            let e = p(bad).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
    }

    /// SF-261217-03: a line put in the queue says where, and why; one that was there already says so.
    #[test]
    fn a_queued_line_says_its_place() {
        let r = json!({"ok": true, "queued": true, "pos": 2, "id": 7});
        assert_eq!(queued_line(&r), "排上了，第 2 个：有人正在 Host 的终端里打字，空下来就送（最多等 30 分钟；rapp host queue 看排队）");
        let r = json!({"ok": true, "queued": true, "pos": 1, "already": true, "device_name": "mini"});
        assert!(queued_line(&r).starts_with("这句话已经在排了，排上了，第 1 个：有人正在 mini 的 Host 的终端里打字"), "{}", queued_line(&r));
        assert_eq!(sent_not(&json!({"error": "queue full"})).0, "queue full");
        assert!(sent_not(&json!({"error": "queue full"})).1.contains("排着的已经有 8 句"));
        assert!(waits_out("queue full") && !waits_out("expired"));
    }

    #[test]
    fn the_queue_is_listed() {
        let now = chrono::Local::now();
        let ms = now.timestamp_millis();
        let r = json!({"ok": true, "queue": [{"id": 3, "pos": 1, "text": "x（来自本机命令行，不用回话）", "at": ms, "left_secs": 1790}],
            "done": [{"id": 2, "text": "y", "at": ms, "ended": ms, "result": "expired"}, {"id": 1, "text": "z", "at": ms, "ended": ms, "result": "sent"}]});
        let at = now.format("%H:%M");
        assert_eq!(
            queue_lines(&r, now),
            [
                "给 Host 排着 1 句（有人在它的终端里打字，空下来按顺序送）：".to_string(),
                format!("  第 1 个 · {at} 排上 · 再过 30 分钟没送就丢掉 · x（来自本机命令行，不用回话）"),
                "最近离开队列的：".into(),
                format!("  {at} 排满 30 分钟没送，丢掉了 · y"),
                format!("  {at} 送到了 · z"),
            ]
        );
        assert_eq!(queue_lines(&json!({"ok": true, "queue": [], "done": []}), now), ["给 Host 排着的话：没有"]);
    }

    /// Lines held for the end of the turn (`rapp chat say --queue` for Claude Code) say so, with their number; those
    /// given up say why.
    #[test]
    fn held_lines_are_listed() {
        let now = chrono::Local::now();
        let ms = now.timestamp_millis();
        let r = json!({"ok": true, "queue": [{"id": 5, "pos": 1, "text": "看日志", "at": ms, "left_secs": 14400, "held": true}],
            "done": [{"id": 4, "text": "a", "at": ms, "ended": ms, "result": "restarted", "held": true},
                {"id": 3, "text": "b", "at": ms, "ended": ms, "result": "host changed", "held": true},
                {"id": 2, "text": "c", "at": ms, "ended": ms, "result": "cancelled", "held": true},
                {"id": 1, "text": "d", "at": ms, "ended": ms, "result": "expired", "held": true}]});
        let at = now.format("%H:%M");
        assert_eq!(
            queue_lines(&r, now),
            [
                "给 Host 排着 1 句（有人打字的空下来送，排到后面的这一轮做完再送）：".to_string(),
                format!("  第 1 个 · {at} 排上 · 这一轮做完再送 · 号 5（rapp chat unsay 可撤） · 再过 240 分钟没送就丢掉 · 看日志"),
                "最近离开队列的：".into(),
                format!("  {at} 设备重启了，排着的没送，作废了 · a"),
                format!("  {at} Host 换了终端，排着的没送，作废了 · b"),
                format!("  {at} 撤回了，没送 · c"),
                format!("  {at} 排了 4 小时还没轮到，没送，丢掉了 · d"),
            ]
        );
    }

    /// The service may take 97 s for another device after it looked up the terminal it was run in (`far.rs`'s
    /// `a_host_send_has_time_for_its_reply`): the answer is there before this gives up.
    #[test]
    fn send_waits_for_another_device() {
        assert_eq!(HOST_SEND_CALL, Duration::from_secs(110));
        assert!(HOST_SEND_CALL > crate::term::CALL);
    }

    #[test]
    fn send_exit_codes() {
        for (code, want) in [
            ("usage", 2),
            ("empty", 2),
            ("too long", 2),
            ("no host", 1),
            ("self", 5),
            ("starting", 3),
            ("down", 1),
            ("blocked", 3),
            ("working", 3),
            ("typed", 3),
            ("queue full", 3),
            ("expired", 3),
            ("lost", 3),
            ("busy", 3),
            ("changed", 3),
            ("not_running", 3),
            ("unsure", 3),
            ("offline", 3),
            ("unknown device", 3),
            ("no_pm", 1),
            ("no_center", 1),
            ("center_unreachable", 1),
        ] {
            assert_eq!(send_exit(code), want, "{code}");
        }
    }

    /// What a person reads of a refusal: the spec's words, with the other device's name in front.
    #[test]
    fn send_says_why_not() {
        let said = |r: Value| sent_not(&r).1;
        assert_eq!(said(json!({"error": "no host"})), "没有在岗的 Host；在「Host」设置里打开它，或者用 rapp term send 送给具体的终端");
        assert_eq!(said(json!({"error": "no host", "device": "234567891", "device_name": "mini"})), "mini：没有在岗的 Host；在「Host」设置里打开它，或者用 rapp term send 送给具体的终端");
        assert_eq!(said(json!({"error": "self"})), "这是 Host 自己的终端，不能给自己送");
        assert_eq!(said(json!({"error": "down"})), "Host 的程序没在跑；在「Host」设置里点「重新上岗」，或者看看那台电脑");
        assert_eq!(said(json!({"error": "down", "device": "234567891", "device_name": "mini"})), "mini：Host 的程序没在跑；在「Host」设置里点「重新上岗」，或者看看那台电脑");
        assert_eq!(said(json!({"error": "working"})), "Host 在忙，现在不收；加 --wait 秒 可以等它停下");
        // How long, and the line the turn began with (reliability step 1 §6.2).
        let busy = json!({"error": "working", "working_secs": 720, "working_on": "巡检：看一下"});
        assert_eq!(said(busy.clone()), "Host 在忙，现在不收：这一轮已经 12 分钟，起因是「巡检：看一下」。加 --wait 秒 可以等它停下");
        let quick = json!({"error": "working", "working_secs": 59, "working_on": null, "device": "234567891", "device_name": "mini"});
        assert_eq!(said(quick), "mini：Host 在忙，现在不收：这一轮已经不到 1 分钟。加 --wait 秒 可以等它停下");
        let (code, line) = sent_not(&busy);
        assert_eq!(
            failed_json(&code, &line, &busy),
            json!({"ok": false, "error": "working", "message": line, "working_secs": 720, "working_on": "巡检：看一下"})
        );
        assert_eq!(failed_json("typed", "x", &json!({"error": "typed"})), json!({"ok": false, "error": "typed", "message": "x"}));
        assert_eq!(said(json!({"error": "changed"})), said(json!({"error": "busy"})));
        assert_eq!(sent_not(&json!({"error": "not_running"})), ("not_running".into(), crate::NOT_RUNNING.into()));
    }

    #[test]
    fn send_says_where_it_went() {
        assert_eq!(sent_to(&json!({"ok": true, "term": "term:pty:00000000000000aa", "name": "host", "seq": 3})), "送到了 Host（host #term:pty:00000000000000aa）");
        let far = json!({"ok": true, "term": "term:pty:00000000000000aa", "name": "host", "device": "234567891", "device_name": "mini"});
        assert_eq!(sent_to(&far), "送到了 Host（mini host #term:pty:00000000000000aa）");
    }

    /// No answer from another device: the line says which one, as `rapp term send`'s does.
    #[test]
    fn send_unsure_names_the_device() {
        let r = answer_of(&json!("mini"), Ok(None));
        assert_eq!(r, json!({"ok": false, "error": "unsure", "device": "mini", "device_name": "mini"}));
        assert!(sent_not(&r).1.starts_with("mini：没有等到回应"), "{r}");
        assert_eq!(answer_of(&Value::Null, Ok(None)), json!({"ok": false, "error": "unsure"}));
        assert_eq!(answer_of(&json!("mini"), Err(Gone)), json!({"ok": false, "error": "not_running"}));
        let ok = json!({"ok": true, "term": "t", "device": "234567891", "device_name": "mini"});
        assert_eq!(answer_of(&json!("mini"), Ok(Some(ok.clone()))), ok);
    }

    /// Only the refusals of a Host that cannot take a line now are waited out (spec §4: rules 5 to 9).
    #[test]
    fn send_waits_for_now_only() {
        for code in ["starting", "blocked", "working", "typed", "busy", "changed"] {
            assert!(waits_out(code), "{code}");
        }
        for code in ["no host", "down", "self", "too long", "empty", "not_running", "unsure", "offline", "unknown device"] {
            assert!(!waits_out(code), "{code}");
        }
    }

    #[test]
    fn status_prints_the_files_in_use() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        std::fs::write(dir.join("rapp-host.json"), "{}").unwrap();
        std::fs::write(dir.join("现状.md"), "").unwrap();
        std::fs::write(dir.join("等你定.md"), "").unwrap();
        let c = Config::load(dir).unwrap();
        let l = files_line(&c, dir);
        assert!(l.contains("现状.md") && l.contains("等你定.md"), "{l}");
        assert!(!l.contains("STATUS.md") && !l.contains("ASK.md"), "{l}");
    }

    #[test]
    fn rename_text_lists_what_it_does() {
        use rapp_patrol::rename::{Edit, Move, Plan};
        let mv = |f: &str, t: &str| Move { from: f.into(), to: t.into() };
        let mut p = Plan {
            moves: vec![mv("等你定.md", "ASK.md"), mv("实验/监看-A.md", "lab/监看-A.md")],
            edits: vec![Edit { file: "CLAUDE.md".into(), to: "CLAUDE.md".into(), count: 3 }, Edit { file: "等你定.md".into(), to: "ASK.md".into(), count: 1 }],
            unknown: vec![mv("实验/监看-A.md", "lab/监看-A.md"), mv("lab/用量.csv", "lab/用量.csv")],
            conflicts: vec![],
            links: vec![],
        };
        let t = rename_preview(&p);
        for want in ["要改名 2 个", "  等你定.md → ASK.md", "要改引用 4 处，在 2 个文件里", "  CLAUDE.md：3 处", "认不出的中文名", "  实验/监看-A.md → lab/监看-A.md", "  lab/用量.csv", "rapp host rename --yes"] {
            assert!(t.contains(want), "{want}\n{t}");
        }
        assert!(t.contains("没有改动"), "{t}");
        p.conflicts.push(mv("现状.md", "STATUS.md"));
        let t = rename_preview(&p);
        assert!(t.contains("已经有了") && t.contains("  现状.md → STATUS.md") && t.contains("先处理"), "{t}");
        p.links.push("实验/x.md".into());
        let t = rename_preview(&p);
        assert!(t.contains("是链接") && t.contains("  实验/x.md"), "{t}");
        let t = rename_preview(&Plan::default());
        assert!(t.starts_with("没有要改的"), "{t}");
        let t = rename_done(&p, Path::new("/h/.rapp-host/rename-backup-1"), &["记录没更新".into()]);
        assert!(t.contains("改了 2 个名、4 处引用") && t.contains("/h/.rapp-host/rename-backup-1") && t.contains("重读") && t.contains("记录没更新"), "{t}");
    }

    #[test]
    fn dir_order() {
        let cwd = std::env::temp_dir();
        let (a, b) = if cfg!(windows) { (r"C:\a", r"C:\b") } else { ("/a", "/b") };
        assert_eq!(dir_of(Some(a.into()), Some(b.into()), cwd.clone()), PathBuf::from(a));
        assert_eq!(dir_of(None, Some(b.into()), cwd.clone()), PathBuf::from(b));
        assert_eq!(dir_of(None, Some("".into()), cwd.clone()), cwd);
        assert!(dir_of(Some("rel".into()), None, cwd).is_absolute());
    }

    #[test]
    fn parse_tally() {
        let p = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(p("tally").unwrap(), (What::Tally { on: None, days: 7 }, Opts::default()));
        assert_eq!(p("tally mini --days 3 --json").unwrap(), (What::Tally { on: Some("mini".into()), days: 3 }, Opts { dir: None, json: true }));
        assert!(p("tally --days 0").is_err());
        assert!(p("tally --days 91").is_err());
        assert!(p("tally a b").is_err());
    }

    #[test]
    fn parse_look() {
        let p = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>()).map(|(w, _)| w);
        assert_eq!(p("look").unwrap(), What::Look(LookCmd::Show));
        assert_eq!(p("look on").unwrap(), What::Look(LookCmd::Night { on: true, all: false }));
        assert_eq!(p("look off --all").unwrap(), What::Look(LookCmd::Night { on: false, all: true }));
        assert_eq!(p("look lines 10,30,60,100").unwrap(), What::Look(LookCmd::Lines(Some(vec![10, 30, 60, 100]))));
        assert_eq!(p("look lines off").unwrap(), What::Look(LookCmd::Lines(None)));
        for bad in ["look lines 10,10,60,100", "look lines 0,1,2,3", "look lines 1,2,3", "look --all", "look lines", "look up"] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tally_lines_say_since_and_marks() {
        let since = chrono::NaiveDate::from_ymd_opt(2026, 12, 13).unwrap().and_hms_opt(18, 5, 0).unwrap().and_local_timezone(chrono::Local).unwrap().timestamp();
        let r = json!({"name": "森·太一", "since": since, "total": 320, "waiting": 3, "returned": 1, "level": null, "days": 7, "unread": 0, "cut": false, "recent": [
            {"at": since, "from": {"kind": "owner"}, "head": "把发版说明改成英文在前", "mark": "counted"},
            {"at": since, "from": {"kind": "relayed", "label": "Xiaobu 小布", "task": "wx-a"}, "head": "峻哥要周报", "mark": "waiting"},
            {"at": since, "from": {"kind": "host", "label": "Brece M4 老布"}, "head": "帮我看图", "mark": "for_others"},
        ]});
        let l = tally_lines(&r);
        assert_eq!(l[0], "森·太一：从 12-13 18:05 数起，给东家做完 320 件（另有 3 件交差不到一天，1 件被退回）；每级的线还没定，谁都不升级");
        assert_eq!(l[1], "最近 7 天做完的 3 件：");
        assert_eq!(l[2], "  12-13 18:05 东家 · 把发版说明改成英文在前");
        assert_eq!(l[3], "  12-13 18:05 Xiaobu 小布 转来的东家的活 · 峻哥要周报（交差不到一天）");
        assert_eq!(l[4], "  12-13 18:05 Brece M4 老布 派的 · 帮我看图（不算）");
        let r = json!({"name": "小布", "since": since, "total": 12, "waiting": 0, "returned": 0, "level": 2, "days": 7, "recent": []});
        assert_eq!(tally_lines(&r)[0], "小布：从 12-13 18:05 数起，给东家做完 12 件，第 2 级");
        assert_eq!(tally_lines(&json!({"name": "x", "since": null}))[0], "x：还没有终端历史，数不出来");
    }

    #[test]
    fn look_lines_say_the_switches() {
        let l = look_lines(&json!({"night_all": false, "night_here": true, "lines": null, "center": true}));
        assert_eq!(l, ["夜里换装回顾：所有 Host 关，这台的 Host 开（两个都开才走）", "每级的线：还没定，谁都不升级"]);
        let l = look_lines(&json!({"night_all": true, "night_here": true, "lines": [10, 30, 60, 100], "center": false}));
        assert_eq!(l[1], "每级的线：2 级 10 件、3 级 30 件、4 级 60 件、5 级 100 件");
        assert_eq!(l[2], "读不到中心服务：全部按关算");
    }

    #[test]
    fn the_usage_has_the_host_lines() {
        for w in ["rapp host tally", "rapp host look", "rapp host init", "rapp host patrol", "rapp host install --harness <程序名>", "rapp host emit", "rapp host profile", "rapp host lessons", "rapp host rename [--yes]", "rapp host cron list", "rapp host cron add", "rapp host cron runs", "rapp host send"] {
            assert!(crate::args::USAGE.contains(w), "{w}");
        }
    }
}
