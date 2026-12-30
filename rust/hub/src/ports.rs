//! Local ports for other devices' shares in an app with no service (iOS, later Android): the hub
//! listens on `localhost:<share number>` itself, by the same table and rules as the service on a
//! PC (`rapp_ports`), so the address is the same everywhere. Only reachable from inside the app.
//!
//! The maps of the last run listen at start, from `maps.json`, before anyone is asked. Then every
//! known device is asked for its shares every `ASK_EVERY`, when the host list changes (`poke`)
//! and when the network changes (`net.wake`; the listeners are opened again first). A device
//! that does not answer keeps its maps. A lease (`lease`, for a link tapped on another device) is
//! mapped at once, on the sharer's own port number when it can, and is not saved. A listener whose
//! accept keeps failing ends, and all are opened again (`dead`); a port that could not be listened
//! on is tried again on every ask. Each change of the table is the `ports` event and a `ports`
//! line in hub.log.

use crate::Hub;
use rapp_conn::dial::Outbound;
use rapp_conn::Pipe;
use rapp_net::log::{Log, Lvl};
use rapp_ports::{Carrier, Map, Maps, PipeErr, Way};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::{interval, MissedTickBehavior};

/// How often every known device is asked for its shares.
const ASK_EVERY: Duration = Duration::from_secs(60);
/// How long one device is waited for.
const ASK_WAIT: Duration = Duration::from_secs(5);

pub(crate) struct HubPorts {
    /// The home the hub started on; the table stays there (`set_home` does not move it).
    home: PathBuf,
    maps: Maps,
    out: Outbound,
    log: Log,
    /// The share numbers each device answered with last, kept clear of by the others' maps.
    seen: Mutex<HashMap<String, Vec<u16>>>,
    poke: Notify,
    /// A listener ended (`OnDead`): open them again.
    dead: Notify,
    /// The table as last told (event and log).
    told: Mutex<Option<Vec<Value>>>,
    /// What kind each device's shares said they were, by (device, port).
    kinds: Mutex<HashMap<(String, u16), String>>,
    /// The hub's pause, with `quiet_paused`: no connection is carried while paused.
    quiet: Option<tokio::sync::watch::Receiver<bool>>,
    /// The relay's list of the devices serving the center service (`Pushed::Centers`, on a phone): the relay
    /// connection and `seq` it came with, and (id, port) each. Each gets a map, added or not (center spec §11).
    relay: Mutex<RelayCenters>,
}

/// The relay's list of center services as last heard (`HubPorts::relay_centers`).
#[derive(Default)]
struct RelayCenters {
    /// The relay connection it came on (`RelayConn::id`): `seq` counts on one connection only.
    conn: usize,
    seq: u64,
    list: Vec<(String, u16)>,
}

/// The table as told in the `ports` event: each map with its `kind` when the device's share list
/// gave one.
pub(crate) fn told(maps: &[Map], kinds: &HashMap<(String, u16), String>) -> Vec<Value> {
    maps.iter()
        .map(|m| {
            let mut v = json!({"id": m.id, "port": m.port, "local": m.local});
            if let Some(k) = kinds.get(&(m.id.clone(), m.port)) {
                v["kind"] = json!(k);
            }
            v
        })
        .collect()
}

impl Carrier for HubPorts {
    fn maps(&self) -> &Maps {
        &self.maps
    }

    fn log(&self) -> &Log {
        &self.log
    }

