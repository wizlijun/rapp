//! `rapp tokens` (AI usage spec §14): each device's quota and today's work sheet, its tasks, its daily rows, and a
//! pick of the subscription with the most room left, through the local service's IPC (`tokens_all`, `ai_usage_tasks`,
//! `ai_usage_daily`, and `load_all` for the pick). Everything another device sent goes through `plain`.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::{columns, plain};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
const CALL: Duration = Duration::from_secs(40);

#[derive(Debug, PartialEq)]
pub enum What {
    Show { devices: Vec<String>, refresh: bool },
    Tasks { device: Option<String>, days: u64 },
    Daily { device: Option<String>, days: u64 },
    Pick,
    /// `tokens budget [--maze]`: the daily budget, or with `maze` the maze's share of it.
    Budget { maze: bool },
}

/// `rapp tokens [设备…] [--refresh]`, `tokens tasks [设备] [--today|--week|--days N]`, `tokens daily [设备] [--days N]`,
/// `tokens pick`; `--json` anywhere.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let json = args.iter().any(|a| a == "--json");
    let args: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    let sub = args.first().map(|s| s.as_str());
    let rest = |n: usize| args[n.min(args.len())..].to_vec();
    let mut words = Vec::new();
    let (mut days, mut refresh, mut maze) = (None, false, false);
    let mut it = rest(usize::from(matches!(sub, Some("tasks" | "daily" | "pick" | "budget")))).into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--refresh" if !matches!(sub, Some("tasks" | "daily" | "pick" | "budget")) => refresh = true,
            "--maze" if sub == Some("budget") => maze = true,
            "--today" if sub == Some("tasks") => days = Some(1),
            "--week" if sub == Some("tasks") => days = Some(7),
            "--days" if matches!(sub, Some("tasks" | "daily")) => {
                let n = it.next().and_then(|n| n.parse::<u64>().ok()).filter(|n| *n > 0).ok_or("--days 后面要写天数")?;
                days = Some(n);
            }
            f if f.starts_with("--") => return Err(format!("不认识的选项：{f}")),
            w => words.push(w.to_string()),
        }
    }
    let one = |words: Vec<String>| -> Result<Option<String>, String> {
        match words.as_slice() {
            [] => Ok(None),
            [d] => Ok(Some(d.clone())),
            [_, extra, ..] => Err(format!("多写了：{extra}")),
        }
    };
    let what = match sub {
        Some("tasks") => What::Tasks { device: one(words)?, days: days.unwrap_or(1) },
        Some("daily") => What::Daily { device: one(words)?, days: days.unwrap_or(30) },
        Some("pick") => {
            if let Some(w) = words.first() {
                return Err(format!("多写了：{w}"));
            }
            What::Pick
        }
        Some("budget") => {
            if let Some(w) = words.first() {
                return Err(format!("多写了：{w}"));
            }
            What::Budget { maze }
        }
        _ => What::Show { devices: words, refresh },
    };
    Ok((what, json))
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

/// 「5.1M」 for tokens.
pub fn tokens(n: f64) -> String {
    if n >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1}k", n / 1e3)
    } else {
        format!("{n:.0}")
    }
}

/// What `rapp tokens budget` prints from the `ai_usage_budget` answer; `maze`: the maze's share.
pub fn budget_line(r: &Value, maze: bool) -> String {
    let share = r["share"].as_u64().unwrap_or(0);
    match maze {
        true if share == 0 => "额度是「关」，不进迷宫".into(),
        true => format!("今晚迷宫额度约 {} token（上周日均 {} × {share}%）", tokens(num(&r["maze"])), tokens(num(&r["daily"]))),
        false => format!("日预算约 {} token（上周 7 天日均）", tokens(num(&r["daily"]))),
    }
}

fn hours(min: f64) -> String {
    format!("{:.1}h", min / 60.0)
}

