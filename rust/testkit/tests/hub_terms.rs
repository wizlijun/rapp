//! rapp-hub's terminal sessions (spec §6): the commands, embedded opens only, and one watch stream per online
//! device, against a real service with the fake `rapp-term`.

mod common;

use common::*;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// `id@ip` for A: the only way to add a host.
fn at(a: &TestService) -> String {
    format!("{}@{}", a.id, a_addr(&a.svc))
}

/// Adds A's host to a fresh hub; returns the hub.
async fn hub_with_host(a: &TestService, home: &Path) -> Hub {
    let mut hub = Hub::start(home, a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    hub
}

/// A hub probing every 200 ms, with A's host added.
async fn presence_hub(a: &TestService, home: &Path) -> Hub {
    let mut hub = Hub::start_with_presence(home, a.bins.path(), Duration::from_millis(200));
    hub.send(json!({"cmd":"add_host","id":at(a),"password":PASSWORD,"req":1})).await;
    assert_eq!(reply(&mut hub, 1).await, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    hub
}

/// The next event `pred` accepts, within `WAIT` (presence events keep coming meanwhile).
async fn next_where(hub: &mut Hub, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = tokio::time::timeout_at(deadline, hub.next()).await.unwrap_or_else(|_| panic!("no {what} in time"));
        if pred(&r) {
            return r;
        }
    }
}

/// The event answering `req`, skipping the ones pushed meanwhile.
async fn reply(hub: &mut Hub, req: u64) -> Value {
    next_where(hub, "reply", |r| r["req"] == req).await
}

/// The next `terms` event a watch pushed (no `req`).
async fn pushed_terms(hub: &mut Hub) -> Value {
    next_where(hub, "pushed terms event", |r| {
        assert_ne!(r["event"], "error", "{r}");
        r["event"] == "terms" && r.get("req").is_none()
    })
    .await
}

/// Every event within `d`.
async fn events_for(hub: &mut Hub, d: Duration) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + d;
    let mut seen = Vec::new();
    while let Ok(r) = tokio::time::timeout_at(deadline, hub.next()).await {
        seen.push(r);
    }
    seen
}

fn term_log(bins: &Path) -> String {
    std::fs::read_to_string(bins.join("term.log")).unwrap_or_default()
}

#[tokio::test]
async fn terms_lists_a_hosts_terminal_sessions() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"terms","id":a.id,"req":2})).await;
    assert_eq!(
        (&r["event"], &r["id"], &r["path"], &r["req"]),
        (&json!("terms"), &json!(a.id), &json!("lan"), &json!(2))
    );
    assert_eq!(r["terms"][0]["id"], "term:pty:work", "{r}");
    let host = json!({"host":null,"launchers":["Terminal"],"shells":[{"name":"zsh","path":"/bin/zsh","default":true}]});
    assert_eq!(r["hosts"][0], host, "{r}");
    hub.finish().await;
}

