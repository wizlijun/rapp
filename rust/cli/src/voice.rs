//! `rapp voice start|stop|cancel` (rapp-voice spec 2026-12-29): another program on this computer (the round table) borrows the
//! app's hold-to-talk recogniser. The service passes it to the app, which records; `start` prints the recording's lines as
//! they come, `stop` ends it and prints its words, `cancel` drops it. Only here, never `--on`.

use crate::ipc;
use serde_json::{json, Value};
use std::io::Write;
use std::time::Duration;
use tokio::io::AsyncBufReadExt;

/// The longest a recording may go on without a stop, the service's `MAX_LIMIT_S` (its default is 60 s).
pub const MAX_LIMIT_S: u64 = 300;
/// Longer than the service's wait for the final words (12 s).
const STOP_WAIT: Duration = Duration::from_secs(30);

#[derive(Debug, PartialEq, Clone)]
pub enum What {
    /// `max`: seconds; none is the service's default.
    Start { max: Option<u64> },
    Stop { id: Option<String> },
    Cancel { id: Option<String> },
}

/// A recording's number as the service makes them: `v` and 8 hex digits.
fn is_id(t: &str) -> bool {
    t.len() == 9 && t.starts_with('v') && t[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// `rest` is what comes after `voice`; the bool is `--json`.
pub fn parse(rest: &[String]) -> Result<(What, bool), String> {
    let Some((verb, rest)) = rest.split_first() else { return Err("要写 start、stop 或 cancel".into()) };
    let (mut json, mut max, mut id) = (false, None, None);
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--max" if verb == "start" => {
                let v = it.next().and_then(|v| v.parse::<u64>().ok()).filter(|v| (1..=MAX_LIMIT_S).contains(v));
                max = Some(v.ok_or(format!("--max 后面要写 1 到 {MAX_LIMIT_S} 的秒数"))?);
            }
            "--id" if verb != "start" => id = Some(it.next().filter(|v| is_id(v)).cloned().ok_or("--id 后面要写 rapp voice start 给的编号（v 加 8 位）")?),
            "--on" => return Err("rapp voice 只在本机录，不能 --on".into()),
            o => return Err(format!("不认识的选项：{o}")),
        }
    }
    let what = match verb.as_str() {
        "start" => What::Start { max },
        "stop" => What::Stop { id },
        "cancel" => What::Cancel { id },
        v => return Err(format!("不认识：{v}（要写 start、stop 或 cancel）")),
    };
    Ok((what, json))
}

/// The exit code for an error code of `rapp voice` (spec §3.3).
pub fn exit_code(code: &str) -> i32 {
    match code {
        "usage" => 2,
        "not_running" => 3,
        "timeout" => 5,
        "owner_only" => 7,
        "no_app" => 10,
        "denied" => 11,
        "asked" => 12,
        "unavailable" | "off" | "preparing" | "no_response" => 13,
        "busy" => 14,
        "interrupted" | "mic" | "failed" | "app_gone" => 15,
        "idle" => 16,
        _ => 1,
    }
}

/// What to tell a person about an error code.
pub fn message(code: &str) -> String {
    match code {
        "not_running" => "本机的 rApp 服务没有在运行".into(),
        "timeout" => "rApp 15 秒都没开始录，这次不录了".into(),
        "owner_only" => "只有你自己的程序能开麦：Host 和它开的程序不能用 rapp voice".into(),
        "no_app" => "rApp 没有开：先打开 rApp（录音和识别在它里面），再试".into(),
        "denied" => "rApp 没有麦克风或语音识别的权限：在「系统设置 › 隐私与安全性」里给 rApp 打开".into(),
        "asked" => "系统正在问要不要给 rApp 麦克风权限；点「允许」以后再试".into(),
        "off" => "rApp 的「内置语音输入」关着：在「全局设置」里打开".into(),
        "preparing" => "rApp 的语音模型还在准备，过一会儿再试".into(),
        "unavailable" | "no_response" => "rApp 的语音识别现在用不了（看「全局设置 › 语音识别」）".into(),
        "busy" => "已经在录了：rApp 里有人按着说话，或者上一次 rapp voice start 还没停".into(),
        "interrupted" => "录到一半被打断了；已经听到的字在 final 里".into(),
        "mic" => "麦克风没开起来；已经听到的字在 final 里".into(),
        "app_gone" => "rApp 退出了，录音停了；已经听到的字在 final 里".into(),
        "failed" => "识别出错停了；已经听到的字在 final 里".into(),
        "idle" => "现在没有在录".into(),
        "old_service" => "先升级本机的 rApp 服务".into(),
        c => format!("没录成（{c}）"),
    }
}

/// The service's error as a code of `rapp voice`.
fn code_of(r: &Value) -> String {
    match r["error"].as_str().unwrap_or("failed") {
        ipc::OWNER_REFUSED => "owner_only".into(),
        e if e.starts_with("unknown") => "old_service".into(),
        e => e.into(),
    }
}

