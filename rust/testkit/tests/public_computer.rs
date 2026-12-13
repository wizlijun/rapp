//! 公共电脑（应用锁 Task 5）：标记在时不接受任何连进来的会话，删掉标记立刻恢复；`status` 带 `public`；
//! IPC `wipe` 只在配了清除位置时可用。

mod common;

use common::*;
use rapp_applock::wipe::Places;
use serde_json::json;
use std::path::Path;

fn places(marker_dir: &Path) -> Places {
    Places {
        data_root: marker_dir.join("root"),
        marker_dir: marker_dir.to_path_buf(),
        log_dir: marker_dir.join("logs"),
        legacy_dir: marker_dir.join("old"),
    }
}

fn device() -> (tempfile::TempDir, rapp_wire::Identity) {
    let dir = tempfile::tempdir().unwrap();
    let id = rapp_wire::Identity::load_or_create(dir.path(), "device").unwrap();
    (dir, id)
}

async fn closed_reason(conn: &quinn::Connection) -> String {
    match tokio::time::timeout(WAIT, conn.closed())
        .await
        .expect("closed in time")
    {
        quinn::ConnectionError::ApplicationClosed(c) => {
            String::from_utf8_lossy(&c.reason).into_owned()
        }
        e => panic!("closed otherwise: {e}"),
    }
}

fn rejected(a_home: &Path) -> Vec<serde_json::Value> {
    log_events(a_home)
        .into_iter()
        .filter(|v| v["ev"] == "rejected" && v["reason"] == "public")
        .collect()
}

#[tokio::test]
async fn a_public_computer_lets_nobody_in_directly_and_the_marker_is_read_each_time() {
    let marker = tempfile::tempdir().unwrap();
    let rig = RelayRig::start().await;
    let places = places(marker.path());
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        o.applock = Some(places)
    })
    .await;
    let (_bd, b) = device();
    let ep = b_endpoint();

    rapp_applock::wipe::set_public(marker.path(), true).unwrap();
    // rapp/1 with the password, and rapp/2 with a certificate: both closed with the reason.
    let conn = dial(&ep, a_addr(&a.svc), rapp_net::quic::ALPN_PEER).await;
    assert_eq!(closed_reason(&conn).await, "public device");
    let conn = dial2(a_addr(&a.svc), &b).await;
    assert_eq!(closed_reason(&conn).await, "public device");
    assert_eq!(rejected(a.home.path()).len(), 2);
    let s = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(s["public"], true, "{s}");

    // The marker goes: the very next connections are served.
    rapp_applock::wipe::set_public(marker.path(), false).unwrap();
    let (conn, r) = direct(
        &ep,
        a_addr(&a.svc),
        json!({"op":"auth","password":PASSWORD}),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["ok"], true);
    let r = req2(
        &dial2(a_addr(&a.svc), &b).await,
        &b,
        &a.id,
        Some(&rig.key),
        json!({"op":"list_apps"}),
    )
    .await
    .unwrap();
    assert_eq!(r["ok"], true, "{r}");
    let s = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
    assert_eq!(s["public"], false, "{s}");
}

#[tokio::test]
async fn made_public_while_someone_is_in_shows_them_out() {
    let marker = tempfile::tempdir().unwrap();
    let rig = RelayRig::start().await;
    let places = places(marker.path());
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        o.applock = Some(places)
    })
    .await;
    let ep = b_endpoint();
    let (conn, r) = direct(
        &ep,
        a_addr(&a.svc),
        json!({"op":"auth","password":PASSWORD}),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(req(&conn, json!({"op":"list_apps"})).await["ok"], true);

    // `rapp lock public on` meanwhile: the one already in is closed within the watcher's look (5 s).
    rapp_applock::wipe::set_public(marker.path(), true).unwrap();
    assert_eq!(closed_reason(&conn).await, "public device");
    let seen = log_events(a.home.path());
    let on: Vec<_> = seen.iter().filter(|v| v["ev"] == "public_on").collect();
    assert_eq!(on.len(), 1, "{seen:?}");
    assert_eq!(on[0]["closed"], 1, "{}", on[0]);
}

#[tokio::test]
async fn a_public_computer_refuses_relayed_requests_too() {
    let marker = tempfile::tempdir().unwrap();
    let rig = RelayRig::start().await;
    let places = places(marker.path());
    let a = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        o.applock = Some(places)
    })
    .await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    let (_bd, b) = device();
    let (_ep, conn) = relay_conn(&rig, &b, &rig.key).await;

    rapp_applock::wipe::set_public(marker.path(), true).unwrap();
    let mut pipe = relayed_request(&conn, &b, &a.id, &rig.key, json!({"op":"list_apps"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r, json!({"ok": false, "error": "public device"}));
    assert_eq!(rejected(a.home.path()).len(), 1);

    // A channel is not opened on a public computer either.
    let mut pipe = relayed_request(&conn, &b, &a.id, &rig.key, json!({"op":"mux"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r, json!({"ok": false, "error": "public device"}));
    assert!(log_events(a.home.path())
        .iter()
        .all(|v| v["ev"] != "channel"));

    rapp_applock::wipe::set_public(marker.path(), false).unwrap();
    let mut pipe = relayed_request(&conn, &b, &a.id, &rig.key, json!({"op":"list_apps"})).await;
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r["ok"], true, "{r}");
}

#[tokio::test]
async fn ipc_wipe_replies_ok_and_asks_main_to_wipe_only_when_places_are_set() {
    // No places (the testkit, prelogin): refused, and `status` says not public.
    let a = service().await;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"wipe"})).await;
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(
        ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["public"],
        false
    );

    let marker = tempfile::tempdir().unwrap();
    let places = places(marker.path());
    let svc = service_on_relay_with(
        "127.0.0.1:1",
        &rapp_wire::Key::new_local(),
        Some(vec![]),
        |o| o.applock = Some(places.clone()),
    )
    .await;
    let wanted = svc.svc.wipe_wanted();
    tokio::pin!(wanted);
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(200), &mut wanted)
            .await
            .is_err()
    );
    let r = ipc_once(&svc.svc, svc.home.path(), json!({"cmd":"wipe"})).await;
    assert_eq!(r, json!({"ok": true}));
    tokio::time::timeout(WAIT, wanted)
        .await
        .expect("a wipe is wanted");
    assert_eq!(svc.svc.applock_places(), Some(places));
}