/// 「≈$41.3」, 「$12.0」, 「实付 $12.0 · 折算 ≈$41.3」 or 「—」, in the device's currency.
pub fn cost(c: &Value, currency: &str, per_usd: f64) -> String {
    let sym = match currency {
        "CNY" => "¥",
        "JPY" => "¥",
        _ => "$",
    };
    let money = |usd: f64| {
        let x = usd * per_usd;
        if currency == "JPY" {
            format!("{sym}{x:.0}")
        } else {
            format!("{sym}{x:.1}")
        }
    };
    // Money spent shown in another currency is converted: 「约」. An equivalent is approximate anyway: 「≈」.
    let real = |usd: f64| if currency == "USD" { money(usd) } else { format!("约{}", money(usd)) };
    match (c["real"].as_f64(), c["equiv"].as_f64()) {
        (Some(r), Some(e)) => format!("实付 {} · 折算 ≈{}", real(r), money(e)),
        (Some(r), None) => real(r),
        (None, Some(e)) => format!("≈{}", money(e)),
        (None, None) => "—".into(),
    }
}

fn plan_name(p: &str) -> String {
    match p {
        "claude-pro" => "Pro".into(),
        "claude-max-5x" => "Max 5x".into(),
        "claude-max-20x" => "Max 20x".into(),
        "claude-team" => "Team".into(),
        "claude-enterprise" => "Enterprise".into(),
        "chatgpt-plus" => "Plus".into(),
        "chatgpt-pro" => "Pro".into(),
        "chatgpt-business" => "Business".into(),
        "chatgpt-enterprise" => "Enterprise".into(),
        "google-ai-pro" => "Google AI Pro".into(),
        "google-ai-ultra" => "Google AI Ultra".into(),
        "api" => "API 按量".into(),
        "none" => "不算钱".into(),
        "unknown" => "未知".into(),
        other => plain(other),
    }
}

fn kind_name(k: &str) -> String {
    match k {
        "5h" => "5 小时".into(),
        "week" => "本周".into(),
        other => plain(other),
    }
}

/// 「2h14m 后恢复」.
fn reset_in(resets_at: Option<i64>, now: i64) -> String {
    let Some(r) = resets_at else { return String::new() };
    let s = (r - now).max(0);
    if s >= 86400 {
        format!("{} 天后恢复", s / 86400)
    } else if s >= 3600 {
        format!("{}h{:02}m 后恢复", s / 3600, s / 60 % 60)
    } else {
        format!("{} 分钟后恢复", s / 60)
    }
}

/// One subscription's windows on one line.
fn quota_line(s: &Value, now: i64) -> String {
    let name = format!("{} · {}", plain(s["name"].as_str().unwrap_or("")), plan_name(s["plan"].as_str().unwrap_or("unknown")));
    if s["quota_link"] == false {
        return format!("{name}  未接入额度");
    }
    let ws: Vec<String> = s["windows"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|w| {
            let model = w["model"].as_str().map(|m| format!("（{}）", plain(m))).unwrap_or_default();
            if w["recovered"] == true {
                return format!("{}{model} 已恢复", kind_name(w["kind"].as_str().unwrap_or("")));
            }
            let mut t = format!("{}{model} 用了 {:.0}% · {}", kind_name(w["kind"].as_str().unwrap_or("")), num(&w["used_pct"]), reset_in(w["resets_at"].as_i64(), now));
            let age = now - w["read_at"].as_i64().unwrap_or(now);
            if age > 30 * 60 {
                t.push_str(&format!("（{} 分钟前）", age / 60));
            }
            if let Some(m) = w["eta_min"].as_i64() {
                t.push_str(&format!("，照现在的速度约 {m} 分钟后用完"));
            }
            match w["level"].as_str() {
                Some("danger") => t.push_str(" ！！"),
                Some("warn") => t.push_str(" ！"),
                _ => {}
            }
            t
        })
        .collect();
    if ws.is_empty() {
        format!("{name}  暂无额度数据")
    } else {
        format!("{name}  {}", ws.join("；"))
    }
}

