#![cfg(any(target_os = "macos", target_os = "linux"))]
//! `rapp term` on another device (spec 2026-12-07-rapp-term-commands §9, part 2): A and B, each with a service, a `rapp-term` and
//! windows of its own (`common/term_rig.rs`). A knows B as `mini`.

mod common;

use common::devices::{fake_device_with, knows, lists};
use common::term_rig::{opened_on, Rig};
use common::window::{script, Windows, ID, LONG};
use common::{a_addr, cli_bin, ipc_once, log_events, wait_log, wait_status, Ipc, LanGate, RelayRig};
use rapp_net::line::{err, write_json};
use rapp_wire::Key;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// B's id; A's is `ID`.
const B: &str = "234567891";

/// The device `id` with `more` in its `service.json`; with a `relay` there, once it is connected to it.
async fn device(id: &str, more: &Value) -> Rig {
    let r = Rig::start_on(Windows::of(id, more)).await;
    if more["relay"].is_string() {
        wait_status(&mut Ipc::open(&r.svc, &r.home()).await, |s| s["relay"] == "connected").await;
    }
    r
}

/// A and B with a direct way between them.
async fn pair() -> (Rig, Rig) {
    let key = Key::new_local();
    let more = json!({"key": key.to_string()});
    let (a, b) = (device(ID, &more).await, device(B, &more).await);
    knows(&a.home(), &b.svc, B, &key, &[a_addr(&b.svc).to_string()]).await;
    (a, b)
}

/// A and B that reach each other through `relay` only.
async fn relayed(relay: &RelayRig) -> (Rig, Rig) {
    let more = json!({"relay": relay.addr, "key": relay.key.to_string()});
    let (a, b) = (device(ID, &more).await, device(B, &more).await);
    knows(&a.home(), &b.svc, B, &relay.key, &[]).await;
    (a, b)
}

/// The id of the terminal `w` on B, a zsh in its root, that A's `me` opened.
async fn open_w(a: &Rig, me: &str, b: &Rig) -> String {
    let there = b.root.to_str().unwrap();
    opened_on(B, &a.ok(Some(me), &["open", "--on", "mini", "--name", "w", "--cwd", there, "--", "zsh"]).await)
}

