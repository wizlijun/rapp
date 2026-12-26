//! Backups of the center service, end to end (reliability step 1 spec §9, §11.1 items 30, 33 and 34): the real
//! `rapp-center` started by the real `rapp-service`, the copies fetched over IPC `center_backup`.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

async fn start_on(first: u16, key: &rapp_wire::Key, prepare: impl FnOnce(&Path)) -> TestService {
    let s = start_sharing_opts(prepare, (first, 10), true, Some(key.to_string().parse().unwrap())).await.0;
    s.svc.set_sink_switch_after(Duration::from_secs(1));
    s
}

/// As the app: with the owner's token.
async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

/// As a program that reads only `ipc.token` (the Host).
async fn ipc_not_owner(s: &TestService, cmd: Value) -> Value {
    let token = std::fs::read_to_string(s.home.path().join("ipc.token")).unwrap();
    Ipc::open_with(&s.svc, token.trim()).await.call(cmd).await
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// The center on `port`, keeping its data on disk, on or not.
fn services(home: &Path, port: u16, on: bool) {
    std::fs::write(home.join("services.json"), json!({"center": {"on": on, "port": port}}).to_string()).unwrap();
}

async fn wait_for(s: &TestService, within: Duration, cmd: Value, f: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let r = ipc(s, cmd.clone()).await;
        if f(&r) {
            return r;
        }
        assert!(tokio::time::Instant::now() < deadline, "not within {within:?}: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn http(port: u16, method: &str, path: &str, body: &str) -> (u16, Value) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let req = format!("{method} {path} HTTP/1.1\r\nHost: rapp-state\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len());
    tcp.write_all(req.as_bytes()).await.unwrap();
    let mut text = String::new();
    tcp.read_to_string(&mut text).await.unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let code = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (code, serde_json::from_str(body.trim()).unwrap_or(Value::Null))
}

/// A setting and an input history record in the center on `port`, saved.
async fn some_data(port: u16, phrase: &str) {
    let (_, now) = http(port, "GET", "/prefs/v1/phrases", "").await;
    let base = now["at"].as_u64().unwrap_or(0);
    let (c, _) = http(port, "PUT", "/prefs/v1/phrases", &json!({"at": base + 1, "base": base, "data": [phrase]}).to_string()).await;
    assert_eq!(c, 204);
    let rec = json!({"id": format!("i-{phrase}"), "ts": "2026-12-01T10:00:00+08:00", "from": {"id": "123456789"}, "text": phrase});
    let (c, _) = http(port, "POST", "/inputs/v1/add", &json!({"records": [rec]}).to_string()).await;
    assert_eq!(c, 200);
    tokio::time::sleep(Duration::from_millis(1500)).await;
}

fn paths(snapshot: &Value) -> (std::path::PathBuf, Vec<String>) {
    let dir = std::path::PathBuf::from(snapshot["path"].as_str().unwrap());
    let mut names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
    names.sort();
    (dir, names)
}

fn held(r: &Value) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = r["center"]["held"].as_array().unwrap().iter().map(|h| (h["device"].as_str().unwrap().to_string(), h["tier"].as_str().unwrap().to_string())).collect();
    v.sort();
    v
}

#[tokio::test]
async fn the_center_device_keeps_both_tiers_and_only_the_owner_turns_it_off() {
    let key = rapp_wire::Key::new_local();
    let p = free_port();
    let a = start_on(29400, &key, |h| services(h, p, true)).await;
    wait_for(&a, Duration::from_secs(10), json!({"cmd":"state"}), |r| r["running"] == true).await;
    some_data(p, "你好").await;
    let r = ipc(&a, json!({"cmd":"center_backup","op":"now"})).await;
    assert_eq!(r["round"]["ok"], true, "{r}");
    assert_eq!(r["round"]["took"]["tier"], "full", "{r}");
    assert_eq!((r["own"].clone(), r["tier"].clone(), r["keep"].clone()), (json!(true), json!("full"), json!(7)), "{r}");
    let snaps = r["snapshots"].as_array().unwrap();
    assert_eq!(snaps.len(), 1, "{r}");
    let (dir, names) = paths(&snaps[0]);
    assert!(dir.starts_with(a.home.path().join("center-backups")), "{dir:?}");
    for want in ["backup.json", "inputs", "prefs.json"] {
        assert!(names.contains(&want.to_string()), "{want} not in {names:?}");
    }
    assert!(!names.contains(&"state.json".to_string()), "{names:?}");
    let phrases: Value = serde_json::from_slice(&std::fs::read(dir.join("prefs.json")).unwrap()).unwrap();
    assert_eq!(phrases["docs"]["phrases"]["data"], json!(["你好"]));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&a.home.path().join("center-backups")), mode(&dir), mode(&dir.join("prefs.json"))), (0o700, 0o700, 0o600));
    }
    // The center was told: both tiers held here.
    let tiers: Vec<String> = held(&r).into_iter().map(|(_, t)| t).collect();
    assert_eq!(tiers, ["full", "light"], "{r}");

    // Not the owner: refused, and nothing changes.
    for cmd in [json!({"cmd":"center_backup_set","light":false}), json!({"cmd":"center_restore","from": dir.to_string_lossy()})] {
        assert_eq!(ipc_not_owner(&a, cmd.clone()).await["error"], "owner only", "{cmd}");
    }
    // Looking is for anyone.
    assert_eq!(ipc_not_owner(&a, json!({"cmd":"center_backup"})).await["ok"], true);
    let r = ipc(&a, json!({"cmd":"center_backup_set","light":false})).await;
    assert_eq!((r["ok"].clone(), r["light"].clone()), (json!(true), json!(false)), "{r}");
    let r = ipc(&a, json!({"cmd":"center_backup","op":"now"})).await;
    assert_eq!(r["round"]["off"], true, "{r}");
    assert_eq!(r["snapshots"].as_array().unwrap().len(), 1, "what is there stays: {r}");
    let file: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("services.json")).unwrap()).unwrap();
    assert_eq!(file, json!({"center": {"on": true, "port": p, "backup": false}}));
}

