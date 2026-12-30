//! Reaching a host. A host with a stored fingerprint, or any host when B has a key, is reached over
//! `rapp/2` (the saved LAN addresses tried together, 500 ms each, first to answer wins); a host that
//! never showed a fingerprint may fall back to `rapp/1` and its password. A host with a stored
//! fingerprint never falls back. A host's password goes in the `rapp/2` hello only on the attempt the
//! user typed it for (`add_host`, `login_host`), and for a host saved the old way, whose stored password
//! is dropped once it is reached over `rapp/2`. When no address answers and B has a relay and key, the
//! host is reached through the relay: one relayed stream per request. A host forced onto the relay
//! (`route`) is reached through the relay only, never on its LAN. One connection per host is cached, and
//! each one cached is announced with a `path` event; a lost connection triggers one fresh connect. A
//! cached link off the LAN is moved to the LAN when it answers (`upgrade`).

use crate::hosts::Host;
use crate::pause::is_background;
use crate::Hub;
use anyhow::{anyhow, bail, Context, Result};
use quinn::{Connection, Endpoint};
use rapp_conn::dial::{RES_LINK_WAIT, RES_LIST_LINE, RES_OPEN_WAIT};
use rapp_conn::res::dir::RES_DIR_LINE;
use rapp_conn::relay::{refused_key, Found, RelayConn};
use rapp_conn::{e2e_connect, quic_facts, read_welcome, send_hello_with, Accepted, Me, Pipe, Role};
use rapp_net::addr::{is_private, split_host_ref};
use rapp_net::line::{read_json, read_json_max, write_json, LineTooLong, FILES_LINE, HISTORY_LINE, MAX_LINE, PROFILE_LINE};
use rapp_net::log::Lvl;
use rapp_net::msg::Op;
use rapp_net::quic::{bi, connect, ALPN_PEER};
use rapp_wire::tls::{device_client_config, peer_fp, ALPN_DEVICE, SNI};
use rapp_wire::{Connect, Fp, Identity, Key};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const LAN_WAIT: Duration = Duration::from_millis(500);
/// How long an address in a connect string has to answer. Longer than `LAN_WAIT`: they are asked together, and
/// it may be this device's first packet on that network.
const CONNECT_WAIT: Duration = Duration::from_millis(1500);
const REPLY_WAIT: Duration = Duration::from_secs(20);
/// `open_term`'s reply: the host's service waits up to 30 s for its terminal worker, whose open may queue behind
/// another one and then waits up to 20 s for the window.
const OPEN_TERM_WAIT: Duration = Duration::from_secs(45);
/// `resume_term`'s reply: the host's service waits 45 s for its terminal worker (rapp-service term.rs `restore_wait` of one
/// key); the hub waits longer, so that the service's reason, not the hub's timeout, is what the GUI shows.
const RESUME_TERM_WAIT: Duration = Duration::from_secs(60);
/// `host_act`'s reply: the device answers within 52 s (重新上岗: 50 s for its Host, rapp-service host/act.rs); the hub waits
/// longer, so that the device's reason, not the hub's timeout, is what the app shows.
const HOST_ACT_WAIT: Duration = Duration::from_secs(60);
/// Resource diag's `start`: the device opens a terminal running the AI tool (rapp-service term_cmd.rs, 90 s and more when
/// a person is asked); as long as a device asks another one for it (rapp-conn dial.rs `TERM_OPEN_WAIT`).
const DIAG_START_WAIT: Duration = Duration::from_secs(100);
/// The relay lookup of a connect: a hung relay must not hang the connect.
const RELAY_WAIT: Duration = Duration::from_secs(5);
/// After a relayed stream to a host ended, the host is asked at once (`Hub::recheck`) at most this
/// often, and the ask is given up after it.
const RECHECK_GAP: Duration = Duration::from_secs(10);

tokio::task_local! {
    /// Set around presence probes: they must leave hub.log alone (no `route`, no `reconnecting`).
    pub static QUIET: bool;
    /// Set around what follows an open document (`docs`), which asks again and again by itself: it leaves hub.log alone and
    /// marks no host as one that asks for its password.
    pub static BESIDE: bool;
}

fn quiet() -> bool {
    QUIET.try_with(|q| *q).unwrap_or(false)
}

fn beside() -> bool {
    BESIDE.try_with(|b| *b).unwrap_or(false)
}

/// How a host is reached: over a QUIC connection of ours, or by a stream through the relay per request.
#[derive(Clone)]
pub enum Link {
    Quic { conn: Connection, path: &'static str },
    Relay,
}

impl Link {
    pub fn path(&self) -> &'static str {
        match self {
            Link::Quic { path, .. } => path,
            Link::Relay => "relay",
        }
    }

    pub(crate) fn close(&self, why: &'static [u8]) {
        if let Link::Quic { conn, .. } = self {
            conn.close(0u32.into(), why);
        }
    }

    /// A connection known to be closed: nothing sent on it can have arrived. The relay is never known closed here.
    fn closed(&self) -> bool {
        matches!(self, Link::Quic { conn, .. } if conn.close_reason().is_some())
    }

    /// The same link (the same connection, or both the relay).
    fn same(&self, other: &Link) -> bool {
        match (self, other) {
            (Link::Quic { conn: a, .. }, Link::Quic { conn: b, .. }) => a.stable_id() == b.stable_id(),
            (Link::Relay, Link::Relay) => true,
            _ => false,
        }
    }
}

/// Whether a link on `path` may be cached for `host` as saved now: a removed host takes none, and a
/// host forced onto the relay takes only the relay (an automatic connect in flight when the host was
/// forced may still end on the LAN).
fn cacheable(host: Option<&Host>, path: &str) -> bool {
    host.is_some_and(|h| !h.forced_relay() || path == "relay")
}

/// The connection to the relay and the settings it was dialed with: a change of any redials. Kept
/// after the relay refused the key, so that the same key is not dialed again.
pub struct RelayCache {
    addr: String,
    /// In memory only; never logged.
    key_text: String,
    /// The device it was dialed as.
    fp: Fp,
    pub(crate) conn: RelayConn,
    key: Arc<Key>,
}

/// The relay cache as `Hub::relay_cached` finds it.
pub(crate) enum Cached {
    /// No relay or no key set.
    Unset,
    /// Someone holds the cache (dialing).
    Busy,
    /// The relay refused the key: not dialed again until the settings change.
    Refused,
    /// None for these settings, or it ended: the next `relay()` dials.
    Gone,
    Open(RelayConn),
}

/// A probe found the host through the relay: online, with nothing more to ask.
#[derive(Debug)]
struct Relayed;

impl std::fmt::Display for Relayed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("reachable through the relay")
    }
}

impl std::error::Error for Relayed {}

/// How long a request waits for the reply to `op`.
fn reply_wait(op: &Op) -> Duration {
    match op {
        Op::OpenTerm { .. } => OPEN_TERM_WAIT,
        Op::ResumeTerm { .. } => RESUME_TERM_WAIT,
        // Each one opened again may queue for its own open, as a restore's.
        Op::CleanUndo { keys, .. } => RESUME_TERM_WAIT.max(OPEN_TERM_WAIT * u32::try_from(keys.len().max(1)).unwrap_or(u32::MAX)),
        Op::ResOpen { .. } => RES_OPEN_WAIT,
        Op::HostAct { .. } => HOST_ACT_WAIT,
        Op::ResLink { .. } => RES_LINK_WAIT,
        Op::Diag { act, .. } if act == "start" => DIAG_START_WAIT,
        // `chat ls` asks every device; `say` waits as long as `rapp host send` may.
        Op::Chat { .. } => HOST_ACT_WAIT,
        // 现在查一次 asks every computer of the family, each given 20 s (security patrol spec §7.2).
        Op::SecScan => HOST_ACT_WAIT,
        // Each restored terminal may queue for its own open.
        Op::RestoreTerms { keys, .. } => OPEN_TERM_WAIT * u32::try_from(keys.len().max(1)).unwrap_or(u32::MAX),
        _ => REPLY_WAIT,
    }
}

/// The longest reply line read for `op`: the load history, a session's list or folder, the Host's profile with its avatar and
/// a canvas's files are longer than an ordinary reply.
fn reply_limit(op: &Op) -> usize {
    match op {
        Op::WatchLoad | Op::Load { history: true, .. } => HISTORY_LINE,
        Op::ResList { .. } => RES_LIST_LINE,
        Op::ResDir { .. } => RES_DIR_LINE,
        Op::HostProfile { .. } => PROFILE_LINE,
        Op::Diag { .. } => HISTORY_LINE,
        Op::Chat { .. } => FILES_LINE,
        Op::CanvasList { .. } | Op::CanvasFiles { .. } | Op::ProjectFile { .. } => FILES_LINE,
        Op::DocNotes { .. } | Op::DocLog { .. } | Op::DocAsks { .. } | Op::DocList => FILES_LINE,
        // Up to 90 days of the security check's findings.
        Op::SecLs { .. } | Op::SecScan | Op::SecAct { .. } => FILES_LINE,
        _ => MAX_LINE,
    }
}

/// Whether the failure is a reply too long: the stream is spoiled, but the link under it is fine. By type, not by text.
fn link_kept(e: &anyhow::Error) -> bool {
    e.downcast_ref::<LineTooLong>().is_some()
}

/// Whether `op` may be sent again after a try that may have reached the host. Not when doing it twice does it twice:
/// each `open_term` opens a terminal window, and a second `end_term` answers that the terminal is gone, and a second
/// `reply_term` types the answer twice; a second `park_term` or `resume_term` is refused, the terminal being put away or
/// taken up already. A second `res_open` does no harm: the app is asked for the file it already has, nothing that could run
/// is opened, and the person still waits for it. A second `risk_term` finds the mark as the first left it. No `host_act` either: a second `restart` would end the terminal the first
/// one opened, a second `apply` runs another round and a second `onboard` waits again. Nor a `chat` `say` or `stop`: the line is
/// said twice, Esc pressed twice (round-table spec §9: never sent again by itself).
fn repeatable(op: &Op) -> bool {
    !matches!(
        op,
        Op::OpenTerm { .. }
            | Op::RestoreTerms { .. }
            | Op::EndTerm { .. }
            | Op::ReplyTerm { .. }
            | Op::ParkTerm { .. }
            | Op::ResumeTerm { .. }
            | Op::CleanUndo { .. }
            | Op::CleanTerms { dry: false, .. }
            | Op::HostAct { .. }
            | Op::ResLink { .. }
    ) && !matches!(op, Op::Diag { .. } | Op::Chat { .. } if op.once())
}

