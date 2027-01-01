//! rapp-hub (spec §4): B side. JSON-line commands on stdin, events on stdout.
//! Hosts are reached at the addresses saved in `hosts.json` (added as `id@ip`, or by bare ID through
//! the relay), and through the relay when no address answers. A link off the LAN moves to the LAN
//! when it answers (`upgrade`).

mod access;
mod ai_usage;
mod canvas;
mod chat;
mod components;
mod ctx_pm;
mod diag;
mod docs;
mod docs_compare;
mod docs_moved;
mod docs_out;
mod trust;
mod host_profile;
mod host_settings;
mod hosts;
mod labels;
mod lock;
mod link;
mod misses;
mod netmon;
mod pause;
mod peek;
mod ports;
mod presence;
mod push;
mod refusal;
mod screen;
mod register;
mod sec;
mod res;
mod services;
mod session;
mod load;
mod terms;
mod speak;
mod tv;
mod upgrade;
mod watch;

use anyhow::{bail, Context, Result};
use hosts::{Host, Hosts};
use link::Link;
use quinn::Endpoint;
use rapp_net::log::{Log, Lvl};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex, RwLock};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
pub use upgrade::UpgradeTimes;

pub struct Opts {
    pub home: PathBuf,
    pub bin_dir: Option<PathBuf>,
    /// `hub.log` (spec §4.4); `Log::none()` writes nothing.
    pub log: Log,
    /// Presence probe period; None = no probe (tests).
    pub presence_every: Option<std::time::Duration>,
    /// When links off the LAN are tried on it.
    pub upgrade: UpgradeTimes,
    /// The name B introduces itself with; None = this machine's hostname.
    pub name: Option<String>,
    /// This hub owns `service.json`'s relay and key (iOS: no service process), so `access` and
    /// `set_access` work. Off: they are refused.
    pub owns_access: bool,
    /// Windowed sessions are refused; only `open` with `embed` works.
    pub embed_only: bool,
    /// Dial both address families (read by the dialer).
    pub dual_stack: bool,
    /// Where `hub.log` and `service.log` are read for the `logs` command; None: `logs` without `id` is refused.
    pub log_dir: Option<PathBuf>,
    /// The local ports of other devices' shares, listened on by this hub (first, how many): an
    /// app with no service (iOS). None: the service on this machine has them (a PC).
    pub map_ports: Option<(u16, u16)>,
    /// While `presence` is paused (the app is in the background), the hub holds no connection and
    /// dials none (Android spec §2.3): every loop waits, the cached links, the relay and the share
    /// connections are closed, and the host watches stop. Off: only the presence probe skips its ticks.
    pub quiet_paused: bool,
    /// The GUI tells which devices the user folded (`folded`, SF-261212-11): what the hub does on its own (the presence
    /// round, the ask for shares) first waits for that list, at most [`FOLDED_WAIT`], so a device folded in an earlier
    /// run is not dialed at start. Off (tests, a hub with no GUI): nothing waits.
    pub wait_folded: bool,
    /// Where `wiping.json` and the `public` mark live, outside the data root: `rapp_net::config::platform_config_dir()` on a PC,
    /// the data root's parent in an app with no service (`owns_access`).
    pub marker_dir: PathBuf,
}

/// How long the hub's own rounds wait at start for the GUI's `folded` list ([`Opts::wait_folded`]).
const FOLDED_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// One open session. `tx` is the writer of the client's stdin (None once closed).
pub(crate) struct HubSession {
    tx: Option<tokio::sync::mpsc::UnboundedSender<String>>,
    id: String,
    app: String,
    path: String,
    embed: bool,
}

type Out = Box<dyn AsyncWrite + Unpin + Send>;

/// Everything the hub reads from its home, swapped as one by `set_home`.
pub(crate) struct HomeState {
    /// Where `service.json` (relay, key) and the device key live.
    pub home: PathBuf,
    /// This device's key and certificate, shared with the service on this machine.
    pub identity: Arc<rapp_wire::Identity>,
}

