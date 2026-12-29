//! `rapp diag …` (resource-diag spec 2026-12-13 §10): find out why a Mac is busy or full with the user's own AI tool, see
//! its plans, carry one out, and see what was carried out; through the local service's IPC (`diag`, with `device` for
//! another device). Everything another device sent goes through `plain`.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::plain;
use serde_json::{json, Value};
use std::io::{BufRead, IsTerminal, Write};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service gives another device to open the terminal (110 s).
const START_CALL: Duration = Duration::from_secs(130);
/// Longer than the service gives another device for the rest (30 s).
const CALL: Duration = Duration::from_secs(40);
/// `apply` in a terminal of rApp's: the AI tool of the analysis runs in one.
pub const IN_TERM: &str = "要你自己确认，不能在 rApp 的终端里执行方案";
pub const NEEDS_CONFIRM: &str = "要你自己确认：在终端里运行它回答 y，或者加 --yes";

#[derive(Debug, PartialEq)]
pub enum What {
    Start { tool: Option<String> },
    Show { run: Option<String> },
    Apply { plan: u64, run: Option<String>, yes: bool },
    Log,
    Prompt { reset: bool },
}

/// `rest` after `rapp diag`: what, the device, `--json`.
pub fn parse(rest: &[String]) -> Result<(What, Option<String>, bool), String> {
    let (sub, rest) = match rest.split_first() {
        Some((s, r)) if matches!(s.as_str(), "show" | "apply" | "log" | "prompt") => (s.as_str(), r),
        _ => ("", rest),
    };
    let (mut json, mut tool, mut run, mut yes, mut reset, mut words) = (false, None, None, false, false, Vec::new());
    let mut it = rest.iter();
    let val = |it: &mut std::slice::Iter<String>, f: &str| it.next().cloned().ok_or(format!("{f} 后面要写值"));
    while let Some(f) = it.next() {
        match f.as_str() {
            "--json" => json = true,
            "--tool" if sub.is_empty() => tool = Some(val(&mut it, f)?),
            "--run" if matches!(sub, "show" | "apply") => run = Some(val(&mut it, f)?),
            "--yes" if sub == "apply" => yes = true,
            "--reset" if sub == "prompt" => reset = true,
            x if x.starts_with("--") => return Err(format!("不认识的选项：{x}")),
            w => words.push(w.to_string()),
        }
    }
    let device = |words: &[String]| -> Result<Option<String>, String> {
        match words {
            [] => Ok(None),
            [d] => Ok(Some(d.clone())),
            [_, x, ..] => Err(format!("多写了：{x}")),
        }
    };
    Ok(match sub {
        "" => (What::Start { tool }, device(&words)?, json),
        "show" => (What::Show { run }, device(&words)?, json),
        "log" => (What::Log, device(&words)?, json),
        "prompt" => match words.first() {
            Some(x) => return Err(format!("多写了：{x}（提示词只看本机的）")),
            None => (What::Prompt { reset }, None, json),
        },
        _ => {
            let (n, rest) = words.split_first().ok_or("要写方案号，比如 rapp diag apply 1")?;
            let plan = n.parse::<u64>().ok().filter(|n| *n > 0).ok_or_else(|| format!("方案号要写一个数，从 1 起：{n}"))?;
            (What::Apply { plan, run, yes }, device(rest)?, json)
        }
    })
}

/// Whether it runs in one of rApp's terminals (`RAPP_TERM`).
pub fn in_term(rapp_term: Option<&str>) -> bool {
    rapp_term.is_some_and(|t| !t.is_empty())
}