/// Whether the app sends `op` by itself, or for a file or a canvas, while the user works in a session on the same link: no
/// failure of it may end a link that is still up.
fn aside(op: &Op) -> bool {
    matches!(
        op,
        Op::ResList { .. }
            | Op::ResDir { .. }
            | Op::ResFind { .. }
            | Op::ResGet { .. }
            | Op::ResPreview { .. }
            | Op::ResPut { .. }
            | Op::ResOpen { .. }
            | Op::ResLink { .. }
            | Op::CanvasList { .. }
            | Op::CanvasFiles { .. }
            | Op::ProjectFile { .. }
            | Op::CanvasPlace { .. }
            | Op::DocWatch { .. }
    ) || op.is_doc()
}

/// The host has the request, and its reply did not come in time.
#[derive(Debug)]
struct NoReply;

impl std::fmt::Display for NoReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no reply")
    }
}

impl std::error::Error for NoReply {}

/// Whether `op`, which failed with `e`, leaves `link` as it is and is not sent again: one `aside` on a connection still up,
/// or through the relay, where each request has a stream of its own, when only the reply is late.
fn spares(op: &Op, link: &Link, e: &anyhow::Error) -> bool {
    aside(op)
        && match link {
            Link::Quic { .. } => !link.closed(),
            Link::Relay => e.is::<NoReply>(),
        }
}

/// One request/reply on a new stream; the stream stays open for `open`.
async fn exchange(conn: &Connection, lines: &[&Op]) -> Result<(Pipe, Value)> {
    let mut s: Pipe = Box::new(bi(conn.open_bi().await?));
    for l in lines {
        write_json(&mut s, l).await?;
    }
    let wait = lines.last().map_or(REPLY_WAIT, |op| reply_wait(op));
    let reply = tokio::time::timeout(wait, read_json_max(&mut s, lines.last().map_or(MAX_LINE, |op| reply_limit(op)))).await.map_err(|_| NoReply)??;
    Ok((s, reply))
}

fn error_of(v: &Value) -> String {
    v["error"].as_str().unwrap_or("bad reply").to_string()
}

/// The connection never came up (as opposed to the host answering and refusing us).
#[derive(Debug)]
struct Unreachable(String);

impl std::fmt::Display for Unreachable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unreachable {}

/// What a `rapp/2` dial needs, owned so that several dials can run as tasks.
#[derive(Clone)]
struct Dialer {
    ep: Endpoint,
    identity: Arc<Identity>,
    name: String,
    /// This device's own id (`service.json`), "" when unknown.
    id: String,
    key: Option<Arc<Key>>,
    /// A's password, in the hello of this attempt only; never stored for a host added over `rapp/2`.
    password: Option<Arc<str>>,
    /// The endpoint is dual-stack: an IPv4 address goes out v4-mapped.
    dual: bool,
}

impl Dialer {
    /// Connects over `rapp/2` and says hello. The hello goes out with a `ping` (which `rapp/2` A serves
    /// on the hello stream) in the same flight, so the host's answer costs no extra round trip.
    async fn dial(
        &self,
        addr: SocketAddr,
        want_id: &str,
        known: Option<Fp>,
        wait: Duration,
    ) -> Result<(Connection, Accepted)> {
        let cfg = device_client_config(&self.identity, ALPN_DEVICE)?;
        let addr = if self.dual { rapp_net::quic::mapped(addr) } else { addr };
        let connecting = self.ep.connect_with(cfg, addr, SNI).map_err(|e| Unreachable(e.to_string()))?;
        let conn = match tokio::time::timeout(wait, connecting).await {
            Err(_) => return Err(Unreachable("timed out".into()).into()),
            Ok(Err(e)) => return Err(Unreachable(e.to_string()).into()),
            Ok(Ok(c)) => c,
        };
        match self.hello(&conn, want_id, known).await {
            Ok(accepted) => Ok((conn, accepted)),
            Err(e) => {
                conn.close(0u32.into(), b"hello failed");
                Err(e)
            }
        }
    }

    async fn hello(&self, conn: &Connection, want_id: &str, known: Option<Fp>) -> Result<Accepted> {
        let facts = quic_facts(conn, &self.identity.fp, Role::Client)?;
        let mut pipe: Pipe = Box::new(bi(conn.open_bi().await?));
        let me = Me { id: &self.id, name: &self.name, key: self.key.as_deref() };
        send_hello_with(&mut pipe, &facts, &me, self.password.as_deref()).await?;
        write_json(&mut pipe, &Op::Ping).await?;
        let wait = async {
            let accepted = read_welcome(&mut pipe, &facts, self.key.as_deref(), want_id, known.as_ref()).await?;
            let r = read_json(&mut pipe).await?;
            if r["ok"] != true {
                bail!(error_of(&r));
            }
            anyhow::Ok(accepted)
        };
        tokio::time::timeout(REPLY_WAIT, wait).await.map_err(|_| anyhow!("no reply"))?
    }
}

/// The device that answers at `addr`, by its certificate: the handshake only, no password. Over `rapp/1`, where A
/// takes a connection that says nothing for a dropped probe; over `rapp/2` it would log a refusal.
async fn who_answers(ep: &Endpoint, addr: SocketAddr) -> Option<Fp> {
    let conn = connect(ep, addr, ALPN_PEER, CONNECT_WAIT).await.ok()?;
    let fp = peer_fp(&conn).ok();
    conn.close(0u32.into(), b"answered");
    fp
}

/// A definite answer of the host (or of the stored fingerprint) that retrying cannot change.
/// `password required` and `bad password` are A asking for its password: only the user can answer.
fn is_refusal(e: &anyhow::Error) -> bool {
    matches!(e.to_string().as_str(), "not trusted" | "host key mismatch" | "password required" | "bad password")
}

/// A's refusal of a hello for its password: the user must type it, and no old way gets around that.
/// `password changed` is A closing a direct connection for that (`Hub::kicked`), never a hello's answer.
fn wants_password(e: &anyhow::Error) -> bool {
    matches!(e.to_string().as_str(), "password required" | "bad password" | rapp_conn::PASSWORD_CHANGED)
}

/// Whether `e` (a read or write on a stream to a host) is A closing the direct connection because its
/// password changed.
pub(crate) fn kicked(e: &anyhow::Error) -> bool {
    e.chain().filter_map(|c| c.downcast_ref::<std::io::Error>()).any(rapp_conn::kicked_by_password)
}

/// Whether a failed `rapp/2` connect is the answer, without falling back to `rapp/1`: always for a
/// settled host; for one saved the old way, when A asked for its password. Only a new A says that, and
/// it would refuse the stored password over `rapp/1` too, so the fallback would only cost A another
/// failed try and hide the answer the app shows (「需要密码」/「密码不对」).
fn answer_stands(settled: bool, e: &anyhow::Error) -> bool {
    settled || wants_password(e)
}

/// The password a host saved the old way (`rapp/1`, no fingerprint yet) carries into its `rapp/2` hello.
fn legacy_password(host: &Host) -> Option<&str> {
    Some(host.password.as_str()).filter(|p| host.fp.is_none() && !p.is_empty())
}

/// The relay itself did not answer (as opposed to the relay answering for the host).
fn is_relay_unreachable(e: &anyhow::Error) -> bool {
    e.to_string().starts_with("relay unreachable: ")
}

/// The relay has no device with this ID (it counts that against the asker).
fn is_unknown_id(e: &anyhow::Error) -> bool {
    e.to_string() == "unknown id"
}

/// What the app is told when the relay does not know a host's ID: the relay's word first, so that whatever looks for
/// `unknown id` finds it, then what it means. The host may be off, or the ID gone: the app cannot tell which.
pub(crate) const UNKNOWN_ID: &str = "unknown id: the relay doesn't know this ID";
/// The same when the relay knew the ID earlier in this run (`Misses::was_found`): it was registered there and is not
/// any more, so the app may say the ID is gone.
pub(crate) const ID_GONE: &str = "unknown id: this ID is gone (the relay knew it before)";

/// Why a settled host was not reached: no saved address answered and the relay did not find it.
/// The relay not knowing the ID says so, saved LAN addresses or not (security patrol spec §7.3: it
/// used to read `offline` for a host with LAN addresses, which hid a device asking for an ID that is
/// gone); any other relay failure is the relay's.
/// `was_found`: the relay knew the ID earlier in this run.
fn unreached(host: &Host, relay_err: Option<anyhow::Error>, was_found: bool) -> anyhow::Error {
    match relay_err {
        Some(e) if is_unknown_id(&e) && was_found => anyhow!(ID_GONE),
        Some(e) if is_unknown_id(&e) => anyhow!(UNKNOWN_ID),
        Some(e) => e,
        None if host.lan.is_empty() => anyhow!("no address: add the host again as id@ip"),
        None => anyhow!("offline: no LAN address answered"),
    }
}

/// The relay said `unknown id` of this host before, so what asks by itself did not ask again (`asks_relay`,
/// `Misses`): the relay's answer stands, and nothing went to the relay.
#[derive(Debug)]
struct SaidBefore;

impl std::fmt::Display for SaidBefore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unknown id")
    }
}

impl std::error::Error for SaidBefore {}

/// Whether a connect asks the relay about a host.
#[derive(Debug, PartialEq)]
enum Ask {
    Yes,
    No,
    /// Not asked: the relay said `unknown id` before (`SaidBefore`).
    Said,
}

/// What a connect nobody asked for (a probe; with `beside`, what follows an open document) does about the relay: a host
/// the relay said it does not know in this run (`seen` false), or that is `held` after two such answers, is not asked
/// about; else a probe asks as `probe_asks_relay` says and what follows a document asks.
fn background_ask(host: &Host, seen: Option<bool>, held: bool, beside: bool) -> Ask {
    if held || seen == Some(false) {
        Ask::Said
    } else if beside || probe_asks_relay(host, seen) {
        Ask::Yes
    } else {
        Ask::No
    }
}

/// Whether a presence probe asks the relay about a host it has no verdict on from this run: a host
/// with no saved address (only the relay can find it), or one added over `rapp/2` with the key (no
/// password; by bare ID, or by `id@ip`), which is likely on the same relay. A host added with a
/// password (0.5.5 and older, LAN only) is not asked about until the relay has found it.
fn probe_asks_relay(host: &Host, seen: Option<bool>) -> bool {
    seen.unwrap_or(host.lan.is_empty() || host.password.is_empty())
}

/// `lan` for a private address, `direct` for a public one.
fn direct_path(addr: &SocketAddr) -> &'static str {
    if is_private(addr.ip()) {
        "lan"
    } else {
        "direct"
    }
}

/// The addresses to try, in order. Relay-era lists end in `127.0.0.1:<port>`, which on B is B's own
/// service, so loopback is skipped when a real address is saved; a list of loopback only (an explicit
/// `id@127.0.0.1`) is used as is.
fn dial_order(lan: &[String]) -> Vec<&String> {
    let loopback = |a: &String| a.parse::<SocketAddr>().map(|a| a.ip().is_loopback()).unwrap_or(false);
    if lan.iter().any(|a| !loopback(a)) {
        lan.iter().filter(|a| !loopback(a)).collect()
    } else {
        lan.iter().collect()
    }
}

