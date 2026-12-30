//! `rapp chat …` (round-table spec 2026-12-22 §11, plan Task 6 and 9): each Host as a chat. The local service's IPC
//! `chat_*` does the work; this prints it. Everything another device sent goes through `plain`.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::plain;
use serde_json::{json, Value};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service's own wait for the other devices (12 s a request, a few requests a device).
const CALL: Duration = Duration::from_secs(60);
pub const LIMIT_MAX: u32 = 200;

#[derive(Debug, PartialEq, Clone)]
pub enum Seat {
    Ls,
    Set(Vec<String>),
    Rm(String),
    Honor(String),
    Lead(String),
    /// How many the first ring holds (3…8).
    First(usize),
}

#[derive(Debug, PartialEq, Clone)]
pub enum What {
    Ls,
    /// `pair`: with `all`, only what these two Hosts said to each other.
    Log { device: Option<String>, all: bool, limit: Option<u32>, pair: Option<(String, String)> },
    Seen { device: String },
    Seat(Seat),
    /// `on`: none is whoever takes up what is said to everyone. `owner`: the owner says it in their own window (the round
    /// table), with the owner's token (round-table spec §9 rule 6). `trace`: the line's number for the logs (`rapp voice`
    /// gives one, rt-voice-lost's kind), never its words. `spoken` (spoken-say): the owner listens with the speaker on; the
    /// Host is asked for a short spoken answer first. `all` (say-all): to every seat, each Host told it was to everyone.
    Say { on: Option<String>, queue: bool, owner: bool, text: String, trace: Option<String>, spoken: bool, all: bool },
    Stop { on: String },
    /// A line held for the end of the turn (`say --queue` for Claude Code), taken back unsent: its number.
    Unsay { on: String, id: u64 },
    /// A suggestion in the group chat (a Host only).
    Note { text: String },
}

fn one(rest: &[String], missing: &str) -> Result<String, String> {
    match rest {
        [] => Err(missing.into()),
        [d] if d.starts_with("--") => Err(format!("不认识的选项：{d}")),
        [d] => Ok(d.clone()),
        [_, extra, ..] => Err(format!("多写了：{extra}")),
    }
}

/// A line's number as the service keeps it (`chat::trace_of`): letters, digits and `-`, at most 32.
fn is_trace(t: &str) -> bool {
    !t.is_empty() && t.len() <= 32 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// `--all` with `--on`.
pub const ALL_AND_ON: &str = "--all 是对在座的每一位说，不能和 --on 一起写";

/// `rapp chat say [--on 设备 | --all] [--queue] [--owner] [--spoken] [--trace 编号] [--json] [--] <一句话>`: after `--` all is words, and the words are one.
fn parse_say(args: &[String]) -> Result<(What, bool), String> {
    let (mut on, mut queue, mut owner, mut json, mut words, mut trace, mut spoken) = (None, false, false, false, vec![], None, false);
    let mut all = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" => {
                words.extend(it.by_ref().cloned());
                break;
            }
            "--on" => on = Some(it.next().filter(|v| !v.is_empty() && !v.starts_with("--")).cloned().ok_or("--on 后面要写设备")?),
            "--queue" => queue = true,
            "--owner" => owner = true,
            "--spoken" => spoken = true,
            "--all" => all = true,
            "--trace" => trace = Some(it.next().filter(|v| is_trace(v)).cloned().ok_or("--trace 后面要写编号（字母、数字和 -，最多 32 个）")?),
            "--json" => json = true,
            o if o.starts_with("--") => return Err(format!("不认识的选项：{o}")),
            w => words.push(w.to_string()),
        }
    }
    if all && on.is_some() {
        return Err(ALL_AND_ON.into());
    }
    match &words[..] {
        [] => Err("要写一句话".into()),
        [t] => Ok((What::Say { on, queue, owner, text: t.clone(), trace, spoken, all }, json)),
        _ => Err("只能写一句话；有空格就加引号".into()),
    }
}

/// `rapp chat note [--json] [--] <一句话>`: as `say`, the words one.
fn parse_note(args: &[String]) -> Result<(What, bool), String> {
    let (mut json, mut words) = (false, vec![]);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--" => {
                words.extend(it.by_ref().cloned());
                break;
            }
            "--json" => json = true,
            o if o.starts_with("--") => return Err(format!("不认识的选项：{o}")),
            w => words.push(w.to_string()),
        }
    }
    match &words[..] {
        [] => Err("要写一句话".into()),
        [t] => Ok((What::Note { text: t.clone() }, json)),
        _ => Err("只能写一句话；有空格就加引号".into()),
    }
}

