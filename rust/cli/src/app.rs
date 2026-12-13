//! `rapp app ls|send|wait|read` (plan 2026-12-13-rapp-app-commands-b-commands, Task 6), and `clear|key` (plan
//! 2026-12-13-rapp-app-keys, Task 7): a program works a graphical app on a Mac, this one or another, through the local service's
//! IPC. The service answers with what `rapp-host app` said and the exit code as `code`; this only reads the command line, asks a wait in parts, and prints. With `--json` stdout has exactly one JSON
//! object, the answer, either way. Neither the words sent nor the reply are in any message of this but the reply that `read`
//! prints; of what the box holds, `clear` and `key` print only how many characters.

use crate::ipc::{self, Gone};
use crate::say::plain;
use crate::term::{named, one_line, put};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

pub const VERBS: [&str; 6] = ["ls", "send", "wait", "read", "clear", "key"];

/// `[<设备>/]<app>`: an app of this device without `device`; `app` as it was typed, which the service matches.
#[derive(Debug, PartialEq)]
pub struct At {
    pub device: Option<String>,
    pub app: String,
}

#[derive(Debug, PartialEq)]
pub enum What {
    Ls { device: Option<String> },
    /// `hold`: how long the owner has for its card, in seconds; none is the service's 100.
    Send { at: At, chat: String, hold: Option<u64>, text: String },
    /// `timeout`: for all of it, in seconds.
    Wait { at: At, timeout: u64 },
    Read { at: At },
    /// What the Host left in the box of `chat`, cleared.
    Clear { at: At, chat: String },
    /// `keys` pressed in the box of `chat` in this order, as written: the service knows which there are and how many.
    /// `hold`: as for a send, the time the owner has for the card of an enter.
    Key { at: At, chat: String, hold: Option<u64>, keys: Vec<String> },
}

/// The longest `--hold`, as the service takes it.
const HOLDS: std::ops::RangeInclusive<u64> = 1..=600;
/// What `--hold` is when not given, as the service has it.
const HOLD: u64 = 100;
/// How long `wait` waits in all, in seconds, unless told.
const TIMEOUT: u64 = 600;
/// What one wait asks the service for at most, in seconds: the service asks the app no longer.
const SEGMENT: u64 = 20;
/// How long the service has for an answer, and for a send that much more than the owner has for its card.
const CALL: Duration = Duration::from_secs(230);
/// A wait that was not over at once is not asked again before this.
const AGAIN: Duration = Duration::from_secs(1);
/// The code of a wait that is not over yet.
const NOT_YET: i64 = 16;

const AT: &str = "要写成 [<设备>/]<app>，app 写名字或编号";
const NO_CALLER: &str = "要在 rApp 的终端里运行这个命令";
const UNSURE: &str = "不知道发出去没有，先去 app 里看一眼，别直接重发";
const READ_UNSURE: &str = "不知道取到没有，再取一次";
const SILENT: &str = "rApp 服务没有回话，过一会儿再试";
const KEY_UNSURE: &str = "没等到回话，不知道按了没有，先 rapp app ls 看看再说";
const CLEAR_UNSURE: &str = "不知道清掉没有，用同样的参数再清一次";
const OLD_SERVICE: &str = "本机的 rApp 服务版本旧，重开 rApp 再试";
const REPEATED: &str = "这是上一次取过的回复";

/// Whether `args` (from `app` on) are one of these commands, and then whether `--json` is among its options.
pub fn asked(args: &[String]) -> Option<bool> {
    let [app, verb, rest @ ..] = args else { return None };
    (app == "app" && VERBS.contains(&verb.as_str())).then(|| rest.iter().take_while(|a| *a != "--").any(|a| a == "--json"))
}

/// The word after an option; an empty one (a variable that is not set) or another option is none.
fn value<'a>(it: &mut impl Iterator<Item = &'a String>) -> Option<&'a String> {
    it.next().filter(|v| !v.is_empty() && !v.starts_with("--"))
}

/// `[<设备>/]<app>`: a device ends at the first `/`.
fn at_of(s: &str) -> Result<At, String> {
    let (device, app) = match s.split_once('/') {
        Some((d, a)) => (Some(d), a),
        None => (None, s),
    };
    if app.trim().is_empty() || device.is_some_and(|d| d.trim().is_empty()) {
        return Err(AT.into());
    }
    Ok(At { device: device.map(Into::into), app: app.into() })
}