pub(crate) struct Hub {
    /// The home and what is read from it; `set_home` replaces it (hosts swap in `hosts`).
    at: RwLock<HomeState>,
    bin_dir: Option<PathBuf>,
    ep: Endpoint,
    links: Mutex<HashMap<String, Link>>,
    /// The connection to the relay, kept while the settings it was dialed with stand.
    relay: tokio::sync::Mutex<Option<link::RelayCache>>,
    hosts: Hosts,
    out: tokio::sync::Mutex<Out>,
    /// sid → writer of the client's stdin (None once closed).
    sessions: Mutex<HashMap<u64, HubSession>>,
    next_sid: AtomicU64,
    /// sid → reason set by `close` with `reason`, read when the session ends.
    close_why: Mutex<HashMap<u64, String>>,
    /// Hosts the presence probe stopped trying after an auth-type failure, until the user acts on them.
    probe_halt: Mutex<std::collections::HashSet<String>>,
    /// Hosts whose A asked for its password (spec §5.5 「需要密码」): id → its refusal (`password
    /// required`, `bad password`), heard on any hello (a session, a relayed request, a probe), or
    /// `password changed` when A closed a direct connection for that. A probe answers with it
    /// instead of asking, so presence shows the host offline and why even where its probe sends no
    /// hello (the relay's lookup); a hello that gets in clears it. A login generation per host keeps
    /// a hello sent before a login from bringing its refusal back after it.
    refusals: Mutex<refusal::Refusals>,
    /// When each host was last asked at once after a relayed stream to it ended (`Hub::recheck`).
    rechecked: Mutex<HashMap<String, std::time::Instant>>,
    /// Hosts presence reports at once, out of its round (`Hub::presence_now`).
    presence_now: presence::Now,
    /// What the relay said about a host in this run: true = found it, false = `unknown id`.
    /// Probes look a host up only when that is worth a lookup (the relay counts `unknown id`).
    relay_seen: Mutex<HashMap<String, bool>>,
    /// Hosts the relay said `unknown id` of twice running: what asks by itself leaves the relay alone about them for an
    /// hour (security patrol spec §7.3).
    relay_misses: Mutex<misses::Misses>,
    /// When a probe last wrote a `route` line about each host (one in 10 minutes).
    probe_routes: Mutex<misses::RouteGap>,
    /// The LAN addresses each host last reported to the relay (`connect`), tried by the LAN upgrade.
    relay_lan: Mutex<HashMap<String, Vec<String>>>,
    /// When each host off the LAN is tried on it next.
    schedule: Mutex<upgrade::Schedule>,
    times: UpgradeTimes,
    kill: tokio::sync::watch::Sender<bool>,
    log: Log,
    /// B's self-declared name in `auth` (spec §2): this machine's hostname.
    name: RwLock<String>,
    owns_access: bool,
    marker_dir: PathBuf,
    /// A public device whose last run ended without its wipe: `lock_status` says so, and the GUI wipes first.
    wipe_needed: bool,
    embed_only: bool,
    log_dir: Option<PathBuf>,
    dual_stack: bool,
    /// `presence` with `paused`: the probe skips its ticks (and, with `quiet_paused`, all goes quiet).
    paused: tokio::sync::watch::Sender<bool>,
    quiet_paused: bool,
    /// Quiet and past the grace after the pause (`pause`): nothing dials, nothing stays connected.
    hushed: tokio::sync::watch::Sender<bool>,
    /// Bumped on each pause and resume, under this lock: a sweep acts only for the pause it was started by.
    pause_epoch: Mutex<u64>,
    /// One terminal-session watch per online host.
    terms: terms::Watches,
    /// host id → its `watch_labels`.
    labels: terms::Watches,
    /// Android's background alerts (push spec §5).
    alerts: push::Alerts,
    /// host id → its `watch_load`.
    load: load::Watches,
    /// host id → its `watch_components`.
    components: terms::Watches,
    /// host id → its `watch_screen`, for devices that follow the screen.
    screens: screen::Screens,
    /// host id → its `watch_ai_usage`, for devices whose AI usage component is on.
    ai_usage: ai_usage::AiWatches,
    /// The network monitor's level and last event (`netmon`).
    net: netmon::NetState,
    /// Offline hosts a session waits for (`watch`).
    watches: watch::Watches,
    /// The devices the user folded in the GUI (`folded`): nothing the hub does on its own dials them, and no link to
    /// them is kept. A request the GUI makes about one is still answered.
    folded: Mutex<std::collections::HashSet<String>>,
    /// The GUI has said its `folded` list (true from the start without [`Opts::wait_folded`]).
    folded_known: tokio::sync::watch::Sender<bool>,
    /// The local ports of other devices' shares, when this hub has them (`Opts.map_ports`).
    ports: std::sync::OnceLock<Arc<ports::HubPorts>>,
    /// Ids the relay said another device holds, in this run: not registered again (`register`).
    taken: register::Taken,
    /// The relay's list of revoked fingerprints changed on file: `register::tell_revoked` sends the hosts again.
    revoked: Arc<tokio::sync::Notify>,
    /// The files being got from other devices and sent to them (`res`).
    runs: res::Runs,
    /// The open documents that are followed (`docs`).
    docs: docs::Docs,
    /// What the user changed in documents of other devices, until it is there (`docs_out`).
    docs_out: docs_out::Out,
}

pub async fn run<R, W>(opts: Opts, input: R, output: W) -> Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    opts.log.event(Lvl::Info, "hub_start", json!({"version": env!("CARGO_PKG_VERSION")}));
    rapp_net::log::forward_lib_warnings(opts.log.clone());
    let (map_ports, presence_every) = (opts.map_ports, opts.presence_every);
    // Held as long as this hub runs: `rapp wipe` sees the app is open and deletes nothing under it (app-lock R13).
    let _running = lock::hold_running(&opts.home, &opts.log);
    let hub = build(opts, output)?;
    let maps = map_ports.map(|range| {
        let p = ports::start(&hub, range);
        let _ = hub.ports.set(p.clone());
        tokio::spawn(ports::run(hub.clone(), p))
    });
    let probe = presence_every.map(|every| tokio::spawn(presence::run(hub.clone(), every)));
    let upgrade = tokio::spawn(upgrade::run(hub.clone()));
    let netmon = tokio::spawn(netmon::run(hub.clone()));
    let register = tokio::spawn(register::at_start(hub.clone()));
    let revoked = tokio::spawn(register::tell_revoked(hub.clone()));
    let left = tokio::spawn(docs_out::start(hub.clone()));
    let mut lines = BufReader::new(input).lines();
    let read = async {
        while let Some(line) = lines.next_line().await? {
            if line.trim().is_empty() {
                continue;
            }
            // A pause or resume takes effect before the next line is read, so every command after it sees
            // it (the app reopens its sessions right after `presence false`). It never waits on anything.
            if let Some(paused) = presence_paused(&line) {
                hub.set_paused(paused);
                continue;
            }
            // The same for the folded list: a command after it sees it.
            if let Some(ids) = folded_ids(&line) {
                hub.set_folded(ids);
                continue;
            }
            // And for a document: the end of following it finds what it ends.
            if docs::read(&hub, &line) {
                continue;
            }
            let (hub, stop) = (hub.clone(), hub.runs.read(&line));
            tokio::spawn(async move { hub.command(&line, stop).await });
        }
        anyhow::Ok(())
    }
    .await;
    if let Some(p) = probe {
        p.abort();
        let _ = p.await;
    }
    upgrade.abort();
    let _ = upgrade.await;
    netmon.abort();
    let _ = netmon.await;
    register.abort();
    let _ = register.await;
    revoked.abort();
    let _ = revoked.await;
    if let Some(m) = maps {
        m.abort();
        let _ = m.await;
    }
    if let Some(p) = hub.ports.get() {
        p.stop();
    }
    hub.docs.stop_all();
    let _ = left.await;
    hub.docs_out.stop_all();
    read?;
    hub.close_all().await;
    if let Some(c) = hub.relay.lock().await.take() {
        c.conn.close();
    }
    hub.ep.close(0u32.into(), b"hub exit");
    let _ = hub.out.lock().await.shutdown().await;
    Ok(())
}

