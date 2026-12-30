//! Shared fixtures: service (with fake rapp-host), raw B client, IPC and hub drivers.
#![allow(dead_code)]

pub mod devices;
#[cfg(unix)]
pub mod live_term;
#[cfg(unix)]
pub mod res_rig;
pub mod sharing;
// macOS and Linux (linux-tests): `window.rs` runs each window in a pty with that system's `script`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod term_rig;
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod window;

/// What the hub tells the app of a saved host the relay does not know, when the relay never knew it in this run
/// (rust/hub/src/link.rs `UNKNOWN_ID`): the relay's `unknown id` first, then what it means. Security patrol spec §7.3.
pub const UNKNOWN_ID: &str = "unknown id: the relay doesn't know this ID";

use quinn::{Connection, Endpoint};
use rapp_conn::{quic_facts, read_welcome, send_hello_with, Me, Pipe, Role};
use rapp_net::line::{read_json, write_json};
use rapp_net::quic::{bi, client_endpoint, connect, ALPN_PEER};
use rapp_service::{Runner, Service, UpdateOpts};
use rapp_update::fake::FakeRunner;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, DuplexStream, Lines};
use tokio::net::TcpStream;

pub const PASSWORD: &str = "a-pass-1";
pub const WAIT: Duration = Duration::from_secs(10);

/// The share numbers and local ports a test service hands out unless its test gives a range of
/// its own: off rApp's real range (`rapp_service::MAP_PORTS`, 28000-28999), so that a test never
/// listens on, or probes, the numbers of a rApp running on the developer's machine. Wide enough
/// for every test of one binary at once; the per-test ranges of `share_numbers.rs`, `maps.rs`
/// and `share_set.rs` sit below it.
pub const TEST_PORTS: (u16, u16) = (29800, 100);

/// A temp dir with `rapp-host` / `rapp-client` / `rapp-term` symlinked to the fake workers, and
/// `rapp-center` to the real state service. Windows: copies named `<name>.exe` (a symlink needs
/// admin rights or developer mode there, and `bins::find` looks for the `.exe` name).
pub fn bins() -> TempDir {
    bins_with_host(env!("CARGO_BIN_EXE_fake-rapp-host"))
}

/// `bins()`, with `rapp-host` linked to `program` instead of the fake echo worker.
pub fn bins_with_host(program: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, target) in [
        ("rapp-host", program),
        ("rapp-client", env!("CARGO_BIN_EXE_fake-rapp-client")),
        ("rapp-term", env!("CARGO_BIN_EXE_fake-rapp-term")),
        ("rapp-center", env!("CARGO_BIN_EXE_test-rapp-center")),
    ] {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, dir.path().join(name)).unwrap();
        #[cfg(windows)]
        std::fs::copy(target, dir.path().join(format!("{name}.exe"))).unwrap();
    }
    dir
}

/// `rapp-cli`, built next to the other programs of this test run.
pub fn cli_bin() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| built("rapp-cli")).clone()
}

/// The real `rapp-term`, built the same way.
pub fn term_bin() -> PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| built("rapp-term")).clone()
}