/// The keys of `k,k…`, each without the blanks around it: which names there are and how many is the service's to say.
fn keys_of(s: &str) -> Result<Vec<String>, String> {
    let keys: Vec<String> = s.split(',').map(|k| k.trim().to_string()).collect();
    if keys.iter().any(String::is_empty) {
        return Err("键之间用逗号隔开，不能有空的".into());
    }
    Ok(keys)
}

/// The options and words behind `verb`. The error never has a word of what was to be sent.
pub fn parse(verb: &str, args: &[String]) -> Result<(What, bool), String> {
    const CHAT: &str = "--chat 后面要写对话名";
    const HOLD_ERROR: &str = "--hold 后面要写秒数，1 到 600";
    const TIMEOUT_ERROR: &str = "--timeout 后面要写秒数，最少 1";
    let (args, tail) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], Some(&args[i + 1..])),
        None => (args, None),
    };
    let (mut json, mut words, mut chat, mut hold, mut timeout) = (false, Vec::new(), None, None, TIMEOUT);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (verb, a.as_str()) {
            (_, "--json") => json = true,
            ("send" | "clear" | "key", "--chat") => chat = Some(value(&mut it).ok_or(CHAT)?.clone()),
            ("send" | "key", "--hold") => {
                hold = Some(value(&mut it).and_then(|v| v.parse().ok()).filter(|h| HOLDS.contains(h)).ok_or(HOLD_ERROR)?);
            }
            ("wait", "--timeout") => timeout = value(&mut it).and_then(|v| v.parse().ok()).filter(|&t| t >= 1).ok_or(TIMEOUT_ERROR)?,
            ("send", w) if w.starts_with("--") => return Err("有不认识的选项；以 -- 开头的文字写在 -- 后面".into()),
            (_, w) if w.starts_with("--") => return Err(format!("不认识的选项：{}", plain(w))),
            _ => words.push(a.clone()),
        }
    }
    if verb == "send" {
        let mut words = words.into_iter();
        let at = at_of(&words.next().ok_or("要写 app 和要发的话")?)?;
        let chat = chat.ok_or("要写 --chat 对话名")?;
        let mut texts: Vec<String> = words.collect();
        texts.extend(tail.filter(|t| !t.is_empty()).map(|t| t.join(" ")));
        if texts.len() > 1 {
            return Err("文字只能写一段，用引号括起来".into());
        }
        let text = texts.pop().ok_or("要写要发的话")?;
        if text.trim().is_empty() {
            return Err("要发的话不能是空的".into());
        }
        return Ok((What::Send { at, chat, hold, text }, json));
    }
    words.extend(tail.unwrap_or_default().iter().cloned());
    if verb == "key" {
        let at = at_of(words.first().ok_or("要写 app")?)?;
        if let Some(extra) = words.get(2) {
            return Err(format!("多写了：{}", plain(extra)));
        }
        let chat = chat.ok_or("要写 --chat 对话名")?;
        let keys = keys_of(words.get(1).ok_or("要写要按的键")?)?;
        return Ok((What::Key { at, chat, hold, keys }, json));
    }
    if let Some(extra) = words.get(1) {
        return Err(format!("多写了：{}", plain(extra)));
    }
    let word = words.pop();
    let what = match verb {
        "ls" if word.as_deref() == Some("") => return Err("设备不能是空的".into()),
        "ls" => What::Ls { device: word },
        "wait" => What::Wait { at: at_of(&word.ok_or("要写 app")?)?, timeout },
        "clear" => What::Clear { at: at_of(&word.ok_or("要写 app")?)?, chat: chat.ok_or("要写 --chat 对话名")? },
        _ => What::Read { at: at_of(&word.ok_or("要写 app")?)? },
    };
    Ok((what, json))
}

/// The exit code for the answer `r`: its `code`; a failure without one that can be is 3.
fn code_of(r: &Value) -> i32 {
    if r["ok"] == true {
        return 0;
    }
    r["code"].as_i64().filter(|c| (1..=255).contains(c)).and_then(|c| i32::try_from(c).ok()).unwrap_or(3)
}

