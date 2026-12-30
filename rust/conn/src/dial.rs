//! Sending one request to another device: over a direct `rapp/2` connection when one is held or a
//! known LAN address answers, else through the relay: as a stream of the one channel kept for the
//! device (port-sharing 1b), or, to an older version that has no channels, one relayed stream per
//! request. The direct connection and the channel are kept per device ID and reused; the
//! connection to the relay is kept for the settings it was dialed with, and what the relay said
//! about a device for `FOUND_KEEP`.
//!
//! A smaller sibling of the hub's `link.rs` (same hello, same path rule), without its host list or
//! presence probes. Its LAN upgrade: while a device is reached on its channel, the LAN is tried again
//! in the background (`LAN_EVERY`, or at once after a hello from it came in on the LAN), and the
//! requests after one that welcomed us go there; the channel closes once what is on it has ended.

use std::collections::HashMap;
use std::future::Future;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::Poll;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Result};
use quinn::Connection;
use rapp_net::addr::{is_private, DEFAULT_PEER_PORT};
use rapp_net::line::{read_json, read_json_max, write_json, MAX_LINE};
use rapp_net::msg::Op;
use rapp_net::quic::bi;
use rapp_wire::tls::{device_client_config, ALPN_DEVICE, SNI};
use rapp_wire::{Fp, Identity, Key};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::mux::{Mux, MuxStream, Reader, Writer};
use crate::relay::{Found, RelayConn, RelaySaid, FORWARD_PRIORITY};
use crate::{e2e_connect, quic_facts, read_welcome, send_hello_guest, Accepted, Me, Pipe, Role};

/// How long one LAN address may take to connect and welcome us. The addresses of one list are
/// dialed at the same time, so this is also what a list of dead addresses costs.
pub const DIRECT_WAIT: Duration = Duration::from_secs(1);
/// How long the other device (or the relay) may take to answer.
pub const REPLY_WAIT: Duration = Duration::from_secs(20);
/// Longest reply to `res_list`: 500 items, each with a path of up to 1 KiB and its address, where every byte of the path
/// may take three.
pub const RES_LIST_LINE: usize = 4 << 20;
/// Longest reply to `term_cmd`: a screen with its history.
pub const TERM_CMD_LINE: usize = 8 << 20;
/// How long the reply to `term_cmd` may take: an `open` and a `resume` wait for the window. The other device
/// answers 4 s sooner, whatever comes of it.
const TERM_OPEN_WAIT: Duration = Duration::from_secs(100);
const TERM_CMD_WAIT: Duration = Duration::from_secs(25);
/// How long the reply to a `host_send` `term_cmd` may take: the Host component has 20 s to get to the line and 32 s to send
/// it (`host::send`).
const HOST_SEND_WAIT: Duration = Duration::from_secs(60);
/// How long the reply to `app_cmd` may take: on the other Mac a `send` may wait up to 90 s for the app's lock and then
/// ~35 s to work its window; a shorter wait would call a send that went out unsure. The command line asks again for a
/// longer `wait`.
const APP_CMD_WAIT: Duration = Duration::from_secs(180);
/// How long a document command of this computer on another one is waited for (`Op::DocBy`).
const DOC_BY_WAIT: Duration = Duration::from_secs(50);
/// How long the reply to `res_open` may take: the device has 15 s for its check, and 25 s for the app to start.
pub const RES_OPEN_WAIT: Duration = Duration::from_secs(45);
/// How long the reply to `host_act` may take: the device waits up to 50 s for its Host to come back after 重新上岗, and
/// answers then whatever came of it.
const HOST_ACT_WAIT: Duration = Duration::from_secs(60);
/// How long the reply to `res_link` may take: the device reads the file and sends it to the sharing service.
pub const RES_LINK_WAIT: Duration = Duration::from_secs(300);
/// At most this many LAN addresses are tried, from each list.
const MAX_LAN: usize = 3;
/// How long the relay's answer about a device (`connect`) serves the relayed requests that
/// follow. Every `connect` spends the device's per-minute budget on the relay, which remote
/// sessions share, and costs a round trip.
pub const FOUND_KEEP: Duration = Duration::from_secs(30);
/// How long a device that answered `mux` as an older version does is sent one relayed stream per
/// request, without trying a channel again.
pub const OLD_KEEP: Duration = Duration::from_secs(600);
/// How often the LAN of a device reached on its channel is tried again, in the background. Without
/// it a channel kept busy (forwards, the shares asked every minute) never idles out, and a device that
/// missed the LAN once stays on the relay for good.
pub const LAN_EVERY: Duration = Duration::from_secs(60);
/// How long the address a hello came from on the LAN (`lan_seen`) is kept as a place to try.
const SEEN_KEEP: Duration = Duration::from_secs(600);
/// The same address seen again within this is no new reason to try the LAN at once.
const SEEN_GAP: Duration = Duration::from_secs(10);

/// Where to find the other device and how to trust it.
pub struct Target<'a> {
    pub id: &'a str,
    /// LAN addresses already known (`hosts.json`); may be empty.
    pub lan: &'a [String],
    /// The fingerprint already known; None: the key vouches.
    pub known: Option<Fp>,
}

/// The settings a request goes out with, read fresh by the caller each time.
pub struct Via<'a> {
    /// The relay's address; None: LAN only.
    pub relay: Option<&'a str>,
    pub key: &'a Key,
}

pub struct Sent {
    pub pipe: Pipe,
    /// The other device's reply line (ok or not).
    pub reply: Value,
    /// "lan", "direct" or "relay".
    pub path: &'static str,
    pub fp: Fp,
}

/// Unreachable in every way that was tried; `to_string()` is "offline" or "unknown id".
#[derive(Debug)]
pub struct NotReached(pub &'static str);

impl std::fmt::Display for NotReached {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for NotReached {}

/// A request that goes out once (`Op::once`) was written, at least in part, and no reply came: the device may have done
/// it or not. `to_string()` is "unsure".
#[derive(Debug)]
pub struct MaybeSent;

impl std::fmt::Display for MaybeSent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("unsure")
    }
}

impl std::error::Error for MaybeSent {}

/// The last background try of a device's LAN (`lan_later`).
struct LanTry {
    at: Instant,
    running: bool,
}

/// Where a hello from a device came from on the LAN (`lan_seen`).
struct Seen {
    ip: IpAddr,
    at: Instant,
    /// Not yet the reason of a try.
    fresh: bool,
}

/// What dials a device on its own, apart from the `Outbound` (the background LAN tries).
#[derive(Clone)]
struct Dialer {
    ep: quinn::Endpoint,
    identity: Arc<Identity>,
    name: String,
    id: String,
}

/// A direct connection kept for a device, with what it was trusted by.
struct Link {
    conn: Connection,
    path: &'static str,
    fp: Fp,
    /// The key it was trusted with; in memory only, never logged.
    key_text: String,
}

/// The connection to the relay and the settings it was dialed with: a change of either redials.
struct RelayCache {
    addr: String,
    /// In memory only; never logged.
    key_text: String,
    conn: RelayConn,
}

/// What the last relayed request to a device learned, kept for `FOUND_KEEP` from the relay's
/// answer: the requests that follow go straight to a relayed stream.
#[derive(Clone)]
struct Looked {
    /// When the relay answered.
    at: Instant,
    /// The relay that was asked and the key that was shown (in memory only, never logged):
    /// another relay or key asks anew.
    relay: String,
    key_text: String,
    /// The relay's answer.
    found: Found,
    /// The LAN addresses, ours and the relay's, that did not welcome us since then.
    dead: Vec<String>,
}

impl Looked {
    /// Still good at `now` for a request through `relay` showing `key_text`.
    fn holds(&self, now: Instant, relay: &str, key_text: &str) -> bool {
        now.saturating_duration_since(self.at) < FOUND_KEEP && self.relay == relay && self.key_text == key_text
    }
}

/// The channel kept for a device: many requests, each on a stream of its own, inside one relayed
/// stream with one end-to-end TLS session and one hello.
struct Chan {
    mux: Mux,
    /// The relay and the key it was opened with (the key in memory only, never logged).
    relay: String,
    key_text: String,
    /// Filled when the channel's welcome has been read (in its ready future).
    fp: Arc<OnceLock<Fp>>,
    /// The fingerprint the caller knew the device by when it was opened (`hosts.json`).
    known: Option<Fp>,
}

impl Chan {
    /// Still good for a request through `relay` showing `key_text` to a device known by `known`.
    /// Only a change of what the caller knows counts, not a fingerprint that differs from it: the
    /// welcome accepted that one because the key vouched for it, as every other path does.
    fn holds(&self, relay: &str, key_text: &str, known: Option<Fp>) -> bool {
        !self.mux.is_closed() && self.relay == relay && self.key_text == key_text && self.known == known
    }
}

/// Where a device's channel is kept. The lock is held while one is being opened, so the requests
/// that come meanwhile wait for it instead of opening their own; they go on it as soon as its
/// writer exists.
#[derive(Default)]
struct Slot {
    chan: tokio::sync::Mutex<Option<Chan>>,
    /// The last opening that failed, and when: the answer for the requests that waited for it.
    failed: Failed,
}

/// Written by an opening that failed: under the lock before the channel exists, or by the
/// channel's ready future before it returns its error (so before the channel counts as closed).
type Failed = Arc<Mutex<Option<(Instant, Failure)>>>;

/// Notes `e` as the failure of an opening; `e` as it is for the caller.
fn fail(failed: &Failed, e: anyhow::Error) -> anyhow::Error {
    *failed.lock().unwrap() = Some((Instant::now(), Failure::of(&e)));
    e
}

impl Slot {
    /// The failure of an opening that ended after `waited` (when the request began to wait).
    fn failed_since(&self, waited: Instant) -> Option<anyhow::Error> {
        self.failed.lock().unwrap().as_ref().filter(|(at, _)| *at >= waited).map(|(_, f)| f.error())
    }
}

