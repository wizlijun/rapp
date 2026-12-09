#![cfg(target_os = "macos")]
//! The login-window hand and the `spawn-host` relay, driven through the daemon's socket.

use common::*;
use serde_json::json;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

mod common;

#[test]
fn spawn_without_hand_fails_fast() {
    let h = H::start(Setup::default());
    let t = Instant::now();
    let s = h.spawn_req(&["desktop"]);
    let (v, fds, _) = spawn_reply(&s);
    assert!(t.elapsed() < Duration::from_secs(5));
    assert!(fds.is_empty());
    assert_eq!(v["ok"], json!(false));
    assert!(v["error"]
        .as_str()
        .unwrap()
        .contains("login window not ready"));
}

#[test]
fn spawn_via_hand() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let s = h.spawn_req(&["desktop", "--x"]);
    let m = hand.next();
    assert_eq!(m["args"], json!(["desktop", "--x"]));
    let id = m["spawn"].as_u64().unwrap();
    let mut child = std::process::Command::new("echo")
        .arg("hi")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let (i, o, e) = (
        child.stdin.take().unwrap(),
        child.stdout.take().unwrap(),
        child.stderr.take().unwrap(),
    );
    hand.send(
        json!({"spawned":id,"pid":child.id()}),
        &[i.as_raw_fd(), o.as_raw_fd(), e.as_raw_fd()],
    );
    drop((i, o, e));
    let (v, fds, leftover) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(true), "{v}");
    assert_eq!(v["pid"], json!(child.id()));
    assert_eq!(v["id"], json!(id));
    assert_eq!(fds.len(), 3);
    let mut fds = fds.into_iter();
    let (_stdin, stdout) = (fds.next().unwrap(), fds.next().unwrap());
    let mut out = String::new();
    std::fs::File::from(stdout)
        .read_to_string(&mut out)
        .unwrap();
    assert_eq!(out, "hi\n");
    let code = child.wait().unwrap().code().unwrap();
    hand.send(json!({"exited":id,"code":code}), &[]);
    assert_eq!(rest_lines(s, leftover), [json!({"exited":id,"code":0})]);
}

/// A sleeping child whose stdio the test hand passes on; killed on drop.
#[test]
fn spawn_close_sends_kill() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let (sl, files) = Sleeper::new();
    let (s, id, _) = spawn_ok(&h, &mut hand, &sl, &files);
    drop(s);
    assert_eq!(hand.next(), json!({"kill":id}));
}

#[test]
fn hand_drop_ends_spawns() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let (sl, files) = Sleeper::new();
    let (s, id, leftover) = spawn_ok(&h, &mut hand, &sl, &files);
    drop(hand);
    assert_eq!(rest_lines(s, leftover), [json!({"exited":id,"code":null})]);
    assert_eq!(h.status()["hand"], json!(false));
}

#[test]
fn hand_error_reply() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    hand.send(json!({"spawned":id,"error":"too many"}), &[]);
    let (v, fds, _) = spawn_reply(&s);
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"too many"}));
}

#[test]
fn spawn_too_many() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let mut held = Vec::new();
    let mut ids = Vec::new();
    for _ in 0..4 {
        held.push(h.spawn_req(&["desktop"]));
        ids.push(hand.next()["spawn"].as_u64().unwrap());
    }
    ids.dedup();
    assert_eq!(ids.len(), 4, "spawn ids must differ");
    let s = h.spawn_req(&["desktop"]);
    let (v, _, _) = spawn_reply(&s);
    assert_eq!(v, json!({"ok":false,"error":"too many"}));
}

#[test]
fn spawn_rejects_reserved_args() {
    let h = H::start(Setup::default());
    let _hand = h.hand();
    let s = h.spawn_req(&["daemon"]);
    let (v, _, _) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(false));
}

#[test]
fn spawn_reply_timeout_kills() {
    let h = H::start(Setup {
        spawn_timeout: Duration::from_millis(300),
        ..Setup::default()
    });
    let mut hand = h.hand();
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    let t = Instant::now();
    let (v, fds, _) = spawn_reply(&s);
    assert!(
        t.elapsed() >= Duration::from_millis(250),
        "{:?}",
        t.elapsed()
    );
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"login window not ready"}));
    assert_eq!(hand.next(), json!({"kill":id}));
}

#[test]
fn wrong_fd_count_drops_hand() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    let (sl, files) = Sleeper::new();
    hand.send(
        json!({"spawned":id,"pid":sl.0.id()}),
        &[files[0].as_raw_fd(), files[1].as_raw_fd()],
    );
    let (v, fds, _) = spawn_reply(&s);
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"login window not ready"}));
    let mut rest = String::new();
    hand.r.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "", "hand connection should be closed");
    assert_eq!(h.status()["hand"], json!(false));
}

