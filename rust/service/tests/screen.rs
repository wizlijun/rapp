//! Follow the screen (plan 2026-12-09-rapp-follow-the-screen Task 6): the owner's `desktop:` goes to a capture-only host
//! in whichever session is on the screen. A fake screen-only daemon (on a socket of its own) hands out fake hosts,
//! and a fake `rapp-host` script plays `rapp-host screen` (its stdout is a file the test appends to, its stdin a
//! file the test reads) and the owner's own desktop worker.
#![cfg(target_os = "macos")]

use std::io::{BufRead, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rapp_service::screen::Screen;
use rapp_service::{Opts, ScreenOpts, Service, SystemRunner};
use rapp_svc_macos::fdpass::send_fds;
use rapp_wire::tls::device_client_config;
use rapp_wire::Identity;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};

/// The uid the service under test runs as.
const ME: u32 = 4242;
const WAIT: Duration = Duration::from_secs(10);
const SECRET: &str = "U0VDUkVULXBhc3N3b3Jk";

/// What the fake daemon says to `spawn-screen-host`.
#[derive(Clone, Copy)]
enum Answer {
    Spawn,
    Refuse(&'static str),
}

/// One host the fake daemon started: who asked for it, and its stdout (for the test to write `post` lines on).
struct FakeHost {
    uid: u32,
    args: Vec<String>,
    /// The request's `env`.
    env: Value,
    /// What the service wrote to its stdin.
    input: Arc<Mutex<String>>,
    out: Arc<Mutex<Option<std::fs::File>>>,
    stopped: Arc<AtomicBool>,
}

#[derive(Default, Clone)]
struct Spawns(Arc<Mutex<Vec<FakeHost>>>);

impl Spawns {
    fn len(&self) -> usize {
        self.0.lock().unwrap().len()
    }
    fn first(&self) -> (u32, Vec<String>) {
        let v = self.0.lock().unwrap();
        (v[0].uid, v[0].args.clone())
    }
    fn env(&self, i: usize) -> Value {
        self.0.lock().unwrap()[i].env.clone()
    }
    fn stopped(&self, i: usize) -> bool {
        self.0.lock().unwrap()[i].stopped.load(Ordering::SeqCst)
    }
    /// The lines the service wrote to host `i`.
    fn heard(&self, i: usize) -> Vec<Value> {
        let v = self.0.lock().unwrap();
        let text = v[i].input.lock().unwrap().clone();
        text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
    }
    fn say(&self, i: usize, line: &Value) {
        let v = self.0.lock().unwrap();
        let mut out = v[i].out.lock().unwrap();
        writeln!(out.as_mut().expect("host still running"), "{line}").unwrap();
    }
}

fn pipe() -> (std::fs::File, std::fs::File) {
    let mut fds = [0; 2];
    // SAFETY: fds has room for two ints.
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    // SAFETY: pipe just returned these two fresh fds, owned by us.
    unsafe { (std::fs::File::from_raw_fd(fds[0]), std::fs::File::from_raw_fd(fds[1])) }
}

/// A fake screen-only daemon: answers `status`, and `spawn-screen-host` with `answer`. A host it starts says it
/// listens on `port` and runs until its stdin closes.
fn fake_daemon(sock: &Path, answer: Answer, port: u16) -> Spawns {
    let l = UnixListener::bind(sock).unwrap();
    let spawns = Spawns::default();
    let kept = spawns.clone();
    std::thread::spawn(move || {
        for (id, conn) in l.incoming().enumerate() {
            let Ok(mut s) = conn else { return };
            let mut line = String::new();
            std::io::BufReader::new(s.try_clone().unwrap()).read_line(&mut line).unwrap();
            let req: Value = serde_json::from_str(&line).unwrap();
            match (req["cmd"].as_str(), answer) {
                (Some("status"), _) => s.write_all(b"{\"ok\":true,\"hands\":[0]}\n").unwrap(),
                (Some("spawn-screen-host"), Answer::Refuse(why)) => {
                    s.write_all(format!("{}\n", json!({"ok": false, "error": why})).as_bytes()).unwrap()
                }
                (Some("spawn-screen-host"), Answer::Spawn) => {
                    let (mut in_r, in_w) = pipe();
                    let (out_r, mut out_w) = pipe();
                    let (err_r, err_w) = pipe();
                    let reply = format!("{}\n", json!({"ok": true, "id": id, "pid": 1}));
                    send_fds(s.as_raw_fd(), reply.as_bytes(), &[in_w.as_raw_fd(), out_r.as_raw_fd(), err_r.as_raw_fd()])
                        .unwrap();
                    drop((in_w, out_r, err_r, err_w));
                    writeln!(out_w, "{}", json!({"event": "listening", "port": port})).unwrap();
                    let out = Arc::new(Mutex::new(Some(out_w)));
                    let stopped = Arc::new(AtomicBool::new(false));
                    let args = req["args"].as_array().unwrap().iter().map(|a| a.as_str().unwrap().to_string()).collect();
                    let uid = req["uid"].as_u64().unwrap() as u32;
                    let input = Arc::new(Mutex::new(String::new()));
                    let env = req["env"].clone();
                    let host = FakeHost { uid, args, env, input: input.clone(), out: out.clone(), stopped: stopped.clone() };
                    kept.0.lock().unwrap().push(host);
                    std::thread::spawn(move || {
                        let mut buf = [0u8; 4096];
                        while let Ok(n @ 1..) = in_r.read(&mut buf) {
                            input.lock().unwrap().push_str(&String::from_utf8_lossy(&buf[..n]));
                        }
                        stopped.store(true, Ordering::SeqCst);
                        out.lock().unwrap().take();
                        let _ = s.write_all(format!("{}\n", json!({"exited": id, "code": 0})).as_bytes());
                    });
                }
                _ => s.write_all(b"{\"ok\":false,\"error\":\"unknown\"}\n").unwrap(),
            }
        }
    });
    spawns
}

/// The fake `rapp-host` in `dir`: `screen` notes its start in `screen.started`, prints `screen.out` as it grows
/// and keeps its stdin in `screen.in`; `serve` (the owner's own worker) notes its arguments in `serve.args`, listens
/// on the test's port, prints `serve.out` and keeps its stdin in `serve.in` until it closes.
fn fake_host(dir: &Path, port: u16) {
    let d = dir.display();
    let script = format!(
        "#!/bin/sh\nD='{d}'\ncase \"$1\" in\n\
         check) echo '{{\"screen_recording\":true,\"accessibility\":true}}' ;;\n\
         list-apps) echo '{{\"apps\":[],\"permissions\":{{\"screen_recording\":true,\"accessibility\":true}}}}' ;;\n\
         screen) echo x >> \"$D/screen.started\"\n  exec 3<&0\n  cat <&3 >> \"$D/screen.in\" &\n  exec tail -n +1 -f \"$D/screen.out\" ;;\n\
         serve) echo \"$*\" >> \"$D/serve.args\"\n  echo '{{\"event\":\"listening\",\"port\":{port}}}'\n  touch \"$D/serve.out\"\n  \
         tail -n +1 -f \"$D/serve.out\" &\n  T=$!\n  cat >> \"$D/serve.in\"\n  kill $T ;;\n\
         *) echo '{{\"ok\":true}}' ;;\nesac\n"
    );
    let path = dir.join("rapp-host");
    std::fs::write(&path, script).unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Who the fake `rapp-host screen` says is on the screen next.
fn screen_says(dir: &Path, line: &Value) {
    let mut f = std::fs::OpenOptions::new().append(true).create(true).open(dir.join("screen.out")).unwrap();
    writeln!(f, "{line}").unwrap();
}

fn login_window() -> Value {
    json!({"event": "screen", "owner": "loginwindow"})
}

fn me_on_screen() -> Value {
    json!({"event": "screen", "owner": "user", "uid": ME, "name": "bruce"})
}

/// The lines the service wrote to the fake `rapp-host screen` so far.
fn screen_in(dir: &Path) -> Vec<Value> {
    lines_in(&dir.join("screen.in"))
}

fn lines_in(path: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// Whether the fake `rapp-host screen` was ever started.
fn screen_started(dir: &Path) -> bool {
    dir.join("screen.started").exists()
}

async fn until(what: &str, mut ok: impl FnMut() -> bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    while !ok() {
        assert!(tokio::time::Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

enum Owner {
    Me,
    Other,
    None,
}

/// How long an idle worker lives, in most tests.
const IDLE: Duration = Duration::from_millis(300);
/// How often the service looks at the owner file and the daemon again.
const RECHECK: Duration = Duration::from_millis(200);

struct Rig {
    svc: Service,
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
    daemon: Spawns,
    /// Where the fake hosts listen.
    port: u16,
    client: Identity,
    _client_dir: tempfile::TempDir,
    _views: tokio::task::JoinHandle<()>,
}

impl Rig {
    async fn start(owner: Owner, answer: Answer, first: Value) -> Rig {
        Self::start_with(owner, answer, first, IDLE, true).await
    }

    /// `start`, with idle workers living `idle`; `daemon`: the screen-only daemon is there from the start.
    async fn start_with(owner: Owner, answer: Answer, first: Value, idle: Duration, daemon: bool) -> Rig {
        Self::start_full(owner, answer, first, idle, daemon, nobody_known).await
    }

    /// `start_with`, the kernel saying `console` is on the screen while no `rapp-host screen` runs.
    async fn start_full(owner: Owner, answer: Answer, first: Value, idle: Duration, daemon: bool, console: fn() -> Screen) -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        // Where the hosts "listen": a listener that takes every connection and holds it.
        let views = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = views.local_addr().unwrap().port();
        let views = tokio::spawn(async move {
            let mut held = Vec::new();
            while let Ok((tcp, _)) = views.accept().await {
                held.push(tcp);
            }
        });
        fake_host(dir.path(), port);
        screen_says(dir.path(), &first);
        let owner_file = dir.path().join("owner");
        match owner {
            Owner::Me => std::fs::write(&owner_file, format!("uid={ME}\nname=bruce\n")).unwrap(),
            Owner::Other => std::fs::write(&owner_file, format!("uid={}\nname=other\n", ME + 1)).unwrap(),
            Owner::None => {}
        }
        let sock = dir.path().join("screen.sock");
        let daemon = if daemon { fake_daemon(&sock, answer, port) } else { Spawns::default() };
        let cfg = json!({"id": null, "name": "test-a", "password": "pw", "port": 0, "ipc_port": 0, "auto_lock": false});
        rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
        let client_dir = tempfile::tempdir().unwrap();
        let client = Identity::load_or_create(client_dir.path(), "client").unwrap();
        let opts = Opts {
            home: home.path().to_path_buf(),
            bin_dir: Some(dir.path().to_path_buf()),
            gui: None,
            worker_idle: idle,
            lock_grace: Duration::from_secs(3600),
            log_dir: home.path().join("logs"),
            runner: Arc::new(SystemRunner),
            update: None,
            data_root: None,
            advertise_lan: None,
            forward_sum_every: Duration::from_secs(600),
            forward_priority: 0,
            channels: true,
            pacing: true,
            map_ports: (0, 0),
            own_ports: false,
            load: None,
            ai_usage: None,
            host: None,
            resident: None,
            prelogin: false,
            applock: None,
        };
        let screen = ScreenOpts { owner_file, sock, me: ME, recheck: RECHECK, console };
        let svc = Service::start_with_screen(opts, screen).await.unwrap();
        Rig { svc, dir, home, daemon, port, client, _client_dir: client_dir, _views: views }
    }

    fn serve_args(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("serve.args")).unwrap_or_default()
    }

    /// The service's log, once it has stopped (so it is all written).
    fn stop_and_log(self) -> String {
        self.svc.stop();
        std::fs::read_to_string(self.home.path().join("logs").join(rapp_service::LOG_FILE)).unwrap()
    }

    /// A connection that passed the password, from the device named "Mac".
    async fn connect(&self) -> (quinn::Endpoint, quinn::Connection) {
        self.connect_as("Mac").await
    }

    async fn connect_as(&self, name: &str) -> (quinn::Endpoint, quinn::Connection) {
        let cfg = device_client_config(&self.client, rapp_net::quic::ALPN_PEER).unwrap();
        let mut ep = quinn::Endpoint::client(([127, 0, 0, 1], 0).into()).unwrap();
        ep.set_default_client_config(cfg);
        let conn = ep.connect(([127, 0, 0, 1], self.svc.port).into(), "rapp").unwrap().await.unwrap();
        let (_send, mut lines) = request(&conn, &json!({"op": "auth", "password": "pw", "name": name})).await;
        let r = next(&mut lines).await.expect("auth reply");
        assert_eq!(r["ok"], true, "{r}");
        (ep, conn)
    }

    /// The first line of `req` on a connection of its own, which stays open with the stream.
    async fn ask(&self, req: Value) -> Stream {
        self.ask_as("Mac", req).await
    }

    async fn ask_as(&self, name: &str, req: Value) -> Stream {
        let (ep, conn) = self.connect_as(name).await;
        let (send, mut lines) = request(&conn, &req).await;
        let first = next(&mut lines).await.expect("a reply");
        Stream { first, lines, _send: send, _conn: conn, _ep: ep }
    }

    /// A `watch_screen` stream, read until its screen is `want` (the fields it gives).
    async fn wait_screen(&self, want: Value) -> Stream {
        let mut st = self.ask(json!({"op": "watch_screen"})).await;
        let mut line = st.first.clone();
        loop {
            assert_eq!(line["ok"], true, "{line}");
            let screen = &line["screen"];
            if want.as_object().unwrap().iter().all(|(k, v)| &screen[k] == v) {
                return st;
            }
            line = next(&mut st.lines).await.unwrap_or_else(|| panic!("watch ended before {want}"));
        }
    }
}

type Lines = tokio::io::Lines<BufReader<quinn::RecvStream>>;

struct Stream {
    first: Value,
    lines: Lines,
    _send: quinn::SendStream,
    _conn: quinn::Connection,
    _ep: quinn::Endpoint,
}

impl Stream {
    /// True when the service ended the stream within `wait`.
    async fn ended_within(&mut self, wait: Duration) -> bool {
        matches!(tokio::time::timeout(wait, self.lines.next_line()).await, Ok(Ok(None) | Err(_)))
    }
}

async fn request(conn: &quinn::Connection, req: &Value) -> (quinn::SendStream, Lines) {
    let (mut send, recv) = conn.open_bi().await.unwrap();
    send.write_all(format!("{req}\n").as_bytes()).await.unwrap();
    (send, BufReader::new(recv).lines())
}

/// The next JSON line, None when the stream ended.
async fn next(lines: &mut Lines) -> Option<Value> {
    let line = tokio::time::timeout(WAIT, lines.next_line()).await.expect("a line in time").ok()??;
    Some(serde_json::from_str(&line).unwrap())
}

/// The kernel, in most tests: nobody it knows on the screen.
fn nobody_known() -> Screen {
    Screen::Unclear
}

fn console_login_window() -> Screen {
    Screen::LoginWindow
}

/// An `open` of the desktop: `own`, the owner's own (what an older client, which never asks to follow, gets too);
/// else following the screen (opt-in).
fn open(own: bool) -> Value {
    if own {
        json!({"op": "open", "app": "desktop:"})
    } else {
        json!({"op": "open", "app": "desktop:", "follow": true})
    }
}

#[tokio::test]
async fn login_window_opens_screen_host() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "own": false, "installed": true})).await;
    let view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert!(view.first["token"].is_string());
    assert_eq!(rig.daemon.len(), 1);
    let (uid, args) = rig.daemon.first();
    assert_eq!(uid, 0);
    for a in ["serve", "--app", "desktop:", "--bind", "127.0.0.1", "--port", "0", "--token-env", "RAPP_TOKEN", "--json", "--relay-input"] {
        assert!(args.iter().any(|x| x == a), "{a} missing from {args:?}");
    }
    assert_eq!(args[0], "serve");
    // The token is in the host's environment, not on its command line.
    assert!(!args.iter().any(|x| x == "--token"), "{args:?}");
    assert_eq!(rig.daemon.env(0), json!({"RAPP_TOKEN": view.first["token"]}));
    assert_eq!(rig.serve_args(), "", "the owner's own worker was started");
    rig.svc.stop();
}

