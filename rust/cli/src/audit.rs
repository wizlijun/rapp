//! `rapp audit [--days N] [--json]` (exec-permission spec §4.9): the audit record of this device, read straight from
//! `local/audit/`. Never in a rApp terminal: an agent there is not to read it, and its sandbox keeps it out of
//! `local/` anyway, which is why this does not ask the service.

use crate::out::Out;
use crate::say::plain;
use rapp_net::audit::{self, Line, MAX_DAYS};
use serde_json::json;

pub const IN_TERM: &str = "不能在 rApp 的终端里看审计记录";

/// `--days N` (1 to `MAX_DAYS`, today only when not given) and `--json`.
pub fn parse(args: &[String]) -> Result<(u32, bool), String> {
    let (mut days, mut json) = (1, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--days" => {
                let n = it.next().ok_or("--days 后面要写天数")?;
                days = n.parse::<u32>().ok().filter(|d| (1..=MAX_DAYS).contains(d)).ok_or(format!("--days 要在 1 到 {MAX_DAYS} 之间"))?;
            }
            other => return Err(format!("不认识的选项：{other}")),
        }
    }
    Ok((days, json))
}

fn via_word(v: &str) -> &str {
    match v {
        "send" => "送命令",
        "open" => "开终端",
        "answer" => "答确认框",
        "trust" => "放行记录",
        "host_start" => "启动 Host",
        "app" => "操作 app",
        "host_send" => "给 Host 送话",
        "mcp" => "Claude 应用给 Host 送话",
        "roundtable" => "圆桌说话",
        "clean" => "清理终端",
        "clean_undo" => "撤销清理",
        "tv" => "电视",
        o => o,
    }
}

fn decision_word(d: &str) -> &str {
    match d {
        "open" => "已放开，直接做了",
        "allowed_once" => "允许这一次",
        "denied" => "拒绝",
        "void" => "作废",
        "expired" => "过期",
        "refused" => "没让终端答",
        "answered" => "人答了",
        "opened" => "放开",
        "closed" => "收回",
        "reopened" => "找回",
        "sent" => "送到了",
        // `rapp tv` (via `tv`): the command.
        "show" => "切台",
        "meeting" => "回会议",
        "add" => "登记台",
        "rm" => "删台",
        // Why a line did not go to a Host (`host_send`).
        "no host" => "没有 Host",
        "self" => "给自己送",
        "starting" => "Host 刚启动",
        "down" => "Host 的程序没在跑",
        "blocked" => "Host 在等人回答",
        "working" => "Host 在忙",
        "typed" => "有人刚打过字",
        "busy" | "changed" => "状态刚变",
        "too long" => "太长",
        "empty" => "空的",
        "left" => "送话的一方已经走了",
        "terminal sessions are off" => "终端功能没开",
        // What the sending side can record of another device (`far::host_send`).
        "offline" => "对方不在线",
        "unsure" => "不知道送到没有",
        "bad arguments" => "参数不对",
        "old device" | "old version" => "对方版本旧",
        "not_running" => "服务没在跑",
        "unknown device" | "unknown name" => "不认识这台设备",
        "no key" => "本机还没有接入",
        "not trusted" | "host key mismatch" | "bad key" | "key changed" | "relay identity mismatch" => "对方的身份对不上",
        "password required" | "bad password" => "本机还没登录过对方",
        "public device" => "对方是公共电脑",
        "not available before login" => "对方还没登录",
        "other user" => "对方是别的用户在用",
        "bad reply" => "对方的回答看不懂",
        "not own" => "不是它开的终端",
        "not found" => "找不到 Host 的终端",
        "gone" => "Host 的终端已经结束",
        "asking" => "Host 在等人回答",
        o => o,
    }
}

/// The names of other devices this one knows (`local/device-names.json`), by id.
fn device_names(root: &std::path::Path) -> std::collections::HashMap<String, String> {
    let path = rapp_net::config::local(root).join("device-names.json");
    let v: serde_json::Value = std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v["names"]
        .as_object()
        .map(|m| m.iter().filter_map(|(id, e)| Some((id.clone(), e["name"].as_str()?.to_string()))).collect())
        .unwrap_or_default()
}