#[tokio::test]
async fn terms_on_a_host_with_terminals_off_says_off() {
    let a = service().await;
    std::fs::write(a.home.path().join("term.json"), r#"{"allow":false}"#).unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"terms","id":a.id,"req":2})).await;
    assert_eq!(r, json!({"event":"terms","id":a.id,"off":true,"req":2}));
    hub.finish().await;
}

#[tokio::test]
async fn open_and_rename_go_through_the_hub() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let open = json!({"cmd":"open_term","id":a.id,"shell":"zsh","app":"Terminal","req":4});
    assert_eq!(hub.call(open).await, json!({"event":"term_created","id":a.id,"term":"term:pty:opened","req":4}));
    let rename = json!({"cmd":"rename_term","id":a.id,"term":"term:pty:k","name":"n","req":5});
    assert_eq!(hub.call(rename).await, json!({"event":"term_renamed","id":a.id,"term":"term:pty:k","req":5}));
    let end = json!({"cmd":"end_term","id":a.id,"term":"term:pty:k","req":6});
    assert_eq!(hub.call(end).await, json!({"event":"term_ended","id":a.id,"term":"term:pty:k","req":6}));
    let apps = json!({"cmd":"set_term_apps","id":a.id,"apps":[],"req":9});
    assert_eq!(hub.call(apps).await, json!({"event":"term_apps_set","id":a.id,"req":9}));
    let restore = json!({"cmd":"restore_terms","id":a.id,"keys":["k"],"app":"Terminal","req":7});
    assert_eq!(
        hub.call(restore).await,
        json!({"event":"terms_restored","id":a.id,"terms":["term:pty:r1","term:pty:r2"],"req":7})
    );
    let forget = json!({"cmd":"forget_terms","id":a.id,"keys":["k"],"req":8});
    assert_eq!(hub.call(forget).await, json!({"event":"terms_forgotten","id":a.id,"req":8}));
    let log = term_log(a.bins.path());
    assert!(log.contains(r#""shell":"zsh""#) && log.contains(r#""name":"n""#), "{log}");
    hub.finish().await;
}

#[tokio::test]
async fn inventory_goes_through_the_hub() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let park = json!({"cmd":"park_term","id":a.id,"term":"term:pty:k","req":2});
    assert_eq!(hub.call(park).await, json!({"event":"term_parked","id":a.id,"term":"term:pty:k","req":2}));
    let resume = json!({"cmd":"resume_term","id":a.id,"term":"k","app":"Terminal","req":3});
    let r = hub.call(resume).await;
    assert_eq!((&r["event"], &r["term"], &r["convo"]), (&json!("term_resumed"), &json!("term:pty:k"), &json!("latest")), "{r}");
    let r = hub.call(json!({"cmd":"ended_terms","id":a.id,"parked":true,"req":4})).await;
    assert_eq!((&r["event"], &r["next"], &r["req"]), (&json!("ended_terms"), &json!(1), &json!(4)), "{r}");
    assert_eq!(r["rows"].as_array().map(Vec::len), Some(1), "{r}");
    let r = hub.call(json!({"cmd":"term_record","id":a.id,"term":"k","req":5})).await;
    assert_eq!((&r["event"], &r["live"], &r["row"]["key"]), (&json!("term_record"), &json!(false), &json!("k")), "{r}");
    assert_eq!(r["lines"].as_array().map(Vec::len), Some(1), "{r}");
    hub.finish().await;
}

/// A park refused as its program works keeps that state on its way to the GUI; one whose holder did not answer has none.
#[tokio::test]
async fn a_busy_park_says_its_state_through_the_hub() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let park = json!({"cmd":"park_term","id":a.id,"term":"term:pty:busy","req":2});
    assert_eq!(hub.call(park).await, json!({"event":"error","error":"busy","state":"working","req":2}));
    let park = json!({"cmd":"park_term","id":a.id,"term":"term:pty:stuck","req":3});
    assert_eq!(hub.call(park).await, json!({"event":"error","error":"busy","req":3}));
    hub.finish().await;
}

#[tokio::test]
async fn new_term_is_an_unknown_cmd() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    for cmd in ["new_term", "add_term_target", "remove_term_target"] {
        let r = hub.call(json!({"cmd":cmd,"id":a.id,"name":"n","command":["sh"],"cols":80,"rows":24,"req":6})).await;
        assert_eq!(r, json!({"event":"error","error":"unknown cmd","req":6}), "{cmd}");
    }
    hub.finish().await;
}

#[tokio::test]
async fn a_terminal_session_opens_embedded_only() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"term:pty:work","req":"o"})).await;
    assert_eq!(r, json!({"event":"error","error":"terminal sessions open embedded only","req":"o"}));

    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"term:pty:work","embed":true,"req":"e"})).await;
    assert_eq!((&r["event"], &r["app"], &r["req"]), (&json!("opened"), &json!("term:pty:work"), &json!("e")), "{r}");
    let (sid, port, token) = (r["sid"].clone(), r["port"].as_u64().unwrap(), r["token"].as_str().unwrap());
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    tcp.write_all(format!("{token}\nx\n").as_bytes()).await.unwrap();
    let mut lines = BufReader::new(&mut tcp).lines();
    let hello = tokio::time::timeout(WAIT, lines.next_line()).await.unwrap().unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&hello).unwrap(),
        json!({"t":"hello","fake":true,"term":"term:pty:work"})
    );
    let echo = tokio::time::timeout(WAIT, lines.next_line()).await.unwrap().unwrap();
    assert_eq!(echo.as_deref(), Some("x"));
    drop(lines);
    drop(tcp);
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"connection closed"}));
    assert!(!a.bins.path().join("client.port").exists(), "no rapp-client was started");
    hub.finish().await;
}

