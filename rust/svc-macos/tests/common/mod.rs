//! Shared harness for the daemon tests: the daemon runs in-process (`run_until`) with a fake
//! `System` and a fake `rapp-service` (a sh script that records its launch and then sleeps).
#![allow(dead_code)] // each test binary uses part of it

use rapp_svc_macos::auth::SpawnAuth;
use rapp_svc_macos::daemon::{run_until, DaemonOpts, HandKey, System};
use rapp_svc_macos::fdpass::{recv_fds, send_fds};
pub use rapp_svc_macos::policy::Console;
use rapp_update::fake::{arg_after, FakeRunner};
use rapp_update::runner::{Out, CODESIGN, DF, DITTO, LSREGISTER, PLUTIL};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const POLL: Duration = Duration::from_millis(20);
pub const GRACE: Duration = Duration::from_millis(300);
pub const BACKOFF: Duration = Duration::from_millis(50);
/// The version every fake manifest offers, and the designated requirement of the installed app.
pub const NEW_VERSION: &str = "9.9.9";
pub const CURRENT_DR: &str = "dr-current";
const ZIP_BODY: &[u8] = b"fake rapp zip";
const DF_PLENTY: &str =
    "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 1000000 50 900000 1% /\n";

pub fn my_uid() -> u32 {
    // SAFETY: getuid has no preconditions.
    unsafe { libc::getuid() }
}

pub fn alive(pid: i32) -> bool {
    // SAFETY: signal 0 only checks for existence.
    unsafe { libc::kill(pid, 0) == 0 }
}

pub struct FakeState {
    pub console: Console,
    pub session: bool,
    pub readable: bool,
    pub home: Option<PathBuf>,
    /// Makes every state read this slow (`home` is the first thing a tick asks).
    pub slow: Duration,
    /// What `set-owner` can resolve: login name → (uid, canonical name).
    pub users: Vec<(String, u32, String)>,
    /// Homes of other uids; any uid not here gets `home`.
    pub homes: std::collections::HashMap<u32, PathBuf>,
    /// Who `IOConsoleUsers` says is on the screen (0 = the login window).
    pub screen: Option<u32>,
}

pub struct FakeSys(pub Mutex<FakeState>);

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
    fn home(&self, uid: u32) -> Option<PathBuf> {
        let (home, slow) = {
            let st = self.0.lock().unwrap();
            (st.homes.get(&uid).cloned().or(st.home.clone()), st.slow)
        };
        std::thread::sleep(slow);
        home
    }
    fn screen_uid(&self) -> Option<u32> {
        self.0.lock().unwrap().screen
    }
    fn user(&self, name: &str) -> Option<(u32, String)> {
        let st = self.0.lock().unwrap();
        st.users
            .iter()
            .find(|(n, _, _)| n == name)
            .map(|(_, uid, canon)| (*uid, canon.clone()))
    }
}

#[derive(Debug, Clone)]
pub struct Launch {
    pub pid: i32,
    pub args: Vec<String>,
    pub rapp_home: String,
}

pub enum Script {
    Sleep,
    Exit1,
}

pub struct Setup {
    pub script: Script,
    pub owner: Option<String>,
    pub console: Console,
    pub session: bool,
    pub readable: bool,
    pub has_home: bool,
    pub slow_gather: Duration,
    pub spawn_timeout: Duration,
    /// The designated requirement the fake codesign reports for any app but the installed one.
    pub new_dr: &'static str,
    /// Writes `{"auto_update": x}` into the owner's `service.json`.
    pub auto_update: Option<bool>,
    pub update_tick: Duration,
    /// The owner logs in while the update unpacks (between fetch and apply).
    pub login_during_fetch: bool,
    pub first_line_timeout: Duration,
    /// `rapp-daemon daemon --screen-only`.
    pub screen_only: bool,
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
            slow_gather: Duration::ZERO,
            spawn_timeout: Duration::from_secs(5),
            new_dr: CURRENT_DR,
            auto_update: None,
            update_tick: Duration::from_secs(3600),
            login_during_fetch: false,
            first_line_timeout: Duration::from_secs(10),
            screen_only: false,
        }
    }
}