/// A person, with the device they answered on: by its name when known, else its id.
fn person(device: Option<&str>, names: &std::collections::HashMap<String, String>) -> String {
    match device.filter(|d| !d.is_empty()) {
        Some(d) => format!("人（{}）", names.get(d).map_or(d, String::as_str)),
        None => "人".into(),
    }
}

/// One line per record: time, who, how, the target, the kinds, what came of it, the words.
pub fn table(lines: &[Line], names: &std::collections::HashMap<String, String>) -> String {
    use chrono::TimeZone;
    let mut out = String::new();
    for l in lines {
        let at = chrono::Local.timestamp_millis_opt(l.ts as i64).single().map_or_else(|| l.ts.to_string(), |t| t.format("%m-%d %H:%M:%S").to_string());
        let term = |t: &Option<audit::Term>| t.as_ref().map(|t| if t.name.is_empty() { t.id.clone() } else { t.name.clone() });
        let who = match l.who.as_str() {
            "person" => person(l.device.as_deref(), names),
            "mcp" => "Claude 应用".into(),
            // The owner in the round-table window (`rapp chat say --owner`): on another device when `device` says one.
            "owner" => match l.device.as_deref().filter(|d| !d.is_empty()) {
                Some(d) => format!("东家（{}）", names.get(d).map_or(d, String::as_str)),
                None => "东家".into(),
            },
            _ => term(&l.caller).unwrap_or_else(|| "终端".into()),
        };
        let kind = match &l.never {
            Some(n) => format!("永远要问：{n}"),
            None => l.kind.join("，"),
        };
        // A clean names every terminal it did something to (term-clean spec §9).
        let target = match l.targets.is_empty() {
            true => term(&l.target).unwrap_or_default(),
            false => l.targets.iter().map(|t| if t.name.is_empty() { t.id.clone() } else { t.name.clone() }).collect::<Vec<_>>().join("、"),
        };
        let decision = if l.via == audit::via::CLEAN { "关掉" } else { decision_word(&l.decision) };
        let cells = [at, who, via_word(&l.via).into(), target, kind, decision.into(), l.text.clone().unwrap_or_default()];
        out.push_str(&cells.iter().map(|c| plain(c)).collect::<Vec<_>>().join("\t"));
        out.push('\n');
    }
    out
}