impl Hub {
    fn dialer(&self, key: Option<Arc<Key>>, password: Option<&str>) -> Dialer {
        let (home, identity) = self.at_home();
        let (ep, name, dual) = (self.ep.clone(), self.name(), self.dual_stack);
        let id = rapp_conn::settings::own_id(&home);
        Dialer { ep, identity, name, id, key, password: password.map(Arc::from), dual }
    }

    /// The connection to the relay for the settings as they are now, dialed when there is none, it has
    /// ended or the settings changed. None: no relay or no key set.
    ///
    /// When the relay refused the key (`key changed`, `bad key`), that is the answer, without
    /// dialing, until the key (or the relay) is changed: the relay locks out a device that keeps
    /// trying a wrong key. This covers the user's requests and presence probes alike.
    pub(crate) async fn relay(&self) -> Result<Option<(RelayConn, Arc<Key>)>> {
        self.unless_hushed(self.relay_now()).await
    }

    async fn relay_now(&self) -> Result<Option<(RelayConn, Arc<Key>)>> {
        let (home, identity) = self.at_home();
        let settings = rapp_conn::settings::load(&home);
        let (Some(addr), Some(key)) = (settings.relay, settings.key) else { return Ok(None) };
        let key_text = key.to_string();
        let mut cache = self.relay.lock().await;
        if let Some(c) = cache.as_ref() {
            if c.addr == addr && c.key_text == key_text && c.fp == identity.fp {
                if let Some(why) = c.conn.refused() {
                    return Err(anyhow!(why));
                }
                if !c.conn.is_closed() {
                    return Ok(Some((c.conn.clone(), c.key.clone())));
                }
            }
            c.conn.close();
            *cache = None;
        }
        let conn = RelayConn::dial_for(&self.ep, &addr, &key, &identity, self.dual_stack).await?;
        crate::register::refuse_pushes(self.log.clone(), conn.clone(), self.ports.get().cloned(), home.clone(), self.revoked.clone());
        let key = Arc::new(key);
        *cache = Some(RelayCache { addr, key_text, fp: identity.fp, conn: conn.clone(), key: key.clone() });
        Ok(Some((conn, key)))
    }

    /// What the relay cache holds for the settings as they are now, without dialing (`netmon`).
    pub(crate) fn relay_cached(&self) -> Cached {
        let (home, identity) = self.at_home();
        let settings = rapp_conn::settings::load(&home);
        let (Some(addr), Some(key)) = (settings.relay, settings.key) else { return Cached::Unset };
        let Ok(cache) = self.relay.try_lock() else { return Cached::Busy };
        match cache.as_ref() {
            Some(c) if c.addr == addr && c.key_text == key.to_string() && c.fp == identity.fp => {
                if c.conn.refused().is_some() {
                    Cached::Refused
                } else if c.conn.is_closed() {
                    Cached::Gone
                } else {
                    Cached::Open(c.conn.clone())
                }
            }
            _ => Cached::Gone,
        }
    }

    /// Dials a new connection to the relay for the settings as they are now, outside the cache
    /// (`netmon`: the cached one stopped answering, and stays until `relay_swap`). None: no relay
    /// or no key set.
    pub(crate) async fn relay_fresh(&self) -> Result<Option<RelayConn>> {
        let (home, identity) = self.at_home();
        let settings = rapp_conn::settings::load(&home);
        let (Some(addr), Some(key)) = (settings.relay, settings.key) else { return Ok(None) };
        let dial = RelayConn::dial_for(&self.ep, &addr, &key, &identity, self.dual_stack);
        let conn = self.unless_quiet(dial).await?;
        crate::register::refuse_pushes(self.log.clone(), conn.clone(), self.ports.get().cloned(), home.clone(), self.revoked.clone());
        Ok(Some(conn))
    }

    /// Puts `new` (from `relay_fresh`) in place of `old` and closes `old`. False, and `new` is
    /// closed, when the cache moved on meanwhile (other settings, another dial).
    pub(crate) async fn relay_swap(&self, old: &RelayConn, new: &RelayConn) -> bool {
        let (home, identity) = self.at_home();
        let settings = rapp_conn::settings::load(&home);
        let key_text = settings.key.map(|k| k.to_string());
        let mut cache = self.relay.lock().await;
        match cache.as_mut() {
            Some(c)
                if c.conn.id() == old.id()
                    && Some(&c.addr) == settings.relay.as_ref()
                    && Some(&c.key_text) == key_text.as_ref()
                    && c.fp == identity.fp =>
            {
                c.conn.close();
                c.conn = new.clone();
                true
            }
            _ => {
                new.close();
                false
            }
        }
    }

    /// A request to the relay got no answer in time: the network monitor looks at once.
    fn relay_timed_out(&self) -> anyhow::Error {
        self.net_suspect();
        anyhow!("relay unreachable: timed out")
    }

    /// The relay's `connect` to `id`, within `RELAY_WAIT`: a relay that never answers must not stall
    /// a caller (presence probes run one host after another). Remembers what the relay said, and the
    /// LAN addresses the host reported (for `try_lan`).
    async fn relay_connect(&self, relay: &RelayConn, id: &str) -> Result<Found> {
        if self.relay_held(id) {
            return Err(SaidBefore.into());
        }
        let r = tokio::time::timeout(RELAY_WAIT, relay.connect_to(id))
            .await
            .unwrap_or_else(|_| Err(self.relay_timed_out()));
        match &r {
            Ok(found) => {
                self.relay_seen.lock().unwrap().insert(id.to_string(), true);
                self.relay_lan.lock().unwrap().insert(id.to_string(), found.lan.clone());
            }
            Err(e) if is_unknown_id(e) => drop(self.relay_seen.lock().unwrap().insert(id.to_string(), false)),
            Err(_) => {}
        }
        self.relay_said(id, r.as_ref().err());
        r
    }

    /// Counts what the relay answered about `id` (`None`: found, or relayed to) for `Misses`: `unknown id` adds one to
    /// the run, and the second in a row holds the host (a `relay_hold` line); an answer that shows the relay knows the ID
    /// (found, relayed, `offline`) ends the run. Anything else (the relay unreachable, `locked…`) says nothing of the ID.
    fn relay_said(&self, id: &str, e: Option<&anyhow::Error>) {
        match e {
            None => self.relay_misses.lock().unwrap().known(id),
            Some(e) if is_unknown_id(e) => {
                if self.relay_misses.lock().unwrap().missed(id, Instant::now()) {
                    let mins = crate::misses::HOLD.as_secs() / 60;
                    self.log.event(Lvl::Warn, "relay_hold", json!({"id": id, "mins": mins}));
                }
            }
            Some(e) if e.to_string() == "offline" => self.relay_misses.lock().unwrap().known(id),
            Some(_) => {}
        }
    }

    /// Whether what asks by itself (a probe, a recheck, what follows an open document) leaves the relay alone about `id`
    /// now: it said `unknown id` of it twice running within the hour (`Misses`). The user acting on it is never held.
    fn relay_held(&self, id: &str) -> bool {
        (quiet() || beside()) && self.relay_misses.lock().unwrap().held(id, Instant::now())
    }

    /// Whether this connect asks the relay about `host`. The user acting on a host always asks (and
    /// forgets an earlier `unknown id`); what asks by itself asks as `background_ask` says.
    fn asks_relay(&self, host: &Host) -> Ask {
        let mut seen = self.relay_seen.lock().unwrap();
        if !quiet() && !beside() {
            if seen.get(&host.id) == Some(&false) {
                seen.remove(&host.id);
            }
            return Ask::Yes;
        }
        let said = seen.get(&host.id).copied();
        drop(seen);
        background_ask(host, said, self.relay_held(&host.id), beside())
    }

    /// Asks the relay where `id` is (`connect`), within `RELAY_WAIT`. `None`: no relay set, or no key,
    /// or not asked. `Ask::Said` is the relay's earlier `unknown id` (`SaidBefore`), without asking.
    async fn lookup(&self, id: &str, ask: Ask) -> Result<Option<Found>> {
        match ask {
            Ask::Yes => {}
            Ask::No => return Ok(None),
            Ask::Said => return Err(SaidBefore.into()),
        }
        let ask = async {
            match self.relay().await? {
                Some((relay, _)) => self.relay_connect(&relay, id).await.map(Some),
                None => Ok(None),
            }
        };
        tokio::time::timeout(RELAY_WAIT, ask).await.unwrap_or_else(|_| Err(self.relay_timed_out()))
    }

    /// A host forced onto the relay: the relay or an error, never the LAN.
    async fn establish_forced(&self, host: &Host) -> Result<Link> {
        // The relay counts `unknown id` against B: a probe does not ask again about a host it said it
        // does not know (as `asks_relay`); the user acting on the host asks, and its answer is stored.
        let was_found = || self.relay_misses.lock().unwrap().was_found(&host.id);
        if (quiet() || beside()) && (self.relay_seen.lock().unwrap().get(&host.id) == Some(&false) || self.relay_held(&host.id)) {
            return Err(unreached(host, Some(SaidBefore.into()), was_found()));
        }
        let relay = tokio::time::timeout(RELAY_WAIT, self.relay())
            .await
            .unwrap_or_else(|_| Err(self.relay_timed_out()));
        let relay = match relay {
            Ok(Some((relay, _))) => relay,
            Ok(None) => bail!("relay not set: add the host as id@ip"),
            // The dial says `relay unreachable: ...` itself, and a refused key is the relay's answer;
            // other failures (a wrong relay identity) get it.
            Err(e) if is_relay_unreachable(&e) || refused_key(&e).is_some() || is_background(&e) => return Err(e),
            Err(e) => bail!("relay unreachable: {e:#}"),
        };
        match self.relay_connect(&relay, &host.id).await {
            Ok(_) => {
                self.route(&host.id, "relay", None, Ok(()));
                Ok(Link::Relay)
            }
            Err(e) => {
                self.route(&host.id, "relay", None, Err(format!("{e:#}")));
                // The app is told what `establish` tells it of the relay not knowing the ID.
                Err(if is_unknown_id(&e) { unreached(host, Some(e), was_found()) } else { e })
            }
        }
    }