/// The program of `package`. `cargo build` is the same build the test run itself did (a no-op when the binary is
/// current); it is bounded so a held build lock cannot make the test wait forever.
fn built(package: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_BIN_EXE_fake-rapp-host")).parent().unwrap().to_path_buf();
    let mut build = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    build.args(["build", "-p", package, "--quiet"]);
    if dir.file_name().is_some_and(|n| n == "release") {
        build.arg("--release");
    }
    let mut child = build.spawn().expect("cargo starts");
    let deadline = std::time::Instant::now() + Duration::from_secs(300);
    loop {
        match child.try_wait().unwrap() {
            Some(status) => {
                assert!(status.success(), "cargo build -p {package} failed");
                break;
            }
            None if std::time::Instant::now() > deadline => {
                let _ = child.kill();
                panic!("cargo build -p {package} took too long");
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    let bin = dir.join(format!("{package}{}", std::env::consts::EXE_SUFFIX));
    assert!(bin.exists(), "{} was not built", bin.display());
    bin
}

pub fn host_log(bins: &Path) -> String {
    std::fs::read_to_string(bins.join("host.log")).unwrap_or_default()
}

pub struct TestService {
    pub svc: Service,
    pub home: TempDir,
    pub bins: TempDir,
    pub id: String,
}

pub fn service_json(home: &Path) {
    let cfg = json!({
        "id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0,
    });
    rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
}

pub async fn start_service(home: &Path, bins: &Path, idle: Duration) -> Service {
    start_service_ports(home, bins, idle, (0, 0)).await
}

/// `start_service`, giving other devices' shares local ports from `map_ports` (the first one,
/// and how many): for a test that counts on which port it gets.
pub async fn start_service_ports(home: &Path, bins: &Path, idle: Duration, map_ports: (u16, u16)) -> Service {
    start_service_opts(home, bins, idle, map_ports, true).await
}

/// `start_service_ports`, with `own_ports` (whether this device serves its own share numbers):
/// off for a sharer whose numbers a visitor on the same machine must be able to take.
pub async fn start_service_opts(home: &Path, bins: &Path, idle: Duration, map_ports: (u16, u16), own_ports: bool) -> Service {
    Service::start(rapp_service::Opts {
        home: home.to_path_buf(),
        bin_dir: Some(bins.to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: idle,
        log_dir: home.join("logs"),
        runner: Arc::new(FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports,
        own_ports,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap()
}

/// A service with its external programs scripted by `runner` and the updater set up by `update`.
pub async fn start_service_with(
    home: &Path,
    bins: &Path,
    runner: Arc<dyn Runner>,
    update: Option<UpdateOpts>,
) -> Service {
    Service::start(rapp_service::Opts {
        home: home.to_path_buf(),
        bin_dir: Some(bins.to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.join("logs"),
        runner,
        update,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap()
}

/// A service on a fresh home dir with the fake workers.
pub async fn service() -> TestService {
    service_with_idle(Duration::from_secs(60)).await
}

/// Like `service()`, with `Resident::System` on Windows so auto-lock tests exercise locking (spec §6.9).
pub async fn service_for_autolock() -> TestService {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let svc = Service::start(rapp_service::Opts {
        home: home.path().to_path_buf(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.path().join("logs"),
        runner: Arc::new(FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: (0, 0),
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: if cfg!(windows) { Some(rapp_service::Resident::System) } else { None },
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    TestService { svc, home, bins, id }
}

pub async fn service_with_idle(idle: Duration) -> TestService {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let svc = start_service(home.path(), bins.path(), idle).await;
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    TestService { svc, home, bins, id }
}

/// Every line of `<home>/logs/<file>` so far.
pub fn read_log(home: &Path, file: &str) -> Vec<Value> {
    let text = std::fs::read_to_string(home.join("logs").join(file)).unwrap_or_default();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// Every line of the service's `service.log` so far.
pub fn log_events(home: &Path) -> Vec<Value> {
    read_log(home, "service.log")
}

/// Waits for an `ev` line in `service.log` that `pred` accepts.
pub async fn wait_log(home: &Path, ev: &str, pred: impl Fn(&Value) -> bool) -> Value {
    wait_log_in(home, "service.log", ev, pred).await
}

/// Waits for an `ev` line in `<home>/logs/<file>` that `pred` accepts.
pub async fn wait_log_in(home: &Path, file: &str, ev: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        if let Some(v) = read_log(home, file).into_iter().find(|v| v["ev"] == ev && pred(v)) {
            return v;
        }
        assert!(tokio::time::Instant::now() < deadline, "no {ev} in {file}: {:?}", read_log(home, file));
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

// ---- IPC ----

pub struct Ipc {
    lines: Lines<BufReader<tokio::net::tcp::OwnedReadHalf>>,
    w: tokio::net::tcp::OwnedWriteHalf,
}

/// The commands that want the owner's token (`rapp_service::ipc::OWNER_ONLY`, SF-261213-31 ①).
pub const OWNER_ONLY: [&str; 6] = ["connect", "show_key", "set_password", "set_relay", "center_backup_set", "center_restore"];

impl Ipc {
    pub async fn open(svc: &Service, home: &Path) -> Ipc {
        let token = std::fs::read_to_string(home.join("ipc.token")).unwrap();
        // As the app: the owner's token too, for the whole connection (SF-261213-31 ①).
        let owner = std::fs::read_to_string(home.join("owner.token")).ok();
        Ipc::open_as(svc, token.trim(), owner.as_deref().map(str::trim)).await
    }

    /// As a program that reads only `ipc.token` (the Host, in its sandbox).
    pub async fn open_with(svc: &Service, token: &str) -> Ipc {
        Ipc::open_as(svc, token, None).await
    }

    pub async fn open_as(svc: &Service, token: &str, owner: Option<&str>) -> Ipc {
        let tcp = TcpStream::connect(("127.0.0.1", svc.ipc_port)).await.unwrap();
        let (r, w) = tcp.into_split();
        let mut ipc = Ipc { lines: BufReader::new(r).lines(), w };
        let mut first = json!({"token": token});
        if let Some(o) = owner {
            first["owner"] = json!(o);
        }
        ipc.send(first).await;
        ipc
    }

    pub async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    /// Next line, or Null on EOF.
    pub async fn next(&mut self) -> Value {
        self.next_within(WAIT).await.expect("ipc reply")
    }

    /// The next line if it comes within `d` (Null on EOF), else None; a line that comes later is still read then.
    pub async fn next_within(&mut self, d: Duration) -> Option<Value> {
        let line = tokio::time::timeout(d, self.lines.next_line()).await.ok()?.unwrap();
        Some(line.map(|l| serde_json::from_str(&l).unwrap()).unwrap_or(Value::Null))
    }

    /// Sends a command and returns its reply, skipping pushed `changed` events.
    pub async fn call(&mut self, v: Value) -> Value {
        self.send(v).await;
        loop {
            let r = self.next().await;
            if r.get("event").is_none() {
                return r;
            }
        }
    }
}

pub async fn ipc_once(svc: &Service, home: &Path, cmd: Value) -> Value {
    Ipc::open(svc, home).await.call(cmd).await
}

// ---- raw B side ----

pub fn b_endpoint() -> Endpoint {
    client_endpoint("127.0.0.1:0".parse().unwrap()).unwrap()
}

pub async fn dial(ep: &Endpoint, addr: SocketAddr, alpn: &[u8]) -> Connection {
    connect(ep, addr, alpn, Duration::from_secs(2)).await.unwrap()
}

pub async fn req(conn: &Connection, v: Value) -> Value {
    let mut s = bi(conn.open_bi().await.unwrap());
    write_json(&mut s, &v).await.unwrap();
    read_json(&mut s).await.unwrap()
}

/// Direct QUIC connection to A authenticated with `auth`.
pub async fn direct(ep: &Endpoint, a: SocketAddr, auth: Value) -> (Connection, Value) {
    let conn = dial(ep, a, ALPN_PEER).await;
    let r = req(&conn, auth).await;
    (conn, r)
}

pub fn a_addr(svc: &Service) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], svc.port))
}

// ---- rapp/2 B side ----

/// A `rapp/2` connection to A showing `id`'s certificate.
pub async fn dial2(a: SocketAddr, id: &rapp_wire::Identity) -> Connection {
    let ep = b_endpoint();
    let cfg = rapp_wire::tls::device_client_config(id, rapp_wire::tls::ALPN_DEVICE).unwrap();
    let connecting = ep.connect_with(cfg, a, "rapp").unwrap();
    tokio::time::timeout(Duration::from_secs(5), connecting).await.expect("connect in time").unwrap()
}

/// The hello (with A's password, as on a device's first login) and one request on a fresh stream,
/// written together as B does; the welcome is checked through `quic_facts` and `read_welcome`.
/// Returns the pipe positioned at the reply.
pub async fn hello_and_send(
    conn: &Connection,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: Option<&rapp_wire::Key>,
    request: Value,
) -> anyhow::Result<Pipe> {
    hello_and_send_with(conn, id, a_id, key, Some(PASSWORD), request).await
}

/// `hello_and_send` carrying `password` (None: none) in the hello.
pub async fn hello_and_send_with(
    conn: &Connection,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: Option<&rapp_wire::Key>,
    password: Option<&str>,
    request: Value,
) -> anyhow::Result<Pipe> {
    let facts = quic_facts(conn, &id.fp, Role::Client)?;
    let mut pipe: Pipe = Box::new(bi(conn.open_bi().await?));
    send_hello_with(&mut pipe, &facts, &Me { id: "", name: "test-b", key }, password).await?;
    write_json(&mut pipe, &request).await?;
    tokio::time::timeout(WAIT, read_welcome(&mut pipe, &facts, key, a_id, None)).await??;
    Ok(pipe)
}

/// `hello_and_send` from a device's own service that has not logged in: the hello asks in as a guest of the center
/// service (center spec §11), with no password.
pub async fn hello_and_send_guest(
    conn: &Connection,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: &rapp_wire::Key,
    request: Value,
) -> anyhow::Result<Pipe> {
    let facts = quic_facts(conn, &id.fp, Role::Client)?;
    let mut pipe: Pipe = Box::new(bi(conn.open_bi().await?));
    rapp_conn::send_hello_guest(&mut pipe, &facts, &Me { id: "", name: "test-b", key: Some(key) }).await?;
    write_json(&mut pipe, &request).await?;
    tokio::time::timeout(WAIT, read_welcome(&mut pipe, &facts, Some(key), a_id, None)).await??;
    Ok(pipe)
}

/// The device at `b_home` (its `device` identity, named as its `service.json` says, else `test-b`)
/// logs in to `a` with the device password, so that from now on `a` lets it in on its own
/// (device-password spec §5.1). A must trust a key: the one it holds is used.
pub async fn login(a: &TestService, b_home: &Path) {
    let id = rapp_wire::Identity::load_or_create(b_home, "device").unwrap();
    let name = std::fs::read(b_home.join("service.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["name"].as_str().map(str::to_string))
        .unwrap_or_else(|| "test-b".into());
    let key = ipc_once(&a.svc, a.home.path(), json!({"cmd":"show_key"})).await["key"].as_str().expect("a holds a key").parse().unwrap();
    let conn = dial2(a_addr(&a.svc), &id).await;
    let facts = quic_facts(&conn, &id.fp, Role::Client).unwrap();
    let mut pipe: Pipe = Box::new(bi(conn.open_bi().await.unwrap()));
    send_hello_with(&mut pipe, &facts, &Me { id: "", name: &name, key: Some(&key) }, Some(PASSWORD)).await.unwrap();
    write_json(&mut pipe, &json!({"op":"ping"})).await.unwrap();
    tokio::time::timeout(WAIT, read_welcome(&mut pipe, &facts, Some(&key), &a.id, None)).await.unwrap().expect("logged in");
    let r = tokio::time::timeout(WAIT, rapp_net::line::read_json(&mut pipe)).await.unwrap().unwrap();
    assert_eq!(r["ok"], true, "{r}");
    conn.close(0u32.into(), b"");
}

/// For a device that must be logged in to `a` before its service starts: a dir holding a
/// `device` identity that has logged in. [`use_identity`] puts it in the device's home.
pub async fn logged_in_identity(a: &TestService) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    login(a, dir.path()).await;
    dir
}

/// Copies the `device` identity in `from` into `home` (before its service starts).
pub fn use_identity(from: &Path, home: &Path) {
    for f in ["device.crt", "device.key"] {
        std::fs::copy(from.join(f), home.join(f)).unwrap();
    }
}

/// `hello_and_send` and the reply to the request.
pub async fn req2(
    conn: &Connection,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: Option<&rapp_wire::Key>,
    request: Value,
) -> anyhow::Result<Value> {
    let mut pipe = hello_and_send(conn, id, a_id, key, request).await?;
    tokio::time::timeout(WAIT, read_json(&mut pipe)).await?
}

// ---- hub driver ----

/// The hub on stdin/stdout. `path` events (one per link the hub caches) come at any time, so `next`
/// sets them aside; `wait_path` and `take_paths` read them.
pub struct Hub {
    w: DuplexStream,
    lines: Lines<BufReader<DuplexStream>>,
    pub task: tokio::task::JoinHandle<anyhow::Result<()>>,
    pub home: PathBuf,
    paths: Vec<Value>,
    nets: Vec<Value>,
}

impl Hub {
    pub fn start(home: &Path, bins: &Path) -> Hub {
        Hub::start_with(home, bins, None, Default::default())
    }

    /// A hub that writes no log of its own and answers `logs` from `log_dir`.
    pub fn start_reading_logs(home: &Path, bins: &Path, log_dir: &Path) -> Hub {
        Hub::start_full(home, bins, None, Default::default(), rapp_net::log::Log::none(), Some(log_dir.to_path_buf()), None, false, false)
    }

    /// Like `start`, with the presence probe running every `every`.
    pub fn start_with_presence(home: &Path, bins: &Path, every: Duration) -> Hub {
        Hub::start_with(home, bins, Some(every), Default::default())
    }

    /// Like `start`, with the LAN upgrade on `times` instead of the real ones.
    pub fn start_with_upgrade(home: &Path, bins: &Path, times: rapp_hub::UpgradeTimes) -> Hub {
        Hub::start_with(home, bins, None, times)
    }

    /// A hub that has no log dir: `logs` without `id` is refused.
    pub fn start_without_log_dir(home: &Path, bins: &Path) -> Hub {
        Hub::start_full(home, bins, None, Default::default(), rapp_net::log::Log::none(), None, None, false, false)
    }

    /// The hub of an app with no service (iOS): it listens on the local ports of other devices'
    /// shares itself, from `map_ports`.
    pub fn start_with_ports(home: &Path, bins: &Path, map_ports: (u16, u16)) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, None, Default::default(), log, Some(home.join("logs")), Some(map_ports), false, false)
    }

    /// A phone's hub (iOS): it owns `service.json`'s relay and key, registers its id there, and listens on the
    /// local ports of other devices' shares itself, from `map_ports`.
    pub fn start_phone(home: &Path, bins: &Path, map_ports: (u16, u16)) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, None, Default::default(), log, Some(home.join("logs")), Some(map_ports), false, true)
    }

    /// The hub of an app that goes quiet in the background (Android): `presence` `paused` stops its dials.
    pub fn start_quiet_with_presence(home: &Path, bins: &Path, every: Duration) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, Some(every), Default::default(), log, Some(home.join("logs")), None, true, false)
    }

    /// Both `start_quiet_with_presence` and `start_owning`, as on Android, with no presence probe.
    pub fn start_quiet_owning(home: &Path, bins: &Path) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, None, Default::default(), log, Some(home.join("logs")), None, true, true)
    }

    /// The hub of an app with no service (iOS, Android): it owns `service.json`'s relay and key, and
    /// registers this device's id with the relay.
    pub fn start_owning(home: &Path, bins: &Path) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, None, Default::default(), log, Some(home.join("logs")), None, false, true)
    }

    fn start_with(home: &Path, bins: &Path, every: Option<Duration>, upgrade: rapp_hub::UpgradeTimes) -> Hub {
        let log = rapp_net::log::Log::file(&home.join("logs"), "hub.log");
        Hub::start_full(home, bins, every, upgrade, log, Some(home.join("logs")), None, false, false)
    }

    #[allow(clippy::too_many_arguments)]
    fn start_full(
        home: &Path,
        bins: &Path,
        every: Option<Duration>,
        upgrade: rapp_hub::UpgradeTimes,
        log: rapp_net::log::Log,
        log_dir: Option<PathBuf>,
        map_ports: Option<(u16, u16)>,
        quiet_paused: bool,
        owns_access: bool,
    ) -> Hub {
        let (cmd_r, cmd_w) = tokio::io::duplex(1 << 16);
        let (out_r, out_w) = tokio::io::duplex(1 << 16);
        let opts = rapp_hub::Opts {
            home: home.to_path_buf(),
            bin_dir: Some(bins.to_path_buf()),
            log,
            presence_every: every,
            upgrade,
            name: None,
            owns_access,
            embed_only: false,
            dual_stack: false,
            log_dir,
            map_ports,
            quiet_paused,
            wait_folded: false,
            marker_dir: home.join("config"),
        };
        let task = tokio::spawn(rapp_hub::run(opts, cmd_r, out_w));
        Hub { w: cmd_w, lines: BufReader::new(out_r).lines(), task, home: home.to_path_buf(), paths: Vec::new(), nets: Vec::new() }
    }

    pub async fn send(&mut self, v: Value) {
        self.w.write_all(format!("{v}\n").as_bytes()).await.unwrap();
    }

    /// The next event line, whatever it is.
    async fn next_any(&mut self) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(15), self.lines.next_line())
            .await
            .expect("hub event in time")
            .unwrap()
            .expect("hub output open");
        serde_json::from_str(&line).unwrap()
    }

    /// The next event that is not a `path` or `net` event (those are kept for `wait_path` /
    /// `take_paths` and `wait_net`).
    pub async fn next(&mut self) -> Value {
        loop {
            let v = self.next_any().await;
            match v["event"].as_str() {
                Some("path") => self.paths.push(v),
                Some("net") => self.nets.push(v),
                _ => return v,
            }
        }
    }

    /// Waits up to `within` for a `net` event that `pred` accepts, dropping the `net` events
    /// before it; other events read meanwhile are dropped too (none may be an error).
    pub async fn wait_net(&mut self, within: Duration, pred: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.nets.iter().position(&pred) {
            return self.nets.drain(..=i).next_back().unwrap();
        }
        self.nets.clear();
        let deadline = tokio::time::Instant::now() + within;
        loop {
            let v = tokio::time::timeout_at(deadline, self.next_any()).await.expect("net event in time");
            assert_ne!(v["event"], "error", "{v}");
            if v["event"] == "net" && pred(&v) {
                return v;
            }
        }
    }

    /// Waits up to `within` for an `ev` event that `pred` accepts; other events read meanwhile
    /// are dropped (none may be an error).
    pub async fn wait_event(&mut self, ev: &str, within: Duration, pred: impl Fn(&Value) -> bool) -> Value {
        let deadline = tokio::time::Instant::now() + within;
        loop {
            let v = tokio::time::timeout_at(deadline, self.next()).await.unwrap_or_else(|_| panic!("{ev} event in time"));
            assert_ne!(v["event"], "error", "{v}");
            if v["event"] == ev && pred(&v) {
                return v;
            }
        }
    }

    /// The `net` events set aside so far, oldest first; clears them.
    pub fn take_nets(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.nets)
    }

    /// Waits (within `WAIT`) for the `path` event `id` → `path`, dropping the `path` events before it
    /// and any other event read meanwhile (none may be an error).
    pub async fn wait_path(&mut self, id: &str, path: &str) {
        let want = json!({"event":"path","id":id,"path":path});
        if let Some(i) = self.paths.iter().position(|p| *p == want) {
            self.paths.drain(..=i);
            return;
        }
        self.paths.clear();
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let v = tokio::time::timeout_at(deadline, self.next_any()).await.expect("path event in time");
            assert_ne!(v["event"], "error", "{v}");
            if v == want {
                return;
            }
        }
    }

    /// The `path` events set aside so far, oldest first; clears them.
    pub fn take_paths(&mut self) -> Vec<Value> {
        std::mem::take(&mut self.paths)
    }

    pub async fn call(&mut self, v: Value) -> Value {
        self.send(v).await;
        self.next().await
    }

    /// Sends `v` to a host whose fingerprint the hub saves on this connect: the hub first says so with a
    /// `hosts` event (no `req`), then answers. Returns the fingerprint `id` has in that event, and the answer.
    pub async fn call_learning_fp(&mut self, v: Value, id: &str) -> (Value, Value) {
        self.send(v).await;
        let hosts = self.next().await;
        assert_eq!((&hosts["event"], &hosts["req"]), (&json!("hosts"), &Value::Null), "{hosts}");
        let row = hosts["hosts"].as_array().into_iter().flatten().find(|h| h["id"] == id);
        let fp = row.map(|h| h["fp"].clone()).unwrap_or(Value::Null);
        (fp, self.next().await)
    }

    /// Closes stdin and waits for the hub to exit; returns remaining events (`path` and `net` events left out).
    pub async fn finish(mut self) -> Vec<Value> {
        self.w.shutdown().await.unwrap();
        drop(self.w);
        let mut rest = Vec::new();
        while let Ok(Some(l)) = tokio::time::timeout(Duration::from_secs(10), self.lines.next_line()).await.unwrap() {
            let v: Value = serde_json::from_str(&l).unwrap();
            if v["event"] != "path" && v["event"] != "net" {
                rest.push(v);
            }
        }
        self.task.await.unwrap().unwrap();
        rest
    }
}