/// A refusal as `(code, line)`; `who` is the device, as typed, or 本机.
pub fn failure(error: &str, who: &str) -> (&'static str, String) {
    match error {
        "old version" | "unknown op" | "unknown cmd" => ("unsupported", format!("{who}的 rApp 版本太旧，升级后才能用资源诊断")),
        "not_supported" => ("unsupported", "资源诊断现在只支持 macOS 和 Linux".into()),
        "no_tool" => ("failed", format!("{who}上没找到 AI 工具（Claude Code、Codex、OpenCode、Antigravity）")),
        "offline" => ("offline", format!("{who}不在线")),
        "unknown name" => ("no_device", "没有这样的设备".into()),
        "not supported" | "not trusted" => ("refused", format!("{who}不让这台用资源诊断（要先用钥匙登录过）")),
        "name taken" => ("failed", format!("{who}上已经有一个同名的终端，过一会儿再试")),
        e => ("failed", plain(e)),
    }
}

/// When, from milliseconds.
fn at(ms: &Value) -> String {
    match ms.as_i64() {
        Some(t) => rapp_patrol::cron::sched::Zone::Local.wall(t).format("%m-%d %H:%M").to_string(),
        None => "?".into(),
    }
}

/// The terminal of a run, as the service named it (`资源诊断 <run>`).
fn term_name(v: &Value) -> String {
    match v["name"].as_str().map(plain).filter(|n| !n.is_empty()) {
        Some(n) => n,
        None => "资源诊断".into(),
    }
}

/// `show` for people: why, then each plan.
pub fn show_text(v: &Value) -> String {
    let s = |x: &Value| plain(x.as_str().unwrap_or(""));
    match v["state"].as_str() {
        Some("none") => return "还没诊断过；运行 rapp diag 开始".into(),
        Some("waiting") => {
            let tool = v["tool"].as_str().map(plain).unwrap_or_else(|| "AI 工具".into());
            return format!("{tool} 还在终端「{}」里分析，方案还没写好（诊断 {}）", term_name(v), s(&v["run"]));
        }
        Some("bad") => return format!("AI 写的方案 rApp 读不懂：{}", s(&v["why"])),
        _ => {}
    }
    let mut out = Vec::new();
    if !s(&v["summary"]).is_empty() {
        out.push(s(&v["summary"]));
    }
    let plans = v["plans"].as_array().cloned().unwrap_or_default();
    if plans.is_empty() {
        out.push("AI 没有写出方案".into());
    }
    for p in &plans {
        out.push(String::new());
        out.push(format!("{}. {}", p["n"], s(&p["title"])));
        for (k, word) in [("why", "原因"), ("effect", "会怎样")] {
            if !s(&p[k]).is_empty() {
                out.push(format!("   {word}：{}", s(&p[k])));
            }
        }
        let note = s(&p["note"]);
        if p["kind"] != "pause_host_cron" {
            out.push("   建议 · rApp 不会替你做".into());
            if !s(&p["steps"]).is_empty() {
                out.push(format!("   怎么做：{}", s(&p["steps"])));
            }
        } else if !p["done"].is_null() {
            out.push(format!("   已执行 · {}", at(&p["done"])));
        } else if p["runnable"] == true {
            out.push(format!("   能执行：rapp diag apply {}", p["n"]));
            if !note.is_empty() {
                out.push(format!("   {note}"));
            }
        } else {
            out.push(format!("   不能执行：{note}"));
        }
    }
    out.push(String::new());
    out.push(format!("诊断 {}", s(&v["run"])));
    out.join("\n")
}

/// What `apply` will do, said before it is asked.
pub fn confirm_text(plan: &Value) -> String {
    let detail = plan["detail"].as_array().cloned().unwrap_or_default();
    let name = |j: &Value| {
        let (id, n) = (plain(j["id"].as_str().unwrap_or("")), plain(j["name"].as_str().unwrap_or("")));
        if n.is_empty() { id } else { format!("{n}（{id}）") }
    };
    let on: Vec<String> = detail.iter().filter(|j| j["on"] == true).map(name).collect();
    let off: Vec<String> = detail.iter().filter(|j| j["on"] != true).map(name).collect();
    let mut t = format!("会暂停 Host 的定时任务：{}。", on.join("、"));
    if !off.is_empty() {
        t += &format!("\n已经停着的不动：{}。", off.join("、"));
    }
    t + "\n以后要恢复，到 Host 设置里打开。"
}