/// `rest` is what comes after `chat`; the bool is `--json`.
pub fn parse(rest: &[String]) -> Result<(What, bool), String> {
    if rest.first().is_some_and(|v| v == "say") {
        return parse_say(&rest[1..]);
    }
    if rest.first().is_some_and(|v| v == "note") {
        return parse_note(&rest[1..]);
    }
    let json = rest.iter().any(|a| a == "--json");
    let rest: Vec<String> = rest.iter().filter(|a| *a != "--json").cloned().collect();
    let Some((verb, rest)) = rest.split_first() else { return Err("要写 ls、log、seen、seat、say、stop、unsay 或 note".into()) };
    let what = match verb.as_str() {
        "ls" => match rest {
            [] => What::Ls,
            [x, ..] => return Err(format!("多写了：{x}")),
        },
        "log" => {
            let (mut device, mut all, mut limit, mut pair) = (None, false, None, None);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--all" => all = true,
                    "--pair" => {
                        let mut two = || it.next().filter(|v| !v.starts_with("--")).cloned();
                        let (Some(a), Some(b)) = (two(), two()) else { return Err("--pair 后面要写两台设备".into()) };
                        if a == b {
                            return Err("--pair 要写两台不同的设备".into());
                        }
                        pair = Some((a, b));
                    }
                    "--limit" => {
                        let n = it.next().and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=LIMIT_MAX).contains(n));
                        limit = Some(n.ok_or_else(|| format!("--limit 要在 1 到 {LIMIT_MAX} 之间"))?);
                    }
                    o if o.starts_with("--") => return Err(format!("不认识的选项：{o}")),
                    d if device.is_none() => device = Some(d.to_string()),
                    x => return Err(format!("多写了：{x}")),
                }
            }
            if all && device.is_some() {
                return Err("--all 不用写设备".into());
            }
            if !all && device.is_none() {
                return Err(if pair.is_some() { "--pair 要和 --all 一起写".into() } else { "要写设备".into() });
            }
            if pair.is_some() && !all {
                return Err("--pair 要和 --all 一起写".into());
            }
            What::Log { device, all, limit, pair }
        }
        "seen" => What::Seen { device: one(rest, "要写设备")? },
        "stop" => match rest {
            [o, d] if o == "--on" && !d.starts_with("--") => What::Stop { on: d.clone() },
            [o] if o == "--on" => return Err("--on 后面要写设备".into()),
            [] => return Err("要写 --on 设备".into()),
            [x, ..] => return Err(format!("不认识的写法：{x}；要写 --on 设备")),
        },
        "unsay" => match rest {
            [o, d, n] if o == "--on" && !d.starts_with("--") => match n.parse::<u64>() {
                Ok(id) => What::Unsay { on: d.clone(), id },
                Err(_) => return Err(format!("排着的号要写数字：{n}")),
            },
            [o, d] if o == "--on" && !d.starts_with("--") => return Err("要写排着的那句的号（rapp chat say --queue 给的）".into()),
            [o] if o == "--on" => return Err("--on 后面要写设备".into()),
            [] => return Err("要写 --on 设备 和排着的号".into()),
            [x, ..] => return Err(format!("不认识的写法：{x}；要写 --on 设备 号")),
        },
        "seat" => What::Seat(match rest.split_first() {
            None => Seat::Ls,
            Some((w, r)) => match w.as_str() {
                "ls" if r.is_empty() => Seat::Ls,
                "ls" => return Err(format!("多写了：{}", r[0])),
                "set" if r.is_empty() => return Err("要写设备，由近到远".into()),
                "set" => Seat::Set(r.to_vec()),
                "rm" => Seat::Rm(one(r, "要写设备")?),
                "honor" => Seat::Honor(one(r, "要写设备")?),
                "lead" => Seat::Lead(one(r, "要写设备")?),
                "first" => {
                    let n = one(r, FIRST_USAGE)?;
                    Seat::First(n.parse().ok().filter(|n| (rapp_canvas::RING_FIRST_MIN..=rapp_canvas::RING_FIRST_MAX).contains(n)).ok_or(FIRST_USAGE)?)
                }
                w => return Err(format!("不认识的命令：chat seat {w}")),
            },
        }),
        v => return Err(format!("不认识的命令：chat {v}")),
    };
    Ok((what, json))
}

const FIRST_USAGE: &str = "第一圈坐几位：要写 3 到 8 之间的数";

/// The word for a state, as the round table says it (spec §2).
pub fn status_word(s: &str) -> &'static str {
    match s {
        "needs_you" => "等你",
        "news" => "有话说",
        "working" => "在干活",
        "idle" => "空着",
        _ => "离线",
    }
}

fn text(v: &Value) -> String {
    plain(v.as_str().unwrap_or(""))
}

fn first_line(v: &Value) -> String {
    plain(v.as_str().unwrap_or("").lines().find(|l| !l.trim().is_empty()).unwrap_or(""))
}

/// One line of `rapp chat ls`: seat, name, device, state, unseen, latest line; the seat of honor and the lead marked.
pub fn ls_line(h: &Value) -> String {
    let seat = h["seat"].as_u64().map_or("-".to_string(), |n| (n + 1).to_string());
    let mut cells = vec![seat, text(&h["name"]), text(&h["device_name"]), status_word(h["status"].as_str().unwrap_or("")).to_string()];
    cells.push(h["unseen"].as_u64().unwrap_or(0).to_string());
    let last = if h["status"] == "needs_you" {
        h["ask"]["msg"].as_str().map(|m| format!("等你：{}", plain(m))).unwrap_or_default()
    } else if h["error"] == "unknown device" {
        "这台设备没连过它，连上才能说话".to_string()
    } else if let Some(e) = h["error"].as_str().filter(|e| *e != "no host") {
        plain(e)
    } else {
        first_line(&h["last"]["text"])
    };
    cells.push(last);
    if h["honor"] == true {
        cells.push("上位".into());
    }
    if h["lead"] == true {
        cells.push("接话".into());
    }
    cells.join("\t")
}

fn clock(at: &Value) -> String {
    let Some(t) = at.as_i64().and_then(|t| chrono::DateTime::from_timestamp(t, 0)) else { return "--:--".into() };
    t.with_timezone(&chrono::Local).format("%m-%d %H:%M").to_string()
}

/// Who said a turn's line, in a line of the log.
fn who_word(w: &Value) -> String {
    match w["kind"].as_str() {
        Some("me") => "你".into(),
        Some("keys") => "你（在终端里敲的）".into(),
        Some("own") => "（它自己接着做）".into(),
        Some("auto") => "rApp".into(),
        _ => format!("来自 {}", text(&w["label"])),
    }
}

/// The lines of `rapp chat log` for the rows of `r` (a `chat_log` answer).
pub fn log_lines(r: &Value) -> Vec<String> {
    let name = text(&r["name"]);
    let mut out = vec![];
    if let Some(at) = r["stale_at"].as_i64() {
        out.push(format!("离线 · 上次看到的（{}）", clock(&json!(at))));
    }
    if r["old_device"] == true {
        out.push("那台的 rApp 版本太旧，看不到它最近的聊天记录".into());
    }
    if r["more"] == true {
        out.push("…（更早的用 --limit 看）".into());
    }
    for row in r["rows"].as_array().into_iter().flatten() {
        if row["kind"] == "new" {
            out.push("—— 新对话 ——".into());
            continue;
        }
        let said = row["text"].as_str().map(|t| plain(&t.replace('\n', " "))).unwrap_or_default();
        out.push(format!("{} {}：{}", clock(&row["at"]), who_word(&row["who"]), said).trim_end().to_string());
        let asked = row["asked"].as_array().map_or(0, Vec::len);
        if asked > 0 {
            out.push(format!("      （中间停下来问过 {asked} 次）"));
        }
        if let Some(a) = row["answer"].as_object() {
            let body: Vec<String> = a.get("text").and_then(Value::as_str).unwrap_or("").lines().map(plain).collect();
            let shown = body.iter().take(3).cloned().collect::<Vec<_>>().join("\n      ");
            let more = if body.len() > 3 || a.get("cut") == Some(&json!(true)) { " …" } else { "" };
            out.push(format!("{} {}：{}{}", clock(&a["at"].clone()), name, shown, more));
        }
    }
    out
}