#[tokio::test]
async fn two_viewers_share_one_screen_host() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let a = rig.ask(open(false)).await;
    let b = rig.ask(open(false)).await;
    assert_eq!(a.first["ok"], true, "{}", a.first);
    assert_eq!(b.first["ok"], true, "{}", b.first);
    assert_eq!(a.first["token"], b.first["token"]);
    assert_eq!(rig.daemon.len(), 1, "a second screen host was asked for");
    drop(a);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert!(!rig.daemon.stopped(0), "stopped while a viewer is left");
    drop(b);
    until("the screen host to stop after the last viewer", || rig.daemon.stopped(0)).await;
    rig.svc.stop();
}

#[tokio::test]
async fn screen_change_kicks_following_sessions() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, me_on_screen()).await;
    let mut watch = rig.wait_screen(json!({"who": "user", "name": "bruce", "own": true, "installed": true})).await;
    let mut following = rig.ask(open(false)).await;
    let mut own = rig.ask(open(true)).await;
    assert_eq!(following.first["ok"], true, "{}", following.first);
    assert_eq!(own.first["ok"], true, "{}", own.first);
    assert_eq!(rig.daemon.len(), 0, "the owner is on the screen: no screen host");
    assert!(rig.serve_args().contains("--app desktop:"), "{}", rig.serve_args());

    screen_says(rig.dir.path(), &login_window());
    let line = next(&mut watch.lines).await.expect("a line for the change");
    assert_eq!(line["screen"]["who"], "loginwindow", "{line}");
    assert!(following.ended_within(Duration::from_secs(5)).await, "the following session was not moved");
    assert!(!own.ended_within(Duration::from_secs(1)).await, "the own session was kicked");
    drop((following, own, watch));
    let log = rig.stop_and_log();
    let ends: Vec<Value> = log
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["ev"] == "session_end" && v["reason"] == "screen changed")
        .collect();
    assert_eq!(ends.len(), 1, "{log}");
}