    async fn establish(&self, host: &Host) -> Result<Link> {
        if host.forced_relay() {
            return self.establish_forced(host).await;
        }
        let since = self.generation(&host.id);
        // Read on every connect: the user may have set a key since the last one.
        let key = rapp_conn::settings::load(&self.at_home().0).key.map(Arc::new);
        // The relay lookup (its `connect` also tells A somebody is coming, and may name more addresses)
        // runs alongside the race over the saved addresses; a relay that is down never delays a LAN win.
        let ask = if key.is_some() { self.asks_relay(host) } else { Ask::No };
        let lookup = self.lookup(&host.id, ask);
        tokio::pin!(lookup);
        let mut looked_up = None;
        let mut found = None;
        let mut relay_err = None;
        if key.is_some() || host.fp.is_some() {
            // Seen with a key before, or nothing to fall back on: the answer stands.
            let settled = host.fp.is_some() || host.password.is_empty();
            let order = dial_order(&host.lan);
            let stored = self.first_v2(host, &order, key.clone(), legacy_password(host));
            tokio::pin!(stored);
            let mut raced = None;
            while raced.is_none() {
                tokio::select! {
                    r = &mut stored => raced = Some(r),
                    l = &mut lookup, if looked_up.is_none() => looked_up = Some(l),
                }
            }
            let mut raced = raced.expect("race finished");
            if matches!(raced, Ok(None)) {
                let l = match looked_up.take() {
                    Some(l) => l,
                    None => lookup.await,
                };
                match l {
                    Ok(f) => found = f,
                    Err(e) => relay_err = Some(e),
                }
                // Addresses only the relay knew.
                let extra: Vec<String> =
                    found.iter().flat_map(|f| &f.lan).filter(|a| !host.lan.contains(a)).cloned().collect();
                if !extra.is_empty() {
                    raced = self.first_v2(host, &dial_order(&extra), key, legacy_password(host)).await;
                }
            }
            match raced {
                Ok(Some((link, _))) => return Ok(link),
                Err(e) if answer_stands(settled, &e) => {
                    // A probe must not keep knocking on a host that refuses this device; a slow or
                    // restarting host (no reply, reset) is not a refusal and keeps being probed. A host
                    // that is not settled may still take its password below, unless A asked for its
                    // password: only the user can answer that.
                    // A login since this connect started answered it already.
                    if quiet() && is_refusal(&e) && self.generation(&host.id) == since {
                        self.probe_halt.lock().unwrap().insert(host.id.clone());
                    }
                    return Err(e);
                }
                Err(_) => {}
                Ok(None) if found.is_some() => {
                    self.route(&host.id, "relay", None, Ok(()));
                    return Ok(Link::Relay);
                }
                Ok(None) if settled => {
                    // An earlier answer that stands was not asked for: no line.
                    if let Some(e) = relay_err.as_ref().filter(|e| e.downcast_ref::<SaidBefore>().is_none()) {
                        self.route(&host.id, "relay", None, Err(format!("{e:#}")));
                    }
                    let was_found = self.relay_misses.lock().unwrap().was_found(&host.id);
                    return Err(unreached(host, relay_err, was_found));
                }
                Ok(None) => {}
            }
        }
        if host.lan.is_empty() {
            bail!("no address: add the host again as id@ip");
        }
        let auth = Op::Auth { password: Some(host.password.clone()), name: self.me() };
        match self.first_lan(&host.id, &host.lan, &auth).await {
            Some(conn) => Ok(Link::Quic { conn, path: "lan" }),
            None => Err(anyhow!("offline: no LAN address answered")),
        }
    }

    /// Tries every address over `rapp/2` at once (500 ms each) and keeps the first that is welcomed.
    /// A host that answered and refused is an error; `None` means nobody answered.
    async fn first_v2(
        &self,
        host: &Host,
        addrs: &[&String],
        key: Option<Arc<Key>>,
        password: Option<&str>,
    ) -> Result<Option<(Link, Accepted)>> {
        let since = self.generation(&host.id);
        let dialer = self.dialer(key, password);
        let mut attempts = tokio::task::JoinSet::new();
        for a in addrs {
            let (dialer, addr, id, known) = (dialer.clone(), a.to_string(), host.id.clone(), host.fp);
            attempts.spawn(async move {
                let r = match addr.parse::<SocketAddr>() {
                    Ok(sock) => dialer.dial(sock, &id, known, LAN_WAIT).await.map(|(c, a)| (c, a, sock)),
                    Err(_) => Err(Unreachable(format!("bad address {addr}")).into()),
                };
                (addr, r)
            });
        }
        let mut refused: Option<anyhow::Error> = None;
        while let Some(done) = attempts.join_next().await {
            let Ok((addr, r)) = done else { continue };
            match r {
                Ok((conn, accepted, sock)) => {
                    let path = direct_path(&sock);
                    self.route(&host.id, path, Some(&addr), Ok(()));
                    self.heard(&host.id, since, None);
                    self.remember_fp(host, &accepted).await;
                    return Ok(Some((Link::Quic { conn, path }, accepted)));
                }
                Err(e) => {
                    let unreachable = e.downcast_ref::<Unreachable>().is_some();
                    if let Ok(sock) = addr.parse::<SocketAddr>() {
                        self.route(&host.id, direct_path(&sock), Some(&addr), Err(format!("{e:#}")));
                    }
                    if !unreachable {
                        self.heard(&host.id, since, Some(&e));
                        refused.get_or_insert(e);
                    }
                }
            }
        }
        refused.map_or(Ok(None), Err)
    }

    /// Saves the name and the fingerprint a host showed, logging a fingerprint change (hex only, never key
    /// material). A saved change goes out as a `hosts` event, so the app sees the device's new name or new (or
    /// first) fingerprint. A host reached over `rapp/2` never falls back to `rapp/1`: a password saved for it the
    /// old way is dropped.
    async fn remember_fp(&self, host: &Host, accepted: &Accepted) {
        let mut changed = false;
        // The name it says hello with now: renamed there (本机名), it is listed by the new name from this hello on.
        let name = rapp_net::log::clean_name(&accepted.name);
        if !name.is_empty() {
            match self.hosts.set_name(&host.id, &name) {
                Ok(c) => changed |= c,
                Err(e) => self.log.msg(Lvl::Warn, format_args!("{}: cannot save host name: {e:#}", host.id)),
            }
        }
        if host.fp != Some(accepted.fp) {
            match self.hosts.set_fp(&host.id, accepted.fp) {
                Ok(true) => {
                    if let Some(old) = host.fp.filter(|_| accepted.changed) {
                        let (old, new) = (old.to_string(), accepted.fp.to_string());
                        self.log.event(Lvl::Warn, "host_key_changed", json!({"id": host.id, "old": old, "new": new}));
                    }
                    changed = true;
                }
                Ok(false) => {}
                Err(e) => self.log.msg(Lvl::Warn, format_args!("{}: cannot save host fingerprint: {e:#}", host.id)),
            }
        }
        // One `hosts` event for both.
        if changed {
            self.emit(self.hosts_event(), &None).await;
        }
        if let Err(e) = self.hosts.clear_password(&host.id) {
            self.log.msg(Lvl::Warn, format_args!("{}: cannot drop the saved password: {e:#}", host.id));
        }
    }

    /// `add_host`: a host reached over `rapp/2` (its password in the hello) is saved with its fingerprint
    /// and no password; one that only the password gets into over `rapp/1` is saved the old way.
    pub(crate) async fn add_host(&self, host_ref: &str, password: Option<&str>) -> Result<Value> {
        self.unless_away(self.add_host_now(host_ref, password)).await
    }

    async fn add_host_now(&self, host_ref: &str, password: Option<&str>) -> Result<Value> {
        let (id, addr) = split_host_ref(host_ref)?;
        let password = password.filter(|p| !p.is_empty());
        let Some(addr) = addr else { return self.add_by_id(id, password).await };
        let sock: SocketAddr = addr.parse().with_context(|| format!("bad address {addr}"))?;
        let key = rapp_conn::settings::load(&self.at_home().0).key.map(Arc::new);
        let saved = self.hosts.get(&id);
        let known = saved.as_ref().and_then(|h| h.fp);
        // Added again, a host forced onto the relay stays forced.
        let route = saved.as_ref().and_then(|h| h.route.clone());
        let mut refused = None;
        if key.is_some() {
            match self.dialer(key, password).dial(sock, &id, known, LAN_WAIT).await {
                Ok((conn, accepted)) => {
                    conn.close(0u32.into(), b"host added");
                    if let Some(saved) = &saved {
                        // A new fingerprint for a saved host is a key change, logged as on any connect.
                        self.remember_fp(saved, &accepted).await;
                    }
                    let name = Some(accepted.name).filter(|n| !n.is_empty()).unwrap_or_else(|| id.clone());
                    let host = Host {
                        id,
                        name,
                        password: String::new(),
                        lan: vec![addr],
                        fp: Some(accepted.fp),
                        route,
                        os: saved.as_ref().and_then(|h| h.os.clone()),
                    };
                    return self.save_host(host);
                }
                // A asked for its password: the old way would only store it in clear (spec §5.7).
                Err(e) if wants_password(&e) => return Err(e),
                Err(e) => refused = Some(e),
            }
        }
        // A host seen over `rapp/2` before is never added by password.
        let password = match (password, known) {
            (Some(p), None) => p,
            _ => return Err(refused.unwrap_or_else(|| anyhow!("missing password"))),
        };
        let auth = Op::Auth { password: Some(password.into()), name: self.me() };
        let (conn, r) = self.dial(&addr, LAN_WAIT, &auth).await?;
        conn.close(0u32.into(), b"host added");
        if r["id"] != id.as_str() {
            bail!("{addr} is ID {}, not {id}", r["id"].as_str().unwrap_or("?"));
        }
        let name = r["name"].as_str().unwrap_or(&id).to_string();
        self.save_host(Host { id, name, password: password.into(), lan: vec![addr], fp: None, route, os: saved.and_then(|h| h.os) })
    }

    /// `add_connect`: adds the host a connect string names (connect-string spec §6).
    pub(crate) async fn add_connect(&self, text: &str) -> Result<Value> {
        let c = Connect::decode(text)?;
        self.unless_away(self.add_connect_now(&c)).await
    }

    /// The string's addresses are asked together, and the password goes to one that answered at a time. A device
    /// that calls it wrong is not asked again at its other addresses: A counts misses. The others still are: an
    /// address (a VM bridge, a lease handed on) may be another rApp's here. Then B's own relay, if it has one: A
    /// may be on it too. B's relay and key are only read.
    async fn add_connect_now(&self, c: &Connect) -> Result<Value> {
        let mut asked = tokio::task::JoinSet::new();
        for &addr in &c.addrs {
            let (ep, to) = (self.ep.clone(), if self.dual_stack { rapp_net::quic::mapped(addr) } else { addr });
            asked.spawn(async move { who_answers(&ep, to).await.map(|fp| (addr, fp)) });
        }
        // "bad password" also comes with the address in front (`dial`).
        let wrong = |e: &anyhow::Error| e.to_string().ends_with("bad password");
        let (mut refused, mut why) = (Vec::new(), None);
        while let Some(done) = asked.join_next().await {
            let Ok(Some((addr, fp))) = done else { continue };
            if refused.contains(&fp) {
                continue;
            }
            match self.add_host_now(&format!("{}@{addr}", c.id), Some(&c.password)).await {
                Ok(added) => return Ok(added),
                Err(e) if wrong(&e) => refused.push(fp),
                Err(e) => why = Some(e),
            }
        }
        if matches!(self.relay().await, Ok(Some(_))) {
            match self.add_by_id(c.id.clone(), Some(&c.password)).await {
                Err(e) if !wrong(&e) => {}
                done => return done,
            }
        }
        if !refused.is_empty() {
            bail!("bad password");
        }
        let why = why.unwrap_or_else(|| anyhow!("connect unreachable"));
        // Seen over `rapp/2` before, so never added by password (`add_host_now`), and the key no longer gets in.
        let seen = self.hosts.get(&c.id).is_some_and(|h| h.fp.is_some());
        if seen && matches!(why.to_string().as_str(), "missing password" | "not trusted") {
            bail!("connect saved before");
        }
        Err(why)
    }

