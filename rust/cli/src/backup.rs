//! `rapp center backup …` and `rapp center restore` (reliability step 1 spec §9.4, §9.5, §9.8): what this
//! device keeps of the center service's data, its two switches, a copy now, and putting a copy back.

use crate::ipc;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Show,
    /// `on|off`: the light tier (and so any).
    Light(bool),
    /// `full on|off`.
    Full(bool),
    Now,
    Restore { dir: PathBuf, yes: bool },
}

/// After `rapp center backup`.
pub fn parse(rest: &[String]) -> Result<What, String> {
    let r: Vec<&str> = rest.iter().map(String::as_str).collect();
    match r.as_slice() {
        [] => Ok(What::Show),
        ["on"] => Ok(What::Light(true)),
        ["off"] => Ok(What::Light(false)),
        ["full", "on"] => Ok(What::Full(true)),
        ["full", "off"] => Ok(What::Full(false)),
        ["full"] | ["full", ..] => Err("要写 rapp center backup full on 或 full off".into()),
        ["now"] => Ok(What::Now),
        ["on" | "off" | "now", extra, ..] => Err(format!("多写了：{extra}")),
        [w, ..] => Err(format!("不认识的命令：center backup {w}")),
    }
}

/// After `rapp center restore`.
pub fn parse_restore(rest: &[String]) -> Result<What, String> {
    let (mut dir, mut yes) = (None, false);
    for a in rest {
        match a.as_str() {
            "--yes" => yes = true,
            s if s.starts_with("--") => return Err(format!("不认识的选项：{s}")),
            s if dir.is_none() => dir = Some(PathBuf::from(s)),
            s => return Err(format!("多写了：{s}")),
        }
    }
    let dir = dir.ok_or("要写快照的目录：rapp center restore <目录>")?;
    Ok(What::Restore { dir, yes })
}

/// A command only the owner may give, from somewhere else.
const OWNER_ONLY: &str = "这件事只能你自己在 rApp 里或自己的终端里做：它决定私人数据放在哪台，或者换掉整个中心服务，Host 和它开的程序不能碰";

fn fail(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(1)
}

async fn call(cmd: Value, wait: Duration) -> Value {
    let r = match ipc::call(cmd, wait).await {
        Ok(v) => v,
        Err(ipc::Gone) => fail(crate::NOT_RUNNING),
    };
    match r["error"].as_str() {
        Some("unknown cmd") => fail("先升级本机的 rApp 服务"),
        Some(e) if e == ipc::OWNER_REFUSED => fail(OWNER_ONLY),
        _ => r,
    }
}

async fn owner_call(cmd: Value, wait: Duration) -> Value {
    let cmd = ipc::with_owner(cmd).unwrap_or_else(|e| fail(if e == ipc::OWNER_ONLY_LINE { OWNER_ONLY } else { &e }));
    call(cmd, wait).await
}

pub async fn run(what: What) {
    let time = |secs: u64| crate::center::local_time(secs * 1000);
    match what {
        What::Show => {
            let r = call(json!({"cmd": "center_backup"}), Duration::from_secs(20)).await;
            print!("{}", show(&r, &time));
        }
        What::Now => {
            let r = call(json!({"cmd": "center_backup", "op": "now"}), Duration::from_secs(600)).await;
            let round = &r["round"];
            match (round["ok"].as_bool(), round.get("took")) {
                (Some(true), Some(t)) => println!("取了一份{}，{}", tier_word(t["tier"].as_str()), size(t["bytes"].as_u64().unwrap_or(0))),
                (Some(true), None) if round["off"] == true => fail("这台不留备份；要留，先运行 rapp center backup on"),
                _ => fail(&format!("没有取成：{}", why(round["error"].as_str().unwrap_or("")))),
            }
            print!("{}", show(&r, &time));
        }
        What::Light(on) | What::Full(on) => {
            let key = if matches!(what, What::Light(_)) { "light" } else { "full" };
            let r = owner_call(json!({"cmd": "center_backup_set", key: on}), Duration::from_secs(20)).await;
            if r["ok"] != true {
                fail(&format!("没有成功：{}", r["error"].as_str().unwrap_or("")));
            }
            println!(
                "{}",
                match (key, on) {
                    ("light", true) => "这台会留中心服务的备份",
                    ("light", false) => "这台不再留中心服务的备份（已经有的不删）",
                    (_, true) => "这台也会留输入历史、钉住的文字、项目数据、位置",
                    _ => "这台不再留输入历史这些（已经有的不删）",
                }
            );
            print!("{}", show(&r, &time));
        }
        What::Restore { dir, yes } => restore(&dir, yes, &time).await,
    }
}

