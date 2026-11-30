#![cfg(target_os = "macos")]
//! The root daemon's watch loop and prelogin child, driven through its socket.

use common::*;
use serde_json::{json, Value};
use std::path::Path;
use std::time::{Duration, Instant};

mod common;

#[test]
fn starts_prelogin_at_login_window() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert_eq!(l[0].args, ["--prelogin", "--resident", "system"]);
    assert_eq!(Path::new(&l[0].rapp_home), h.home.join("rapp"));
    let env = std::fs::read_to_string(h.dir.path().join(format!("env.{}", l[0].pid))).unwrap();
    let mut keys: Vec<&str> = env
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, _)| k))
        .filter(|k| !matches!(*k, "PWD" | "SHLVL" | "_" | "OLDPWD"))
        .collect();
    keys.sort();
    assert_eq!(keys, ["HOME", "PATH", "RAPP_HOME", "RAPP_LOG_DIR"]);
    assert!(env.contains("HOME=/var/root\n"));
    assert!(env.contains("PATH=/usr/bin:/bin:/usr/sbin:/sbin\n"));
    assert!(env.contains(&format!(
        "RAPP_LOG_DIR={}\n",
        h.dir.path().join("logs").display()
    )));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let log =
            std::fs::read_to_string(h.dir.path().join("logs/prelogin.log")).unwrap_or_default();
        if log.contains("started") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "child stdout not in prelogin.log"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    h.assert_no_launch_beyond(1, Duration::from_millis(200));
}

#[test]
fn occupied_when_other_user() {
    let h = H::start(Setup {
        console: Console::Other,
        ..Setup::default()
    });
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert_eq!(
        l[0].args,
        ["--prelogin", "--occupied", "--resident", "system"]
    );
}

#[test]
fn occupied_change_restarts_child() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert_eq!(l[0].args, ["--prelogin", "--resident", "system"]);
    h.set(|s| s.console = Console::Other);
    let l = h.wait_launches(2, Duration::from_secs(5));
    assert_eq!(
        l[1].args,
        ["--prelogin", "--occupied", "--resident", "system"]
    );
    assert!(!alive(l[0].pid), "old child left running");
}

#[test]
fn owner_on_console_stops_prelogin() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    h.set(|s| s.console = Console::Owner);
    let deadline = Instant::now() + Duration::from_secs(5);
    while alive(l[0].pid) {
        assert!(Instant::now() < deadline, "prelogin not stopped");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.assert_no_launch_beyond(1, Duration::from_millis(200));
}

#[test]
fn hello_stops_prelogin_before_ok() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert!(alive(l[0].pid));
    let (v, conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    assert!(!alive(l[0].pid), "prelogin still alive when hello got ok");
    assert_eq!(h.status()["owner_online"], json!(true));
    // While the owner's service stays connected, nothing comes back.
    h.assert_no_launch_beyond(1, Duration::from_millis(400));
    drop(conn);
}

#[test]
fn grace_after_owner_disconnect() {
    let h = H::start(Setup::default());
    h.wait_launches(1, Duration::from_secs(5));

    // Owner logs in: session up, service says hello, later drops the socket.
    h.set(|s| s.session = true);
    let (v, conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    drop(conn);
    h.assert_no_launch_beyond(1, Duration::from_secs(1));
    assert_eq!(h.status()["owner_online"], json!(false));
    h.set(|s| s.session = false);
    let l = h.wait_launches(2, Duration::from_secs(5));

    // Without a session the grace alone holds prelogin back after a disconnect.
    let (v, conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    assert!(!alive(l[1].pid));
    drop(conn);
    h.wait_launches(3, GRACE + Duration::from_secs(5));
    let gone = *h.log_times("owner service disconnected").last().unwrap();
    let back = h.log_times("prelogin started")[2];
    let grace = GRACE.as_millis() as u64;
    assert!(
        back >= gone + grace,
        "prelogin back {}ms after the disconnect, grace {grace}ms",
        back.saturating_sub(gone)
    );
}

#[test]
fn no_owner_idles() {
    for case in ["missing", "garbage", "no-home"] {
        let h = H::start(Setup {
            owner: match case {
                "missing" => None,
                "garbage" => Some("not an owner file".into()),
                _ => Setup::default().owner,
            },
            has_home: case != "no-home",
            ..Setup::default()
        });
        let log = h.wait_log("owner");
        h.assert_no_launch_beyond(0, POLL * 8);
        assert!(log.contains("idle"), "{case}: {log}");
        let st = h.status();
        assert_eq!(st["prelogin"]["running"], json!(false), "{case}");
        if case != "no-home" {
            assert_eq!(st["owner"], Value::Null, "{case}");
        }
    }
}

#[test]
fn unreadable_root_idles() {
    let h = H::start(Setup {
        readable: false,
        ..Setup::default()
    });
    let root = h.home.join("rapp");
    h.wait_log(&root.display().to_string());
    h.assert_no_launch_beyond(0, POLL * 8);
    assert_eq!(h.status()["data_readable"], json!(false));
    h.set(|s| s.readable = true);
    h.wait_launches(1, Duration::from_secs(5));
}

#[test]
fn prelogin_backoff() {
    let h = H::start(Setup {
        script: Script::Exit1,
        ..Setup::default()
    });
    h.wait_launches(4, Duration::from_secs(5));
    // Gaps in the daemon's own clock: start → (child exits) → backoff → next start.
    let t = h.log_times("prelogin started");
    let gaps: Vec<u64> = t.windows(2).map(|w| w[1] - w[0]).take(3).collect();
    assert_eq!(gaps.len(), 3, "{}", h.log());
    for (i, g) in gaps.iter().enumerate() {
        let want = BACKOFF.as_millis() as u64 * (1 << i);
        assert!(
            *g + 1 >= want && *g < want + 2000,
            "gap {i} = {g}ms, want ~{want}ms ({gaps:?})"
        );
    }
}

#[test]
fn status_shape() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    let deadline = Instant::now() + Duration::from_secs(5);
    let st = loop {
        let st = h.status();
        if st["prelogin"]["running"] == json!(true) {
            break st;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(
        st,
        json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "owner": {"uid": my_uid(), "name": "me"},
            "data_root": h.home.join("rapp").display().to_string(),
            "data_readable": true,
            "prelogin": {"running": true, "pid": l[0].pid, "occupied": false},
            "hand": false,
            "owner_online": false,
        })
    );
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&h.sock).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o666);
}

#[test]
fn bad_request_is_answered() {
    let h = H::start(Setup::default());
    let (v, _) = h.ask(json!({"cmd":"nope"}));
    assert_eq!(v["ok"], json!(false));
    // Owner-only and root-only checks still apply through the socket.
    let h2 = H::start(Setup {
        owner: Some("uid=4242\nname=x\n".into()),
        ..Setup::default()
    });
    let (v, _) = h2.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":false,"error":"owner only"}));
}

#[test]
fn hello_right_after_start() {
    // The first state read is slow; the owner's service says hello before it could finish.
    let h = H::start(Setup {
        slow_gather: Duration::from_millis(300),
        ..Setup::default()
    });
    let (v, _conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
}

#[test]
fn shutdown_stops_prelogin() {
    let mut h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert!(alive(l[0].pid));
    h.shutdown().unwrap();
    assert!(!alive(l[0].pid), "prelogin outlived the daemon");
    assert!(h.log().contains("shutting down"), "{}", h.log());
    assert!(!h.sock.exists(), "socket left behind");
}
