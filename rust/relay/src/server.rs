//! The relay service (spec §6.4, §9.2): QUIC accept with address validation, the connection
//! caps, mandatory device certificates, revocation at the handshake, and the enrollment gate.
//!
//! Every bidirectional stream a device opens carries one request line and gets one reply line.
//! A connection whose fingerprint is not enrolled may only `enroll`. Enrolled devices `register`
//! their ID and `connect` to each other's (§5.1, §8); every enrolled connection gets the
//! revocation list when it comes online and whenever the list changes (§7.4). A `relay` request
//! turns its stream into one half of a splice to a fresh stream on the target's connection; from
//! then on the relay only moves (and counts) bytes it never reads into anything (§5.3).
//!
//! The relay also serves the local admin socket (`crate::admin`), and stops gracefully: it tells
//! every device it is going away before it closes (§9.3).

use std::collections::{HashMap, HashSet, VecDeque};
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context as TaskContext, Poll};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result};
use rapp_net::log::{Log, Lvl};
use rapp_wire::line::{err, ok, read_json, write_json};
use rapp_wire::msg::{is_valid_id, Center, DeviceKind, Push, Req, MAX_LAN, MAX_LAN_LEN};
use rapp_wire::tls;
use rapp_wire::{join_hash, Fp, Identity};
use rapp_sec::digest::{Device as SecDevice, MAX_SINCE_MIN, PAGE as DIGEST_PAGE};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, ReadBuf};

use crate::admin::{self, Control};
use crate::audit::Audit;
use crate::config::{Config, Enroll};
use crate::limits::{source_key, Backoff, Bucket, ConnGuard, Conns, Rate, Tenants, TlsShape, Usage};
use crate::link::{self, BiStream, Link, RecvStream, SendStream, TcpLimits, TcpLink};
use crate::metrics::{MetricsServer, Stats};
use crate::store::{short, Bind, Enrolled, Find, InviteError, Registry, Revoked};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Connection close codes (rapp_wire::msg).
const CLOSE_NORMAL: u32 = 0;
const CLOSE_REVOKED: u32 = 2;
const CLOSE_LIMIT: u32 = 3;
const CLOSE_KEY_CHANGED: u32 = 4;
/// A device that is not stale enrolled with a wrong key: the client stops until its key changes.
const CLOSE_BAD_KEY: u32 = 5;

/// How long `stop` takes at most, from the first step to the flush.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// What `going_away` tells devices: reconnect after this long.
const GOING_AWAY_MS: u64 = 3000;
/// How long `stop` waits for the `going_away` pushes to be acknowledged, all of them together.
const GOING_AWAY_WAIT: Duration = Duration::from_millis(500);

/// How long the target of a `connect` has to answer `incoming` before it counts as offline.
const INCOMING_WAIT: Duration = Duration::from_secs(2);

const BAD_REQUEST: &str = "bad request";
const OFFLINE: &str = "offline";

/// Copy buffer per splice direction.
const SPLICE_BUF: usize = 64 * 1024;

/// A relayed stream shorter than this and smaller than `PROBE_BYTES` (both directions together)
/// is an online probe: counted into the hourly `probes` line, not audited on its own (§11.1).
const PROBE_TIME: Duration = Duration::from_secs(5);
const PROBE_BYTES: u64 = 8192;

pub struct Opts {
    pub data: PathBuf,
    pub config: Config,
    pub log: Log,
    /// `RAPP_RELAY_ENROLL` was set at startup: the admin `enroll` command says the environment
    /// will override what it writes to `config.json`.
    pub enroll_from_env: bool,
}

pub struct Relay {
    /// The address the endpoint is bound to.
    pub addr: SocketAddr,
    /// The TCP port's address (activation entry, TCP relay); None when `tcp` is off.
    pub tcp_addr: Option<SocketAddr>,
    tcp_task: Option<tokio::task::JoinHandle<()>>,
    /// The relay identity's fingerprint (what devices pin).
    pub fp: Fp,
    shared: Arc<Shared>,
    endpoint: quinn::Endpoint,
    accept: tokio::task::JoinHandle<()>,
    admin: admin::Server,
    metrics: Option<MetricsServer>,
    stats_task: tokio::task::JoinHandle<()>,
}

/// State every connection task shares.
struct Shared {
    config: Config,
    log: Log,
    audit: Audit,
    registry: Arc<Registry>,
    /// Starts from `config.enroll`; the admin socket flips it at runtime.
    enroll_open: AtomicBool,
    conns: Conns,
    enroll_rate: Rate,
    enroll_backoff: Backoff,
    /// Makes the join-key check, the device-cap check and the registry write one step; a
    /// `rotate_join` takes it too.
    enroll_lock: Mutex<()>,
    /// `connect` and `relay` failures (`bad id`, `unknown id`), keyed `fp:<fp>` and `ip:<source>`.
    connect_backoff: Backoff,
    /// `connect`s per target ID, all initiators together (not `relay`s: probes run every few seconds).
    connect_rate: Rate,
    /// `register`s per device fingerprint (`register_per_min`).
    register_rate: Rate,
    /// TCP connections that have not become a device's link yet (waiting for the first byte, in
    /// the TLS handshake, or on the activation entry), so unauthenticated sockets stay bounded.
    tcp_pending: Conns,
    online: Mutex<Online>,
    /// Streams being relayed to each target device, by its fingerprint (`max_relayed_per_device`).
    /// The sum of the values is the number of live splices.
    relayed: Arc<Mutex<HashMap<Fp, usize>>>,
    /// All relayed bytes together (`relay_bps_total`).
    relay_total: Arc<Bucket>,
    /// Each tenant's pace and bytes per 24 hours (`relay_bps_per_tenant`, `relay_bytes_per_tenant_per_day`).
    tenants: Tenants,
    stats: Arc<Stats>,
    /// The activation entry's caps and allow list.
    activate: crate::activate::Gate,
    /// Every TCP relay connection past its handshake, so `stop` can close them (QUIC's are the
    /// endpoint's).
    tcp_live: Mutex<HashMap<usize, Link>>,
    /// `audit_digest`s per device fingerprint (`DIGEST_PER_MIN`).
    digest_rate: Rate,
    /// `revoke`s per device fingerprint (`REVOKE_PER_MIN`).
    revoke_rate: Rate,
    /// When each device's `revoke`s that revoked one were (`REVOKES_PER_DAY`). Memory only: a restart starts over.
    revoked_by: Mutex<HashMap<Fp, VecDeque<Instant>>>,
    /// When each revoked device that came back was last audited (`revoked`, once a minute each).
    revoked_seen: Mutex<HashMap<Fp, Instant>>,
}

/// `audit_digest` scans (first pages; the pages after one are not counted) one device may make a minute (security
/// check spec §7.1).
const DIGEST_PER_MIN: u32 = 2;
/// A revoked device that keeps coming back is audited once this often.
const REVOKED_EVERY: Duration = Duration::from_secs(60);
/// `revoke`s one device may send a minute, whatever they answer.
const REVOKE_PER_MIN: u32 = 5;
/// A device may `revoke` only this long after it enrolled and after it first said it is a computer (P4 plan design 1):
/// a device enrolled with a key taken from a phone is seen (L4, high) and revoked first, and so is one enrolled long
/// ago that never said what it is (a phone that never registered) and now says `computer`.
const REVOKE_AFTER: Duration = Duration::from_secs(72 * 3600);
/// Devices one device may revoke in 24 hours (P4 plan design 2): one that someone else controls cannot revoke the whole
/// family at once. Ones revoked already do not count.
const REVOKES_PER_DAY: usize = 3;
const DAY: Duration = Duration::from_secs(86_400);
/// What the relay tells a device it can do besides the requests every version has (`enroll`'s reply).
const FEATURES: [&str; 3] = ["audit_digest", "revoke", "kind"];

/// The live connections. One lock covers both tables, so an admission, a `register` and a
/// `revoke` never interleave.
#[derive(Default)]
struct Online {
    /// Every enrolled connection, by `Peer::key`: who gets the revocation list.
    all: HashMap<usize, Arc<Peer>>,
    /// Registered connections, by ID: whom `connect` (and Task 10's `relay`) reaches.
    by_id: HashMap<String, Registered>,
    /// Connections that sent `center`, by `Peer::key`, with the port each serves the center service on (None:
    /// none). Only these are sent `Push::Centers`.
    centers: HashMap<usize, Option<u16>>,
    /// The list last sent to each tenant.
    centers_sent: HashMap<String, Vec<Center>>,
    /// The `seq` of the last `Push::Centers`.
    centers_seq: u64,
}