#[tokio::test]
async fn an_online_host_gets_one_watch() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    let first = pushed_terms(&mut hub).await;
    assert_eq!((&first["id"], &first["terms"][0]["id"]), (&json!(a.id), &json!("term:pty:work")), "{first}");
    let host = json!({"host":null,"launchers":["Terminal"],"shells":[{"name":"zsh","path":"/bin/zsh","default":true}]});
    assert_eq!(first["hosts"], json!([host]), "{first}");

    std::fs::write(a.home.path().join("term.json"), r#"{"allow":true,"fake_rows":["k2"]}"#).unwrap();
    loop {
        let r = pushed_terms(&mut hub).await;
        if r["terms"].as_array().unwrap().iter().any(|t| t["id"] == "term:pty:k2") {
            break;
        }
    }

    for _ in 0..5 {
        next_where(&mut hub, "presence round", |r| {
            assert_ne!(r["event"], "error", "{r}");
            *r == json!({"event":"presence","id":a.id,"online":true})
        })
        .await;
    }
    let watches = log_events(a.home.path()).into_iter().filter(|v| v["ev"] == "request" && v["op"] == "watch_terms");
    assert_eq!(watches.count(), 1, "{:?}", log_events(a.home.path()));
    hub.finish().await;
}

#[tokio::test]
async fn removing_a_host_stops_its_watch() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    pushed_terms(&mut hub).await;
    hub.send(json!({"cmd":"remove_host","id":a.id,"req":2})).await;
    assert_eq!(hosts_rest(reply(&mut hub, 2).await), json!({"event":"hosts","hosts":[],"req":2,"version":env!("CARGO_PKG_VERSION")}));

    let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
    while !term_log(a.bins.path()).lines().any(|l| l == "watch closed") {
        assert!(tokio::time::Instant::now() < deadline, "the watch did not close: {}", term_log(a.bins.path()));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // Three probe rounds.
    let seen = events_for(&mut hub, Duration::from_millis(700)).await;
    assert!(!seen.iter().any(|r| r["event"] == "terms" && r.get("req").is_none()), "{seen:?}");
    hub.finish().await;
}

#[tokio::test]
async fn a_watch_says_off_when_terminals_turn_off() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    pushed_terms(&mut hub).await;
    std::fs::write(a.home.path().join("term.json"), r#"{"allow":false}"#).unwrap();
    assert_eq!(pushed_terms(&mut hub).await, json!({"event":"terms","id":a.id,"off":true}));
    hub.finish().await;
}

#[tokio::test]
async fn with_terminals_off_the_watch_waits_until_terms_is_asked() {
    let a = service().await;
    let config = a.home.path().join("term.json");
    std::fs::write(&config, r#"{"allow":false}"#).unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    assert_eq!(pushed_terms(&mut hub).await, json!({"event":"terms","id":a.id,"off":true}));
    for _ in 0..5 {
        next_where(&mut hub, "presence round", |r| {
            assert_ne!(r["event"], "error", "{r}");
            assert!(r["event"] != "terms" || r.get("req").is_some(), "{r}");
            *r == json!({"event":"presence","id":a.id,"online":true})
        })
        .await;
    }

    // Turned back on: the GUI's `terms` restarts the watch at once.
    std::fs::remove_file(&config).unwrap();
    hub.send(json!({"cmd":"terms","id":a.id,"req":2})).await;
    let first = pushed_terms(&mut hub).await;
    assert_eq!(first["terms"][0]["id"], "term:pty:work", "{first}");
    // One refused watch over all those rounds. The service log counts identical lines in a row instead of writing
    // them again, so a refusal asked every round would show as a `repeat` line once the next line is written.
    let events = log_events(a.home.path());
    let watches: Vec<_> =
        events.iter().filter(|v| v["ev"] == "request" && v["op"] == "watch_terms").map(|v| &v["result"]).collect();
    assert_eq!(watches, [&json!("terminal sessions are off"), &json!("ok")], "{events:?}");
    assert!(!events.iter().any(|v| v["ev"] == "repeat"), "{events:?}");
    hub.finish().await;
}

#[tokio::test]
async fn a_watch_that_broke_after_a_list_is_opened_again_at_once() {
    let a = service().await;
    std::fs::write(a.bins.path().join("cut-watches"), "1").unwrap();
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    let first = pushed_terms(&mut hub).await;
    assert_eq!(first["terms"][0]["id"], "term:pty:work", "{first}");

    // The device cut the stream after that list. The list is back within seconds, not after the 30 s a watch that
    // never got going waits, and the GUI is not told the list failed meanwhile.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let r = tokio::time::timeout_at(deadline, hub.next()).await.expect("the list did not come back within 5 s");
        if r["event"] == "terms" && r.get("req").is_none() {
            assert!(r.get("error").is_none(), "the GUI was told the list failed: {r}");
            assert_eq!(r["terms"][0]["id"], "term:pty:work", "{r}");
            break;
        }
    }
    // Two watches: the service log folds the second request line into a later `repeat`, so the worker's log counts.
    let log = term_log(a.bins.path());
    assert_eq!(log.lines().filter(|l| *l == "watch open").count(), 2, "{log}");
    hub.finish().await;
}