/// How one line of the service is shown: what goes to stdout, to stderr, and the exit code when it is the last.
#[derive(Debug, PartialEq)]
pub struct Shown {
    pub out: Option<String>,
    pub err: Option<String>,
    pub exit: Option<i32>,
}

/// One line of `start` (or the answer of `stop`): with `--json` the line itself, an error with its `message`; else the
/// words for a person. The recording's lines are the last when they carry `final`, `cancelled` or an error.
pub fn show(line: &Value, json_out: bool) -> Shown {
    let failed = line["ok"] == false;
    let last = failed || line.get("final").is_some() || line.get("cancelled").is_some();
    let code = failed.then(|| code_of(line));
    let exit = last.then(|| code.as_deref().map_or(0, exit_code));
    if json_out {
        let mut v = line.clone();
        if let Some(c) = &code {
            v["error"] = json!(c);
            v["message"] = json!(message(c));
        }
        return Shown { out: Some(v.to_string()), err: None, exit };
    }
    let id = line["id"].as_str().unwrap_or_default();
    let words = line["final"].as_str().filter(|t| !t.is_empty()).map(String::from);
    if let Some(c) = &code {
        return Shown { out: words, err: Some(message(c)), exit };
    }
    if line["started"] == true {
        return Shown { out: None, err: Some(format!("在录（编号 {id}）；说完运行 rapp voice stop")), exit };
    }
    if let Some(p) = line["partial"].as_str() {
        return Shown { out: None, err: Some(format!("… {p}")), exit };
    }
    if line["cancelled"] == true {
        return Shown { out: None, err: Some(format!("丢掉了（编号 {id}）")), exit };
    }
    Shown { out: Some(words.unwrap_or_default()), err: None, exit }
}

fn print(s: &Shown) {
    if let Some(o) = &s.out {
        println!("{o}");
        let _ = std::io::stdout().flush();
    }
    if let Some(e) = &s.err {
        eprintln!("{e}");
    }
}

/// Ends with `code`, said as `show` says an error.
fn fail(code: &str, json_out: bool) -> ! {
    let s = show(&json!({"ok": false, "error": code}), json_out);
    print(&s);
    std::process::exit(s.exit.unwrap_or(1))
}

/// The command with the owner's token, or the end: the Host's sandbox cannot read it.
fn owned(cmd: Value, json_out: bool) -> Value {
    ipc::with_owner(cmd).unwrap_or_else(|_| fail("owner_only", json_out))
}

async fn start(max: Option<u64>, json_out: bool) -> ! {
    let mut cmd = json!({"cmd": "voice_start"});
    if let Some(m) = max {
        cmd["max_s"] = json!(m);
    }
    let (first, mut r, _w) = match ipc::open(owned(cmd, json_out)).await {
        Ok(x) => x,
        Err(ipc::Gone) => fail("not_running", json_out),
    };
    // `_w` stays open: the service drops the recording when this program goes (Ctrl-C included).
    let mut line = first;
    loop {
        let s = show(&line, json_out);
        print(&s);
        if let Some(code) = s.exit {
            std::process::exit(code);
        }
        let mut text = String::new();
        line = match r.read_line(&mut text).await {
            Ok(n) if n > 0 => serde_json::from_str(&text).unwrap_or_default(),
            _ => fail("not_running", json_out),
        };
    }
}

async fn stop(id: Option<String>, json_out: bool) -> ! {
    let r = match ipc::call(owned(json!({"cmd": "voice_stop", "id": id}), json_out), STOP_WAIT).await {
        Ok(r) => r,
        Err(ipc::Gone) => fail("not_running", json_out),
    };
    let s = show(&r, json_out);
    print(&s);
    std::process::exit(s.exit.unwrap_or(0))
}

async fn cancel(id: Option<String>, json_out: bool) -> ! {
    let r = match ipc::call(json!({"cmd": "voice_cancel", "id": id}), Duration::from_secs(10)).await {
        Ok(r) => r,
        Err(ipc::Gone) => fail("not_running", json_out),
    };
    if r["ok"] != true {
        fail(&code_of(&r), json_out);
    }
    if json_out {
        println!("{}", json!({"ok": true, "cancelled": r["cancelled"]}));
    } else {
        match r["cancelled"].as_str() {
            Some(id) => eprintln!("丢掉了（编号 {id}）"),
            None => eprintln!("{}", message("idle")),
        }
    }
    std::process::exit(0)
}

