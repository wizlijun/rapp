#![cfg(target_os = "macos")]
//! The root daemon's watch loop and prelogin child, driven through its socket.

use common::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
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
    assert_eq!(keys, ["HOME", "PATH", "RAPP_HOME", "RAPP_LOG_DIR", "RAPP_MARKER_DIR", "RAPP_SEC_EVENTS_DIR"]);
    assert!(env.contains("HOME=/var/root\n"));
    // Its security event ledger is in the support dir, made before the child starts; never under the owner's
    // data root, which root only reads.
    let sec = h.dir.path().join("support/sec");
    assert!(env.contains(&format!("RAPP_SEC_EVENTS_DIR={}\n", sec.display())));
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&sec).unwrap().permissions().mode() & 0o777, 0o700);
    }
    assert!(!h.home.join("rapp/local/sec").exists());
    // The owner's config dir, where the public-computer marker is: root's own `HOME` would point elsewhere.
    assert!(env.contains(&format!(
        "RAPP_MARKER_DIR={}\n",
        h.home.join("Library/Application Support/rapp").display()
    )));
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
            "hands": [],
            "owner_online": false,
            "update": null,
            "previous": null,
            "update_url": rapp_update::DEFAULT_URL,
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

/// Any local user can send garbage: the log keeps one line per 10 s, not one per connection.
#[test]
fn bad_requests_are_logged_once_per_window() {
    let h = H::start(Setup::default());
    for _ in 0..20 {
        let (v, _) = h.ask(json!({"cmd":"nope"}));
        assert_eq!(v["ok"], json!(false));
    }
    assert_eq!(h.log().matches("bad request from").count(), 1, "{}", h.log());
}

/// Whether the daemon has closed `s`, waiting up to `wait` for it. macOS will not set a timeout on a socket that is
/// closed already (EINVAL): that one is closed.
fn closed_within(s: &mut std::os::unix::net::UnixStream, wait: Duration) -> bool {
    use std::io::Read;
    if s.set_read_timeout(Some(wait)).is_err() {
        return true;
    }
    match s.read(&mut [0u8; 16]) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut),
    }
}

/// Long enough for anything the daemon does at once, however busy the machine.
const WAIT: Duration = Duration::from_secs(10);

/// A connection the daemon may close the moment it takes it (past the cap of idle ones), so no timeout is set here:
/// macOS will not set one on a socket that is closed already (EINVAL). `closed_within` sets its own.
fn connect_maybe_closed(h: &H) -> std::os::unix::net::UnixStream {
    std::os::unix::net::UnixStream::connect(&h.sock).unwrap()
}