/// `{"cmd":"presence","paused":bool}`'s `paused`; None for any other line (a malformed `presence` too, which
/// `dispatch` then answers with its error).
fn presence_paused(line: &str) -> Option<bool> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("cmd")?.as_str()? != "presence" {
        return None;
    }
    v.get("paused")?.as_bool()
}

/// `{"cmd":"folded","ids":[…]}`'s ids; None for any other line (a malformed `folded` too, which `dispatch` then
/// answers with its error).
fn folded_ids(line: &str) -> Option<std::collections::HashSet<String>> {
    let v: Value = serde_json::from_str(line).ok()?;
    if v.get("cmd")?.as_str()? != "folded" {
        return None;
    }
    v.get("ids")?.as_array()?.iter().map(|id| id.as_str().map(str::to_string)).collect()
}

/// The hub's state, before any of its loops runs.
fn build<W>(opts: Opts, output: W) -> Result<Arc<Hub>>
where
    W: AsyncWrite + Unpin + Send + 'static,
{
    let identity = Arc::new(rapp_wire::Identity::load_or_create(&opts.home, "device").context("device key")?);
    let wipe_needed = lock::public_at_start(&opts.marker_dir, &opts.log);
    Ok(Arc::new(Hub {
        at: RwLock::new(HomeState { home: opts.home.clone(), identity }),
        ep: if opts.dual_stack {
            rapp_net::quic::client_endpoint_dual()?
        } else {
            rapp_net::quic::client_endpoint(([0, 0, 0, 0], 0).into())?
        },
        links: Default::default(),
        relay: Default::default(),
        hosts: Hosts::load(&opts.home)?,
        out: tokio::sync::Mutex::new(Box::new(output)),
        sessions: Default::default(),
        next_sid: AtomicU64::new(sid_seed()),
        close_why: Default::default(),
        probe_halt: Default::default(),
        refusals: Default::default(),
        rechecked: Default::default(),
        presence_now: Default::default(),
        relay_seen: Default::default(),
        relay_misses: Default::default(),
        probe_routes: Default::default(),
        relay_lan: Default::default(),
        schedule: Mutex::new(upgrade::Schedule::new(opts.upgrade)),
        times: opts.upgrade,
        kill: tokio::sync::watch::channel(false).0,
        bin_dir: opts.bin_dir,
        log: opts.log,
        name: RwLock::new(opts.name.clone().unwrap_or_else(rapp_net::config::hostname)),
        owns_access: opts.owns_access,
        marker_dir: opts.marker_dir,
        wipe_needed,
        embed_only: opts.embed_only,
        log_dir: opts.log_dir,
        dual_stack: opts.dual_stack,
        paused: tokio::sync::watch::channel(false).0,
        quiet_paused: opts.quiet_paused,
        hushed: tokio::sync::watch::channel(false).0,
        pause_epoch: Mutex::new(0),
        terms: Default::default(),
        labels: Default::default(),
        alerts: Default::default(),
        load: Default::default(),
        components: Default::default(),
        screens: Default::default(),
        ai_usage: Default::default(),
        net: Default::default(),
        watches: Default::default(),
        folded: Default::default(),
        folded_known: tokio::sync::watch::channel(!opts.wait_folded).0,
        ports: Default::default(),
        taken: Default::default(),
        revoked: Default::default(),
        runs: Default::default(),
        docs: Default::default(),
        docs_out: Default::default(),
    }))
}

impl Hub {
    /// The user folded `id` in the GUI: the hub leaves it alone.
    pub(crate) fn folded(&self, id: &str) -> bool {
        self.folded.lock().unwrap().contains(id)
    }

    /// Returns once the GUI has said which devices are folded, or after [`FOLDED_WAIT`].
    pub(crate) async fn folded_ready(&self) {
        let mut known = self.folded_known.subscribe();
        let _ = tokio::time::timeout(FOLDED_WAIT, known.wait_for(|k| *k)).await;
    }