/// An error as it can be handed to several requests: what callers tell errors apart by (a
/// `NotReached`, a `RelaySaid`, the text) is kept.
#[derive(Clone)]
enum Failure {
    NotReached(&'static str),
    RelaySaid(String),
    Other(String),
}

impl Failure {
    fn of(e: &anyhow::Error) -> Failure {
        if let Some(n) = e.downcast_ref::<NotReached>() {
            return Failure::NotReached(n.0);
        }
        match e.chain().find_map(|c| c.downcast_ref::<RelaySaid>()) {
            Some(r) => Failure::RelaySaid(r.0.clone()),
            None => Failure::Other(e.to_string()),
        }
    }

    fn error(&self) -> anyhow::Error {
        match self {
            Failure::NotReached(n) => NotReached(n).into(),
            Failure::RelaySaid(r) => RelaySaid(r.clone()).into(),
            Failure::Other(e) => anyhow!(e.clone()),
        }
    }
}

/// What the LAN and the relay gave a request.
enum Reached {
    Sent(Sent),
    /// A new channel for it to go on, and the first definite refusal of a LAN address (the error
    /// in place of `offline` when the channel does not reach the device either).
    Chan(Chan, Option<anyhow::Error>),
}

pub struct Outbound {
    ep: quinn::Endpoint,
    identity: Arc<Identity>,
    /// This device's name, sent in every hello; `set_name` changes it for the next ones.
    name: Mutex<String>,
    /// This device's id, sent in the hello when not empty.
    id: String,
    links: Arc<Mutex<HashMap<String, Link>>>,
    relay: tokio::sync::Mutex<Option<RelayCache>>,
    /// By device ID: the background LAN tries while it is reached on its channel.
    lan_tries: Arc<Mutex<HashMap<String, LanTry>>>,
    /// By device ID: the LAN addresses the relay gave last, kept past `FOUND_KEEP` for those tries.
    relay_lan: Mutex<HashMap<String, Vec<String>>>,
    /// By device ID: where a hello from it came from on the LAN.
    seen: Mutex<HashMap<String, Seen>>,
    lan_every: Duration,
    /// The port tried at an address learned from a hello, besides the ports of the device's known addresses.
    peer_port: u16,
    /// By device ID. An entry is put by a relayed request that got through and dropped by one
    /// that failed.
    looked: Mutex<HashMap<String, Looked>>,
    /// By device ID: the channel through the relay.
    chans: Mutex<HashMap<String, Arc<Slot>>>,
    /// By device ID: when it answered `mux` as an older version does (good for `OLD_KEEP`).
    old: Mutex<HashMap<String, Instant>>,
    /// How the relay answered last (spec 2026-12-18-rapp-service-down-banner §5): None before any try; told to
    /// `on_relay` whenever it changes.
    relay_health: Mutex<Option<Result<(), String>>>,
    on_relay: Mutex<Option<RelayWatcher>>,
    /// `with_rebind`: a relay that does not answer moves this endpoint to a new UDP port (at most every
    /// `REBIND_EVERY`), so one port a NAT or router dropped does not cut this device off for good.
    rebind: bool,
    rebound_at: Mutex<Option<Instant>>,
}

/// Told the relay's new state: None when it answered, else why not.
pub type RelayWatcher = Arc<dyn Fn(Option<&str>) + Send + Sync>;

/// The shortest time between two moves to a new UDP port.
const REBIND_EVERY: Duration = Duration::from_secs(5);

/// How long `check_relay` waits for the relay's answer to a probe.
const CHECK_WAIT: Duration = Duration::from_secs(3);

impl Outbound {
    /// The id of this device, carried in every hello this sends (empty: none).
    pub fn with_id(mut self, id: String) -> Outbound {
        self.id = id;
        self
    }

    pub fn new(ep: quinn::Endpoint, identity: Arc<Identity>, name: String) -> Outbound {
        Outbound {
            ep,
            identity,
            name: Mutex::new(name),
            id: String::new(),
            links: Arc::new(Mutex::new(HashMap::new())),
            relay: tokio::sync::Mutex::new(None),
            lan_tries: Arc::new(Mutex::new(HashMap::new())),
            relay_lan: Mutex::new(HashMap::new()),
            seen: Mutex::new(HashMap::new()),
            lan_every: LAN_EVERY,
            peer_port: DEFAULT_PEER_PORT,
            looked: Mutex::new(HashMap::new()),
            chans: Mutex::new(HashMap::new()),
            old: Mutex::new(HashMap::new()),
            relay_health: Mutex::new(None),
            on_relay: Mutex::new(None),
            rebind: false,
            rebound_at: Mutex::new(None),
        }
    }

    /// A relay that does not answer moves the endpoint to a new UDP port: for an endpoint of its own (the
    /// service's), never one shared with sessions that move it themselves (the hub's).
    pub fn with_rebind(mut self) -> Outbound {
        self.rebind = true;
        self
    }

    /// The LAN of a device reached on its channel is tried again every `every` (`LAN_EVERY` by default).
    pub fn with_lan_every(mut self, every: Duration) -> Outbound {
        self.lan_every = every;
        self
    }

    /// The port tried at an address learned from a hello (`lan_seen`), besides the ports of the device's known
    /// addresses (`DEFAULT_PEER_PORT` by default).
    pub fn with_peer_port(mut self, port: u16) -> Outbound {
        self.peer_port = port;
        self
    }

    /// A hello from the device `id` came in on the LAN from `ip`: the device is there. If it is reached on its
    /// channel, its next request has the LAN tried at once, at `ip` too (with the ports of its known addresses
    /// and `peer_port`). The id is the one the hello gave: an address that does not welcome us as `id` is not
    /// taken, so a wrong one costs a dial and nothing else.
    pub fn lan_seen(&self, id: &str, ip: IpAddr) {
        let now = Instant::now();
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        seen.retain(|_, s| now.saturating_duration_since(s.at) < SEEN_KEEP);
        if seen.get(id).is_some_and(|s| s.ip == ip && now.saturating_duration_since(s.at) < SEEN_GAP) {
            return;
        }
        seen.insert(id.to_string(), Seen { ip, at: now, fresh: true });
    }