async fn restore(dir: &Path, yes: bool, time: &dyn Fn(u64) -> String) {
    let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
    if !dir.is_dir() {
        fail(&format!("没有这个目录：{}", dir.display()));
    }
    let manifest: Option<Value> = std::fs::read(dir.join("backup.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    for l in confirm_lines(&dir, manifest.as_ref(), time) {
        eprintln!("{l}");
    }
    if !yes {
        eprint!("确认恢复？输入 yes：");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        let _ = std::io::stdin().lock().read_line(&mut line);
        if line.trim() != "yes" {
            fail("没有恢复");
        }
    }
    let r = owner_call(json!({"cmd": "center_restore", "from": dir.to_string_lossy()}), Duration::from_secs(300)).await;
    if r["ok"] != true {
        fail(r["error"].as_str().unwrap_or("没有恢复"));
    }
    let restored = &r["restored"];
    println!("已恢复，中心服务在这台上{}", if r["running"] == true { "开着" } else { "没有起来，运行 rapp center 看原因" });
    println!("新的 store：{}", restored["store"].as_str().unwrap_or("不明"));
    if let Some(p) = restored["replaced"].as_str() {
        println!("原来的数据改名留着：{p}");
    }
    if let Ok(url) = crate::center::url().await {
        if let Ok(h) = crate::center::get_path(&url, "/v1/health").await {
            for (k, v) in h["size"].as_object().into_iter().flatten() {
                println!("  {} {}", block_word(k), size(v.as_u64().unwrap_or(0)));
            }
        }
    }
}

/// The user's word for a block, by its name or its top-level path in a snapshot.
fn block_word(k: &str) -> &str {
    match k.trim_end_matches(".json") {
        "state" => "状态队列",
        "prefs" => "设置",
        "devices" => "设备名",
        "rules" => "状态规则",
        "who" => "能力目录",
        "inputs" => "输入历史",
        "pins" => "钉住的文字",
        "gather" => "项目数据",
        "pos" => "位置",
        _ => k,
    }
}

fn tier_word(t: Option<&str>) -> &'static str {
    match t {
        Some("full") => "（两档都有）",
        Some("light") => "（轻的那一档）",
        _ => "",
    }
}

fn size(n: u64) -> String {
    match n {
        n if n < 1024 => format!("{n} 字节"),
        n if n < 1024 * 1024 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{:.1} MB", n as f64 / 1024.0 / 1024.0),
    }
}

/// The service's code for why no copy was taken, in words.
fn why(code: &str) -> String {
    match code {
        "no_center" => "没有在用的中心服务".into(),
        "too_old" => "中心服务的版本太旧，不能备份；先升级开着中心服务的那台".into(),
        "no_store" => "中心服务没给出编号".into(),
        "center_in_memory" => "中心服务没有数据目录（数据只在内存里），没有东西可备份".into(),
        "unreachable" | "timeout" | "io" => "连不上中心服务".into(),
        "" => "不明".into(),
        other => other.into(),
    }
}