impl Online {
    /// Every registered device of `tenant` that serves the center service, by ID.
    fn centers_of(&self, tenant: &str) -> Vec<Center> {
        let mut v: Vec<Center> = self
            .by_id
            .iter()
            .filter(|(_, r)| r.peer.tenant() == tenant)
            .filter_map(|(id, r)| match self.centers.get(&r.peer.key()) {
                Some(Some(port)) => Some(Center { id: id.clone(), port: *port }),
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }
}

struct Registered {
    peer: Arc<Peer>,
    lan: Vec<String>,
}

/// One device connection, as its request streams see it.
struct Peer {
    conn: Link,
    fp: Fp,
    from: SocketAddr,
    /// The tenant the device is enrolled in; empty until it is. Changes when it enrolls with
    /// another tenant's key (it moves, §8.2).
    tenant: Mutex<String>,
    /// Set once, by a successful `enroll` (or at the handshake for a known device).
    enrolled: AtomicBool,
}

impl Peer {
    fn tenant(&self) -> String {
        self.tenant.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_tenant(&self, t: &str) {
        *self.tenant.lock().unwrap_or_else(|e| e.into_inner()) = t.to_string();
    }

    fn enrolled(&self) -> bool {
        self.enrolled.load(Ordering::Acquire)
    }

    /// Fixed for the connection's lifetime.
    fn key(&self) -> usize {
        self.conn.key()
    }
}

impl Relay {
    pub async fn start(opts: Opts) -> Result<Relay> {
        let Opts { data, config, log, enroll_from_env } = opts;
        // First, so a second relay on this data dir stops here; if a later step fails, dropping
        // it removes the socket again.
        let mut admin = admin::Server::bind(&data).await?;
        let migrated = crate::migrate::run(&data, config.admin.as_deref()).context("upgrade the data volume")?;
        let registry = Arc::new(Registry::open(&data)?);
        let identity = Identity::load_or_create(&data, "relay").context("relay identity")?;
        let audit = Audit::open(&data, &config.audit, log.clone())?;
        if let Some(m) = migrated {
            audit.event("migrate", m, true);
        }
        for (t, error) in registry.bad() {
            log.event(Lvl::Error, "tenant_unreadable", json!({"tenant": short(t), "error": error}));
        }
        let sc = tls::server_config(&identity, tls::ALPN_RELAY, config.limits.max_streams)?;
        let endpoint =
            quinn::Endpoint::server(sc, config.listen).with_context(|| format!("listen on {}", config.listen))?;
        let addr = endpoint.local_addr()?;
        audit.event("relay_start", json!({"version": VERSION, "config": &config}), true);
        log.event(Lvl::Info, "listening", json!({"addr": addr.to_string(), "fp": identity.fp.short()}));

        let l = &config.limits;
        let shared = Arc::new(Shared {
            log,
            audit,
            registry,
            enroll_open: AtomicBool::new(config.enroll == Enroll::Open),
            conns: Conns::new(l.max_conns, l.max_conns_per_ip),
            enroll_rate: Rate::new(l.enroll_per_ip_per_min),
            enroll_backoff: Backoff::new(l.lock_after, l.lock_max_secs),
            enroll_lock: Mutex::new(()),
            connect_backoff: Backoff::new(l.lock_after, l.lock_max_secs),
            connect_rate: Rate::new(l.connect_per_target_per_min),
            register_rate: Rate::new(l.register_per_min),
            tcp_pending: Conns::new(TCP_PENDING, TCP_PENDING_PER_IP),
            online: Mutex::new(Online::default()),
            relayed: Arc::default(),
            relay_total: Arc::new(Bucket::new(l.relay_bps_total)),
            tenants: Tenants::new(l.relay_bps_per_tenant, l.relay_bytes_per_tenant_per_day),
            stats: Arc::default(),
            activate: crate::activate::Gate::new(config.activate.allow.clone()),
            tcp_live: Mutex::default(),
            digest_rate: Rate::new(DIGEST_PER_MIN),
            revoke_rate: Rate::new(REVOKE_PER_MIN),
            revoked_by: Mutex::default(),
            revoked_seen: Mutex::default(),
            config,
        });
        let accept = tokio::spawn(accept_loop(shared.clone(), endpoint.clone()));
        let (tcp_addr, tcp_task) = match shared.config.tcp {
            Some(at) => {
                let l = tokio::net::TcpListener::bind(at).await.with_context(|| format!("listen on tcp {at}"))?;
                let bound = l.local_addr()?;
                log_listening(&shared.log, bound);
                (Some(bound), Some(tokio::spawn(tcp_accept_loop(shared.clone(), l, tls::tcp_server(&identity)?))))
            }
            None => (None, None),
        };
        let fp = identity.fp;
        let relay: Arc<dyn Control> = shared.clone();
        admin.serve(admin::Ctx { data, fp, listen: addr, tcp: tcp_addr, enroll_from_env, relay });
        let metrics = match shared.config.metrics {
            Some(m) => {
                let s = shared.clone();
                Some(MetricsServer::bind(m, Arc::new(move || s.prometheus())).await?)
            }
            None => None,
        };
        let stats_task = tokio::spawn(stats_loop(shared.clone()));
        Ok(Relay { addr, tcp_addr, tcp_task, fp, shared, endpoint, accept, admin, metrics, stats_task })
    }

    /// Where the Prometheus endpoint is listening, if `metrics` is configured.
    pub fn metrics_addr(&self) -> Option<SocketAddr> {
        self.metrics.as_ref().map(|m| m.addr)
    }

    /// `stop_with("stop")`.
    pub async fn stop(self) {
        self.stop_with("stop").await
    }

    /// The graceful stop (§9.3), in at most `STOP_WAIT`: stops serving the admin socket and taking
    /// new connections, tells every enrolled device `going_away`, closes every connection
    /// (code 0), then flushes the registry and records `relay_stop` with `reason` as the last
    /// audit line.
    pub async fn stop_with(self, reason: &str) {
        let deadline = tokio::time::Instant::now() + STOP_WAIT;
        let Relay { shared: s, endpoint, accept, admin, metrics, stats_task, tcp_task, .. } = self;
        drop(admin);
        drop(metrics);
        stats_task.abort();
        if let Some(t) = tcp_task {
            t.abort();
        }
        // Refuses new connections; the existing ones stay up for the push.
        endpoint.set_server_config(None);
        accept.abort();
        s.going_away().await;
        endpoint.close(CLOSE_NORMAL.into(), b"stop");
        let tcp: Vec<Link> = s.tcp_live().values().cloned().collect();
        for c in &tcp {
            c.close(CLOSE_NORMAL, b"stop");
        }
        let _ = tokio::time::timeout_at(deadline, futures::future::join_all(tcp.iter().map(|c| c.closed()))).await;
        // The connection tasks see the close in here: their `last_seen` and the audit lines of
        // splices that end with them come before the flush and `relay_stop`.
        let _ = tokio::time::timeout_at(deadline, endpoint.wait_idle()).await;
        if let Err(e) = s.registry.flush() {
            s.log.event(Lvl::Error, "registry_flush_failed", json!({"error": format!("{e:#}")}));
        }
        s.audit.event("relay_stop", json!({"version": VERSION, "reason": reason}), true);
        s.audit.flush();
        s.log.flush();
    }

    pub fn registry(&self) -> Arc<Registry> {
        self.shared.registry.clone()
    }

    pub fn audit(&self) -> &Audit {
        &self.shared.audit
    }

    /// Revokes `fp` in the registry; if that changed anything, closes its connections (code 2),
    /// sends the new list to every other enrolled connection and records `revoke`.
    /// `changed` is false when `fp` was unknown or already revoked. A failed save does not stop the
    /// revocation: it is applied, audited with `saved: false`, and reported in `save_error`.
    pub async fn revoke(&self, fp: &Fp) -> Revoked {
        self.shared.revoke(fp)
    }
}

fn log_listening(log: &Log, addr: SocketAddr) {
    log.event(Lvl::Info, "listening_tcp", json!({"addr": addr.to_string()}));
}

/// How long the TLS handshake on the TCP port may take (§8.9.2).
const TLS_WAIT: Duration = Duration::from_secs(10);
/// Nothing from a TCP device for this long: it is gone (QUIC's idle timeout).
const TCP_IDLE: Duration = Duration::from_secs(30);

/// How long a TCP connection has to send its first byte (§8.6).
const FIRST_BYTE_WAIT: Duration = Duration::from_secs(3);
/// TCP connections not yet a device's link (`Shared::tcp_pending`): in all, and per source. Past
/// either the socket is closed at once, before any byte is read or any handshake is done.
const TCP_PENDING: usize = 1024;
const TCP_PENDING_PER_IP: usize = 32;

/// The TCP port (§8.6): every connection is told apart by its first byte: `{` is an activation,
/// `0x16` (a TLS handshake) the TCP relay; anything else, or nothing within 3 s, is closed.
/// Until its first byte a connection holds a place under the device connection caps.
async fn tcp_accept_loop(s: Arc<Shared>, listener: tokio::net::TcpListener, tls: Arc<rustls::ServerConfig>) {
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    loop {
        let (mut st, from) = match listener.accept().await {
            Ok(c) => c,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        let pending = match s.tcp_pending.admit(from.ip()) {
            Ok(g) => g,
            Err(_) => {
                s.limit("tcp_pending", None, from);
                continue;
            }
        };
        let (s, acceptor) = (s.clone(), acceptor.clone());
        tokio::spawn(async move {
            let _pending = pending;
            let started = Instant::now();
            let slot = s.conns.admit(from.ip());
            let _ = st.set_nodelay(true);
            let mut first = [0u8; 1];
            let got = tokio::time::timeout(FIRST_BYTE_WAIT, st.peek(&mut first)).await;
            if !matches!(got, Ok(Ok(1..))) {
                return;
            }
            match first[0] {
                b'{' => {
                    // The activation entry has caps of its own.
                    drop(slot);
                    if !s.activate.allowed(from.ip()) || st.read_exact(&mut first).await.is_err() {
                        return;
                    }
                    crate::activate::serve(st, b'{', from, started, &s.activate, &s.registry, &s.audit).await;
                }
                0x16 if s.config.tcp_relay => tcp_handshake(s, acceptor, st, from, slot, _pending).await,
                _ => {}
            }
        });
    }
}

/// The TCP relay's handshake (§8.9.2): TLS 1.3 with the device's certificate, ALPN
/// `rapp-relay-tcp/1`, within `TLS_WAIT`; then yamux, and the same `serve` as QUIC.
async fn tcp_handshake(
    s: Arc<Shared>,
    acceptor: tokio_rustls::TlsAcceptor,
    st: tokio::net::TcpStream,
    from: SocketAddr,
    slot: Result<ConnGuard, &'static str>,
    pending: ConnGuard,
) {
    let failed = |error: String, over: Option<&str>| {
        Stats::add(&s.stats.handshake_failures, 1);
        s.log.event(Lvl::Info, "handshake_failed", json!({"from": from.to_string(), "via": "tcp", "error": error}));
        if let Some(what) = over {
            s.limit(what, None, from);
        }
    };
    let tls = match tokio::time::timeout(TLS_WAIT, acceptor.accept(st)).await {
        Ok(Ok(t)) => t,
        Ok(Err(e)) => return failed(e.to_string(), slot.err()),
        Err(_) => return failed("handshake timeout".into(), slot.err()),
    };
    let (_, c) = tls.get_ref();
    // A client that offers no ALPN at all gets through rustls; this one is not a device.
    if c.alpn_protocol() != Some(tls::ALPN_RELAY_TCP) {
        return failed("no alpn".into(), slot.err());
    }
    let fp = match tls::fp_of_certs(c.peer_certificates()) {
        Ok(fp) => fp,
        Err(e) => return failed(format!("{e:#}"), slot.err()),
    };
    let limits = TcpLimits { max_streams: s.config.limits.max_streams as usize, idle: TCP_IDLE };
    let conn = Link::Tcp(TcpLink::start(tls, limits));
    let guard = match slot {
        Ok(g) => g,
        Err(what) => {
            s.limit(what, Some(&fp), from);
            return conn.close(CLOSE_LIMIT, b"limit");
        }
    };
    drop(pending);
    let key = conn.key();
    s.tcp_live().insert(key, conn.clone());
    serve(s.clone(), conn, fp, from, guard).await;
    s.tcp_live().remove(&key);
}

async fn accept_loop(s: Arc<Shared>, endpoint: quinn::Endpoint) {
    while let Some(incoming) = endpoint.accept().await {
        // Address validation first: nothing but a Retry goes to an address that has not
        // echoed a token, so the relay cannot be used to amplify traffic at a forged source.
        if !incoming.remote_address_validated() {
            let _ = incoming.retry();
            continue;
        }
        let slot = s.conns.admit(incoming.remote_address().ip());
        tokio::spawn(handshake(s.clone(), incoming, slot));
    }
}

async fn handshake(s: Arc<Shared>, incoming: quinn::Incoming, slot: Result<ConnGuard, &'static str>) {
    let from = incoming.remote_address();
    let done = match incoming.accept() {
        Ok(connecting) => connecting.await,
        Err(e) => Err(e),
    };
    let failed = |error: String, over: Option<&str>| {
        Stats::add(&s.stats.handshake_failures, 1);
        s.log.event(Lvl::Info, "handshake_failed", json!({"from": from.to_string(), "error": error}));
        if let Some(what) = over {
            s.limit(what, None, from);
        }
    };
    let conn = match done {
        Ok(conn) => conn,
        Err(e) => return failed(e.to_string(), slot.err()),
    };
    let fp = match tls::peer_fp(&conn) {
        Ok(fp) => fp,
        Err(e) => {
            conn.close(CLOSE_NORMAL.into(), b"no certificate");
            return failed(format!("{e:#}"), slot.err());
        }
    };
    // Over a cap: the handshake is finished first so the device sees close code 3,
    // not a bare transport error.
    let guard = match slot {
        Ok(g) => g,
        Err(what) => {
            s.limit(what, Some(&fp), from);
            conn.close(CLOSE_LIMIT.into(), b"limit");
            return;
        }
    };
    serve(s, Link::Quic(conn), fp, from, guard).await;
}

/// Runs one admitted connection until it closes; `_slot` holds its place in the caps.
async fn serve(s: Arc<Shared>, conn: Link, fp: Fp, from: SocketAddr, _slot: ConnGuard) {
    let known = s.registry.get(&fp);
    if s.registry.is_revoked(&fp) || known.as_ref().is_some_and(|d| d.revoked) {
        s.log.event(Lvl::Info, "revoked_refused", json!({"fp": fp.short(), "from": from.to_string()}));
        s.revoked_came_back(&fp, known.as_ref().map(|d| d.tenant.as_str()), from);
        conn.close(CLOSE_REVOKED, b"revoked");
        return;
    }
    let tenant = known.as_ref().map(|d| d.tenant.clone()).unwrap_or_default();
    // A stale device (the key changed since it enrolled) may only enroll again.
    let enrolled = known.as_ref().is_some_and(|d| !d.stale);
    let peer = Arc::new(Peer { conn, fp, from, tenant: Mutex::new(tenant), enrolled: AtomicBool::new(enrolled) });
    s.log.event(
        Lvl::Debug,
        "conn_open",
        json!({"fp": fp.short(), "from": from.to_string(), "via": peer.conn.via(), "enrolled": peer.enrolled()}),
    );
    if peer.enrolled() {
        if !s.go_online(&peer) {
            return;
        }
    } else {
        tokio::spawn(enroll_deadline(Duration::from_secs(s.config.limits.unenrolled_idle_secs), peer.clone()));
    }
    while let Some(pair) = peer.conn.accept_bi().await {
        tokio::spawn(stream(s.clone(), peer.clone(), link::bi(pair)));
    }
    s.go_offline(&peer);
    s.log.event(Lvl::Debug, "conn_closed", json!({"fp": fp.short(), "from": from.to_string()}));
}

/// Closes the connection if it has not enrolled within `idle` of connecting.
async fn enroll_deadline(idle: Duration, peer: Arc<Peer>) {
    tokio::select! {
        _ = tokio::time::sleep(idle) => {
            if !peer.enrolled() {
                peer.conn.close(CLOSE_NORMAL, b"enroll timeout");
            }
        }
        _ = peer.conn.closed() => {}
    }
}

/// One request stream: read the line (within `request_timeout_secs`), dispatch, reply, finish.
async fn stream(s: Arc<Shared>, peer: Arc<Peer>, st: BiStream) {
    let limits = &s.config.limits;
    let mut st = BufReader::new(st);
    let wait = Duration::from_secs(limits.request_timeout_secs);
    let line = match tokio::time::timeout(wait, read_json(&mut st, limits.max_line)).await {
        // `read_json` is not cancel-safe: part of the line is gone, so the stream is reset,
        // not read again. The connection stays up.
        Err(_) => return reset(st),
        Ok(Err(_)) => return reply(st, err(BAD_REQUEST)).await,
        Ok(Ok(v)) => v,
    };
    let Ok(req) = serde_json::from_value::<Req>(line) else { return reply(st, err(BAD_REQUEST)).await };
    // A failed `enroll` on a connection that is not enrolled ends the connection (after the reply is
    // delivered): one audit line per handshake, so an outsider cannot fill the audit by retrying.
    let unenrolled_enroll = matches!(req, Req::Enroll { .. }) && !peer.enrolled();
    if matches!(req, Req::Enroll { .. } | Req::Connect { .. } | Req::Relay { .. }) && !s.audit_ok(&peer) {
        let v = err("limit");
        return if unenrolled_enroll { reply_and_close(st, v, &peer.conn).await } else { reply(st, v).await };
    }
    match req {
        // The same reader that read the line: what it buffered after it is the initiator's
        // TLS handshake.
        Req::Relay { id } if peer.enrolled() => s.relay(&peer, &id, st).await,
        req => {
            let res = s.request(&peer, req).await;
            if unenrolled_enroll && !peer.enrolled() {
                return reply_and_close(st, res, &peer.conn).await;
            }
            reply(st, res).await;
        }
    }
}

impl Shared {
    async fn request(&self, peer: &Arc<Peer>, req: Req) -> Value {
        match req {
            Req::Enroll { join } => self.enroll(peer, &join),
            _ if !peer.enrolled() => err("not enrolled"),
            Req::Register { id, lan, kind } => self.register(peer, id, lan, kind),
            Req::Connect { id } => self.connect(peer, &id).await,
            Req::Center { port: Some(0) } => err(BAD_REQUEST),
            Req::Center { port } => {
                // Every time, not only the first: a device that lost a push asks again (reliability step 1 spec §4.3).
                self.online().centers.insert(peer.key(), port);
                self.push_centers(&peer.tenant(), Some(peer.clone()));
                ok(json!({}))
            }
            Req::AuditDigest { since, cursor } => self.audit_digest(peer, since, cursor.as_deref()),
            Req::Revoke { target } => self.device_revoke(peer, &target),
            // Enrolled `relay`s take over their stream in `stream`.
            Req::Relay { .. } => err(BAD_REQUEST),
        }
    }

    /// `audit_digest` (security check spec §7.1): the counts of this device's own tenant only, from memory, and the
    /// tenant's devices on the first page.
    fn audit_digest(&self, peer: &Peer, since: u32, cursor: Option<&str>) -> Value {
        if since == 0 || since > MAX_SINCE_MIN {
            return err(BAD_REQUEST);
        }
        // A scan is one first page and the pages after it: only the first counts.
        if cursor.is_none() && !self.digest_rate.allow(&peer.fp.to_string(), Instant::now()) {
            self.limit("digest_per_min", Some(&peer.fp), peer.from);
            return err("limit");
        }
        // The tenant the registry has this device in now, not the one this connection enrolled in: a connection left
        // over from before the device moved reads nothing of its old tenant.
        let tenant = peer.tenant();
        if self.registry.get(&peer.fp).map(|d| d.tenant).as_deref() != Some(tenant.as_str()) {
            return err("moved");
        }
        let from = SystemTime::now() - Duration::from_secs(u64::from(since) * 60);
        let mut d = self.audit.digest(&tenant, from, cursor, DIGEST_PAGE);
        if cursor.is_none() {
            d.devices = self
                .registry
                .list_tenant(&tenant)
                .into_iter()
                .filter(|x| !x.moved)
                .map(|x| SecDevice {
                    fp: x.fp.to_string(),
                    id: x.id,
                    enrolled_at: Some(x.enrolled_at),
                    revoked: x.revoked,
                    kind: x.kind.map(|k| kind_name(k).to_string()),
                })
                .collect();
        }
        ok(json!({"digest": d}))
    }

    /// `revoke` from a device (security check spec §7.2): a computer of the tenant, enrolled and known as a computer at
    /// least `REVOKE_AFTER` ago, revokes another device of its own tenant, `REVOKES_PER_DAY` at most. Another tenant's
    /// device is `unknown device`, like one that is not there.
    fn device_revoke(&self, peer: &Peer, target: &str) -> Value {
        if !self.revoke_rate.allow(&peer.fp.to_string(), Instant::now()) {
            self.limit("revoke_per_min", Some(&peer.fp), peer.from);
            return err("limit");
        }
        // One at a time with every enroll, key change and other device's `revoke`: the asker's record and the target are
        // read and acted on with neither moving to another tenant, going stale or being revoked in between (two
        // computers that revoke each other at once: the second is revoked already).
        let _one_at_a_time = self.enroll_lock.lock().unwrap_or_else(|e| e.into_inner());
        let tenant = peer.tenant();
        let Some(me) = self.registry.get(&peer.fp) else { return err("not enrolled") };
        // Like `audit_digest`: a connection left over from before the device moved acts for no tenant.
        if me.tenant != tenant {
            return err("moved");
        }
        let old_enough = rapp_net::log::timestamp(SystemTime::now() - REVOKE_AFTER);
        let new = me.enrolled_at > old_enough || me.kind_at.as_ref().is_none_or(|at| *at > old_enough);
        if me.kind != Some(DeviceKind::Computer) || me.revoked || me.stale || new {
            return err("not a computer");
        }
        let d = match self.registry.find_in(&tenant, target) {
            Ok(d) => d,
            Err(Find::Unknown) => return err("unknown device"),
            Err(Find::Ambiguous) => return err("ambiguous"),
        };
        if d.fp == peer.fp {
            return err("own device");
        }
        let now = Instant::now();
        let mut by = self.revoked_by.lock().unwrap_or_else(|e| e.into_inner());
        by.retain(|_, q| {
            while q.front().is_some_and(|t| now.saturating_duration_since(*t) >= DAY) {
                q.pop_front();
            }
            !q.is_empty()
        });
        if !d.revoked && by.get(&peer.fp).is_some_and(|q| q.len() >= REVOKES_PER_DAY) {
            drop(by);
            self.limit("revoke_per_day", Some(&peer.fp), peer.from);
            return err("limit");
        }
        let done = self.revoke_by(&d.fp, Some(peer));
        if done.changed {
            by.entry(peer.fp).or_default().push_back(now);
        }
        drop(by);
        if let Some(e) = &done.save_error {
            self.log.event(Lvl::Error, "revoke_not_saved", json!({"fp": d.fp.short(), "error": e}));
        }
        ok(json!({"changed": done.changed, "fp": d.fp.to_string()}))
    }

    /// A revoked device came back and was turned away: audited in its tenant (the relay's own audit when its record is
    /// gone), once a minute per device, so one that keeps redialing does not fill it.
    fn revoked_came_back(&self, fp: &Fp, tenant: Option<&str>, from: SocketAddr) {
        let now = Instant::now();
        {
            let mut seen = self.revoked_seen.lock().unwrap_or_else(|e| e.into_inner());
            if seen.get(fp).is_some_and(|t| now.saturating_duration_since(*t) < REVOKED_EVERY) {
                return;
            }
            if seen.len() >= 10_000 {
                seen.retain(|_, t| now.saturating_duration_since(*t) < REVOKED_EVERY);
            }
            seen.insert(*fp, now);
        }
        let rec = json!({"fp": fp.to_string(), "from": from.to_string()});
        match tenant.filter(|t| !t.is_empty()) {
            Some(t) => self.audit.user(t, "revoked", rec, false),
            None => self.audit.event("revoked", rec, false),
        };
    }

    fn tcp_live(&self) -> MutexGuard<'_, HashMap<usize, Link>> {
        self.tcp_live.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn online(&self) -> MutexGuard<'_, Online> {
        self.online.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Puts an enrolled connection in the table of all of them and sends it the revocation list.
    /// The registry is checked again under the lock, so a `revoke` or a key change that runs at the
    /// same time either finds this connection or is seen here; then the connection is closed
    /// (code 2 or 4).
    fn go_online(&self, peer: &Arc<Peer>) -> bool {
        {
            let mut on = self.online();
            match self.registry.get(&peer.fp).filter(|_| !self.registry.is_revoked(&peer.fp)) {
                Some(d) if d.stale => {
                    peer.conn.close(CLOSE_KEY_CHANGED, b"key changed");
                    return false;
                }
                Some(d) if !d.revoked => {}
                _ => {
                    peer.conn.close(CLOSE_REVOKED, b"revoked");
                    return false;
                }
            }
            // Closed already (an `enroll` that finished late): `go_offline` may have run.
            if peer.conn.is_closed() {
                return false;
            }
            on.all.insert(peer.key(), peer.clone());
        }
        self.seen(&peer.fp);
        self.push_revoked([peer.clone()]);
        true
    }

    /// Takes a closed connection out of both tables (out of `by_id` only where it is still the
    /// registered one).
    fn go_offline(&self, peer: &Arc<Peer>) {
        let was_online = {
            let mut on = self.online();
            on.by_id.retain(|_, r| r.peer.key() != peer.key());
            on.centers.remove(&peer.key());
            on.all.remove(&peer.key()).is_some()
        };
        self.push_centers(&peer.tenant(), None);
        if was_online {
            self.seen(&peer.fp);
        }
    }

    fn seen(&self, fp: &Fp) {
        self.registry.seen(fp, &rapp_net::log::timestamp(SystemTime::now()));
    }

    /// Sends each of `peers` its tenant's revocation list (§8.3: only its own), each on a fresh uni
    /// stream. Never waits on a device: every push runs on its own task, and a failed one is only logged.
    fn push_revoked(&self, peers: impl IntoIterator<Item = Arc<Peer>>) {
        let mut lists: HashMap<String, Arc<Push>> = HashMap::new();
        for peer in peers {
            let t = peer.tenant();
            let push = lists.entry(t.clone()).or_insert_with(|| Arc::new(Push::Revoked { fps: self.registry.revoked_of(&t) }));
            let (push, log) = (push.clone(), self.log.clone());
            tokio::spawn(async move {
                if let Err(e) = push_uni(&peer.conn, &push).await {
                    let error = format!("{e:#}");
                    log.event(Lvl::Debug, "push_failed", json!({"fp": peer.fp.short(), "error": error}));
                }
            });
        }
    }

    /// Sends the center list of `tenant` to every connection of it that asked for it (`center`), when it differs from
    /// the one sent last; to `new` alone (one that has just asked) when it does not. Like `push_revoked`, never waits
    /// on a device; a failed push is tried again ([`push_retrying`]).
    fn push_centers(&self, tenant: &str, new: Option<Arc<Peer>>) {
        let (push, peers) = {
            let mut on = self.online();
            let list = on.centers_of(tenant);
            let peers: Vec<Arc<Peer>> = if on.centers_sent.get(tenant) != Some(&list) {
                on.centers_sent.insert(tenant.to_string(), list.clone());
                on.all.values().filter(|p| p.tenant() == tenant && on.centers.contains_key(&p.key())).cloned().collect()
            } else {
                new.into_iter().collect()
            };
            if peers.is_empty() {
                return;
            }
            on.centers_seq += 1;
            (Arc::new(Push::Centers { seq: on.centers_seq, centers: list }), peers)
        };
        for peer in peers {
            tokio::spawn(push_retrying(peer, push.clone(), self.log.clone()));
        }
    }

    /// Pushes `going_away` to every enrolled connection and waits, at most `GOING_AWAY_WAIT` in
    /// all, until each device has acknowledged it, so a slow one cannot hold up the stop.
    async fn going_away(&self) {
        let peers: Vec<Arc<Peer>> = self.online().all.values().cloned().collect();
        let push = Arc::new(Push::GoingAway { after_ms: GOING_AWAY_MS });
        let mut pushes = tokio::task::JoinSet::new();
        for peer in peers {
            let push = push.clone();
            pushes.spawn(async move {
                let mut send = push_uni(&peer.conn, &push).await?;
                send.stopped().await;
                anyhow::Ok(())
            });
        }
        let all = async { while pushes.join_next().await.is_some() {} };
        let _ = tokio::time::timeout(GOING_AWAY_WAIT, all).await;
    }

    /// Frees `id` in the registry and takes it out of `by_id` (the connection stays up), under the
    /// online lock so a `register` of the ID cannot interleave.
    fn unbind_id(&self, id: &str) -> Result<Option<Fp>> {
        let mut on = self.online();
        let Some(holder) = self.registry.by_id(id) else { return Ok(None) };
        if !self.registry.unbind(id)? {
            return Ok(None);
        }
        on.by_id.remove(id);
        Ok(Some(holder.fp))
    }

    fn revoke(&self, fp: &Fp) -> Revoked {
        self.revoke_by(fp, None)
    }

    /// `revoke`; `by`: the device that asked (else the admin socket), recorded in the audit line.
    fn revoke_by(&self, fp: &Fp, by: Option<&Peer>) -> Revoked {
        let tenant = self.registry.get(fp).map(|d| d.tenant).unwrap_or_default();
        let done = self.registry.revoke(fp);
        if !done.changed {
            return done;
        }
        let (gone, rest): (Vec<_>, Vec<_>) = {
            let mut on = self.online();
            on.by_id.retain(|_, r| r.peer.fp != *fp);
            let (gone, rest): (Vec<_>, Vec<_>) = on.all.values().cloned().partition(|p| p.fp == *fp);
            on.all.retain(|_, p| p.fp != *fp);
            (gone, rest.into_iter().filter(|p| p.tenant() == tenant).collect())
        };
        for p in &gone {
            p.conn.close(CLOSE_REVOKED, b"revoked");
        }
        self.push_revoked(rest);
        let mut rec = json!({"fp": fp.to_string()});
        if let Some(p) = by {
            rec["by"] = p.fp.to_string().into();
            rec["from"] = p.from.to_string().into();
            rec["via"] = "device".into();
        }
        if let Some(e) = &done.save_error {
            rec["saved"] = false.into();
            rec["error"] = e.clone().into();
        }
        self.audit.user(&tenant, "revoke", rec, true);
        done
    }

    /// Takes every enrolled connection of `tenant` out of both tables and closes it (code 4): after a
    /// key change each of its devices has to enroll again. Other tenants are not touched.
    fn key_changed(&self, tenant: &str) {
        let gone: Vec<Arc<Peer>> = {
            let mut on = self.online();
            on.by_id.retain(|_, r| r.peer.tenant() != tenant);
            let gone: Vec<Arc<Peer>> = on.all.values().filter(|p| p.tenant() == tenant).cloned().collect();
            on.all.retain(|_, p| p.tenant() != tenant);
            for p in &gone {
                on.centers.remove(&p.key());
            }
            gone
        };
        for p in &gone {
            p.conn.close(CLOSE_KEY_CHANGED, b"key changed");
        }
        self.push_centers(tenant, None);
    }

    /// `tenant_remove`: every device of `tenant` is revoked everywhere and cut off (code 2), its
    /// directory moves to `removed/`. None: no such tenant.
    fn remove_tenant(&self, tenant: &str) -> Result<Option<usize>> {
        let Some(gone) = self.registry.remove(tenant)? else { return Ok(None) };
        let fps: HashSet<Fp> = gone.iter().copied().collect();
        let closed: Vec<Arc<Peer>> = {
            let mut on = self.online();
            on.by_id.retain(|_, r| !fps.contains(&r.peer.fp) && r.peer.tenant() != tenant);
            let closed: Vec<Arc<Peer>> =
                on.all.values().filter(|p| fps.contains(&p.fp) || p.tenant() == tenant).cloned().collect();
            on.all.retain(|_, p| !fps.contains(&p.fp) && p.tenant() != tenant);
            closed
        };
        for p in &closed {
            p.conn.close(CLOSE_REVOKED, b"revoked");
        }
        Ok(Some(gone.len()))
    }

    /// A device that was enrolled in `from` enrolled in `to`: its other connections, still `from`'s, are taken out
    /// of the tables and closed (code 0, `moved`: the device is not revoked, its new connection stays), the devices
    /// of `from` that are online are told it is revoked for them, both tenants' center lists are refreshed, and both
    /// audits record it.
    fn moved(&self, peer: &Arc<Peer>, from: &str, to: &str) {
        let (old, rest): (Vec<Arc<Peer>>, Vec<Arc<Peer>>) = {
            let mut on = self.online();
            let old: Vec<Arc<Peer>> = on
                .all
                .values()
                .filter(|p| p.fp == peer.fp && p.key() != peer.key() && p.tenant() == from)
                .cloned()
                .collect();
            let keys: HashSet<usize> = old.iter().map(|p| p.key()).collect();
            on.all.retain(|k, _| !keys.contains(k));
            on.by_id.retain(|_, r| !keys.contains(&r.peer.key()));
            on.centers.retain(|k, _| !keys.contains(k));
            let rest = on.all.values().filter(|p| p.fp != peer.fp && p.tenant() == from).cloned().collect();
            (old, rest)
        };
        for p in &old {
            p.conn.close(CLOSE_NORMAL, b"moved");
        }
        self.push_revoked(rest);
        self.push_centers(from, None);
        self.push_centers(to, None);
        let rec = json!({"fp": peer.fp.to_string(), "from": peer.from.to_string(), "via": peer.conn.via()});
        self.audit.user(from, "device_moved", json!({"fp": peer.fp.to_string(), "to": short(to), "from": peer.from.to_string(), "via": peer.conn.via()}), true);
        let mut into = rec;
        into["was"] = short(from).into();
        self.audit.user(to, "device_moved", into, true);
    }

    /// `register`: claims `id` for this device and makes this connection the one it reaches.
    fn register(&self, peer: &Arc<Peer>, id: String, lan: Vec<String>, kind: Option<DeviceKind>) -> Value {
        if !is_valid_id(&id) {
            return err("bad id");
        }
        if lan.len() > MAX_LAN || lan.iter().any(|a| a.len() > MAX_LAN_LEN) {
            return err(BAD_REQUEST);
        }
        if !self.register_rate.allow(&peer.fp.to_string(), Instant::now()) {
            self.limit("register_per_min", Some(&peer.fp), peer.from);
            return err("limit");
        }
        // The first kind a device says stays (P4 plan design 1): written once, not on every `register`.
        if let Some(k) = kind {
            if let Err(e) = self.registry.set_kind(&peer.fp, k) {
                self.log.event(Lvl::Error, "set_kind_failed", json!({"fp": peer.fp.short(), "error": format!("{e:#}")}));
            }
        }
        let result = match self.bind(peer, &id, lan) {
            Ok(r) => r,
            Err(e) => {
                self.log.event(
                    Lvl::Error,
                    "register_failed",
                    json!({"fp": peer.fp.short(), "error": format!("{e:#}")}),
                );
                return err(BAD_REQUEST);
            }
        };
        self.audit.user(
            &peer.tenant(),
            "register",
            json!({"fp": peer.fp.to_string(), "id": id, "from": peer.from.to_string(), "via": peer.conn.via(), "result": result}),
            false,
        );
        match result {
            "id taken" => err(result),
            _ => {
                // The device may serve the center service (it said so before registering), or have just moved IDs.
                // Not before it has said `center` on this connection: the list would lack it only because it has not
                // said so yet, and it pushes when it does (reliability step 1 spec §4.3).
                if self.online().centers.contains_key(&peer.key()) {
                    self.push_centers(&peer.tenant(), None);
                }
                ok(json!({"id": id}))
            }
        }
    }

    /// The registry bind and the table insert as one step under the online lock, so of two
    /// devices racing for one ID exactly one ends up holding it in both. Returns the audit result.
    fn bind(&self, peer: &Arc<Peer>, id: &str, lan: Vec<String>) -> Result<&'static str> {
        let mut on = self.online();
        let bound = self.registry.bind_id(&peer.fp, id)?;
        if bound == Bind::Taken {
            return Ok("id taken");
        }
        // `bind_id` moves a device's ID: an entry of this device under another ID is stale now.
        on.by_id.retain(|k, r| k == id || r.peer.fp != peer.fp);
        // Closed already: `go_offline` may have run, and nothing would take the entry out again.
        let old = if peer.conn.is_closed() {
            None
        } else {
            on.by_id.insert(id.to_string(), Registered { peer: peer.clone(), lan })
        };
        // A new connection of a device that serves the center service takes over what its old one said until it says
        // `center` itself, so the list does not lose the device meanwhile (reliability step 1 spec §4.3).
        if let Some(o) = old.as_ref().filter(|o| o.peer.key() != peer.key() && o.peer.fp == peer.fp) {
            if let Some(port) = on.centers.get(&o.peer.key()).copied() {
                on.centers.entry(peer.key()).or_insert(port);
            }
        }
        drop(on);
        let replaced = old.is_some_and(|o| {
            let other = o.peer.key() != peer.key();
            if other {
                o.peer.conn.close(CLOSE_NORMAL, b"replaced");
            }
            other
        });
        Ok(match bound {
            Bind::New => "new",
            _ if replaced => "replaced",
            _ => "ok",
        })
    }

    /// `connect`: introduces this device to the one registered as `id`. Every attempt is audited.
    async fn connect(&self, peer: &Arc<Peer>, id: &str) -> Value {
        let res = self.try_connect(peer, id).await;
        let result = match &res {
            Ok(_) => "ok",
            Err(e) => e.as_str(),
        };
        self.audit.user(
            &peer.tenant(),
            "connect",
            json!({"fp": peer.fp.to_string(), "from": peer.from.to_string(), "via": peer.conn.via(), "to": id, "result": result}),
            false,
        );
        res.unwrap_or_else(|e| err(&e))
    }

    /// Only `bad id` and `unknown id` count as failures: polling a host that is asleep (`offline`)
    /// is normal, and `limit` is the target's budget, not the initiator's fault.
    async fn try_connect(&self, peer: &Arc<Peer>, id: &str) -> Result<Value, String> {
        let now = Instant::now();
        let keys = backoff_keys(peer);
        let holder = self.lookup(peer, &keys, id, now)?;
        // After the lookup, so made-up IDs cannot fill the rate table (the backoff covers those).
        if !self.connect_rate.allow(id, now) {
            self.limit("connect_per_target_per_min", Some(&peer.fp), peer.from);
            return Err("limit".into());
        }
        let Some(Registered { peer: target, lan }) = self.reachable(id, &holder, &peer.tenant()) else {
            return Err(OFFLINE.into());
        };
        if !introduce(&target, peer, self.config.limits.max_line).await {
            return Err(OFFLINE.into());
        }
        for k in &keys {
            self.connect_backoff.reset(k);
        }
        Ok(ok(json!({"lan": lan, "public": target.from.to_string()})))
    }

    /// The first checks `connect` and `relay` share: the initiator's lock (first, so a locked
    /// client costs nothing more), the ID format, then the registry, in the initiator's tenant only
    /// (§8.3: another tenant's ID is as unknown as one nobody has). The last two are failures.
    fn lookup(&self, peer: &Peer, keys: &[String], id: &str, now: Instant) -> Result<Fp, String> {
        if let Some(secs) = keys.iter().filter_map(|k| self.connect_backoff.locked(k, now)).max() {
            Stats::add(&self.stats.limited, 1);
            return Err(format!("locked, retry in {secs}s"));
        }
        if !is_valid_id(id) {
            self.connect_failed(peer, keys, now);
            return Err("bad id".into());
        }
        let tenant = peer.tenant();
        let Some(holder) = self.registry.by_id(id).filter(|d| d.tenant == tenant) else {
            self.connect_failed(peer, keys, now);
            return Err("unknown id".into());
        };
        Ok(holder.fp)
    }

    /// The live connection registered as `id`, if it is still `holder`'s and in `tenant`.
    fn reachable(&self, id: &str, holder: &Fp, tenant: &str) -> Option<Registered> {
        let on = self.online();
        let r = on.by_id.get(id).filter(|r| r.peer.fp == *holder && r.peer.tenant() == tenant)?;
        Some(Registered { peer: r.peer.clone(), lan: r.lan.clone() })
    }

    /// Counts one failure on each key; `lockout` is audited only by the failure that locks a key
    /// that was not locked, never again while it stays locked: in the relay's audit as before, and in the device's
    /// tenant's (security check spec §7.1 item 2), where `audit_digest` finds it.
    fn connect_failed(&self, peer: &Peer, keys: &[String], now: Instant) {
        for k in keys {
            let was_locked = self.connect_backoff.locked(k, now).is_some();
            if let Some(secs) = self.connect_backoff.fail(k, now) {
                if !was_locked {
                    self.audit.event("lockout", json!({"key": k, "secs": secs}), true);
                    let rec = match k.strip_prefix("ip:") {
                        Some(ip) => json!({"kind": "ip", "ip": ip, "fp": peer.fp.to_string(), "secs": secs}),
                        None => json!({"kind": "fp", "fp": peer.fp.to_string(), "secs": secs}),
                    };
                    self.audit.user(&peer.tenant(), "lockout", rec, true);
                }
            }
        }
    }

    /// `relay`: splices `st` to a fresh stream on the target's connection. Success gets no reply
    /// line (the target's bytes come next); a failure gets one.
    async fn relay(&self, peer: &Arc<Peer>, id: &str, st: BufReader<BiStream>) {
        let usage = self.tenants.active().then(|| self.tenants.of(&peer.tenant()));
        if usage.as_ref().is_some_and(|u| u.over(Instant::now())) {
            self.limit("relay_bytes_per_tenant_per_day", Some(&peer.fp), peer.from);
            self.relay_failed(peer, id, "limit");
            return reply(st, err("limit")).await;
        }
        let (target, slot) = match self.relay_target(peer, id) {
            Ok(t) => t,
            Err(e) => {
                self.relay_failed(peer, id, &e);
                return reply(st, err(&e)).await;
            }
        };
        let push = Push::Relayed { peer: peer.from.to_string(), fp: peer.fp };
        let open = async {
            let (mut send, recv) = target.conn.open_bi().await?;
            write_json(&mut send, &push).await?;
            anyhow::Ok(link::bi((send, recv)))
        };
        let Ok(Ok(to)) = tokio::time::timeout(INCOMING_WAIT, open).await else {
            self.relay_failed(peer, id, OFFLINE);
            return reply(st, err(OFFLINE)).await;
        };
        let end = SpliceEnd {
            tenant: peer.tenant(),
            audit: self.audit.clone(),
            stats: self.stats.clone(),
            fp: peer.fp,
            from: peer.from,
            via: peer.conn.via(),
            to: id.to_string(),
        };
        let l = &self.config.limits;
        let meter = Meter {
            own: Bucket::new(l.relay_bps_per_stream),
            total: self.relay_total.clone(),
            usage,
            tls_only: l.relay_tls_only,
            max: (l.relay_max_secs > 0).then(|| Duration::from_secs(l.relay_max_secs)),
        };
        // No request timeout from here on: QUIC's idle timeout ends a splice with a dead side.
        tokio::spawn(async move {
            let start = Instant::now();
            let (up, down, cut) = if meter.off() {
                let (up, down) = splice(st, to).await;
                (up, down, None)
            } else {
                splice_metered(st, to, &meter).await
            };
            // Free the target's slot first: whoever sees the audit line may retry at once.
            drop(slot);
            if let Some(what) = cut {
                end.cut(what);
            }
            end.record(start.elapsed(), up, down);
        });
    }

    /// A `relay` that never became a splice: a `relayed` line with the `result` and no byte counts.
    fn relay_failed(&self, peer: &Peer, id: &str, result: &str) {
        let (fp, from) = (peer.fp.to_string(), peer.from.to_string());
        self.audit.user(&peer.tenant(), "relayed", json!({"fp": fp, "from": from, "to": id, "result": result}), false);
    }

    /// The checks before a splice (ruling R13: the connect backoff, but no per-target rate and no
    /// reset on success). Returns the target and its slot under `max_relayed_per_device`.
    fn relay_target(&self, peer: &Peer, id: &str) -> Result<(Arc<Peer>, RelaySlot), String> {
        let keys = backoff_keys(peer);
        let holder = self.lookup(peer, &keys, id, Instant::now())?;
        let Some(Registered { peer: target, .. }) = self.reachable(id, &holder, &peer.tenant()) else {
            return Err(OFFLINE.into());
        };
        let Some(slot) = RelaySlot::take(&self.relayed, target.fp, self.config.limits.max_relayed_per_device) else {
            self.limit("max_relayed_per_device", Some(&peer.fp), peer.from);
            return Err("limit".into());
        };
        Ok((target, slot))
    }

    /// One enrollment attempt; every attempt is audited with its result, in the tenant whose key it
    /// brought (or the relay's audit when it brought none).
    fn enroll(&self, peer: &Arc<Peer>, join: &str) -> Value {
        let (tenant, res) = self.try_enroll(peer, join);
        let result = match &res {
            Ok(_) => "ok",
            Err(e) => e.as_str(),
        };
        // `locked` and `limit` attempts come from anyone with a certificate: no fsync for them.
        let urgent = !(result.starts_with("locked") || result == "limit");
        let rec = json!({"fp": peer.fp.to_string(), "from": peer.from.to_string(), "via": peer.conn.via(), "result": result});
        match &tenant {
            Some(t) => self.audit.user(t, "enroll", rec, urgent),
            None => self.audit.event("enroll", rec, urgent),
        };
        match (tenant, res) {
            (Some(t), Ok(done)) => {
                peer.set_tenant(&t);
                if let Enrolled::Moved { from } = &done {
                    self.moved(peer, from, &t);
                }
                if !peer.enrolled.swap(true, Ordering::AcqRel) {
                    self.go_online(peer);
                }
                ok(json!({"relay": {"version": VERSION, "features": FEATURES}, "from": peer.from.to_string()}))
            }
            (_, Err(e)) => err(&e),
            (None, Ok(_)) => err("unavailable"),
        }
    }

    /// The tenant whose key `join` is (when there is one) and the outcome.
    fn try_enroll(&self, peer: &Peer, join: &str) -> (Option<String>, Result<Enrolled, String>) {
        // Closed enrollment keeps new devices out; a stale one is known and may enroll again.
        let known = self.registry.get(&peer.fp);
        let stale = known.as_ref().is_some_and(|d| d.stale);
        if !stale && !self.enroll_open.load(Ordering::Acquire) {
            return (None, Err("closed".into()));
        }
        // With no key left at all (the only user was just reset), a stale device still hears that
        // its key changed, not that the relay has none.
        if !stale && !self.registry.has_any_join() {
            return (None, Err("no key".into()));
        }
        let source = source_key(peer.from.ip()).to_string();
        let now = Instant::now();
        if let Some(secs) = self.enroll_backoff.locked(&source, now) {
            Stats::add(&self.stats.limited, 1);
            return (None, Err(format!("locked, retry in {secs}s")));
        }
        if !self.enroll_rate.allow(&source, now) {
            self.limit("enroll_per_ip_per_min", Some(&peer.fp), peer.from);
            return (None, Err("limit".into()));
        }
        let _one_at_a_time = self.enroll_lock.lock().unwrap_or_else(|e| e.into_inner());
        // Read under the lock a key change holds too: never a key that has just been replaced.
        let known = self.registry.get(&peer.fp);
        let Some(t) = join_hash_of(join).and_then(|h| self.registry.tenant_of_join(&h)) else {
            // A wrong key counts against the source whoever tries it: a client told `key changed`
            // or `bad key` (with close code 4 or 5) stops, so one that keeps trying is an attack.
            if let Some(secs) = self.enroll_backoff.fail(&source, now) {
                self.audit.event("lockout", json!({"key": source, "secs": secs}), true);
            }
            // The device that enrolled before its key changed: it needs the new key.
            if known.as_ref().is_some_and(|d| d.stale) {
                return (None, Err("key changed".into()));
            }
            return (None, Err("bad key".into()));
        };
        let here = known.as_ref().is_some_and(|d| d.tenant == t);
        if !here {
            let l = &self.config.limits;
            if known.is_none() && self.registry.count() >= l.max_devices {
                self.limit("max_devices", Some(&peer.fp), peer.from);
                return (Some(t), Err("limit".into()));
            }
            if self.registry.count_tenant(&t) >= l.max_devices_per_tenant {
                self.limit("max_devices_per_tenant", Some(&peer.fp), peer.from);
                return (Some(t), Err("limit".into()));
            }
        }
        match self.registry.enroll(peer.fp, &t) {
            Ok(done) => {
                self.enroll_backoff.reset(&source);
                (Some(t), Ok(done))
            }
            Err(e) => {
                self.log.event(Lvl::Error, "enroll_failed", json!({"fp": peer.fp.short(), "error": format!("{e:#}")}));
                (Some(t), Err("unavailable".into()))
            }
        }
    }

    /// The `audit.required` gate (§11.1, ruling R16): false, after counting it and trying to audit
    /// it, when the audit is required and cannot be written.
    fn audit_ok(&self, peer: &Peer) -> bool {
        if !self.config.audit.required || self.audit.healthy() {
            return true;
        }
        Stats::add(&self.stats.audit_failures, 1);
        let (fp, from) = (peer.fp.to_string(), peer.from.to_string());
        self.audit.event("limit", json!({"what": "audit.required", "fp": fp, "from": from}), false);
        false
    }

    /// Sets the two gauges from the live tables.
    fn prometheus(&self) -> String {
        self.refresh_gauges();
        self.stats.prometheus()
    }

    fn refresh_gauges(&self) {
        self.stats.online.store(self.online_fps().len() as u64, Ordering::Relaxed);
        let live: usize = self.relayed.lock().unwrap_or_else(|e| e.into_inner()).values().sum();
        self.stats.relayed_streams.store(live as u64, Ordering::Relaxed);
    }

    /// Audits one hit on the limit named `what` (the config item).
    fn limit(&self, what: &str, fp: Option<&Fp>, from: SocketAddr) {
        Stats::add(&self.stats.limited, 1);
        let fp = fp.map(|f| f.to_string());
        self.audit.event("limit", json!({"what": what, "fp": fp, "from": from.to_string()}), false);
    }
}

impl Control for Shared {
    fn registry(&self) -> &Registry {
        &self.registry
    }

    fn config(&self) -> &Config {
        &self.config
    }

    fn online_of(&self, tenant: &str) -> usize {
        let fps: HashSet<Fp> = self.online().all.values().filter(|p| p.tenant() == tenant).map(|p| p.fp).collect();
        fps.len()
    }

    fn tenant_reset(&self, tenant: &str, id: &str, seal: &str) -> Result<(String, usize), InviteError> {
        let ttl = Duration::from_secs(u64::from(self.config.activate.ttl_hours) * 3600);
        let _no_enroll = self.enroll_lock.lock().unwrap_or_else(|e| e.into_inner());
        let res = self.registry.reset(tenant, id, seal, ttl);
        // The key hash is gone even when the activation could not be written: cut the devices off.
        if !matches!(res, Err(InviteError::NoTenant | InviteError::IdInUse)) {
            self.key_changed(tenant);
        }
        res
    }

    fn tenant_remove(&self, tenant: &str) -> Result<Option<usize>> {
        let _no_enroll = self.enroll_lock.lock().unwrap_or_else(|e| e.into_inner());
        self.remove_tenant(tenant)
    }

    fn audit(&self) -> &Audit {
        &self.audit
    }

    fn log(&self) -> &Log {
        &self.log
    }

    fn online_fps(&self) -> HashSet<Fp> {
        self.online().all.values().map(|p| p.fp).collect()
    }

    fn enroll_open(&self) -> bool {
        self.enroll_open.load(Ordering::Acquire)
    }

    fn set_enroll_open(&self, open: bool) {
        self.enroll_open.store(open, Ordering::Release);
    }

    fn revoke(&self, fp: &Fp) -> Revoked {
        Shared::revoke(self, fp)
    }

    fn unbind(&self, id: &str) -> Result<Option<Fp>> {
        self.unbind_id(id)
    }

    fn rotate_join(&self, hash: &str) -> Result<usize> {
        let _no_enroll = self.enroll_lock.lock().unwrap_or_else(|e| e.into_inner());
        // Marked first, so a failed mark leaves the old key in place and every device as it was.
        let n = self.registry.mark_stale(crate::store::DEFAULT)?;
        // If this save fails, devices show stale but stay connected; the old key clears stale again
        // (nothing unsafe), and a retry audits `stale: 0`.
        self.registry.set_join_hash(hash)?;
        Ok(n)
    }

    fn key_changed(&self, tenant: &str) {
        Shared::key_changed(self, tenant)
    }
}

/// The wire name of `kind`.
fn kind_name(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Computer => "computer",
        DeviceKind::Phone => "phone",
    }
}

/// Tells `target` that `from` is about to dial it; true once it answers `{"ok":true}` within
/// `INCOMING_WAIT`.
async fn introduce(target: &Peer, from: &Peer, max_line: usize) -> bool {
    let push = Push::Incoming { peer: from.from.to_string(), fp: from.fp };
    let ask = async {
        let (mut send, recv) = target.conn.open_bi().await?;
        write_json(&mut send, &push).await?;
        let _ = send.finish().await;
        read_json(&mut BufReader::new(recv), max_line).await
    };
    matches!(tokio::time::timeout(INCOMING_WAIT, ask).await, Ok(Ok(v)) if v["ok"] == true)
}

/// The waits before trying a failed `centers` push again (reliability step 1 spec §4.3).
const PUSH_RETRY: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(10)];

/// How long to wait after the `try_no`th try (from 1) of a push failed; None: no more tries.
fn retry_after(try_no: usize) -> Option<Duration> {
    try_no.checked_sub(1).and_then(|i| PUSH_RETRY.get(i).copied())
}

/// Pushes `push` to `peer`, trying again after [`PUSH_RETRY`] while the connection is open. The same `push` each
/// time: a device takes only a larger `seq`, so an old list arriving late is dropped by it. All tries failing is
/// logged `Warn`; a connection that closed meanwhile only `Debug`, as before.
async fn push_retrying(peer: Arc<Peer>, push: Arc<Push>, log: Log) {
    let mut tries = 0;
    loop {
        tries += 1;
        let Err(e) = push_uni(&peer.conn, &push).await else { return };
        let fields = json!({"fp": peer.fp.short(), "error": format!("{e:#}"), "tries": tries});
        if peer.conn.is_closed() {
            log.event(Lvl::Debug, "push_failed", fields);
            return;
        }
        let Some(wait) = retry_after(tries) else {
            log.event(Lvl::Warn, "push_failed", fields);
            return;
        };
        tokio::time::sleep(wait).await;
        if peer.conn.is_closed() {
            log.event(Lvl::Debug, "push_failed", fields);
            return;
        }
    }
}

/// One push on a fresh unidirectional stream, finished; returned so the caller can wait for it
/// to be acknowledged.
async fn push_uni(conn: &Link, push: &Push) -> Result<SendStream> {
    let mut send = conn.open_uni().await?;
    write_json(&mut send, push).await?;
    send.finish().await?;
    Ok(send)
}

/// The `connect_backoff` keys of an initiator: only its own (security check spec Q2, ruling A). `connect` and `relay`
/// come from enrolled devices only, and an ID is looked up in the asker's tenant only, so an enrolled device that keeps
/// asking for IDs that are not there cannot reach anyone else's; a lock on its public address would only lock out the
/// other devices behind it (2026-12-28: one phone locked a whole family out in four waves). A wrong key on `enroll`
/// still counts against the address (`enroll_backoff`).
fn backoff_keys(peer: &Peer) -> [String; 1] {
    [format!("fp:{}", peer.fp)]
}

/// One place under `max_relayed_per_device` for a target; given back on drop, whichever way the
/// splice ends.
struct RelaySlot {
    fp: Fp,
    counts: Arc<Mutex<HashMap<Fp, usize>>>,
}

impl RelaySlot {
    fn take(counts: &Arc<Mutex<HashMap<Fp, usize>>>, fp: Fp, max: usize) -> Option<RelaySlot> {
        let mut c = counts.lock().unwrap_or_else(|e| e.into_inner());
        let n = c.entry(fp).or_insert(0);
        if *n >= max {
            if *n == 0 {
                c.remove(&fp);
            }
            return None;
        }
        *n += 1;
        Some(RelaySlot { fp, counts: counts.clone() })
    }
}

impl Drop for RelaySlot {
    fn drop(&mut self) {
        let mut c = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = c.get_mut(&self.fp) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                c.remove(&self.fp);
            }
        }
    }
}

