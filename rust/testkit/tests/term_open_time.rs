#![cfg(target_os = "macos")]
//! SF-261213-33: a new text terminal on another device, across the hub. The device is a fake remote: the real service
//! and `rapp-term` with the test's own launcher (no Terminal.app), so its steps are rApp's own and not the terminal
//! app's. One given up is ended, and leaves no terminal there; how long each step takes is measured by the ignored
//! test:
//!
//! ```text
//! cargo test -p rapp-testkit --test term_open_time -- --ignored --nocapture
//! ```

mod common;

use common::term_rig::Rig;
use common::window::{Windows, LONG};
use common::{a_addr, Hub, PASSWORD};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

fn ms(since: Instant) -> u64 {
    since.elapsed().as_millis() as u64
}

/// A hub with the rig's device added, and how long that took until its terminal list came (连设备).
async fn hub_on(rig: &Rig, home: &Path) -> (Hub, u64) {
    let t = Instant::now();
    let mut hub = Hub::start(home, rig.bins());
    let at = format!("{}@{}", rig.id, a_addr(&rig.svc));
    let r = hub.call(json!({"cmd":"add_host","id":at,"password":PASSWORD,"req":1})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    let r = hub.call(json!({"cmd":"terms","id":rig.id,"req":2})).await;
    assert_eq!(r["event"], "terms", "{r}");
    (hub, ms(t))
}

/// The device's live text terminals, as the hub lists them.
async fn listed(hub: &mut Hub, id: &str, req: u64) -> Vec<String> {
    let r = hub.call(json!({"cmd":"terms","id":id,"req":req})).await;
    r["terms"].as_array().into_iter().flatten().filter_map(|t| t["id"].as_str().map(String::from)).collect()
}

/// How long until `term`'s screen shows its shell's prompt (`$ `, as the rig's shells have it), read as `rapp term read`
/// reads it there.
async fn prompt_after(rig: &Rig, term: &str) -> u64 {
    let t = Instant::now();
    loop {
        let r = rig.rapp(None, &["read", term]).await;
        // The screen as read has no trailing blanks: the prompt is a line of `$`.
        if r.code == 0 && r.out.lines().any(|l| l.trim_end() == "$") {
            return ms(t);
        }
        assert!(t.elapsed() < LONG, "no prompt in {term}: {r:?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// A new terminal whose 新建 was given up in the app is ended there when it comes (the app sends `end_term`): it is
/// no longer listed and its `run` has gone, so nothing is left that nobody asked for.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_terminal_given_up_is_ended_and_leaves_none() {
    let rig = Rig::start_on(Windows::new()).await;
    let home = tempfile::tempdir().unwrap();
    let (mut hub, _) = hub_on(&rig, home.path()).await;
    let before = listed(&mut hub, &rig.id, 3).await;
    let r = hub.call(json!({"cmd":"open_term","id":rig.id,"app":"Terminal","req":4})).await;
    assert_eq!(r["event"], "term_created", "{r}");
    let term = r["term"].as_str().unwrap().to_string();
    assert!(listed(&mut hub, &rig.id, 5).await.contains(&term));
    let r = hub.call(json!({"cmd":"end_term","id":rig.id,"term":term,"req":6})).await;
    assert_eq!(r["event"], "term_ended", "{r}");
    let t = Instant::now();
    let mut req = 7;
    loop {
        let now = listed(&mut hub, &rig.id, req).await;
        if !now.contains(&term) {
            assert_eq!(now, before);
            break;
        }
        assert!(t.elapsed() < LONG, "still there: {now:?}");
        req += 1;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    hub.finish().await;
}

/// The steps of a new terminal, five times after one to warm up: 连设备 (the hub reaching the device and its list),
/// 看屏幕 (system dialogs looked at first), 开终端 app / 跑脚本 (the launcher), 等 run (its `run` showing itself), the
/// whole `open_term` across the hub, then the first screen with the shell's prompt. Median and longest, in ms.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "measures; see the top of the file"]
async fn new_terminal_steps() {
    let rig = Rig::start_on(Windows::new()).await;
    let mut rows: Vec<[u64; 7]> = Vec::new();
    for round in 0..6 {
        let home = tempfile::tempdir().unwrap();
        let (mut hub, connect) = hub_on(&rig, home.path()).await;
        let t = Instant::now();
        let r = hub.call(json!({"cmd":"open_term","id":rig.id,"app":"Terminal","req":10})).await;
        let open = ms(t);
        assert_eq!(r["event"], "term_created", "{r}");
        let took: &Value = &r["took"];
        let term = r["term"].as_str().unwrap().to_string();
        let prompt = prompt_after(&rig, &term).await;
        let step = |k: &str| took[k].as_u64().unwrap_or(0);
        if round > 0 {
            rows.push([connect, step("look"), step("launch"), step("run"), step("all"), open, prompt]);
        }
        let _ = hub.call(json!({"cmd":"end_term","id":rig.id,"term":term,"req":11})).await;
        hub.finish().await;
    }
    let names = ["连设备", "看屏幕上的框", "开终端 app/跑脚本", "等 run 起来", "设备上合计", "open_term 全程", "之后到出 shell 提示符"];
    for (i, name) in names.iter().enumerate() {
        let mut v: Vec<u64> = rows.iter().map(|r| r[i]).collect();
        v.sort_unstable();
        println!("{name}: median {} ms, max {} ms, all {v:?}", v[v.len() / 2], v[v.len() - 1]);
    }
}