/// What `rapp center backup` prints from the IPC reply.
pub fn show(r: &Value, time: &dyn Fn(u64) -> String) -> String {
    let mut out = Vec::new();
    let keep = r["keep"].as_u64().unwrap_or(0);
    out.push(match (r["light"].as_bool(), r["tier"].as_str()) {
        (Some(false), _) => "这台不留中心服务的备份（rapp center backup on 打开）".to_string(),
        (_, Some("full")) if r["own"] == true => format!("这台开着中心服务：两档都留，留最近 {keep} 份"),
        (_, Some("full")) => format!("这台留两档：设置这些，加上输入历史、钉住的文字、项目数据、位置；留最近 {keep} 份"),
        (_, Some("light")) => format!("这台留轻的那一档（设置、设备名、状态规则、能力目录），留最近 {keep} 份；要连输入历史这些也留，运行 rapp center backup full on"),
        _ => "这台留中心服务的备份；现在连不上中心服务，不知道该取哪一档".to_string(),
    });
    if let Some(d) = r["dir"].as_str() {
        out.push(format!("放在 {d}"));
    }
    let snaps = r["snapshots"].as_array().cloned().unwrap_or_default();
    if snaps.is_empty() {
        out.push("这台上还没有备份".into());
    } else {
        out.push(format!("这台上有 {} 份：", snaps.len()));
        for s in &snaps {
            let at = s["at"].as_u64().map_or_else(|| "—".to_string(), time);
            out.push(format!("  {at}  {}  {}  {}", if s["tier"] == "full" { "两档" } else { "轻的" }, size(s["bytes"].as_u64().unwrap_or(0)), s["path"].as_str().unwrap_or("")));
        }
    }
    let last = &r["last"];
    if let Some(at) = last["at"].as_u64() {
        let what = if let Some(t) = last.get("took") {
            format!("取了一份，{}", size(t["bytes"].as_u64().unwrap_or(0)))
        } else if last["same"] == true {
            "和上一份比一点没变，没取".into()
        } else if last["waiting"] == true {
            "还没到时间".into()
        } else if last["off"] == true {
            "这台不留".into()
        } else {
            format!("没取成：{}", why(last["error"].as_str().unwrap_or("")))
        };
        out.push(format!("上次看：{}，{what}", time(at)));
    }
    match r["center"].get("held").and_then(Value::as_array) {
        Some(held) => {
            out.push("中心服务记着谁留了：".into());
            for tier in ["light", "full"] {
                let who: Vec<String> = held
                    .iter()
                    .filter(|h| h["tier"] == tier)
                    .map(|h| format!("{}（{}）", h["name"].as_str().or(h["device"].as_str()).unwrap_or("?"), h["at"].as_u64().map_or_else(|| "—".into(), time)))
                    .collect();
                let label = if tier == "light" { "轻的" } else { "重的" };
                out.push(format!("  {label}：{}", if who.is_empty() { "没有".to_string() } else { who.join("、") }));
            }
        }
        None if r["center"].is_null() => out.push("中心服务连不上，或版本太旧，看不到谁留了".into()),
        None => {}
    }
    out.iter().map(|l| format!("{l}\n")).collect()
}