#[test]
fn spawned_without_usable_fds_kills_host() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    // A pid but no descriptors.
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    hand.send(json!({"spawned":id,"pid":4242}), &[]);
    let (v, _, _) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(false), "{v}");
    assert_eq!(hand.next(), json!({"kill":id}));
    // A pid that does not fit a pid_t.
    let (sl, files) = Sleeper::new();
    let raw: Vec<i32> = files.iter().map(|f| f.as_raw_fd()).collect();
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    hand.send(json!({"spawned":id,"pid":1u64 << 40}), &raw);
    let (v, fds, _) = spawn_reply(&s);
    assert!(fds.is_empty());
    assert_eq!(v["ok"], json!(false), "{v}");
    assert_eq!(hand.next(), json!({"kill":id}));
    // The hand is still usable and descriptors still line up.
    let (_s, _, _) = spawn_ok(&h, &mut hand, &sl, &files);
}

#[test]
fn stray_fds_are_closed() {
    let h = H::start(Setup::default());
    let mut hand = h.hand();
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    let (r, w) = std::io::pipe().unwrap();
    let wfd = w.as_raw_fd();
    // An error reply that (wrongly) carries descriptors: the daemon must not keep them.
    hand.send(json!({"spawned":id,"error":"nope"}), &[wfd, wfd, wfd]);
    drop(w);
    let (v, fds, _) = spawn_reply(&s);
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"nope"}));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut r = r;
        let mut buf = Vec::new();
        let _ = tx.send(r.read_to_end(&mut buf).map(|_| buf.len()));
    });
    let got = rx.recv_timeout(Duration::from_secs(3));
    assert!(matches!(got, Ok(Ok(0))), "pipe still held open: {got:?}");
    // A later spawn gets its own descriptors, not the stray ones.
    let (sl, files) = Sleeper::new();
    let (_s, _, _) = spawn_ok(&h, &mut hand, &sl, &files);
}

// ---------------------------------------------------------------------------------------------
// spawn-screen-host: a hand in every session, the one on the screen starts the host
// ---------------------------------------------------------------------------------------------

const RELAY: &[&str] = &["serve", "--app", "desktop:", "--relay-input"];

/// `rapp-daemon daemon --screen-only`.
fn screen_only() -> Setup {
    Setup {
        screen_only: true,
        ..Setup::default()
    }
}

#[test]
fn screen_host_goes_to_the_hand_on_screen() {
    let h = H::start(screen_only());
    let mut login = h.hand();
    let mut other = h.hand_as(502);
    assert_eq!(h.status()["hands"], json!([0, 502]));
    h.set(|st| st.screen = Some(502));
    let s = h.screen_spawn_req(502, RELAY);
    let m = other.next();
    assert_eq!(m["args"], json!(RELAY));
    let id = m["spawn"].as_u64().unwrap();
    let (sl, files) = Sleeper::new();
    let raw: Vec<i32> = files.iter().map(|f| f.as_raw_fd()).collect();
    other.send(json!({"spawned":id,"pid":sl.0.id()}), &raw);
    let (v, fds, leftover) = spawn_reply(&s);
    assert_eq!(v, json!({"ok":true,"id":id,"pid":sl.0.id()}));
    assert_eq!(fds.len(), 3);
    login.quiet(Duration::from_millis(200));
    // The host's exit reaches the requester, as with spawn-host.
    other.send(json!({"exited":id,"code":0}), &[]);
    assert_eq!(rest_lines(s, leftover), [json!({"exited":id,"code":0})]);
}

/// Full system mode keeps its old surface: no spawn-screen-host, and spawn-host only ever goes to
/// the login window's hand, whatever other slots hold.
#[test]
fn full_system_mode_unchanged() {
    let h = H::start(Setup::default());
    let mut login = h.hand();
    // (The test peer is `root_uid`, so it may fill another slot here; production refuses that.)
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(502));
    let (v, fds, _) = spawn_reply(&h.screen_spawn_req(502, RELAY));
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"not the screen daemon"}));
    let (sl, files) = Sleeper::new();
    let (_s, _, _) = spawn_ok(&h, &mut login, &sl, &files);
    other.quiet(Duration::from_millis(200));
}

#[test]
fn screen_host_on_the_login_window() {
    let h = H::start(screen_only());
    let mut login = h.hand();
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(0));
    let s = h.screen_spawn_req(0, RELAY);
    let id = login.next()["spawn"].as_u64().unwrap();
    let (sl, files) = Sleeper::new();
    let raw: Vec<i32> = files.iter().map(|f| f.as_raw_fd()).collect();
    login.send(json!({"spawned":id,"pid":sl.0.id()}), &raw);
    let (v, fds, _) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(true), "{v}");
    assert_eq!(fds.len(), 3);
    other.quiet(Duration::from_millis(200));
}

#[test]
fn screen_host_refused_when_not_on_screen() {
    let h = H::start(screen_only());
    let mut login = h.hand();
    let mut other = h.hand_as(502);
    for screen in [Some(0), Some(503), None] {
        h.set(|st| st.screen = screen);
        let (v, fds, _) = spawn_reply(&h.screen_spawn_req(502, RELAY));
        assert!(fds.is_empty());
        assert_eq!(
            v,
            json!({"ok":false,"error":"not on the screen"}),
            "{screen:?}"
        );
    }
    h.set(|st| st.screen = Some(502));
    let (v, _, _) = spawn_reply(&h.screen_spawn_req(0, RELAY));
    assert_eq!(v, json!({"ok":false,"error":"not on the screen"}));
    other.quiet(Duration::from_millis(100));
    login.quiet(Duration::from_millis(100));
}

