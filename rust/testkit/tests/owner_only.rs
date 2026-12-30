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

/// `rapp chat say --owner` (round-table spec §9 rule 6): a line said as the owner wants the owner's token. The Host, with
/// only `ipc.token`, is refused and nothing is sent as anybody's; with the token it goes on, as the owner's.
#[tokio::test]
async fn only_the_owner_says_a_line_as_the_owner() {
    let a = service().await;
    let mut host = as_host(&a).await;
    let say = json!({"cmd":"chat_say_owner","device":null,"text":"发吧"});
    assert_eq!(host.call(say.clone()).await, json!({"ok":false,"error":"owner only"}));
    let mut wrong = say.clone();
    wrong["owner"] = json!("00".repeat(16));
    assert_eq!(host.call(wrong).await, json!({"ok":false,"error":"owner only"}));
    wait_log(a.home.path(), "owner_only_refused", |v| v["cmd"] == "chat_say_owner").await;
    // With the owner's token: past the gate; here there is no Host to take it.
    let owner = std::fs::read_to_string(a.home.path().join("owner.token")).unwrap();
    let mut mine = say.clone();
    mine["owner"] = json!(owner.trim());
    let r = host.call(mine).await;
    assert_ne!(r["error"], "owner only", "{r}");
    assert!(!r.to_string().contains(owner.trim()), "the token never comes back: {r}");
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

/// Host-face spec §2.5, §9 F1: picking a candidate and sealing an identity card are the owner's. The Host, with only
/// `ipc.token`, is refused, by name and by `op`; `rapp host face seal` in its terminal (no owner's token to read) ends with 5.
#[tokio::test]
async fn only_the_owner_picks_and_seals_a_face() {
    let a = service().await;
    let mut host = as_host(&a).await;
    for cmd in [
        json!({"cmd":"host_face_seal","device":"591813612"}),
        json!({"cmd":"host_face_pick","device":"591813612","n":1}),
        json!({"cmd":"host_face_voice","device":"591813612"}),
        json!({"cmd":"rt_set_own","kind":"theme","op":"use","default":true}),
        json!({"cmd":"host_face","op":"seal","device":"591813612"}),
        json!({"cmd":"host_face","op":"pick","device":"591813612","n":1}),
        json!({"cmd":"host_face_pick","device":"591813612","n":4,"voice":true}),
    ] {
        assert_eq!(host.call(cmd.clone()).await, json!({"ok":false,"error":"owner only"}), "{cmd}");
    }
    // Reading is anybody's: here there is no center service, and no copy yet.
    let r = host.call(json!({"cmd":"host_face","op":"show","device":"591813612"})).await;
    assert_eq!((r["error"].clone(), r["center"].clone()), (json!("no card"), json!(false)), "{r}");

    // The Host's terminal: the owner's token cannot be read there.
    let local = tempfile::tempdir().unwrap();
    std::fs::write(local.path().join("owner.token"), "").unwrap();
    std::fs::copy(a.home.path().join("ipc.token"), local.path().join("ipc.token")).unwrap();
    let o = std::process::Command::new(cli_bin()).args(["host", "face", "seal", "591813612"]).env("RAPP_LOCAL", local.path()).output().unwrap();
    assert_eq!(o.status.code(), Some(5), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("只有东家能挑、能定下来"));
    let o = std::process::Command::new(cli_bin()).args(["host", "face", "pick", "591813612", "2", "--json"]).env("RAPP_LOCAL", local.path()).output().unwrap();
    assert_eq!(o.status.code(), Some(5));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["error"], "owner only");
}

/// Host-onboard spec §4 R4.2, T1: starting an onboarding, asking for three more and picking a voice are the owner's. The
/// Host, with only `ipc.token`, is refused, whatever it says; `rapp host onboard start` in its terminal (no owner's token to
/// read) ends with 5 and sends nothing.
#[tokio::test]
async fn only_the_owner_starts_an_onboarding_and_picks_a_voice() {
    let a = service().await;
    let mut host = as_host(&a).await;
    for cmd in [
        json!({"cmd":"host_onboard_start","device":"591813612"}),
        json!({"cmd":"host_onboard_start","device":"591813612","note":"先画脸","only":"face"}),
        json!({"cmd":"host_onboard_again","device":"591813612","which":"voice","words":"再沉一点"}),
        json!({"cmd":"host_face_pick","device":"591813612","n":4,"voice":true}),
        // A wrong owner's token is none.
        json!({"cmd":"host_onboard_start","device":"591813612","owner":"00".repeat(16)}),
        json!({"cmd":"host_onboard_again","device":"591813612","which":"face","owner":"00".repeat(16)}),
    ] {
        assert_eq!(host.call(cmd.clone()).await, json!({"ok":false,"error":"owner only"}), "{cmd}");
    }
    wait_log(a.home.path(), "owner_only_refused", |v| v["cmd"] == "host_onboard_start").await;

    let local = tempfile::tempdir().unwrap();
    std::fs::write(local.path().join("owner.token"), "").unwrap();
    std::fs::copy(a.home.path().join("ipc.token"), local.path().join("ipc.token")).unwrap();
    let rapp = |args: &[&str]| std::process::Command::new(cli_bin()).args(args).env("RAPP_LOCAL", local.path()).output().unwrap();
    let o = rapp(&["host", "onboard", "start", "591813612"]);
    assert_eq!(o.status.code(), Some(5), "{}", String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stderr).contains("只有东家能发起入职"));
    let o = rapp(&["host", "onboard", "again", "591813612", "face", "--json"]);
    assert_eq!(o.status.code(), Some(5));
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["error"], "owner only");
    let o = rapp(&["host", "face", "pick", "591813612", "4", "--voice"]);
    assert_eq!(o.status.code(), Some(5));
    assert!(String::from_utf8_lossy(&o.stderr).contains("只有东家能挑"));
}