#[tokio::test]
async fn screen_host_unavailable_falls_back_with_reason() {
    let rig = Rig::start(Owner::Me, Answer::Refuse("login window not ready"), login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let asked = tokio::time::Instant::now();
    let view = rig.ask(open(false)).await;
    assert!(asked.elapsed() < Duration::from_secs(5), "took {:?}", asked.elapsed());
    assert_eq!(view.first, json!({"ok": false, "error": "login window not ready"}));
    rig.svc.stop();
}

#[tokio::test]
async fn post_lines_are_never_logged() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    rig.daemon.say(0, &json!({"event": "post", "data": SECRET}));
    let dir = rig.dir.path().to_path_buf();
    until("the post to reach rapp-host screen", || {
        screen_in(&dir).iter().any(|v| v == &json!({"cmd": "post", "for": "loginwindow", "data": SECRET}))
    })
    .await;
    drop(view);
    let log = rig.stop_and_log();
    assert!(!log.contains(SECRET), "{log}");
    assert!(!log.contains("\"post\""), "{log}");
}

#[tokio::test]
async fn not_owner_never_follows() {
    let rig = Rig::start(Owner::Other, Answer::Spawn, login_window()).await;
    let apps = rig.ask(json!({"op": "list_apps"})).await;
    assert_eq!(apps.first["ok"], true, "{}", apps.first);
    assert!(apps.first["capabilities"].get("follows_screen").is_none(), "{}", apps.first);
    let watch = rig.ask(json!({"op": "watch_screen"})).await;
    assert_eq!(watch.first["ok"], false, "{}", watch.first);
    let view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert!(rig.serve_args().contains("--app desktop:"), "{}", rig.serve_args());
    assert_eq!(rig.daemon.len(), 0);
    rig.svc.stop();
}