    /// `{"cmd":"folded"}`: exactly `ids` are folded now. Each newly folded one is let go of: the wait for it
    /// (`watch`), its watches, its cached link and its LAN tries. Sessions on its link keep it until the GUI closes them.
    /// One taken off the list is dialed again by the next presence round, or at once by the GUI's 「重连」.
    fn set_folded(self: &Arc<Self>, ids: std::collections::HashSet<String>) {
        let new: Vec<String> = {
            let mut folded = self.folded.lock().unwrap();
            let new = ids.difference(&folded).cloned().collect();
            *folded = ids;
            new
        };
        self.folded_known.send_replace(true);
        for id in new {
            self.log.event(Lvl::Info, "folded", json!({"id": id}));
            watch::set(self, &id, false);
            self.uncache(&id);
            self.schedule.lock().unwrap().remove(&id);
            let hub = self.clone();
            tokio::spawn(async move {
                // Not if it was opened again meanwhile: its new watches stay.
                if hub.folded(&id) {
                    hub.stop_watches(&id).await;
                }
            });
        }
    }

    /// Writes one event line, echoing `req` when given.
    async fn emit(&self, mut v: Value, req: &Option<Value>) {
        if let Some(r) = req {
            v["req"] = r.clone();
        }
        let mut out = self.out.lock().await;
        let _ = out.write_all(format!("{v}\n").as_bytes()).await;
        let _ = out.flush().await;
    }

    /// The home and the device identity, read together so that one operation never mixes two homes.
    pub(crate) fn at_home(&self) -> (PathBuf, Arc<rapp_wire::Identity>) {
        let at = self.at.read().unwrap();
        (at.home.clone(), at.identity.clone())
    }

    /// Moves to a new home: its device identity, its hosts, and (read per connect) its relay and key.
    /// On error nothing changes. The relay connection, dialed as the old device, is closed; cached
    /// host links are dropped from the cache (sessions on them keep running) so the next request
    /// connects as the new device; LAN tries planned for the old hosts are dropped too.
    async fn set_home(&self, dir: &std::path::Path) -> Result<()> {
        let identity = Arc::new(rapp_wire::Identity::load_or_create(dir, "device").context("device key")?);
        self.hosts.reload(dir)?;
        *self.at.write().unwrap() = HomeState { home: dir.to_path_buf(), identity };
        if let Some(c) = self.relay.lock().await.take() {
            c.conn.close();
        }
        self.links.lock().unwrap().clear();
        self.probe_halt.lock().unwrap().clear();
        self.refusals.lock().unwrap().clear();
        self.rechecked.lock().unwrap().clear();
        self.relay_seen.lock().unwrap().clear();
        self.relay_misses.lock().unwrap().clear();
        self.probe_routes.lock().unwrap().clear();
        self.relay_lan.lock().unwrap().clear();
        self.schedule.lock().unwrap().clear();
        Ok(())
    }

    /// The host list changed: the devices are asked for their shares again.
    fn poke_ports(&self) {
        if let Some(p) = self.ports.get() {
            p.poke();
        }
    }

    /// The name B introduces itself with.
    fn me(&self) -> Option<String> {
        Some(self.name())
    }

