#![cfg(target_os = "macos")]
//! `rapp app ls|send|wait|read|clear|key` as a program in a terminal runs them (plan 2026-12-13-rapp-app-commands-b-commands, Task 6): the
//! real `rapp-cli`, service and `rapp-term` with its cards, and the fake `rapp-host`, whose `app` answers as a working one
//! does and keeps each request in `app.log`. The owner answers a card from another device, as the phone does.

mod common;

use common::term_rig::{Ran, Rig};
use common::window::{Windows, ID, LONG};
use common::*;
use serde_json::{json, Value};
use std::process::Stdio;

/// What is sent: two lines, which the reply has back after `回复：`.
const SECRET: &str = "zq-第一行\nzq-第二行";
const CHAT: &str = "rapp-test";

/// A device whose terminals put up cards.
async fn rig() -> Rig {
    let windows = Windows::new();
    std::fs::write(windows.root.join("gated"), "").unwrap();
    Rig::start_on(windows).await
}

/// `rapp app <args>`, run in the terminal `me` or in none of rApp's.
async fn app(r: &Rig, me: Option<&str>, args: &[&str]) -> Ran {
    let mut c = tokio::process::Command::new(cli_bin());
    c.arg("app").args(args).env("RAPP_LOCAL", r.home()).env_remove("RAPP_TERM").current_dir(&r.root);
    c.envs(me.map(|id| ("RAPP_TERM", id))).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let o = tokio::time::timeout(LONG * 4, c.output()).await.expect("it ends").unwrap();
    let text = |b| String::from_utf8(b).unwrap();
    Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) }
}