#[tokio::test]
async fn not_installed_reports_installed_false() {
    let rig = Rig::start_full(Owner::None, Answer::Spawn, me_on_screen(), IDLE, true, console_login_window).await;
    let apps = rig.ask(json!({"op": "list_apps"})).await;
    assert_eq!(apps.first["capabilities"]["follows_screen"], true, "{}", apps.first);
    // Nothing runs `rapp-host screen` before the component is installed: the kernel says who is on the screen, so the
    // GUI can say the login window is there and the component is missing.
    let _w = rig.wait_screen(json!({"who": "loginwindow", "own": false, "installed": false})).await;
    let view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert!(rig.serve_args().contains("--app desktop:"), "{}", rig.serve_args());
    assert_eq!(rig.daemon.len(), 0);
    assert!(!screen_started(rig.dir.path()), "rapp-host screen ran without the component");
    rig.svc.stop();
}

#[tokio::test]
async fn screen_child_waits_for_install() {
    let rig = Rig::start_with(Owner::None, Answer::Spawn, login_window(), IDLE, false).await;
    tokio::time::sleep(RECHECK * 4).await;
    assert!(!screen_started(rig.dir.path()), "started with no owner file and no daemon");
    std::fs::write(rig.dir.path().join("owner"), format!("uid={ME}\nname=bruce\n")).unwrap();
    tokio::time::sleep(RECHECK * 4).await;
    assert!(!screen_started(rig.dir.path()), "started while the daemon does not answer status");
    let mut rig = rig;
    rig.daemon = fake_daemon(&rig.dir.path().join("screen.sock"), Answer::Spawn, rig.port);
    until("rapp-host screen to start once installed", || screen_started(rig.dir.path())).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    rig.svc.stop();
}