    /// `add_host` by bare ID: found through the relay, reached on the addresses it reports or else
    /// through the relay itself, `password` in the hello. Saved with those addresses, the fingerprint it
    /// showed and no password.
    async fn add_by_id(&self, id: String, password: Option<&str>) -> Result<Value> {
        let Some((relay, key)) = self.relay().await? else { bail!("relay not set: add the host as id@ip") };
        let found = self.relay_connect(&relay, &id).await?;
        let saved = self.hosts.get(&id);
        let mut host = Host {
            id: id.clone(),
            name: String::new(),
            password: String::new(),
            lan: found.lan,
            fp: saved.as_ref().and_then(|h| h.fp),
            // Added again, a host forced onto the relay stays forced; its system is still known.
            route: saved.as_ref().and_then(|h| h.route.clone()),
            os: saved.and_then(|h| h.os),
        };
        let accepted = match self.first_v2(&host, &dial_order(&host.lan), Some(key.clone()), password).await? {
            Some((link, accepted)) => {
                link.close(b"host added");
                accepted
            }
            None => {
                let (_, r, accepted) = self.relay_hello(&relay, &key, &host, &Op::Ping, password).await?;
                if r["ok"] != true {
                    bail!(error_of(&r));
                }
                accepted
            }
        };
        host.name = Some(accepted.name).filter(|n| !n.is_empty()).unwrap_or(id);
        host.fp = Some(accepted.fp);
        self.save_host(host)
    }

    /// One relayed stream to `host`: end-to-end TLS, hello (with `password`, when given) and `op` in one
    /// flight, then A's welcome. Returns the stream positioned after the reply to `op`, which is read too.
    async fn relay_hello(
        &self,
        relay: &RelayConn,
        key: &Key,
        host: &Host,
        op: &Op,
        password: Option<&str>,
    ) -> Result<(Pipe, Value, Accepted)> {
        // Held after two `unknown id`s: what asks by itself sends the relay no stream for the host either.
        if self.relay_held(&host.id) {
            return Err(SaidBefore.into());
        }
        let since = self.generation(&host.id);
        let known = self.hosts.get(&host.id).map_or(host.fp, |h| h.fp);
        let stream = relay.relay_to_at(&host.id, rapp_conn::dial::priority_of(op)).await?;
        // The relay's refusal (`offline`, `unknown id`, ...) comes back as the failure of this first read.
        let identity = self.at_home().1;
        let tls = tokio::time::timeout(REPLY_WAIT, e2e_connect(stream, &identity));
        let tls = tls.await.map_err(|_| anyhow!("no reply")).and_then(|r| r.map_err(relay_failure));
        match &tls {
            // A handshake with the host: the relay found it.
            Ok(_) => self.relay_said(&host.id, None),
            Err(e) => self.relay_said(&host.id, Some(e)),
        }
        let (mut pipe, facts) = tls?;
        send_hello_with(&mut pipe, &facts, &Me { id: &rapp_conn::settings::own_id(&self.at_home().0), name: &self.name(), key: Some(key) }, password).await?;
        write_json(&mut pipe, op).await?;
        let wait = async {
            let accepted = read_welcome(&mut pipe, &facts, Some(key), &host.id, known.as_ref()).await?;
            let r = read_json_max(&mut pipe, reply_limit(op)).await?;
            anyhow::Ok((r, accepted))
        };
        let welcomed = tokio::time::timeout(reply_wait(op), wait).await.map_err(|_| NoReply.into()).and_then(|r| r);
        if let Err(e) = &welcomed {
            self.heard(&host.id, since, Some(e));
        }
        let (r, accepted) = welcomed?;
        self.heard(&host.id, since, None);
        self.remember_fp(host, &accepted).await;
        Ok((pipe, r, accepted))
    }

    /// `id`'s login generation: a hello takes it at its start, for `heard`.
    fn generation(&self, id: &str) -> u64 {
        self.refusals.lock().unwrap().generation(id)
    }

    /// What a hello to `id`, started at generation `since`, came to: a welcome (`None`) clears the
    /// host's 「需要密码」; A asking for its password (`password required`, `bad password`) sets it,
    /// unless a login got in after the hello started. Other failures say nothing about the password
    /// and leave it as it was. A change is reported by presence at once.
    fn heard(&self, id: &str, since: u64, refused: Option<&anyhow::Error>) {
        let changed = {
            let mut r = self.refusals.lock().unwrap();
            match refused {
                None => r.heard(id, since, None),
                Some(_) if beside() => false,
                Some(e) if wants_password(e) => r.heard(id, since, Some(&e.to_string())),
                Some(_) => false,
            }
        };
        if changed {
            self.presence_now(id);
        }
    }

    /// A closed `id`'s direct connection because its password changed (seen on a stream on it): the
    /// host needs its password, `password changed`, reported by presence at once.
    pub(crate) fn kicked(&self, id: &str) {
        if self.hosts.get(id).is_none() {
            return;
        }
        if self.refusals.lock().unwrap().kicked(id, rapp_conn::PASSWORD_CHANGED) {
            self.presence_now(id);
        }
    }

    /// A watch's stream to `id` that went `path` ended with `e`. A direct connection A closed for a
    /// password change is `kicked`; a relayed stream that ended says nothing (A just cuts those), so A
    /// is asked once (`recheck`).
    pub(crate) fn stream_ended(self: &Arc<Self>, id: &str, path: &str, e: &anyhow::Error) {
        if kicked(e) {
            self.kicked(id);
        } else if path == "relay" {
            self.recheck(id);
        }
    }

    /// One relayed `ping` hello to `id` now, so a password change on A that cut the stream is heard
    /// (`heard`) without waiting for the next request. At most one per host per `RECHECK_GAP`, none
    /// while the app is in the background; a welcome or any other failure changes nothing.
    pub(crate) fn recheck(self: &Arc<Self>, id: &str) {
        // A folded device's sessions end because it was folded: it is not asked after them.
        if self.paused() || self.folded(id) {
            return;
        }
        let Some(host) = self.hosts.get(id) else { return };
        {
            let now = Instant::now();
            let mut last = self.rechecked.lock().unwrap();
            if last.get(id).is_some_and(|t| now.duration_since(*t) < RECHECK_GAP) {
                return;
            }
            last.insert(id.to_string(), now);
        }
        let hub = self.clone();
        tokio::spawn(async move {
            let ask = async {
                let Some((relay, key)) = hub.relay().await? else { return Ok(()) };
                hub.relay_hello(&relay, &key, &host, &Op::Ping, legacy_password(&host)).await.map(drop)
            };
            let _ = tokio::time::timeout(RECHECK_GAP, QUIET.scope(true, hub.unless_quiet(ask))).await;
        });
    }

    /// `login_host`: a hello with the password the user typed to a saved host, on its saved LAN
    /// addresses first and then through the relay (a host forced onto the relay: the relay only). A
    /// welcome lets presence probe it again and drops the cached link, so the next request connects anew.
    pub(crate) async fn login_host(&self, id: &str, password: &str) -> Result<Value> {
        self.unless_away(self.login_host_now(id, password)).await
    }

    async fn login_host_now(&self, id: &str, password: &str) -> Result<Value> {
        let host = self.host(id)?;
        let key = rapp_conn::settings::load(&self.at_home().0).key.map(Arc::new);
        let on_lan = match host.forced_relay() {
            true => None,
            false => self.first_v2(&host, &dial_order(&host.lan), key, Some(password)).await?,
        };
        match on_lan {
            Some((link, _)) => link.close(b"logged in"),
            None => {
                let Some((relay, key)) = self.relay().await? else { return Err(unreached(&host, None, false)) };
                let (_, r, _) = self.relay_hello(&relay, &key, &host, &Op::Ping, Some(password)).await?;
                if r["ok"] != true {
                    bail!(error_of(&r));
                }
            }
        }
        // Hellos sent before this one no longer count: their refusal cannot come back. Bumped before
        // `probe_halt` is lifted, so a probe in between cannot halt the host again with an old answer.
        self.refusals.lock().unwrap().logged_in(id);
        self.probe_halt.lock().unwrap().remove(id);
        self.uncache(id);
        // Presence says it is back now, not at its next round.
        self.presence_now(id);
        Ok(json!({"event":"logged_in","id":id,"name":host.name}))
    }

    fn save_host(&self, host: Host) -> Result<Value> {
        let ev = json!({"event":"host_added","id":host.id,"name":host.name});
        self.hosts.upsert(host.clone())?;
        self.forget(&host.id);
        // Added again: the relay is asked about it afresh.
        self.relay_misses.lock().unwrap().forget(&host.id);
        // Added: A let this device in, whatever it asked before, or a hello sent before.
        if self.refusals.lock().unwrap().logged_in(&host.id) {
            self.presence_now(&host.id);
        }
        Ok(ev)
    }

    async fn send_on(&self, host: &Host, link: &Link, op: &Op) -> Result<(Pipe, Value)> {
        match link {
            Link::Quic { conn, .. } => exchange(conn, &[op]).await,
            Link::Relay => {
                let relay = tokio::time::timeout(RELAY_WAIT, self.relay())
                    .await
                    .unwrap_or_else(|_| Err(self.relay_timed_out()))?;
                let Some((relay, key)) = relay else { bail!("relay not set: add the host as id@ip") };
                let (pipe, r, _) = self.relay_hello(&relay, &key, host, op, legacy_password(host)).await?;
                Ok((pipe, r))
            }
        }
    }

    /// Dials `addr` over `rapp/1` and authenticates; the connection is closed on refusal.
    /// Returns the auth reply too (password auth names the host: `id`, `name`).
    pub async fn dial(&self, addr: &str, wait: Duration, auth: &Op) -> Result<(Connection, Value)> {
        let addr: SocketAddr = addr.parse().with_context(|| format!("bad address {addr}"))?;
        let addr = if self.dual_stack { rapp_net::quic::mapped(addr) } else { addr };
        let conn = connect(&self.ep, addr, ALPN_PEER, wait).await?;
        let (_, r) = exchange(&conn, &[auth]).await?;
        if r["ok"] != true {
            conn.close(0u32.into(), b"auth refused");
            bail!("{addr}: {}", error_of(&r));
        }
        Ok((conn, r))
    }