/// The line for the failure `r`: what it says, with the name of the device in front when that is another one.
fn said(r: &Value) -> String {
    let error = r["error"].as_str().map(plain).unwrap_or_default();
    let line = match r["detail"].as_str().map(plain).filter(|d| !d.is_empty()) {
        Some(detail) => detail,
        None => match error.as_str() {
            "unknown cmd" => OLD_SERVICE.into(),
            "bad token" | "not_running" => crate::NOT_RUNNING.into(),
            "" => "没有成功".into(),
            e => format!("没有成功：{e}"),
        },
    };
    named(r, &line)
}

fn failed(error: &str, code: i32, detail: &str) -> Value {
    json!({"ok": false, "error": error, "code": code, "detail": detail})
}

/// The answer when the service had the command `verb` (`cmd`) and said nothing in time: what may have been done is not known.
fn unanswered(verb: &str, cmd: &Value) -> Value {
    match verb {
        "send" => failed("unsure", 4, UNSURE),
        "read" => failed("unsure", 4, READ_UNSURE),
        "clear" => failed("unsure", 4, CLEAR_UNSURE),
        // An enter may have sent the box; keys without one sent nothing.
        "key" if cmd["keys"].as_array().is_some_and(|k| k.iter().any(|k| k == "enter")) => failed("unsure", 4, UNSURE),
        "key" => failed("unsure", 3, KEY_UNSURE),
        _ => failed("busy", 3, SILENT),
    }
}

/// The answer when the service is not there, or never had the whole command.
fn gone() -> Value {
    failed("not_running", 3, crate::NOT_RUNNING)
}

/// `v` as one cell of a line; `-` for nothing.
fn cell(v: &Value) -> String {
    v.as_str().map(plain).filter(|s| !s.is_empty()).unwrap_or_else(|| "-".into())
}

/// The lines of `ls`: id, name, whether it is open, its conversation now, and what else there is to know.
fn table(r: &Value) -> String {
    let line = |a: &Value| {
        let running = match a["running"].as_bool() {
            Some(true) => "在运行",
            Some(false) => "没打开",
            None => "-",
        };
        let notes = [("minimized", "最小化了"), ("busy", "在忙"), ("confirmEach", "每句都要东家点头")];
        let notes: Vec<&str> = notes.iter().filter(|(k, _)| a[*k] == true).map(|(_, w)| *w).collect();
        let notes = if notes.is_empty() { "-".into() } else { notes.join("、") };
        format!("{}\t{}\t{running}\t{}\t{notes}\n", cell(&a["id"]), cell(&a["name"]), cell(&a["chat"]))
    };
    r["apps"].as_array().into_iter().flatten().map(line).collect()
}

/// What the success `r` of `verb` prints. The reply line by line, as it is, without what could move the cursor.
fn printed(verb: &str, r: &Value) -> String {
    match verb {
        "ls" => table(r),
        "send" => format!("发出去了，对话「{}」\n", plain(r["title"].as_str().unwrap_or_default())),
        "wait" => match r["state"].as_str().unwrap_or_default() {
            "done" => "说完了\n".into(),
            "received" => "有新回复了\n".into(),
            state => format!("{}\n", plain(state)),
        },
        "read" => r["reply"].as_str().unwrap_or_default().lines().map(|l| plain(l) + "\n").collect(),
        "clear" if r["already"] == true => "输入框本来就是空的\n".into(),
        "clear" => format!("清掉了 {} 个字\n", r["chars"].as_u64().unwrap_or_default()),
        "key" => pressed(r),
        _ => String::new(),
    }
}

/// What a `key` that went through prints: how many were pressed, then what came of it, and that the box changed after an Esc.
fn pressed(r: &Value) -> String {
    let chars = r["boxChars"].as_u64().unwrap_or_default();
    let box_now = if r["sent"] == true {
        format!("发出去了，对话「{}」", plain(r["title"].as_str().unwrap_or_default()))
    } else if chars == 0 {
        "输入框空了".into()
    } else if r["boxMine"] == true {
        format!("输入框里还有 {chars} 个字")
    } else {
        format!("输入框里有 {chars} 个字，不算你留下的")
    };
    let changed = if r["boxChanged"] == true { "。按 Esc 后框里的字变了" } else { "" };
    format!("按了 {} 个键，{box_now}{changed}\n", r["keysPressed"].as_u64().unwrap_or_default())
}

/// What goes to stderr before what the success `r` of `verb` prints: that the reply was read before.
fn noted(verb: &str, r: &Value) -> Option<&'static str> {
    (verb == "read" && r["repeat"] == true).then_some(REPEATED)
}