// ---- in-process relay ----

/// A relay on an ephemeral UDP port with its own data dir. `restart` brings it back on the same
/// port and data (so the key and the relay's fingerprint stay valid).
pub struct RelayRig {
    pub relay: Option<rapp_relay::server::Relay>,
    pub data: TempDir,
    pub key: rapp_wire::Key,
    pub addr: String,
}

impl RelayRig {
    pub async fn start() -> RelayRig {
        Self::start_enroll(rapp_relay::config::Enroll::Open).await
    }

    /// A relay that lets a device be connected to `per_min` times a minute (the default is 60),
    /// for tests that open more forwards than that.
    pub async fn start_with_connect_limit(per_min: u32) -> RelayRig {
        let data = tempfile::tempdir().unwrap();
        let mut config = rapp_relay::config::Config { listen: "127.0.0.1:0".parse().unwrap(), tcp: None, ..Default::default() };
        config.limits.connect_per_target_per_min = per_min;
        let relay = Self::boot_config(data.path(), config).await;
        let key = rapp_wire::Key::new_for_relay(&relay.fp);
        relay.registry().set_join_hash(&rapp_wire::join_hash(&key.join())).unwrap();
        let addr = relay.addr.to_string();
        RelayRig { relay: Some(relay), data, key, addr }
    }