    /// One `route` line per path attempt (spec §4.4): `result` is "ok" or why it failed. What asks by itself (a probe,
    /// what follows an open document) writes only a failure that may get this device locked out at the relay
    /// (`unknown id`, `locked…`), at most one line per host in 10 minutes, marked `probe` (security patrol spec §7.3).
    fn route(&self, id: &str, path: &str, addr: Option<&str>, result: Result<(), String>) {
        let mut v = json!({"id": id, "path": path});
        if let Some(a) = addr {
            v["addr"] = a.into();
        }
        if quiet() || beside() {
            let writes = matches!(&result, Err(why) if crate::misses::probe_writes(why));
            if !writes || !self.probe_routes.lock().unwrap().due(id, Instant::now()) {
                return;
            }
            v["probe"] = true.into();
        }
        let lvl = if result.is_ok() { Lvl::Info } else { Lvl::Warn };
        v["result"] = result.err().unwrap_or_else(|| "ok".into()).into();
        self.log.event(lvl, "route", v);
    }

    async fn first_lan(&self, id: &str, lan: &[String], auth: &Op) -> Option<Connection> {
        for a in dial_order(lan) {
            match self.dial(a, LAN_WAIT, auth).await {
                Ok((c, r)) if r["id"] == id => {
                    self.route(id, "lan", Some(a), Ok(()));
                    return Some(c);
                }
                Ok((c, r)) => {
                    // Someone else's service (e.g. B's own, from a relay-era loopback entry): not this host.
                    c.close(0u32.into(), b"wrong host");
                    let why = format!("is ID {}, not {id}", r["id"].as_str().unwrap_or("?"));
                    self.route(id, "lan", Some(a), Err(why));
                }
                Err(e) => {
                    self.route(id, "lan", Some(a), Err(format!("{e:#}")));
                    // A refused the saved password and logged `auth_fail`: a probe must not repeat that.
                    if quiet() && e.to_string().ends_with(": bad password") {
                        self.probe_halt.lock().unwrap().insert(id.to_string());
                        break;
                    }
                }
            }
        }
        None
    }

    /// Puts `link` in the cache as the way to `id` when `cacheable` and when `fits` the link cached now,
    /// and schedules its LAN tries. False: nothing changed.
    fn put_link(&self, id: &str, link: Link, fits: impl FnOnce(Option<&Link>) -> bool) -> bool {
        let mut links = self.links.lock().unwrap();
        if self.hushed() {
            // Opened as the hub was hushed: nothing stays connected in the background.
            link.close(b"background");
            return false;
        }
        // A folded device keeps no link: what the GUI asked of it is answered and the link goes with the asker.
        if self.folded(id) || !cacheable(self.hosts.get(id).as_ref(), link.path()) || !fits(links.get(id)) {
            return false;
        }
        self.schedule.lock().unwrap().linked(id, link.path(), Instant::now());
        links.insert(id.to_string(), link);
        true
    }

    /// Caches `link` as the way to `id` and announces it with a `path` event. A host removed meanwhile
    /// gets neither, nor a host forced onto the relay meanwhile a link that is not the relay: the link
    /// is dropped from here (not closed; a caller may still be using it).
    pub(crate) async fn cache_link(&self, id: &str, link: Link) {
        let path = link.path();
        if self.put_link(id, link, |_| true) {
            self.emit(json!({"event":"path","id":id,"path":path}), &None).await;
        }
    }

    /// The LAN upgrade's swap: `new` replaces `old` (left open) only while `old` is still the cached
    /// link and `home` still the home; then it is announced like any cached link. False: nothing changed.
    pub(crate) async fn swap_link(&self, id: &str, old: &Link, new: Link, home: &Path) -> bool {
        let path = new.path();
        let fits = |cached: Option<&Link>| cached.is_some_and(|c| c.same(old)) && self.at_home().0 == home;
        if !self.put_link(id, new, fits) {
            return false;
        }
        self.emit(json!({"event":"path","id":id,"path":path}), &None).await;
        true
    }

    /// `host` on its LAN: the saved addresses and those it last reported to the relay, private ones
    /// only, tried quietly over `rapp/2`. A link only when the host answered as itself, with the
    /// fingerprint stored for it; `None` when no private address is known or none answered so.
    pub(crate) async fn try_lan(&self, host: &Host) -> Result<Option<Link>> {
        self.unless_quiet(self.try_lan_now(host)).await
    }

    async fn try_lan_now(&self, host: &Host) -> Result<Option<Link>> {
        let mut lan = host.lan.clone();
        for a in self.relay_lan.lock().unwrap().get(&host.id).into_iter().flatten() {
            if !lan.contains(a) {
                lan.push(a.clone());
            }
        }
        let private = |a: &&String| a.parse::<SocketAddr>().is_ok_and(|s| is_private(s.ip()));
        let addrs: Vec<&String> = dial_order(&lan).into_iter().filter(private).collect();
        if addrs.is_empty() {
            return Ok(None);
        }
        let key = rapp_conn::settings::load(&self.at_home().0).key.map(Arc::new);
        match QUIET.scope(true, self.first_v2(host, &addrs, key, legacy_password(host))).await? {
            Some((link, accepted)) if link.path() == "lan" && host.fp == Some(accepted.fp) => Ok(Some(link)),
            Some((link, _)) => {
                link.close(b"not this host");
                Ok(None)
            }
            None => Ok(None),
        }
    }

    /// Takes the link to `id` out of the cache without closing it: sessions on it keep running (quinn
    /// closes the connection when its last stream ends), and the next request connects anew.
    pub(crate) fn uncache(&self, id: &str) {
        self.links.lock().unwrap().remove(id);
    }

    /// Tries `id`'s LAN at once, even when a failed move held it off.
    pub(crate) fn upgrade_now(&self, id: &str) {
        self.schedule.lock().unwrap().now_for(id, Instant::now());
    }

    pub fn forget(&self, id: &str) {
        self.probe_halt.lock().unwrap().remove(id);
        self.schedule.lock().unwrap().forget(id);
        if let Some(link) = self.links.lock().unwrap().remove(id) {
            link.close(b"forgotten");
        }
    }

    /// `forget` after `op` failed on `link`. By then another link may be cached, with sessions on it: one `aside` leaves
    /// that alone.
    fn forget_after(&self, id: &str, link: &Link, op: &Op) {
        if !aside(op) {
            return self.forget(id);
        }
        let mut links = self.links.lock().unwrap();
        if links.get(id).is_some_and(|l| l.same(link)) {
            links.remove(id);
            self.schedule.lock().unwrap().forget(id);
        }
    }

    /// Whether `host` is there, for presence. A host reached through the relay is looked up with the
    /// relay's `connect` (ok means online); no stream is opened through the relay. A host whose A
    /// asked for its password is not asked again: the answer stands until a hello gets in
    /// (`login_host`, or the user's own request), and the relay's lookup would only say it is there.
    pub async fn probe(&self, host: &Host) -> Result<()> {
        self.unless_quiet(self.probe_now(host)).await
    }

    async fn probe_now(&self, host: &Host) -> Result<()> {
        if let Some(e) = self.refusals.lock().unwrap().get(&host.id).cloned() {
            return Err(anyhow!(e));
        }
        let cached = self.links.lock().unwrap().get(&host.id).cloned();
        if matches!(cached, Some(Link::Relay)) {
            let looked_up = match self.relay().await {
                Ok(Some((relay, _))) => self.relay_connect(&relay, &host.id).await.map(drop),
                Ok(None) => Err(anyhow!("relay not set: add the host as id@ip")),
                Err(e) => Err(e),
            };
            if looked_up.as_ref().is_err_and(|e| !is_background(e)) {
                // Offline now; the next probe finds the way again (LAN may be back).
                self.forget(&host.id);
            }
            return looked_up;
        }
        match self.request(host, &Op::Ping).await {
            Err(e) if e.downcast_ref::<Relayed>().is_some() => Ok(()),
            r => r.map(drop),
        }
    }

    /// Sends `op` to `host` and returns the open stream, the ok reply and the path used. Refused while
    /// the app is quiet in the background (`pause`), and given up once the hub is hushed.
    pub async fn request(&self, host: &Host, op: &Op) -> Result<(Pipe, Value, &'static str)> {
        self.unless_away(self.request_now(host, op)).await
    }

    async fn request_now(&self, host: &Host, op: &Op) -> Result<(Pipe, Value, &'static str)> {
        if !quiet() && !beside() {
            // The user is acting on this host: presence may try it again.
            self.probe_halt.lock().unwrap().remove(&host.id);
        }
        let cached = {
            let mut links = self.links.lock().unwrap();
            if host.forced_relay() && links.get(&host.id).is_some_and(|l| !matches!(l, Link::Relay)) {
                // Cached before the host was forced: uncached, not closed (sessions on it keep it).
                links.remove(&host.id);
            }
            links.get(&host.id).cloned()
        };
        // A cached connection already closed is passed over: nothing goes out on it, so even an `op` that is not
        // repeatable may go out on a new one.
        if let Some(link) = cached.filter(|l| !l.closed()) {
            match self.send_on(host, &link, op).await {
                // A reply too long is that one reply's fault; the link is fine, so keep it and do not retry. The same for
                // what the app asks by itself.
                Err(e) if link_kept(&e) || spares(op, &link, &e) => return Err(e),
                // The relay was just dialed and did not answer: a forced host has no other way to go.
                Err(e) if host.forced_relay() && is_relay_unreachable(&e) => {
                    self.forget_after(&host.id, &link, op);
                    return Err(e);
                }
                // It may have reached the host: it is not sent again, and a connection still up keeps its sessions.
                Err(e) if !repeatable(op) => {
                    self.forget_if_dead(&host.id, &link, op);
                    return Err(e);
                }
                Err(e) if quiet() || beside() => drop(e),
                Err(e) => self.log.msg(Lvl::Warn, format_args!("{} via {}: {e:#}; reconnecting", host.id, link.path())),
                Ok(x) => return finish(x, link.path()),
            }
            self.forget_after(&host.id, &link, op);
        }
        let link = self.establish(host).await?;
        // A host removed while this was in flight does not come back through the cache.
        self.cache_link(&host.id, link.clone()).await;
        if quiet() && matches!(link, Link::Relay) {
            // A probe asks the relay (`probe`), it does not open a stream through it.
            return Err(Relayed.into());
        }
        match self.send_on(host, &link, op).await {
            Ok(x) => finish(x, link.path()),
            Err(e) => {
                if !link_kept(&e) && !spares(op, &link, &e) {
                    self.forget_if_dead(&host.id, &link, op);
                }
                Err(e)
            }
        }
    }

    /// After `op` failed on `link`: the link is dropped, unless `op` is not repeatable and the link is still up (a
    /// slow answer is no sign of a dead link, and dropping it would end every session on it).
    fn forget_if_dead(&self, id: &str, link: &Link, op: &Op) {
        if must_forget(repeatable(op), link.closed()) {
            self.forget_after(id, link, op);
        }
    }
}

/// What the relay said, from the io error `e2e_connect` fails with when the relay refused the stream.
fn relay_failure(e: anyhow::Error) -> anyhow::Error {
    match e.chain().find_map(|c| c.downcast_ref::<std::io::Error>()) {
        Some(io) => anyhow!(io.to_string()),
        None => e,
    }
}