/// The seconds of the next wait when `left` is left: at most [`SEGMENT`], at least one.
fn segment(left: Duration) -> u64 {
    (left.as_secs() + u64::from(left.subsec_nanos() > 0)).clamp(1, SEGMENT)
}

/// How long the service has for one answer to `what`.
fn patience(what: &What) -> Duration {
    match what {
        What::Send { hold, .. } => CALL + Duration::from_secs(hold.unwrap_or(HOLD)),
        // An enter is asked of the owner for as long as a send.
        What::Key { hold, .. } => CALL + Duration::from_secs(hold.unwrap_or(HOLD)),
        _ => CALL,
    }
}

/// Ends with the answer `r` to `verb`: with `--json` the object on stdout, else what it prints. What the owner said, or that
/// they have not yet, is the result of the command: on stdout, as with `rapp term`. Any other failure is a line on stderr.
fn finish(json: bool, verb: &str, r: &Value) -> ! {
    let code = code_of(r);
    if json {
        let mut v = r.clone();
        if code != 0 {
            v["code"] = json!(code);
            if !v["detail"].is_string() {
                v["detail"] = json!(said(&json!({"error": r["error"]})));
            }
        }
        put(&one_line(&v));
    } else if code == 0 {
        if let Some(note) = noted(verb, r) {
            eprintln!("{note}");
        }
        put(&printed(verb, r));
    } else if code == 6 || code == 7 {
        put(&format!("{}\n", said(r)));
    } else {
        eprintln!("{}", said(r));
    }
    std::process::exit(code)
}

pub fn bad_usage(json: bool, line: &str) -> ! {
    finish(json, "usage", &failed("usage", 2, line))
}

/// The service's answer to `cmd` for `verb`, or why there is none as one.
async fn ask(verb: &str, cmd: Value, wait: Duration) -> Value {
    let none = unanswered(verb, &cmd);
    match ipc::ask(cmd, wait).await {
        Ok(Some(r)) => r,
        Ok(None) => none,
        Err(Gone) => gone(),
    }
}

/// A wait for the app `at` for `timeout` in all, asked of the service a part at a time: one that is not over yet is asked again
/// while there is time.
async fn waited(json: bool, at: &At, caller: Option<&str>, timeout: Duration) -> ! {
    let start = Instant::now();
    loop {
        let left = timeout.saturating_sub(start.elapsed());
        let cmd = json!({"cmd": "app_wait", "device": at.device, "caller": caller, "app": at.app, "seconds": segment(left)});
        let round = Instant::now();
        let r = ask("wait", cmd, CALL).await;
        let left = timeout.saturating_sub(start.elapsed());
        if r["ok"] == true || r["code"] != NOT_YET || left.is_zero() {
            finish(json, "wait", &r)
        }
        tokio::time::sleep(AGAIN.saturating_sub(round.elapsed()).min(left)).await;
    }
}