    /// A relay with its `limits` as `tune` leaves them (the public relay's, say).
    pub async fn start_limits(tune: impl FnOnce(&mut rapp_relay::config::Limits)) -> RelayRig {
        let data = tempfile::tempdir().unwrap();
        let mut config = rapp_relay::config::Config { listen: "127.0.0.1:0".parse().unwrap(), tcp: None, ..Default::default() };
        tune(&mut config.limits);
        let relay = Self::boot_config(data.path(), config).await;
        let key = rapp_wire::Key::new_for_relay(&relay.fp);
        relay.registry().set_join_hash(&rapp_wire::join_hash(&key.join())).unwrap();
        let addr = relay.addr.to_string();
        RelayRig { relay: Some(relay), data, key, addr }
    }

    /// A relay whose enrollment is `enroll` (`Closed`: new devices are answered `closed`).
    pub async fn start_enroll(enroll: rapp_relay::config::Enroll) -> RelayRig {
        let data = tempfile::tempdir().unwrap();
        let relay = Self::boot_with(data.path(), "127.0.0.1:0".parse().unwrap(), enroll).await;
        let key = rapp_wire::Key::new_for_relay(&relay.fp);
        relay.registry().set_join_hash(&rapp_wire::join_hash(&key.join())).unwrap();
        let addr = relay.addr.to_string();
        RelayRig { relay: Some(relay), data, key, addr }
    }