fn finish((s, r): (Pipe, Value), path: &'static str) -> Result<(Pipe, Value, &'static str)> {
    accepted(r).map(|r| (s, r, path))
}

/// A device's reply: itself when `ok`, else a `Refused`.
pub(crate) fn accepted(r: Value) -> Result<Value> {
    match r["ok"] == true {
        true => Ok(r),
        false => Err(Refused::of(r).into()),
    }
}

/// The device answered and refused: its error, which is what this shows, and the whole reply (a restore that stopped
/// part way still names the terminals it opened).
#[derive(Debug)]
pub(crate) struct Refused {
    pub error: String,
    pub reply: Value,
}

impl Refused {
    fn of(reply: Value) -> Refused {
        Refused { error: error_of(&reply), reply }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.error)
    }
}

impl std::error::Error for Refused {}

/// Whether a link a request failed on is dropped: always after a repeatable one (the next try dials afresh), and
/// after any other only when the connection is closed.
fn must_forget(repeatable: bool, closed: bool) -> bool {
    repeatable || closed
}

#[cfg(test)]
mod tests {
    use super::{answer_stands, background_ask, cacheable, finish, dial_order, is_refusal, must_forget, probe_asks_relay, repeatable, Ask, ID_GONE, UNKNOWN_ID};
    use super::{reply_wait, unreached};
    use super::{OPEN_TERM_WAIT, REPLY_WAIT, RESUME_TERM_WAIT, RES_LINK_WAIT, RES_OPEN_WAIT};
    use rapp_net::msg::Op;
    use super::{link_kept, reply_limit, spares, Link};
    use rapp_net::line::{LineTooLong, FILES_LINE, HISTORY_LINE, MAX_LINE, PROFILE_LINE};

    /// One tap on 新建 opened two windows: the hub sent `open_term` again on a new link after a slow answer.
    #[test]
    fn reply_term_is_not_repeatable() {
        // A second one would type the answer twice.
        assert!(!repeatable(&Op::ReplyTerm { term: "term:pty:k".into(), seq: None, text: Some("y".into()), enter: true, keys: vec![] }));
    }

