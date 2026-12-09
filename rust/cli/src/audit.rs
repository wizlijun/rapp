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
        o => o,
    }
}

/// One line per record: time, who, how, the target, the kinds, what came of it, the words.
pub fn table(lines: &[Line]) -> String {
    use chrono::TimeZone;
    let mut out = String::new();
    for l in lines {
        let at = chrono::Local.timestamp_millis_opt(l.ts as i64).single().map_or_else(|| l.ts.to_string(), |t| t.format("%m-%d %H:%M:%S").to_string());
        let term = |t: &Option<audit::Term>| t.as_ref().map(|t| if t.name.is_empty() { t.id.clone() } else { t.name.clone() });
        let who = match l.who.as_str() {
            "person" => format!("人（{}）", l.device.clone().unwrap_or_default()),
            _ => term(&l.caller).unwrap_or_else(|| "终端".into()),
        };
        let kind = match &l.never {
            Some(n) => format!("永远要问：{n}"),
            None => l.kind.join("，"),
        };
        let cells = [at, who, via_word(&l.via).into(), term(&l.target).unwrap_or_default(), kind, decision_word(&l.decision).into(), l.text.clone().unwrap_or_default()];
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
    let text = if lines.is_empty() { "这段时间没有记录".to_string() } else { table(&lines).trim_end().to_string() };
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
        let t = table(&[l]);
        let cells: Vec<&str> = t.trim_end().split('\t').collect();
        assert_eq!(&cells[1..], ["host", "送命令", "zsh", "永远要问：delete", "拒绝", "rm -rf /[2J"]);
    }
}