pub async fn run(what: What, json_out: bool) -> ! {
    match what {
        What::Start { max } => start(max, json_out).await,
        What::Stop { id } => stop(id, json_out).await,
        What::Cancel { id } => cancel(id, json_out).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<(What, bool), String> {
        parse(&s.split_whitespace().map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn voice_parses() {
        assert_eq!(p("start").unwrap(), (What::Start { max: None }, false));
        assert_eq!(p("start --json --max 90").unwrap(), (What::Start { max: Some(90) }, true));
        assert_eq!(p("stop --id v00aa11bb --json").unwrap(), (What::Stop { id: Some("v00aa11bb".into()) }, true));
        assert_eq!(p("cancel").unwrap(), (What::Cancel { id: None }, false));
        for (bad, why) in [
            ("", "要写 start、stop 或 cancel"),
            ("listen", "不认识：listen（要写 start、stop 或 cancel）"),
            ("start --max 0", "--max 后面要写 1 到 300 的秒数"),
            ("start --max 301", "--max 后面要写 1 到 300 的秒数"),
            ("start --max", "--max 后面要写 1 到 300 的秒数"),
            ("start --id v00aa11bb", "不认识的选项：--id"),
            ("stop --max 3", "不认识的选项：--max"),
            ("stop --id 12", "--id 后面要写 rapp voice start 给的编号（v 加 8 位）"),
            ("start --on mini", "rapp voice 只在本机录，不能 --on"),
            ("start now", "不认识的选项：now"),
        ] {
            assert_eq!(p(bad).unwrap_err(), why, "{bad}");
        }
    }

    #[test]
    fn exit_codes_are_fixed() {
        for (code, n) in [
            ("usage", 2),
            ("not_running", 3),
            ("timeout", 5),
            ("owner_only", 7),
            ("no_app", 10),
            ("denied", 11),
            ("asked", 12),
            ("unavailable", 13),
            ("off", 13),
            ("preparing", 13),
            ("busy", 14),
            ("interrupted", 15),
            ("mic", 15),
            ("failed", 15),
            ("app_gone", 15),
            ("idle", 16),
            ("old_service", 1),
        ] {
            assert_eq!(exit_code(code), n, "{code}");
        }
    }

    /// The lines of `start --json` as the round table reads them (spec §3.2): each the service's own, an error with its
    /// message; only the last has an exit code.
    #[test]
    fn json_lines_stream_as_they_come() {
        let lines = [
            json!({"ok": true, "id": "v00aa11bb", "started": true, "engine": "xasr"}),
            json!({"id": "v00aa11bb", "partial": "今天"}),
            json!({"id": "v00aa11bb", "partial": "今天天气"}),
            json!({"ok": true, "id": "v00aa11bb", "final": "今天天气不错", "why": "stop"}),
        ];
        let shown: Vec<Shown> = lines.iter().map(|l| show(l, true)).collect();
        for (s, l) in shown.iter().zip(&lines) {
            assert_eq!(serde_json::from_str::<Value>(s.out.as_ref().unwrap()).unwrap(), *l);
            assert_eq!(s.err, None);
        }
        assert_eq!(shown.iter().map(|s| s.exit).collect::<Vec<_>>(), [None, None, None, Some(0)]);
        let s = show(&json!({"ok": true, "id": "v00aa11bb", "cancelled": true}), true);
        assert_eq!(s.exit, Some(0));
        // An error: its code and words; what was heard comes with it.
        let s = show(&json!({"ok": false, "error": "interrupted", "id": "v00aa11bb", "final": "今天"}), true);
        let v: Value = serde_json::from_str(s.out.as_ref().unwrap()).unwrap();
        assert_eq!(v, json!({"ok": false, "error": "interrupted", "id": "v00aa11bb", "final": "今天", "message": message("interrupted")}));
        assert_eq!(s.exit, Some(15));
        let s = show(&json!({"ok": false, "error": "owner only"}), true);
        assert_eq!((serde_json::from_str::<Value>(s.out.as_ref().unwrap()).unwrap()["error"].clone(), s.exit), (json!("owner_only"), Some(7)));
        let s = show(&json!({"ok": false, "error": "unknown cmd"}), true);
        assert_eq!(s.exit, Some(1));
    }

    #[test]
    fn plain_lines_put_the_words_on_stdout() {
        let s = show(&json!({"ok": true, "id": "v00aa11bb", "started": true}), false);
        assert_eq!((s.out, s.err.as_deref(), s.exit), (None, Some("在录（编号 v00aa11bb）；说完运行 rapp voice stop"), None));
        let s = show(&json!({"id": "v00aa11bb", "partial": "今天"}), false);
        assert_eq!((s.out, s.err.as_deref()), (None, Some("… 今天")));
        let s = show(&json!({"ok": true, "id": "v00aa11bb", "final": "今天天气", "why": "timeout"}), false);
        assert_eq!((s.out.as_deref(), s.err, s.exit), (Some("今天天气"), None, Some(0)));
        let s = show(&json!({"ok": false, "error": "busy"}), false);
        assert_eq!((s.out, s.err.as_deref(), s.exit), (None, Some(message("busy").as_str()), Some(14)));
        let s = show(&json!({"ok": false, "error": "mic", "id": "v00aa11bb", "final": "今天"}), false);
        assert_eq!((s.out.as_deref(), s.exit), (Some("今天"), Some(15)));
    }
}