/// What `rapp center restore` says before it asks (spec §9.5, §9.8).
pub fn confirm_lines(dir: &Path, manifest: Option<&Value>, time: &dyn Fn(u64) -> String) -> Vec<String> {
    let mut l = vec!["要用这份快照恢复中心服务，并在这台上开着：".to_string(), format!("  快照：{}", dir.display())];
    let tier = manifest.and_then(|m| m["tier"].as_str().or(m["head"]["tier"].as_str()));
    match manifest {
        Some(m) => {
            let at = m["at"].as_u64().map_or_else(|| "不明".into(), time);
            l.push(format!("  时间：{at}，{}", if tier == Some("full") { "两档都有" } else { "只有轻的那一档" }));
            let parts: Vec<String> = m["parts"].as_object().into_iter().flatten().map(|(k, v)| format!("{} {}", block_word(k), size(v.as_u64().unwrap_or(0)))).collect();
            if !parts.is_empty() {
                l.push(format!("  里面有：{}", parts.join("、")));
            }
        }
        None => l.push("  这不是 rApp 取的快照（没有 backup.json），按整份拷贝处理".into()),
    }
    l.push("  这台现在的中心服务数据会改名留着（center.replaced-<时间>），不删".into());
    l.push("  恢复后它算一个新的中心服务，各台会把自己有的再交一次".into());
    l.push("  快照以后改过的座位、建议、指标、项目经理和畅想家、项目数据、位置回不来；别的各台会补交".into());
    if tier == Some("light") {
        l.push("  这份只有轻的那一档：项目数据、位置不在这份里；输入历史、钉住的文字不在这份里，各台自己写过的会补交上来".into());
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<What, String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    fn t(secs: u64) -> String {
        format!("T{secs}")
    }

    #[test]
    fn commands() {
        assert_eq!(p(""), Ok(What::Show));
        assert_eq!(p("on"), Ok(What::Light(true)));
        assert_eq!(p("off"), Ok(What::Light(false)));
        assert_eq!(p("full on"), Ok(What::Full(true)));
        assert_eq!(p("full off"), Ok(What::Full(false)));
        assert_eq!(p("now"), Ok(What::Now));
        assert_eq!(p("full"), Err("要写 rapp center backup full on 或 full off".into()));
        assert_eq!(p("now x"), Err("多写了：x".into()));
        assert_eq!(p("x"), Err("不认识的命令：center backup x".into()));
        let r = |s: &str| parse_restore(&s.split_whitespace().map(String::from).collect::<Vec<_>>());
        assert_eq!(r("/a --yes"), Ok(What::Restore { dir: "/a".into(), yes: true }));
        assert_eq!(r("a"), Ok(What::Restore { dir: "a".into(), yes: false }));
        assert!(r("").is_err() && r("a b").is_err() && r("a --force").is_err());
    }

    #[test]
    fn what_show_says() {
        let r = json!({
            "ok": true, "light": true, "full": false, "own": false, "tier": "light", "keep": 7, "dir": "/h/center-backups",
            "snapshots": [{"store": "s", "name": "n", "tier": "light", "at": 5, "bytes": 2048, "path": "/h/center-backups/s/n"}],
            "last": {"ok": true, "same": true, "at": 9},
            "center": {"held": [{"device": "1", "name": "MacBook", "tier": "light", "at": 5, "bytes": 2048}]},
        });
        let s = show(&r, &t);
        for want in ["这台留轻的那一档", "留最近 7 份", "rapp center backup full on", "放在 /h/center-backups", "这台上有 1 份", "T5  轻的  2.0 KB  /h/center-backups/s/n", "上次看：T9，和上一份比一点没变，没取", "轻的：MacBook（T5）", "重的：没有"] {
            assert!(s.contains(want), "{want} not in\n{s}");
        }
        let off = show(&json!({"light": false, "snapshots": [], "center": null}), &t);
        assert!(off.contains("这台不留中心服务的备份") && off.contains("还没有备份") && off.contains("看不到谁留了"), "{off}");
        let own = show(&json!({"light": true, "own": true, "tier": "full", "keep": 7, "last": {"ok": false, "error": "too_old", "at": 1}}), &t);
        assert!(own.contains("这台开着中心服务：两档都留") && own.contains("没取成：中心服务的版本太旧"), "{own}");
    }

    #[test]
    fn the_confirmation_says_what_does_not_come_back() {
        let m = json!({"tier": "light", "at": 7, "parts": {"prefs.json": 100, "rules": 2048}});
        let l = confirm_lines(Path::new("/s"), Some(&m), &t).join("\n");
        for want in ["快照：/s", "时间：T7，只有轻的那一档", "里面有：设置 100 字节、状态规则 2.0 KB", "改名留着", "座位、建议、指标、项目经理和畅想家、项目数据、位置回不来", "项目数据、位置不在这份里；输入历史、钉住的文字不在这份里"] {
            assert!(l.contains(want), "{want} not in\n{l}");
        }
        let full = confirm_lines(Path::new("/s"), Some(&json!({"head": {"tier": "full"}})), &t).join("\n");
        assert!(full.contains("两档都有") && !full.contains("不在这份里"), "{full}");
        let bare = confirm_lines(Path::new("/s"), None, &t).join("\n");
        assert!(bare.contains("这不是 rApp 取的快照"), "{bare}");
    }
}
