#![cfg(target_os = "macos")]
//! The root daemon's main loop, driven through its socket with a fake `System` and a fake
//! `rapp-service` (a sh script that records its launch and then sleeps).

use rapp_svc_macos::auth::SpawnAuth;
use rapp_svc_macos::daemon::{run, DaemonOpts, System};
use rapp_svc_macos::fdpass::{recv_fds, send_fds};
use rapp_svc_macos::policy::Console;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);
const GRACE: Duration = Duration::from_millis(300);
const BACKOFF: Duration = Duration::from_millis(50);

fn my_uid() -> u32 {
    // SAFETY: getuid has no preconditions.
    unsafe { libc::getuid() }
}

fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks for existence.
    unsafe { libc::kill(pid, 0) == 0 }
}

struct FakeState {
    console: Console,
    session: bool,
    readable: bool,
    home: Option<PathBuf>,
}

struct FakeSys(Mutex<FakeState>);

impl System for FakeSys {
    fn console(&self, _owner_uid: u32) -> Console {
        self.0.lock().unwrap().console
    }
    fn owner_session(&self, _owner_uid: u32) -> bool {
        self.0.lock().unwrap().session
    }
    fn readable(&self, _root: &Path) -> bool {
        self.0.lock().unwrap().readable
    }
    fn home(&self, _uid: u32) -> Option<PathBuf> {
        self.0.lock().unwrap().home.clone()
    }
}

#[derive(Debug, Clone)]
struct Launch {
    pid: i32,
    args: Vec<String>,
    rapp_home: String,
    at: Instant,
}

enum Script {
    Sleep,
    Exit1,
}

struct Setup {
    script: Script,
    owner: Option<String>,
    console: Console,
    session: bool,
    readable: bool,
    has_home: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Setup {
            script: Script::Sleep,
            owner: Some(format!("uid={}\nname=me\n", my_uid())),
            console: Console::LoginWindow,
            session: false,
            readable: true,
            has_home: true,
        }
    }
}

struct H {
    dir: tempfile::TempDir,
    sys: Arc<FakeSys>,
    rt: Option<tokio::runtime::Runtime>,
    sock: PathBuf,
    home: PathBuf,
    seen: Mutex<Vec<Launch>>,
}