#[test]
fn screen_host_not_ready_without_hand() {
    let h = H::start(screen_only());
    let mut login = h.hand();
    h.set(|st| st.screen = Some(502));
    let t = Instant::now();
    let (v, fds, _) = spawn_reply(&h.screen_spawn_req(502, RELAY));
    assert!(t.elapsed() < Duration::from_secs(5));
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"screen session not ready"}));
    login.quiet(Duration::from_millis(100));
    // A hand that left takes its slot with it.
    let other = h.hand_as(502);
    drop(other);
    h.wait_status("without hand 502", |v| v["hands"] == json!([0]));
    let (v, _, _) = spawn_reply(&h.screen_spawn_req(502, RELAY));
    assert_eq!(v, json!({"ok":false,"error":"screen session not ready"}));
    // The login window without a hand keeps the text prelogin and the service know.
    drop(login);
    h.wait_status("without hand 0", |v| v["hands"] == json!([]));
    h.set(|st| st.screen = Some(0));
    let (v, _, _) = spawn_reply(&h.screen_spawn_req(0, RELAY));
    assert_eq!(v, json!({"ok":false,"error":"login window not ready"}));
}

#[test]
fn screen_host_needs_relay_input() {
    let h = H::start(screen_only());
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(502));
    let (v, _, _) = spawn_reply(&h.screen_spawn_req(502, &["serve", "--app", "desktop:"]));
    assert_eq!(v["ok"], json!(false), "{v}");
    other.quiet(Duration::from_millis(100));
}

/// The token travels in `env` to the hand; only RAPP_TOKEN may.
#[test]
fn screen_host_env_reaches_the_hand() {
    let h = H::start(screen_only());
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(502));
    let args = ["serve", "--app", "desktop:", "--relay-input", "--token-env", "RAPP_TOKEN"];
    let s = h.screen_spawn_req_env(502, &args, json!({"RAPP_TOKEN":"t"}));
    let m = other.next();
    assert_eq!(m["args"], json!(args));
    assert_eq!(m["env"], json!({"RAPP_TOKEN":"t"}));
    drop(s);
    // Without env the line has none (older hands read the same).
    let s = h.screen_spawn_req(502, RELAY);
    let m = loop {
        let m = other.next();
        if m.get("spawn").is_some() {
            break m;
        }
    };
    assert!(m.get("env").is_none(), "{m}");
    drop(s);
    let (v, fds, _) = spawn_reply(&h.screen_spawn_req_env(502, RELAY, json!({"PATH":"/tmp"})));
    assert!(fds.is_empty());
    assert_eq!(v, json!({"ok":false,"error":"env not allowed"}));
}

/// A screen host ends once its session leaves the screen (another session is on it).
#[test]
fn screen_host_killed_when_its_session_leaves() {
    let h = H::start(screen_only());
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(502));
    let s = h.screen_spawn_req(502, RELAY);
    let id = other.next()["spawn"].as_u64().unwrap();
    let (sl, files) = Sleeper::new();
    let raw: Vec<i32> = files.iter().map(|f| f.as_raw_fd()).collect();
    other.send(json!({"spawned":id,"pid":sl.0.id()}), &raw);
    let (v, _fds, leftover) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(true), "{v}");
    // Unknown (mid-switch): nothing happens.
    h.set(|st| st.screen = None);
    other.quiet(Duration::from_millis(200));
    // Another session on the screen: one kill.
    h.set(|st| st.screen = Some(0));
    assert_eq!(other.next(), json!({"kill":id}));
    other.quiet(Duration::from_millis(200));
    other.send(json!({"exited":id,"code":null}), &[]);
    assert_eq!(rest_lines(s, leftover), [json!({"exited":id,"code":null})]);
    assert!(h.log().contains("left the screen"), "{}", h.log());
}

#[test]
fn screen_only_never_starts_prelogin() {
    let h = H::start(Setup {
        screen_only: true,
        console: Console::LoginWindow,
        session: false,
        ..Setup::default()
    });
    h.wait_log("screen only");
    h.assert_no_launch_beyond(0, Duration::from_millis(400));
    assert_eq!(h.status()["prelogin"]["running"], json!(false));
    // No prelogin spawns (updates: tests/daemon.rs screen_only_takes_updates_from_the_owner).
    let (v, _) = h.ask(json!({"cmd":"spawn-host","args":["desktop"]}));
    assert_eq!(v, json!({"ok":false,"error":"screen only"}));
    assert!(h.runner.calls().is_empty(), "{:?}", h.runner.calls());    // The screen host still works.
    let mut other = h.hand_as(502);
    h.set(|st| st.screen = Some(502));
    let s = h.screen_spawn_req(502, RELAY);
    assert_eq!(other.next()["args"], json!(RELAY));
    drop(s);
}