    #[test]
    fn opening_and_ending_a_terminal_are_never_sent_twice() {
        assert!(!repeatable(&Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None }));
        assert!(!repeatable(&Op::EndTerm { term: "term:pty:k".into() }));
        assert!(!repeatable(&Op::RestoreTerms { keys: vec![], app: None }));
        assert!(repeatable(&Op::ForgetTerms { keys: vec!["k".into()] }));
        assert!(repeatable(&Op::ResOpen { term: "term:pty:k".into(), path: "/a".into() }));
        // Marked, or taken off by a person, a second time: as it is already.
        assert!(repeatable(&Op::RiskTerm { term: "term:pty:k".into(), off: true, via: Some("app".into()) }));
        assert!(repeatable(&Op::ListTerms));
        assert!(repeatable(&Op::Ping));
    }

    /// Resource diag: a second `start` opens a second terminal, a second `apply` records a failure; reading is harmless.
    #[test]
    fn diag_starts_and_applies_go_once() {
        let diag = |act: &str| Op::Diag { act: act.into(), run: None, plan: None, sig: None, tool: None, text: None, via: None };
        assert!(!repeatable(&diag("start")));
        assert!(!repeatable(&diag("apply")));
        assert!(repeatable(&diag("show")));
        assert!(repeatable(&diag("log")));
        assert_eq!(reply_wait(&diag("start")), super::DIAG_START_WAIT);
        assert_eq!(reply_wait(&diag("show")), super::REPLY_WAIT);
        assert_eq!(reply_limit(&diag("log")), HISTORY_LINE);
    }

    /// Each relayed request has a stream of its own: only a late reply is no reason to look for another way.
    #[test]
    fn a_late_list_is_not_asked_for_again_through_the_relay() {
        let (late, lost) = (super::NoReply.into(), anyhow::anyhow!("offline"));
        assert_eq!(anyhow::Error::to_string(&late), "no reply");
        let get = Op::ResGet { term: "t".into(), path: "/a".into(), offset: 0, ui: true };
        let put = Op::ResPut { term: "t".into(), name: "a".into(), size: 1, offset: 0, mtime: 0, again: false };
        let open = Op::ResOpen { term: "t".into(), path: "/a".into() };
        let preview = Op::ResPreview { term: "t".into(), path: "/a.png".into(), offset: 0, ui: true };
        assert!(super::aside(&preview) && repeatable(&preview));
        let dir = Op::ResDir { term: "t".into(), path: "/a".into() };
        let find = Op::ResFind { term: "t".into(), path: "a.md".into() };
        assert!(super::aside(&find) && repeatable(&find));
        for op in [Op::ResList { term: "t".into(), dirs: false }, dir, find, get, put, open, preview] {
            assert!(spares(&op, &Link::Relay, &late) && !spares(&op, &Link::Relay, &lost), "{op:?}");
        }
        assert!(!spares(&Op::ListApps, &Link::Relay, &late));
    }

    /// The app asks for canvas files by itself, beside the session the person is in: a failed one ends no link.
    #[test]
    fn canvas_requests_are_aside() {
        let (late, lost) = (super::NoReply.into(), anyhow::anyhow!("offline"));
        let (p, f) = (String::from("p"), String::from("canvas/a.canvas"));
        for op in [
            Op::CanvasList { project: p.clone() },
            Op::CanvasFiles { project: p.clone(), file: f.clone(), digest: None },
            Op::ProjectFile { project: p.clone(), path: "docs/a.md".into() },
            Op::CanvasPlace { project: p, file: f, node: "c1".into(), x: 0, y: 0, width: 960, height: 320 },
        ] {
            assert!(super::aside(&op), "{op:?}");
            assert!(spares(&op, &Link::Relay, &late) && !spares(&op, &Link::Relay, &lost), "{op:?}");
        }
    }

    /// A slow `open_term` keeps the link and the sessions on it; a closed link is dropped either way.
    #[test]
    fn a_link_is_kept_after_a_slow_open_term() {
        assert!(!must_forget(false, false));
        assert!(must_forget(false, true));
        assert!(must_forget(true, false));
    }

    #[test]
    fn restore_terms_is_not_repeatable_and_waits_per_key() {
        let r = |n: usize| Op::RestoreTerms { keys: vec!["k".into(); n], app: None };
        assert!(!repeatable(&r(1)));
        assert!(repeatable(&Op::ForgetTerms { keys: vec![] }));
        assert_eq!(reply_wait(&r(0)), OPEN_TERM_WAIT);
        assert_eq!(reply_wait(&r(3)), OPEN_TERM_WAIT * 3);
        assert_eq!(reply_wait(&Op::ForgetTerms { keys: vec!["k".into(); 3] }), REPLY_WAIT);
    }

    /// Putting away and taking up again change the terminal; the inventory only reads.
    #[test]
    fn park_and_resume_are_not_repeatable() {
        assert!(!repeatable(&Op::ParkTerm { term: "term:pty:k".into(), force: false }));
        assert!(!repeatable(&Op::ResumeTerm { term: "k".into(), app: None }));
        // Only a clean that only looks is sent again (term-clean spec §7.2).
        assert!(repeatable(&Op::CleanTerms { dry: true, terms: vec![], keys: vec![] }));
        assert!(!repeatable(&Op::CleanTerms { dry: false, terms: vec!["term:pty:k".into()], keys: vec![] }));
        assert!(!repeatable(&Op::CleanUndo { keys: vec!["k".into()], app: None }));
        assert!(reply_wait(&Op::CleanUndo { keys: vec!["k".into(); 3], app: None }) >= RESUME_TERM_WAIT);
        assert!(repeatable(&Op::EndedTerms { parked: false, from: 0 }));
        assert!(repeatable(&Op::TermRecord { term: "k".into(), from: 0, tail: None }));
        assert_eq!(reply_wait(&Op::ResumeTerm { term: "k".into(), app: None }), RESUME_TERM_WAIT);
        assert_eq!(reply_wait(&Op::ParkTerm { term: "k".into(), force: false }), REPLY_WAIT);
    }

    /// The host's service waits 45 s for its terminal worker to resume one: B waits longer than that for `resume_term`.
    #[test]
    fn resume_term_outwaits_the_hosts_own_wait() {
        assert!(reply_wait(&Op::ResumeTerm { term: "k".into(), app: Some("Terminal".into()) }) > std::time::Duration::from_secs(45));
    }

    /// The host's service waits 30 s for its terminal worker: B waits longer than that for `open_term`.
    #[test]
    fn open_term_outwaits_the_hosts_own_wait() {
        assert!(reply_wait(&Op::OpenTerm { shell: None, from: None, app: "Terminal".into(), label_from: None }) > std::time::Duration::from_secs(30));
        assert_eq!(reply_wait(&Op::OpenTerm { shell: None, from: None, app: "x".into(), label_from: None }), OPEN_TERM_WAIT);
        assert_eq!(reply_wait(&Op::ListTerms), REPLY_WAIT);
    }

    /// 重新上岗 from the phone: the device answers `host_act` within 52 s (50 s for its Host, 2 s margin), and a slow answer
    /// must neither end the link with its sessions nor go out again (a second apply runs a second round, a second
    /// restart ends the terminal the first one opened).
    #[test]
    fn host_act_outwaits_the_devices_own_wait_and_goes_out_once() {
        for act in ["apply", "onboard", "restart"] {
            let op = Op::HostAct { act: act.into(), parts: Some(vec!["patrol".into()]) };
            assert!(reply_wait(&op) >= std::time::Duration::from_secs(60), "{act}");
            assert!(!repeatable(&op), "{act}");
            assert!(!must_forget(repeatable(&op), false), "{act}: a link still up stays");
        }
    }

    #[test]
    fn opening_a_file_there_waits_for_its_app() {
        assert_eq!(reply_wait(&Op::ResOpen { term: "t".into(), path: "/a".into() }), RES_OPEN_WAIT);
        let link = Op::ResLink { term: "t".into(), path: "/a".into(), base: "b".into(), key: rapp_net::msg::Secret("k".into()), days: 30 };
        assert_eq!(reply_wait(&link), RES_LINK_WAIT);
        assert!(!repeatable(&link));
        assert!(super::aside(&link));
    }
    use crate::hosts::Host;
    use anyhow::anyhow;

    fn host(password: &str, lan: &[&str]) -> Host {
        let lan = lan.iter().map(|a| a.to_string()).collect();
        Host { id: "100000001".into(), name: "n".into(), password: password.into(), lan, fp: None, route: None, os: None }
    }

    /// An old peer's `{"ok":false,"error":"unknown op"}` reaches the GUI as the text `unknown op`.
    #[test]
    fn unknown_op_reply_becomes_its_error_text() {
        let r = serde_json::json!({"ok":false,"error":"unknown op"});
        let e = finish((Box::new(tokio::io::duplex(8).0), r), "lan").err().unwrap();
        assert_eq!(e.to_string(), "unknown op");
    }

    /// An automatic connect that ends after the host was forced (or removed) is not cached.
    #[test]
    fn forced_hosts_cache_only_the_relay() {
        let auto = host("", &["192.168.1.5:22028"]);
        let forced = Host { route: Some("relay".into()), ..auto.clone() };
        for path in ["lan", "direct", "relay"] {
            assert!(cacheable(Some(&auto), path), "{path}");
            assert!(!cacheable(None, path), "{path}");
        }
        assert!(cacheable(Some(&forced), "relay"));
        assert!(!cacheable(Some(&forced), "lan"));
        assert!(!cacheable(Some(&forced), "direct"));
    }

    /// Security patrol spec §7.3: the relay not knowing the ID is said as such, saved LAN addresses or not.
    #[test]
    fn unknown_id_of_a_lan_host_reads_unknown_id() {
        let lan = host("", &["192.168.1.5:22028"]);
        let bare = host("", &[]);
        let says = |h: &Host, e: Option<&str>| unreached(h, e.map(|e| anyhow!(e.to_string())), false).to_string();
        assert_eq!(UNKNOWN_ID, "unknown id: the relay doesn't know this ID");
        assert_eq!(says(&lan, Some("unknown id")), UNKNOWN_ID);
        assert!(says(&lan, Some("unknown id")).starts_with("unknown id"));
        assert_eq!(unreached(&lan, Some(super::SaidBefore.into()), false).to_string(), UNKNOWN_ID, "an answer that stands");
        // Only when the relay knew the ID earlier in this run is it said to be gone.
        assert_eq!(unreached(&lan, Some(anyhow!("unknown id")), true).to_string(), ID_GONE);
        assert_eq!(unreached(&bare, Some(super::SaidBefore.into()), true).to_string(), ID_GONE);
        assert!(ID_GONE.starts_with("unknown id"));
        assert_eq!(unreached(&lan, Some(anyhow!("offline")), true).to_string(), "offline", "not an unknown id");
        assert_eq!(says(&lan, None), "offline: no LAN address answered");
        assert_eq!(says(&lan, Some("relay unreachable: timed out")), "relay unreachable: timed out");
        assert_eq!(says(&bare, Some("unknown id")), UNKNOWN_ID);
        assert_eq!(says(&bare, Some("offline")), "offline");
        assert_eq!(says(&bare, None), "no address: add the host again as id@ip");
    }

    #[test]
    fn probes_ask_the_relay_only_about_hosts_it_may_know() {
        let old = host("pw", &["192.168.1.5:22028"]);
        assert!(!probe_asks_relay(&old, None), "a password host on the LAN");
        assert!(probe_asks_relay(&old, Some(true)), "found through the relay in this run");
        assert!(probe_asks_relay(&host("pw", &[]), None), "no address: only the relay can find it");
        assert!(probe_asks_relay(&host("", &["192.168.1.5:22028"]), None), "added over rapp/2");
        assert!(!probe_asks_relay(&host("", &[]), Some(false)), "the relay said unknown id");
    }

    /// What asks by itself: a host the relay said `unknown id` of, or one held after two of those, gets the relay's
    /// answer without asking; a held host is not asked even when the relay found it earlier in this run.
    #[test]
    fn what_asks_by_itself_leaves_a_held_host_alone() {
        let lan = host("", &["192.168.1.5:22028"]);
        let old = host("pw", &["192.168.1.5:22028"]);
        for beside in [false, true] {
            assert_eq!(background_ask(&lan, None, false, beside), Ask::Yes, "beside {beside}");
            assert_eq!(background_ask(&lan, Some(false), false, beside), Ask::Said, "beside {beside}");
            assert_eq!(background_ask(&lan, None, true, beside), Ask::Said, "beside {beside}");
            assert_eq!(background_ask(&lan, Some(true), true, beside), Ask::Said, "beside {beside}");
        }
        assert_eq!(background_ask(&old, None, false, false), Ask::No, "a probe: a password host on the LAN");
        assert_eq!(background_ask(&old, None, false, true), Ask::Yes, "what follows a document asks");
    }

    #[test]
    fn only_definite_refusals_halt_probes() {
        assert!(is_refusal(&anyhow!("not trusted")));
        assert!(is_refusal(&anyhow!("host key mismatch")));
        assert!(is_refusal(&anyhow!("password required")));
        assert!(is_refusal(&anyhow!("bad password")));
        for transient in ["no reply", "stream closed", "stream closed mid-line", "connection lost", "unknown op"] {
            assert!(!is_refusal(&anyhow!(transient)), "{transient}");
        }
    }

    #[test]
    fn a_password_refusal_stands_even_for_a_legacy_host() {
        for e in ["password required", "bad password", "not trusted", "no reply"] {
            assert!(answer_stands(true, &anyhow!(e)), "settled: {e}");
        }
        assert!(answer_stands(false, &anyhow!("password required")));
        assert!(answer_stands(false, &anyhow!("bad password")));
        for e in ["not trusted", "host key mismatch", "no reply", "connection lost"] {
            assert!(!answer_stands(false, &anyhow!(e)), "a legacy host may still take rapp/1: {e}");
        }
    }

    fn order(l: &[&str]) -> Vec<String> {
        let l: Vec<String> = l.iter().map(|s| s.to_string()).collect();
        dial_order(&l).into_iter().cloned().collect()
    }

    #[test]
    fn loopback_is_skipped_only_when_a_real_address_exists() {
        assert_eq!(
            order(&["192.168.1.5:22028", "10.0.0.2:22028", "127.0.0.1:22028"]),
            ["192.168.1.5:22028", "10.0.0.2:22028"]
        );
        assert_eq!(order(&["[::1]:22028", "192.168.1.5:22028"]), ["192.168.1.5:22028"]);
        assert_eq!(order(&["127.0.0.1:22028"]), ["127.0.0.1:22028"]);
        assert_eq!(order(&["127.0.0.1:1", "127.0.0.2:2"]), ["127.0.0.1:1", "127.0.0.2:2"]);
    }

    #[test]
    fn reply_limit_widens_only_the_load_history() {
        assert_eq!(reply_limit(&Op::WatchLoad), HISTORY_LINE);
        assert_eq!(reply_limit(&Op::Load { history: true, top: false }), HISTORY_LINE);
        assert_eq!(reply_limit(&Op::Load { history: false, top: false }), MAX_LINE);
        assert_eq!(reply_limit(&Op::Ping), MAX_LINE);
        assert_eq!(reply_limit(&Op::HostProfile { avatar: None }), PROFILE_LINE);
        assert_eq!(reply_limit(&Op::ResDir { term: "t".into(), path: "/a".into() }), super::RES_DIR_LINE);
    }

    /// The canvas's files and one project file come back in one reply of up to 1 MiB (plan A18), and so may a long list
    /// of canvases; moving a container answers a digest.
    #[test]
    fn canvas_replies_may_be_long() {
        let files = Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: None };
        let file = Op::ProjectFile { project: "p".into(), path: "docs/a.md".into() };
        let list = Op::CanvasList { project: "p".into() };
        for op in [&files, &file, &list] {
            assert_eq!(reply_limit(op), FILES_LINE, "{op:?}");
        }
        let place = Op::CanvasPlace { project: "p".into(), file: "canvas/a.canvas".into(), node: "c1".into(), x: 0, y: 0, width: 1, height: 1 };
        assert_eq!(reply_limit(&place), MAX_LINE);
    }

    /// Notes, versions, conflicts and the list of documents may be long (live documents step 2, §13.1); what is asked to be
    /// written is answered in a word.
    #[test]
    fn some_doc_replies_may_be_long() {
        let (term, path) = (String::from("t"), String::from("/a.md"));
        let notes = Op::DocNotes { term: term.clone(), path: path.clone() };
        let log = Op::DocLog { term: term.clone(), path: path.clone(), v: 0 };
        let asks = Op::DocAsks { term: term.clone(), path: path.clone() };
        for op in [&notes, &log, &asks, &Op::DocList] {
            assert_eq!(reply_limit(op), FILES_LINE, "{op:?}");
        }
        let put = Op::DocPut { term, path, mid: "m".into(), base: String::new(), edit: Some(Default::default()), whole: None, exact: false, redo: None };
        assert_eq!(reply_limit(&put), MAX_LINE);
        for op in [&notes, &log, &asks, &Op::DocList, &put] {
            assert!(super::aside(op) && super::repeatable(op), "{op:?}");
        }
    }

    /// The requests of step 3 of live documents fail as those of step 2: the link stays, and they may go again.
    #[test]
    fn doc_requests_of_step_3_are_aside() {
        let (term, path) = (String::from("t"), String::from("/a.md"));
        let all = [
            Op::DocUp { term: term.clone(), path: path.clone(), up: "u".into(), at: 0, text: "x".into() },
            Op::DocHold { term: term.clone(), path: path.clone(), part: Default::default(), off: false },
            Op::DocFind { home: Default::default() },
            Op::DocTake { term: term.clone(), path: path.clone(), from: Default::default() },
            Op::DocMoved { term: term.clone(), path: path.clone(), to: None },
            Op::DocPut { term, path, mid: "m".into(), base: String::new(), edit: None, whole: Some(Default::default()), exact: true, redo: None },
        ];
        for op in &all {
            assert!(super::aside(op) && super::repeatable(op), "{op:?}");
            assert_eq!(reply_limit(op), MAX_LINE, "{op:?}");
        }
    }

    /// A reply past 64 KiB to `canvas_files` is read whole, where the same line to a `ping` is refused.
    #[tokio::test]
    async fn a_long_canvas_reply_gets_through() {
        use tokio::io::AsyncWriteExt;
        let text = "x".repeat(200 * 1024);
        let line = format!("{}\n", serde_json::json!({"ok": true, "digest": "ab", "bundle": {"source": {"path": "canvas/a.canvas", "text": text}}}));
        let files = Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: None };
        for (op, whole) in [(&files, true), (&Op::Ping, false)] {
            let (mut a, mut b) = tokio::io::duplex(1 << 21);
            a.write_all(line.as_bytes()).await.unwrap();
            let r = rapp_net::line::read_json_max(&mut b, reply_limit(op)).await;
            assert_eq!(r.is_ok(), whole, "{op:?}");
            if whole {
                assert_eq!(r.unwrap()["bundle"]["source"]["text"].as_str().unwrap().len(), 200 * 1024);
            }
        }
    }

    #[test]
    fn link_kept_only_for_a_too_long_line() {
        assert!(link_kept(&anyhow::Error::new(LineTooLong(MAX_LINE))));
        assert!(!link_kept(&anyhow::anyhow!("line longer than 65536 bytes"))); // same text does not count
        assert!(!link_kept(&anyhow::anyhow!("stream closed")));
    }
}
