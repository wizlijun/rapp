//! chat-ls-fast: the round table asks `chat ls` every 2 s. One device takes 2 s to answer each request, one does not
//! answer at all (offline, nothing at its address picks up); neither keeps `chat ls` from answering within a second. The
//! slow one shows what it said last (`fetched_at`), or that it could not be read yet; the offline one never shows as on duty.

mod common;

use common::devices::fake_device_as;
use common::*;
use rapp_net::line::{err, ok, write_json};
use rapp_wire::Key;
use serde_json::{json, Value};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const QUICK: &str = "300000001";
const SLOW: &str = "300000002";
const GONE: &str = "300000003";

/// What `chat ls` must take at most, every time.
const AT_MOST: Duration = Duration::from_secs(1);

/// A device whose Host is `host`, answering every request `after` it came.
fn device(id: &'static str, host: &'static str, key: &Key, after: Duration) -> (String, quinn::Endpoint) {
    fake_device_as(id, host, key, move |op, mut s, _| {
        Box::pin(async move {
            tokio::time::sleep(after).await;
            let r = match (op["op"].as_str(), op["cmd"].as_str()) {
                (Some("term_cmd"), Some("ls")) => {
                    ok(json!({"terms": [{"id": format!("term:pty:17980000{}T00", &id[7..]), "name": host, "host_agent": true}]}))
                }
                (Some("term_record"), _) => ok(json!({"tail": true, "from": 0, "lines": []})),
                _ => err("unknown op"),
            };
            let _ = write_json(&mut s, &r).await;
            let _ = s.shutdown().await;
        })
    })
}

fn of<'a>(r: &'a Value, id: &str) -> &'a Value {
    r["hosts"].as_array().and_then(|h| h.iter().find(|h| h["device"] == id)).unwrap_or_else(|| panic!("{id} in {r}"))
}

#[tokio::test]
async fn a_slow_device_and_an_offline_one_do_not_hold_chat_ls_up() {
    let key = Key::new_local();
    let (quick_at, _q) = device(QUICK, "阿快", &key, Duration::ZERO);
    let (slow_at, _s) = device(SLOW, "阿慢", &key, Duration::from_secs(2));
    // Taken, and never answered: a device that is gone, at an address something still holds.
    let gone = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let gone_at = gone.local_addr().unwrap().to_string();

    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let cfg = json!({"id": null, "name": "test-b", "password": PASSWORD, "port": 0, "ipc_port": 0, "key": key.to_string()});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let hosts = json!([
        {"id": QUICK, "name": "quick", "lan": [quick_at]},
        {"id": SLOW, "name": "slow", "lan": [slow_at]},
        {"id": GONE, "name": "gone", "lan": [gone_at]},
    ]);
    std::fs::write(home.path().join("hosts.json"), hosts.to_string()).unwrap();
    // Seated already (by another device), so each has a row whether it answers or not.
    std::fs::write(home.path().join("chat.json"), json!({"v": 1, "seats": [QUICK, SLOW, GONE]}).to_string()).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;

    let mut slow_seen = None;
    for i in 0..10 {
        let t = Instant::now();
        let r = ipc_once(&svc, home.path(), json!({"cmd": "chat_ls"})).await;
        let took = t.elapsed();
        assert_eq!(r["ok"], true, "{i}: {r}");
        assert!(took < AT_MOST, "{i}: chat ls took {took:?}: {r}");
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();

        let quick = of(&r, QUICK);
        assert_eq!((&quick["name"], &quick["stale_at"]), (&json!("阿快"), &Value::Null), "{i}: {quick}");
        assert_ne!(quick["status"], "offline", "{i}: {quick}");
        let at = quick["fetched_at"].as_u64().unwrap_or_else(|| panic!("{i}: {quick}"));
        assert!(now.saturating_sub(at) <= 1, "{i}: what the quick one said is fresh: {quick}");

        let gone = of(&r, GONE);
        assert_eq!(gone["status"], "offline", "{i}: never on duty: {gone}");

        let slow = of(&r, SLOW);
        if slow["status"] == "offline" {
            // Not read yet: says so, and only before it first answered.
            assert!(slow_seen.is_none(), "{i}: once read it shows what it said last: {slow}");
            assert_eq!(slow["error"], "slow", "{i}: {slow}");
        } else {
            assert_eq!(slow["name"], "阿慢", "{i}: {slow}");
            let at = slow["fetched_at"].as_u64().unwrap_or_else(|| panic!("{i}: {slow}"));
            // At most one round behind: asked at the call before, answered 2 s or so later.
            assert!(now.saturating_sub(at) <= 5, "{i}: {slow}");
            slow_seen.get_or_insert(i);
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    // Its first answer comes some 4 s after it was first asked (two requests, 2 s each).
    assert!(slow_seen.is_some_and(|i| i <= 3), "the slow one was shown by the fourth call: {slow_seen:?}");
    drop(gone);
}