/// The text `rapp tokens` prints: each device's work today, then the quotas, one per account.
pub fn show(reply: &Value, now: i64) -> String {
    let mut out = String::new();
    let mut quotas: BTreeMap<String, (i64, String, Vec<String>)> = BTreeMap::new();
    for d in reply["devices"].as_array().into_iter().flatten() {
        let mut name = plain(d["name"].as_str().unwrap_or(""));
        if d["local"] == true {
            name.push_str("（本机）");
        }
        let Some(a) = d.get("ai_usage").filter(|a| a.is_object()) else {
            let why = match d["error"].as_str().unwrap_or("") {
                "component_off" => "未开启 AI 用量".to_string(),
                "old version" | "unknown op" => "版本太旧，不支持".to_string(),
                "offline" => "不在线".to_string(),
                "no data" => "统计中…".to_string(),
                e => format!("读不到：{}", plain(e)),
            };
            out.push_str(&format!("{name}  {why}\n"));
            continue;
        };
        let (cur, per) = (a["currency"].as_str().unwrap_or("USD"), a["per_usd"].as_f64().unwrap_or(1.0));
        let t = &a["today"];
        let toks = num(&t["tokens"]["input"]) + num(&t["tokens"]["cache_write"]) + num(&t["tokens"]["output"]);
        let line = if a["backfilling"] == true {
            "统计中…".to_string()
        } else {
            format!(
                "今天 {} 个任务 · 忙碌 {} · 工时 {} · token {} · {}",
                t["tasks"].as_u64().unwrap_or(0),
                hours(num(&t["busy_min"])),
                hours(num(&t["work_min"])),
                tokens(toks),
                cost(&t["cost"], cur, per)
            )
        };
        out.push_str(&format!("{name}  {line}\n"));
        for s in a["subscriptions"].as_array().into_iter().flatten() {
            if s["windows"].as_array().is_none_or(Vec::is_empty) && s["quota_link"] != false {
                continue;
            }
            // One account on several devices is told once: the newest reading.
            let key = match s["account"].as_str() {
                Some(acc) => format!("{}|{acc}", s["provider"].as_str().unwrap_or("")),
                None => format!("{}|{}|{}", s["provider"].as_str().unwrap_or(""), s["plan"].as_str().unwrap_or(""), d["id"].as_str().unwrap_or("")),
            };
            let read = s["read_at"].as_i64().unwrap_or(0);
            let e = quotas.entry(key).or_insert((read, quota_line(s, now), vec![]));
            if read > e.0 {
                e.0 = read;
                e.1 = quota_line(s, now);
            }
            e.2.push(plain(d["name"].as_str().unwrap_or("")));
        }
    }
    if !quotas.is_empty() {
        out.push_str("额度\n");
        for (_, (_, line, devs)) in quotas {
            let shared = if devs.len() > 1 { format!("（{} 共用）", devs.join("、")) } else { String::new() };
            out.push_str(&format!("  {line}{shared}\n"));
        }
    }
    out
}

/// The table of `rapp tokens tasks`.
pub fn tasks_table(r: &Value, currency: &str, per: f64) -> String {
    let mut rows = vec![["任务", "项目", "CLI", "工时", "token", "成本"].map(String::from).to_vec()];
    for t in r["tasks"].as_array().into_iter().flatten() {
        let toks = num(&t["tokens"]["input"]) + num(&t["tokens"]["cache_write"]) + num(&t["tokens"]["output"]);
        let c = t["cost"].as_f64().map_or("—".to_string(), |usd| cost(&json!({"equiv": usd}), currency, per).trim_start_matches('≈').to_string());
        rows.push(vec![
            plain(t["title"].as_str().unwrap_or("（无标题）")),
            plain(t["project"].as_str().unwrap_or("—")),
            plain(t["provider"].as_str().unwrap_or("")),
            hours(num(&t["work_min"])),
            if toks > 0.0 { tokens(toks) } else { "—".into() },
            c,
        ]);
    }
    columns(&rows)
}

/// The table of `rapp tokens daily`.
pub fn daily_table(r: &Value) -> String {
    let (cur, per) = (r["currency"].as_str().unwrap_or("USD"), r["per_usd"].as_f64().unwrap_or(1.0));
    let mut rows = vec![["日期", "任务", "忙碌", "工时", "token", "成本"].map(String::from).to_vec()];
    for d in r["days"].as_array().into_iter().flatten() {
        let toks = num(&d["tokens"]["input"]) + num(&d["tokens"]["cache_write"]) + num(&d["tokens"]["output"]);
        rows.push(vec![
            plain(d["date"].as_str().unwrap_or("")),
            d["tasks"].as_u64().unwrap_or(0).to_string(),
            hours(num(&d["busy_min"])),
            hours(num(&d["work_min"])),
            tokens(toks),
            cost(&d["cost"], cur, per),
        ]);
    }
    columns(&rows)
}