#[tokio::test]
async fn hand_over_refused_when_not_installed() {
    let rig = Rig::start(Owner::None, Answer::Spawn, me_on_screen()).await;
    let reply = rig.ask(json!({"op": "hand_over"})).await;
    assert_eq!(reply.first, json!({"ok": false, "error": "not installed"}));
    assert!(screen_in(rig.dir.path()).is_empty(), "{:?}", screen_in(rig.dir.path()));
    rig.svc.stop();
}

#[tokio::test]
async fn screen_change_stops_the_leaving_screen_host() {
    // Idle workers live long here: only the screen change can stop the host.
    let rig = Rig::start_with(Owner::Me, Answer::Spawn, login_window(), Duration::from_secs(3600), true).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert_eq!(rig.daemon.len(), 1);
    assert!(!rig.daemon.stopped(0));
    screen_says(rig.dir.path(), &me_on_screen());
    until("the login window's screen host to stop", || rig.daemon.stopped(0)).await;
    drop(view);
    rig.svc.stop();
}

#[tokio::test]
async fn screen_host_and_own_desktop_yield_to_each_other() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let on_screen = rig.ask_as("Mac", open(false)).await;
    let own = rig.ask_as("iPad", open(true)).await;
    assert_eq!(on_screen.first["ok"], true, "{}", on_screen.first);
    assert_eq!(own.first["ok"], true, "{}", own.first);
    assert_eq!(rig.daemon.len(), 1);

    // Typing on the screen: the owner's own desktop yields to the Mac.
    rig.daemon.say(0, &json!({"event": "input"}));
    let serve_in = rig.dir.path().join("serve.in");
    until("the own desktop to yield", || lines_in(&serve_in).iter().any(|v| v == &json!({"cmd": "yield", "by": "Mac"})))
        .await;
    assert!(!rig.daemon.heard(0).iter().any(|v| v["cmd"] == "yield"), "the screen host yielded to itself");

    // Typing on the own desktop: the screen host yields to the iPad.
    let mut f = std::fs::OpenOptions::new().append(true).open(rig.dir.path().join("serve.out")).unwrap();
    writeln!(f, "{}", json!({"event": "input"})).unwrap();
    until("the screen host to yield", || rig.daemon.heard(0).iter().any(|v| v == &json!({"cmd": "yield", "by": "iPad"})))
        .await;
    drop((on_screen, own));
    rig.svc.stop();
}

