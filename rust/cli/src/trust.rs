//! `rapp trust ls|close` (exec-permission spec §4.3): the kinds a person opened for the Host Agent terminal, and
//! closing one. There is no `open`: only a person opens a kind, in the app.

use crate::ipc::{self, Gone};
use crate::out::Out;
use crate::say::plain;
use serde_json::{json, Value};
use std::time::Duration;

const NOT_RUNNING: &str = "本机的 rApp 服务没有在运行";
const CALL: Duration = Duration::from_secs(10);
pub const NO_OPEN: &str = "放开只能在 rApp 的「全局设置 › 放行」里做";

#[derive(Debug, PartialEq)]
pub enum What {
    Ls,
    Close(String),
}

/// `rapp trust [ls]`, `rapp trust close <种类>`: a kind of two words may be written in quotes or not.
pub fn parse(args: &[String]) -> Result<(What, bool), String> {
    let json = args.iter().any(|a| a == "--json");
    let words: Vec<&String> = args.iter().filter(|a| *a != "--json").collect();
    if let Some(flag) = words.iter().find(|a| a.starts_with("--")) {
        return Err(format!("不认识的选项：{flag}"));
    }
    match words.split_first() {
        None => Ok((What::Ls, json)),
        Some((w, [])) if *w == "ls" => Ok((What::Ls, json)),
        Some((w, [_, ..])) if *w == "ls" => Err(format!("多写了：{}", words[1])),
        Some((w, [])) if *w == "close" => Err("要写种类，比如 rapp trust close read-only".into()),
        Some((w, rest)) if *w == "close" => {
            Ok((What::Close(rest.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ")), json))
        }
        Some((w, _)) if *w == "open" => Err(NO_OPEN.into()),
        Some((w, _)) => Err(format!("不认识的命令：trust {w}")),
    }
}

/// The time of a Unix second, as people read it here.
fn when(secs: u64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_opt(secs as i64, 0).single().map_or_else(|| secs.to_string(), |t| t.format("%Y-%m-%d %H:%M").to_string())
}

/// One line per kind open.
pub fn table(open: &[Value]) -> String {
    let mut out = String::new();
    for o in open {
        let kind = plain(o["kind"].as_str().unwrap_or(""));
        let kind = match o["text"].as_str() {
            Some(t) => format!("{kind}（{}）", plain(t)),
            None => kind,
        };
        out.push_str(&format!("{kind}\t{}\t{}\n", when(o["since"].as_u64().unwrap_or(0)), plain(o["device"].as_str().unwrap_or(""))));
    }
    out
}

pub async fn run(what: What, json: bool) {
    let out = Out { json };
    let call = |v: Value| async move {
        match ipc::call(v, CALL).await {
            Ok(r) => r,
            Err(Gone) => out.fail("not_running", NOT_RUNNING, None),
        }
    };
    let check = |r: &Value| {
        if r["ok"] != true {
            let line = match r["error"].as_str().unwrap_or("") {
                "unknown cmd" => "本机的 rApp 服务版本太旧，不认识这个命令".to_string(),
                e => format!("没有成功：{}", plain(e)),
            };
            out.fail("failed", &line, None);
        }
    };
    match what {
        What::Ls => {
            let r = call(json!({"cmd": "trust_ls"})).await;
            check(&r);
            if let (Some(why), false) = (r["why"].as_str(), json) {
                eprintln!("{}", plain(why));
            }
            let open = r["open"].as_array().cloned().unwrap_or_default();
            let text = if open.is_empty() { "还没有放开任何一类".to_string() } else { table(&open).trim_end().to_string() };
            out.ok(json!({"open": open, "why": r["why"]}), &text);
        }
        What::Close(kind) => {
            let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
            let r = call(json!({"cmd": "trust_close", "kind": kind, "caller": caller})).await;
            check(&r);
            if r["closed"] != true {
                out.fail("not_open", &format!("没有放开这一类：{}", plain(&kind)), None);
            }
            out.ok(json!({"closed": true}), &format!("收回了：{}", plain(&kind)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(args: &[&str]) -> Result<(What, bool), String> {
        parse(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn what_it_takes() {
        assert_eq!(p(&[]), Ok((What::Ls, false)));
        assert_eq!(p(&["ls", "--json"]), Ok((What::Ls, true)));
        assert_eq!(p(&["close", "read-only"]), Ok((What::Close("read-only".into()), false)));
        assert_eq!(p(&["close", "cargo", "test"]), Ok((What::Close("cargo test".into()), false)));
        assert_eq!(p(&["close", "cargo test", "--json"]), Ok((What::Close("cargo test".into()), true)));
        assert_eq!(p(&["open", "read-only"]), Err(NO_OPEN.into()));
        assert!(p(&["close"]).is_err() && p(&["ls", "x"]).is_err() && p(&["add"]).is_err() && p(&["--all"]).is_err());
    }

    #[test]
    fn a_literal_kind_shows_its_line() {
        let t = table(&[json!({"kind": "lit:0123456789abcdef", "text": "echo \u{1b}[31m$(date)", "since": 0, "device": "d"})]);
        assert!(t.starts_with("lit:0123456789abcdef（echo [31m$(date)）\t"), "{t}");
    }
}