/// Until a `status` is answered: connections may still be closing.
fn wait_status_ok(h: &H, what: &str) {
    let deadline = Instant::now() + WAIT;
    loop {
        let mut s = connect_maybe_closed(h);
        let mut line = String::new();
        if s.set_read_timeout(Some(WAIT)).is_ok() && s.write_all(b"{\"cmd\":\"status\"}\n").is_ok() {
            let _ = BufReader::new(s).read_line(&mut line);
        }
        if line.contains("\"ok\":true") {
            return;
        }
        assert!(Instant::now() < deadline, "status never answered {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// F1: at most 64 connections may sit without a first line; more are closed at once, and an
/// authenticated long-lived connection (hello) does not use one of the 64. A slot comes back when its connection goes.
#[test]
fn idle_connections_are_capped() {
    // Far beyond the test: no idle connection times out while it runs, so a close here is the cap's, however slow
    // the machine is.
    let h = H::start(Setup {
        first_line_timeout: Duration::from_secs(600),
        ..Setup::default()
    });
    let (v, _hello) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    let mut idle: Vec<_> = (0..64).map(|_| connect_maybe_closed(&h)).collect();
    let mut extra = connect_maybe_closed(&h);
    assert!(closed_within(&mut extra, WAIT), "the 65th idle connection was kept");
    // Taken in order: the 64th was in before the 65th was turned away, and nothing but its timeout would close it.
    assert!(!closed_within(idle.last_mut().unwrap(), Duration::from_millis(100)), "the 64th idle connection was closed");
    assert!(h.log().contains("too many connections"), "{}", h.log());
    drop(idle);
    wait_status_ok(&h, "after the idle connections went");
}

/// An idle connection is closed once the first-line timeout is up, and its slot comes back then.
#[test]
fn idle_connections_time_out() {
    let first_line = Duration::from_millis(500);
    let h = H::start(Setup {
        first_line_timeout: first_line,
        ..Setup::default()
    });
    let started = Instant::now();
    let mut idle: Vec<_> = (0..64).map(|_| connect_maybe_closed(&h)).collect();
    for (n, s) in idle.iter_mut().enumerate() {
        assert!(closed_within(s, WAIT), "idle connection {n} was kept past its timeout");
    }
    // The daemon's clock starts when it takes the connection, after it was made.
    assert!(started.elapsed() >= first_line, "closed before the timeout: {:?}", started.elapsed());
    // Each slot is given back before its connection is closed.
    let (v, _) = h.ask(json!({"cmd":"status"}));
    assert_eq!(v["ok"], json!(true), "{v}");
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

// ---------------------------------------------------------------------------------------------
// Updates (design §8)
// ---------------------------------------------------------------------------------------------

fn fetch(h: &H) -> Value {
    h.ask(json!({"cmd":"fetch-update","version":NEW_VERSION})).0
}

fn apply(h: &H) -> Value {
    h.ask(json!({"cmd":"apply-update","version":NEW_VERSION})).0
}

fn has(app: &Path, marker: &str) -> bool {
    app.join("Contents").join(marker).exists()
}

#[test]
fn apply_refuses_other_signer() {
    let h = H::start(Setup {
        new_dr: "dr-someone-else",
        ..Setup::default()
    });
    assert_eq!(fetch(&h), json!({"ok":true}));
    let st = h.wait_status("failed", |v| v["update"]["phase"] == "failed");
    assert_eq!(
        st["update"],
        json!({"version":NEW_VERSION,"phase":"failed","progress":0,
               "error":"signer changed","code":"manual_install"})
    );
    let refused = json!({"ok":false,"error":"signer changed","code":"manual_install"});
    assert_eq!(apply(&h), refused);
    assert_eq!(fetch(&h), refused, "a second fetch answers at once");
    assert!(has(&h.app, "marker-old") && !has(&h.app, "marker-new"));
    assert!(!h.support.join("previous").exists());
    assert!(h.ran(rapp_svc_macos::update::LAUNCHCTL).is_empty());
    assert!(!h.task.as_ref().unwrap().is_finished());
}

/// sf-clock (东家 12-26): codesign says the new version's signature is from the future (this Mac's clock is behind).
/// That is the clock, not another signer: nothing goes in, it is not refused for good, and a later fetch looks again.
#[test]
fn a_postdated_signature_is_the_clock_not_another_signer() {
    let h = H::start(Setup {
        new_dr: "fail:postdated timestamp or bad system clock",
        ..Setup::default()
    });
    assert_eq!(fetch(&h), json!({"ok":true}));
    let st = h.wait_status("failed", |v| v["update"]["phase"] == "failed");
    let u = &st["update"];
    assert!(u["error"].as_str().unwrap().starts_with("这台电脑的时间不对，"), "{u}");
    assert_eq!(u["error_codes"][0]["code"], "upd_clock_wrong", "{u}");
    assert!(u["code"].is_null(), "not manual_install: {u}");
    assert_eq!(fetch(&h), json!({"ok":true}), "not refused: a later fetch looks again");
    h.wait_status("failed again", |v| v["update"]["phase"] == "failed");
    assert!(has(&h.app, "marker-old") && !has(&h.app, "marker-new"));
    assert!(h.ran(rapp_svc_macos::update::LAUNCHCTL).is_empty());
}

#[test]
fn apply_swaps_and_keeps_previous() {
    let h = H::start(Setup::default());
    assert_eq!(apply(&h)["ok"], json!(false), "nothing downloaded yet");
    assert_eq!(fetch(&h), json!({"ok":true}));
    let st = h.wait_status("ready", |v| v["update"]["phase"] == "ready");
    assert_eq!(
        st["update"],
        json!({"version":NEW_VERSION,"phase":"ready","progress":100})
    );
    assert_eq!(apply(&h), json!({"ok":true}));
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-new") && !has(&h.app, "marker-old"));
    let prev = h.support.join("previous/rapp.backup");
    assert!(has(&prev, "marker-old"));
    let kick = h.ran(rapp_svc_macos::update::LAUNCHCTL);
    assert_eq!(
        kick,
        [vec![
            "kickstart".to_string(),
            "-k".into(),
            format!("gui/{}/com.rapp.service", my_uid())
        ]]
    );
    assert!(h.log().contains("restarting after update"), "{}", h.log());
}

/// The screen-only daemon owns the app as root too, so the owner's service updates through it.
#[test]
fn screen_only_takes_updates_from_the_owner() {
    let h = H::start(Setup {
        screen_only: true,
        ..Setup::default()
    });
    assert_eq!(fetch(&h), json!({"ok":true}));
    h.wait_status("ready", |v| v["update"]["phase"] == "ready");
    assert_eq!(apply(&h), json!({"ok":true}));
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-new") && !has(&h.app, "marker-old"));
    assert_eq!(
        h.ran(rapp_svc_macos::update::LAUNCHCTL),
        [vec![
            "kickstart".to_string(),
            "-k".into(),
            format!("gui/{}/com.rapp.service", my_uid())
        ]]
    );
}

/// Rollback too, and still never prelogin.
#[test]
fn screen_only_rolls_back() {
    let h = H::start(Setup {
        screen_only: true,
        ..Setup::default()
    });
    let prev = h.support.join("previous/rapp.backup/Contents");
    std::fs::create_dir_all(&prev).unwrap();
    std::fs::write(prev.join("marker-prev"), "").unwrap();
    let (v, _) = h.ask(json!({"cmd":"rollback"}));
    assert_eq!(v, json!({"ok":true}));
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-prev"));
    assert!(h.launches().is_empty());
}

#[test]
fn rollback_swaps_back() {
    let h = H::start(Setup::default());
    let (v, _) = h.ask(json!({"cmd":"rollback"}));
    assert_eq!(v, json!({"ok":false,"error":"没有上一版","error_codes":[{"code":"no_previous","args":{}}]}));
    let prev = h.support.join("previous/rapp.backup/Contents");
    std::fs::create_dir_all(&prev).unwrap();
    std::fs::write(prev.join("marker-prev"), "").unwrap();
    assert_eq!(h.status()["previous"], json!("0.0.1"));
    let (v, _) = h.ask(json!({"cmd":"rollback"}));
    assert_eq!(v, json!({"ok":true}));
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-prev"));
    assert!(has(&h.support.join("previous/rapp.backup"), "marker-old"));
    assert_eq!(h.ran(rapp_svc_macos::update::LAUNCHCTL).len(), 1);
}

#[test]
fn no_login_checks_hourly() {
    let h = H::start(Setup {
        update_tick: Duration::from_millis(200),
        ..Setup::default()
    });
    h.wait_launches(1, Duration::from_secs(5));
    h.wait_exit(Duration::from_secs(5));
    assert!(manifest_fetches(&h) >= 1);
    assert!(has(&h.app, "marker-new"));
    assert!(has(&h.support.join("previous/rapp.backup"), "marker-old"));
    assert!(
        h.ran(rapp_svc_macos::update::LAUNCHCTL).is_empty(),
        "nobody logged in: no kickstart"
    );

    let off = H::start(Setup {
        update_tick: Duration::from_millis(200),
        auto_update: Some(false),
        ..Setup::default()
    });
    off.wait_launches(1, Duration::from_secs(5));
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(manifest_fetches(&off), 0);
    assert!(has(&off.app, "marker-old"));

    // Someone logged in (prelogin not wanted): no check either.
    let busy = H::start(Setup {
        update_tick: Duration::from_millis(200),
        session: true,
        console: Console::Owner,
        ..Setup::default()
    });
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(manifest_fetches(&busy), 0);
}

fn manifest_fetches(h: &H) -> usize {
    h.ran(&rapp_update::runner::curl())
        .iter()
        .filter(|a| a.iter().any(|x| x.ends_with("latest.json.tmp")))
        .count()
}

/// A remote session at the login window (a live spawned host) holds the hourly update off.
#[test]
fn no_login_check_waits_for_live_hosts() {
    let h = H::start(Setup {
        update_tick: Duration::from_millis(1000),
        ..Setup::default()
    });
    let mut hand = h.hand();
    let (sl, files) = Sleeper::new();
    let (s, _id, _) = spawn_ok(&h, &mut hand, &sl, &files);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(manifest_fetches(&h), 0, "host live: no check");
    assert!(has(&h.app, "marker-old"));
    drop(s);
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-new"), "checked once the host ended");
}

/// The owner logs in while the hourly update downloads: nothing is swapped, it stays ready.
#[test]
fn login_during_auto_update_does_not_swap() {
    let h = H::start(Setup {
        update_tick: Duration::from_millis(200),
        login_during_fetch: true,
        ..Setup::default()
    });
    h.wait_log("not swapped");
    assert!(has(&h.app, "marker-old") && !has(&h.app, "marker-new"));
    assert!(!h.support.join("previous").exists());
    let st = h.status();
    assert_eq!(st["update"]["phase"], json!("ready"), "{st}");
    assert!(!h.task.as_ref().unwrap().is_finished(), "no restart");
    // The owner's service takes it from here: apply without another download.
    assert_eq!(apply(&h), json!({"ok":true}));
    h.wait_exit(Duration::from_secs(5));
    assert!(has(&h.app, "marker-new"));
}

/// The cache lives under the support dir, made private by the daemon.
#[test]
fn cache_under_support_dir() {
    use std::os::unix::fs::MetadataExt;
    let h = H::start(Setup::default());
    assert_eq!(fetch(&h), json!({"ok":true}));
    h.wait_status("ready", |v| v["update"]["phase"] == "ready");
    for p in [h.support.join("cache"), h.cache.clone()] {
        assert_eq!(std::fs::symlink_metadata(&p).unwrap().mode() & 0o777, 0o700);
    }
}

/// A support dir others can write is refused before anything is downloaded.
#[test]
fn fetch_refuses_writable_support_dir() {
    use std::os::unix::fs::PermissionsExt;
    let h = H::start(Setup::default());
    std::fs::set_permissions(&h.support, std::fs::Permissions::from_mode(0o777)).unwrap();
    assert_eq!(fetch(&h), json!({"ok":true}));
    let st = h.wait_status("failed", |v| v["update"]["phase"] == "failed");
    assert!(
        st["update"]["error"].as_str().unwrap().contains("别人能写"),
        "{st}"
    );
    assert_eq!(manifest_fetches(&h), 0);
    assert!(!h.support.join("cache").exists());
}

fn zip_downloads(h: &H) -> usize {
    h.ran(&rapp_update::runner::curl())
        .iter()
        .filter(|a| a.iter().any(|x| x.ends_with(".zip.part")))
        .count()
}

/// A version refused for its signer is not downloaded again by the hourly check.
#[test]
fn hourly_check_skips_refused_version() {
    let h = H::start(Setup {
        new_dr: "dr-someone-else",
        update_tick: Duration::from_millis(200),
        ..Setup::default()
    });
    h.wait_status("failed", |v| v["update"]["code"] == "manual_install");
    let before = manifest_fetches(&h);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while manifest_fetches(&h) < before + 2 {
        assert!(std::time::Instant::now() < deadline, "hourly check stopped");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(zip_downloads(&h), 1, "refused once, never downloaded again");
    h.wait_log("refused before (signer changed)");
    assert!(has(&h.app, "marker-old"));
}

/// `status` reads the previous version once (`plutil` as root), not on every call.
#[test]
fn status_reads_previous_version_once() {
    let h = H::start(Setup::default());
    std::fs::create_dir_all(h.support.join("previous/rapp.backup/Contents")).unwrap();
    let plutil = || h.ran(rapp_update::runner::PLUTIL).len();
    assert_eq!(h.status()["previous"], json!("0.0.1"));
    let after_first = plutil();
    assert_eq!(after_first, 1);
    for _ in 0..3 {
        assert_eq!(h.status()["previous"], json!("0.0.1"));
    }
    assert_eq!(plutil(), after_first, "cached");
}

// ---------------------------------------------------------------------------------------------
// set-owner (design §5.2)
// ---------------------------------------------------------------------------------------------

#[test]
fn set_owner_writes_the_file_and_moves_prelogin() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(5));
    assert_eq!(Path::new(&l[0].rapp_home), h.home.join("rapp"));
    let home2 = h.dir.path().join("home2");
    std::fs::create_dir_all(&home2).unwrap();
    h.set(|s| {
        // Looked up case-insensitively, like the directory service: the canonical name is kept.
        s.users.push(("Other".into(), 600, "other".into()));
        s.homes.insert(600, home2.clone());
    });
    let (v, _) = h.ask(json!({"cmd":"set-owner","name":"Other"}));
    assert_eq!(
        v,
        json!({"ok": true, "owner": {"uid": 600, "name": "other"}})
    );
    let owner_file = h.dir.path().join("owner");
    assert_eq!(
        std::fs::read_to_string(&owner_file).unwrap(),
        "uid=600\nname=other\n"
    );
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&owner_file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);
    // No temp file left beside it.
    let names: Vec<String> = std::fs::read_dir(h.dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("owner"))
        .collect();
    assert_eq!(names, ["owner"]);
    // The owner is the new one at once (auth reads it), and prelogin restarts on their data root.
    assert_eq!(h.status()["owner"], json!({"uid": 600, "name": "other"}));
    let l = h.wait_launches(2, Duration::from_secs(5));
    assert_eq!(Path::new(&l[1].rapp_home), home2.join("rapp"));
    assert!(
        !alive(l[0].pid),
        "the old owner's prelogin is still running"
    );
    h.wait_status("on the new data root", |st| {
        st["data_root"] == json!(home2.join("rapp").display().to_string())
            && st["prelogin"]["running"] == json!(true)
    });
}

/// F4: the old owner is still logged in (their service holds a hello) when `rapp owner` names
/// someone else. Only the new owner's hello counts: prelogin for the new owner starts on the
/// next tick, and the old owner's hello is closed.
#[test]
fn set_owner_while_the_old_owner_is_online() {
    use std::io::Read;
    let h = H::start(Setup {
        console: Console::Other,
        ..Setup::default()
    });
    h.wait_launches(1, Duration::from_secs(5));
    let (v, mut old_hello) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    assert_eq!(h.status()["owner_online"], json!(true));
    let home2 = h.dir.path().join("home2");
    std::fs::create_dir_all(&home2).unwrap();
    h.set(|s| {
        s.users.push(("other".into(), 600, "other".into()));
        s.homes.insert(600, home2.clone());
    });
    let (v, _) = h.ask(json!({"cmd":"set-owner","name":"other"}));
    assert_eq!(v["ok"], json!(true), "{v}");
    let l = h.wait_launches(2, Duration::from_secs(3));
    assert_eq!(Path::new(&l[1].rapp_home), home2.join("rapp"));
    assert_eq!(h.status()["owner_online"], json!(false));
    // (connect() set a 5 s read timeout.)
    assert_eq!(old_hello.read(&mut [0u8; 8]).unwrap(), 0, "the old owner's hello stayed open");
    assert!(h.log().contains("no longer the owner"), "{}", h.log());
}

#[test]
fn set_owner_refuses_unknown_and_system_users() {
    let h = H::start(Setup::default());
    h.set(|s| {
        s.users.push(("daemon".into(), 1, "daemon".into()));
        s.users.push(("svc".into(), 500, "svc".into()));
    });
    for name in ["nobody-here", "daemon", "svc", "", "a\nuid=0", "../x"] {
        let (v, _) = h.ask(json!({"cmd":"set-owner","name":name}));
        assert_eq!(v, json!({"ok":false,"error":"no such user"}), "{name:?}");
    }
    assert_eq!(
        std::fs::read_to_string(h.dir.path().join("owner")).unwrap(),
        format!("uid={}\nname=me\n", my_uid())
    );
    assert_eq!(h.status()["owner"]["name"], json!("me"));
}

#[test]
fn set_owner_refuses_a_writable_dir() {
    use std::os::unix::fs::PermissionsExt;
    let h = H::start(Setup::default());
    h.set(|s| s.users.push(("other".into(), 600, "other".into())));
    let d = h.dir.path();
    std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o777)).unwrap();
    let (v, _) = h.ask(json!({"cmd":"set-owner","name":"other"}));
    std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(v["ok"], json!(false), "{v}");
    assert!(v["error"].as_str().unwrap().contains("别人能写"), "{v}");
    assert_eq!(
        std::fs::read_to_string(d.join("owner")).unwrap(),
        format!("uid={}\nname=me\n", my_uid())
    );
}