/// Waits for `r` to have no terminal. While the last one ends, `ls` may say that one does not answer.
async fn until_none(r: &Rig) {
    let end = Instant::now() + LONG;
    loop {
        let ls = r.rapp(None, &["ls"]).await;
        if ls.code == 0 && ls.out.is_empty() && ls.err.is_empty() {
            return;
        }
        assert!(Instant::now() < end, "{ls:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// How often another device began to follow the terminal lists of `b`. The log has the same line twice in a row only once.
fn watches(b: &Rig) -> usize {
    log_events(&b.home()).iter().filter(|v| v["ev"] == "request" && v["op"] == "watch_terms").count()
}

/// Waits for one more than `n` of them: from then on a `wait` has found its terminal.
async fn until_watched(b: &Rig, n: usize) {
    let end = Instant::now() + LONG;
    while watches(b) <= n {
        assert!(Instant::now() < end, "no `wait` got as far as the lists");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// 1. Run in A's terminal itself.
#[tokio::test]
async fn open_on_another_device() {
    let (a, b) = pair().await;
    let me = a.open(None, &["--name", "a"]).await;
    let at = a.root.display();
    let line = format!("RAPP_LOCAL='{at}/l' '{}' term open --on mini -- zsh > '{at}/out'", cli_bin().display());
    let seq = a.ok(None, &["send", &me, &line]).await;
    assert_eq!(a.ok(None, &["wait", &me, "--after", seq.trim()]).await, "done\n");
    let w = b.row(&opened_on(B, &std::fs::read_to_string(a.root.join("out")).unwrap())).await;
    assert_eq!((&*w.state, &*w.fg), ("idle", "zsh"));
    assert_eq!(w.by, format!("{ID}/{me}(a)"));
    // Not the directory A's terminal is in.
    let home = rapp_net::config::user_home().unwrap();
    assert_eq!(Path::new(&w.cwd).canonicalize().unwrap(), home.canonicalize().unwrap());
    assert_eq!(a.ls_on("mini").await, [w]);
    assert_eq!((a.ls().await.len(), a.lines("launches").len()), (1, 1), "none on A");
    assert_eq!(b.lines("launches"), ["1"], "the app stays where it is");
}

/// 2, its first half.
#[tokio::test]
async fn the_whole_round() {
    let (a, b) = pair().await;
    let me = a.open(None, &["--name", "a"]).await;
    let w = format!("{B}/{}", open_w(&a, &me, &b).await);
    let seq = a.ok(Some(&me), &["send", &w, "echo ok-1"]).await;
    assert!(seq.trim().parse::<u64>().is_ok(), "{seq:?}");
    assert_eq!(a.ok(Some(&me), &["wait", &w, "--after", seq.trim()]).await, "done\n");
    let text = a.ok(Some(&me), &["read", &w]).await;
    // A line of its own: the command line has the words too.
    assert!(text.lines().any(|l| l == "ok-1"), "{text}");
    assert_eq!(a.ok(Some(&me), &["end", &w]).await, "");
    until_none(&b).await;
    let gone = a.rapp(Some(&me), &["wait", &w]).await;
    assert_eq!((gone.code, &*gone.out), (1, "gone\n"), "{gone:?}");
}

/// 2, its second half.
#[tokio::test]
async fn others_cannot_end_it() {
    let (a, b) = pair().await;
    let (me, other) = (a.open(None, &["--name", "a"]).await, a.open(None, &["--name", "b"]).await);
    let there = b.open(None, &["--name", "a"]).await;
    let w = open_w(&a, &me, &b).await;
    let far = format!("{B}/{w}");
    let before = b.row(&w).await;
    // One on B has the name of the one that may.
    b.refused(Some(&there), &["end", &w], 5).await;
    a.refused(Some(&other), &["end", &far], 5).await;
    a.refused(None, &["end", &far], 5).await;
    assert_eq!(b.row(&w).await, before);
    assert_eq!(a.ok(Some(&me), &["end", &far]).await, "");
    b.until_names(&["a"]).await;
}

#[tokio::test]
async fn the_reopened_parent_can() {
    let (a, b) = pair().await;
    let me = a.open(None, &["--name", "a"]).await;
    let w = open_w(&a, &me, &b).await;
    let far = format!("{B}/{w}");
    a.ok(None, &["send", &me, "exit"]).await;
    until_none(&a).await;
    // A process that still has the old id is in no terminal.
    a.refused(Some(&me), &["end", &far], 5).await;
    let again = a.open(None, &["--name", "a"]).await;
    assert_ne!(again, me);
    assert_eq!(b.row(&w).await.by, format!("{ID}/{me}(a)"));
    assert_eq!(a.ok(Some(&again), &["end", &far]).await, "");
    until_none(&b).await;
}

/// 3. The old device is the test's own, with the id `ID`; so B asks.
#[tokio::test]
async fn an_old_device_gets_no_terminal() {
    let key = Key::new_local();
    let asked = Arc::new(Mutex::new(Vec::<String>::new()));
    let (at, _ep) = fake_device_with(&key, {
        let asked = asked.clone();
        move |op, mut s, _| {
            let asked = asked.clone();
            Box::pin(async move {
                let op = op["op"].as_str().unwrap_or_default().to_string();
                // Older versions say the one or the other.
                let again = asked.lock().unwrap().contains(&op);
                asked.lock().unwrap().push(op);
                let _ = write_json(&mut s, &err(if again { "bad request" } else { "unknown op" })).await;
                let _ = s.shutdown().await;
            })
        }
    });
    let b = device(B, &json!({"key": key.to_string()})).await;
    lists(&b.home(), ID, &[at]);
    for _ in 0..2 {
        let said = b.refused(None, &["open", "--on", "mini", "--name", "w", "--cwd", "/", "--", "ls"], 3).await;
        assert_eq!(said, "mini：版本旧，不支持这条 rapp term 命令，什么都没做；先在那台设备上更新 rApp\n");
    }
    // A service asks other devices for more than that by itself.
    let asked: Vec<String> = asked.lock().unwrap().iter().filter(|o| ["term_cmd", "open_term"].contains(&o.as_str())).cloned().collect();
    assert_eq!(asked, ["term_cmd", "term_cmd"]);
    assert!(b.lines("launches").is_empty(), "nor is one opened here");
}

/// 2000 rows, 222 KB: straight, and through the relay.
#[tokio::test]
async fn a_long_page_comes_whole() {
    let relay = RelayRig::start().await;
    let straight = json!({"key": relay.key.to_string()});
    let on = json!({"relay": relay.addr, "key": relay.key.to_string()});
    let b = device(B, &on).await;
    // 75 columns of 80.
    let page: Vec<String> = (1..=2000).map(|n| format!("{n:04} {}", "长".repeat(35))).collect();
    std::fs::write(b.root.join("page"), page.join("\n") + "\n").unwrap();
    let w = b.open(None, &["--name", "w"]).await;
    let seq = b.ok(None, &["send", &w, "cat page"]).await;
    assert_eq!(b.ok(None, &["wait", &w, "--after", seq.trim()]).await, "done\n");
    for (more, lan) in [(&straight, vec![a_addr(&b.svc).to_string()]), (&on, vec![])] {
        let a = device(ID, more).await;
        knows(&a.home(), &b.svc, B, &relay.key, &lan).await;
        let text = a.ok(None, &["read", "mini/w", "--lines", "2000"]).await;
        assert!(text.len() > 200 << 10, "{lan:?}: {} bytes", text.len());
        let got: Vec<&str> = text.lines().skip_while(|l| *l != page[0]).take(page.len()).collect();
        assert!(got == page, "{lan:?}: {} rows, the last {:?}", got.len(), got.last());
        // Only a refusal is in the access record, with the way it came.
        a.refused(None, &["read", "mini/nobody"], 1).await;
    }
    wait_log(&b.home(), "request", |v| v["op"] == "term_cmd" && v["path"] == "relay").await;
    let ways: Vec<Value> = log_events(&b.home()).iter().filter(|v| v["op"] == "term_cmd").map(|v| v["path"].clone()).collect();
    assert_eq!(ways, ["lan", "relay"]);
}

/// B has the `open`, loses its connection to the relay and makes a new one at once: a second `open` would get there.
#[tokio::test]
async fn cut_off_after_open() {
    let relay = RelayRig::start().await;
    let (a, b) = relayed(&relay).await;
    // It is not done before the cut.
    let hold = b.root.join("no-prompt");
    std::fs::write(&hold, "").unwrap();
    b.shells_first(&format!("while [ -e '{}' ]; do sleep 0.1; done", hold.display()));
    let there = b.root.to_str().unwrap();
    let open = ["open", "--on", "mini", "--name", "w", "--cwd", there, "--", "touch", "ran"];
    let (r, ()) = tokio::join!(a.rapp(None, &open), async {
        b.until_lines("launches", 1).await;
        let r = ipc_once(&b.svc, &b.home(), json!({"cmd": "set_relay", "relay": relay.addr, "key": relay.key.to_string()})).await;
        assert_eq!(r["ok"], true, "{r}");
    });
    assert_eq!((r.code, &*r.out), (3, ""), "{r:?}");
    assert_eq!(r.err, format!("mini：没有等到回应，终端可能已经开了；先用 rapp term ls {B} 看，再决定要不要重开\n"));
    // Once B is through with it: a terminal takes a window.
    let traced = b.until_traced(1).await;
    assert_eq!((traced.len(), &traced[0]["op"]), (1, &json!("open")), "{traced:?}");
    assert_eq!(b.lines("launches").len(), 1);
}

/// First the relay is gone for a while; then for good; then the network, and nobody is told.
#[tokio::test]
async fn wait_outlives_a_cut() {
    let mut relay = RelayRig::start().await;
    let (a, b) = relayed(&relay).await;
    let hold = b.root.join("hold");
    script(&b.root.join("hold.sh"), "while [ -e hold ]; do sleep 0.1; done\n");
    let w = b.open(None, &["--name", "w"]).await;

    std::fs::write(&hold, "").unwrap();
    let sent = b.ok(None, &["send", &w, "/bin/bash hold.sh"]).await;
    let seq = sent.trim();
    let n = watches(&b);
    let wait = ["wait", "mini/w", "--after", seq];
    let (r, ()) = tokio::join!(a.rapp(None, &wait), async {
        until_watched(&b, n).await;
        relay.stop().await;
        // It stops while A cannot see it.
        std::fs::remove_file(&hold).unwrap();
        assert_eq!(b.ok(None, &["wait", &w, "--after", seq]).await, "done\n");
        relay.restart().await;
    });
    assert_eq!((r.code, &*r.out, &*r.err), (0, "done\n", ""));

    std::fs::write(&hold, "").unwrap();
    // From A: B's log has a line for it, without which the next `watch_terms` is the same line again and only counted.
    let sent = a.ok(None, &["send", "mini/w", "/bin/bash hold.sh"]).await;
    let seq = sent.trim();
    let gate = LanGate::start().await;
    let wait = ["wait", "mini/w", "--after", seq, "--timeout", "8"];
    let timeout = Duration::from_secs(8);
    for silent in [false, true] {
        if silent {
            gate.forward_to(a_addr(&b.svc));
            gate.open();
            lists(&a.home(), B, &[gate.addr()]);
            // The way is there before the time runs.
            assert_eq!(a.ls_on("mini").await.len(), 1);
        }
        let (n, began) = (watches(&b), Instant::now());
        let (r, ()) = tokio::join!(a.rapp(None, &wait), async {
            until_watched(&b, n).await;
            if silent {
                gate.close();
            } else {
                relay.stop().await;
            }
            assert!(began.elapsed() < timeout, "too slow to test anything: cut after {:?}", began.elapsed());
        });
        // Neither `gone` nor `working`: nobody knows.
        assert_eq!((r.code, &*r.out, &*r.err), (3, "", "mini：连不上，什么都没做\n"), "silent: {silent}");
        assert!(began.elapsed() >= timeout, "silent: {silent}: {:?}", began.elapsed());
    }
}

/// Session-history spec §5.4 and §7.1: what another device sends is recorded like what is sent here, a password is not. Only
/// B tells what it recorded, and the logs of neither have any of it.
#[tokio::test]
async fn what_another_device_sends_is_recorded_there_alone() {
    let (a, b) = pair().await;
    let me = a.open(None, &["--name", "a"]).await;
    let w = open_w(&a, &me, &b).await;
    let key = w.strip_prefix("term:pty:").unwrap();
    // The echo is off before it asks.
    script(
        &b.root.join("asks.sh"),
        "stty -echo\nprintf 'zqfirst'\nIFS= read -r x\nprintf '%s\\n' \"$x\" >> got\nstty echo\n\
         printf 'zqsecond'\nIFS= read -r x\nprintf '%s\\n' \"$x\" >> got\n",
    );
    // A key is taken in either case behind a device too.
    let far = format!("mini/{}", key.to_lowercase());
    let sent = a.ok(Some(&me), &["send", &far, "/bin/bash asks.sh"]).await;
    for (n, (asks, text)) in [("zqfirst", "zqhidden"), ("zqsecond", "zqspoken")].into_iter().enumerate() {
        let end = Instant::now() + LONG;
        while !a.ok(Some(&me), &["read", &far]).await.contains(asks) {
            assert!(Instant::now() < end, "never {asks}");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        a.ok(Some(&me), &["send", &far, text]).await;
        assert_eq!(b.until_lines("got", n + 1).await[n], text);
    }
    assert_eq!(a.ok(Some(&me), &["wait", &far, "--after", sent.trim()]).await, "done\n");
    assert_eq!(a.ok(Some(&me), &["end", &far]).await, "");
    until_none(&b).await;

    let shown = b.ok(None, &["show", key]).await;
    assert!(shown.contains(" in text zqspoken\n") && shown.contains(&format!("end ended {ID}/{me}(a)\n")), "{shown}");
    let timeline = b.home().join("term/hist").join(format!("{key}.jsonl"));
    assert!(!shown.contains("zqhidden") && !std::fs::read_to_string(&timeline).unwrap().contains("zqhidden"), "{shown}");

    for args in [&["hist", "mini"][..], &["show", &far], &["show", &format!("{B}/{w}")]] {
        let said = a.refused(Some(&me), args, 3).await;
        assert!(said.starts_with("mini：终端历史只能在它自己的设备上看"), "{said}");
    }
    for at in ["mini", B] {
        let r = a.rapp(Some(&me), &["restore", "--forget", &format!("{at}/{key}")]).await;
        assert!(r.code == 2 && r.out.is_empty(), "{r:?}");
    }
    // Without the device it is one of A's, which has none.
    assert_ne!(a.rapp(Some(&me), &["restore", "--forget", &w]).await.code, 0);
    assert!(timeline.exists() && b.ok(None, &["hist"]).await.starts_with(key));

    for r in [&a, &b] {
        let logs = format!("{:?}{:?}", r.trace(), log_events(&r.home()));
        assert!(!["zqhidden", "zqspoken", "zqfirst", "zqsecond", "asks.sh"].iter().any(|s| logs.contains(s)), "{logs}");
    }
}