/// Who said a turn's line in the group chat, and to whom: `你 → 小布`, `小布 对 小红B`; to everyone (say-all): `你 → 大家`,
/// `小布 → 大家`.
fn said_to(row: &Value) -> String {
    let to = text(&row["name"]);
    let w = &row["who"];
    if row["to_all"] == true {
        return match row["from_host"]["name"].as_str() {
            Some(n) => format!("{} → 大家", plain(n)),
            None => format!("{} → 大家", who_word(w)),
        };
    }
    match w["kind"].as_str() {
        Some("term") if row["from_host"].is_object() => format!("{} 对 {to}", text(&row["from_host"]["name"])),
        Some("own") => format!("{to}（它自己接着做）"),
        _ => format!("{} → {to}", who_word(w)),
    }
}

/// The lines of `rapp chat log --all` for `r` (a `chat_log {all}` answer): who is on duty and who takes up a line, then
/// the lines by time (the answer to the owner's marked 负责), the suggestions, and what waits for the owner at the end.
pub fn all_lines(r: &Value) -> Vec<String> {
    let hosts = r["hosts"].as_array().cloned().unwrap_or_default();
    let mut out = vec![];
    match r["pair"].as_array() {
        Some(p) => {
            let name = |id: &Value| hosts.iter().find(|h| &h["device"] == id).map(|h| text(&h["name"])).unwrap_or_else(|| text(id));
            out.push(format!("只看 {} 和 {} 之间说的", name(&p[0]), name(&p[1])));
        }
        None => {
            let lead = r["lead_name"].as_str().map(|l| format!(" · 不点名就给 {}", plain(l))).unwrap_or_default();
            out.push(format!("{} 位在岗{lead}", hosts.len()));
        }
    }
    for o in r["offline"].as_array().into_iter().flatten() {
        out.push(format!("看不到 {}：{} 连不上", text(&o["name"]), text(&o["device_name"])));
    }
    match r["notes"].as_str() {
        Some("no_center") => out.push("（没有中心服务：没有建议）".into()),
        Some("error") => out.push("（中心服务没有回话：这次没有建议）".into()),
        _ => {}
    }
    if r["more"] == true {
        out.push("…（更早的用 --limit 看）".into());
    }
    for row in r["rows"].as_array().into_iter().flatten() {
        if row["kind"] == "note" {
            out.push(format!("{} 建议 · {}：{}", clock(&row["at"]), text(&row["name"]), plain(&row["text"].as_str().unwrap_or("").replace('\n', " "))));
            continue;
        }
        // say-all: the words once; the others' turns of them only for their answers.
        if row["again"] != true {
            let said = row["text"].as_str().map(|t| plain(&t.replace('\n', " "))).unwrap_or_default();
            out.push(format!("{} {}：{}", clock(&row["at"]), said_to(row), said).trim_end().to_string());
        }
        if let Some(a) = row["answer"].as_object() {
            let body: Vec<String> = a.get("text").and_then(Value::as_str).unwrap_or("").lines().map(plain).collect();
            let shown = body.iter().take(3).cloned().collect::<Vec<_>>().join("\n      ");
            let more = if body.len() > 3 || a.get("cut") == Some(&json!(true)) { " …" } else { "" };
            let owner = matches!(row["who"]["kind"].as_str(), Some("me" | "keys")) && row["to_all"] != true;
            out.push(format!("{} {}{}：{}{}", clock(&a["at"].clone()), text(&row["name"]), if owner { "（负责）" } else { "" }, shown, more));
        }
    }
    for h in hosts.iter().filter(|h| h["ask"].is_object()) {
        out.push(format!("{} 等你：{}", text(&h["name"]), text(&h["ask"]["msg"])));
    }
    out
}

/// The code and the line for a `chat_note` that was not put in.
pub fn note_failure(code: &str) -> (&'static str, String) {
    match code {
        "not host" => ("not_host", "只有 Host 终端里能放建议".into()),
        "no_center" => ("no_center", "没有中心服务，放不了建议；大群照样能看能说".into()),
        "empty" => ("usage", "要写一句话".into()),
        "too long" => ("usage", "太长了：一条建议最多 2000 字节".into()),
        "busy" => ("busy", "认不出是哪个终端在调；过一会再试".into()),
        "no id" => ("failed", "这台设备还没有编号，放不了建议".into()),
        c => failure(c),
    }
}

fn seat_line(r: &Value) -> String {
    let mut out = vec![];
    for (n, s) in r["seats"].as_array().into_iter().flatten().enumerate() {
        let id = text(&s["device"]);
        let mut cells = vec![(n + 1).to_string(), s["name"].as_str().map(plain).unwrap_or_else(|| id.clone()), id.clone()];
        if r["honor"].as_str() == Some(id.as_str()) {
            cells.push("上位".into());
        }
        if r["lead"].as_str() == Some(id.as_str()) {
            cells.push("接话".into());
        }
        if let Some(d) = s["joined"].as_str() {
            cells.push(format!("入职 {}", plain(d)));
        }
        out.push(cells.join("\t"));
    }
    if out.is_empty() {
        out.push("还没有座位：有 Host 在岗的设备会自己排上".into());
    } else if let Some(f) = r["first"].as_u64() {
        out.push(format!("（第一圈坐 {f} 位，照你摆的；后面的按入职先后，早的靠里）"));
    }
    if r["where"] == "local" {
        out.push("（没有中心服务：座位只存在这台设备上）".into());
    }
    out.join("\n")
}

