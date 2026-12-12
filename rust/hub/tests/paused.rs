//! `quiet_paused` (Android spec §2.3): while presence is paused the hub asks no device for its shares, and it asks
//! at once when the pause ends, not at the next minute.

use rapp_hub::{Opts, UpgradeTimes};
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::io::{AsyncWriteExt, DuplexStream};

fn opts(home: &Path, log: rapp_net::log::Log) -> Opts {
    Opts {
        home: home.to_path_buf(),
        bin_dir: None,
        log,
        presence_every: None,
        upgrade: UpgradeTimes::default(),
        name: Some("Tab".into()),
        owns_access: true,
        embed_only: true,
        dual_stack: false,
        log_dir: None,
        // No maps file: nothing listens, but every ask is logged.
        map_ports: Some((29790, 4)),
        quiet_paused: true,
        await_folded: false,
        marker_dir: home.join("config"),
    }
}

async fn send(w: &mut DuplexStream, v: Value) {
    w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
}

/// The `ports_asked` lines in hub.log.
fn asks(log: &Path) -> Vec<Value> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["ev"] == "ports_asked")
        .collect()
}

/// Waits up to `wait` for `n` asks.
async fn asks_reach(log: &Path, n: usize, wait: Duration) -> Vec<Value> {
    let end = Instant::now() + wait;
    loop {
        let found = asks(log);
        if found.len() >= n || Instant::now() >= end {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn paused_hub_asks_for_no_shares_until_resumed() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("logs");
    let log_file = logs.join("hub.log");
    let (cmd_r, mut w) = tokio::io::duplex(1 << 16);
    let (_out_r, out_w) = tokio::io::duplex(1 << 16);
    tokio::spawn(rapp_hub::run(opts(dir.path(), rapp_net::log::Log::file(&logs, "hub.log")), cmd_r, out_w));
    // The first ask comes at start.
    assert_eq!(asks_reach(&log_file, 1, Duration::from_secs(5)).await.len(), 1);

    send(&mut w, json!({"cmd":"presence","paused":true})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    // A device appears and the network changes: either asks at once when not paused.
    std::fs::write(dir.path().join("hosts.json"), r#"[{"id":"h1","name":"h1"}]"#).unwrap();
    send(&mut w, json!({"cmd":"net_changed"})).await;
    let quiet = asks_reach(&log_file, 2, Duration::from_millis(1500)).await;
    assert_eq!(quiet.len(), 1, "asked while paused: {quiet:?}");

    send(&mut w, json!({"cmd":"presence","paused":false})).await;
    let back = asks_reach(&log_file, 2, Duration::from_secs(3)).await;
    assert_eq!(back.len(), 2, "no ask soon after the pause ended: {back:?}");
    assert_eq!(back[1]["asked"], 1);
}

/// iOS (no `quiet_paused`): the pause stops the presence probe only, as before.
#[tokio::test]
async fn pause_without_quiet_still_asks_for_shares() {
    let dir = tempfile::tempdir().unwrap();
    let logs = dir.path().join("logs");
    let log_file = logs.join("hub.log");
    let mut o = opts(dir.path(), rapp_net::log::Log::file(&logs, "hub.log"));
    o.quiet_paused = false;
    o.map_ports = Some((29794, 4));
    let (cmd_r, mut w) = tokio::io::duplex(1 << 16);
    let (_out_r, out_w) = tokio::io::duplex(1 << 16);
    tokio::spawn(rapp_hub::run(o, cmd_r, out_w));
    assert_eq!(asks_reach(&log_file, 1, Duration::from_secs(5)).await.len(), 1);

    send(&mut w, json!({"cmd":"presence","paused":true})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    std::fs::write(dir.path().join("hosts.json"), r#"[{"id":"h1","name":"h1"}]"#).unwrap();
    send(&mut w, json!({"cmd":"net_changed"})).await;
    assert_eq!(asks_reach(&log_file, 2, Duration::from_secs(3)).await.len(), 2);
}
