#![cfg(target_os = "macos")]
//! `rapp app ls|send|wait|read` against a real app, run by hand: the real `rapp-cli`, service and `rapp-term` with its cards on a
//! temp data dir, as in `app_cmds.rs`, but `rapp app` is answered by the real `rapp-host`, which works a real app on this Mac.
//! Every step prints its exit code and JSON.
//!
//! - `RAPP_REAL_HOST`: absolute path of a `rapp-host`; a debug one (`swift build`) when `RAPP_REAL_ACTIONS` is set, since a
//!   release build refuses `--actions` (SF-261213-08).
//! - `RAPP_REAL_ACTIONS`: `app_actions.json`; unset, the host's own `../Resources/app_actions.json`. The service passes no
//!   `--actions`, so its `rapp-host` here is a script that adds it to `app` and runs the real one; for any other command it
//!   runs the fake one, and nothing but `rapp app` reaches the real host.
//! - `RAPP_REAL_APP` (e.g. `grok`), `RAPP_REAL_CHAT` (e.g. `test`), `RAPP_REAL_TEXT`: what is sent, and where.
//!
//! ```sh
//! RAPP_REAL_HOST=… RAPP_REAL_ACTIONS=… RAPP_REAL_APP=grok RAPP_REAL_CHAT=test RAPP_REAL_TEXT='…' \
//!   cargo test -p rapp-testkit --test app_real -- --ignored --nocapture
//! ```

mod common;

use common::term_rig::{Ran, Rig};
use common::window::{script, Windows};
use common::*;
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

/// Long enough for a real app: a send may wait 90 s for it, a wait has its own 300.
const SLOW: Duration = Duration::from_secs(600);
/// How long the owner's card may hold a send.
const HOLD: &str = "300";

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
}

/// A device whose terminals put up cards, and whose `rapp app` is the real host's.
async fn rig() -> Rig {
    let windows = Windows::new();
    std::fs::write(windows.root.join("gated"), "").unwrap();
    let real = env("RAPP_REAL_HOST");
    assert!(Path::new(&real).is_file(), "no {real}");
    let actions = std::env::var("RAPP_REAL_ACTIONS").ok().filter(|a| !a.is_empty());
    if let Some(a) = &actions {
        assert!(Path::new(a).is_file(), "no {a}");
    }
    let host = windows.bins().join("rapp-host");
    let fake = std::fs::read_link(&host).unwrap();
    std::fs::remove_file(&host).unwrap();
    let more = actions.map(|a| format!(" --actions {}", quoted(&a))).unwrap_or_default();
    script(
        &host,
        &format!("#!/bin/sh\n[ \"$1\" = app ] && exec {} \"$@\"{more}\nexec {} \"$@\"\n", quoted(&real), quoted(&fake.to_string_lossy())),
    );
    Rig::start_on(windows).await
}

/// `s` as one word of sh.
fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// `rapp app <args>`, run in the terminal `me`, not yet waited for.
fn start(r: &Rig, me: &str, args: &[&str]) -> tokio::process::Child {
    let mut c = tokio::process::Command::new(cli_bin());
    c.arg("app").args(args).env("RAPP_LOCAL", r.home()).env("RAPP_TERM", me).current_dir(&r.root);
    c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    c.spawn().unwrap()
}

async fn ended(step: &str, child: tokio::process::Child) -> Ran {
    let o = tokio::time::timeout(SLOW, child.wait_with_output()).await.expect("it ends").unwrap();
    let text = |b| String::from_utf8(b).unwrap();
    let ran = Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) };
    println!("== {step}: exit {}\n{}{}", ran.code, ran.out, ran.err);
    ran
}

async fn app(r: &Rig, me: &str, step: &str, args: &[&str]) -> Ran {
    ended(step, start(r, me, args)).await
}

/// The owner presses `key` on the card for `text` on the terminal `me`, from another device, as the phone does: once it is up.
async fn answer(r: &Rig, me: &str, key: &str, text: &str) {
    let end = Instant::now() + Duration::from_secs(120);
    let row = loop {
        let ls = r.rapp(None, &["ls", "--json"]).await;
        let v: Value = serde_json::from_str(&ls.out).unwrap_or_default();
        let row = v["terms"].as_array().into_iter().flatten().find(|t| t["id"] == me).cloned();
        if let Some(row) = row.filter(|row| row["ps"]["ask"].is_object()) {
            break row;
        }
        assert!(Instant::now() < end, "no card on {me}: {ls:?}");
        tokio::time::sleep(Duration::from_millis(300)).await;
    };
    println!("== card: {}", row["ps"]["ask"]);
    assert_eq!(row["ps"]["ask"]["text"], text, "{row}");
    let ep = b_endpoint();
    let (conn, auth) = direct(&ep, a_addr(&r.svc), json!({"op": "auth", "password": PASSWORD, "name": "phone-b"})).await;
    assert_eq!(auth["ok"], true, "{auth}");
    let ans = req(&conn, json!({"op": "reply_term", "term": me, "seq": row["ps"]["seq"], "keys": [key]})).await;
    assert_eq!(ans["ok"], true, "{ans}");
}

/// Every line of the files under `dir`, by file.
fn files(dir: &Path) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            all.extend(files(&p));
        } else {
            all.push((p.display().to_string(), String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).into_owned()));
        }
    }
    all.sort();
    all
}

#[tokio::test]
#[ignore = "works a real app on this Mac: run by hand, see the top of the file"]
async fn a_real_app_is_sent_to_waited_for_and_read() {
    let (target, chat, text) = (env("RAPP_REAL_APP"), env("RAPP_REAL_CHAT"), env("RAPP_REAL_TEXT"));
    let second = format!("{text}（第二句，东家不同意）");
    let r = rig().await;
    let a = r.open(None, &["--name", "a"]).await;
    println!("== data dir {}, terminal {a}", r.root.display());

    let ls = app(&r, &a, "1 ls", &["ls", "--json"]).await;
    assert_eq!(ls.code, 0, "{ls:?}");

    let send = start(&r, &a, &["send", &target, "--chat", &chat, "--hold", HOLD, "--json", "--", &text]);
    answer(&r, &a, "Rapp-Allow-Once", &text).await;
    let sent = ended("2 send (allowed)", send).await;
    assert_eq!(sent.code, 0, "{sent:?}");

    let wait = app(&r, &a, "3 wait", &["wait", &target, "--timeout", "300", "--json"]).await;
    assert_eq!(wait.code, 0, "{wait:?}");

    let read = app(&r, &a, "4 read", &["read", &target, "--json"]).await;
    assert_eq!(read.code, 0, "{read:?}");
    let v: Value = serde_json::from_str(&read.out).unwrap();
    println!("== reply:\n{}", v["reply"].as_str().unwrap_or_default());

    let send = start(&r, &a, &["send", &target, "--chat", &chat, "--hold", HOLD, "--json", "--", &second]);
    answer(&r, &a, "Rapp-Deny", &second).await;
    let denied = ended("5 send (denied)", send).await;
    assert_eq!(denied.code, 6, "{denied:?}");

    println!("== 6 app-log");
    for (path, body) in files(&r.home().join("app-log")) {
        println!("-- {path}\n{body}");
    }
    let leaks: Vec<String> = files(&r.home().join("logs"))
        .into_iter()
        .filter(|(_, body)| [&text, &second].iter().any(|t| body.contains(t.as_str())))
        .map(|(path, _)| path)
        .collect();
    println!("== service log files with the texts: {leaks:?}");
    assert!(leaks.is_empty(), "{leaks:?}");
}