pub async fn run(what: What, json: bool) -> ! {
    let caller = std::env::var("RAPP_TERM").ok().filter(|t| !t.is_empty());
    let wait = patience(&what);
    let (verb, cmd) = match &what {
        What::Ls { device } => ("ls", json!({"cmd": "app_ls", "device": device})),
        What::Send { at, chat, hold, text } => {
            let mut cmd = json!({"cmd": "app_send", "device": at.device, "caller": caller, "app": at.app, "text": text, "chat": chat});
            // Only what is said: the service has its own when not.
            if let Some(h) = hold {
                cmd["hold"] = json!(h);
            }
            ("send", cmd)
        }
        What::Wait { .. } => ("wait", Value::Null),
        What::Read { at } => ("read", json!({"cmd": "app_read", "device": at.device, "caller": caller, "app": at.app})),
        What::Clear { at, chat } => ("clear", json!({"cmd": "app_clear", "device": at.device, "caller": caller, "app": at.app, "chat": chat})),
        What::Key { at, chat, hold, keys } => {
            let mut cmd = json!({"cmd": "app_key", "device": at.device, "caller": caller, "app": at.app, "chat": chat, "keys": keys});
            if let Some(h) = hold {
                cmd["hold"] = json!(h);
            }
            ("key", cmd)
        }
    };
    // Who asks is a terminal of rApp's; the owner is asked on it.
    if verb != "ls" && caller.is_none() {
        finish(json, verb, &failed("no_caller", 5, NO_CALLER))
    }
    if let What::Wait { at, timeout } = &what {
        waited(json, at, caller.as_deref(), Duration::from_secs(*timeout)).await
    }
    let r = ask(verb, cmd, wait).await;
    finish(json, verb, &r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(verb: &str, args: &[&str]) -> Result<(What, bool), String> {
        parse(verb, &args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn at(device: Option<&str>, app: &str) -> At {
        At { device: device.map(Into::into), app: app.into() }
    }

    fn send(at: At, chat: &str, hold: Option<u64>, text: &str) -> What {
        What::Send { at, chat: chat.into(), hold, text: text.into() }
    }

    #[test]
    fn ls_forms() {
        assert_eq!(p("ls", &[]), Ok((What::Ls { device: None }, false)));
        assert_eq!(p("ls", &["mac-b", "--json"]), Ok((What::Ls { device: Some("mac-b".into()) }, true)));
        assert_eq!(p("ls", &["--json", "mac-b"]), Ok((What::Ls { device: Some("mac-b".into()) }, true)));
        assert_eq!(p("ls", &["a", "b"]), Err("多写了：b".into()));
        assert_eq!(p("ls", &[""]), Err("设备不能是空的".into()));
        assert_eq!(p("ls", &["--all"]), Err("不认识的选项：--all".into()));
    }

    #[test]
    fn send_forms() {
        assert_eq!(p("send", &["claude", "--chat", "周报", "你好"]), Ok((send(at(None, "claude"), "周报", None, "你好"), false)));
        // Options anywhere before the text, and the text as the last word.
        assert_eq!(
            p("send", &["--json", "--chat", "周报", "mac-b/Grok Bot", "--hold", "30", "第一行\n第二行"]),
            Ok((send(at(Some("mac-b"), "Grok Bot"), "周报", Some(30), "第一行\n第二行"), true))
        );
        // After --, all of it is the text, as it is.
        assert_eq!(
            p("send", &["mac-b/grok", "--chat", "c", "--hold", "600", "--", "--json", "--chat", "x"]),
            Ok((send(at(Some("mac-b"), "grok"), "c", Some(600), "--json --chat x"), false))
        );
        assert_eq!(p("send", &["claude", "--chat", "c", "--hold", "1", "--", "-x"]), Ok((send(at(None, "claude"), "c", Some(1), "-x"), false)));
    }

    #[test]
    fn send_refuses_what_it_cannot_send() {
        for (args, said) in [
            (&[][..], "要写 app 和要发的话"),
            (&["--chat", "c", "--", "hi"], "要写 app 和要发的话"),
            (&["claude", "--", "hi"], "要写 --chat 对话名"),
            (&["claude", "--chat"], "--chat 后面要写对话名"),
            (&["claude", "--chat", "", "hi"], "--chat 后面要写对话名"),
            (&["claude", "--chat", "--json", "hi"], "--chat 后面要写对话名"),
            (&["claude", "--chat", "c"], "要写要发的话"),
            (&["claude", "--chat", "c", "--"], "要写要发的话"),
            (&["claude", "--chat", "c", " \n "], "要发的话不能是空的"),
            (&["claude", "--chat", "c", "--", ""], "要发的话不能是空的"),
            (&["claude", "--chat", "c", "a", "b"], "文字只能写一段，用引号括起来"),
            (&["claude", "--chat", "c", "a", "--", "b"], "文字只能写一段，用引号括起来"),
            (&["claude", "--chat", "c", "--note", "x", "hi"], "有不认识的选项；以 -- 开头的文字写在 -- 后面"),
            (&["/claude", "--chat", "c", "hi"], "要写成 [<设备>/]<app>，app 写名字或编号"),
            (&["mac/", "--chat", "c", "hi"], "要写成 [<设备>/]<app>，app 写名字或编号"),
        ] {
            assert_eq!(p("send", args), Err(said.into()), "{args:?}");
        }
        for hold in ["0", "601", "x", "-1", "1.5"] {
            assert_eq!(p("send", &["claude", "--chat", "c", "--hold", hold, "hi"]), Err("--hold 后面要写秒数，1 到 600".into()), "{hold}");
        }
        assert_eq!(p("send", &["claude", "--chat", "c", "--hold"]), Err("--hold 后面要写秒数，1 到 600".into()));
    }

    #[test]
    fn wait_and_read_forms() {
        assert_eq!(p("wait", &["claude"]), Ok((What::Wait { at: at(None, "claude"), timeout: 600 }, false)));
        assert_eq!(p("wait", &["mac-b/claude", "--timeout", "30", "--json"]), Ok((What::Wait { at: at(Some("mac-b"), "claude"), timeout: 30 }, true)));
        assert_eq!(p("read", &["claude"]), Ok((What::Read { at: at(None, "claude") }, false)));
        assert_eq!(p("read", &["--json", "mac-b/claude"]), Ok((What::Read { at: at(Some("mac-b"), "claude") }, true)));
        assert_eq!(p("read", &["--", "claude"]), Ok((What::Read { at: at(None, "claude") }, false)));
        for t in ["0", "x", "-3"] {
            assert_eq!(p("wait", &["claude", "--timeout", t]), Err("--timeout 后面要写秒数，最少 1".into()), "{t}");
        }
        for verb in ["wait", "read"] {
            assert_eq!(p(verb, &[]), Err("要写 app".into()));
            assert_eq!(p(verb, &["claude", "grok"]), Err("多写了：grok".into()));
            assert_eq!(p(verb, &["claude", "--hold", "3"]), Err("不认识的选项：--hold".into()));
            assert_eq!(p(verb, &["claude", "--chat", "c"]), Err("不认识的选项：--chat".into()));
            assert_eq!(p(verb, &["mac/"]), Err("要写成 [<设备>/]<app>，app 写名字或编号".into()));
        }
        assert_eq!(p("read", &["claude", "--timeout", "3"]), Err("不认识的选项：--timeout".into()));
    }

    #[test]
    fn clear_and_key_forms() {
        assert_eq!(p("clear", &["claude", "--chat", "周报"]), Ok((What::Clear { at: at(None, "claude"), chat: "周报".into() }, false)));
        assert_eq!(
            p("key", &["mac-b/claude", "--chat", "c", "delete, enter", "--json"]),
            Ok((What::Key { at: at(Some("mac-b"), "claude"), chat: "c".into(), hold: None, keys: vec!["delete".into(), "enter".into()] }, true))
        );
        // The names and how many are the service's to check.
        assert_eq!(
            p("key", &["claude", "--chat", "c", "--hold", "2", "enter"]),
            Ok((What::Key { at: at(None, "claude"), chat: "c".into(), hold: Some(2), keys: vec!["enter".into()] }, false))
        );
        assert_eq!(p("key", &["claude", "--chat", "c", "--hold", "601", "enter"]), Err("--hold 后面要写秒数，1 到 600".into()));
        assert_eq!(
            p("key", &["--json", "claude", "--chat", "c", "--", "tab"]),
            Ok((What::Key { at: at(None, "claude"), chat: "c".into(), hold: None, keys: vec!["tab".into()] }, true))
        );
    }

    #[test]
    fn clear_and_key_refuse_what_they_cannot_do() {
        for (verb, args, said) in [
            ("clear", &[][..], "要写 app"),
            ("clear", &["claude"], "要写 --chat 对话名"),
            ("clear", &["claude", "--chat"], "--chat 后面要写对话名"),
            ("clear", &["claude", "--chat", ""], "--chat 后面要写对话名"),
            ("clear", &["claude", "--chat", "--json"], "--chat 后面要写对话名"),
            ("clear", &["claude", "--chat", "c", "grok"], "多写了：grok"),
            ("clear", &["mac/", "--chat", "c"], "要写成 [<设备>/]<app>，app 写名字或编号"),
            ("clear", &["claude", "--chat", "c", "--hold", "3"], "不认识的选项：--hold"),
            ("key", &[], "要写 app"),
            ("key", &["claude", "delete"], "要写 --chat 对话名"),
            ("key", &["claude", "--chat", "", "delete"], "--chat 后面要写对话名"),
            ("key", &["claude", "--chat", "c"], "要写要按的键"),
            ("key", &["claude", "--chat", "c", "delete", "enter"], "多写了：enter"),
            ("key", &["claude", "--chat", "c", "delete,,enter"], "键之间用逗号隔开，不能有空的"),
            ("key", &["claude", "--chat", "c", "delete, "], "键之间用逗号隔开，不能有空的"),
            ("key", &["claude", "--chat", "c", ""], "键之间用逗号隔开，不能有空的"),
            ("key", &["/claude", "--chat", "c", "esc"], "要写成 [<设备>/]<app>，app 写名字或编号"),
        ] {
            assert_eq!(p(verb, args), Err(said.into()), "{verb} {args:?}");
        }
    }

    #[test]
    fn what_clear_and_key_print() {
        assert_eq!(printed("clear", &json!({"ok": true, "already": true})), "输入框本来就是空的\n");
        assert_eq!(printed("clear", &json!({"ok": true, "already": false, "chars": 8})), "清掉了 8 个字\n");
        assert_eq!(printed("key", &json!({"ok": true, "keysPressed": 2, "boxChars": 11, "boxMine": true})), "按了 2 个键，输入框里还有 11 个字\n");
        assert_eq!(printed("key", &json!({"ok": true, "keysPressed": 1, "sent": true, "title": "周报"})), "按了 1 个键，发出去了，对话「周报」\n");
        assert_eq!(printed("key", &json!({"ok": true, "keysPressed": 1, "boxChars": 3, "boxMine": false})), "按了 1 个键，输入框里有 3 个字，不算你留下的\n");
        assert_eq!(printed("key", &json!({"ok": true, "keysPressed": 1, "boxChars": 0, "boxChanged": true})), "按了 1 个键，输入框空了。按 Esc 后框里的字变了\n");
    }

    #[test]
    fn asked_finds_its_commands_and_json() {
        let a = |v: &[&str]| asked(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&["app", "send", "x", "--json"]), Some(true));
        assert_eq!(a(&["app", "clear", "x", "--json"]), Some(true));
        assert_eq!(a(&["app", "key", "x", "--json"]), Some(true));
        assert_eq!(a(&["app", "ls"]), Some(false));
        assert_eq!(a(&["app", "send", "x", "--", "--json"]), Some(false));
        assert_eq!(a(&["app", "frob", "--json"]), None);
        assert_eq!(a(&["app"]), None);
        assert_eq!(a(&["term", "ls", "--json"]), None);
    }

    #[test]
    fn the_exit_code_is_the_answers() {
        for (r, code) in [
            (json!({"ok": true, "code": 0}), 0),
            (json!({"ok": true}), 0),
            (json!({"ok": false, "code": 11}), 11),
            (json!({"ok": false, "code": 4}), 4),
            (json!({"ok": false, "code": 16}), 16),
            (json!({"ok": false}), 3),
            (json!({"ok": false, "code": "11"}), 3),
            (json!({"ok": false, "code": 0}), 3),
            (json!({"ok": false, "code": 300}), 3),
            (json!({"ok": false, "code": -1}), 3),
        ] {
            assert_eq!(code_of(&r), code, "{r}");
        }
    }

    #[test]
    fn a_failure_says_its_detail_with_the_device_in_front() {
        assert_eq!(said(&json!({"ok": false, "code": 11, "detail": "上一句还没取走"})), "上一句还没取走");
        assert_eq!(said(&json!({"ok": false, "code": 11, "detail": "上一句\u{1b}[31m还没\n取走", "device_name": "Mac\tB"})), "MacB：上一句[31m还没取走");
        assert_eq!(said(&json!({"ok": false, "error": "unknown cmd"})), "本机的 rApp 服务版本旧，重开 rApp 再试");
        assert_eq!(said(&json!({"ok": false, "error": "bad token"})), crate::NOT_RUNNING);
        assert_eq!(said(&json!({"ok": false, "error": "odd\u{7}"})), "没有成功：odd");
        assert_eq!(said(&json!({"ok": false})), "没有成功");
    }

    #[test]
    fn no_answer_is_unsure_for_what_may_have_been_done() {
        assert_eq!(unanswered("send", &json!({})), json!({"ok": false, "error": "unsure", "code": 4, "detail": "不知道发出去没有，先去 app 里看一眼，别直接重发"}));
        assert_eq!(unanswered("read", &json!({})), json!({"ok": false, "error": "unsure", "code": 4, "detail": "不知道取到没有，再取一次"}));
        assert_eq!(unanswered("clear", &json!({})), json!({"ok": false, "error": "unsure", "code": 4, "detail": "不知道清掉没有，用同样的参数再清一次"}));
        assert_eq!(unanswered("key", &json!({"keys": ["delete", "enter"]})), unanswered("send", &json!({})));
        let not_known = json!({"ok": false, "error": "unsure", "code": 3, "detail": "没等到回话，不知道按了没有，先 rapp app ls 看看再说"});
        assert_eq!(unanswered("key", &json!({"keys": ["delete", "esc"]})), not_known);
        for verb in ["ls", "wait"] {
            assert_eq!(unanswered(verb, &json!({})), json!({"ok": false, "error": "busy", "code": 3, "detail": "rApp 服务没有回话，过一会儿再试"}));
        }
        assert_eq!(gone(), json!({"ok": false, "error": "not_running", "code": 3, "detail": crate::NOT_RUNNING}));
    }

    #[test]
    fn the_list_is_a_line_for_each_app() {
        let r = json!({"ok": true, "apps": [
            {"id": "claude-desktop", "name": "Claude", "running": true, "chat": "周报", "minimized": true, "busy": false, "confirmEach": false},
            {"id": "grok-bot", "name": "Grok\u{1b}Bot", "running": false, "chat": null, "busy": true, "confirmEach": true},
            {"id": "x"},
        ]});
        assert_eq!(
            table(&r),
            "claude-desktop\tClaude\t在运行\t周报\t最小化了\ngrok-bot\tGrokBot\t没打开\t-\t在忙、每句都要东家点头\nx\t-\t-\t-\t-\n"
        );
        assert_eq!(table(&json!({"ok": true, "apps": []})), "");
    }

    #[test]
    fn what_a_success_prints() {
        assert_eq!(printed("send", &json!({"ok": true, "title": "周\n报"})), "发出去了，对话「周报」\n");
        assert_eq!(printed("wait", &json!({"ok": true, "state": "done"})), "说完了\n");
        assert_eq!(printed("wait", &json!({"ok": true, "state": "received"})), "有新回复了\n");
        assert_eq!(printed("wait", &json!({"ok": true, "state": "odd\u{7}"})), "odd\n");
        // Each line as it is, without what could move the cursor.
        assert_eq!(printed("read", &json!({"ok": true, "reply": "第一行\n\n\u{1b}[2J第三行\r\n末尾\n"})), "第一行\n\n[2J第三行\n末尾\n");
        assert_eq!(printed("read", &json!({"ok": true, "reply": "", "repeat": true})), "");
    }

    /// A reply given again says so on stderr, before the reply; nothing else does.
    #[test]
    fn a_reply_given_again_says_so_first() {
        assert_eq!(noted("read", &json!({"ok": true, "reply": "x", "repeat": true})), Some("这是上一次取过的回复"));
        assert_eq!(noted("read", &json!({"ok": true, "reply": "x"})), None);
        assert_eq!(noted("read", &json!({"ok": true, "reply": "x", "repeat": "true"})), None);
        assert_eq!(noted("send", &json!({"ok": true, "title": "t", "repeat": true})), None);
        assert_eq!(printed("ls", &json!({"ok": true, "apps": [{"id": "a", "name": "A", "running": true, "chat": "c"}]})), "a\tA\t在运行\tc\t-\n");
    }

    #[test]
    fn a_wait_asks_twenty_seconds_at_a_time_and_no_longer_than_is_left() {
        assert_eq!(segment(Duration::from_secs(600)), 20);
        assert_eq!(segment(Duration::from_secs(20)), 20);
        assert_eq!(segment(Duration::from_secs(5)), 5);
        assert_eq!(segment(Duration::from_millis(4200)), 5);
        assert_eq!(segment(Duration::from_millis(300)), 1);
    }

    #[test]
    fn the_service_has_long_enough() {
        assert_eq!(patience(&What::Ls { device: None }), Duration::from_secs(230));
        assert_eq!(patience(&What::Read { at: at(None, "c") }), Duration::from_secs(230));
        assert_eq!(patience(&What::Wait { at: at(None, "c"), timeout: 600 }), Duration::from_secs(230));
        assert_eq!(patience(&send(at(None, "c"), "c", None, "x")), Duration::from_secs(330));
        assert_eq!(patience(&send(at(None, "c"), "c", Some(600), "x")), Duration::from_secs(830));
        assert_eq!(patience(&What::Clear { at: at(None, "c"), chat: "c".into() }), Duration::from_secs(230));
        assert_eq!(patience(&What::Key { at: at(None, "c"), chat: "c".into(), hold: None, keys: vec!["enter".into()] }), Duration::from_secs(330));
        assert_eq!(patience(&What::Key { at: at(None, "c"), chat: "c".into(), hold: Some(2), keys: vec!["enter".into()] }), Duration::from_secs(232));
    }
}
