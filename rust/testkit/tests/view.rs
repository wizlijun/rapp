//! `rapp view` through the service (rapp-view spec §3): the window that subscribed for views with the owner's token gets
//! the checked target and its answer is the reply; without such a window, or from anyone else, nothing is shown.

mod common;

use common::*;
use serde_json::{json, Value};
use std::time::Duration;

/// The next pushed `view` event on `gui`, skipping `changed`.
async fn next_view(gui: &mut Ipc) -> Value {
    loop {
        let e = gui.next().await;
        if e["event"] == "view" {
            return e;
        }
        assert_eq!(e["event"], "changed", "{e}");
    }
}

#[tokio::test]
async fn a_view_goes_to_the_window_and_its_answer_back() {
    let a = service().await;
    let files = tempfile::tempdir().unwrap();
    let md = std::fs::canonicalize(files.path()).unwrap().join("a.md");
    std::fs::write(&md, "# a").unwrap();
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();

    // No window yet: said at once.
    let mut cli = Ipc::open_with(&a.svc, token.trim()).await;
    let r = cli.call(json!({"cmd": "view", "target": md})).await;
    assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("no_window")), "{r}");

    // A program with only ipc.token cannot be the window: it gets no views, and cannot answer one.
    let mut fake = Ipc::open_with(&a.svc, token.trim()).await;
    assert_eq!(fake.call(json!({"cmd": "subscribe", "views": true})).await["ok"], true);
    let r = cli.call(json!({"cmd": "view", "target": md})).await;
    assert_eq!(r["code"], "no_window", "{r}");
    assert_eq!(fake.call(json!({"cmd": "view_done", "id": 1, "ok": true})).await["error"], "owner only");

    // rApp's window.
    let mut gui = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(gui.call(json!({"cmd": "subscribe", "views": true})).await["ok"], true);
    cli.send(json!({"cmd": "view", "target": md})).await;
    let ask = next_view(&mut gui).await;
    assert_eq!((&ask["kind"], &ask["path"]), (&json!("file"), &json!(md)), "{ask}");
    let id = ask["id"].clone();
    assert_eq!(gui.call(json!({"cmd": "view_done", "id": id, "ok": true, "shown": "reader"})).await["ok"], true);
    assert_eq!(cli.next().await, json!({"ok": true, "kind": "file", "path": md, "shown": "reader"}));
    // Answered once only.
    assert_eq!(gui.call(json!({"cmd": "view_done", "id": id, "ok": true})).await["error"], "not waiting");

    // A web address, and what the window could not do.
    cli.send(json!({"cmd": "view", "target": "https://example.com/x"})).await;
    let ask = next_view(&mut gui).await;
    assert_eq!(ask["url"], "https://example.com/x");
    gui.call(json!({"cmd": "view_done", "id": ask["id"], "ok": false, "code": "not_found"})).await;
    let r = cli.next().await;
    assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!("not_found")), "{r}");

    // Refused before any window hears of it.
    for (target, code) in [
        (json!("javascript:alert(1)"), "unsupported"),
        (json!("rapp-copy:x"), "unsupported"),
        (json!(files.path().join("none.md")), "not_found"),
        (json!(files.path()), "unsupported"),
        (json!(a.home.path().join("ipc.token")), "denied"),
        (json!("relative.md"), "usage"),
    ] {
        let r = cli.call(json!({"cmd": "view", "target": target})).await;
        assert_eq!((&r["ok"], &r["code"]), (&json!(false), &json!(code)), "{target}: {r}");
    }
    assert!(gui.next_within(Duration::from_millis(300)).await.is_none_or(|e| e["event"] != "view"));
}

#[tokio::test]
async fn a_window_that_comes_is_waited_for() {
    let a = service().await;
    let files = tempfile::tempdir().unwrap();
    let md = std::fs::canonicalize(files.path()).unwrap().join("a.md");
    std::fs::write(&md, "# a").unwrap();
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();
    let mut cli = Ipc::open_with(&a.svc, token.trim()).await;
    cli.send(json!({"cmd": "view", "target": md, "wait_gui_ms": 5000})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut gui = Ipc::open(&a.svc, a.home.path()).await;
    gui.call(json!({"cmd": "subscribe", "views": true})).await;
    let ask = next_view(&mut gui).await;
    gui.call(json!({"cmd": "view_done", "id": ask["id"], "ok": true, "shown": "viewer", "locked": true})).await;
    assert_eq!(cli.next().await, json!({"ok": true, "kind": "file", "path": md, "shown": "viewer", "locked": true}));
}