/// What the end of a splice is audited with.
struct SpliceEnd {
    tenant: String,
    audit: Audit,
    stats: Arc<Stats>,
    /// The initiator.
    fp: Fp,
    from: SocketAddr,
    via: &'static str,
    /// The target ID.
    to: String,
}

impl SpliceEnd {
    /// A splice the relay cut for `what` (a `limits` item): audited like any other limit.
    fn cut(&self, what: &str) {
        Stats::add(&self.stats.limited, 1);
        let (fp, from) = (self.fp.to_string(), self.from.to_string());
        self.audit.event("limit", json!({"what": what, "fp": fp, "from": from}), false);
    }

    /// `took` is wall time since the splice started; `secs` in the record is that rounded down
    /// to the millisecond. `up` is initiator → target, `down` the other way.
    fn record(&self, took: Duration, up: u64, down: u64) {
        Stats::add(&self.stats.relayed_bytes, up.saturating_add(down));
        if took < PROBE_TIME && up.saturating_add(down) < PROBE_BYTES {
            return self.audit.probe(&self.tenant, &self.fp, &self.to);
        }
        let secs = took.as_millis() as f64 / 1000.0;
        let (fp, from) = (self.fp.to_string(), self.from.to_string());
        let fields = json!({"fp": fp, "from": from, "via": self.via, "to": self.to, "secs": secs, "up": up, "down": down});
        self.audit.user(&self.tenant, "relayed", fields, false);
    }
}