    /// `f` hears every change of the relay's state (`relay_health`).
    pub fn on_relay(&self, f: RelayWatcher) {
        *self.on_relay.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    /// How the relay answered last: None before any try, `Err` with why it did not.
    pub fn relay_health(&self) -> Option<Result<(), String>> {
        self.relay_health.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether the relay was last seen not answering.
    pub fn relay_failing(&self) -> bool {
        matches!(self.relay_health(), Some(Err(_)))
    }

    /// Notes how the relay answered; on a failure that is the network's (not a refused key), moves to a new
    /// UDP port when this endpoint may (`with_rebind`).
    fn note_relay(&self, got: Result<(), String>) {
        if let Err(e) = &got {
            if e.starts_with("relay unreachable") {
                self.rebind_now();
            }
        }
        let changed = {
            let mut h = self.relay_health.lock().unwrap_or_else(|e| e.into_inner());
            let changed = h.as_ref() != Some(&got);
            *h = Some(got.clone());
            changed
        };
        if changed {
            let f = self.on_relay.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(f) = f {
                f(got.as_ref().err().map(String::as_str));
            }
        }
    }

    fn rebind_now(&self) {
        if !self.rebind {
            return;
        }
        let now = Instant::now();
        {
            let mut at = self.rebound_at.lock().unwrap_or_else(|e| e.into_inner());
            if at.is_some_and(|t| now.saturating_duration_since(t) < REBIND_EVERY) {
                return;
            }
            *at = Some(now);
        }
        // Connections held move with it; the next dial goes out from the new port.
        let _ = rapp_net::quic::rebind(&self.ep, false);
    }

    /// Dials the relay for `addr` and `key` (or takes the connection held) and has it answer a probe, noting how
    /// it went: what the service runs while the relay was last seen failing, so a relay that came back is seen
    /// without waiting for a request, and a dead UDP port is left.
    pub async fn check_relay(&self, addr: &str, key: &Key) -> Result<()> {
        let conn = self.relay_conn(addr, key).await?;
        match conn.probe(CHECK_WAIT).await {
            Ok(_) => {
                self.note_relay(Ok(()));
                Ok(())
            }
            Err(_) => {
                let why = "relay unreachable: timed out".to_string();
                self.note_relay(Err(why.clone()));
                bail!(why)
            }
        }
    }

    /// One page of what the relay saw of this device's tenant (`RelayConn::audit_digest`), on the connection held.
    pub async fn audit_digest(&self, addr: &str, key: &Key, since_min: u32, cursor: Option<&str>) -> Result<Value> {
        let conn = self.relay_conn(addr, key).await?;
        conn.audit_digest(since_min, cursor).await
    }

    /// Has the relay revoke `target` of this device's tenant (`RelayConn::revoke`), on the connection held.
    pub async fn revoke(&self, addr: &str, key: &Key, target: &str) -> Result<Value> {
        let conn = self.relay_conn(addr, key).await?;
        conn.revoke(target).await
    }

    /// The name the next hellos carry. A connection or channel already held keeps the one it said.
    pub fn set_name(&self, name: &str) {
        *self.name.lock().unwrap_or_else(|e| e.into_inner()) = name.to_string();
    }

    fn name(&self) -> String {
        self.name.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Sends `op` on a new stream to the device and returns it with the reply. The way, in order:
    /// the direct connection held, the channel held, the LAN addresses, the relay (opening a
    /// channel; one relayed stream for a device that is an older version). When one way fails the
    /// next is tried, also after `op` was written; not for an `op.once()`, which is `MaybeSent` then.
    pub async fn request(&self, via: &Via<'_>, to: &Target<'_>, op: &Op) -> Result<Sent> {
        let key_text = via.key.to_string();
        if let Some(sent) = self.on_held(to, &key_text, op).await? {
            return Ok(sent);
        }
        match via.relay {
            Some(addr) if !self.is_old(to.id) => self.on_channel(addr, via, to, &key_text, op).await,
            _ => self.the_old_way(via, to, op).await,
        }
    }

    /// Steps 2, 4 and 5 without a channel: the LAN addresses, else one relayed stream.
    async fn the_old_way(&self, via: &Via<'_>, to: &Target<'_>, op: &Op) -> Result<Sent> {
        match self.reach(via, to, op, None).await? {
            Reached::Sent(sent) => Ok(sent),
            Reached::Chan(..) => unreachable!("no channel was asked for"),
        }
    }

    /// Steps 3 to 5 with the channel held for the device, or a new one ("plan" rules 7 to 9 of
    /// port-sharing 1b): the slot is locked while a channel is opened, so it is opened once, and
    /// an opening that fails is the answer for the requests that waited for it. A channel held
    /// that worked and is found dead is dropped and the request starts over, once; an older
    /// version (its answer to `mux`) is noted for `OLD_KEEP` and sent one relayed stream: it did not
    /// read what came behind `mux`, so that is no second time for an `op.once()` either.
    async fn on_channel(&self, addr: &str, via: &Via<'_>, to: &Target<'_>, key_text: &str, op: &Op) -> Result<Sent> {
        let slot = self.chans.lock().unwrap().entry(to.id.to_string()).or_default().clone();
        let waited = Instant::now();
        let mut again = true;
        loop {
            let mut held = slot.chan.lock().await;
            let (mux, fp, refused, kept) = match held.as_ref().filter(|c| c.holds(addr, key_text, to.known)) {
                Some(c) => {
                    self.lan_later(via, to, &c.mux);
                    (c.mux.clone(), c.fp.clone(), None, true)
                }
                None => {
                    // An opening that failed since this one began waiting is its answer too.
                    if let Some(e) = slot.failed_since(waited) {
                        return Err(e);
                    }
                    if let Some(c) = held.take() {
                        if is_older(c.mux.reason().as_deref()) {
                            self.old_now(to.id);
                        }
                        c.mux.close();
                    }
                    // While this one waited, the request before it may have found the device on
                    // the LAN, or found it to be an older version.
                    if let Some(sent) = self.on_held(to, key_text, op).await? {
                        return Ok(sent);
                    }
                    if self.is_old(to.id) {
                        drop(held);
                        return self.the_old_way(via, to, op).await;
                    }
                    match self.reach(via, to, op, Some(&slot.failed)).await {
                        Ok(Reached::Sent(sent)) => return Ok(sent),
                        Ok(Reached::Chan(c, refused)) => {
                            // The LAN was tried just now: the next try is `lan_every` away (or a hello from it).
                            self.lan_tries.lock().unwrap().insert(to.id.to_string(), LanTry { at: Instant::now(), running: false });
                            let got = (c.mux.clone(), c.fp.clone(), refused, false);
                            *held = Some(c);
                            got
                        }
                        // About this request alone: those that waited have not gone out.
                        Err(e) if e.is::<MaybeSent>() => return Err(e),
                        Err(e) => return Err(fail(&slot.failed, e)),
                    }
                }
            };
            // The first request goes out right behind the hello and `mux`, and the others with it.
            drop(held);
            let e = match send_on(&mux, &fp, op).await {
                Ok(sent) => return Ok(sent),
                Err(e) => e,
            };
            let why = mux.reason();
            if is_older(why.as_deref()) {
                self.old_now(to.id);
                drop_chan(&slot, &fp).await;
                return self.relayed_alone(addr, via, to, op).await;
            }
            if mux.is_closed() {
                drop_chan(&slot, &fp).await;
                // It got as far as the welcome and was not refused: it worked, and has closed
                // since (the relay or the device went away). Only then once more; dropping a live
                // channel for one substream's reset or timeout would cut the others on it. An
                // opening that failed is found on the way round.
                if kept && again && !e.is::<MaybeSent>() && fp.get().is_some() && !why.as_deref().is_some_and(refuses) {
                    again = false;
                    continue;
                }
            }
            // Whatever failed, the next request asks the relay again.
            self.looked.lock().unwrap().remove(to.id);
            let e = channel_failure(e, why);
            return Err(match refused {
                Some(r) if e.downcast_ref::<NotReached>().is_some() => r,
                _ => e,
            });
        }
    }

    /// One relayed stream for `op` (a device that is an older version).
    async fn relayed_alone(&self, addr: &str, via: &Via<'_>, to: &Target<'_>, op: &Op) -> Result<Sent> {
        let relay = self.relay_conn(addr, via.key).await?;
        let sent = self.relayed(&relay, via.key, to, op).await;
        if sent.is_err() {
            self.looked.lock().unwrap().remove(to.id);
        }
        sent
    }

    /// The device answered `mux` as an older version does, within `OLD_KEEP`.
    fn is_old(&self, id: &str) -> bool {
        self.old.lock().unwrap().get(id).is_some_and(|at| at.elapsed() < OLD_KEEP)
    }

    fn old_now(&self, id: &str) {
        let mut old = self.old.lock().unwrap();
        old.retain(|_, at| at.elapsed() < OLD_KEEP);
        old.insert(id.to_string(), Instant::now());
    }

    /// Steps 2, 4 and 5: the LAN addresses, else through the relay: a new channel when `chan`,
    /// else one relayed stream.
    async fn reach(&self, via: &Via<'_>, to: &Target<'_>, op: &Op, chan: Option<&Failed>) -> Result<Reached> {
        let key_text = via.key.to_string();
        // What a relayed request learned a moment ago; it only counts for a request that can
        // go through that relay again.
        let looked = via.relay.and_then(|addr| self.looked_for(to.id, addr, &key_text));
        let dead = |a: &&String| looked.as_ref().is_some_and(|l| l.dead.contains(a));
        // The first definite refusal from a LAN address (another device, another key): the error
        // when the relay does not reach the device either.
        let mut refused = None;
        let tried: Vec<&String> = dial_order(to.lan).into_iter().take(MAX_LAN).filter(|a| !dead(a)).collect();
        if let Some(sent) = self.on_lan(via, to, &tried, op, &mut refused).await? {
            return Ok(Reached::Sent(sent));
        }
        let Some(addr) = via.relay else {
            return Err(refused.unwrap_or_else(|| NotReached("offline").into()));
        };
        match self.through_relay(addr, via, to, looked, &tried, op, chan, &mut refused).await {
            Ok(Reached::Chan(c, _)) => Ok(Reached::Chan(c, refused)),
            Ok(sent) => Ok(sent),
            Err(e) => {
                // Whatever failed, the next request asks the relay again.
                self.looked.lock().unwrap().remove(to.id);
                match e.downcast_ref::<NotReached>() {
                    Some(_) => Err(refused.unwrap_or(e)),
                    None => Err(e),
                }
            }
        }
    }

    /// What is kept about `id`, when it still holds for `relay` and `key_text`.
    fn looked_for(&self, id: &str, relay: &str, key_text: &str) -> Option<Looked> {
        self.looked.lock().unwrap().get(id).filter(|l| l.holds(Instant::now(), relay, key_text)).cloned()
    }

    /// Closes every connection and channel it holds. A request in flight may still open new ones.
    pub fn close(&self) {
        for (_, l) in self.links.lock().unwrap().drain() {
            l.conn.close(0u32.into(), b"bye");
        }
        self.close_chans();
        if let Ok(mut r) = self.relay.try_lock() {
            if let Some(c) = r.take() {
                c.conn.close();
            }
        }
    }

    /// Closes the channels held (one being opened right now is left to its request).
    fn close_chans(&self) {
        for (_, slot) in self.chans.lock().unwrap().drain() {
            if let Ok(mut held) = slot.chan.try_lock() {
                if let Some(c) = held.take() {
                    c.mux.close();
                }
            }
        }
    }

    /// Step 1: `op` on the direct connection held for the device, if any. A connection that
    /// fails is dropped (and the caller dials anew). The only error is `MaybeSent`.
    async fn on_held(&self, to: &Target<'_>, key_text: &str, op: &Op) -> Result<Option<Sent>> {
        let (conn, path, fp) = {
            let mut links = self.links.lock().unwrap();
            let Some(l) = links.get(to.id) else { return Ok(None) };
            // Trusted by another key, or showing another fingerprint than the caller knows: not reused.
            let stale = l.key_text != key_text || to.known.is_some_and(|k| k != l.fp) || l.conn.close_reason().is_some();
            if stale {
                if let Some(l) = links.remove(to.id) {
                    l.conn.close(0u32.into(), b"stale");
                }
                return Ok(None);
            }
            (l.conn.clone(), l.path, l.fp)
        };
        match exchange(&conn, op).await {
            Ok((pipe, reply)) => Ok(Some(Sent { pipe, reply, path, fp })),
            Err(e) => {
                self.forget(to.id, &conn);
                another_way(e)
            }
        }
    }

    /// Closes `conn` and drops it as the link held for `id`, unless another has replaced it meanwhile.
    fn forget(&self, id: &str, conn: &Connection) {
        conn.close(0u32.into(), b"request failed");
        let mut links = self.links.lock().unwrap();
        if links.get(id).is_some_and(|l| l.conn.stable_id() == conn.stable_id()) {
            links.remove(id);
        }
    }

    /// Step 2: `addrs` all at the same time, each within `DIRECT_WAIT`. The first that welcomes
    /// us is kept for the device and carries `op` as in step 1; the other dials are dropped,
    /// which closes them. A link whose request fails is dropped too. None when the device was not
    /// reached this way; when no address welcomed us, the first definite refusal (in the order
    /// of `addrs`) goes to `refused`. The only error is `MaybeSent`.
    async fn on_lan(
        &self,
        via: &Via<'_>,
        to: &Target<'_>,
        addrs: &[&String],
        op: &Op,
        refused: &mut Option<anyhow::Error>,
    ) -> Result<Option<Sent>> {
        let socks = addrs.iter().filter_map(|a| a.parse::<SocketAddr>().ok());
        let dials = socks.map(|sock| async move {
            let (conn, accepted) = self.dial(sock, via.key, to).await?;
            anyhow::Ok((sock, conn, accepted))
        });
        match first_ok(dials).await {
            Ok((sock, conn, accepted)) => {
                let path = direct_path(&sock);
                let link = Link { conn: conn.clone(), path, fp: accepted.fp, key_text: via.key.to_string() };
                self.links.lock().unwrap().insert(to.id.to_string(), link);
                match exchange(&conn, op).await {
                    Ok((pipe, reply)) => Ok(Some(Sent { pipe, reply, path, fp: accepted.fp })),
                    Err(e) => {
                        self.forget(to.id, &conn);
                        another_way(e)
                    }
                }
            }
            Err(errors) => {
                if refused.is_none() {
                    *refused = errors.into_iter().find(is_refusal);
                }
                Ok(None)
            }
        }
    }

    /// Steps 4 and 5: ask the relay where the device is (unless `looked` still has its answer),
    /// try the LAN addresses only it knows, else a new channel (`chan`) or one relayed stream. A
    /// relayed request (or channel) that got through keeps the answer, and the addresses that were
    /// dead, for the ones that follow.
    #[allow(clippy::too_many_arguments)]
    async fn through_relay(
        &self,
        addr: &str,
        via: &Via<'_>,
        to: &Target<'_>,
        looked: Option<Looked>,
        tried: &[&String],
        op: &Op,
        chan: Option<&Failed>,
        refused: &mut Option<anyhow::Error>,
    ) -> Result<Reached> {
        let relay = self.relay_conn(addr, via.key).await?;
        let mut looked = match looked {
            Some(l) => l,
            None => {
                let found = match tokio::time::timeout(REPLY_WAIT, relay.connect_to(to.id)).await {
                    Err(_) => {
                        self.note_relay(Err("relay unreachable: timed out".into()));
                        bail!("relay unreachable: timed out")
                    }
                    Ok(r) => {
                        // An answer, even `offline`, is the relay answering.
                        self.note_relay(Ok(()));
                        r.map_err(not_reached)?
                    }
                };
                Looked { at: Instant::now(), relay: addr.to_string(), key_text: via.key.to_string(), found, dead: Vec::new() }
            }
        };
        self.relay_lan.lock().unwrap().insert(to.id.to_string(), looked.found.lan.clone());
        let extra: Vec<String> = dial_order(&looked.found.lan)
            .into_iter()
            .filter(|a| !tried.contains(a) && !looked.dead.contains(a))
            .take(MAX_LAN)
            .cloned()
            .collect();
        if let Some(sent) = self.on_lan(via, to, &extra.iter().collect::<Vec<_>>(), op, refused).await? {
            return Ok(Reached::Sent(sent));
        }
        let sent = if let Some(failed) = chan {
            Reached::Chan(self.open_channel(&relay, addr, via.key, to, failed.clone()).await?, None)
        } else {
            Reached::Sent(self.relayed(&relay, via.key, to, op).await?)
        };
        looked.dead.extend(tried.iter().map(|a| a.to_string()).chain(extra));
        let mut kept = self.looked.lock().unwrap();
        let now = Instant::now();
        kept.retain(|_, l| now.saturating_duration_since(l.at) < FOUND_KEEP);
        kept.insert(to.id.to_string(), looked);
        Ok(sent)
    }

    /// The connection to the relay for `addr` and `key`: the one held, or a new one when there is
    /// none, it ended or the settings changed. A relay that refused the key is not dialed again
    /// with it (it locks out a device that keeps trying).
    async fn relay_conn(&self, addr: &str, key: &Key) -> Result<RelayConn> {
        let key_text = key.to_string();
        let mut cache = self.relay.lock().await;
        if let Some(c) = cache.as_ref() {
            if c.addr == addr && c.key_text == key_text {
                if let Some(why) = c.conn.refused() {
                    self.note_relay(Err(why.to_string()));
                    bail!(why);
                }
                if !c.conn.is_closed() {
                    return Ok(c.conn.clone());
                }
            }
            c.conn.close();
            *cache = None;
        }
        let conn = match RelayConn::dial(&self.ep, addr, key, &self.identity).await {
            Ok(c) => c,
            Err(e) => {
                self.note_relay(Err(format!("{e:#}")));
                return Err(e);
            }
        };
        *cache = Some(RelayCache { addr: addr.to_string(), key_text, conn: conn.clone() });
        Ok(conn)
    }

    /// Step 5: one relayed stream (at `priority_of(op)`): end-to-end TLS, hello and `op` in one
    /// flight, the welcome, the reply.
    async fn relayed(&self, relay: &RelayConn, key: &Key, to: &Target<'_>, op: &Op) -> Result<Sent> {
        let stream = relay.relay_to_at(to.id, priority_of(op)).await?;
        // The relay's refusal (`offline`, `unknown id`, ...) comes back as the failure of the first read.
        let tls = tokio::time::timeout(REPLY_WAIT, e2e_connect(stream, &self.identity));
        let (mut pipe, facts) = tls.await.map_err(|_| anyhow!("no reply"))?.map_err(|e| not_reached(relay_failure(e)))?;
        let name = self.name();
        // A device's own service: where it has not logged in, the center service still lets it in (center spec §11).
        send_hello_guest(&mut pipe, &facts, &Me { id: &self.id, name: &name, key: Some(key) }).await?;
        let asked = async {
            write_json(&mut pipe, op).await?;
            let wait = async {
                let accepted = read_welcome(&mut pipe, &facts, Some(key), to.id, to.known.as_ref()).await?;
                let reply = read_json_max(&mut pipe, reply_limit(op)).await?;
                anyhow::Ok((accepted, reply))
            };
            let got = tokio::time::timeout(reply_wait(op), wait).await.map_err(|_| anyhow!("no reply"))??;
            anyhow::Ok(got)
        };
        let (accepted, reply) = asked.await.map_err(|e| if not_done(&e) { e } else { written(op, e) })?;
        Ok(Sent { pipe, reply, path: "relay", fp: accepted.fp })
    }

    /// Step 5 with a channel: a relayed stream at `FORWARD_PRIORITY`, end-to-end TLS, then the
    /// hello and `mux` in one flight, and the channel at once: what the caller sends on it goes
    /// out right behind them. The channel starts reading its frames once the welcome and the
    /// answer to `mux` are read (within `REPLY_WAIT`); a failure there closes it with the text as
    /// its reason (`unknown op` or `bad request` from an older version; `no reply` on timeout).
    async fn open_channel(&self, relay: &RelayConn, addr: &str, key: &Key, to: &Target<'_>, failed: Failed) -> Result<Chan> {
        let stream = relay.relay_to_at(to.id, FORWARD_PRIORITY).await?;
        // The relay's refusal (`offline`, `unknown id`, ...) comes back as the failure of the first read.
        let tls = tokio::time::timeout(REPLY_WAIT, e2e_connect(stream, &self.identity));
        let (mut pipe, facts) = tls.await.map_err(|_| anyhow!("no reply"))?.map_err(|e| not_reached(relay_failure(e)))?;
        let name = self.name();
        // A device's own service: where it has not logged in, the center service still lets it in (center spec §11).
        send_hello_guest(&mut pipe, &facts, &Me { id: &self.id, name: &name, key: Some(key) }).await?;
        write_json(&mut pipe, &Op::Mux).await?;
        let (mut r, w) = tokio::io::split(pipe);
        let fp = Arc::new(OnceLock::new());
        // `Key` is not `Clone`; the copy lives in the ready future only (in memory, never logged).
        let (filled, trust, id, known) = (fp.clone(), Key { relay: key.relay, root: key.root }, to.id.to_string(), to.known);
        let ready = async move {
            let wait = async {
                let accepted = read_welcome(&mut r, &facts, Some(&trust), &id, known.as_ref()).await?;
                let _ = filled.set(accepted.fp);
                let v = read_json(&mut r).await?;
                if v["ok"] != true {
                    bail!(v["error"].as_str().unwrap_or("bad reply").to_string());
                }
                anyhow::Ok(())
            };
            let why = match tokio::time::timeout(REPLY_WAIT, wait).await {
                Ok(Ok(())) => return Ok(Box::new(r) as Reader),
                Ok(Err(e)) => relay_failure(e).to_string(),
                Err(_) => "no reply".to_string(),
            };
            // Before the error closes the channel: whoever finds it closed finds this too. An
            // older version's answer is not a failure (its requests go another way).
            if !is_older(Some(&why)) {
                fail(&failed, not_reached(anyhow!(why.clone())));
            }
            Err(io::Error::other(why))
        };
        let mux = Mux::client(ready, Box::new(w) as Writer);
        Ok(Chan { mux, relay: addr.to_string(), key_text: key.to_string(), fp, known: to.known })
    }

    /// While `to` is reached on its channel `mux`: its LAN tried in the background, when the last try is
    /// `lan_every` ago or a hello from it came in on the LAN since (`lan_seen`), one try at a time. The
    /// addresses: where that hello came from, the known ones (`to.lan`) and those the relay gave last, as
    /// `reach` takes them. The first that welcomes us as `to` becomes the device's link, so the requests
    /// that follow go there (`on_held`), and `mux` is retired: the streams on it run to their end, then it
    /// closes. A link held already (another request found the LAN meanwhile) is left as it is.
    fn lan_later(&self, via: &Via<'_>, to: &Target<'_>, mux: &Mux) {
        let now = Instant::now();
        let seen = {
            let mut seen = self.seen.lock().unwrap();
            seen.get_mut(to.id).filter(|s| now.saturating_duration_since(s.at) < SEEN_KEEP).map(|s| (s.ip, std::mem::take(&mut s.fresh)))
        };
        let fresh = seen.is_some_and(|(_, fresh)| fresh);
        {
            let mut tries = self.lan_tries.lock().unwrap();
            let due = match tries.get(to.id) {
                Some(t) => !t.running && (fresh || now.saturating_duration_since(t.at) >= self.lan_every),
                None => true,
            };
            if !due {
                if fresh {
                    // A try is under way: this hello is the reason of the next one.
                    if let Some(s) = self.seen.lock().unwrap().get_mut(to.id) {
                        s.fresh = true;
                    }
                }
                return;
            }
            tries.insert(to.id.to_string(), LanTry { at: now, running: true });
        }
        let relay = self.relay_lan.lock().unwrap().get(to.id).cloned().unwrap_or_default();
        let addrs = lan_candidates(to.lan, &relay, seen.map(|(ip, _)| ip), self.peer_port);
        let socks: Vec<SocketAddr> = addrs.iter().filter_map(|a| a.parse().ok()).collect();
        let (dialer, links, tries, mux) = (self.dialer(), self.links.clone(), self.lan_tries.clone(), mux.clone());
        let (id, known, key_text) = (to.id.to_string(), to.known, via.key.to_string());
        // `Key` is not `Clone`; the copy lives in the task only (in memory, never logged).
        let key = Key { relay: via.key.relay, root: via.key.root };
        tokio::spawn(async move {
            let dials = socks.iter().map(|&sock| {
                let (dialer, key, id) = (&dialer, &key, &id);
                async move {
                    let (conn, accepted) = dialer.dial(sock, key, id, known.as_ref()).await?;
                    anyhow::Ok((sock, conn, accepted))
                }
            });
            if let Ok((sock, conn, accepted)) = first_ok(dials).await {
                let mut links = links.lock().unwrap();
                if links.get(&id).is_some_and(|l| l.conn.close_reason().is_none()) {
                    conn.close(0u32.into(), b"held");
                } else {
                    links.insert(id.clone(), Link { conn, path: direct_path(&sock), fp: accepted.fp, key_text });
                    mux.retire();
                }
            }
            if let Some(t) = tries.lock().unwrap().get_mut(&id) {
                t.running = false;
            }
        });
    }

    /// What dials a device the way `dial` does, on its own.
    fn dialer(&self) -> Dialer {
        Dialer { ep: self.ep.clone(), identity: self.identity.clone(), name: self.name(), id: self.id.clone() }
    }

    /// Connects over `rapp/2` and says hello, with a `ping` in the same flight (as the hub's
    /// `Dialer::dial`); all of it within `DIRECT_WAIT`.
    async fn dial(&self, addr: SocketAddr, key: &Key, to: &Target<'_>) -> Result<(Connection, Accepted)> {
        self.dialer().dial(addr, key, to.id, to.known.as_ref()).await
    }
}

impl Dialer {
    /// `Outbound::dial` to the device `id`, known by `known`.
    async fn dial(&self, addr: SocketAddr, key: &Key, id: &str, known: Option<&Fp>) -> Result<(Connection, Accepted)> {
        let cfg = device_client_config(&self.identity, ALPN_DEVICE)?;
        let connecting = self.ep.connect_with(cfg, addr, SNI)?;
        let deadline = tokio::time::Instant::now() + DIRECT_WAIT;
        let conn = match tokio::time::timeout_at(deadline, connecting).await {
            Err(_) => bail!("timed out"),
            Ok(r) => r?,
        };
        let hello = tokio::time::timeout_at(deadline, self.hello(&conn, key, id, known)).await;
        match hello.unwrap_or_else(|_| Err(anyhow!("timed out"))) {
            Ok(accepted) => Ok((conn, accepted)),
            Err(e) => {
                conn.close(0u32.into(), b"hello failed");
                Err(e)
            }
        }
    }

    /// The hello and a `ping` on a new stream of `conn`; the caller bounds the wait.
    async fn hello(&self, conn: &Connection, key: &Key, id: &str, known: Option<&Fp>) -> Result<Accepted> {
        let facts = quic_facts(conn, &self.identity.fp, Role::Client)?;
        let mut pipe: Pipe = Box::new(bi(conn.open_bi().await?));
        // A device's own service: where it has not logged in, the center service still lets it in (center spec §11).
        send_hello_guest(&mut pipe, &facts, &Me { id: &self.id, name: &self.name, key: Some(key) }).await?;
        write_json(&mut pipe, &Op::Ping).await?;
        let accepted = read_welcome(&mut pipe, &facts, Some(key), id, known).await?;
        let r = read_json(&mut pipe).await?;
        if r["ok"] != true {
            bail!(r["error"].as_str().unwrap_or("bad reply").to_string());
        }
        Ok(accepted)
    }
}

impl Drop for Outbound {
    /// The relay connection's push pump holds it open: dropping it alone would leave it to the
    /// relay's idle timeout.
    fn drop(&mut self) {
        if let Some(c) = self.relay.get_mut().take() {
            c.conn.close();
        }
        for (_, l) in self.links.lock().unwrap_or_else(|e| e.into_inner()).drain() {
            l.conn.close(0u32.into(), b"bye");
        }
        self.close_chans();
    }
}

/// Closes the channel whose fingerprint cell is `fp` and empties `slot`, unless another channel
/// has taken its place meanwhile.
async fn drop_chan(slot: &Slot, fp: &Arc<OnceLock<Fp>>) {
    let mut held = slot.chan.lock().await;
    if held.as_ref().is_some_and(|c| Arc::ptr_eq(&c.fp, fp)) {
        if let Some(c) = held.take() {
            c.mux.close();
        }
    }
}

/// `op` on the channel, as a request's result. The reply comes after the welcome, so the
/// fingerprint is there (a changed one vouched for by the key, as on every other path).
async fn send_on(mux: &Mux, fp: &OnceLock<Fp>, op: &Op) -> Result<Sent> {
    let (s, reply) = on_mux(mux, op).await?;
    let fp = *fp.get().ok_or_else(|| written(op, anyhow!("no reply")))?;
    Ok(Sent { pipe: Box::new(s), reply, path: "relay", fp })
}

/// The priority of a relayed stream that carries `op` alone: a forward (to an older version, or
/// on the way without a channel) or a file sent yields to the sessions on the same relay connection,
/// as one on a channel does; any other request keeps quinn's default.
pub fn priority_of(op: &Op) -> i32 {
    match op {
        Op::Forward { .. } | Op::KvmUdp { .. } | Op::ResPut { .. } => FORWARD_PRIORITY,
        _ => 0,
    }
}

/// What an older version answers `mux` with.
fn is_older(why: Option<&str>) -> bool {
    matches!(why, Some("unknown op" | "bad request"))
}

/// The longest reply line read for `op` (the hub's `reply_limit`): a session's list or folder, what a terminal shows and the Host's
/// profile with its avatar are longer than an ordinary reply.
fn reply_limit(op: &Op) -> usize {
    match op {
        Op::ResList { .. } => RES_LIST_LINE,
        Op::ResDir { .. } => crate::res::dir::RES_DIR_LINE,
        Op::TermCmd { .. } | Op::AppCmd { .. } => TERM_CMD_LINE,
        Op::HostProfile { .. } => rapp_net::line::PROFILE_LINE,
        // Eight plans or a hundred records of resource diag, in Chinese.
        Op::Diag { .. } => rapp_net::line::HISTORY_LINE,
        // A canvas's files, one project file, a long list of canvases (plan A18).
        Op::CanvasList { .. } | Op::CanvasFiles { .. } | Op::ProjectFile { .. } => rapp_net::line::FILES_LINE,
        // Notes, versions and conflicts of a live document, and the list of those kept open (step 2, §13.1).
        Op::DocNotes { .. } | Op::DocLog { .. } | Op::DocAsks { .. } | Op::DocList => rapp_net::line::FILES_LINE,
        // A computer's hourly counts of up to 30 days, and the findings of up to 90 (security patrol spec §7.2).
        Op::SecFindings { .. } | Op::SecScan | Op::SecLs { .. } | Op::SecAct { .. } => rapp_net::line::FILES_LINE,
        _ => MAX_LINE,
    }
}

/// How long a request waits for the reply to `op`.
pub fn reply_wait(op: &Op) -> Duration {
    match op {
        Op::TermCmd { cmd, .. } if cmd == "open" || cmd == "resume" => TERM_OPEN_WAIT,
        Op::TermCmd { cmd, .. } if cmd == "host_send" => HOST_SEND_WAIT,
        Op::TermCmd { .. } => TERM_CMD_WAIT,
        Op::AppCmd { .. } => APP_CMD_WAIT,
        Op::ResOpen { .. } => RES_OPEN_WAIT,
        Op::HostAct { .. } => HOST_ACT_WAIT,
        Op::ResLink { .. } => RES_LINK_WAIT,
        // Resource diag's `start` opens a terminal there.
        Op::Diag { act, .. } if act == "start" => TERM_OPEN_WAIT,
        // A command of this computer changes a document there: that one may wait up to 30 s for a person (live documents
        // step 3 spec §6.3).
        Op::DocBy { .. } => DOC_BY_WAIT,
        // A run of the security check asks every computer, each given 20 s; 30 days of a ledger take a while to read.
        Op::SecScan | Op::SecFindings { .. } => HOST_ACT_WAIT,
        _ => REPLY_WAIT,
    }
}

/// `e` came after `op` began to be written: `MaybeSent` for one that goes out once.
fn written(op: &Op, e: anyhow::Error) -> anyhow::Error {
    if op.once() {
        MaybeSent.into()
    } else {
        e
    }
}

/// Whether `e` says that the device did nothing, also when the request was written: it refused us, or was not reached.
fn not_done(e: &anyhow::Error) -> bool {
    is_refusal(e) || e.is::<NotReached>()
}

/// A request that failed with `e` on a direct connection goes another way (None), unless it may have arrived.
fn another_way(e: anyhow::Error) -> Result<Option<Sent>> {
    if e.is::<MaybeSent>() {
        Err(e)
    } else {
        Ok(None)
    }
}

/// The error of a request that failed with `e` on a channel: `why` that one closed, if it did. A request that may have
/// arrived stays `MaybeSent`, unless `why` says that the device did nothing.
fn channel_failure(e: anyhow::Error, why: Option<String>) -> anyhow::Error {
    match why.map(|w| not_reached(anyhow!(w))) {
        Some(w) if !e.is::<MaybeSent>() || not_done(&w) => w,
        _ => e,
    }
}

/// `op` on a new stream of the channel, and the reply; the stream stays open after it.
async fn on_mux(mux: &Mux, op: &Op) -> Result<(MuxStream, Value)> {
    let mut s = mux.open()?;
    let reply = ask(&mut s, op).await?;
    Ok((s, reply))
}

/// Writes `op` on `s`, a stream of its own, and reads the reply.
async fn ask<S: AsyncRead + AsyncWrite + Unpin>(s: &mut S, op: &Op) -> Result<Value> {
    let asked = async {
        write_json(s, op).await?;
        let reply = tokio::time::timeout(reply_wait(op), read_json_max(s, reply_limit(op))).await.map_err(|_| anyhow!("no reply"))??;
        anyhow::Ok(reply)
    };
    asked.await.map_err(|e| written(op, e))
}

/// Runs `tries` at the same time. The first that is Ok wins, and the others are dropped where
/// they are; when none is, every error, in the order of `tries`.
async fn first_ok<T, F>(tries: impl IntoIterator<Item = F>) -> Result<T, Vec<anyhow::Error>>
where
    F: Future<Output = Result<T>>,
{
    let mut running: Vec<Option<Pin<Box<F>>>> = tries.into_iter().map(|f| Some(Box::pin(f))).collect();
    let mut errors: Vec<Option<anyhow::Error>> = running.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        for (slot, error) in running.iter_mut().zip(errors.iter_mut()) {
            let Some(f) = slot else { continue };
            match f.as_mut().poll(cx) {
                Poll::Ready(Ok(t)) => return Poll::Ready(Ok(t)),
                Poll::Ready(Err(e)) => (*slot, *error) = (None, Some(e)),
                Poll::Pending => {}
            }
        }
        if running.iter().any(Option::is_some) {
            Poll::Pending
        } else {
            Poll::Ready(Err(errors.iter_mut().filter_map(Option::take).collect()))
        }
    })
    .await
}

/// `op` on a new stream, and the reply; the stream stays open after it.
async fn exchange(conn: &Connection, op: &Op) -> Result<(Pipe, Value)> {
    let mut s: Pipe = Box::new(bi(conn.open_bi().await?));
    let reply = ask(&mut s, op).await?;
    Ok((s, reply))
}

/// A definite answer of the device (or of the known fingerprint) that retrying cannot change
/// (the hub's `is_refusal`): kept in place of `offline`. A timeout or a lost connection is not one.
/// `password required` and `bad password` are A asking for its password: only the user can answer.
fn is_refusal(e: &anyhow::Error) -> bool {
    refuses(&e.to_string())
}

fn refuses(text: &str) -> bool {
    matches!(text, "not trusted" | "host key mismatch" | "password required" | "bad password")
}

/// The relay's `offline` and `unknown id` as `NotReached`; any other error as it is.
fn not_reached(e: anyhow::Error) -> anyhow::Error {
    match e.to_string().as_str() {
        "offline" => NotReached("offline").into(),
        "unknown id" => NotReached("unknown id").into(),
        _ => e,
    }
}

/// The relay's failure line on a relayed stream comes as an io error whose text is the relay's.
fn relay_failure(e: anyhow::Error) -> anyhow::Error {
    match e.chain().find_map(|c| c.downcast_ref::<std::io::Error>()) {
        Some(io) => anyhow!(io.to_string()),
        None => e,
    }
}

/// `lan` for a private address, `direct` for a public one (the hub's `direct_path`).
fn direct_path(addr: &SocketAddr) -> &'static str {
    if is_private(addr.ip()) {
        "lan"
    } else {
        "direct"
    }
}

/// Where `lan_later` tries a device: `seen` (where a hello from it came from) at the ports of the other
/// addresses and `peer_port`, first; then the known addresses (`lan`) and the relay's, at most `MAX_LAN` of
/// each, in `dial_order`. No address twice.
fn lan_candidates(lan: &[String], relay: &[String], seen: Option<IpAddr>, peer_port: u16) -> Vec<String> {
    let mut known: Vec<String> = Vec::new();
    for a in dial_order(lan).into_iter().take(MAX_LAN).chain(dial_order(relay).into_iter().take(MAX_LAN)) {
        if !known.contains(a) {
            known.push(a.clone());
        }
    }
    let mut out: Vec<String> = Vec::new();
    if let Some(ip) = seen {
        let mut ports: Vec<u16> = known.iter().filter_map(|a| a.parse::<SocketAddr>().ok()).map(|s| s.port()).collect();
        ports.push(peer_port);
        for p in ports {
            let a = SocketAddr::new(ip, p).to_string();
            if !out.contains(&a) && !known.contains(&a) && out.len() < MAX_LAN {
                out.push(a);
            }
        }
    }
    out.extend(known);
    out
}

/// The addresses to try, in order (the hub's `dial_order`): loopback, which on this device is its
/// own service, is skipped when a real address is listed; a list of loopback only is used as is.
fn dial_order(lan: &[String]) -> Vec<&String> {
    let loopback = |a: &String| a.parse::<SocketAddr>().map(|a| a.ip().is_loopback()).unwrap_or(false);
    if lan.iter().any(|a| !loopback(a)) {
        lan.iter().filter(|a| !loopback(a)).collect()
    } else {
        lan.iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{hello_server, Door, Paired, Tries};

    /// A fake device's door: its list stands broken, so B's key alone lets it in.
    fn door(tries: &Tries) -> Door<'_> {
        Door { password: "", tries, wrong_delay: Duration::ZERO, generation: 0 }
    }
    use rapp_net::line::ok;
    use rapp_wire::tls::device_server_config;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::AsyncWriteExt;

    const A_ID: &str = "123456789";

    #[test]
    fn a_lone_forward_goes_at_forward_priority() {
        assert_eq!(priority_of(&Op::Forward { port: 22 }), FORWARD_PRIORITY);
        assert_eq!(priority_of(&Op::ResPut { term: "t".into(), name: "a".into(), size: 1, offset: 0, mtime: 0, again: false }), FORWARD_PRIORITY);
        assert_eq!(priority_of(&Op::ListShares), 0);
        assert_eq!(priority_of(&Op::Ping), 0);
    }

    #[test]
    fn only_a_session_s_list_may_be_a_long_reply() {
        assert_eq!(reply_limit(&Op::ResList { term: "t".into(), dirs: false }), 4 << 20);
        assert_eq!(reply_limit(&Op::ResDir { term: "t".into(), path: "/p".into() }), 8 << 20);
        assert_eq!(reply_limit(&Op::ResGet { term: "t".into(), path: "/p".into(), offset: 0, ui: false }), MAX_LINE);
        assert_eq!(reply_limit(&Op::Ping), MAX_LINE);
        assert_eq!(reply_limit(&Op::HostProfile { avatar: Some("t".into()) }), rapp_net::line::PROFILE_LINE);
    }

    /// The canvas's files and one project file come back in one reply of up to 1 MiB (plan A18), and so may a long list
    /// of canvases; moving a container answers a digest.
    #[test]
    fn canvas_replies_may_be_long() {
        let files = Op::CanvasFiles { project: "p".into(), file: "canvas/a.canvas".into(), digest: None };
        let file = Op::ProjectFile { project: "p".into(), path: "docs/a.md".into() };
        let list = Op::CanvasList { project: "p".into() };
        for op in [&files, &file, &list] {
            assert_eq!(reply_limit(op), rapp_net::line::FILES_LINE, "{op:?}");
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
            assert_eq!(reply_limit(op), rapp_net::line::FILES_LINE, "{op:?}");
        }
        let put = Op::DocPut { term, path, mid: "m".into(), base: String::new(), edit: Some(Default::default()), whole: None, exact: false, redo: None };
        assert_eq!(reply_limit(&put), MAX_LINE);
    }

    /// A reply past 64 KiB to `project_file` is read whole by `ask`, where the same line to a `ping` is refused.
    #[tokio::test]
    async fn a_long_canvas_reply_gets_through() {
        let data = "x".repeat(200 * 1024);
        let line = format!("{}\n", json!({"ok": true, "path": "docs/a.md", "size": 1, "data": data}));
        let file = Op::ProjectFile { project: "p".into(), path: "docs/a.md".into() };
        for (op, whole) in [(&file, true), (&Op::Ping, false)] {
            let (mut a, mut b) = tokio::io::duplex(1 << 21);
            b.write_all(line.as_bytes()).await.unwrap();
            let r = ask(&mut a, op).await;
            assert_eq!(r.is_ok(), whole, "{op:?}");
            if whole {
                assert_eq!(r.unwrap()["data"].as_str().unwrap().len(), 200 * 1024);
            }
        }
    }

    fn term_cmd(cmd: &str) -> Op {
        Op::TermCmd { cmd: cmd.into(), caller: None, args: json!({}) }
    }

    #[test]
    fn a_term_cmd_may_take_long_and_be_long() {
        for (cmd, secs) in [("open", 100), ("resume", 100), ("ls", 25), ("find", 25), ("send", 25), ("read", 25), ("end", 25), ("park", 25)] {
            assert_eq!(reply_wait(&term_cmd(cmd)), Duration::from_secs(secs), "{cmd}");
            assert_eq!(reply_limit(&term_cmd(cmd)), 8 << 20, "{cmd}");
        }
        assert_eq!(reply_wait(&Op::Ping), REPLY_WAIT);
        assert_eq!(reply_wait(&Op::ResList { term: "t".into(), dirs: false }), REPLY_WAIT);
        assert_eq!(reply_wait(&Op::HostAct { act: "restart".into(), parts: None }), Duration::from_secs(60));
        let diag = |act: &str| Op::Diag { act: act.into(), run: None, plan: None, sig: None, tool: None, text: None, via: None };
        assert_eq!(reply_wait(&diag("start")), Duration::from_secs(100), "it opens a terminal there");
        assert_eq!(reply_wait(&diag("apply")), REPLY_WAIT);
        let by = Op::DocBy { by: "claude".into(), term: String::new(), ask: Box::new(Op::DocList) };
        assert_eq!(reply_wait(&by), Duration::from_secs(50));
        assert_eq!(reply_limit(&diag("show")), rapp_net::line::HISTORY_LINE);
    }

    #[test]
    fn an_app_cmd_waits_180_s_and_may_be_as_long_as_a_term_cmd() {
        for verb in ["ls", "send", "wait", "read"] {
            let op = Op::AppCmd { verb: verb.into(), args: json!({}) };
            assert_eq!(reply_wait(&op), Duration::from_secs(180), "{verb}");
            assert_eq!(reply_limit(&op), TERM_CMD_LINE, "{verb}");
        }
    }

    #[test]
    fn why_a_channel_closed_tells_whether_a_once_request_is_unsure() {
        let said = |e: anyhow::Error, why: Option<&str>| channel_failure(e, why.map(String::from)).to_string();
        for why in ["not trusted", "host key mismatch", "password required", "bad password", "offline", "unknown id"] {
            assert_eq!(said(MaybeSent.into(), Some(why)), why);
        }
        for why in [None, Some("eof"), Some("dead"), Some("no reply"), Some("key changed")] {
            assert!(channel_failure(MaybeSent.into(), why.map(String::from)).is::<MaybeSent>(), "{why:?}");
        }
        // Any other request: why it closed, else what failed.
        assert_eq!(said(anyhow!("closed"), Some("eof")), "eof");
        assert_eq!(said(anyhow!("no reply"), None), "no reply");
        assert!(channel_failure(anyhow!("closed"), Some("offline".into())).is::<NotReached>());
    }

    #[test]
    fn only_an_app_that_starts_may_take_longer() {
        assert_eq!(reply_wait(&Op::ResOpen { term: "t".into(), path: "/p".into() }), RES_OPEN_WAIT);
        let link = Op::ResLink { term: "t".into(), path: "/p".into(), base: "b".into(), key: rapp_net::msg::Secret("k".into()), days: 30 };
        assert_eq!(reply_wait(&link), RES_LINK_WAIT);
        assert_eq!(reply_wait(&Op::ResList { term: "t".into(), dirs: false }), REPLY_WAIT);
        assert_eq!(reply_wait(&Op::Ping), REPLY_WAIT);
    }

    /// What the fake device does with a connection.
    #[derive(Clone, Copy)]
    enum Fake {
        /// Welcomes the hello and answers its `ping`, then closes the connection on the next stream.
        FailsAfterHello,
        /// Takes the hello stream and closes the connection without a word.
        Silent,
    }

    /// A `rapp/2` device on `127.0.0.1` trusting `key`, behaving as `how`; its address.
    fn fake_device(key: Key, how: Fake) -> (SocketAddr, quinn::Endpoint, tempfile::TempDir) {
        let home = tempfile::tempdir().unwrap();
        let id = Identity::generate().unwrap();
        let cfg = device_server_config(&id, &[ALPN_DEVICE]).unwrap();
        let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
        let (addr, server, paired) = (ep.local_addr().unwrap(), ep.clone(), Paired::broken(home.path()));
        tokio::spawn(async move {
            while let Some(incoming) = server.accept().await {
                let Ok(conn) = incoming.await else { continue };
                let Ok(pair) = conn.accept_bi().await else { continue };
                let mut pipe: Pipe = Box::new(bi(pair));
                if let Fake::FailsAfterHello = how {
                    let facts = quic_facts(&conn, &id.fp, Role::Server).unwrap();
                    let me = Me { id: A_ID, name: "fake-a", key: Some(&key) };
                    hello_server(&mut pipe, &facts, &me, &paired, &door(&Tries::new())).await.unwrap();
                    assert_eq!(read_json(&mut pipe).await.unwrap()["op"], "ping");
                    write_json(&mut pipe, &ok(json!({}))).await.unwrap();
                    pipe.shutdown().await.unwrap();
                    let _ = conn.accept_bi().await;
                }
                conn.close(0u32.into(), b"fake");
            }
        });
        (addr, ep, home)
    }

    fn outbound() -> Outbound {
        let ep = rapp_net::quic::client_endpoint("127.0.0.1:0".parse().unwrap()).unwrap();
        Outbound::new(ep, Arc::new(Identity::generate().unwrap()), "test-b".into())
    }

    fn not_reached(r: Result<Sent>) -> Option<&'static str> {
        r.err().and_then(|e| e.downcast_ref::<NotReached>().map(|n| n.0))
    }