/// The line for the error `code` of a `chat_*` answer.
pub fn failure(code: &str) -> (&'static str, String) {
    match code {
        "unknown device" => ("no_device", "没有这台设备".into()),
        "offline" => ("offline", "那台设备连不上".into()),
        "no host" => ("no_host", "那台没有在岗的 Host".into()),
        "duplicate" => ("usage", "同一台设备写了两遍".into()),
        "unknown seat" => ("usage", "这台设备没有座位".into()),
        "bad first" => ("usage", FIRST_USAGE.into()),
        "usage" => ("usage", "写法不对".into()),
        "not queued" => ("usage", "没有排着的这一句：它已经送进去了，或者已经作废".into()),
        "old version" => ("unsupported", "那台设备的 rApp 太旧，不能撤；先升级它".into()),
        e if e.contains("unknown cmd") => ("unsupported", "本机的 rApp 服务太旧，不认 rapp chat；先升级".into()),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

/// What a person reads when a line went in (sketch `08-detail-reply-bar`), or is held for the end of the turn.
pub fn sent_line(r: &Value) -> String {
    let who = text(&r["name"]);
    if r["result"] == "held" {
        let device = r["device"].as_str().map(plain).unwrap_or_default();
        return format!("排着，这一轮完了送（{who}）。要撤：rapp chat unsay --on {device} {}", r["held_id"]);
    }
    let when = match r["when"].as_str() {
        Some("step") => " · 它这一步做完就读到",
        Some("turn") => " · 它这一轮做完才读到",
        Some("typing") => " · 等终端里没人打字就送",
        _ => "",
    };
    format!("送进去了{when}（{who}）")
}

/// The line, the code and the exit code for a `chat_say` that did not go.
pub fn not_sent(r: &Value) -> (String, String, i32) {
    let code = r["error"].as_str().unwrap_or_default();
    let device = r["device"].as_str().map(plain).unwrap_or_default();
    let line = match code {
        "unsure" => "不确定 · 送了，还没回音；先看看它的终端，再决定要不要重送".to_string(),
        "blocked" => match r["ask"]["msg"].as_str() {
            Some(m) => format!("没送到 · 它在等你回答：{}。先答它（手机或电脑上的卡片，或 rapp term send --answer）", plain(m)),
            None => "没送到 · 它在等你回答；先答它".to_string(),
        },
        "working" if r["no_queue"] == true => format!("没送到 · 它在忙，它用的工具没有「排到后面」的办法。等它空了再送：rapp host send --on {device} --wait 600 …"),
        "working" => format!("没送到 · 它在忙，现在收不下。等它空了再送：rapp host send --on {device} --wait 600 …"),
        "no lead" => "没写 --on，也还没有接话的人：先 rapp chat seat lead <设备>".to_string(),
        "no seats" => NO_SEATS.to_string(),
        OWNER_REFUSED => OWNER_SAY_LINE.to_string(),
        c if c.contains("unknown cmd") => OWNER_OLD_SERVICE.to_string(),
        _ => {
            let (_, l) = failure(code);
            let l = if matches!(failure(code).0, "failed") { crate::host::sent_not(r).1 } else { l };
            format!("没送到 · {l}")
        }
    };
    let exit = match code {
        "no lead" | "no seats" => 2,
        OWNER_REFUSED => 5,
        c if c.contains("unknown cmd") => 5,
        c => crate::host::send_exit(c),
    };
    (code.to_string(), line, exit)
}

/// `--all` with nobody seated.
pub const NO_SEATS: &str = "没送 · 还没有人入座：有 Host 在岗的设备会自己排上，也可以 rapp chat seat set <设备>…";

/// The service's code for a command only the owner may give ([`crate::ipc::OWNER_REFUSED`]).
const OWNER_REFUSED: &str = crate::ipc::OWNER_REFUSED;
/// `--owner` without the owner's token: in a Host's or a crew's sandbox, or what they started; never sent as anybody else's.
pub const OWNER_SAY_LINE: &str =
    "没送 · --owner 只给东家本人在自己的圆桌窗口里用，这里拿不到 rApp 的东家凭据（Host、小弟和它们开的程序都拿不到）。从程序坞或访达打开圆桌窗口再说";
/// `--owner` to a service from before it.
const OWNER_OLD_SERVICE: &str = "没送 · 本机的 rApp 服务太旧，不认 --owner；先升级";

/// The request for `rapp chat say`: with `--owner` the owner's token and no caller (neither `RAPP_TERM` nor the process
/// counts then), or why it cannot be had; without, the terminal `RAPP_TERM` names.
/// `local`: the service's `local/`, where `owner.token` is. `spoken`, `all`: as [`What::Say`]; the service adds the lines.
#[allow(clippy::too_many_arguments)]
fn say_cmd(on: Option<String>, queue: bool, owner: bool, text: String, trace: Option<String>, spoken: bool, all: bool, rapp_term: Option<String>, local: &std::path::Path) -> Result<Value, &'static str> {
    let mut cmd = match owner {
        true => json!({"cmd": "chat_say_owner", "device": on, "text": text}),
        false => json!({"cmd": "chat_say", "device": on, "caller": rapp_term, "text": text}),
    };
    if queue {
        cmd["queue"] = json!(true);
    }
    if let Some(t) = trace {
        cmd["trace"] = json!(t);
    }
    if spoken {
        cmd["spoken"] = json!(true);
    }
    if all {
        cmd["all"] = json!(true);
    }
    match owner {
        true => ipc::with_owner_in(cmd, local).map_err(|e| if e == crate::ipc::OWNER_ONLY_LINE { OWNER_SAY_LINE } else { OWNER_OLD_SERVICE }),
        false => Ok(cmd),
    }
}

/// With `--spoken`: whether the service took it (`spoken` in its answer). One from before it leaves it be and says the
/// words as they are (nothing is refused for it): `spoken: false` then, and a person is told.
fn spoken_of(r: &mut Value, asked: bool) -> bool {
    if !asked {
        return true;
    }
    let took = r["spoken"] == true;
    r["spoken"] = json!(took);
    took
}

/// With `--all`: whether the service took it (`all` in its answer). One from before it said the words to whoever takes up
/// what is said to everyone, as without: `all: false` then, and a person is told.
fn all_of(r: &mut Value, asked: bool) -> bool {
    if !asked {
        return true;
    }
    let took = r["all"] == true;
    r["all"] = json!(took);
    took
}

/// What a person reads after the line when the service did not take `--all`.
pub const ALL_OLD_SERVICE: &str = "（本机的 rApp 服务太旧，不认 --all：这句只送给了接话的人；升级后在座的都收到）";

/// The lines of `rapp chat say --all` for `r` (its answer): how many it reached, then one for each it was for, in the order
/// they sit: as a line to that one says it went, or why not, by its device.
pub fn say_all_lines(r: &Value) -> Vec<String> {
    let to = r["to"].as_array().cloned().unwrap_or_default();
    let went = to.iter().filter(|e| matches!(e["result"].as_str(), Some("sent" | "held"))).count();
    let mut out = vec![match went {
        0 => format!("对大家说了 · 一位也没送到，共 {} 位", to.len()),
        n => format!("对大家说了 · 送到 {n} 位，共 {} 位", to.len()),
    }];
    for e in &to {
        out.push(match e["result"].as_str() {
            Some("sent" | "held") => sent_line(e),
            _ => {
                let who = e["device_name"].as_str().or(e["name"].as_str()).or(e["device"].as_str()).map(plain).unwrap_or_default();
                format!("{who} · {}", not_sent(e).1)
            }
        });
    }
    out
}

/// What a person reads after the line when the service did not take `--spoken`.
pub const SPOKEN_OLD_SERVICE: &str = "（本机的 rApp 服务太旧，不认 --spoken：话照常送了，没带「先说短句」的要求；升级后就有）";

#[allow(clippy::too_many_arguments)]
async fn say(on: Option<String>, queue: bool, owner: bool, text_: String, trace: Option<String>, spoken: bool, all: bool, json_out: bool) -> ! {
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    let cmd = match say_cmd(on, queue, owner, text_, trace, spoken, all, caller, &ipc::local_dir()) {
        Ok(c) => c,
        Err(line) => {
            let code = if line == OWNER_SAY_LINE { OWNER_REFUSED } else { "unsupported" };
            if json_out {
                println!("{}", json!({"ok": false, "error": code, "message": line}));
            } else {
                eprintln!("{line}");
            }
            std::process::exit(5)
        }
    };
    let mut r = match ipc::call(cmd, CALL).await {
        Ok(r) => r,
        Err(Gone) => Out { json: json_out }.fail("not_running", NOT_RUNNING, None),
    };
    let took = spoken_of(&mut r, spoken);
    let took_all = all_of(&mut r, all);
    if !took_all && !json_out {
        eprintln!("{ALL_OLD_SERVICE}");
    }
    // say-all: a line for each.
    if r["to"].is_array() {
        if !took && !json_out {
            eprintln!("{SPOKEN_OLD_SERVICE}");
        }
        let lines = say_all_lines(&r).join("\n");
        if r["ok"] == true {
            Out { json: json_out }.ok(r.clone(), &lines);
        }
        let first = r["to"].as_array().and_then(|t| t.first()).cloned().unwrap_or(Value::Null);
        let exit = not_sent(&first).2;
        if json_out {
            let mut v = r.clone();
            (v["ok"], v["message"]) = (json!(false), json!(lines));
            println!("{v}");
        } else {
            eprintln!("{lines}");
        }
        std::process::exit(exit)
    }
    if r["ok"] == true {
        if !took && !json_out {
            eprintln!("{SPOKEN_OLD_SERVICE}");
        }
        Out { json: json_out }.ok(r.clone(), &sent_line(&r));
    }
    let (code, line, exit) = not_sent(&r);
    if json_out {
        let mut v = r.clone();
        (v["ok"], v["error"], v["message"]) = (json!(false), json!(code), json!(line));
        println!("{v}");
    } else {
        eprintln!("{line}");
    }
    std::process::exit(exit)
}

async fn note(text_: String, json_out: bool) -> ! {
    let out = Out { json: json_out };
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    let r = match ipc::call(json!({"cmd": "chat_note", "caller": caller, "text": text_}), CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] == true {
        out.ok(r.clone(), "放进大群了，标着「建议」；不会送进谁的终端");
    }
    let (code, line) = note_failure(r["error"].as_str().unwrap_or_default());
    out.fail(code, &line, None)
}

async fn unsay(on: String, id: u64, json_out: bool) -> ! {
    let out = Out { json: json_out };
    let r = match ipc::call(json!({"cmd": "chat_unsay", "device": on, "held_id": id}), CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] == true {
        out.ok(r.clone(), "撤回了，这句不会送进去");
    }
    let (code, line) = failure(r["error"].as_str().unwrap_or_default());
    out.fail(code, &line, None)
}

async fn stop(on: String, json_out: bool) -> ! {
    let out = Out { json: json_out };
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    let r = match ipc::call(json!({"cmd": "chat_stop", "device": on, "caller": caller}), CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] == true {
        out.ok(r.clone(), &format!("让 {} 停下了", text(&r["name"])));
    }
    let code = r["error"].as_str().unwrap_or_default();
    let line = match code {
        "not working" => "它没在干活，不用停".to_string(),
        "no stop" => "它用的工具还没试过怎么停；进终端自己停".to_string(),
        "asking" => "它刚停下来在等你回答，没有送停".to_string(),
        c => failure(c).1,
    };
    out.fail(if code == "not working" || code == "asking" { "usage" } else { failure(code).0 }, &line, None)
}

pub async fn run(what: What, json_out: bool) -> ! {
    let out = Out { json: json_out };
    match what {
        What::Say { on, queue, owner, text, trace, spoken, all } => say(on, queue, owner, text, trace, spoken, all, json_out).await,
        What::Stop { on } => stop(on, json_out).await,
        What::Note { text } => note(text, json_out).await,
        What::Unsay { on, id } => unsay(on, id, json_out).await,
        _ => {}
    }
    let cmd = match &what {
        What::Ls => json!({"cmd": "chat_ls"}),
        What::Log { all: true, limit, pair, .. } => json!({"cmd": "chat_log", "all": true, "limit": limit, "pair": pair.as_ref().map(|(a, b)| vec![a, b])}),
        What::Log { device, limit, .. } => json!({"cmd": "chat_log", "device": device, "limit": limit}),
        What::Seen { device } => json!({"cmd": "chat_seen", "device": device}),
        What::Seat(s) => match s {
            Seat::Ls => json!({"cmd": "chat_seat", "op": "ls"}),
            Seat::Set(order) => json!({"cmd": "chat_seat", "op": "set", "order": order}),
            Seat::Rm(d) => json!({"cmd": "chat_seat", "op": "rm", "device": d}),
            Seat::Honor(d) => json!({"cmd": "chat_seat", "op": "honor", "device": d}),
            Seat::Lead(d) => json!({"cmd": "chat_seat", "op": "lead", "device": d}),
            Seat::First(n) => json!({"cmd": "chat_seat", "op": "first", "first": n}),
        },
        What::Say { .. } | What::Stop { .. } | What::Note { .. } | What::Unsay { .. } => unreachable!(),
    };
    let r = match ipc::call(cmd, CALL).await {
        Ok(r) => r,
        Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
    };
    if r["ok"] != true {
        let (code, line) = failure(r["error"].as_str().unwrap_or(""));
        out.fail(code, &line, None);
    }
    let mut v = r.clone();
    if let Some(o) = v.as_object_mut() {
        o.remove("ok");
    }
    let line = match &what {
        What::Ls => {
            let hosts = r["hosts"].as_array().cloned().unwrap_or_default();
            if hosts.is_empty() {
                "没有在岗的 Host".to_string()
            } else {
                hosts.iter().map(ls_line).collect::<Vec<_>>().join("\n")
            }
        }
        What::Log { all: true, .. } => all_lines(&r).join("\n"),
        What::Log { .. } => log_lines(&r).join("\n"),
        What::Seen { .. } => "标成看过了".to_string(),
        What::Seat(_) => seat_line(&r),
        What::Say { .. } | What::Stop { .. } | What::Note { .. } | What::Unsay { .. } => unreachable!(),
    };
    out.ok(v, &line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn chat_parses() {
        assert_eq!(p("ls").unwrap(), (What::Ls, false));
        assert_eq!(p("ls --json").unwrap(), (What::Ls, true));
        assert_eq!(p("log mini").unwrap().0, What::Log { device: Some("mini".into()), all: false, limit: None, pair: None });
        assert_eq!(p("log mini --limit 50").unwrap().0, What::Log { device: Some("mini".into()), all: false, limit: Some(50), pair: None });
        assert_eq!(p("log --all").unwrap().0, What::Log { device: None, all: true, limit: None, pair: None });
        assert_eq!(p("log --all --pair m4 mini").unwrap().0, What::Log { device: None, all: true, limit: None, pair: Some(("m4".into(), "mini".into())) });
        assert_eq!(p("seat set a b c").unwrap().0, What::Seat(Seat::Set(vec!["a".into(), "b".into(), "c".into()])));
        assert_eq!(p("seat").unwrap().0, What::Seat(Seat::Ls));
        assert_eq!(p("seat honor mini").unwrap().0, What::Seat(Seat::Honor("mini".into())));
        assert_eq!(p("seat first 5").unwrap().0, What::Seat(Seat::First(5)));
        for bad in ["seat first", "seat first 2", "seat first 9", "seat first x"] {
            assert_eq!(p(bad).unwrap_err(), FIRST_USAGE, "{bad}");
        }
        assert_eq!(p("seen mini --json").unwrap(), (What::Seen { device: "mini".into() }, true));
        for (bad, why) in [
            ("log --limit 0 mini", "--limit 要在 1 到 200 之间"),
            ("log --limit 201 mini", "--limit 要在 1 到 200 之间"),
            ("log", "要写设备"),
            ("log --all mini", "--all 不用写设备"),
            ("seen", "要写设备"),
            ("seen a b", "多写了：b"),
            ("seat honor", "要写设备"),
            ("seat set", "要写设备，由近到远"),
            ("seat x", "不认识的命令：chat seat x"),
            ("x", "不认识的命令：chat x"),
            ("ls a", "多写了：a"),
            ("", "要写 ls、log、seen、seat、say、stop、unsay 或 note"),
            ("log --pair a b", "--pair 要和 --all 一起写"),
            ("log mini --pair a b", "--pair 要和 --all 一起写"),
            ("log --all --pair a", "--pair 后面要写两台设备"),
            ("log --all --pair a a", "--pair 要写两台不同的设备"),
            ("stop", "要写 --on 设备"),
            ("stop --on", "--on 后面要写设备"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    #[test]
    fn chat_say_parses() {
        let say = |on: Option<&str>, queue: bool, t: &str| What::Say { on: on.map(String::from), queue, owner: false, text: t.into(), trace: None, spoken: false, all: false };
        assert_eq!(p("say x").unwrap(), (say(None, false, "x"), false));
        assert_eq!(p("say --on mini --queue x").unwrap().0, say(Some("mini"), true, "x"));
        assert_eq!(p("say --json -- --x").unwrap(), (say(None, false, "--x"), true));
        let one = ["say".to_string(), "写 一个 ok.txt".into()];
        assert_eq!(parse(&one).unwrap().0, say(None, false, "写 一个 ok.txt"));
        assert_eq!(p("say").unwrap_err(), "要写一句话");
        assert_eq!(p("say a b").unwrap_err(), "只能写一句话；有空格就加引号");
        assert_eq!(p("say --on").unwrap_err(), "--on 后面要写设备");
        assert_eq!(p("say --wait 3 x").unwrap_err(), "不认识的选项：--wait");
        let owner = What::Say { on: Some("mini".into()), queue: false, owner: true, text: "发吧".into(), trace: None, spoken: false, all: false };
        assert_eq!(p("say --owner --on mini --json 发吧").unwrap(), (owner, true));
        // `rapp voice`'s number goes with the line, for the logs (rapp-voice spec §6).
        let traced = What::Say { on: None, queue: false, owner: false, text: "x".into(), trace: Some("v00aa11bb".into()), spoken: false, all: false };
        assert_eq!(p("say --trace v00aa11bb x").unwrap(), (traced, false));
        // spoken-say: the round table with its speaker on.
        let spoken = What::Say { on: None, queue: false, owner: true, text: "几点了".into(), trace: Some("v1".into()), spoken: true, all: false };
        assert_eq!(p("say --owner --spoken --trace v1 --json 几点了").unwrap(), (spoken, true));
        for bad in ["say --trace x", "say --trace", "say --trace v_1 x", "say --trace v.1 x"] {
            assert!(p(bad).is_err(), "{bad}");
        }
    }

    /// `--owner` (round-table spec §9 rule 6): the owner's token and no caller, whatever `RAPP_TERM` says; without the token
    /// nothing is sent, and it is never sent as somebody else's.
    #[test]
    fn say_as_the_owner_takes_the_owner_token_and_no_caller() {
        let t = tempfile::tempdir().unwrap();
        let host = Some("term:pty:1798438389T00".to_string());
        // No token to read (a Host's sandbox): refused here, nothing goes.
        std::fs::write(t.path().join("owner.token"), "").unwrap();
        assert_eq!(say_cmd(None, false, true, "x".into(), None, false, false, host.clone(), t.path()), Err(OWNER_SAY_LINE));
        std::fs::write(t.path().join("owner.token"), "fake-owner-token\n").unwrap();
        let c = say_cmd(Some("mac2".into()), true, true, "发吧".into(), None, false, false, host.clone(), t.path()).unwrap();
        assert_eq!(c, json!({"cmd": "chat_say_owner", "device": "mac2", "text": "发吧", "queue": true, "owner": "fake-owner-token"}));
        // Without --owner: as before, the terminal RAPP_TERM names, and no token.
        let c = say_cmd(None, false, false, "x".into(), None, false, false, host.clone(), t.path()).unwrap();
        assert_eq!(c, json!({"cmd": "chat_say", "device": null, "caller": host, "text": "x"}));
        // --spoken asks the service for the line; the words go as they are.
        let c = say_cmd(None, false, true, "几点了".into(), None, true, false, host.clone(), t.path()).unwrap();
        assert_eq!(c, json!({"cmd": "chat_say_owner", "device": null, "text": "几点了", "spoken": true, "owner": "fake-owner-token"}));
        // The service said no, or does not know it.
        let (code, line, exit) = not_sent(&json!({"error": "owner only"}));
        assert_eq!((code.as_str(), line.as_str(), exit), ("owner only", OWNER_SAY_LINE, 5));
        let (_, line, exit) = not_sent(&json!({"error": "unknown cmd"}));
        assert_eq!((line.as_str(), exit), (OWNER_OLD_SERVICE, 5));
    }

    #[test]
    fn chat_stop_needs_on() {
        assert_eq!(p("stop --on mini").unwrap().0, What::Stop { on: "mini".into() });
        assert_eq!(p("unsay --on mini 3").unwrap(), (What::Unsay { on: "mini".into(), id: 3 }, false));
        assert!(p("unsay --on mini 3 --json").unwrap().1);
        assert!(p("unsay --on mini").is_err() && p("unsay --on mini x").is_err() && p("unsay 3").is_err());
        assert_eq!(p("stop mini").unwrap_err(), "不认识的写法：mini；要写 --on 设备");
    }

    /// spoken-say: `spoken` in the answer says whether the service took --spoken; one from before it says nothing, and the
    /// words went all the same: `spoken: false`. Without --spoken the answer is left as it is.
    #[test]
    fn spoken_is_told_back_or_false_from_an_older_service() {
        let mut r = json!({"ok": true, "spoken": true});
        assert!(spoken_of(&mut r, true));
        assert_eq!(r["spoken"], true);
        let mut old = json!({"ok": true, "result": "sent"});
        assert!(!spoken_of(&mut old, true));
        assert_eq!(old, json!({"ok": true, "result": "sent", "spoken": false}));
        let mut plain = json!({"ok": true});
        assert!(spoken_of(&mut plain, false));
        assert_eq!(plain, json!({"ok": true}));
    }

    #[test]
    fn sent_and_not_sent_lines() {
        assert_eq!(sent_line(&json!({"name": "森·太一", "when": "step"})), "送进去了 · 它这一步做完就读到（森·太一）");
        assert_eq!(sent_line(&json!({"name": "森·太一", "when": "now"})), "送进去了（森·太一）");
        let (c, l, e) = not_sent(&json!({"error": "working", "no_queue": true, "device": "mini"}));
        assert_eq!((c.as_str(), e), ("working", 3));
        assert!(l.starts_with("没送到 · 它在忙"), "{l}");
        let (_, l, e) = not_sent(&json!({"error": "blocked", "ask": {"msg": "发 0.15.240？"}}));
        assert_eq!(e, 3);
        assert!(l.contains("发 0.15.240？"), "{l}");
        assert_eq!(not_sent(&json!({"error": "unsure"})).1, "不确定 · 送了，还没回音；先看看它的终端，再决定要不要重送");
        assert_eq!(not_sent(&json!({"error": "no lead"})).2, 2);
    }

    #[test]
    fn ls_line_has_the_status_word() {
        let h = json!({"seat": 0, "name": "森·太一", "device_name": "mac2", "status": "needs_you", "unseen": 1, "ask": {"msg": "发 0.15.240？"}, "honor": true});
        assert_eq!(ls_line(&h), "1\t森·太一\tmac2\t等你\t1\t等你：发 0.15.240？\t上位");
        let h = json!({"seat": 2, "name": "小布", "device_name": "m4", "status": "news", "unseen": 2, "last": {"text": "\n周报写好了。\n第二行"}, "lead": true});
        assert_eq!(ls_line(&h), "3\t小布\tm4\t有话说\t2\t周报写好了。\t接话");
        assert_eq!(status_word("working"), "在干活");
        assert_eq!(status_word("idle"), "空着");
        assert_eq!(status_word("offline"), "离线");
    }

    #[test]
    fn a_held_line_says_how_to_take_it_back() {
        let r = json!({"ok": true, "result": "held", "held_id": 4, "name": "森·太一", "device": "mac2"});
        assert_eq!(sent_line(&r), "排着，这一轮完了送（森·太一）。要撤：rapp chat unsay --on mac2 4");
        assert_eq!(failure("not queued").0, "usage");
    }

    #[test]
    fn log_lines_show_turns_and_new_conversations() {
        let r = json!({"name": "森·太一", "rows": [
            {"kind": "turn", "at": 0, "who": {"kind": "me"}, "text": "发版前要先跑门禁吗", "asked": [], "answer": {"at": 0, "text": "要。\n门禁是绿的\n三\n四", "cut": false}},
            {"kind": "new", "at": 1, "why": "clear"},
            {"kind": "turn", "at": 2, "who": {"kind": "term", "label": "小布"}, "text": "看日志", "asked": [{}], "answer": null},
        ]});
        let l = log_lines(&r);
        assert!(l[0].ends_with("你：发版前要先跑门禁吗"), "{l:?}");
        assert!(l[1].ends_with("森·太一：要。\n      门禁是绿的\n      三 …"), "{l:?}");
        assert_eq!(l[2], "—— 新对话 ——");
        assert!(l[3].ends_with("来自 小布：看日志"), "{l:?}");
        assert_eq!(l[4], "      （中间停下来问过 1 次）");
    }

    /// say-all: --all is to every seat, never with --on; the request asks the service for it.
    #[test]
    fn say_all_parses_and_asks_for_everyone() {
        let all = What::Say { on: None, queue: false, owner: true, text: "大家好".into(), trace: None, spoken: true, all: true };
        assert_eq!(p("say --owner --all --spoken --json 大家好").unwrap(), (all, true));
        assert_eq!(p("say --all --on mini x").unwrap_err(), ALL_AND_ON);
        assert_eq!(p("say --on mini --all x").unwrap_err(), ALL_AND_ON);
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("owner.token"), "fake-owner-token\n").unwrap();
        let c = say_cmd(None, false, true, "大家好".into(), None, false, true, None, t.path()).unwrap();
        assert_eq!(c, json!({"cmd": "chat_say_owner", "device": null, "text": "大家好", "all": true, "owner": "fake-owner-token"}));
        let c = say_cmd(None, true, false, "大家好".into(), None, false, true, Some("term:pty:1".into()), t.path()).unwrap();
        assert_eq!(c, json!({"cmd": "chat_say", "device": null, "caller": "term:pty:1", "text": "大家好", "queue": true, "all": true}));
    }

    /// say-all: a line for each one it was for, in the order they sit, after how many it reached; an older service that
    /// took no --all said it to whoever takes it up, and that is told (`all: false`).
    #[test]
    fn say_all_has_a_line_for_each() {
        let r = json!({"ok": true, "result": "sent", "all": true, "to": [
            {"ok": true, "result": "sent", "when": "now", "device": "m4", "device_name": "Brece M4", "name": "小布"},
            {"ok": false, "result": "failed", "error": "offline", "device": "mini", "device_name": "Mac mini"},
            {"ok": true, "result": "held", "when": "held", "held_id": 3, "device": "mac2", "device_name": "Mac2", "name": "森·太一"},
        ]});
        assert_eq!(
            say_all_lines(&r),
            ["对大家说了 · 送到 2 位，共 3 位", "送进去了（小布）", "Mac mini · 没送到 · 那台设备连不上", "排着，这一轮完了送（森·太一）。要撤：rapp chat unsay --on mac2 3"]
        );
        let none = json!({"ok": false, "error": "not sent", "result": "failed", "all": true, "to": [{"ok": false, "error": "offline", "device": "mini", "device_name": "Mac mini"}]});
        assert_eq!(say_all_lines(&none), ["对大家说了 · 一位也没送到，共 1 位", "Mac mini · 没送到 · 那台设备连不上"]);
        assert_eq!(not_sent(&json!({"error": "no seats"})).1, NO_SEATS);
        let mut old = json!({"ok": true, "result": "sent", "name": "小布"});
        assert!(!all_of(&mut old, true));
        assert_eq!(old["all"], false);
        let mut new = r.clone();
        assert!(all_of(&mut new, true));
        let mut plain = json!({"ok": true});
        assert!(all_of(&mut plain, false));
        assert_eq!(plain, json!({"ok": true}));
    }

    /// say-all: in the group chat a line to everyone is `你 → 大家` once, then each one's answer.
    #[test]
    fn all_lines_have_a_line_to_everyone_once() {
        let r = json!({"all": true, "notes": "ok", "hosts": [{"device": "m4", "name": "小布"}, {"device": "mini", "name": "小红B"}], "rows": [
            {"kind": "turn", "at": 0, "device": "m4", "name": "小布", "who": {"kind": "me"}, "to_all": true, "text": "大家好", "answer": {"at": 0, "text": "好的"}},
            {"kind": "turn", "at": 0, "device": "mini", "name": "小红B", "who": {"kind": "me"}, "to_all": true, "again": true, "text": "大家好", "answer": {"at": 0, "text": "收到"}},
            {"kind": "turn", "at": 0, "device": "mini", "name": "小红B", "who": {"kind": "term", "label": "m4 小布"}, "from_host": {"device": "m4", "name": "小布"}, "to_all": true, "text": "开会了"},
        ]});
        let l = all_lines(&r);
        assert_eq!(l.len(), 5, "{l:?}");
        assert!(l[1].ends_with("你 → 大家：大家好"), "{l:?}");
        assert!(l[2].ends_with("小布：好的"), "{l:?}");
        assert!(l[3].ends_with("小红B：收到"), "{l:?}");
        assert!(l[4].ends_with("小布 → 大家：开会了"), "{l:?}");
    }

    #[test]
    fn chat_note_parses() {
        assert_eq!(p("note 登录那件事也写上").unwrap(), (What::Note { text: "登录那件事也写上".into() }, false));
        assert_eq!(p("note --json -- --x").unwrap(), (What::Note { text: "--x".into() }, true));
        assert_eq!(p("note").unwrap_err(), "要写一句话");
        assert_eq!(p("note a b").unwrap_err(), "只能写一句话；有空格就加引号");
        assert_eq!(p("note --on m4 x").unwrap_err(), "不认识的选项：--on");
        assert_eq!(note_failure("not host").0, "not_host");
        assert_eq!(note_failure("no_center").0, "no_center");
        assert_eq!(note_failure("too long").0, "usage");
    }

    #[test]
    fn all_lines_mark_who_said_it_to_whom() {
        let r = json!({"all": true, "lead_name": "小布", "notes": "ok", "offline": [{"name": "老布", "device_name": "air"}],
            "hosts": [{"device": "m4", "name": "小布"}, {"device": "mini", "name": "小红B"}, {"device": "mac2", "name": "森·太一", "ask": {"msg": "发 0.15.240？"}}],
            "rows": [
                {"kind": "turn", "at": 0, "device": "m4", "name": "小布", "who": {"kind": "me"}, "text": "周报什么时候好？", "answer": {"at": 0, "text": "我去问小红B。"}},
                {"kind": "turn", "at": 0, "device": "mini", "name": "小红B", "who": {"kind": "term", "label": "m4 小布"}, "from_host": {"device": "m4", "name": "小布"}, "text": "东家问周报", "answer": {"at": 0, "text": "四点前给。"}},
                {"kind": "note", "at": 0, "device": "air", "name": "老布", "text": "登录那件事也写上"},
                {"kind": "turn", "at": 0, "device": "mac2", "name": "森·太一", "who": {"kind": "term", "label": "小弟"}, "text": "做完了"},
            ]});
        let l = all_lines(&r);
        assert_eq!(l[0], "3 位在岗 · 不点名就给 小布");
        assert_eq!(l[1], "看不到 老布：air 连不上");
        assert!(l[2].ends_with("你 → 小布：周报什么时候好？"), "{l:?}");
        assert!(l[3].ends_with("小布（负责）：我去问小红B。"), "{l:?}");
        assert!(l[4].ends_with("小布 对 小红B：东家问周报"), "{l:?}");
        assert!(l[5].ends_with("小红B：四点前给。") && !l[5].contains("负责"), "{l:?}");
        assert!(l[6].ends_with("建议 · 老布：登录那件事也写上"), "{l:?}");
        assert!(l[7].ends_with("来自 小弟 → 森·太一：做完了"), "{l:?}");
        assert_eq!(l[8], "森·太一 等你：发 0.15.240？");
        let pair = json!({"pair": ["m4", "mini"], "notes": "ok", "hosts": [{"device": "m4", "name": "小布"}, {"device": "mini", "name": "小红B"}], "rows": []});
        assert_eq!(all_lines(&pair), ["只看 小布 和 小红B 之间说的"]);
        let none = json!({"notes": "no_center", "hosts": [], "rows": []});
        assert_eq!(all_lines(&none), ["0 位在岗", "（没有中心服务：没有建议）"]);
    }
}