/// The unmetered splice: no locks, 64 KiB per direction. When one side finishes, the other's
/// send half is finished; when either fails (reset, stopped, connection gone), both are reset.
/// Returns the bytes read from each side, `(initiator → target, target → initiator)`.
async fn splice(a: BufReader<BiStream>, b: BiStream) -> (u64, u64) {
    let (mut a, mut b) = (Counted::new(a), Counted::new(b));
    let res = tokio::io::copy_bidirectional_with_sizes(&mut a, &mut b, SPLICE_BUF, SPLICE_BUF).await;
    let counts = (a.n, b.n);
    if res.is_err() {
        reset_bi(a.inner.into_inner());
        reset_bi(b.inner);
    }
    counts
}

/// What a metered splice checks (public relay spec §3.1).
struct Meter {
    /// This stream, both directions together (`relay_bps_per_stream`).
    own: Bucket,
    /// The whole relay (`relay_bps_total`).
    total: Arc<Bucket>,
    /// The initiator's tenant: its pace and its bytes per 24 hours.
    usage: Option<Arc<Usage>>,
    tls_only: bool,
    /// `relay_max_secs`.
    max: Option<Duration>,
}

impl Meter {
    /// Nothing to check: the unmetered splice will do.
    fn off(&self) -> bool {
        self.own.unlimited() && self.total.unlimited() && self.usage.is_none() && !self.tls_only && self.max.is_none()
    }
}