    #[tokio::test]
    async fn a_lan_link_whose_request_fails_is_dropped_and_the_request_goes_on() {
        let key = Key::new_local();
        let (addr, _ep, _home) = fake_device(key_copy(&key), Fake::FailsAfterHello);
        let out = outbound();
        let lan = [addr.to_string()];
        let to = Target { id: A_ID, lan: &lan, known: None };
        let r = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await;
        assert_eq!(not_reached(r), Some("offline"));
        assert!(out.links.lock().unwrap().is_empty(), "the dead link is still held");
    }

    #[tokio::test]
    async fn a_lan_failure_that_is_not_a_refusal_is_offline() {
        let key = Key::new_local();
        let (addr, _ep, _home) = fake_device(key_copy(&key), Fake::Silent);
        let out = outbound();
        let lan = [addr.to_string()];
        let to = Target { id: A_ID, lan: &lan, known: None };
        let r = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await;
        assert_eq!(not_reached(r), Some("offline"));
        assert!(out.links.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn first_ok_takes_the_first_success_and_else_every_error_in_order() {
        let after = |ms: u64, r: Result<u8, &'static str>| async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            r.map_err(|e| anyhow!(e))
        };
        // the quickest success wins, wherever it stands; a failure before it does not end the wait
        let began = std::time::Instant::now();
        assert_eq!(first_ok([after(5_000, Ok(1)), after(1, Err("a")), after(50, Ok(3))]).await.unwrap(), 3);
        assert!(began.elapsed() < Duration::from_secs(2), "it waited for the slow one");
        let errors = first_ok([after(30, Err("a")), after(1, Err("b"))]).await.unwrap_err();
        assert_eq!(errors.iter().map(|e| e.to_string()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(first_ok::<u8, std::future::Ready<Result<u8>>>([]).await.unwrap_err().is_empty());
    }

    /// Addresses that take packets and never answer, with the sockets that keep them so.
    fn silent(n: usize) -> (Vec<std::net::UdpSocket>, Vec<String>) {
        let socks: Vec<_> = (0..n).map(|_| std::net::UdpSocket::bind("127.0.0.1:0").unwrap()).collect();
        let addrs = socks.iter().map(|s| s.local_addr().unwrap().to_string()).collect();
        (socks, addrs)
    }

    /// A `rapp/2` device on `127.0.0.1` trusting `key` that welcomes every connection and answers
    /// each request on it with ok, or ends the connection at one that `answers` says no to; `ended`
    /// gets a word whenever one of its connections has ended.
    fn welcoming_device(
        key: Key,
        ended: tokio::sync::mpsc::UnboundedSender<()>,
        answers: impl Fn(&Value) -> bool + Send + Sync + 'static,
    ) -> (SocketAddr, quinn::Endpoint, tempfile::TempDir) {
        let home = tempfile::tempdir().unwrap();
        let id = Arc::new(Identity::generate().unwrap());
        let cfg = device_server_config(&id, &[ALPN_DEVICE]).unwrap();
        let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
        let (addr, server) = (ep.local_addr().unwrap(), ep.clone());
        let (key, paired, answers) = (Arc::new(key), Arc::new(Paired::broken(home.path())), Arc::new(answers));
        tokio::spawn(async move {
            while let Some(incoming) = server.accept().await {
                let (id, key, paired, ended, answers) = (id.clone(), key.clone(), paired.clone(), ended.clone(), answers.clone());
                tokio::spawn(async move {
                    if let Ok(conn) = incoming.await {
                        let mut welcomed = false;
                        while let Ok(pair) = conn.accept_bi().await {
                            let mut pipe: Pipe = Box::new(bi(pair));
                            if !welcomed {
                                let facts = quic_facts(&conn, &id.fp, Role::Server).unwrap();
                                let me = Me { id: A_ID, name: "fake-a", key: Some(&key) };
                                if hello_server(&mut pipe, &facts, &me, &paired, &door(&Tries::new())).await.is_err() {
                                    break;
                                }
                                welcomed = true;
                            }
                            if !read_json(&mut pipe).await.is_ok_and(|v| answers(&v)) {
                                break;
                            }
                            let _ = write_json(&mut pipe, &ok(json!({}))).await;
                            let _ = pipe.shutdown().await;
                        }
                    }
                    let _ = ended.send(());
                });
            }
        });
        (addr, ep, home)
    }

    #[tokio::test]
    async fn the_dials_that_did_not_win_are_closed() {
        let key = Key::new_local();
        let (ended_tx, mut ended) = tokio::sync::mpsc::unbounded_channel();
        let (one, _ep1, _home1) = welcoming_device(key_copy(&key), ended_tx.clone(), |_| true);
        let (two, _ep2, _home2) = welcoming_device(key_copy(&key), ended_tx, |_| true);
        let out = outbound();
        let lan = [one.to_string(), two.to_string()];
        let to = Target { id: A_ID, lan: &lan, known: None };
        let sent = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await.unwrap();
        assert_eq!((&sent.reply["ok"], sent.path), (&json!(true), "lan"), "{}", sent.reply);
        // The connection to the other address ends now, not at its idle timeout; the one that won is kept.
        tokio::time::timeout(Duration::from_secs(2), ended.recv()).await.expect("the other dial was not closed").unwrap();
        assert!(tokio::time::timeout(Duration::from_millis(300), ended.recv()).await.is_err(), "the link that won was closed too");
        assert_eq!(out.links.lock().unwrap().len(), 1);
        // and the next request goes on the link that is held
        let again = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await.unwrap();
        assert_eq!((&again.reply["ok"], again.path), (&json!(true), "lan"));
    }

    /// A `welcoming_device` that counts each `term_cmd` in `seen`, and answers it or hangs up.
    fn counting_device(key: &Key, seen: &Arc<AtomicUsize>, answers: bool) -> (SocketAddr, quinn::Endpoint, tempfile::TempDir) {
        let seen = seen.clone();
        welcoming_device(key_copy(key), tokio::sync::mpsc::unbounded_channel().0, move |v: &Value| {
            if v["op"] != "term_cmd" {
                return true;
            }
            seen.fetch_add(1, Ordering::SeqCst);
            answers
        })
    }

    #[tokio::test]
    async fn a_once_request_is_not_sent_again() {
        for (cmd, once) in [("open", true), ("send", true), ("end", true), ("ls", false)] {
            let (key, seen) = (Key::new_local(), Arc::new(AtomicUsize::new(0)));
            let (one, _ep1, _home1) = counting_device(&key, &seen, false);
            let (two, _ep2, _home2) = counting_device(&key, &seen, true);
            let (out, via) = (outbound(), Via { relay: None, key: &key });
            let (first, second) = ([one.to_string()], [two.to_string()]);
            let (first, second) = (Target { id: A_ID, lan: &first, known: None }, Target { id: A_ID, lan: &second, known: None });
            // The link held is to the one that hangs up; the other address would answer.
            out.request(&via, &first, &Op::Ping).await.unwrap();
            let r = out.request(&via, &second, &term_cmd(cmd)).await;
            if once {
                assert!(r.err().expect(cmd).is::<MaybeSent>(), "{cmd}");
                assert_eq!(seen.load(Ordering::SeqCst), 1, "{cmd}");
            } else {
                assert_eq!(r.unwrap().reply["ok"], true, "{cmd}");
                assert_eq!(seen.load(Ordering::SeqCst), 2, "{cmd}");
            }
            // The same on a link dialed for the request itself.
            out.close();
            let r = out.request(&via, &first, &term_cmd(cmd)).await;
            assert_eq!(r.err().expect(cmd).to_string(), if once { "unsure" } else { "offline" }, "{cmd}");
            assert!(out.links.lock().unwrap().is_empty(), "the dead link is still held");
        }
    }

    #[tokio::test]
    async fn a_dead_link_is_found_before_a_once_request() {
        let (key, seen) = (Key::new_local(), Arc::new(AtomicUsize::new(0)));
        let (one, ep1, _home1) = counting_device(&key, &seen, true);
        let (two, _ep2, _home2) = counting_device(&key, &seen, true);
        let (out, via) = (outbound(), Via { relay: None, key: &key });
        let (first, second) = ([one.to_string()], [two.to_string()]);
        out.request(&via, &Target { id: A_ID, lan: &first, known: None }, &Op::Ping).await.unwrap();
        let held = out.links.lock().unwrap()[A_ID].conn.clone();
        ep1.close(0u32.into(), b"gone");
        tokio::time::timeout(Duration::from_secs(2), held.closed()).await.expect("the link did not end");
        let sent = out.request(&via, &Target { id: A_ID, lan: &second, known: None }, &term_cmd("open")).await.unwrap();
        assert_eq!((&sent.reply["ok"], seen.load(Ordering::SeqCst)), (&json!(true), 1));
    }

    #[tokio::test]
    async fn dead_lan_addresses_are_dialed_together() {
        let key = Key::new_local();
        let out = outbound();
        let (_socks, lan) = silent(3);
        let to = Target { id: A_ID, lan: &lan, known: None };
        let began = std::time::Instant::now();
        let r = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await;
        let took = began.elapsed();
        assert_eq!(not_reached(r), Some("offline"));
        assert!(took >= DIRECT_WAIT && took < DIRECT_WAIT * 2, "{took:?}");
    }

    // A device that takes the connection and then says nothing costs `DIRECT_WAIT` too, not `REPLY_WAIT`.
    #[tokio::test]
    async fn a_device_that_never_welcomes_is_given_up_within_the_direct_wait() {
        let key = Key::new_local();
        let id = Identity::generate().unwrap();
        let cfg = device_server_config(&id, &[ALPN_DEVICE]).unwrap();
        let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
        let (addr, server) = (ep.local_addr().unwrap(), ep.clone());
        tokio::spawn(async move {
            let mut held = Vec::new();
            while let Some(incoming) = server.accept().await {
                held.extend(incoming.await);
            }
        });
        let out = outbound();
        let lan = [addr.to_string()];
        let to = Target { id: A_ID, lan: &lan, known: None };
        let began = std::time::Instant::now();
        let r = out.request(&Via { relay: None, key: &key }, &to, &Op::Ping).await;
        let took = began.elapsed();
        assert_eq!(not_reached(r), Some("offline"));
        assert!(took >= DIRECT_WAIT && took < DIRECT_WAIT * 2, "{took:?}");
    }

    #[test]
    fn what_the_relay_said_holds_for_a_while_and_for_the_same_relay_and_key() {
        let at = Instant::now();
        let found = Found { lan: vec![], public: String::new() };
        let l = Looked { at, relay: "relay:1".into(), key_text: "k".into(), found, dead: vec![] };
        assert!(l.holds(at, "relay:1", "k"));
        assert!(l.holds(at + FOUND_KEEP - Duration::from_millis(1), "relay:1", "k"));
        assert!(!l.holds(at + FOUND_KEEP, "relay:1", "k"));
        assert!(!l.holds(at, "relay:2", "k"));
        assert!(!l.holds(at, "relay:1", "another"));
        assert_eq!(FOUND_KEEP, Duration::from_secs(30));
    }

    #[test]
    fn only_definite_answers_are_refusals() {
        for e in ["not trusted", "host key mismatch", "password required", "bad password"] {
            assert!(is_refusal(&anyhow!(e)), "{e}");
        }
        for e in ["no reply", "timed out", "connection lost", "bad reply"] {
            assert!(!is_refusal(&anyhow!(e)), "{e}");
        }
    }

    /// A relay that cannot be reached is noted (and told once), and an endpoint that may moves to a new UDP port, at
    /// most once in `REBIND_EVERY`; one that may not stays where it is (service-down spec §5).
    #[tokio::test]
    async fn a_relay_that_does_not_answer_is_noted_and_moves_the_port() {
        let key = Key { relay: Some([7; 16]), root: [1; 16] };
        for rebind in [true, false] {
            let ep = rapp_net::quic::client_endpoint("127.0.0.1:0".parse().unwrap()).unwrap();
            let mut out = Outbound::new(ep.clone(), Arc::new(Identity::generate().unwrap()), "test-b".into());
            if rebind {
                out = out.with_rebind();
            }
            let told = Arc::new(Mutex::new(Vec::<Option<String>>::new()));
            let t = told.clone();
            out.on_relay(Arc::new(move |e: Option<&str>| t.lock().unwrap().push(e.map(str::to_string))));
            assert_eq!(out.relay_health(), None);
            let before = ep.local_addr().unwrap().port();
            let e = out.check_relay("nosuch.invalid:22028", &key).await.unwrap_err();
            assert!(e.to_string().starts_with("relay unreachable"), "{e:#}");
            assert!(out.relay_failing());
            let moved = ep.local_addr().unwrap().port();
            assert_eq!(moved != before, rebind, "rebind {rebind}");
            // The same failure again: not told again, and not moved again so soon.
            out.check_relay("nosuch.invalid:22028", &key).await.unwrap_err();
            assert_eq!(ep.local_addr().unwrap().port(), moved);
            let told = told.lock().unwrap().clone();
            assert_eq!(told.len(), 1, "{told:?}");
            assert!(told[0].as_deref().is_some_and(|e| e.starts_with("relay unreachable")));
        }
    }

    #[test]
    fn the_lan_is_tried_where_the_hello_came_from_first_then_where_it_is_known() {
        let s = |v: &[&str]| v.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        let ip: IpAddr = "192.168.9.241".parse().unwrap();
        // Known only by an old address: the new one, at that port and the default one, comes first.
        assert_eq!(
            lan_candidates(&s(&["192.168.9.50:22028"]), &[], Some(ip), DEFAULT_PEER_PORT),
            s(&["192.168.9.241:22028", "192.168.9.50:22028"])
        );
        // An address known already is not tried twice; the relay's come after the known ones.
        assert_eq!(
            lan_candidates(&s(&["192.168.9.241:22028"]), &s(&["10.0.0.7:4000", "192.168.9.241:22028"]), Some(ip), 22028),
            s(&["192.168.9.241:4000", "192.168.9.241:22028", "10.0.0.7:4000"])
        );
        // No hello: what `reach` tries, loopback left out as there.
        assert_eq!(lan_candidates(&s(&["127.0.0.1:1", "192.168.1.2:3"]), &s(&["192.168.1.2:3"]), None, 22028), s(&["192.168.1.2:3"]));
        assert!(lan_candidates(&[], &[], None, 22028).is_empty());
    }

    #[tokio::test]
    async fn the_same_hello_again_soon_is_no_new_reason() {
        let out = outbound();
        let ip: IpAddr = "192.168.9.241".parse().unwrap();
        out.lan_seen(A_ID, ip);
        out.seen.lock().unwrap().get_mut(A_ID).unwrap().fresh = false;
        out.lan_seen(A_ID, ip);
        assert!(!out.seen.lock().unwrap()[A_ID].fresh, "the same address within SEEN_GAP");
        out.lan_seen(A_ID, "192.168.9.242".parse().unwrap());
        assert!(out.seen.lock().unwrap()[A_ID].fresh, "another address");
    }

    /// `Key` is not `Clone` (on purpose); a copy for the fake device.
    fn key_copy(k: &Key) -> Key {
        Key { relay: k.relay, root: k.root }
    }
}