    /// The name B introduces itself with now (`set_name` changes it).
    fn name(&self) -> String {
        self.name.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn check_owns_access(&self) -> Result<()> {
        if !self.owns_access {
            bail!("service owns access");
        }
        Ok(())
    }

    fn host(&self, id: &str) -> Result<Host> {
        self.hosts.get(id).context("unknown host")
    }

    fn hosts_event(&self) -> Value {
        // `me` is this app's own fingerprint, so the GUI can tell which listed device is itself.
        let (home, identity) = self.at_home();
        let me = identity.fp.to_string();
        // A host the relay revoked is `"revoked": true` (P4 plan design 3).
        let hosts = self.hosts.summary_marked(&crate::register::revoked_on_file(&home));
        json!({"event":"hosts","hosts":hosts,"me":me,"name":self.name(),"version":env!("CARGO_PKG_VERSION")})
    }

    /// `stop`: what `Runs::read` gave for the line.
    async fn command(self: &Arc<Self>, line: &str, stop: Option<res::Stop>) {
        let (v, req) = match serde_json::from_str::<Value>(line) {
            Ok(v) => {
                let req = v.get("req").cloned();
                (v, req)
            }
            Err(e) => return self.emit(json!({"event":"error","error":format!("bad json: {e}")}), &None).await,
        };
        match self.dispatch(&v, &req, stop).await {
            Ok(Some(ev)) => self.emit(ev, &req).await,
            Ok(None) => {}
            Err(e) => self.emit(error_event(&e), &req).await,
        }
    }

    /// The reply event, or None when the command emits its own (`open`) or none (`close`).
    async fn dispatch(self: &Arc<Self>, v: &Value, req: &Option<Value>, stop: Option<res::Stop>) -> Result<Option<Value>> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).with_context(|| format!("missing {k}"));
        Ok(Some(match v.get("cmd").and_then(Value::as_str) {
            Some("hosts") => self.hosts_event(),
            Some("add_host") => {
                let password = v.get("password").and_then(Value::as_str);
                let ev = self.add_host(s("id")?, password).await?;
                self.poke_ports();
                ev
            }
            // What a pasted connect string names, before anything is dialed (the app shows the name).
            Some("read_connect") => {
                let c = rapp_wire::Connect::decode(s("text")?)?;
                json!({"event":"connect_read","id":c.id,"name":c.name})
            }
            Some("add_connect") => {
                let ev = self.add_connect(s("text")?).await?;
                self.poke_ports();
                ev
            }
            Some("login_host") => {
                let ev = self.login_host(s("id")?, s("password")?).await?;
                // Shares to the host may get through now.
                self.poke_ports();
                ev
            }
            Some("remove_host") => {
                let id = s("id")?;
                self.hosts.remove(id)?;
                self.forget(id);
                self.alerts.forget(id);
                self.refusals.lock().unwrap().forget(id);
                self.rechecked.lock().unwrap().remove(id);
                // Its LAN tries go too, even one held after a failed move (`forget` keeps those).
                self.schedule.lock().unwrap().remove(id);
                self.poke_ports();
                self.hosts_event()
            }
            Some("set_route") => {
                let route = match s("route")? {
                    "relay" => Some("relay".to_string()),
                    "auto" => None,
                    _ => bail!("bad route"),
                };
                let id = s("id")?;
                self.host(id)?;
                self.hosts.set_route(id, route.clone())?;
                self.log.msg(Lvl::Info, format_args!("{id}: route {}", route.as_deref().unwrap_or("auto")));
                if route.is_some() {
                    // Requests leave the old link now; this one builds the relay link (and its `path` event).
                    self.uncache(id);
                    let (hub, id) = (self.clone(), id.to_string());
                    tokio::spawn(async move {
                        let Some(host) = hub.hosts.get(&id) else { return };
                        if let Err(e) = hub.request(&host, &Op::Ping).await {
                            hub.log.msg(Lvl::Warn, format_args!("{id} via relay: {e:#}"));
                        }
                    });
                } else {
                    self.upgrade_now(id);
                }
                self.hosts_event()
            }
            Some("route_failed") => {
                // A session did not reopen on the LAN: leave the host where it is for a while.
                self.schedule.lock().unwrap().failed_move(s("id")?, std::time::Instant::now());
                return Ok(None);
            }
            Some("set_name") => {
                // Only the running copy: on a phone or pad the app writes `service.json`.
                let name = s("name").ok().and_then(rapp_net::name::clean_device_name).context("bad name")?;
                *self.name.write().unwrap_or_else(|e| e.into_inner()) = name.clone();
                if let Some(p) = self.ports.get() {
                    p.set_name(&name);
                }
                json!({"event":"name_set"})
            }
            Some("set_home") => {
                self.set_home(std::path::Path::new(s("dir")?)).await?;
                docs_out::start(self.clone()).await;
                json!({"event":"home_set"})
            }
            Some("apps") => {
                let id = s("id")?;
                let host = self.host(id)?;
                // 「重连」: not over the link there is.
                let fresh = v.get("fresh").and_then(Value::as_bool).unwrap_or(false);
                if fresh {
                    self.start_over(id).await;
                }
                let answer = self.request(&host, &Op::ListApps).await;
                if fresh {
                    // Its watches start again now, not at the next round.
                    self.presence_now(id);
                }
                let (_, r, path) = answer?;
                // Kept for the host's mark while it is offline; failing to save it never fails the list.
                if let Some(os) = valid_os(&r["os"]) {
                    if let Err(e) = self.hosts.set_os(id, os) {
                        self.log.msg(Lvl::Warn, format_args!("{id}: cannot save host os: {e:#}"));
                    }
                }
                screen::note_apps(self, &host, &r);
                apps_event(id, path, &r)
            }
            Some("installed") => {
                // The apps installed on a Mac, running or not (plan 2026-12-04-rapp-installed-apps); asked only of a
                // host whose `apps` capabilities carry `installed`.
                let id = s("id")?;
                let (_, r, _) = self.request(&self.host(id)?, &Op::ListInstalled).await?;
                json!({"event":"installed","id":id,"apps":r["apps"]})
            }
            Some("logs") => {
                let q: rapp_net::logq::LogQuery = serde_json::from_value(v.clone()).context("bad logs query")?;
                let (mut ev, r) = match v.get("id") {
                    Some(id) if !id.is_string() => bail!("bad id"),
                    Some(id) => {
                        let id = id.as_str().unwrap_or_default();
                        let (_, r, _) = self.request(&self.host(id)?, &Op::Logs(q)).await?;
                        (json!({"event":"logs","id":id}), r)
                    }
                    None => {
                        let dir = self.log_dir.clone().context("no log dir")?;
                        let r = tokio::task::spawn_blocking(move || rapp_net::logq::query(&dir, &q, std::time::SystemTime::now()))
                            .await?;
                        (json!({"event":"logs"}), r)
                    }
                };
                // Only the query's fields: not `ok`, nor anything a peer might add.
                // A new reply key of `logq::query` must be added here or the GUI
                // never sees it; a new query key must be a `LogQuery` field (the
                // parse above drops any other) to reach this device or a peer.
                for k in ["events", "again", "more", "older", "newer", "gap", "counts", "latest", "launchd"] {
                    if let Some(x) = r.get(k) {
                        ev[k] = x.clone();
                    }
                }
                ev
            }
            Some("open") => {
                let embed = v.get("embed").and_then(Value::as_bool).unwrap_or(false);
                let reconnect = v.get("reconnect").and_then(Value::as_bool).unwrap_or(false);
                let app = s("app")?;
                if self.embed_only && !embed {
                    bail!("sessions open embedded only");
                }
                if rapp_term::id::is_term(app) && !embed {
                    bail!("terminal sessions open embedded only");
                }
                // Opt-in: only a GUI that knows the device follows the screen asks for it.
                let follow = v.get("follow").and_then(Value::as_bool).unwrap_or(false);
                self.open(s("id")?, app, embed, reconnect, follow, req).await?;
                return Ok(None);
            }
            Some("close") => {
                let why = parse_close_reason(v)?;
                self.close(v.get("sid").and_then(Value::as_u64).context("missing sid")?, why)?;
                return Ok(None);
            }
            Some("focus") => {
                self.focus(v.get("sid").and_then(Value::as_u64).context("missing sid")?)?;
                return Ok(None);
            }
            Some("note") => {
                let sid = v.get("sid").and_then(Value::as_u64).context("missing sid")?;
                let what = v.get("what").and_then(Value::as_str).filter(|w| ["detach", "attach"].contains(w));
                let (Some(what), Some(windows)) = (what, v.get("windows").and_then(Value::as_u64)) else {
                    bail!("bad note");
                };
                self.note(sid, what, windows)?;
                return Ok(None);
            }
            Some("access") => {
                self.check_owns_access()?;
                access::read(&self.at_home().0, &self.name())
            }
            Some("set_access") => {
                self.check_owns_access()?;
                let home = self.at_home().0;
                access::write(&home, s("relay")?, s("key")?)?;
                self.log.msg(Lvl::Info, format_args!("access set (relay and key)"));
                // The relay link was dialed with the old settings: dial again now.
                self.net_suspect();
                access::read(&home, &self.name())
            }
            Some("presence") => {
                let paused = v.get("paused").and_then(Value::as_bool).context("missing paused")?;
                self.set_paused(paused);
                return Ok(None);
            }
            // A good one never gets here (`docs::read`).
            Some("doc_watch") => {
                res::asked(self, v)?;
                bail!("bad doc_watch");
            }
            Some(c @ ("doc_do" | "doc_out" | "doc_drop" | "doc_read")) => Box::pin(docs_out::command(self, c, v)).await?,
            Some("doc_hold") => {
                Box::pin(docs_out::hold(self, v)).await?;
                return Ok(None);
            }
            Some(c @ ("doc_where" | "doc_switch" | "doc_behind")) => Box::pin(docs_moved::command(self, c, v)).await?,
            // A well-formed one never gets here (`folded_ids`).
            Some("folded") => bail!("bad ids"),
            Some("net") => self.net_event(),
            Some("watch") => {
                let on = v.get("on").and_then(Value::as_bool).context("missing on")?;
                watch::set(self, s("id")?, on);
                return Ok(None);
            }
            Some("net_suspect") => {
                self.net_suspect();
                return Ok(None);
            }
            Some("net_changed") => {
                self.net_changed();
                return Ok(None);
            }
            Some("load") => load::command(self, v).await?,
            Some(c @ ("components" | "set_component")) => components::command(self, c, v).await?,
            Some(c @ ("trust" | "set_trust" | "set_approve")) => trust::command(self, c, v).await?,
            Some(c @ ("ai_usage_tasks" | "ai_usage_daily" | "ai_usage_refresh" | "ai_usage_link" | "ai_usage_clear")) => {
                ai_usage::command(self, c, v).await?
            }
            Some(
                c @ ("terms" | "open_term" | "rename_term" | "end_term" | "reply_term" | "restore_terms" | "forget_terms"
                | "set_term_apps" | "park_term" | "resume_term" | "ended_terms" | "term_record" | "risk_term" | "adopt_term"
                | "clean_terms" | "clean_undo"),
            ) => {
                terms::command(self, c, v).await?
            }
            Some("hand_over") => screen::hand_over(self, v).await?,
            Some(c @ ("set_label" | "reset_label")) => labels::command(self, c, v).await?,
            Some("push_reg") => push::reg(self, v).await?,
            Some("push_open") => push::open(v),
            Some("alerts") => push::alerts(self, v)?,
            Some("peek") => peek::command(self, v).await?,
            Some("host_profile") => host_profile::command(self, v).await?,
            Some(c @ ("host_get" | "host_set" | "host_init" | "host_cron" | "host_act")) => host_settings::command(self, c, v).await?,
            Some("diag") => diag::command(self, v).await?,
            Some("chat") => chat::command(self, v).await?,
            Some(c @ ("sec_ls" | "sec_scan" | "sec_act")) => sec::command(self, c, v).await?,
            Some(c @ ("canvas_derive" | "canvas_diff" | "canvas_list" | "canvas_files" | "project_file" | "canvas_place")) => {
                canvas::command(self, c, v).await?
            }
            Some(c @ ("ctx_pm_read" | "ctx_pm_change" | "ctx_gardener_change")) => ctx_pm::command(c, v)?,
            Some(c @ ("tv_now" | "tv_change")) => tv::command(c, v)?,
            Some("speak_clean") => speak::command(v),
            Some("res_ls") => res::list(self, v).await?,
            // On the heap: with all they wait for, a debug build ran out of stack polling them.
            Some("res_get") => Box::pin(res::get(self, v, stop.unwrap_or_default())).await?,
            Some("res_preview") => Box::pin(res::preview(self, v, stop.unwrap_or_default())).await?,
            Some("res_open") => res::open(self, v).await?,
            Some("res_dir") => res::dir(self, v).await?,
            Some("res_find") => res::find(self, v).await?,
            Some("res_link") => res::link(self, v).await?,
            Some("res_put") => res::put(self, v, stop.unwrap_or_default()).await?,
            Some("res_stop") => res::stop(self, v)?,
            Some("set_service") => services::command(self, v).await?,
            Some(c @ ("lease" | "unlease")) => {
                let Some(ports) = self.ports.get() else { bail!("no ports") };
                let (id, port) = (s("id")?, map_port(v)?);
                let ev = if c == "lease" {
                    let proto = s("proto").ok().filter(|p| matches!(*p, "http" | "https")).context("bad proto")?;
                    let term = v.get("term").and_then(Value::as_str);
                    let (local, temp) = ports.lease(id, port, proto, term).await.map_err(|e| anyhow::anyhow!("{}", e.as_str()))?;
                    json!({"event":"lease","id":id,"port":port,"local":local,"temp":temp})
                } else {
                    let was = ports.unlease(id, port).await.map_err(|e| anyhow::anyhow!("{}", e.as_str()))?;
                    json!({"event":"unlease","id":id,"port":port,"was":was})
                };
                // The answer first, then the table as it is now: no wait for the next round.
                self.emit(ev, req).await;
                ports.tell(self).await;
                return Ok(None);
            }
            Some("no_lock") => services::no_lock(self, v).await?,
            Some(
                c @ ("lock_status" | "lock_setup" | "lock_check" | "lock_quick_passed" | "lock_change" | "lock_off" | "lock_owner"
                | "lock_quick" | "wipe"),
            ) => lock::command(self, c, v).await?.context("no answer")?,
            _ => bail!("unknown cmd"),
        }))
    }
}