pub fn run(days: u32, json: bool) {
    let out = Out { json };
    if std::env::var("RAPP_TERM").is_ok_and(|t| !t.is_empty()) {
        out.fail("in_term", IN_TERM, None);
    }
    let Some(root) = crate::ipc::data_root() else { out.fail("failed", "找不到 rApp 的数据目录", None) };
    let lines = audit::read(&root, days, chrono::Local::now().date_naive());
    let text = if lines.is_empty() { "这段时间没有记录".to_string() } else { table(&lines, &device_names(&root)).trim_end().to_string() };
    out.ok(json!({"lines": lines}), &text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<(u32, bool), String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn what_it_takes() {
        assert_eq!(p(&[]), Ok((1, false)));
        assert_eq!(p(&["--days", "7", "--json"]), Ok((7, true)));
        assert_eq!(p(&["--days", "366"]), Ok((366, false)));
        for bad in [&["--days", "0"][..], &["--days", "367"], &["--days"], &["--days", "x"], &["--all"]] {
            assert!(p(bad).is_err(), "{bad:?}");
        }
    }

    /// rapp-mcp spec §5.2: a line the Claude app sent reads as the Claude app's.
    #[test]
    fn a_line_from_the_claude_app_says_so() {
        let l = Line { ts: 0, via: audit::via::MCP.into(), who: audit::who::MCP.into(), text: Some("看一下（来自 Claude 应用）".into()), decision: "sent".into(), ..Default::default() };
        let t = table(&[l], &Default::default());
        assert!(t.contains("\tClaude 应用\tClaude 应用给 Host 送话\t"), "{t}");
        assert!(t.contains("送到了"), "{t}");
    }

    #[test]
    fn a_line_reads_whole_and_plain() {
        let l = Line {
            ts: 0,
            via: "send".into(),
            who: "term".into(),
            caller: Some(audit::Term { id: "term:pty:a".into(), name: "host".into(), cwd: None }),
            target: Some(audit::Term { id: "term:pty:b".into(), name: "zsh".into(), cwd: Some("/w".into()) }),
            never: Some("delete".into()),
            text: Some("rm -rf /\u{1b}[2J".into()),
            decision: "denied".into(),
            ..Default::default()
        };
        let t = table(&[l], &Default::default());
        let cells: Vec<&str> = t.trim_end().split('\t').collect();
        assert_eq!(&cells[1..], ["host", "送命令", "zsh", "永远要问：delete", "拒绝", "rm -rf /[2J"]);
    }

    #[test]
    fn the_owner_at_the_round_table_reads_as_the_owner() {
        let l = |device: Option<&str>| Line {
            ts: 0,
            via: audit::via::ROUNDTABLE.into(),
            who: audit::who::OWNER.into(),
            device: device.map(String::from),
            target: Some(audit::Term { id: "term:pty:h".into(), name: "森·太一".into(), cwd: None }),
            text: Some("发吧（东家在 Brece M4 的圆桌说）".into()),
            decision: "sent".into(),
            ..Default::default()
        };
        let names = [("297283213".to_string(), "Brece M4".to_string())].into_iter().collect();
        let cells = |l: Line| table(&[l], &names).trim_end().split('\t').map(String::from).collect::<Vec<String>>();
        assert_eq!(&cells(l(None))[1..3], ["东家", "圆桌说话"]);
        assert_eq!(cells(l(Some("297283213")))[1], "东家（Brece M4）");
    }

    #[test]
    fn a_clean_line_names_each_terminal() {
        let t = |id: &str, name: &str| audit::Term { id: id.into(), name: name.into(), cwd: None };
        let l = Line {
            ts: 0,
            via: audit::via::CLEAN.into(),
            who: "term".into(),
            caller: Some(t("term:pty:h", "森·太一")),
            targets: vec![t("term:pty:a", "临时"), t("term:pty:b", "")],
            text: Some("关掉 1 个、拿掉 1 个".into()),
            decision: audit::decision::CLOSED.into(),
            host: Some(true),
            ..Default::default()
        };
        let cells: Vec<String> = table(&[l], &Default::default()).trim_end().split('\t').map(String::from).collect();
        assert_eq!(&cells[1..], ["森·太一", "清理终端", "临时、term:pty:b", "", "关掉", "关掉 1 个、拿掉 1 个"]);
        assert_eq!((via_word("clean_undo"), decision_word("reopened")), ("撤销清理", "找回"));
    }

    #[test]
    fn an_app_line_says_so() {
        assert_eq!(via_word("app"), "操作 app");
    }

    /// A line to a Host: sent, or why not in plain words.
    #[test]
    fn a_host_send_line_says_so() {
        assert_eq!((via_word("host_send"), decision_word("sent")), ("给 Host 送话", "送到了"));
        for (code, word) in [
            ("no host", "没有 Host"),
            ("self", "给自己送"),
            ("starting", "Host 刚启动"),
            ("down", "Host 的程序没在跑"),
            ("blocked", "Host 在等人回答"),
            ("working", "Host 在忙"),
            ("typed", "有人刚打过字"),
            ("busy", "状态刚变"),
            ("changed", "状态刚变"),
            ("too long", "太长"),
            ("empty", "空的"),
            ("left", "送话的一方已经走了"),
            ("terminal sessions are off", "终端功能没开"),
            ("offline", "对方不在线"),
            ("unsure", "不知道送到没有"),
            ("bad arguments", "参数不对"),
            ("old device", "对方版本旧"),
            ("old version", "对方版本旧"),
            ("not_running", "服务没在跑"),
            ("unknown device", "不认识这台设备"),
            ("no key", "本机还没有接入"),
            ("not trusted", "对方的身份对不上"),
            ("password required", "本机还没登录过对方"),
            ("public device", "对方是公共电脑"),
            ("not available before login", "对方还没登录"),
            ("bad reply", "对方的回答看不懂"),
        ] {
            assert_eq!(decision_word(code), word, "{code}");
        }
    }

    /// A person's line says which device they answered on, by name when this device knows it; one with no device (an
    /// older record) says only 人, not 人（）.
    #[test]
    fn a_person_reads_with_the_device() {
        let names = [("938893344".to_string(), "Duo".to_string())].into_iter().collect();
        assert_eq!(person(Some("938893344"), &names), "人（Duo）");
        assert_eq!(person(Some("120170667"), &names), "人（120170667）");
        assert_eq!(person(None, &names), "人");
        assert_eq!(person(Some(""), &names), "人");
    }
}
