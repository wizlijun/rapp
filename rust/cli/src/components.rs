//! `rapp components` (components spec §8.4): a device's components, switched on or off or set up, through the local
//! service's IPC (`components` / `set_component`, with `device` for another device). Everything another device
//! sent goes through `plain`.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::{columns, plain};
use serde_json::{json, Value};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
/// Longer than the service's own wait for the other device.
const CALL: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq)]
pub enum What {
    List,
    Switch { component: String, on: bool },
    Set { component: String, config: Value },
}

/// `rapp components [设备]`, `rapp components on|off <组件> [设备]`, `rapp components set <组件> <json> [设备]`.
pub fn parse(args: &[String]) -> Result<(What, Option<String>, bool), String> {
    let json = args.iter().any(|a| a == "--json");
    let words: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    if let Some(flag) = words.iter().find(|a| a.starts_with("--")) {
        return Err(format!("不认识的选项：{flag}"));
    }
    let (what, rest) = match words.as_slice() {
        [w, rest @ ..] if *w == "on" || *w == "off" => {
            let (c, rest) = rest.split_first().ok_or("要写组件")?;
            (What::Switch { component: c.to_string(), on: *w == "on" }, rest)
        }
        [w, rest @ ..] if *w == "set" => {
            let (c, rest) = rest.split_first().ok_or("要写组件和配置")?;
            let (cfg, rest) = rest.split_first().ok_or("要写配置（JSON）")?;
            let config: Value = serde_json::from_str(cfg).map_err(|_| "配置要是 JSON".to_string())?;
            if !config.is_object() {
                return Err("配置要是一个 JSON 对象".into());
            }
            (What::Set { component: c.to_string(), config }, rest)
        }
        rest => (What::List, rest),
    };
    match rest {
        [] => Ok((what, None, json)),
        [d] => Ok((what, Some(d.to_string()), json)),
        [_, extra, ..] => Err(format!("多写了：{extra}")),
    }
}

/// The status as the GUI words it (§5).
pub fn status_word(s: &str) -> &'static str {
    match s {
        "off" => "关",
        "starting" => "正在开启…",
        "running" => "运行中",
        "degraded" => "部分可用",
        "error" => "出错",
        "unsupported" => "这台设备不支持",
        _ => "—",
    }
}

/// The table: one row per component.
pub fn table(reply: &Value) -> String {
    let mut rows = vec![["组件", "开关", "状态", "说明"].map(String::from).to_vec()];
    for c in reply["components"].as_array().into_iter().flatten() {
        let mut status = status_word(c["status"].as_str().unwrap_or("")).to_string();
        if let Some(r) = c["reason"].as_str() {
            status = format!("{status}（{}）", plain(r));
        }
        rows.push(vec![
            format!("{}（{}）", plain(c["name"].as_str().unwrap_or("")), plain(c["id"].as_str().unwrap_or(""))),
            (if c["on"] == true { "开" } else { "关" }).to_string(),
            status,
            plain(c["desc"].as_str().unwrap_or("")),
        ]);
    }
    columns(&rows)
}

/// A refusal as `(code, line)`.
pub fn failure(error: &str, device: &str) -> (&'static str, String) {
    match error {
        "old version" | "unknown op" => ("unsupported", format!("{device} 的版本太旧，不支持组件")),
        "unknown component" => ("unsupported", "没有这个组件".into()),
        "unsupported" => ("unsupported", format!("{device} 不支持这个组件")),
        "offline" => ("offline", format!("{device} 不在线")),
        "unknown name" => ("no_device", "没有这样的设备".into()),
        "not supported" | "not trusted" => ("refused", format!("{device} 不让这台改它的组件（要先用钥匙登录过）")),
        "stale" => ("stale", "别的设备刚改过这个组件，再试一次".into()),
        e if e.starts_with("bad config") => ("bad_config", format!("配置不对：{}", plain(e.trim_start_matches("bad config: ")))),
        e => ("failed", format!("没有成功：{}", plain(e))),
    }
}