    async fn boot(data: &Path, listen: SocketAddr) -> rapp_relay::server::Relay {
        Self::boot_with(data, listen, rapp_relay::config::Enroll::Open).await
    }

    async fn boot_with(data: &Path, listen: SocketAddr, enroll: rapp_relay::config::Enroll) -> rapp_relay::server::Relay {
        Self::boot_config(data, rapp_relay::config::Config { listen, enroll, tcp: None, ..Default::default() }).await
    }

    async fn boot_config(data: &Path, config: rapp_relay::config::Config) -> rapp_relay::server::Relay {
        let opts = rapp_relay::server::Opts {
            data: data.to_path_buf(),
            config,
            log: rapp_net::log::Log::file(data, "relay.log"),
            enroll_from_env: false,
        };
        rapp_relay::server::Relay::start(opts).await.expect("relay starts")
    }

    /// Streams the relay was asked to relay so far (audited ones, failures, and the short ones it only counts).
    pub fn streams(&self) -> u64 {
        let relay = self.relay.as_ref().expect("relay running");
        relay.audit().flush();
        let lines = rapp_relay::audit::read(self.data.path(), None, None, None).unwrap_or_default();
        lines
            .iter()
            .map(|v| match v["ev"].as_str() {
                Some("relayed") => 1,
                Some("probes") => v["n"].as_u64().unwrap_or(0),
                _ => 0,
            })
            .sum()
    }