/// The `port` of `lease`/`unlease`: 1-65535.
/// The `error` event: the error's words, plus the `code` and `args` the app says them by in its language when the
/// error is a [`rapp_applock::Said`] and nothing was added to its words (i18n spec §2.3).
fn error_event(e: &anyhow::Error) -> Value {
    let error = format!("{e:#}");
    let mut ev = json!({"event":"error","error":error});
    if let Some(s) = e.downcast_ref::<rapp_applock::Said>().filter(|s| s.text == error) {
        ev["code"] = json!(s.code);
        ev["args"] = s.args.clone();
    }
    ev
}

fn map_port(v: &Value) -> Result<u16> {
    v.get("port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok()).filter(|&p| p != 0).context("bad port")
}

/// The `reason` of `close`: none, `user` or `background` (the app left the foreground).
fn parse_close_reason(v: &Value) -> Result<Option<&'static str>> {
    match v.get("reason") {
        None | Some(Value::Null) => Ok(None),
        Some(r) if r == "user" => Ok(Some("user")),
        Some(r) if r == "background" => Ok(Some("background")),
        Some(_) => bail!("bad reason"),
    }
}

/// Where this hub's sids start: the wall clock in ms. Sids only need to be unique per GUI launch,
/// and the GUI keeps old sids across 「重启服务」; starting from the clock keeps a restarted hub
/// from reusing them.
fn sid_seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// The `apps` event for host [id]: its apps, plus what newer hosts add to the reply (missing
/// permissions, capabilities, and their rapp version). `resident` / `prelogin` come from a
/// system-mode service, Windows or macOS (`rapp-daemon`); Linux and user mode leave them out.
fn apps_event(id: &str, path: &str, r: &Value) -> Value {
    let mut ev = json!({"event":"apps","id":id,"path":path,"apps":r["apps"]});
    // Only newer macOS hosts report what they are missing.
    if r["permissions"].is_object() {
        ev["permissions"] = r["permissions"].clone();
    }
    if r["capabilities"].is_object() {
        ev["capabilities"] = r["capabilities"].clone();
    }
    if r["version"].as_str().is_some_and(|v| !v.is_empty()) {
        ev["version"] = r["version"].clone();
    }
    if let Some(os) = valid_os(&r["os"]) {
        ev["os"] = os.into();
    }
    if let Some(resident) = r["resident"].as_str().filter(|s| matches!(*s, "system" | "user")) {
        ev["resident"] = resident.into();
    }
    if r["prelogin"] == true {
        ev["prelogin"] = json!(true);
    }
    ev
}