#[tokio::test]
async fn another_computer_keeps_the_light_tier_until_the_owner_wants_more() {
    let key = rapp_wire::Key::new_local();
    let p = free_port();
    let a = start_on(29420, &key, |h| services(h, p, false)).await;
    let b = start_on(29430, &key, |_| {}).await;
    // Each knows the other: A tells B of its center, B reaches it.
    for (from, to) in [(&a, &b), (&b, &a)] {
        let hosts = json!([{"id": to.id, "name": to.id, "lan": [a_addr(&to.svc).to_string()]}]);
        std::fs::write(from.home.path().join("hosts.json"), hosts.to_string()).unwrap();
        login(to, from.home.path()).await;
    }
    ipc(&a, json!({"cmd":"state","on":true})).await;
    wait_for(&a, Duration::from_secs(10), json!({"cmd":"state"}), |r| r["running"] == true).await;
    wait_for(&b, Duration::from_secs(15), json!({"cmd":"state"}), |r| r["outbox"]["dest"] == json!({"id": a.id, "port": p})).await;
    some_data(p, "早").await;

    let r = ipc(&b, json!({"cmd":"center_backup","op":"now"})).await;
    assert_eq!(r["round"]["took"]["tier"], "light", "{r}");
    assert_eq!((r["own"].clone(), r["tier"].clone(), r["keep"].clone()), (json!(false), json!("light"), json!(7)), "{r}");
    let (_, names) = paths(&r["snapshots"][0]);
    assert!(names.contains(&"prefs.json".to_string()), "{names:?}");
    for private in ["inputs", "pins.json", "gather", "pos"] {
        assert!(!names.contains(&private.to_string()), "{private} on another computer by default: {names:?}");
    }
    assert!(held(&r).contains(&(b.id.clone(), "light".into())), "{r}");
    assert!(!held(&r).contains(&(b.id.clone(), "full".into())), "{r}");

    let r = ipc(&b, json!({"cmd":"center_backup_set","full":true})).await;
    assert_eq!((r["tier"].clone(), r["keep"].clone()), (json!("full"), json!(3)), "{r}");
    let r = ipc(&b, json!({"cmd":"center_backup","op":"now"})).await;
    assert_eq!(r["round"]["took"]["tier"], "full", "{r}");
    let full = r["snapshots"].as_array().unwrap().iter().find(|s| s["tier"] == "full").cloned().unwrap();
    assert!(paths(&full).1.contains(&"inputs".to_string()), "{full}");
    for t in ["light", "full"] {
        assert!(held(&r).contains(&(b.id.clone(), t.into())), "{t}: {r}");
    }
    // Off: no copy of either tier any more.
    let r = ipc(&b, json!({"cmd":"center_backup_set","light":false})).await;
    assert_eq!(r["tier"], Value::Null, "{r}");
    assert_eq!(ipc(&b, json!({"cmd":"center_backup","op":"now"})).await["round"]["off"], true);
}

#[tokio::test]
async fn a_restore_keeps_what_was_there_and_is_a_new_center() {
    let key = rapp_wire::Key::new_local();
    let p = free_port();
    let a = start_on(29440, &key, |h| services(h, p, true)).await;
    wait_for(&a, Duration::from_secs(10), json!({"cmd":"state"}), |r| r["running"] == true).await;
    some_data(p, "快照里的").await;
    let before = http(p, "GET", "/prefs/v1/all", "").await.1;
    let r = ipc(&a, json!({"cmd":"center_backup","op":"now"})).await;
    let snap = r["snapshots"][0]["path"].as_str().unwrap().to_string();
    some_data(p, "快照以后的").await;

    let r = ipc(&a, json!({"cmd":"center_restore","from": snap})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["running"], true, "{r}");
    let replaced = std::path::PathBuf::from(r["restored"]["replaced"].as_str().unwrap());
    assert!(replaced.file_name().unwrap().to_string_lossy().starts_with("center.replaced-"), "{replaced:?}");
    let kept: Value = serde_json::from_slice(&std::fs::read(replaced.join("prefs.json")).unwrap()).unwrap();
    assert_eq!(kept["docs"]["phrases"]["data"], json!(["快照以后的"]), "the data from before is kept");
    let after = wait_for(&a, Duration::from_secs(10), json!({"cmd":"state"}), |r| r["running"] == true).await;
    assert_eq!(after["port"], p);
    let now = http(p, "GET", "/prefs/v1/all", "").await.1;
    assert_eq!(now["phrases"], before["phrases"], "{now}");
    assert_ne!(now["store"], before["store"], "{now}");
    assert_eq!(r["restored"]["store"], now["store"]);
    // Restoring from what is not a snapshot: refused, the center as it was.
    let empty = tempfile::tempdir().unwrap();
    let r = ipc(&a, json!({"cmd":"center_restore","from": empty.path().to_string_lossy()})).await;
    assert!(r["error"].as_str().unwrap().starts_with("没有恢复"), "{r}");
    wait_for(&a, Duration::from_secs(10), json!({"cmd":"state"}), |r| r["running"] == true).await;
    assert_eq!(http(p, "GET", "/prefs/v1/all", "").await.1["store"], now["store"]);
}