impl H {
    fn start(s: Setup) -> H {
        let dir = tempfile::Builder::new()
            .prefix("rd")
            .tempdir_in("/tmp")
            .unwrap();
        let d = dir.path();
        let home = d.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let tail = match s.script {
            Script::Sleep => "exec sleep 3600",
            Script::Exit1 => "exit 1",
        };
        let exe = d.join("svc.sh");
        std::fs::write(
            &exe,
            format!(
                "#!/bin/sh\n[ \"$1\" = warm ] && exit 0\nenv > \"{d}/env.$$\"\necho started\necho \"$$ $* RAPP_HOME=$RAPP_HOME\" >> \"{d}/launches\"\n{tail}\n",
                d = d.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        // macOS assesses a freshly written executable on its first exec, which can take over a
        // second; pay that here so launch timings below measure the daemon, not the assessment.
        let st = std::process::Command::new(&exe)
            .arg("warm")
            .status()
            .unwrap();
        assert!(st.success());
        let owner_file = d.join("owner");
        if let Some(o) = &s.owner {
            std::fs::write(&owner_file, o).unwrap();
        }
        let sys = Arc::new(FakeSys(Mutex::new(FakeState {
            console: s.console,
            session: s.session,
            readable: s.readable,
            home: s.has_home.then(|| home.clone()),
        })));
        let sock = d.join("run").join("d.sock");
        let opts = DaemonOpts {
            sock: sock.clone(),
            owner_file,
            service_exe: exe,
            log_dir: d.join("logs"),
            poll: POLL,
            grace: GRACE,
            sys: sys.clone(),
            root_uid: my_uid(),
            spawn_auth: SpawnAuth::AnyUid(my_uid()),
            backoff_first: BACKOFF,
            stop_grace: Duration::from_millis(500),
        };
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let task = rt.spawn(run(opts));
        let deadline = Instant::now() + Duration::from_secs(5);
        while UnixStream::connect(&sock).is_err() {
            assert!(!task.is_finished(), "daemon exited early");
            assert!(Instant::now() < deadline, "socket never came up");
            std::thread::sleep(Duration::from_millis(5));
        }
        H {
            dir,
            sys,
            rt: Some(rt),
            sock,
            home,
            seen: Mutex::new(Vec::new()),
        }
    }

    fn set(&self, f: impl FnOnce(&mut FakeState)) {
        f(&mut self.sys.0.lock().unwrap());
    }

    /// Launches so far, each stamped with the moment this harness first saw it.
    fn launches(&self) -> Vec<Launch> {
        let text = std::fs::read_to_string(self.dir.path().join("launches")).unwrap_or_default();
        let mut seen = self.seen.lock().unwrap();
        for line in text.lines().skip(seen.len()) {
            let mut parts: Vec<String> = line.split_whitespace().map(String::from).collect();
            let rapp_home = parts.pop().unwrap();
            let pid = parts.remove(0).parse().unwrap();
            seen.push(Launch {
                pid,
                args: parts,
                rapp_home: rapp_home.trim_start_matches("RAPP_HOME=").to_string(),
                at: Instant::now(),
            });
        }
        seen.clone()
    }

    fn wait_launches(&self, n: usize, within: Duration) -> Vec<Launch> {
        let deadline = Instant::now() + within;
        loop {
            let l = self.launches();
            if l.len() >= n {
                return l;
            }
            assert!(
                Instant::now() < deadline,
                "wanted {n} launches, saw {}: {l:?}\n{}{}",
                l.len(),
                self.log(),
                std::fs::read_to_string(self.dir.path().join("logs/prelogin.log"))
                    .unwrap_or_default()
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// No new launch beyond `n` during `for_`.
    fn assert_no_launch_beyond(&self, n: usize, for_: Duration) {
        let deadline = Instant::now() + for_;
        while Instant::now() < deadline {
            let l = self.launches();
            assert_eq!(l.len(), n, "unexpected launch: {l:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("logs/daemon.log")).unwrap_or_default()
    }

    fn wait_log(&self, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let log = self.log();
            if log.contains(needle) {
                return log;
            }
            assert!(
                Instant::now() < deadline,
                "log never mentioned {needle:?}:\n{log}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn connect(&self) -> UnixStream {
        let s = UnixStream::connect(&self.sock).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        s
    }

    /// Send one request line, read one reply line; the connection stays usable.
    fn ask(&self, req: Value) -> (Value, BufReader<UnixStream>) {
        let mut s = self.connect();
        s.write_all(format!("{req}\n").as_bytes()).unwrap();
        let mut r = BufReader::new(s);
        let v = read_json(&mut r);
        (v, r)
    }

    fn status(&self) -> Value {
        self.ask(json!({"cmd":"status"})).0
    }

    /// Connect as the hand; the daemon answers `{"ok":true}` and keeps the line open.
    fn hand(&self) -> Hand {
        let (v, r) = self.ask(json!({"cmd":"register-hand"}));
        assert_eq!(v, json!({"ok":true}));
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.status()["hand"] != json!(true) {
            assert!(Instant::now() < deadline, "hand never registered");
            std::thread::sleep(Duration::from_millis(5));
        }
        Hand { r }
    }

    fn spawn_req(&self, args: &[&str]) -> UnixStream {
        let mut s = self.connect();
        s.write_all(format!("{}\n", json!({"cmd":"spawn-host","args":args})).as_bytes())
            .unwrap();
        s
    }
}

impl Drop for H {
    fn drop(&mut self) {
        // Dropping the runtime drops the daemon's child handles, which kill the children.
        if let Some(rt) = self.rt.take() {
            rt.shutdown_timeout(Duration::from_secs(2));
        }
        for l in self.launches() {
            let out = std::process::Command::new("ps")
                .args(["-o", "comm=", "-p", &l.pid.to_string()])
                .output()
                .unwrap();
            if String::from_utf8_lossy(&out.stdout).contains("sleep") {
                // SAFETY: plain kill of a stray fake-service `sleep` we launched.
                unsafe { libc::kill(l.pid, libc::SIGKILL) };
            }
        }
    }
}

fn read_json(r: &mut impl BufRead) -> Value {
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert!(line.ends_with('\n'), "no full line: {line:?}");
    serde_json::from_str(&line).unwrap()
}

struct Hand {
    r: BufReader<UnixStream>,
}

impl Hand {
    fn next(&mut self) -> Value {
        read_json(&mut self.r)
    }
    fn send(&self, msg: Value, fds: &[i32]) {
        send_fds(
            self.r.get_ref().as_raw_fd(),
            format!("{msg}\n").as_bytes(),
            fds,
        )
        .unwrap();
    }
}

/// The spawn-host reply (with its fds) plus whatever bytes came after the first line.
fn spawn_reply(s: &UnixStream) -> (Value, Vec<OwnedFd>, Vec<u8>) {
    let mut buf = [0u8; 4096];
    let (n, fds) = recv_fds(s.as_raw_fd(), &mut buf, 3).unwrap();
    let mut got = buf[..n].to_vec();
    let mut s2 = s;
    while !got.contains(&b'\n') {
        let mut more = [0u8; 256];
        let k = s2.read(&mut more).unwrap();
        assert!(k > 0, "eof before reply line");
        got.extend_from_slice(&more[..k]);
    }
    let nl = got.iter().position(|b| *b == b'\n').unwrap();
    let v = serde_json::from_slice(&got[..nl]).unwrap();
    (v, fds, got[nl + 1..].to_vec())
}

fn rest_lines(s: UnixStream, mut leftover: Vec<u8>) -> Vec<Value> {
    let mut r = s;
    r.read_to_end(&mut leftover).unwrap();
    String::from_utf8(leftover)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn starts_prelogin_at_login_window() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(1));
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
    let deadline = Instant::now() + Duration::from_secs(2);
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
    let l = h.wait_launches(1, Duration::from_secs(1));
    assert_eq!(
        l[0].args,
        ["--prelogin", "--occupied", "--resident", "system"]
    );
}

#[test]
fn occupied_change_restarts_child() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(1));
    assert_eq!(l[0].args, ["--prelogin", "--resident", "system"]);
    h.set(|s| s.console = Console::Other);
    let l = h.wait_launches(2, Duration::from_secs(2));
    assert_eq!(
        l[1].args,
        ["--prelogin", "--occupied", "--resident", "system"]
    );
    assert!(!alive(l[0].pid), "old child left running");
}

#[test]
fn owner_on_console_stops_prelogin() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(1));
    h.set(|s| s.console = Console::Owner);
    let deadline = Instant::now() + Duration::from_secs(2);
    while alive(l[0].pid) {
        assert!(Instant::now() < deadline, "prelogin not stopped");
        std::thread::sleep(Duration::from_millis(5));
    }
    h.assert_no_launch_beyond(1, Duration::from_millis(200));
}

#[test]
fn hello_stops_prelogin_before_ok() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(1));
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
    h.wait_launches(1, Duration::from_secs(1));

    // Owner logs in: session up, service says hello, later drops the socket.
    h.set(|s| s.session = true);
    let (v, conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    drop(conn);
    let t0 = Instant::now();
    h.assert_no_launch_beyond(1, Duration::from_secs(1));
    assert_eq!(h.status()["owner_online"], json!(false));
    h.set(|s| s.session = false);
    let l = h.wait_launches(2, Duration::from_secs(1));
    assert!(l[1].at >= t0 + GRACE);

    // Without a session the grace alone holds prelogin back after a disconnect.
    let (v, conn) = h.ask(json!({"cmd":"hello"}));
    assert_eq!(v, json!({"ok":true}));
    assert!(!alive(l[1].pid));
    drop(conn);
    let t1 = Instant::now();
    let l = h.wait_launches(3, GRACE + Duration::from_secs(1));
    let after = l[2].at - t1;
    assert!(
        after >= GRACE,
        "prelogin back after {after:?}, grace {GRACE:?}"
    );
}

#[test]
fn spawn_without_hand_fails_fast() {
    let h = H::start(Setup::default());
    let t = Instant::now();
    let s = h.spawn_req(&["desktop"]);
    let (v, fds, _) = spawn_reply(&s);
    assert!(t.elapsed() < Duration::from_secs(1));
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
struct Sleeper(std::process::Child);

impl Sleeper {
    fn new() -> (Sleeper, [std::fs::File; 3]) {
        let mut c = std::process::Command::new("sleep")
            .arg("30")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let f = [
            std::fs::File::from(OwnedFd::from(c.stdin.take().unwrap())),
            std::fs::File::from(OwnedFd::from(c.stdout.take().unwrap())),
            std::fs::File::from(OwnedFd::from(c.stderr.take().unwrap())),
        ];
        (Sleeper(c), f)
    }
}

impl Drop for Sleeper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn_ok(
    h: &H,
    hand: &mut Hand,
    sleeper: &Sleeper,
    files: &[std::fs::File; 3],
) -> (UnixStream, u64, Vec<u8>) {
    let s = h.spawn_req(&["desktop"]);
    let id = hand.next()["spawn"].as_u64().unwrap();
    let raw: Vec<i32> = files.iter().map(|f| f.as_raw_fd()).collect();
    hand.send(json!({"spawned":id,"pid":sleeper.0.id()}), &raw);
    let (v, fds, leftover) = spawn_reply(&s);
    assert_eq!(v["ok"], json!(true), "{v}");
    assert_eq!(fds.len(), 3);
    (s, id, leftover)
}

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
    h.wait_launches(1, Duration::from_secs(1));
}

#[test]
fn prelogin_backoff() {
    let h = H::start(Setup {
        script: Script::Exit1,
        ..Setup::default()
    });
    let l = h.wait_launches(4, Duration::from_secs(3));
    let gaps: Vec<Duration> = l.windows(2).map(|w| w[1].at - w[0].at).collect();
    for (i, g) in gaps.iter().enumerate() {
        let want = BACKOFF * (1 << i);
        assert!(
            *g >= want - Duration::from_millis(5) && *g < want + Duration::from_millis(400),
            "gap {i} = {g:?}, want ~{want:?} ({gaps:?})"
        );
    }
    assert!(gaps[2] > gaps[0], "{gaps:?}");
}

#[test]
fn status_shape() {
    let h = H::start(Setup::default());
    let l = h.wait_launches(1, Duration::from_secs(1));
    let deadline = Instant::now() + Duration::from_secs(2);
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