/// A host's `os` worth keeping: a short non-empty string. Which values mean what is the GUI's business.
fn valid_os(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 32)
}

#[cfg(test)]
mod reason_tests {
    use super::parse_close_reason;
    use serde_json::json;

    #[test]
    fn close_reason_accepts_user_and_background() {
        assert_eq!(parse_close_reason(&json!({})).unwrap(), None);
        assert_eq!(parse_close_reason(&json!({"reason":null})).unwrap(), None);
        assert_eq!(parse_close_reason(&json!({"reason":"user"})).unwrap(), Some("user"));
        assert_eq!(parse_close_reason(&json!({"reason":"background"})).unwrap(), Some("background"));
        assert!(parse_close_reason(&json!({"reason":"x"})).is_err());
    }
}

#[cfg(test)]
mod sid_tests {
    use super::sid_seed;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Sids continue from the wall clock in ms, so a restarted hub never hands out a sid the
    /// GUI still holds from before the restart.
    #[test]
    fn sid_seed_is_wall_clock_millis() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
        let seed = sid_seed();
        assert!(seed + 1000 >= now && seed <= now + 1000, "seed {seed} vs now {now}");
        // Stays exact as a JSON number / Dart int.
        assert!(seed < (1u64 << 53));
    }
}

#[cfg(test)]
mod apps_event_tests {
    use super::{apps_event, valid_os};
    use serde_json::json;