/// The requests `rapp-host app` had, oldest first.
fn asked(r: &Rig) -> Vec<Value> {
    let text = std::fs::read_to_string(r.bins().join("app.log")).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn verbs(r: &Rig) -> Vec<String> {
    asked(r).iter().map(|v| v["verb"].as_str().unwrap().to_string()).collect()
}

/// The owner presses `key` on the card for `text` on the terminal `me`, from another device, as the phone does.
async fn answer(r: &Rig, me: &str, key: &str, text: &str) {
    let ls = r.rapp(None, &["ls", "--json"]).await;
    let v: Value = serde_json::from_str(&ls.out).unwrap();
    let row = v["terms"].as_array().unwrap().iter().find(|t| t["id"] == me).cloned().unwrap();
    assert_eq!(row["ps"]["ask"]["text"], text, "{row}");
    let ep = b_endpoint();
    let (conn, auth) = direct(&ep, a_addr(&r.svc), json!({"op": "auth", "password": PASSWORD, "name": "phone-b"})).await;
    assert_eq!(auth["ok"], true, "{auth}");
    let ans = req(&conn, json!({"op": "reply_term", "term": me, "seq": row["ps"]["seq"], "keys": [key]})).await;
    assert_eq!(ans["ok"], true, "{ans}");
}

fn one(ran: &Ran) -> Value {
    assert!(ran.err.is_empty() && ran.out.lines().count() == 1, "{ran:?}");
    serde_json::from_str(&ran.out).unwrap()
}

#[tokio::test]
async fn ls_and_what_is_refused_before_anybody_is_asked() {
    let r = rig().await;
    let ls = app(&r, None, &["ls"]).await;
    assert_eq!((ls.code, &*ls.err), (0, ""), "{ls:?}");
    assert_eq!(
        ls.out,
        format!("claude-desktop\tClaude\t在运行\t{CHAT}\t-\nantigravity-app\tAntigravity\t在运行\t{CHAT}\t-\ngrok-bot\tGrok Bot\t在运行\t{CHAT}\t每句都要东家点头\n")
    );
    let v = one(&app(&r, None, &["ls", ID, "--json"]).await);
    assert_eq!((&v["ok"], &v["code"], &v["device"], v["apps"].as_array().map(Vec::len)), (&json!(true), &json!(0), &json!(ID), Some(3)), "{v}");

    // Not in a terminal of rApp's: nobody is asked, and nothing goes.
    let no = "要在 rApp 的终端里运行这个命令";
    let sent = app(&r, None, &["send", "claude", "--chat", CHAT, "--", SECRET]).await;
    assert_eq!((sent.code, &*sent.out, &*sent.err), (5, "", &*format!("{no}\n")), "{sent:?}");
    for args in [&["send", "claude", "--chat", CHAT, "--json", "--", SECRET][..], &["wait", "claude", "--json"], &["read", "claude", "--json"]] {
        let ran = app(&r, None, args).await;
        assert_eq!((ran.code, one(&ran)), (5, json!({"ok": false, "error": "no_caller", "code": 5, "detail": no})), "{args:?}");
    }
    // Written wrong: 2, and what is wrong.
    let bad = app(&r, None, &["send", "claude", "hi"]).await;
    assert_eq!((bad.code, &*bad.out, &*bad.err), (2, "", "要写 --chat 对话名\n"), "{bad:?}");
    let bad = app(&r, None, &["send", "claude", "--json", "hi"]).await;
    assert_eq!((bad.code, one(&bad)), (2, json!({"ok": false, "error": "usage", "code": 2, "detail": "要写 --chat 对话名"})));
    assert_eq!(verbs(&r), ["ls", "ls"]);
}

#[tokio::test]
async fn an_allowed_send_is_waited_for_and_read() {
    let r = rig().await;
    let a = r.open(None, &["--name", "a"]).await;
    let send = ["send", "claude", "--chat", CHAT, "--hold", "2", "--", SECRET];
    let waits = app(&r, Some(&a), &send).await;
    assert_eq!((waits.code, &*waits.out, &*waits.err), (7, "还在等东家点头，用同样的参数再运行一次接着等\n", ""), "{waits:?}");
    assert_eq!(verbs(&r), ["ls"]);
    answer(&r, &a, "Rapp-Allow-Once", SECRET).await;
    let sent = app(&r, Some(&a), &send).await;
    assert_eq!((sent.code, &*sent.out, &*sent.err), (0, &*format!("发出去了，对话「{CHAT}」\n"), ""), "{sent:?}");
    assert_eq!(verbs(&r), ["ls", "ls", "send"]);
    assert_eq!(asked(&r)[2], json!({"verb": "send", "app": "claude-desktop", "text": SECRET, "chat": CHAT}));

    // Another before the reply is taken: the owner says yes, and it does not go.
    let other = ["send", "Claude", "--chat", CHAT, "--hold", "2", "zq-又一句"];
    assert_eq!(app(&r, Some(&a), &other).await.code, 7);
    answer(&r, &a, "Rapp-Allow-Once", "zq-又一句").await;
    let busy = app(&r, Some(&a), &other).await;
    assert_eq!((busy.code, &*busy.out, &*busy.err), (11, "", "上一句还没取走\n"), "{busy:?}");
    assert_eq!(verbs(&r).iter().filter(|v| *v == "send").count(), 1);

    // A wait that is not over is asked again, no longer than is left, until the time is up.
    std::fs::write(r.bins().join("app-wait.json"), json!({"ok": false, "error": "timeout", "detail": "zq-还没说完"}).to_string()).unwrap();
    std::fs::write(r.bins().join("app-wait.code"), "16").unwrap();
    let n = asked(&r).len();
    let late = app(&r, Some(&a), &["wait", "claude", "--timeout", "3"]).await;
    assert_eq!((late.code, &*late.out, &*late.err), (16, "", "zq-还没说完\n"), "{late:?}");
    let rounds: Vec<Value> = asked(&r)[n..].iter().filter(|v| v["verb"] == "wait").cloned().collect();
    assert!(rounds.len() >= 2, "{rounds:?}");
    assert!(rounds.iter().all(|w| w["seconds"].as_f64().is_some_and(|s| (1.0..=3.0).contains(&s))), "{rounds:?}");
    for f in ["app-wait.json", "app-wait.code"] {
        std::fs::remove_file(r.bins().join(f)).unwrap();
    }
    let done = app(&r, Some(&a), &["wait", "claude"]).await;
    assert_eq!((done.code, &*done.out, &*done.err), (0, "说完了\n", ""), "{done:?}");
    assert_eq!(asked(&r).last().unwrap()["seconds"], 20.0);

    let read = app(&r, Some(&a), &["read", "claude"]).await;
    assert_eq!((read.code, &*read.out, &*read.err), (0, "回复：zq-第一行\nzq-第二行\n", ""), "{read:?}");
    // Asked again, the service gives the same reply once more and says so; the app is not asked.
    let reads = verbs(&r).iter().filter(|v| *v == "read").count();
    let again = app(&r, Some(&a), &["read", "claude", "--json"]).await;
    let v = one(&again);
    assert_eq!((again.code, &v["reply"], &v["repeat"], &v["code"]), (0, &json!("回复：zq-第一行\nzq-第二行"), &json!(true), &json!(0)), "{v}");
    assert_eq!(verbs(&r).iter().filter(|v| *v == "read").count(), reads);
    // One nothing was sent to has nothing to wait for or read.
    for verb in ["wait", "read"] {
        let none = app(&r, Some(&a), &[verb, "antigravity"]).await;
        assert_eq!((none.code, &*none.out, &*none.err), (14, "", "还没发过话\n"), "{none:?}");
    }
}

#[tokio::test]
async fn a_send_the_owner_says_no_to_does_not_go() {
    let r = rig().await;
    let a = r.open(None, &["--name", "a"]).await;
    let send = ["send", "claude", "--chat", CHAT, "--hold", "2", SECRET];
    assert_eq!(app(&r, Some(&a), &send).await.code, 7);
    answer(&r, &a, "Rapp-Deny", SECRET).await;
    let no = app(&r, Some(&a), &send).await;
    assert_eq!((no.code, &*no.out, &*no.err), (6, "东家没同意，这句话没发\n", ""), "{no:?}");
    assert_eq!(verbs(&r), ["ls", "ls"]);
}

/// `clear` and `key` (plan 2026-12-13-rapp-app-keys, Task 7): only from a terminal of rApp's; keys the service will not press are
/// 2; an enter is a send of what the box holds, asked of the owner with it, and its reply is waited for and read as one.
#[tokio::test]
async fn clear_and_keys_through_the_service() {
    let r = rig().await;
    let no = "要在 rApp 的终端里运行这个命令";
    for args in [&["clear", "claude", "--chat", CHAT][..], &["key", "claude", "--chat", CHAT, "delete"]] {
        let ran = app(&r, None, args).await;
        assert_eq!((ran.code, &*ran.out, &*ran.err), (5, "", &*format!("{no}\n")), "{ran:?}");
        let mut json = args.to_vec();
        json.push("--json");
        let ran = app(&r, None, &json).await;
        assert_eq!((ran.code, one(&ran)), (5, json!({"ok": false, "error": "no_caller", "code": 5, "detail": no})), "{args:?}");
    }
    assert!(asked(&r).is_empty(), "{:?}", asked(&r));

    let a = r.open(None, &["--name", "a"]).await;
    let clear = app(&r, Some(&a), &["clear", "claude", "--chat", CHAT]).await;
    assert_eq!((clear.code, &*clear.out, &*clear.err), (0, "输入框本来就是空的\n", ""), "{clear:?}");
    let delete = app(&r, Some(&a), &["key", "claude", "--chat", CHAT, "delete"]).await;
    assert_eq!((delete.code, &*delete.out, &*delete.err), (0, "按了 1 个键，输入框空了\n", ""), "{delete:?}");
    let tab = app(&r, Some(&a), &["key", "claude", "--chat", CHAT, "tab"]).await;
    assert_eq!((tab.code, &*tab.out, &*tab.err), (2, "", "只能按 delete、enter、esc\n"), "{tab:?}");
    assert_eq!(verbs(&r), ["ls", "clear", "ls", "key"]);

    // An enter: the box is read and the owner asked with what it holds; once they say yes it is pressed, and it is a send.
    let enter = ["key", "claude", "--chat", CHAT, "enter"];
    let waits = app(&r, Some(&a), &enter).await;
    assert_eq!((waits.code, &*waits.out, &*waits.err), (7, "还在等东家点头，用同样的参数再运行一次接着等\n", ""), "{waits:?}");
    answer(&r, &a, "Rapp-Allow-Once", "zq-留下的字").await;
    let sent = app(&r, Some(&a), &enter).await;
    assert_eq!((sent.code, &*sent.out, &*sent.err), (0, &*format!("按了 1 个键，发出去了，对话「{CHAT}」\n"), ""), "{sent:?}");
    assert_eq!(
        asked(&r).last().unwrap(),
        &json!({"verb": "key", "app": "claude-desktop", "chat": CHAT, "keys": ["enter"], "expect": "zq-留下的字"})
    );
    assert_eq!(verbs(&r).iter().filter(|v| *v == "key").count(), 2);

    // Until its reply is taken nothing more goes: the owner says yes to another, and it does not go.
    let other = ["send", "claude", "--chat", CHAT, "--hold", "2", "zq-又一句"];
    assert_eq!(app(&r, Some(&a), &other).await.code, 7);
    answer(&r, &a, "Rapp-Allow-Once", "zq-又一句").await;
    let busy = app(&r, Some(&a), &other).await;
    assert_eq!((busy.code, &*busy.out, &*busy.err), (11, "", "上一句还没取走\n"), "{busy:?}");
    assert!(!verbs(&r).iter().any(|v| v == "send"));
    let read = app(&r, Some(&a), &["read", "claude"]).await;
    assert_eq!((read.code, &*read.out, &*read.err), (0, "回复：zq-留下的字\n", ""), "{read:?}");
}