/// `rapp tokens pick`: among online devices with terminals and no 危险 load, the subscription whose tightest window
/// has the most left; a tie goes to the device with more headroom. Subscriptions without quota data take no part.
/// `{device, name, provider, left_pct, resets_at, reason}`.
pub fn pick_of(tokens: &Value, loads: &Value, now: i64) -> Option<Value> {
    let load_of = |id: &str| loads["devices"].as_array().and_then(|a| a.iter().find(|d| d["id"] == id)).map(|d| d["load"].clone());
    let mut best: Option<(f64, u64, Value)> = None;
    for d in tokens["devices"].as_array().into_iter().flatten() {
        let Some(a) = d.get("ai_usage").filter(|a| a.is_object()) else { continue };
        let id = d["id"].as_str().unwrap_or("");
        let load = load_of(id).unwrap_or(Value::Null);
        // A device whose 系统资源 is off counts as not in danger, with terminals.
        if load.is_object() {
            let danger = load["warnings"].as_array().is_some_and(|w| w.iter().any(|w| w["level"] == "danger"));
            if danger || load["term"] == false {
                continue;
            }
        }
        let headroom = load["headroom"].as_u64().unwrap_or(50);
        for s in a["subscriptions"].as_array().into_iter().flatten() {
            let ws: Vec<&Value> = s["windows"].as_array().into_iter().flatten().collect();
            if ws.is_empty() {
                continue;
            }
            let tight = ws.iter().max_by(|x, y| {
                let ux = if x["recovered"] == true { 0.0 } else { num(&x["used_pct"]) };
                let uy = if y["recovered"] == true { 0.0 } else { num(&y["used_pct"]) };
                ux.total_cmp(&uy)
            })?;
            let used = if tight["recovered"] == true { 0.0 } else { num(&tight["used_pct"]) };
            let left = 100.0 - used;
            if best.as_ref().is_none_or(|(bl, bh, _)| left > *bl || (left == *bl && headroom > *bh)) {
                let reason = format!(
                    "{} 的 {} {}剩 {:.0}%{}",
                    plain(d["name"].as_str().unwrap_or("")),
                    plain(s["name"].as_str().unwrap_or("")),
                    kind_name(tight["kind"].as_str().unwrap_or("")),
                    left,
                    tight["resets_at"].as_i64().map(|r| format!("，{}", reset_in(Some(r), now))).unwrap_or_default()
                );
                let v = json!({"device": id, "name": d["name"], "provider": s["provider"], "left_pct": left.round(), "resets_at": tight["resets_at"], "reason": reason});
                best = Some((left, headroom, v));
            }
        }
    }
    best.map(|(_, _, v)| v)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let call = |v: Value| async move {
        match ipc::call(v, CALL).await {
            Ok(r) => r,
            Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
        }
    };
    let fail_of = |r: &Value, who: &str| -> ! {
        let e = r["error"].as_str().unwrap_or("");
        let line = match e {
            "component_off" => format!("{who} 未开启 AI 用量"),
            "unknown cmd" | "old version" | "unknown op" => format!("{who} 的版本太旧，不支持"),
            "offline" => format!("{who} 不在线"),
            "unknown name" => "没有这样的设备".into(),
            "not supported" | "not trusted" => format!("{who} 不让这台看它的任务（要先用钥匙登录过）"),
            "no data" => format!("{who} 还在统计，稍后再试"),
            e => format!("没有成功：{}", plain(e)),
        };
        let code = match e {
            "offline" | "unknown name" => "offline",
            "unknown cmd" | "old version" | "unknown op" => "unsupported",
            _ => "failed",
        };
        out.fail(code, &line, None)
    };
    match what {
        What::Show { devices, refresh } => {
            let mut c = json!({"cmd":"tokens_all","refresh":refresh});
            if !devices.is_empty() {
                c["devices"] = json!(devices);
            }
            let r = call(c).await;
            if r["ok"] != true {
                fail_of(&r, "本机");
            }
            if r["devices"].as_array().is_none_or(Vec::is_empty) {
                out.fail("no_device", "没有这样的设备", None);
            }
            out.ok(json!({"devices": r["devices"]}), show(&r, now()).trim_end());
        }
        What::Tasks { device, days } => {
            let since = now() - days as i64 * 86400;
            let mut c = json!({"cmd":"ai_usage_tasks","since":since});
            if let Some(d) = &device {
                c["device"] = json!(d);
            }
            let r = call(c).await;
            if r["ok"] != true {
                fail_of(&r, device.as_deref().unwrap_or("本机"));
            }
            // The currency comes with the snapshot.
            let snap = call(json!({"cmd":"tokens_all","devices":[device.clone().unwrap_or_else(|| r["device"].as_str().unwrap_or("").to_string())]})).await;
            let a = snap["devices"].as_array().and_then(|a| a.first()).map(|d| d["ai_usage"].clone()).unwrap_or_default();
            let (cur, per) = (a["currency"].as_str().unwrap_or("USD").to_string(), a["per_usd"].as_f64().unwrap_or(1.0));
            out.ok(json!({"tasks": r["tasks"]}), tasks_table(&r, &cur, per).trim_end());
        }
        What::Daily { device, days } => {
            let mut c = json!({"cmd":"ai_usage_daily","days":days});
            if let Some(d) = &device {
                c["device"] = json!(d);
            }
            let r = call(c).await;
            if r["ok"] != true {
                fail_of(&r, device.as_deref().unwrap_or("本机"));
            }
            out.ok(json!({"days": r["days"], "currency": r["currency"]}), daily_table(&r).trim_end());
        }
        What::Budget { maze } => {
            let r = call(json!({"cmd":"ai_usage_budget"})).await;
            if r["ok"] != true {
                fail_of(&r, "本机");
            }
            let j = json!({"week": r["week"], "daily": r["daily"], "share": r["share"], "maze": r["maze"], "window": r["window"]});
            out.ok(j, &budget_line(&r, maze));
        }
        What::Pick => {
            let (t, l) = (call(json!({"cmd":"tokens_all"})).await, call(json!({"cmd":"load_all"})).await);
            if t["ok"] != true {
                fail_of(&t, "本机");
            }
            match pick_of(&t, &l, now()) {
                Some(p) => out.ok(p.clone(), &format!("{}（{}）：{}", plain(p["name"].as_str().unwrap_or("")), plain(p["provider"].as_str().unwrap_or("")), plain(p["reason"].as_str().unwrap_or("")))),
                None => out.fail("no_device", "没有合适的订阅：都快用完了，或者还没有额度数据", None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands() {
        assert_eq!(p(""), Ok((What::Show { devices: vec![], refresh: false }, false)));
        assert_eq!(p("mini gpu --refresh --json"), Ok((What::Show { devices: vec!["mini".into(), "gpu".into()], refresh: true }, true)));
        assert_eq!(p("tasks"), Ok((What::Tasks { device: None, days: 1 }, false)));
        assert_eq!(p("tasks mini --week"), Ok((What::Tasks { device: Some("mini".into()), days: 7 }, false)));
        assert_eq!(p("tasks --days 3"), Ok((What::Tasks { device: None, days: 3 }, false)));
        assert_eq!(p("daily mini --days 60 --json"), Ok((What::Daily { device: Some("mini".into()), days: 60 }, true)));
        assert_eq!(p("pick --json"), Ok((What::Pick, true)));
        assert_eq!(p("pick mini"), Err("多写了：mini".into()));
        assert_eq!(p("daily --today"), Err("不认识的选项：--today".into()));
        assert_eq!(p("tasks --days x"), Err("--days 后面要写天数".into()));
        assert_eq!(p("tasks a b"), Err("多写了：b".into()));
    }

    #[test]
    fn budget_parses() {
        let p = |s: &str| parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(p("budget"), Ok((What::Budget { maze: false }, false)));
        assert_eq!(p("budget --maze"), Ok((What::Budget { maze: true }, false)));
        assert_eq!(p("budget --maze --json"), Ok((What::Budget { maze: true }, true)));
        assert_eq!(p("budget x"), Err("多写了：x".into()));
        assert_eq!(p("daily --maze"), Err("不认识的选项：--maze".into()));
    }

    #[test]
    fn budget_line_reads_like_the_spec() {
        let r = json!({"daily": 24_800_000, "share": 30, "maze": 7_440_000});
        assert_eq!(budget_line(&r, true), "今晚迷宫额度约 7.4M token（上周日均 24.8M × 30%）");
        assert_eq!(budget_line(&r, false), "日预算约 24.8M token（上周 7 天日均）");
        let off = json!({"daily": 24_800_000, "share": 0, "maze": 0});
        assert_eq!(budget_line(&off, true), "额度是「关」，不进迷宫");
    }

    #[test]
    fn costs_read_like_the_gui() {
        assert_eq!(cost(&json!({"equiv": 41.3}), "USD", 1.0), "≈$41.3");
        assert_eq!(cost(&json!({"real": 12.0}), "USD", 1.0), "$12.0");
        assert_eq!(cost(&json!({"real": 12.0, "equiv": 41.3}), "USD", 1.0), "实付 $12.0 · 折算 ≈$41.3");
        assert_eq!(cost(&json!({"equiv": 10.0}), "CNY", 7.1), "≈¥71.0");
        assert_eq!(cost(&json!({"real": 10.0}), "JPY", 150.0), "约¥1500");
        assert_eq!(cost(&json!({}), "USD", 1.0), "—");
        assert_eq!(tokens(5_100_000.0), "5.1M");
    }

    fn snap(name: &str, id: &str, acct: &str, used: f64, read: i64) -> Value {
        json!({"id": id, "name": name, "ai_usage": {"currency":"USD","per_usd":1.0,
            "today":{"tasks":7,"busy_min":372,"work_min":690,"tokens":{"input":1_000_000,"cache_write":100_000,"output":4_000_000,"cache_read":9},"cost":{"equiv":41.3}},
            "subscriptions":[{"provider":"claude","name":"Claude Code","plan":"claude-max-20x","account":acct,"quota_link":true,"read_at":read,
                "windows":[{"kind":"5h","used_pct":used,"resets_at":read + 8040,"read_at":read,"level":"warn"}]}]}})
    }

    #[test]
    fn one_account_on_two_devices_is_told_once_from_the_newest() {
        let r = json!({"devices":[snap("mac", "1", "acc", 80.0, 1000), snap("omarchy", "2", "acc", 96.0, 2000), {"id":"3","name":"gpu","error":"component_off"}]});
        let text = show(&r, 2000);
        assert!(text.contains("mac  今天 7 个任务 · 忙碌 6.2h · 工时 11.5h · token 5.1M · ≈$41.3"), "{text}");
        assert!(text.contains("gpu  未开启 AI 用量"), "{text}");
        assert_eq!(text.matches("Claude Code · Max 20x").count(), 1, "{text}");
        assert!(text.contains("用了 96% · 2h14m 后恢复 ！（mac、omarchy 共用）"), "{text}");
    }

    #[test]
    fn pick_takes_the_most_left() {
        let mut a = snap("mac", "1", "a", 90.0, 1000);
        let b = snap("omarchy", "2", "b", 30.0, 1000);
        a["ai_usage"]["subscriptions"][0]["windows"][0]["level"] = json!("danger");
        let loads = json!({"devices":[{"id":"1","load":{"headroom":90,"term":true}},{"id":"2","load":{"headroom":40,"term":true}}]});
        let p = pick_of(&json!({"devices":[a.clone(), b.clone()]}), &loads, 1000).unwrap();
        assert_eq!((&p["device"], &p["left_pct"]), (&json!("2"), &json!(70.0)), "{p}");
        // In danger on its load: passed over.
        let loads = json!({"devices":[{"id":"2","load":{"headroom":40,"term":true,"warnings":[{"level":"danger"}]}}]});
        let p = pick_of(&json!({"devices":[a.clone(), b]}), &loads, 1000).unwrap();
        assert_eq!(p["device"], "1");
        assert!(pick_of(&json!({"devices":[]}), &loads, 1000).is_none());
    }
}