    #[test]
    fn apps_event_copies_version() {
        let ev = apps_event("m1", "lan", &json!({"apps": [], "version": "0.14.8", "capabilities": {"ports": true}}));
        assert_eq!(ev["event"], "apps");
        assert_eq!(ev["version"], "0.14.8");
        assert_eq!(ev["capabilities"]["ports"], true);
        let ev = apps_event("m1", "lan", &json!({"apps": []}));
        assert!(ev.get("version").is_none());
        assert!(ev.get("capabilities").is_none());
        let ev = apps_event("m1", "lan", &json!({"apps": [], "version": ""}));
        assert!(ev.get("version").is_none());
    }

    #[test]
    fn apps_event_copies_a_sane_os_only() {
        let ev = apps_event("m1", "lan", &json!({"apps": [], "os": "omarchy"}));
        assert_eq!(ev["os"], "omarchy");
        assert!(apps_event("m1", "lan", &json!({"apps": []})).get("os").is_none());
        for bad in [json!(""), json!(7), json!({"x": 1}), json!("x".repeat(33))] {
            let ev = apps_event("m1", "lan", &json!({"apps": [], "os": bad}));
            assert!(ev.get("os").is_none(), "{bad}");
        }
        assert_eq!(valid_os(&json!("x".repeat(32))), Some("x".repeat(32).as_str()));
    }

    #[test]
    fn hub_forwards_resident_and_prelogin() {
        let ev = apps_event(
            "w1",
            "lan",
            &json!({"apps": [], "os": "windows", "resident": "user", "prelogin": true}),
        );
        assert_eq!(ev["resident"], "user");
        assert_eq!(ev["prelogin"], true);

        let sys = apps_event("w2", "relay", &json!({"apps": [], "resident": "system"}));
        assert_eq!(sys["resident"], "system");
        assert!(sys.get("prelogin").is_none());

        // macOS system mode carries them too.
        let mac_sys = apps_event("m2", "lan", &json!({"apps": [], "os": "macos", "resident": "system", "prelogin": true}));
        assert_eq!((&mac_sys["resident"], &mac_sys["prelogin"]), (&json!("system"), &json!(true)));

        // Invalid values, or replies without the keys (Linux, macOS user mode), gain no extra keys.
        let mac = apps_event("m1", "lan", &json!({"apps": [], "os": "macos"}));
        assert!(mac.get("resident").is_none());
        assert!(mac.get("prelogin").is_none());
        let bad = apps_event("w3", "lan", &json!({"apps": [], "resident": "admin", "prelogin": false}));
        assert!(bad.get("resident").is_none());
        assert!(bad.get("prelogin").is_none());
    }
}

#[cfg(test)]
mod folded_tests {
    use crate::{Opts, UpgradeTimes};
    use std::collections::HashSet;

    fn hub(dir: &std::path::Path) -> std::sync::Arc<crate::Hub> {
        std::fs::write(dir.join("hosts.json"), r#"[{"id":"h1","name":"h1"},{"id":"h2","name":"h2"}]"#).unwrap();
        let opts = Opts {
            home: dir.to_path_buf(),
            bin_dir: None,
            log: rapp_net::log::Log::none(),
            presence_every: None,
            upgrade: UpgradeTimes::default(),
            name: Some("Tab".into()),
            owns_access: true,
            embed_only: true,
            dual_stack: false,
            log_dir: None,
            map_ports: None,
            quiet_paused: false,
            wait_folded: true,
            marker_dir: dir.join("config"),
        };
        crate::build(opts, tokio::io::sink()).unwrap()
    }

    /// The sessions of a device end because it was folded: no relayed hello goes after them (`recheck`); one that is
    /// open is still asked.
    #[tokio::test]
    async fn a_folded_device_is_not_rechecked() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());
        hub.set_folded(HashSet::from(["h1".to_string()]));
        hub.recheck("h1");
        hub.recheck("h2");
        let asked = hub.rechecked.lock().unwrap().keys().cloned().collect::<HashSet<_>>();
        assert_eq!(asked, HashSet::from(["h2".to_string()]));
    }

    /// Folding lets go of what the hub holds for the device (its watches); the list said once is what start waits for.
    #[tokio::test]
    async fn folding_stops_the_watches_and_ends_the_wait_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let hub = hub(dir.path());
        assert!(tokio::time::timeout(std::time::Duration::from_millis(200), hub.folded_ready()).await.is_err(), "start did not wait");
        hub.load.0.lock().unwrap().insert("h1".into(), crate::terms::Watch::Unsupported);
        hub.load.0.lock().unwrap().insert("h2".into(), crate::terms::Watch::Unsupported);
        hub.set_folded(HashSet::from(["h1".to_string()]));
        tokio::time::timeout(std::time::Duration::from_millis(200), hub.folded_ready()).await.expect("still waiting after the list");
        for _ in 0..50 {
            if !hub.load.0.lock().unwrap().contains_key("h1") {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let left = hub.load.0.lock().unwrap().keys().cloned().collect::<HashSet<_>>();
        assert_eq!(left, HashSet::from(["h2".to_string()]), "the folded device's watch stayed, or another's went");
        assert!(hub.folded("h1") && !hub.folded("h2"));
        hub.set_folded(HashSet::new());
        assert!(!hub.folded("h1"));
    }
}