    pub async fn stop(&mut self) {
        if let Some(r) = self.relay.take() {
            r.stop().await;
        }
    }

    pub async fn restart(&mut self) {
        self.stop().await;
        // The old socket is released a moment after `stop` returns.
        let listen: SocketAddr = self.addr.parse().unwrap();
        for _ in 0..50 {
            if std::net::UdpSocket::bind(listen).is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.relay = Some(Self::boot(self.data.path(), listen).await);
    }
}

/// B's side of the relay: its own endpoint and identity, dialed in with `key`.
pub async fn relay_conn(
    rig: &RelayRig,
    id: &rapp_wire::Identity,
    key: &rapp_wire::Key,
) -> (Endpoint, rapp_conn::relay::RelayConn) {
    let ep = b_endpoint();
    let conn = tokio::time::timeout(WAIT, rapp_conn::relay::RelayConn::dial(&ep, &rig.addr, key, id))
        .await
        .expect("dial in time")
        .expect("dial");
    (ep, conn)
}

/// The service's status once `pred` accepts it (within `WAIT`).
pub async fn wait_status(ipc: &mut Ipc, pred: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let st = ipc.call(json!({"cmd":"status"})).await;
        if pred(&st) {
            return st;
        }
        assert!(tokio::time::Instant::now() < deadline, "status never matched: {st}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// A service whose `service.json` already names `relay` and `key`; its LAN address is a dummy.
pub async fn service_on_relay(addr: &str, key: &rapp_wire::Key) -> TestService {
    service_on_relay_lan(addr, key, Some(vec!["127.0.0.1:1".into()])).await
}

/// Like `service_on_relay`, registering `lan` (None: the service's own addresses).
pub async fn service_on_relay_lan(addr: &str, key: &rapp_wire::Key, lan: Option<Vec<String>>) -> TestService {
    service_on_relay_with(addr, key, lan, |_| {}).await
}

/// Like `service_on_relay_lan`, with `tune` given the `Opts` last (its `home` is the service's home,
/// for files that must exist before it starts).
pub async fn service_on_relay_with(
    addr: &str,
    key: &rapp_wire::Key,
    lan: Option<Vec<String>>,
    tune: impl FnOnce(&mut rapp_service::Opts),
) -> TestService {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    let cfg = json!({
        "id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0,
        "relay": addr, "key": key.to_string(),
    });
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let mut opts = rapp_service::Opts {
        home: home.path().to_path_buf(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.path().join("logs"),
        runner: Arc::new(FakeRunner::new()),
        update: None,
        data_root: None,
        advertise_lan: lan,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
    };
    tune(&mut opts);
    let svc = Service::start(opts).await.unwrap();
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    TestService { svc, home, bins, id }
}

/// A hub home whose `service.json` names the relay and the key.
pub fn hub_relay(home: &Path, addr: &str, key: &rapp_wire::Key) {
    rapp_net::config::write_json(&home.join("service.json"), &json!({"relay": addr, "key": key.to_string()})).unwrap();
}

/// A service on `rig` (registering `lan`; None: its own addresses), once it is connected there.
pub async fn a_on_relay(rig: &RelayRig, lan: Option<Vec<String>>) -> TestService {
    a_on_relay_ports(rig, lan, TEST_PORTS).await
}

/// `a_on_relay`, with the local ports of other devices' shares (and the share numbers) from `map_ports`.
pub async fn a_on_relay_ports(rig: &RelayRig, lan: Option<Vec<String>>, map_ports: (u16, u16)) -> TestService {
    let a = service_on_relay_with(&rig.addr, &rig.key, lan, |o| o.map_ports = map_ports).await;
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    wait_status(&mut ipc, |s| s["relay"] == "connected").await;
    a
}

/// The hub's `hosts.json` as saved.
pub fn saved_hosts(home: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join("hosts.json")).unwrap()).unwrap()
}

/// A `hosts` event without this app's own `me` (fingerprint) and `name`, which differ per run; both must be there.
pub fn hosts_rest(mut v: Value) -> Value {
    let o = v.as_object_mut().unwrap();
    assert!(o.remove("me").is_some_and(|m| m.as_str().is_some_and(|m| m.len() == 64)), "{o:?}");
    assert!(o.remove("name").is_some_and(|n| n.is_string()), "{o:?}");
    v
}

/// The next hub event that is not a presence line (nor a `path` event).
pub async fn reply(hub: &mut Hub) -> Value {
    loop {
        let r = hub.next().await;
        if r["event"] != "presence" {
            return r;
        }
    }
}

/// Waits (within `WAIT`) for `presence` of `id` with `online`: offline says why, online says nothing more.
pub async fn next_presence(hub: &mut Hub, id: &str, online: bool) {
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = tokio::time::timeout_at(deadline, hub.next()).await.expect("presence in time");
        assert_ne!(r["event"], "error", "{r}");
        if (&r["event"], &r["id"], &r["online"]) == (&json!("presence"), &json!(id), &json!(online)) {
            // Offline says why; online says nothing more.
            assert_eq!(r["error"].as_str().is_some_and(|e| !e.is_empty()), !online, "{r}");
            return;
        }
    }
}

/// How many `connect` lookups the relay answered with `result`.
pub fn relay_connects(rig: &RelayRig, result: &str) -> usize {
    rig.relay.as_ref().expect("relay running").audit().flush();
    let lines = rapp_relay::audit::read(rig.data.path(), None, None, None).unwrap_or_default();
    lines.iter().filter(|v| v["ev"] == "connect" && v["result"] == result).count()
}

// ---- a LAN that can be cut ----

/// A UDP forwarder on `127.0.0.1:0` standing in for a host's LAN address: while open, what reaches it
/// goes on to the target (one upstream socket per sender, so replies find their way back); while
/// closed (the start), everything is dropped.
pub struct LanGate {
    addr: SocketAddr,
    open: Arc<std::sync::atomic::AtomicBool>,
    to: Arc<std::sync::Mutex<Option<SocketAddr>>>,
    task: tokio::task::JoinHandle<()>,
}

impl LanGate {
    pub async fn start() -> LanGate {
        let front = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let addr = front.local_addr().unwrap();
        let (open, to) = (Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(std::sync::Mutex::new(None)));
        let task = tokio::spawn(gate_forward(front, open.clone(), to.clone()));
        LanGate { addr, open, to, task }
    }