#[tokio::test]
async fn hand_over_asks_the_screen_child() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, me_on_screen()).await;
    let _w = rig.wait_screen(json!({"who": "user", "own": true})).await;
    let dir = rig.dir.path().to_path_buf();
    let asked = |n: usize| screen_in(&dir).iter().filter(|v| **v == json!({"cmd": "hand_over"})).count() >= n;

    let reply = tokio::spawn({
        let (ep, conn) = rig.connect().await;
        async move {
            let (_send, mut lines) = request(&conn, &json!({"op": "hand_over"})).await;
            let r = next(&mut lines).await;
            drop((conn, ep));
            r
        }
    });
    until("hand_over to reach rapp-host screen", || asked(1)).await;
    screen_says(rig.dir.path(), &json!({"event": "handed_over", "result": 0}));
    assert_eq!(reply.await.unwrap(), Some(json!({"ok": true})));

    let reply = tokio::spawn({
        let (ep, conn) = rig.connect().await;
        async move {
            let (_send, mut lines) = request(&conn, &json!({"op": "hand_over"})).await;
            let r = next(&mut lines).await;
            drop((conn, ep));
            r
        }
    });
    until("the second hand_over", || asked(2)).await;
    screen_says(rig.dir.path(), &json!({"event": "handed_over", "result": -1, "error": "this account is not on the screen"}));
    assert_eq!(reply.await.unwrap(), Some(json!({"ok": false, "error": "this account is not on the screen"})));
    rig.svc.stop();
}