pub async fn run(what: What, device: Option<String>, json: bool) {
    let out = Out { json };
    let at = |mut v: Value| {
        if let Some(d) = &device {
            v["device"] = json!(d);
        }
        v
    };
    let call = |v: Value| async move {
        match ipc::call(v, CALL).await {
            Ok(r) => r,
            Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
        }
    };
    let who = device.clone().unwrap_or_else(|| "本机".into());
    let check = |r: &Value| {
        if r["ok"] != true {
            let e = r["error"].as_str().unwrap_or("");
            // A service from before components does not know the command.
            let e = if e == "unknown cmd" { "old version" } else { e };
            let (code, line) = failure(e, &who);
            out.fail(code, &line, None);
        }
    };
    match what {
        What::List => {
            let r = call(at(json!({"cmd":"components"}))).await;
            check(&r);
            out.ok(json!({"device": r["device"], "name": r["name"], "components": r["components"]}), table(&r).trim_end());
        }
        What::Switch { component, on } => {
            let r = call(at(json!({"cmd":"set_component","id":component,"on":on}))).await;
            check(&r);
            let c = &r["component"];
            let line = format!("{}：{}", plain(c["name"].as_str().unwrap_or(&component)), if on { "已打开" } else { "已关掉" });
            out.ok(json!({"component": c}), &line);
        }
        What::Set { component, config } => {
            // The settings replace the old ones whole, at the rev they were read at.
            let list = call(at(json!({"cmd":"components"}))).await;
            check(&list);
            let Some(cur) = list["components"].as_array().into_iter().flatten().find(|c| c["id"] == component.as_str()) else {
                out.fail("unsupported", "没有这个组件", None)
            };
            let r = call(at(json!({"cmd":"set_component","id":component,"config":config,"rev":cur["rev"]}))).await;
            check(&r);
            let c = &r["component"];
            out.ok(json!({"component": c}), &format!("{}：已保存设置", plain(c["name"].as_str().unwrap_or(&component))));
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
    fn commands() {
        assert_eq!(p(""), Ok((What::List, None, false)));
        assert_eq!(p("mini --json"), Ok((What::List, Some("mini".into()), true)));
        assert_eq!(p("off load"), Ok((What::Switch { component: "load".into(), on: false }, None, false)));
        assert_eq!(p("on ai_usage mini"), Ok((What::Switch { component: "ai_usage".into(), on: true }, Some("mini".into()), false)));
        assert_eq!(
            p(r#"set ai_usage {"version":1} mini"#),
            Ok((What::Set { component: "ai_usage".into(), config: json!({"version":1}) }, Some("mini".into()), false))
        );
        assert_eq!(p("on"), Err("要写组件".into()));
        assert_eq!(p("set ai_usage nope"), Err("配置要是 JSON".into()));
        assert_eq!(p("set ai_usage [1]"), Err("配置要是一个 JSON 对象".into()));
        assert_eq!(p("a b"), Err("多写了：b".into()));
        assert_eq!(p("--bad"), Err("不认识的选项：--bad".into()));
    }

    #[test]
    fn the_table_words_the_status() {
        let r = json!({"components":[
            {"id":"load","name":"系统资源","desc":"CPU、内存","on":true,"status":"running"},
            {"id":"ai_usage","name":"AI 用量","desc":"余量","on":true,"status":"degraded","reason":"Claude 未接入额度"},
        ]});
        let t = table(&r);
        let rows: Vec<Vec<&str>> = t.lines().map(|l| l.split_whitespace().collect()).collect();
        assert_eq!(rows[1], ["系统资源（load）", "开", "运行中", "CPU、内存"]);
        assert!(t.lines().nth(2).unwrap().contains("部分可用（Claude 未接入额度）"), "{t}");
    }

    #[test]
    fn refusals_have_their_exit_codes() {
        assert_eq!(failure("old version", "mini").0, "unsupported");
        assert_eq!(failure("unknown component", "mini").0, "unsupported");
        assert_eq!(failure("offline", "mini").0, "offline");
        assert_eq!(crate::out::exit_code("unsupported"), 5);
        assert_eq!(crate::out::exit_code("not_running"), 3);
    }
}