/// A record for people.
pub fn record_text(r: &Value) -> String {
    let s = |x: &Value| plain(x.as_str().unwrap_or(""));
    let ids = |x: &Value| x.as_array().into_iter().flatten().filter_map(Value::as_str).map(plain).collect::<Vec<_>>().join("、");
    let by = match r["by"]["via"].as_str() {
        Some("app") => "app".to_string(),
        Some("remote") => format!("别的设备（{}）", s(&r["by"]["name"])),
        _ => "命令行".into(),
    };
    let what = if r["ok"] == true {
        let mut w = format!("已执行：{}（暂停 {}", s(&r["title"]), ids(&r["paused"]));
        if !ids(&r["skipped"]).is_empty() {
            w += &format!("；本来就停着 {}", ids(&r["skipped"]));
        }
        w + "）"
    } else {
        format!("没执行：{}（{}）", s(&r["title"]), s(&r["error"]))
    };
    format!("{}  {what}  诊断 {} 方案 {}  {by}", at(&r["ts"]), s(&r["run"]), r["plan"])
}

pub async fn run(what: What, device: Option<String>, json: bool) {
    let out = Out { json };
    let who = device.clone().unwrap_or_else(|| "本机".into());
    let call = |mut v: Value, wait: Duration| {
        if let Some(d) = &device {
            v["device"] = json!(d);
        }
        v["cmd"] = json!("diag");
        v["via"] = json!("cli");
        async move {
            match ipc::call(v, wait).await {
                Ok(r) => r,
                Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
            }
        }
    };
    let check = |r: &Value| {
        if r["ok"] != true {
            let (code, line) = failure(r["error"].as_str().unwrap_or(""), &who);
            out.fail(code, &line, None);
        }
    };
    match what {
        What::Start { tool } => {
            let mut c = json!({"act": "start"});
            if let Some(t) = tool {
                c["tool"] = json!(t);
            }
            let r = call(c, START_CALL).await;
            check(&r);
            let at = device.as_deref().map(|d| format!(" {d}")).unwrap_or_default();
            let line = format!(
                "已在{who}上开了终端「{}」，{} 正在分析。\n方案写好后运行 rapp diag show{at} 看。",
                term_name(&r),
                plain(r["tool"].as_str().unwrap_or("AI 工具"))
            );
            out.ok(r, &line)
        }
        What::Show { run } => {
            let r = call(json!({"act": "show", "run": run}), CALL).await;
            check(&r);
            let text = show_text(&r);
            out.ok(r, &text)
        }
        What::Log => {
            let r = call(json!({"act": "log"}), CALL).await;
            check(&r);
            let recs = r["records"].as_array().cloned().unwrap_or_default();
            let text = if recs.is_empty() { "还没有执行记录".to_string() } else { recs.iter().map(record_text).collect::<Vec<_>>().join("\n") };
            out.ok(r, &text)
        }
        What::Prompt { reset } => {
            let r = match reset {
                true => call(json!({"act": "prompt_set", "text": ""}), CALL).await,
                false => call(json!({"act": "prompt_get"}), CALL).await,
            };
            check(&r);
            let path = plain(r["path"].as_str().unwrap_or(""));
            let line = match (reset, r["default"] == true) {
                (true, _) => format!("已换回默认的提示词：{path}"),
                (false, true) => format!("提示词在 {path}（默认的那份；改这个文件就行，改成空的就是换回默认）\n\n{}", r["text"].as_str().unwrap_or("")),
                (false, false) => format!("提示词在 {path}（你改过的）\n\n{}", r["text"].as_str().unwrap_or("")),
            };
            out.ok(r, &line)
        }
        What::Apply { plan, run, yes } => {
            if in_term(std::env::var("RAPP_TERM").ok().as_deref()) {
                out.fail("in_term", IN_TERM, None);
            }
            let shown = call(json!({"act": "show", "run": run}), CALL).await;
            check(&shown);
            if shown["state"] != "ready" {
                out.fail("failed", &show_text(&shown), None);
            }
            let Some(p) = shown["plans"].as_array().into_iter().flatten().find(|p| p["n"] == plan).cloned() else {
                out.fail("usage", &format!("没有第 {plan} 个方案"), None)
            };
            if p["kind"] != "pause_host_cron" {
                out.fail("failed", "这是建议，rApp 不会替你做", None);
            }
            if !p["done"].is_null() {
                out.fail("failed", "这个方案已经执行过", None);
            }
            if p["runnable"] != true {
                out.fail("failed", &format!("这个方案不能执行：{}", plain(p["note"].as_str().unwrap_or(""))), None);
            }
            if !yes {
                if !std::io::stdin().is_terminal() {
                    out.fail("needs_confirm", NEEDS_CONFIRM, None);
                }
                eprintln!("{}. {}\n{}", plan, plain(p["title"].as_str().unwrap_or("")), confirm_text(&p));
                eprint!("执行吗？[y/N] ");
                let _ = std::io::stderr().flush();
                let mut answer = String::new();
                let _ = std::io::stdin().lock().read_line(&mut answer);
                if !matches!(answer.trim(), "y" | "Y" | "yes") {
                    out.fail("cancelled", "没有执行", None);
                }
            }
            let r = call(json!({"act": "apply", "run": shown["run"], "plan": plan, "sig": p["sig"]}), CALL).await;
            check(&r);
            let text = record_text(&r["record"]);
            out.ok(r, &text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, Option<String>, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn commands_parse() {
        assert_eq!(p(""), Ok((What::Start { tool: None }, None, false)));
        assert_eq!(p("mini --tool codex --json"), Ok((What::Start { tool: Some("codex".into()) }, Some("mini".into()), true)));
        assert_eq!(p("show"), Ok((What::Show { run: None }, None, false)));
        assert_eq!(p("show mini --run 20261213-101500"), Ok((What::Show { run: Some("20261213-101500".into()) }, Some("mini".into()), false)));
        assert_eq!(p("apply 2 mini --yes --json"), Ok((What::Apply { plan: 2, run: None, yes: true }, Some("mini".into()), true)));
        assert_eq!(p("apply 1 --run 20261213-101500"), Ok((What::Apply { plan: 1, run: Some("20261213-101500".into()), yes: false }, None, false)));
        assert_eq!(p("log mini"), Ok((What::Log, Some("mini".into()), false)));
        assert_eq!(p("prompt"), Ok((What::Prompt { reset: false }, None, false)));
        assert_eq!(p("prompt --reset --json"), Ok((What::Prompt { reset: true }, None, true)));
        assert!(p("apply").unwrap_err().contains("方案号"));
        assert!(p("apply 0").unwrap_err().contains("从 1 起"));
        assert!(p("apply x").unwrap_err().contains("从 1 起"));
        assert_eq!(p("apply 1 a b"), Err("多写了：b".into()));
        assert_eq!(p("show --tool codex"), Err("不认识的选项：--tool".into()));
        assert_eq!(p("--yes"), Err("不认识的选项：--yes".into()));
        assert_eq!(p("log --run x"), Err("不认识的选项：--run".into()));
        assert!(p("prompt mini").is_err());
        assert_eq!(p("--tool"), Err("--tool 后面要写值".into()));
    }

    #[test]
    fn apply_is_refused_in_raps_terminals() {
        assert!(in_term(Some("term:pty:00000000000000aa")));
        assert!(!in_term(Some("")));
        assert!(!in_term(None));
        assert_eq!(crate::out::exit_code("in_term"), 5);
        assert_eq!(crate::out::exit_code("needs_confirm"), 6);
    }

    #[test]
    fn refusals_in_plain_words() {
        assert_eq!(failure("unknown op", "mini"), ("unsupported", "mini的 rApp 版本太旧，升级后才能用资源诊断".into()));
        assert_eq!(failure("not_supported", "mini").0, "unsupported");
        assert!(failure("no_tool", "本机").1.contains("Claude Code、Codex、OpenCode、Antigravity"));
        assert_eq!(failure("offline", "mini").0, "offline");
        assert_eq!(failure("name taken", "mini"), ("failed", "mini上已经有一个同名的终端，过一会儿再试".into()));
        assert_eq!(failure("not supported", "mini").0, "refused");
        assert_eq!(failure("方案刚改过，再看一眼", "mini"), ("failed", "方案刚改过，再看一眼".into()));
    }

    #[test]
    fn show_reads_as_a_list_of_plans() {
        let v = json!({"ok": true, "run": "20261213-101500", "state": "ready", "summary": "备份太勤", "plans": [
            {"n": 1, "title": "停备份", "why": "每小时压缩", "effect": "备份停掉", "kind": "pause_host_cron", "runnable": true, "sig": "s", "jobs": ["backup"], "detail": []},
            {"n": 2, "title": "清缓存", "why": "80 GB", "effect": "慢一些", "kind": "advice", "runnable": false, "steps": "rm -rf x"},
            {"n": 3, "title": "停日报", "kind": "pause_host_cron", "runnable": false, "note": "Host 没有这条定时任务：r", "jobs": ["r"], "detail": []},
        ]});
        let t = show_text(&v);
        let lines: Vec<&str> = t.lines().collect();
        assert_eq!(lines[0], "备份太勤");
        assert_eq!(&lines[2..6], ["1. 停备份", "   原因：每小时压缩", "   会怎样：备份停掉", "   能执行：rapp diag apply 1"]);
        assert!(t.contains("2. 清缓存\n   原因：80 GB\n   会怎样：慢一些\n   建议 · rApp 不会替你做\n   怎么做：rm -rf x"), "{t}");
        assert!(t.contains("   不能执行：Host 没有这条定时任务：r"));
        assert!(t.ends_with("诊断 20261213-101500"));
        assert_eq!(show_text(&json!({"state": "none"})), "还没诊断过；运行 rapp diag 开始");
        assert!(show_text(&json!({"state": "waiting", "tool": "claude", "run": "r"})).starts_with("claude 还在终端「资源诊断」里分析"));
        let named = json!({"state": "waiting", "tool": "claude", "run": "20261213-101500", "name": "资源诊断 20261213-101500"});
        assert!(show_text(&named).starts_with("claude 还在终端「资源诊断 20261213-101500」里分析"));
        assert_eq!(show_text(&json!({"state": "bad", "why": "坏了"})), "AI 写的方案 rApp 读不懂：坏了");
    }

    #[test]
    fn the_question_says_what_will_be_paused() {
        let p = json!({"detail": [{"id": "backup", "name": "每小时备份", "on": true}, {"id": "r", "name": "", "on": false}]});
        assert_eq!(confirm_text(&p), "会暂停 Host 的定时任务：每小时备份（backup）。\n已经停着的不动：r。\n以后要恢复，到 Host 设置里打开。");
    }

    #[test]
    fn records_read_as_one_line_each() {
        let ok = json!({"ts": 0, "run": "R", "plan": 1, "title": "停备份", "paused": ["backup"], "skipped": ["r"], "ok": true, "by": {"via": "app"}});
        let t = record_text(&ok);
        assert!(t.ends_with("已执行：停备份（暂停 backup；本来就停着 r）  诊断 R 方案 1  app"), "{t}");
        let no = json!({"ts": 0, "run": "R", "plan": 2, "title": "", "ok": false, "error": "方案刚改过，再看一眼", "by": {"via": "remote", "name": "iPad"}});
        assert!(record_text(&no).ends_with("没执行：（方案刚改过，再看一眼）  诊断 R 方案 2  别的设备（iPad）"));
    }
}
