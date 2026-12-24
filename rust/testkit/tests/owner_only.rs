//! SF-261213-31 ①: what gives away or changes the device password, the shared key or the relay is the owner's. A
//! program that has only `ipc.token` (the Host's sandbox opens it, so that `rapp` works there) gets none of it, and
//! cannot pair a device of its own; the app, with `owner.token` too, does all of it as before.

mod common;

use common::*;
use serde_json::json;

fn new_key() -> rapp_wire::Key {
    rapp_wire::Key::new_local()
}

/// The Host's view: the token its sandbox opens, and nothing of `owner.token`.
async fn as_host(a: &TestService) -> Ipc {
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();
    Ipc::open_with(&a.svc, token.trim()).await
}

#[tokio::test]
async fn only_the_owner_gets_the_password_the_key_and_the_relay() {
    let a = service().await;
    let key = new_key().to_string();
    let mut app = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(app.call(json!({"cmd":"set_relay","relay":"","key":key})).await["ok"], true);
    let before = std::fs::read(a.home.path().join("service.json")).unwrap();

    let mut host = as_host(&a).await;
    for cmd in [
        json!({"cmd":"connect"}),
        json!({"cmd":"show_key"}),
        json!({"cmd":"set_password","password":"host-made"}),
        json!({"cmd":"set_relay","relay":"evil:22026","key":new_key().to_string()}),
        // A wrong owner's token is none.
        json!({"cmd":"show_key","owner":"00".repeat(16)}),
    ] {
        let r = host.call(cmd.clone()).await;
        assert_eq!(r, json!({"ok":false,"error":"owner only"}), "{cmd}");
    }
    // `status` answers, without the password.
    let st = host.call(json!({"cmd":"status"})).await;
    assert_eq!(st["ok"], true, "{st}");
    assert!(st.get("password").is_none(), "{st}");
    assert!(!st.to_string().contains(PASSWORD), "{st}");
    assert_eq!(std::fs::read(a.home.path().join("service.json")).unwrap(), before, "nothing changed");
    let log = wait_log(a.home.path(), "owner_only_refused", |v| v["cmd"] == "set_relay").await;
    assert!(!log.to_string().contains("evil"), "{log}");

    // The owner's token in the command does it too (the `rapp` CLI in the person's own terminal).
    let owner = std::fs::read_to_string(a.home.path().join("owner.token")).unwrap();
    let r = host.call(json!({"cmd":"show_key","owner":owner.trim()})).await;
    assert_eq!(r, json!({"ok":true,"key":key}));

    // The app: all of it, as before.
    assert!(app.call(json!({"cmd":"connect"})).await["text"].as_str().is_some_and(|t| !t.is_empty()));
    assert_eq!(app.call(json!({"cmd":"show_key"})).await, json!({"ok":true,"key":key}));
    assert_eq!(app.call(json!({"cmd":"status"})).await["password"], PASSWORD);
    assert_eq!(app.call(json!({"cmd":"set_password","password":"new-pass"})).await, json!({"ok":true}));
    assert_eq!(app.call(json!({"cmd":"status"})).await["password"], "new-pass");
}

/// The owner's token is a new one at every start, as `ipc.token`'s, and only its owner reads it.
#[tokio::test]
async fn the_owners_token_is_private_and_new_each_start() {
    let a = service().await;
    let p = a.home.path().join("owner.token");
    let t = std::fs::read_to_string(&p).unwrap();
    assert_eq!(t.trim().len(), 32, "{t}");
    assert_ne!(t.trim(), std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap().trim());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