    async fn open(&self, id: &str, port: u16) -> Result<Pipe, String> {
        if self.paused() {
            return Err("in the background".into());
        }
        let s = rapp_conn::settings::load(&self.home);
        let way = Way { out: &self.out, home: &self.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
        rapp_ports::open(&way, id, port).await.map(|(pipe, _)| pipe).map_err(|e| e.as_str().to_string())
    }

    async fn open_reply(&self, id: &str, port: u16) -> Result<(Pipe, Value), String> {
        if self.paused() {
            return Err("in the background".into());
        }
        let s = rapp_conn::settings::load(&self.home);
        let way = Way { out: &self.out, home: &self.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
        rapp_ports::open_reply(&way, id, port).await.map(|(pipe, reply, _)| (pipe, reply)).map_err(|e| e.as_str().to_string())
    }

    async fn open_udp(&self, id: &str, port: u16) -> Result<Pipe, String> {
        if self.paused() {
            return Err("in the background".into());
        }
        let s = rapp_conn::settings::load(&self.home);
        let way = Way { out: &self.out, home: &self.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
        rapp_ports::open_udp(&way, id, port).await.map_err(|e| e.as_str().to_string())
    }
}

impl HubPorts {
    /// The name the next hellos of the share connections carry.
    pub(crate) fn set_name(&self, name: &str) {
        self.out.set_name(name);
    }

    /// The app is in the background (a hub that pauses then): nothing is dialed.
    fn paused(&self) -> bool {
        self.quiet.as_ref().is_some_and(|q| *q.borrow())
    }

    /// Leases `port` (speaking `proto`) of the device `id` for a link tapped on it, from the
    /// terminal `term` when there is one, and maps it here: the local port (the sharer's own port
    /// number when it can) and whether it is a lease (false: a share that was there already). A
    /// lease with no local port to be had is given back. Bounded by `LEASE_WAIT` (`offline`).
    pub(crate) async fn lease(self: &Arc<Self>, id: &str, port: u16, proto: &str, term: Option<&str>) -> Result<(u16, bool), PipeErr> {
        if self.paused() {
            return Err(PipeErr::Other("in the background".into()));
        }
        let s = rapp_conn::settings::load(&self.home);
        let way = Way { out: &self.out, home: &self.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
        let leased = tokio::time::timeout(rapp_ports::LEASE_WAIT, rapp_ports::lease(&way, id, port, proto, term)).await.map_err(|_| PipeErr::Offline)??;
        let avoid: Vec<u16> = self.seen.lock().unwrap().values().flatten().copied().collect();
        let before = self.maps.snapshot();
        let placed = rapp_ports::place_lease(&self.maps, id, &leased, &avoid, &[], &self.serve()).await;
        self.log_moves(&before, "lease");
        if let Some(local) = placed {
            return Ok((local, leased.temp));
        }
        self.maps.forget(id, port);
        if leased.temp {
            let _ = rapp_ports::unlease(&way, id, port).await;
        }
        Err(PipeErr::Other("no local port".into()))
    }

    /// Takes this device off the lease of `port` of the device `id` (whether it was on it), and
    /// closes the lease map here, whatever the sharer answered. A map of an ordinary share stays.
    /// Without a lease map here nothing is sent (`false`): the mark says the sharer took a lease,
    /// so it is new enough; an older one would take the request for a plain `unshare`.
    pub(crate) async fn unlease(&self, id: &str, port: u16) -> Result<bool, PipeErr> {
        if !self.maps.is_lease(id, port) {
            return Ok(false);
        }
        if self.paused() {
            return Err(PipeErr::Other("in the background".into()));
        }
        let s = rapp_conn::settings::load(&self.home);
        let way = Way { out: &self.out, home: &self.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
        let got = rapp_ports::unlease(&way, id, port).await;
        let before = self.maps.snapshot();
        self.maps.forget(id, port);
        self.log_moves(&before, "unlease");
        got
    }
}

/// Reads the table of the hub's home and listens for it. The connections go out on the hub's own
/// endpoint, as its device.
pub(crate) fn start(hub: &Arc<Hub>, (first, count): (u16, u16)) -> Arc<HubPorts> {
    let (home, identity) = hub.at_home();
    let (maps, unreadable) = Maps::load(&home, first, count);
    if let Some(why) = unreadable {
        hub.log.event(Lvl::Warn, "maps_unreadable", json!({"error": why}));
    }
    let ports = Arc::new(HubPorts {
        out: Outbound::new(hub.ep.clone(), identity, hub.name()).with_id(rapp_conn::settings::own_id(&home)),
        home,
        maps,
        log: hub.log.clone(),
        seen: Default::default(),
        poke: Notify::new(),
        dead: Notify::new(),
        told: Default::default(),
        kinds: Default::default(),
        quiet: hub.quiet_paused.then(|| hub.pause_watch()),
        relay: Default::default(),
    });
    let known = rapp_ports::known_ids(&ports.home);
    ports.taken(ports.maps.start(known.as_deref(), &ports.serve()));
    ports
}

impl HubPorts {
    /// Ask every device now (the host list changed).
    pub(crate) fn poke(&self) {
        self.poke.notify_one();
    }

    /// Closes the connections to the devices (the app went to the background); the listeners stay.
    pub(crate) fn hush(&self) {
        self.out.close();
    }

    /// Stops listening (the hub exits); the table and the file stay.
    pub(crate) fn stop(&self) {
        self.maps.stop();
    }

    /// The accept loop for the listeners, which tells `dead` when one ends.
    fn serve(self: &Arc<Self>) -> impl Fn(tokio::net::TcpListener, u16) -> tokio::task::JoinHandle<()> + Send + Sync + 'static {
        let me = Arc::downgrade(self);
        let on_dead: rapp_ports::OnDead = Arc::new(move |local| {
            if let Some(me) = me.upgrade() {
                me.log.event(Lvl::Warn, "map_listener_dead", json!({"local": local}));
                me.dead.notify_one();
            }
        });
        rapp_ports::serve(self.clone(), Some(on_dead))
    }

    /// Logs what a placement round changed since `before` (`rapp_ports::moved`, owner feedback 2026-12-31 problem 2).
    fn log_moves(&self, before: &[rapp_ports::Was], at: &str) {
        for (ev, v) in rapp_ports::moved(before, &self.maps, &[], at) {
            self.log.event(if ev == "map_yielded" { Lvl::Warn } else { Lvl::Info }, ev, v);
        }
    }

    fn taken(&self, failed: Vec<Map>) {
        for m in failed {
            self.log.event(Lvl::Warn, "map_port_taken", json!({"id": m.id, "port": m.port, "local": m.local}));
        }
    }

    /// Closes every listener and opens it again.
    async fn relisten(self: &Arc<Self>) {
        let failed = self.maps.relisten(&self.serve()).await;
        let failed: Vec<Value> = failed.iter().map(|m| json!(m.local)).collect();
        self.log.event(Lvl::Info, "ports_relisten", json!({"failed": failed}));
    }

    /// The relay's list of center services, from relay connection `conn` (a list with a `seq` not above the last one
    /// of the same connection arrived late, and is dropped). The maps of a device it no longer lists, and that is not
    /// a known device, go; then the table is asked again.
    pub(crate) fn relay_centers(&self, conn: usize, seq: u64, list: Vec<(String, u16)>) {
        let gone: Vec<String> = {
            let mut r = self.relay.lock().unwrap();
            if r.conn == conn && seq <= r.seq {
                return;
            }
            let gone = r.list.iter().filter(|(id, _)| !list.iter().any(|(l, _)| l == id)).map(|(id, _)| id.clone()).collect();
            *r = RelayCenters { conn, seq, list };
            gone
        };
        let known = rapp_ports::known_ids(&self.home).unwrap_or_default();
        for id in gone.iter().filter(|id| !known.contains(id)) {
            self.maps.keep(id, &[]);
            self.kinds.lock().unwrap().retain(|(d, _), _| d != id);
        }
        self.log.event(Lvl::Info, "relay_centers", json!({"seq": seq, "ids": self.relay.lock().unwrap().list.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>()}));
        self.poke();
    }

    /// Asks every known device for its shares, at once, and puts each answer in the table; then maps the center
    /// services the relay listed on devices that are not known.
    /// A device folded in the GUI (`hub`'s list) is not asked: its maps stay as they are, as those of one that does not
    /// answer, so a share in use (the center service's) goes on working.
    async fn ask_all(self: &Arc<Self>, hub: &Hub) {
        let centers = self.relay.lock().unwrap().list.clone();
        if let Some(mut ids) = rapp_ports::known_ids(&self.home) {
            self.seen.lock().unwrap().retain(|id, _| ids.contains(id));
            ids.extend(centers.iter().map(|(id, _)| id.clone()));
            self.maps.keep_devices(&ids);
        }
        // The maps whose port could not be had before.
        self.taken(self.maps.start(None, &self.serve()));
        let hosts = rapp_ports::known_hosts(&self.home);
        let mut asks = tokio::task::JoinSet::new();
        for h in hosts.iter().filter(|h| !hub.folded(&h.id)) {
            let (me, id) = (self.clone(), h.id.clone());
            asks.spawn(async move {
                let s = rapp_conn::settings::load(&me.home);
                let way = Way { out: &me.out, home: &me.home, relay: s.relay.as_deref(), key: s.key.as_ref() };
                // Before the list is fetched: a lease made while it is on its way keeps its map.
                let listed = me.maps.listed();
                let ask = tokio::time::timeout(ASK_WAIT, rapp_ports::shares_of(&way, &id));
                let mut pause = me.quiet.clone();
                let got = match pause.as_mut() {
                    // The app went to the background: given up, as if unanswered (the device keeps its maps).
                    Some(p) => tokio::select! {
                        biased;
                        _ = p.wait_for(|on| *on) => return (id, listed, None),
                        r = ask => r,
                    },
                    None => ask.await,
                };
                (id, listed, got.ok().and_then(Result::ok))
            });
        }
        let asked = asks.len();
        let mut answered = 0;
        let serve = self.serve();
        while let Some(Ok((id, listed, got))) = asks.join_next().await {
            let Some(shares) = got else { continue };
            answered += 1;
            let items = shares.as_array().cloned().unwrap_or_default();
            let avoid: Vec<u16> = {
                let mut seen = self.seen.lock().unwrap();
                seen.insert(id.clone(), rapp_ports::numbers(&items));
                seen.iter().filter(|(k, _)| **k != id).flat_map(|(_, v)| v.iter().copied()).collect()
            };
            {
                let mut kinds = self.kinds.lock().unwrap();
                kinds.retain(|(d, _), _| *d != id);
                for it in &items {
                    if let (Some(port), Some(kind)) = (it["port"].as_u64().and_then(|p| u16::try_from(p).ok()), it["kind"].as_str()) {
                        kinds.insert((id.clone(), port), kind.to_string());
                    }
                }
            }
            let wants = rapp_ports::wants(&items);
            let before = self.maps.snapshot();
            self.maps.refresh(&id, &wants.iter().map(|(port, _)| *port).collect::<Vec<u16>>(), &rapp_ports::leased(&items), listed);
            self.log_moves(&before, "refresh");
            let before = self.maps.snapshot();
            rapp_ports::ensure_all(&self.maps, &id, &wants, &avoid, &[], &serve).await;
            self.log_moves(&before, "ensure");
        }
        if self.paused() {
            return; // cut short by the pause: not a round to tell of
        }
        let avoid: Vec<u16> = self.seen.lock().unwrap().values().flatten().copied().collect();
        for (id, port) in centers.iter().filter(|(id, _)| !hosts.iter().any(|h| h.id == *id)) {
            self.kinds.lock().unwrap().insert((id.clone(), *port), "state".into());
            let before = self.maps.snapshot();
            rapp_ports::ensure_all(&self.maps, id, &[(*port, None)], &avoid, &[], &serve).await;
            self.log_moves(&before, "ensure");
        }
        self.log.event(Lvl::Info, "ports_asked", json!({"asked": asked, "answered": answered}));
    }

    /// The `ports` event and log line, when the table is not what was told last.
    pub(crate) async fn tell(&self, hub: &Hub) {
        let maps = told(&self.maps.list(), &self.kinds.lock().unwrap());
        {
            let mut told = self.told.lock().unwrap();
            if told.as_ref() == Some(&maps) {
                return;
            }
            *told = Some(maps.clone());
        }
        self.log.event(Lvl::Info, "ports", json!({"maps": maps}));
        hub.emit(json!({"event": "ports", "maps": maps}), &None).await;
    }
}

/// How long to wait before opening the listeners again after one ended: at once, then doubling
/// while they keep ending (an accept that fails for good, out of file descriptors) up to
/// `ASK_EVERY`; at once again after a quiet spell of two `ASK_EVERY`.
#[derive(Default)]
struct Backoff {
    last: Option<tokio::time::Instant>,
    delay: Duration,
}

impl Backoff {
    fn next(&mut self, now: tokio::time::Instant) -> Duration {
        let quiet = self.last.is_none_or(|last| now.duration_since(last) > ASK_EVERY * 2);
        self.delay = if quiet {
            Duration::ZERO
        } else if self.delay.is_zero() {
            Duration::from_secs(1)
        } else {
            (self.delay * 2).min(ASK_EVERY)
        };
        self.last = Some(now);
        self.delay
    }
}

/// Tells the table read from the file, then asks on every tick, poke and network change.
pub(crate) async fn run(hub: Arc<Hub>, ports: Arc<HubPorts>) {
    ports.tell(&hub).await;
    let mut tick = interval(ASK_EVERY);
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut wake = hub.net.wake.subscribe();
    let mut pause = hub.pause_watch();
    let mut backoff = Backoff::default();
    // A device folded in an earlier run is not asked at start either.
    hub.folded_ready().await;
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = ports.poke.notified() => {}
            // The app came back: ask now, not at the end of the minute.
            _ = crate::pause::resumed(hub.quiet_paused, &mut pause) => tick.reset(),
            _ = wake.changed() => {
                // Connections being carried move to the new socket with the endpoint.
                ports.relisten().await;
                tick.reset();
            }
            _ = ports.dead.notified() => {
                tokio::time::sleep(backoff.next(tokio::time::Instant::now())).await;
                ports.relisten().await;
                // A listener ending says nothing about the devices' shares: no ask.
                continue;
            }
        }
        if hub.quiet() {
            continue;
        }
        ports.ask_all(&hub).await;
        ports.tell(&hub).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::Instant;

    #[test]
    fn told_maps_carry_kind_when_known() {
        let maps = vec![Map { id: "222".into(), port: 8102, local: 28003, wanted: None }, Map { id: "222".into(), port: 3000, local: 28000, wanted: None }];
        let kinds = HashMap::from([(("222".to_string(), 8102), "state".to_string())]);
        assert_eq!(
            told(&maps, &kinds),
            vec![json!({"id":"222","port":8102,"local":28003,"kind":"state"}), json!({"id":"222","port":3000,"local":28000})]
        );
    }

    #[test]
    fn listeners_dying_one_after_another_are_opened_again_ever_later() {
        let t0 = Instant::now();
        let mut b = Backoff::default();
        let s = Duration::from_secs;
        assert_eq!(b.next(t0), Duration::ZERO, "the first is opened again at once");
        let waits: Vec<Duration> = (1..10).map(|i| b.next(t0 + s(i))).collect();
        assert_eq!(&waits[..7], &[s(1), s(2), s(4), s(8), s(16), s(32), ASK_EVERY]);
        assert_eq!(waits[8], ASK_EVERY, "never longer than an ask");
        // A while without one: at once again.
        assert_eq!(b.next(t0 + s(10) + ASK_EVERY * 2 + s(600)), Duration::ZERO);
    }
}
