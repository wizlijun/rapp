#![cfg(target_os = "macos")]
//! The hand, driven by a test daemon that speaks the hand protocol.

use rapp_svc_macos::agent::{hand_with, HandOpts};
use rapp_svc_macos::fdpass::recv_fds;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const OPTS: HandOpts = HandOpts {
    backoff_first: Duration::from_millis(50),
    backoff_max: Duration::from_millis(200),
    kill_grace: Duration::from_millis(500),
};

fn script(dir: &Path, body: &str) -> PathBuf {
    let p = dir.join("host.sh");
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    // First exec of a new script can stall on macOS; pay for it here.
    let st = std::process::Command::new(&p).arg("warm").status().unwrap();
    let _ = st;
    p
}

struct TestDaemon {
    s: UnixStream,
    buf: Vec<u8>,
    fds: Vec<OwnedFd>,
}

/// Runs the hand on its own runtime; dropping this stops the hand (and its retries).
struct HandRt(Option<tokio::runtime::Runtime>);

impl Drop for HandRt {
    fn drop(&mut self) {
        if let Some(rt) = self.0.take() {
            rt.shutdown_background();
        }
    }
}

fn start_with(dir: &Path, host: PathBuf, opts: HandOpts, bind: bool) -> (UnixListener, HandRt) {
    let sock = dir.join("d.sock");
    let l = if bind {
        UnixListener::bind(&sock).unwrap()
    } else {
        // Never used; keeps the return type simple.
        UnixListener::bind(dir.join("unused.sock")).unwrap()
    };
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    rt.spawn(async move {
        let _ = hand_with(&sock, &host, opts).await;
    });
    (l, HandRt(Some(rt)))
}

fn start(dir: &Path, host: PathBuf) -> (UnixListener, HandRt) {
    start_with(dir, host, OPTS, true)
}

impl TestDaemon {
    /// Accept the hand's connection and answer its registration.
    fn accept(l: &UnixListener) -> TestDaemon {
        let (s, _) = l.accept().unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut d = TestDaemon {
            s,
            buf: vec![],
            fds: vec![],
        };
        assert_eq!(d.next(), json!({"cmd":"register-hand"}));
        d.s.write_all(b"{\"ok\":true}\n").unwrap();
        d
    }
    fn next(&mut self) -> Value {
        loop {
            if let Some(nl) = self.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=nl).collect();
                return serde_json::from_slice(&line).unwrap();
            }
            let mut b = [0u8; 4096];
            let (n, fds) = recv_fds(self.s.as_raw_fd(), &mut b, 3).unwrap();
            assert!(n > 0, "hand closed");
            self.fds.extend(fds);
            self.buf.extend_from_slice(&b[..n]);
        }
    }
    fn spawn(&mut self, id: u64, args: &[&str]) {
        self.s
            .write_all(format!("{}\n", json!({"spawn":id,"args":args})).as_bytes())
            .unwrap();
    }
    fn spawn_env(&mut self, id: u64, args: &[&str], env: Value) {
        self.s
            .write_all(format!("{}\n", json!({"spawn":id,"args":args,"env":env})).as_bytes())
            .unwrap();
    }
    fn kill(&mut self, id: u64) {
        self.s
            .write_all(format!("{}\n", json!({"kill":id})).as_bytes())
            .unwrap();
    }
}

fn gone(pid: i32, within: Duration) -> bool {
    let end = Instant::now() + within;
    loop {
        // SAFETY: signal 0 only checks existence.
        let r = unsafe { libc::kill(pid, 0) };
        if r != 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH) {
            return true;
        }
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn hand_spawns_and_reports_exit() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\necho $1\nexit 3");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn(7, &["hello"]);
    let m = d.next();
    assert_eq!(m["spawned"], json!(7));
    assert!(m["pid"].as_u64().unwrap() > 0);
    assert_eq!(d.fds.len(), 3);
    let mut out = String::new();
    std::fs::File::from(d.fds.remove(1))
        .read_to_string(&mut out)
        .unwrap();
    assert_eq!(out, "hello\n");
    assert_eq!(d.next(), json!({"exited":7,"code":3}));
}

/// The token comes through the environment; any other name is dropped.
#[test]
fn hand_passes_only_the_token_env() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(
        dir.path(),
        "[ \"$1\" = warm ] && exit 0\necho \"$RAPP_TOKEN|$RAPP_OTHER\"",
    );
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn_env(1, &["x"], json!({"RAPP_TOKEN":"sekrit","RAPP_OTHER":"no"}));
    let m = d.next();
    assert_eq!(m["spawned"], json!(1), "{m}");
    let mut out = String::new();
    std::fs::File::from(d.fds.remove(1))
        .read_to_string(&mut out)
        .unwrap();
    assert_eq!(out, "sekrit|\n");
}