pub struct H {
    pub dir: tempfile::TempDir,
    pub sys: Arc<FakeSys>,
    pub rt: Option<tokio::runtime::Runtime>,
    pub stop: Option<tokio::sync::oneshot::Sender<()>>,
    pub task: Option<tokio::task::JoinHandle<anyhow::Result<()>>>,
    pub sock: PathBuf,
    pub home: PathBuf,
    pub seen: Mutex<Vec<Launch>>,
    pub runner: Arc<FakeRunner>,
    /// The installed app (`<tmp>/Applications/rapp.app`, holding `Contents/marker-old`).
    pub app: PathBuf,
    pub support: PathBuf,
    pub cache: PathBuf,
    /// The `hands` slot the next `register-hand` fills (every test connection has one uid).
    pub hand_key: Arc<Mutex<u32>>,
}

/// curl writes a manifest for [`NEW_VERSION`] or the zip; ditto unpacks an app holding
/// `Contents/marker-new`; codesign reports [`CURRENT_DR`] for `app`, `new_dr` for anything else.
/// With `login`, unpacking also logs the owner in and waits until the daemon's poll saw it.
fn fake_runner(
    d: &Path,
    app: &Path,
    new_dr: &'static str,
    login: Option<Arc<FakeSys>>,
) -> FakeRunner {
    let body = d.join("zipbody");
    std::fs::write(&body, ZIP_BODY).unwrap();
    let sha = rapp_update::sha256_file(&body).unwrap();
    let manifest = json!({
        "version": NEW_VERSION,
        "assets": {"macos-arm64": {
            "url": format!("https://example.invalid/rapp-{NEW_VERSION}.zip"),
            "sha256": sha,
            "size": ZIP_BODY.len(),
        }}
    })
    .to_string();
    let app = app.to_path_buf();
    FakeRunner::new()
        .on(&rapp_update::runner::curl(), move |a| {
            let out = arg_after(a, "-o").unwrap();
            if out.ends_with("latest.json.tmp") {
                std::fs::write(out, &manifest).unwrap();
            } else {
                std::fs::write(out, ZIP_BODY).unwrap();
            }
            Out::ok("")
        })
        .on(DF, |_| Out::ok(DF_PLENTY))
        .on(DITTO, move |a| {
            if let Some(sys) = &login {
                let mut st = sys.0.lock().unwrap();
                st.session = true;
                st.console = Console::Owner;
                drop(st);
                std::thread::sleep(POLL * 15);
            }
            if a[0] == "-x" {
                let contents = Path::new(&a[3]).join("rapp.app/Contents");
                std::fs::create_dir_all(&contents).unwrap();
                std::fs::write(contents.join("marker-new"), "").unwrap();
                Out::ok("")
            } else {
                Out::fail(1, "unexpected ditto")
            }
        })
        .on(CODESIGN, move |a| {
            if a[0] == "--verify" {
                return Out::ok("");
            }
            let dr = if Path::new(a.last().unwrap()) == app {
                CURRENT_DR
            } else {
                new_dr
            };
            Out {
                code: 0,
                stdout: String::new(),
                stderr: format!("Executable=x\ndesignated => {dr}\n"),
            }
        })
        .on(PLUTIL, |a| {
            let v = if a.last().unwrap().contains(NEW_VERSION) {
                NEW_VERSION
            } else {
                "0.0.1"
            };
            Out::ok(format!("{v}\n"))
        })
        .on(LSREGISTER, |_| Out::ok(""))
        .on(rapp_svc_macos::update::LAUNCHCTL, |_| Out::ok(""))
}