/// Why the relay cut a splice: the `limits` item.
#[derive(Debug)]
struct Cut(&'static str);

impl std::fmt::Display for Cut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for Cut {}

fn cut(what: &'static str) -> io::Error {
    io::Error::other(Cut(what))
}

/// The metered splice: every chunk passes the stream's bucket (shared by both directions), the
/// relay-wide one and the tenant's before it is written, and is checked against the TLS record shape
/// and the tenant's bytes per 24 hours; the whole splice against `relay_max_secs`. Ends like `splice`;
/// also returns the limit that cut it, if one did.
async fn splice_metered(a: BufReader<BiStream>, b: BiStream, m: &Meter) -> (u64, u64, Option<&'static str>) {
    let first = a.buffer().to_vec();
    let (mut a_recv, mut a_send) = a.into_inner().into_inner();
    let (mut b_recv, mut b_send) = b.into_inner();
    let (mut up, mut down) = (0, 0);
    let res = {
        let both = async {
            tokio::try_join!(
                pace(&mut a_recv, &mut b_send, &first, m, &mut up),
                pace(&mut b_recv, &mut a_send, &[], m, &mut down),
            )
        };
        match m.max {
            Some(max) => tokio::time::timeout(max, both).await.unwrap_or_else(|_| Err(cut("relay_max_secs"))),
            None => both.await,
        }
    };
    let mut why = None;
    if let Err(e) = res {
        why = e.get_ref().and_then(|e| e.downcast_ref::<Cut>()).map(|c| c.0);
        reset_bi(tokio::io::join(a_recv, a_send));
        reset_bi(tokio::io::join(b_recv, b_send));
    }
    (up, down, why)
}

/// One metered direction: `first` (already read), then everything from `from`, then finish `to`.
async fn pace(from: &mut RecvStream, to: &mut SendStream, first: &[u8], m: &Meter, n: &mut u64) -> io::Result<()> {
    let mut shape = m.tls_only.then(TlsShape::new);
    let mut buf = vec![0u8; SPLICE_BUF];
    // `first` goes out as it is, so its size never has to fit `buf`.
    if !first.is_empty() {
        pass(first, m, shape.as_mut()).await?;
        to.write_all(first).await?;
        *n += first.len() as u64;
    }
    loop {
        let k = from.read(&mut buf).await?;
        if k == 0 {
            break;
        }
        pass(&buf[..k], m, shape.as_mut()).await?;
        to.write_all(&buf[..k]).await?;
        *n += k as u64;
    }
    to.finish().await?;
    Ok(())
}

/// The checks and the pace for one chunk, before it is written.
async fn pass(chunk: &[u8], m: &Meter, shape: Option<&mut TlsShape>) -> io::Result<()> {
    if shape.is_some_and(|s| !s.feed(chunk)) {
        return Err(cut("relay_tls_only"));
    }
    if m.usage.as_ref().is_some_and(|u| !u.add(chunk.len() as u64, Instant::now())) {
        return Err(cut("relay_bytes_per_tenant_per_day"));
    }
    m.own.take(chunk.len()).await;
    m.total.take(chunk.len()).await;
    if let Some(u) = &m.usage {
        u.bucket.take(chunk.len()).await;
    }
    Ok(())
}

/// Counts the bytes read through it, so a splice that fails still has its sizes.
struct Counted<T> {
    inner: T,
    n: u64,
}

impl<T> Counted<T> {
    fn new(inner: T) -> Counted<T> {
        Counted { inner, n: 0 }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Counted<T> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let res = Pin::new(&mut self.inner).poll_read(cx, buf);
        self.n += (buf.filled().len() - before) as u64;
        res
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Counted<T> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

fn reset(st: BufReader<BiStream>) {
    reset_bi(st.into_inner());
}

/// Resets the send half and stops the receive half, so the peer sees an error, not a clean end.
fn reset_bi(st: BiStream) {
    let (mut recv, mut send) = st.into_inner();
    send.reset();
    recv.stop();
}

async fn reply(st: BufReader<BiStream>, v: Value) {
    let (_recv, mut send) = st.into_inner().into_inner();
    if write_json(&mut send, &v).await.is_ok() {
        let _ = send.finish().await;
    }
}

/// Replies, waits (briefly) until the peer has the whole reply, then closes the connection:
/// closing at once would drop the reply. A wrong key closes with `CLOSE_KEY_CHANGED` (a stale
/// device) or `CLOSE_BAD_KEY`, so the client knows to stop; any other failure with `CLOSE_LIMIT`.
async fn reply_and_close(st: BufReader<BiStream>, v: Value, conn: &Link) {
    let (code, reason): (u32, &[u8]) = match v["error"].as_str() {
        Some("key changed") => (CLOSE_KEY_CHANGED, b"key changed"),
        Some("bad key") => (CLOSE_BAD_KEY, b"bad key"),
        _ => (CLOSE_LIMIT, b"enroll failed"),
    };
    let (_recv, mut send) = st.into_inner().into_inner();
    if write_json(&mut send, &v).await.is_ok() && send.finish().await.is_ok() {
        let _ = tokio::time::timeout(Duration::from_secs(1), send.stopped()).await;
    }
    conn.close(code, reason);
}

/// The key hash of `join_hex` (64 hex digits, either case); None for anything that does not decode.
fn join_hash_of(join_hex: &str) -> Option<String> {
    let bytes = data_encoding::HEXLOWER_PERMISSIVE.decode(join_hex.as_bytes()).ok()?;
    let join = <[u8; 32]>::try_from(bytes).ok()?;
    Some(join_hash(&join))
}

/// How often the `stats` line is logged.
const STATS_EVERY: Duration = Duration::from_secs(300);

/// Logs the `stats` line every `STATS_EVERY` (the first one after the first period) and flushes
/// the registry, so `last_seen` reaches the disk even if the relay is killed.
async fn stats_loop(s: Arc<Shared>) {
    let mut tick = tokio::time::interval_at(tokio::time::Instant::now() + STATS_EVERY, STATS_EVERY);
    loop {
        tick.tick().await;
        s.refresh_gauges();
        s.log.event(Lvl::Info, "stats", s.stats.snapshot());
        s.registry.prune_activations(SystemTime::now());
        s.registry.prune_removed(Duration::from_secs(u64::from(s.config.audit.keep_days) * 86_400));
        if let Err(e) = s.registry.flush() {
            s.log.event(Lvl::Error, "registry_flush_failed", json!({"error": format!("{e:#}")}));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rapp_wire::Key;

    #[test]
    fn a_failed_push_is_tried_again_after_one_three_and_ten_seconds() {
        let s = Duration::from_secs;
        assert_eq!(retry_after(1), Some(s(1)));
        assert_eq!(retry_after(2), Some(s(3)));
        assert_eq!(retry_after(3), Some(s(10)));
        assert_eq!(retry_after(4), None);
        assert_eq!(retry_after(0), None);
    }

    #[test]
    fn join_hash_of_decodes_only_a_whole_join() {
        let k = Key::new_local();
        let want = join_hash(&k.join());
        let hex = data_encoding::HEXLOWER.encode(&k.join());
        assert_eq!(join_hash_of(&hex).as_deref(), Some(want.as_str()));
        assert_eq!(join_hash_of(&hex.to_uppercase()).as_deref(), Some(want.as_str()));
        assert!(join_hash_of(&hex[..62]).is_none());
        assert!(join_hash_of("zz").is_none());
        assert!(join_hash_of("").is_none());
    }
}