    pub fn addr(&self) -> String {
        self.addr.to_string()
    }

    /// Where packets go (for senders seen from now on).
    pub fn forward_to(&self, to: SocketAddr) {
        *self.to.lock().unwrap() = Some(to);
    }

    pub fn open(&self) {
        self.open.store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn close(&self) {
        self.open.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Drop for LanGate {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn gate_forward(
    front: Arc<tokio::net::UdpSocket>,
    open: Arc<std::sync::atomic::AtomicBool>,
    to: Arc<std::sync::Mutex<Option<SocketAddr>>>,
) {
    let is_open = |o: &std::sync::atomic::AtomicBool| o.load(std::sync::atomic::Ordering::SeqCst);
    let mut ups: std::collections::HashMap<SocketAddr, Arc<tokio::net::UdpSocket>> = Default::default();
    // The reply pumps end with this task (dropping the set aborts them).
    let mut pumps = tokio::task::JoinSet::new();
    let mut buf = vec![0u8; 65536];
    while let Ok((n, from)) = front.recv_from(&mut buf).await {
        let target = *to.lock().unwrap();
        let Some(target) = target.filter(|_| is_open(&open)) else { continue };
        let up = match ups.get(&from) {
            Some(up) => up.clone(),
            None => {
                let up = Arc::new(tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap());
                up.connect(target).await.unwrap();
                let (back, front, open) = (up.clone(), front.clone(), open.clone());
                pumps.spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    while let Ok(n) = back.recv(&mut buf).await {
                        if is_open(&open) {
                            let _ = front.send_to(&buf[..n], from).await;
                        }
                    }
                });
                ups.insert(from, up.clone());
                up
            }
        };
        let _ = up.send(&buf[..n]).await;
    }
}

/// B's relayed request: `relay_to`, TLS, hello (with A's password) and `request` in one go; returns
/// the pipe at the reply.
pub async fn relayed_request(
    b: &rapp_conn::relay::RelayConn,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: &rapp_wire::Key,
    request: Value,
) -> rapp_conn::Pipe {
    relayed_request_with(b, id, a_id, key, Some(PASSWORD), request).await
}

/// `relayed_request` carrying `password` (None: none) in the hello.
pub async fn relayed_request_with(
    b: &rapp_conn::relay::RelayConn,
    id: &rapp_wire::Identity,
    a_id: &str,
    key: &rapp_wire::Key,
    password: Option<&str>,
    request: Value,
) -> rapp_conn::Pipe {
    let stream = tokio::time::timeout(WAIT, b.relay_to(a_id)).await.expect("relay_to in time").unwrap();
    let (mut pipe, facts) = tokio::time::timeout(WAIT, rapp_conn::e2e_connect(stream, id)).await.unwrap().unwrap();
    let me = rapp_conn::Me { id: "", name: "test-b", key: Some(key) };
    rapp_conn::send_hello_with(&mut pipe, &facts, &me, password).await.unwrap();
    write_json(&mut pipe, &request).await.unwrap();
    tokio::time::timeout(WAIT, rapp_conn::read_welcome(&mut pipe, &facts, Some(key), a_id, None))
        .await
        .unwrap()
        .unwrap();
    pipe
}

/// A steady machine for the service's load sampler: cpu 10%, memory 50% of 16 GB, heat normal, every 200 ms.
pub fn fake_load() -> rapp_service::LoadOpts {
    use rapp_service::load::{Cpu, Heat, HeatLevel, Mem, Sample, Sampler};
    struct Steady;
    impl Sampler for Steady {
        fn sample(&mut self) -> Sample {
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            Sample {
                at,
                cpu: Some(Cpu { pct: 10.0, cores: 8, load1: None }),
                mem: Some(Mem { total: 16_000_000_000, avail: 8_000_000_000, swap_used: None, pressure: None }),
                heat: Some(Heat { level: HeatLevel::Normal, celsius: None }),
                ..Default::default()
            }
        }
    }
    rapp_service::LoadOpts {
        every: Duration::from_millis(200),
        sampler: Arc::new(|| Box::new(Steady)),
        disk_wait: Duration::from_secs(2),
    }
}