impl H {
    pub fn start(s: Setup) -> H {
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
            slow: s.slow_gather,
            users: Vec::new(),
            homes: std::collections::HashMap::new(),
            screen: None,
        })));
        let hand_key = Arc::new(Mutex::new(0));
        let sock = d.join("run").join("d.sock");
        let app = d.join("Applications/rapp.app");
        std::fs::create_dir_all(app.join("Contents")).unwrap();
        std::fs::write(app.join("Contents/marker-old"), "").unwrap();
        let support = d.join("support");
        std::fs::create_dir_all(&support).unwrap();
        let cache = support.join("cache/update");
        if let Some(on) = s.auto_update {
            let local = home.join("rapp/local");
            std::fs::create_dir_all(&local).unwrap();
            std::fs::write(
                local.join("service.json"),
                json!({"auto_update": on}).to_string(),
            )
            .unwrap();
        }
        let login = s.login_during_fetch.then(|| sys.clone());
        let runner = Arc::new(fake_runner(d, &app, s.new_dr, login));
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
            spawn_reply_timeout: s.spawn_timeout,
            app: app.clone(),
            support_dir: support.clone(),
            runner: runner.clone(),
            update_tick: s.update_tick,
            first_line_timeout: s.first_line_timeout,
            screen_only: s.screen_only,
            hand_key: HandKey::Given(hand_key.clone()),
        };
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let task = rt.spawn(run_until(opts, async move {
            let _ = stopped.await;
        }));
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
            stop: Some(stop),
            task: Some(task),
            sock,
            home,
            seen: Mutex::new(Vec::new()),
            runner,
            app,
            support,
            cache,
            hand_key,
        }
    }

    /// The daemon's `run_until` returned on its own (it restarts after an update).
    pub fn wait_exit(&self, within: Duration) {
        let deadline = Instant::now() + within;
        while !self.task.as_ref().unwrap().is_finished() {
            assert!(
                Instant::now() < deadline,
                "daemon kept running:\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Poll `status` until `f` holds.
    pub fn wait_status(&self, what: &str, f: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let v = self.status();
            if f(&v) {
                return v;
            }
            assert!(
                Instant::now() < deadline,
                "status never {what}: {v}\n{}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Calls of `prog` the fake runner has seen.
    pub fn ran(&self, prog: &str) -> Vec<Vec<String>> {
        self.runner
            .calls()
            .into_iter()
            .filter(|(p, _)| p == prog)
            .map(|(_, a)| a)
            .collect()
    }

    pub fn set(&self, f: impl FnOnce(&mut FakeState)) {
        f(&mut self.sys.0.lock().unwrap());
    }

    /// Ask the daemon to shut down and wait (bounded) for `run_until` to return.
    pub fn shutdown(&mut self) -> anyhow::Result<()> {
        let _ = self.stop.take().unwrap().send(());
        let task = self.task.take().unwrap();
        let rt = self.rt.as_ref().unwrap();
        rt.block_on(async { tokio::time::timeout(Duration::from_secs(5), task).await })
            .expect("daemon did not shut down")
            .expect("daemon task panicked")
    }

    /// The daemon's own millisecond stamps (time of day) of every log line containing `needle`.
    pub fn log_times(&self, needle: &str) -> Vec<u64> {
        self.log()
            .lines()
            .filter(|l| l.contains(needle))
            .map(|l| {
                let t = &l[11..23]; // "HH:MM:SS.mmm"
                let n = |r: std::ops::Range<usize>| t[r].parse::<u64>().unwrap();
                ((n(0..2) * 60 + n(3..5)) * 60 + n(6..8)) * 1000 + n(9..12)
            })
            .collect()
    }

    /// Launches so far, as recorded by the fake service itself.
    pub fn launches(&self) -> Vec<Launch> {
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
            });
        }
        seen.clone()
    }

    pub fn wait_launches(&self, n: usize, within: Duration) -> Vec<Launch> {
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
    pub fn assert_no_launch_beyond(&self, n: usize, for_: Duration) {
        let deadline = Instant::now() + for_;
        while Instant::now() < deadline {
            let l = self.launches();
            assert_eq!(l.len(), n, "unexpected launch: {l:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("logs/daemon.log")).unwrap_or_default()
    }

    pub fn wait_log(&self, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(5);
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

    pub fn connect(&self) -> UnixStream {
        let s = UnixStream::connect(&self.sock).unwrap();
        // The daemon may close a connection the moment it takes it (the cap of idle ones), and macOS will not set a
        // timeout on a socket that is closed already (EINVAL). A read on it ends at once all the same.
        if let Err(e) = s.set_read_timeout(Some(Duration::from_secs(5))) {
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{e}");
        }
        s
    }

    /// Send one request line, read one reply line; the connection stays usable.
    pub fn ask(&self, req: Value) -> (Value, BufReader<UnixStream>) {
        let mut s = self.connect();
        s.write_all(format!("{req}\n").as_bytes()).unwrap();
        let mut r = BufReader::new(s);
        let v = read_json(&mut r);
        (v, r)
    }

    pub fn status(&self) -> Value {
        self.ask(json!({"cmd":"status"})).0
    }

    /// Connect as the hand; the daemon answers `{"ok":true}` and keeps the line open.
    pub fn hand(&self) -> Hand {
        let (v, r) = self.ask(json!({"cmd":"register-hand"}));
        assert_eq!(v, json!({"ok":true}));
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.status()["hand"] != json!(true) {
            assert!(Instant::now() < deadline, "hand never registered");
            std::thread::sleep(Duration::from_millis(5));
        }
        Hand { r }
    }

    /// Connect as the hand of session `uid` (0 = the login window).
    pub fn hand_as(&self, uid: u32) -> Hand {
        *self.hand_key.lock().unwrap() = uid;
        let (v, r) = self.ask(json!({"cmd":"register-hand"}));
        assert_eq!(v, json!({"ok":true}));
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.status()["hands"]
            .as_array()
            .is_some_and(|a| a.contains(&json!(uid)))
        {
            assert!(Instant::now() < deadline, "hand {uid} never registered");
            std::thread::sleep(Duration::from_millis(5));
        }
        *self.hand_key.lock().unwrap() = 0;
        Hand { r }
    }

    pub fn screen_spawn_req(&self, uid: u32, args: &[&str]) -> UnixStream {
        let mut s = self.connect();
        s.write_all(
            format!(
                "{}\n",
                json!({"cmd":"spawn-screen-host","uid":uid,"args":args})
            )
            .as_bytes(),
        )
        .unwrap();
        s
    }

    pub fn screen_spawn_req_env(&self, uid: u32, args: &[&str], env: Value) -> UnixStream {
        let mut s = self.connect();
        s.write_all(
            format!(
                "{}\n",
                json!({"cmd":"spawn-screen-host","uid":uid,"args":args,"env":env})
            )
            .as_bytes(),
        )
        .unwrap();
        s
    }

    pub fn spawn_req(&self, args: &[&str]) -> UnixStream {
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

pub fn read_json(r: &mut impl BufRead) -> Value {
    let mut line = String::new();
    r.read_line(&mut line).unwrap();
    assert!(line.ends_with('\n'), "no full line: {line:?}");
    serde_json::from_str(&line).unwrap()
}

pub struct Hand {
    pub r: BufReader<UnixStream>,
}

impl Hand {
    pub fn next(&mut self) -> Value {
        read_json(&mut self.r)
    }
    /// Nothing arrives for `for_`.
    pub fn quiet(&mut self, for_: Duration) {
        let s = self.r.get_ref();
        s.set_read_timeout(Some(for_)).unwrap();
        let mut line = String::new();
        let r = self.r.read_line(&mut line);
        self.r
            .get_ref()
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        match r {
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            other => panic!("hand got {other:?}: {line:?}"),
        }
    }
    pub fn send(&self, msg: Value, fds: &[i32]) {
        send_fds(
            self.r.get_ref().as_raw_fd(),
            format!("{msg}\n").as_bytes(),
            fds,
        )
        .unwrap();
    }
}

/// The spawn-host reply (with its fds) plus whatever bytes came after the first line.
pub fn spawn_reply(s: &UnixStream) -> (Value, Vec<OwnedFd>, Vec<u8>) {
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

pub fn rest_lines(s: UnixStream, mut leftover: Vec<u8>) -> Vec<Value> {
    let mut r = s;
    r.read_to_end(&mut leftover).unwrap();
    String::from_utf8(leftover)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

pub struct Sleeper(pub std::process::Child);

impl Sleeper {
    pub fn new() -> (Sleeper, [std::fs::File; 3]) {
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

pub fn spawn_ok(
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