#[tokio::test]
async fn an_older_client_keeps_the_own_desktop() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let _w = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    // No `follow`: what every client before follow-the-screen sends.
    let view = rig.ask(json!({"op": "open", "app": "desktop:"})).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert!(rig.serve_args().contains("--app desktop:"), "{}", rig.serve_args());
    assert_eq!(rig.daemon.len(), 0, "a screen host for a client that did not ask");
    // Nor is it moved when the screen changes.
    let mut view = view;
    screen_says(rig.dir.path(), &me_on_screen());
    assert!(!view.ended_within(Duration::from_secs(1)).await, "the own session was kicked");
    drop(view);
    rig.svc.stop();
}

#[tokio::test]
async fn a_blink_of_unclear_moves_nobody() {
    let rig = Rig::start(Owner::Me, Answer::Spawn, login_window()).await;
    let mut watch = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let mut view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert_eq!(rig.daemon.len(), 1);
    // Unclear for less than half a second, while the screen switches.
    screen_says(rig.dir.path(), &json!({"event": "screen", "owner": "unclear"}));
    tokio::time::sleep(Duration::from_millis(150)).await;
    screen_says(rig.dir.path(), &login_window());
    assert!(!view.ended_within(Duration::from_secs(1)).await, "kicked for a blink");
    assert!(!rig.daemon.stopped(0), "the screen host stopped for a blink");
    // Unclear that lasts: the session is moved, and the watcher hears it first.
    screen_says(rig.dir.path(), &json!({"event": "screen", "owner": "unclear"}));
    let line = next(&mut watch.lines).await.expect("a line");
    assert_eq!(line["screen"]["who"], "unclear", "{line}");
    assert!(view.ended_within(Duration::from_secs(5)).await, "not moved once unclear lasted");
    rig.svc.stop();
}

#[tokio::test]
async fn removing_the_component_moves_following_sessions() {
    // The kernel still says the login window: the screen does not change, the component goes.
    let rig =
        Rig::start_full(Owner::Me, Answer::Spawn, login_window(), Duration::from_secs(3600), true, console_login_window).await;
    let mut watch = rig.wait_screen(json!({"who": "loginwindow", "installed": true})).await;
    let mut view = rig.ask(open(false)).await;
    assert_eq!(view.first["ok"], true, "{}", view.first);
    assert_eq!(rig.daemon.len(), 1);
    std::fs::remove_file(rig.dir.path().join("owner")).unwrap();
    let line = next(&mut watch.lines).await.expect("a line");
    assert_eq!(line["screen"]["installed"], false, "{line}");
    assert_eq!(line["screen"]["who"], "loginwindow", "{line}");
    assert!(view.ended_within(Duration::from_secs(5)).await, "the following session stayed on the screen host");
    until("the screen host to stop", || rig.daemon.stopped(0)).await;
    rig.svc.stop();
}
