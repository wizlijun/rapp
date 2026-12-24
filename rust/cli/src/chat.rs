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
}

#[derive(Debug, PartialEq, Clone)]
pub enum What {
    Ls,
    Log { device: Option<String>, all: bool, limit: Option<u32> },
    Seen { device: String },
    Seat(Seat),
}

fn one(rest: &[String], missing: &str) -> Result<String, String> {
    match rest {
        [] => Err(missing.into()),
        [d] if d.starts_with("--") => Err(format!("不认识的选项：{d}")),
        [d] => Ok(d.clone()),
        [_, extra, ..] => Err(format!("多写了：{extra}")),
    }
}

/// `rest` is what comes after `chat`; the bool is `--json`.
pub fn parse(rest: &[String]) -> Result<(What, bool), String> {
    let json = rest.iter().any(|a| a == "--json");
    let rest: Vec<String> = rest.iter().filter(|a| *a != "--json").cloned().collect();
    let Some((verb, rest)) = rest.split_first() else { return Err("要写 ls、log、seen 或 seat".into()) };
    let what = match verb.as_str() {
        "ls" => match rest {
            [] => What::Ls,
            [x, ..] => return Err(format!("多写了：{x}")),
        },
        "log" => {
            let (mut device, mut all, mut limit) = (None, false, None);
            let mut it = rest.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--all" => all = true,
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
                return Err("要写设备".into());
            }
            What::Log { device, all, limit }
        }
        "seen" => What::Seen { device: one(rest, "要写设备")? },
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
                w => return Err(format!("不认识的命令：chat seat {w}")),
            },
        }),
        v => return Err(format!("不认识的命令：chat {v}")),
    };
    Ok((what, json))
}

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
        out.push(cells.join("\t"));
    }
    if out.is_empty() {
        out.push("还没有座位：有 Host 在岗的设备会自己排上".into());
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
        "usage" => ("usage", "写法不对".into()),
        e if e.contains("unknown cmd") => ("unsupported", "本机的 rApp 服务太旧，不认 rapp chat；先升级".into()),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

pub async fn run(what: What, json_out: bool) -> ! {
    let out = Out { json: json_out };
    let cmd = match &what {
        What::Ls => json!({"cmd": "chat_ls"}),
        What::Log { all: true, .. } => out.fail("usage", "还没做：rapp chat log --all（大群在第 6 片）", None),
        What::Log { device, limit, .. } => json!({"cmd": "chat_log", "device": device, "limit": limit}),
        What::Seen { device } => json!({"cmd": "chat_seen", "device": device}),
        What::Seat(s) => match s {
            Seat::Ls => json!({"cmd": "chat_seat", "op": "ls"}),
            Seat::Set(order) => json!({"cmd": "chat_seat", "op": "set", "order": order}),
            Seat::Rm(d) => json!({"cmd": "chat_seat", "op": "rm", "device": d}),
            Seat::Honor(d) => json!({"cmd": "chat_seat", "op": "honor", "device": d}),
            Seat::Lead(d) => json!({"cmd": "chat_seat", "op": "lead", "device": d}),
        },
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
        What::Log { .. } => log_lines(&r).join("\n"),
        What::Seen { .. } => "标成看过了".to_string(),
        What::Seat(_) => seat_line(&r),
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
        assert_eq!(p("log mini").unwrap().0, What::Log { device: Some("mini".into()), all: false, limit: None });
        assert_eq!(p("log mini --limit 50").unwrap().0, What::Log { device: Some("mini".into()), all: false, limit: Some(50) });
        assert_eq!(p("log --all").unwrap().0, What::Log { device: None, all: true, limit: None });
        assert_eq!(p("seat set a b c").unwrap().0, What::Seat(Seat::Set(vec!["a".into(), "b".into(), "c".into()])));
        assert_eq!(p("seat").unwrap().0, What::Seat(Seat::Ls));
        assert_eq!(p("seat honor mini").unwrap().0, What::Seat(Seat::Honor("mini".into())));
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
            ("", "要写 ls、log、seen 或 seat"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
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
}