#[test]
fn hand_caps_at_four() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\nexec sleep 30");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    for id in 1..=5 {
        d.spawn(id, &["x"]);
    }
    let mut pids = vec![];
    for id in 1..=4 {
        let m = d.next();
        assert_eq!(m["spawned"], json!(id));
        pids.push(m["pid"].as_i64().unwrap() as i32);
    }
    let m = d.next();
    assert_eq!(m, json!({"spawned":5,"error":"too many"}));
    drop(d); // the hand kills the four on disconnect
    for p in pids {
        assert!(gone(p, Duration::from_secs(3)));
    }
}

#[test]
fn hand_kills_children_on_disconnect() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\nexec sleep 30");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn(1, &["x"]);
    let pid = d.next()["pid"].as_i64().unwrap() as i32;
    // SAFETY: signal 0 only checks existence.
    assert_eq!(unsafe { libc::kill(pid, 0) }, 0);
    drop(d);
    assert!(gone(pid, Duration::from_secs(3)), "child {pid} survived");
    // and the hand reconnects
    let mut d2 = TestDaemon::accept(&l);
    d2.spawn(2, &["y"]);
    assert_eq!(d2.next()["spawned"], json!(2));
}

#[test]
fn kill_reports_exit() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\nexec sleep 30");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn(1, &["x"]);
    let pid = d.next()["pid"].as_i64().unwrap() as i32;
    d.s.write_all(b"{\"kill\":1}\n").unwrap();
    assert_eq!(d.next(), json!({"exited":1,"code":null}));
    assert!(gone(pid, Duration::from_secs(3)));
}

#[test]
fn spawn_failure_reports_error() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let (l, _rt) = start(dir.path(), dir.path().join("nope"));
    let mut d = TestDaemon::accept(&l);
    d.spawn(1, &[]);
    let m = d.next();
    assert_eq!(m["spawned"], json!(1));
    assert!(m["error"].as_str().unwrap().contains("spawn failed"));
}

#[test]
fn backoff_resets_after_a_registered_session() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "exit 0");
    let opts = HandOpts {
        backoff_first: Duration::from_millis(50),
        backoff_max: Duration::from_secs(2),
        kill_grace: Duration::from_millis(500),
    };
    let sock = dir.path().join("d.sock");
    let (_l, _rt) = start_with(dir.path(), host, opts, false);
    // No daemon yet: connects fail and the delay grows (50, 100, 200, 400, then 800 ms).
    std::thread::sleep(Duration::from_millis(1000));
    let l = UnixListener::bind(&sock).unwrap();
    let d = TestDaemon::accept(&l); // arrives after the grown delay
    let t = Instant::now();
    drop(d);
    let d2 = TestDaemon::accept(&l);
    let waited = t.elapsed();
    drop(d2);
    assert!(
        waited < Duration::from_millis(400),
        "reconnect took {waited:?}, the backoff did not reset"
    );
}

#[test]
fn cap_counts_children_until_reaped_and_sigkill_escalates() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    // Id 1 (arg "stubborn") ignores TERM; the others just sleep.
    let host = script(
        dir.path(),
        "[ \"$1\" = warm ] && exit 0\n[ \"$1\" = stubborn ] && trap '' TERM\nsleep 30 &\nwait",
    );
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    let mut pids = vec![];
    for (id, arg) in [(1, "stubborn"), (2, "x"), (3, "x"), (4, "x")] {
        d.spawn(id, &[arg]);
        let m = d.next();
        assert_eq!(m["spawned"], json!(id));
        pids.push(m["pid"].as_i64().unwrap() as i32);
    }
    // Let the stubborn script reach its trap before signalling it.
    std::thread::sleep(Duration::from_millis(300));
    d.kill(1);
    d.spawn(5, &["x"]);
    assert_eq!(d.next(), json!({"spawned":5,"error":"too many"}));
    // TERM is ignored; after the grace the hand escalates to SIGKILL and reports it.
    assert_eq!(d.next(), json!({"exited":1,"code":null}));
    assert!(gone(pids[0], Duration::from_secs(3)));
    d.spawn(6, &["x"]);
    assert_eq!(d.next()["spawned"], json!(6));
}

#[test]
fn duplicate_id_is_refused() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\nexec sleep 30");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn(1, &["x"]);
    assert_eq!(d.next()["spawned"], json!(1));
    d.spawn(1, &["x"]);
    assert_eq!(d.next(), json!({"spawned":1,"error":"duplicate id"}));
}

#[test]
fn kill_of_an_exited_id_is_harmless() {
    let dir = tempfile::Builder::new()
        .prefix("ag")
        .tempdir_in("/tmp")
        .unwrap();
    let host = script(dir.path(), "[ \"$1\" = warm ] && exit 0\nexit 0");
    let (l, _rt) = start(dir.path(), host);
    let mut d = TestDaemon::accept(&l);
    d.spawn(1, &["x"]);
    assert_eq!(d.next()["spawned"], json!(1));
    assert_eq!(d.next(), json!({"exited":1,"code":0}));
    d.kill(1);
    d.kill(99);
    d.spawn(2, &["x"]);
    assert_eq!(d.next()["spawned"], json!(2));
}
