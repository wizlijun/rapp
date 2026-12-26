//! Where the center service (`rapp-center`, a "sink") is, and telling the devices this one knows.
//!
//! A device learns of a sink from a share list carrying `kind: "state"` (`saw`), from another
//! device's `StateSink` notice (`serve`), or from its own companion (`set_local`). Each change
//! is told to every device in `hosts.json` (`spawn`), once: what each device was told lives in
//! that loop only. Every device picks the sink with the smallest device ID (`Sinks::dest`).

use crate::pipe::{self, known_hosts, known_ids, PipeErr};
use crate::state::{Peer, State};
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::log::{Log, Lvl};
use rapp_net::msg::Op;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;
use tokio::task::{JoinHandle, JoinSet};

/// While a sink is known (or an `on: false` is still to be told), the known devices are looked
/// at this often: new ones, and ones not reached last time, are told then.
pub const TELL_EVERY: Duration = Duration::from_secs(300);
/// A sink with a smaller ID than the one in use is switched to once it has been known this long without a break
/// (and, if only the relay told of it, been on two of its lists in a row): every device then ends on the same one,
/// while one that comes and goes moves nobody (reliability spec §4.1, 森·太一 12-25).
pub const SWITCH_AFTER: Duration = Duration::from_secs(300);
/// A sink the relay no longer lists, and that nothing else vouches for, is tried this often (reliability spec §4.1).
pub const PROBE_EVERY: Duration = Duration::from_secs(30);
/// That many tries in a row without an answer drop it.
pub const PROBE_MISSES: u8 = 3;
/// The learned sinks, in the device's `local/`.
const FILE: &str = "state-sinks.json";

/// Where the chosen sink is: this device's own port, or a port of another device.
#[derive(Clone, PartialEq, Debug)]
pub enum Dest {
    Local(u16),
    Remote { id: String, port: u16 },
}

/// Which sink, whatever its port: this device's own one, or another device's.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Local,
    Remote(String),
}

impl Dest {
    fn key(&self) -> Key {
        match self {
            Dest::Local(_) => Key::Local,
            Dest::Remote { id, .. } => Key::Remote(id.clone()),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    id: String,
    port: u16,
    /// Learned from the relay's list (`from_relay`): dropped when that list no longer has it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    relay: bool,
    /// Heard of from somewhere other than the relay (a `StateSink` notice, a share list): the relay's list no
    /// longer having it does not drop it (reliability spec §4.1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    other: bool,
}

#[derive(Default)]
struct Inner {
    /// This device's own sink (the companion's port).
    local: Option<u16>,
    /// Other devices' sinks, by device ID.
    remote: BTreeMap<String, u16>,
    /// Those of `remote` the relay's list told of (`from_relay`). One the list no longer has keeps the mark while
    /// it waits in `unlisted`, so that a restart still knows to try it.
    relayed: BTreeSet<String>,
    /// Those of `remote` heard of from elsewhere too (`learn`, a notice, a share list).
    other: BTreeSet<String>,
    /// Those of `relayed` the relay no longer lists and no other source vouches for: tried every `PROBE_EVERY`, the
    /// value is how many tries in a row went unanswered (`probed`).
    unlisted: BTreeMap<String, u8>,
    /// Notices that changed the table, not yet seen by the tell loop: (from host, id, port, on).
    heard: Vec<Heard>,
    /// The sink in use (`dest`): kept while it is there, so that a list that comes and goes does not move every
    /// device from one to another (reliability spec §4.1).
    current: Option<Key>,
    /// Since when each sink has been known without a break, and for one the relay lists, how many of its lists in a
    /// row had it: a smaller one is switched to only after `SWITCH_AFTER` of that (`switch_check`).
    known: HashMap<Key, (Instant, u8)>,
}

type Heard = (String, String, u16, bool);
/// One thing to say of a sink: (sink id, port, on).
pub type Say = (String, u16, bool);
/// What was told to each device, all `on` (an `on: false` told removes the sink's entry).
type Told = HashMap<String, Vec<Say>>;

/// The sinks this device knows.
pub struct Sinks {
    /// None: `load_readonly`, nothing is ever written.
    path: Option<PathBuf>,
    inner: Mutex<Inner>,
    changed: watch::Sender<u64>,
    /// Where a switch to another sink is logged (`set_log`); none in tests and before it is set.
    log: std::sync::OnceLock<Log>,
    /// `SWITCH_AFTER`, unless a test set a shorter one (`set_switch_after`).
    switch_after: Mutex<Duration>,
    /// The last switch from the sink in use to another, for `rapp doctor` (reliability step 1 §7.7): from, to, why, and
    /// when (Unix seconds). In memory only.
    switched: Mutex<Option<(String, String, String, u64)>>,
}

/// What `Sinks::switch_check` found.
#[derive(Debug, PartialEq)]
pub enum Switch {
    /// Nothing to switch to, or a smaller one that waits for another of the relay's lists (a change).
    No,
    /// From the one in use to the smaller one, now.
    Now(Key, Key),
    /// A smaller one, due in that long.
    In(Duration),
}

impl Sinks {
    /// Reads `<home>/state-sinks.json` (`[{"id","port"}]`). A missing file is no sinks; so is an
    /// unreadable one, and the second value then says why (the next change overwrites it).
    pub fn load(home: &Path) -> (Sinks, Option<String>) {
        Sinks::load_with(home, false)
    }

    /// `load` for a reader that must not write the owner's data root (the macOS prelogin
    /// instance runs as root): the file is read without following a symlink, and changes stay in
    /// memory only.
    pub fn load_readonly(home: &Path) -> (Sinks, Option<String>) {
        Sinks::load_with(home, true)
    }

    fn load_with(home: &Path, readonly: bool) -> (Sinks, Option<String>) {
        let path = home.join(FILE);
        let (saved, why) = match if readonly { rapp_net::config::read_nofollow(&path) } else { std::fs::read(&path) } {
            Ok(b) => match serde_json::from_slice::<Vec<Saved>>(&b) {
                Ok(v) => (v, None),
                Err(e) => (vec![], Some(e.to_string())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (vec![], None),
            Err(e) => (vec![], Some(e.to_string())),
        };
        let relayed = saved.iter().filter(|s| s.relay).map(|s| s.id.clone()).collect();
        let other = saved.iter().filter(|s| s.other).map(|s| s.id.clone()).collect();
        let remote = saved.into_iter().map(|s| (s.id, s.port)).collect();
        let inner = Inner { remote, relayed, other, ..Default::default() };
        let sinks = Sinks { path: (!readonly).then_some(path), inner: Mutex::new(inner), changed: watch::channel(0).0, log: Default::default(), switch_after: Mutex::new(SWITCH_AFTER), switched: Mutex::default() };
        (sinks, why)
    }

    /// How long a smaller sink must be known before it is switched to (`SWITCH_AFTER`); only the testkit sets less.
    pub fn set_switch_after(&self, after: Duration) {
        *self.switch_after.lock().unwrap() = after;
        self.bump();
    }

    /// Where to log a switch from the sink in use to another (`state_sink_switch`).
    pub fn set_log(&self, log: Log) {
        let _ = self.log.set(log);
    }

    /// Sets this device's own sink (None: there is none). True when it changed.
    pub fn set_local(&self, port: Option<u16>) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.local == port {
            return false;
        }
        match (inner.local, port) {
            (None, Some(_)) => {
                inner.known.insert(Key::Local, (Instant::now(), 0));
            }
            (Some(_), None) => {
                inner.known.remove(&Key::Local);
            }
            _ => {}
        }
        inner.local = port;
        drop(inner);
        self.bump();
        true
    }

    /// Device `id` has a sink on `port`, heard of from elsewhere than the relay. True when that is new (then it is
    /// saved).
    pub fn learn(&self, id: &str, port: u16) -> bool {
        self.change(id, Some(port), None, true).is_some()
    }

    /// Device `id` has no sink. True when one was known (then it is saved).
    pub fn forget(&self, id: &str) -> bool {
        self.change(id, None, None, false).is_some()
    }

    /// Sets (`Some`) or drops (`None`) the sink of `id`. When that changed the table, it is saved
    /// and the port involved is returned (the new one, or the one dropped). `heard` is the notice
    /// behind the change, if any: the tell loop then counts its sender as knowing it. `vouched`: the device itself
    /// said so (its share list, its own notice), so a sink set here is marked as having a source other than the
    /// relay (`other`). A notice passed on by a third device does not vouch: devices tell each other what the relay
    /// told them, and two that did would keep a sink that is gone for ever. One dropped here loses every mark.
    fn change(&self, id: &str, port: Option<u16>, heard: Option<Heard>, vouched: bool) -> Option<u16> {
        let mut inner = self.inner.lock().unwrap();
        let (was, marked) = match port {
            Some(p) => {
                let mut marked = vouched && inner.other.insert(id.to_string());
                // Vouched for now: no longer the relay's to drop, nor to be tried.
                if vouched && inner.unlisted.remove(id).is_some() {
                    inner.relayed.remove(id);
                    marked = true;
                }
                inner.known.entry(Key::Remote(id.to_string())).or_insert((Instant::now(), 0));
                (inner.remote.insert(id.to_string(), p), marked)
            }
            None => {
                inner.relayed.remove(id);
                inner.other.remove(id);
                inner.unlisted.remove(id);
                inner.known.remove(&Key::Remote(id.to_string()));
                (inner.remote.remove(id), false)
            }
        };
        if was == port {
            if marked {
                self.save(&inner);
            }
            return None;
        }
        inner.heard.extend(heard);
        self.save(&inner);
        drop(inner);
        self.bump();
        port.or(was)
    }

    /// Writes the table. A failed write keeps it in memory; the next change writes it again.
    fn save(&self, inner: &Inner) {
        let saved: Vec<Saved> =
            inner.remote.iter().map(|(id, port)| Saved { id: id.clone(), port: *port, relay: inner.relayed.contains(id), other: inner.other.contains(id) }).collect();
        if let Some(path) = &self.path {
            let _ = rapp_net::config::write_json(path, &saved);
        }
    }

    /// The relay's whole list of devices serving a sink (`list`, this device's own one left out): each is learned
    /// and marked as the relay's. One marked so that the list no longer has is not dropped (reliability spec §4.1):
    /// with another source (`other`, or on `listed_hosts`, the IDs of `hosts.json`) only the mark goes; any other
    /// waits in `unlisted` to be tried (`probed`). Returns what changed: (id, port, on), all `on` now.
    pub(crate) fn relay_list(&self, list: &[(String, u16)], listed_hosts: &[String]) -> Vec<Say> {
        let mut inner = self.inner.lock().unwrap();
        let mut changed = Vec::new();
        let (mut marked, mut unlisted, mut twice) = (false, false, false);
        let gone: Vec<String> = inner.relayed.iter().filter(|id| !list.iter().any(|(l, _)| l == *id)).cloned().collect();
        for id in gone {
            // Off this list: its lists in a row start over.
            if let Some(k) = inner.known.get_mut(&Key::Remote(id.clone())) {
                k.1 = 0;
            }
            if !inner.remote.contains_key(&id) {
                marked |= inner.relayed.remove(&id);
            } else if inner.other.contains(&id) || listed_hosts.contains(&id) {
                marked |= inner.relayed.remove(&id);
                inner.unlisted.remove(&id);
            } else if let std::collections::btree_map::Entry::Vacant(e) = inner.unlisted.entry(id) {
                e.insert(0);
                unlisted = true;
            }
        }
        let now = Instant::now();
        for (id, port) in list {
            let k = inner.known.entry(Key::Remote(id.clone())).or_insert((now, 0));
            k.1 = k.1.saturating_add(1);
            // A second list in a row may make a smaller one due (`switch_check`): the probe loop waits for a change.
            twice |= k.1 == 2;
            inner.unlisted.remove(id);
            marked |= inner.relayed.insert(id.clone());
            if inner.remote.insert(id.clone(), *port) != Some(*port) {
                changed.push((id.clone(), *port, true));
            }
        }
        if marked || !changed.is_empty() {
            self.save(&inner);
        }
        drop(inner);
        // A sink to try is a change too: the probe loop waits for one.
        if unlisted || twice || !changed.is_empty() {
            self.bump();
        }
        changed
    }

    /// The sinks waiting to be tried (`unlisted`), by ID, with their ports.
    pub fn unlisted(&self) -> Vec<(String, u16)> {
        let inner = self.inner.lock().unwrap();
        inner.unlisted.keys().filter_map(|id| inner.remote.get(id).map(|p| (id.clone(), *p))).collect()
    }

    /// A try of the unlisted sink `id`: answered, its misses start over; not, one more, and at `PROBE_MISSES` in a
    /// row it is dropped (saved), and its port returned. None for a sink not waiting to be tried.
    pub fn probed(&self, id: &str, answered: bool) -> Option<u16> {
        let mut inner = self.inner.lock().unwrap();
        let misses = inner.unlisted.get_mut(id)?;
        if answered {
            *misses = 0;
            return None;
        }
        *misses = misses.saturating_add(1);
        if *misses < PROBE_MISSES {
            return None;
        }
        inner.unlisted.remove(id);
        inner.relayed.remove(id);
        inner.other.remove(id);
        inner.known.remove(&Key::Remote(id.to_string()));
        let port = inner.remote.remove(id)?;
        self.save(&inner);
        drop(inner);
        self.bump();
        Some(port)
    }

    fn bump(&self) {
        self.changed.send_modify(|n| *n += 1);
    }

    /// Other devices' sinks, by ID.
    pub fn remote(&self) -> Vec<(String, u16)> {
        self.inner.lock().unwrap().remote.iter().map(|(id, port)| (id.clone(), *port)).collect()
    }

    pub(crate) fn local(&self) -> Option<u16> {
        self.inner.lock().unwrap().local
    }

    fn take_heard(&self) -> Vec<Heard> {
        std::mem::take(&mut self.inner.lock().unwrap().heard)
    }

    /// How many sinks are known: this device's own one and the others'.
    pub fn known(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        usize::from(inner.local.is_some()) + inner.remote.len()
    }

    /// The sink to send to: the one in use while it is there (reliability spec §4.1), else the one with the smallest
    /// device ID, which is then the one in use. Every caller (outbox, who, center doc, gather, own name, companion)
    /// sees the same one. The one in use gone, the handover is logged (`state_sink_switch`, `gone`).
    pub fn dest(&self, own_id: Option<&str>) -> Option<Dest> {
        let mut inner = self.inner.lock().unwrap();
        let all = candidates_of(&inner, own_id);
        if let Some(d) = inner.current.as_ref().and_then(|cur| all.iter().map(|(_, d)| d).find(|d| d.key() == *cur)) {
            return Some(d.clone());
        }
        let first = all.into_iter().next().map(|(_, d)| d);
        let was = std::mem::replace(&mut inner.current, first.as_ref().map(Dest::key));
        drop(inner);
        if let (Some(was), Some(to)) = (was, &first) {
            self.log_switch(&was, &to.key(), own_id, "gone");
        }
        first
    }

    /// The one in use and the one with the smallest ID, when they differ (both there). None before any is in use.
    pub fn would_switch(&self, own_id: Option<&str>) -> Option<(Key, Key)> {
        let inner = self.inner.lock().unwrap();
        let cur = inner.current.clone()?;
        let all = candidates_of(&inner, own_id);
        let first = all.first()?.1.key();
        (first != cur && all.iter().any(|(_, d)| d.key() == cur)).then_some((cur, first))
    }

    /// Whether to switch from the one in use to the smallest one at `now`: `Now` once the smallest has been known
    /// `SWITCH_AFTER` without a break and, when only the relay told of it, been on two of its lists in a row; `In`
    /// how long until then; `No` when there is none to switch to or it waits for a list.
    pub fn switch_check(&self, own_id: Option<&str>, now: Instant) -> Switch {
        let after = *self.switch_after.lock().unwrap();
        let inner = self.inner.lock().unwrap();
        let Some(cur) = inner.current.clone() else { return Switch::No };
        let all = candidates_of(&inner, own_id);
        let Some(first) = all.first().map(|(_, d)| d.key()) else { return Switch::No };
        if first == cur || !all.iter().any(|(_, d)| d.key() == cur) {
            return Switch::No;
        }
        let (since, lists) = inner.known.get(&first).copied().unwrap_or((now, 0));
        let age = now.saturating_duration_since(since);
        if age < after {
            return Switch::In(after - age);
        }
        let relay_only = matches!(&first, Key::Remote(id) if inner.relayed.contains(id) && !inner.other.contains(id));
        if relay_only && lists < 2 {
            return Switch::No;
        }
        Switch::Now(cur, first)
    }

    /// Makes `to` the one in use (a change, so the outbox follows). False when it is not known, or already in use.
    pub fn switch_to(&self, to: Key) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let there = match &to {
            Key::Local => inner.local.is_some(),
            Key::Remote(id) => inner.remote.contains_key(id),
        };
        if !there || inner.current.as_ref() == Some(&to) {
            return false;
        }
        inner.current = Some(to);
        drop(inner);
        self.bump();
        true
    }

    /// One line for a switch from the sink in use `from` to `to`: their device IDs (this device's own one under
    /// `own_id`, `local` without one) and why (`unreachable`: tried and it did not answer; `gone`: dropped).
    fn log_switch(&self, from: &Key, to: &Key, own_id: Option<&str>, reason: &str) {
        let name = |k: &Key| match k {
            Key::Local => own_id.unwrap_or("local").to_string(),
            Key::Remote(id) => id.clone(),
        };
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        *self.switched.lock().unwrap() = Some((name(from), name(to), reason.to_string(), at));
        if let Some(log) = self.log.get() {
            log.event(Lvl::Info, "state_sink_switch", json!({"from": name(from), "to": name(to), "reason": reason}));
        }
    }

    /// The last switch (`{"from","to","reason","at"}`), none before any.
    pub fn switched(&self) -> Option<Value> {
        self.switched.lock().unwrap().as_ref().map(|(from, to, reason, at)| json!({"from": from, "to": to, "reason": reason, "at": at}))
    }

    /// The IPC `state` list: every sink, smallest ID first, whether it is the one in use (`chosen`), whether the
    /// relay's list has it (`relay`), and whether it is only kept while it answers the tries (`kept`).
    fn ipc_list(&self, own_id: Option<&str>) -> Vec<Value> {
        let chosen = self.dest(own_id);
        let inner = self.inner.lock().unwrap();
        candidates_of(&inner, own_id)
            .into_iter()
            .map(|(id, d)| {
                let is_chosen = Some(&d) == chosen.as_ref();
                match d {
                    Dest::Local(port) => json!({"id": id, "port": port, "local": true, "chosen": is_chosen, "relay": false, "kept": false}),
                    Dest::Remote { id, port } => {
                        let kept = inner.unlisted.contains_key(&id);
                        let relay = inner.relayed.contains(&id) && !kept;
                        json!({"id": id, "port": port, "local": false, "chosen": is_chosen, "relay": relay, "kept": kept})
                    }
                }
            })
            .collect()
    }

    /// Bumped on every change.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }
}

/// Every sink of a locked table, smallest ID first: this device's own one under `own_id` (first when there is no ID),
/// then the others'.
fn candidates_of(inner: &Inner, own_id: Option<&str>) -> Vec<(Option<String>, Dest)> {
    let mut all: Vec<(Option<String>, Dest)> = inner.local.map(|p| (own_id.map(str::to_string), Dest::Local(p))).into_iter().collect();
    all.extend(inner.remote.iter().map(|(id, port)| (Some(id.clone()), Dest::Remote { id: id.clone(), port: *port })));
    // Stable: on an equal ID this device's own one stays first.
    all.sort_by(|a, b| a.0.as_deref().unwrap_or("").cmp(b.0.as_deref().unwrap_or("")));
    all
}

/// A 9-digit device ID.
fn is_id(id: &str) -> bool {
    id.len() == 9 && id.bytes().all(|b| b.is_ascii_digit())
}

pub(crate) fn own_id(state: &State) -> Option<String> {
    state.cfg.lock().unwrap().id.clone()
}

/// One line per sink added or dropped: its ID and port, what told (`from`), and for a drop why (`reason`, reliability
/// spec §4.1). Never what it holds.
fn logged(state: &State, id: &str, port: u16, on: bool, from: &str, reason: Option<&str>) {
    let mut line = json!({"id": id, "port": port, "on": on, "from": from});
    if let Some(reason) = reason {
        line["reason"] = json!(reason);
    }
    state.log.event(Lvl::Info, "state_sink", line);
}

/// Why a sink that `from` dropped is gone: its share list no longer has it, or its share is `not shared` any more
/// (`unshared`); an `on: false` notice (`told_off`); its device taken off `hosts.json` (`taken_off`); not on the
/// relay's list and not answering (`relay_gone_unreachable`).
fn off_reason(from: &str) -> Option<&'static str> {
    match from {
        "shares" | "outbox" => Some("unshared"),
        "notice" => Some("told_off"),
        "hosts" => Some("taken_off"),
        "relay" => Some("relay_gone_unreachable"),
        _ => None,
    }
}

/// `Sinks::change`, logged (`from`: what told) when it changed anything. `vouched`: see `Sinks::change`.
fn change(state: &State, id: &str, port: Option<u16>, heard: Option<Heard>, vouched: bool, from: &str) -> bool {
    match state.sinks.change(id, port, heard, vouched) {
        Some(p) => {
            logged(state, id, p, port.is_some(), from, if port.is_some() { None } else { off_reason(from) });
            true
        }
        None => false,
    }
}

/// `Sinks::forget`, logged (`from`: what told) when it changed anything.
pub fn forget(state: &State, id: &str, from: &str) -> bool {
    change(state, id, None, None, false, from)
}

/// `Sinks::set_local`, logged when it changed anything. The companion (`crate::companion`) calls
/// it with the port of this device's own state service once it answers, and None when it stops.
pub fn set_local(state: &State, port: Option<u16>) -> bool {
    let was = state.sinks.local();
    let changed = state.sinks.set_local(port);
    if let (true, Some(p)) = (changed, port.or(was)) {
        logged(state, &own_id(state).unwrap_or_default(), p, port.is_some(), "local", None);
    }
    changed
}

/// What the share list `items` of device `id` says of its sink: `Some(port)` of an item of kind
/// `"state"`, `Some(None)` when there is none, and None when the list is not looked at: `id` is
/// not a device ID, or is this device (`own`; the companion says what runs here).
fn seen(own: Option<&str>, id: &str, items: &[Value]) -> Option<Option<u16>> {
    if !is_id(id) || own == Some(id) {
        return None;
    }
    Some(items.iter().filter(|s| s["kind"] == "state").find_map(|s| crate::sharing::port_of(&s["port"])))
}

/// The share list of device `id` was read: an item of kind `"state"` is a sink on its port; none,
/// and a sink known on `id` is gone.
pub fn saw(state: &Arc<State>, id: &str, items: &[Value]) {
    if let Some(port) = seen(own_id(state).as_deref(), id, items) {
        change(state, id, port, None, true, "shares");
    }
}

/// Answers another device's `StateSink` with one line, then closes the stream.
pub async fn serve(state: &Arc<State>, mut s: Pipe, op: Op, peer: Peer) -> anyhow::Result<()> {
    let reply = answer(state, op, &peer);
    write_json(&mut s, &reply).await?;
    s.shutdown().await?;
    Ok(())
}

fn answer(state: &State, op: Op, peer: &Peer) -> Value {
    let Op::StateSink { id, port, on } = op else { return err("unknown op") };
    if peer.fp.is_none() {
        return err("not supported");
    }
    if !is_id(&id) || port == 0 {
        return err("bad request");
    }
    // Nobody tells a device about its own sink; one that does is ignored.
    if own_id(state).as_deref() == Some(id.as_str()) {
        return ok(json!({}));
    }
    // The device that told is counted as knowing it, so the notice is not sent back.
    let from = known_hosts(&state.home).into_iter().find(|h| h.fp.is_some() && h.fp == peer.fp).map(|h| h.id);
    // Only the sink's own device vouches for it (`Sinks::change`).
    let vouched = from.as_deref() == Some(id.as_str());
    let heard = from.map(|f| (f, id.clone(), port, on));
    change(state, &id, on.then_some(port), heard, vouched, "notice");
    ok(json!({}))
}

/// The relay's list of the devices on it that serve the center service (`Pushed::Centers`): learned. The ones it told
/// of before and no longer does are not forgotten here: those of `hosts.json` or heard of elsewhere stay, the others
/// are tried (`spawn_probe`). No device has to be added for this (center spec §11).
pub fn from_relay(state: &State, list: &[(String, u16)]) {
    let own = own_id(state);
    let list: Vec<(String, u16)> =
        list.iter().filter(|(id, port)| is_id(id) && *port != 0 && Some(id) != own.as_ref()).cloned().collect();
    let listed_hosts = known_ids(&state.home).unwrap_or_default();
    for (id, port, on) in state.sinks.relay_list(&list, &listed_hosts) {
        logged(state, &id, port, on, "relay", None);
    }
}

/// The longest a try of a sink (`answers`) takes.
const ANSWER_WAIT: Duration = Duration::from_secs(10);

/// Whether the sink on `port` of device `id` answers: a pipe to it, the way the outbox opens one, then its
/// `GET /v1/health` must say `rapp-state` (`outbox::send::connect`). At most `ANSWER_WAIT`.
pub(crate) async fn answers(state: &Arc<State>, id: &str, port: u16) -> bool {
    let ask = async {
        let Ok((pipe, _)) = pipe::open(state, id, port).await else { return false };
        crate::outbox::send::connect(pipe).await.is_ok()
    };
    tokio::time::timeout(ANSWER_WAIT, ask).await.unwrap_or(false)
}

/// One round of tries: every sink waiting to be tried (`Sinks::unlisted`) is asked at once (`ask(id, port)`, true:
/// it answered), and `Sinks::probed` told. Returns the ones dropped, by ID.
async fn probe_round<F, Fut>(sinks: &Sinks, ask: F) -> Vec<(String, u16)>
where
    F: Fn(String, u16) -> Fut,
    Fut: Future<Output = bool> + Send + 'static,
{
    let mut tries = JoinSet::new();
    for (id, port) in sinks.unlisted() {
        let asked = ask(id.clone(), port);
        tries.spawn(async move { (id, asked.await) });
    }
    let mut dropped = Vec::new();
    while let Some(Ok((id, answered))) = tries.join_next().await {
        if let Some(port) = sinks.probed(&id, answered) {
            dropped.push((id, port));
        }
    }
    dropped.sort();
    dropped
}

/// The sink in use when it is another device's and not the one with the smallest ID: (in use, smallest, its ID, its
/// port). This device's own one in use always counts as answering (the companion looks after it), so it is None then.
fn remote_in_use_not_smallest(state: &State) -> Option<(Key, Key, String, u16)> {
    let (from, to) = state.sinks.would_switch(own_id(state).as_deref())?;
    let Key::Remote(id) = &from else { return None };
    let port = state.sinks.remote().into_iter().find(|(r, _)| r == id)?.1;
    Some((from.clone(), to, id.clone(), port))
}

/// The probe loop (reliability spec §4.1): while a sink waits to be tried, or another device's sink is in use where a
/// smaller one is known, a round every `PROBE_EVERY`: the ones waiting are tried and dropped after `PROBE_MISSES`
/// (logged), and the one in use is asked once and given up for the smallest when it does not answer (`unreachable`).
/// A smaller one known long enough (`Sinks::switch_check`) is switched to when it is due (`smaller`). With none of
/// these, it only waits for a change.
pub fn spawn_probe(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut changes = state.sinks.subscribe();
        // When the next round of tries is due, while there is something to try.
        let mut probe_at: Option<tokio::time::Instant> = None;
        loop {
            changes.borrow_and_update();
            let own = own_id(&state);
            let smaller_in = match state.sinks.switch_check(own.as_deref(), Instant::now()) {
                Switch::Now(from, to) => {
                    if state.sinks.switch_to(to.clone()) {
                        state.sinks.log_switch(&from, &to, own.as_deref(), "smaller");
                        continue;
                    }
                    None
                }
                Switch::In(d) => Some(d),
                Switch::No => None,
            };
            let probing = !state.sinks.unlisted().is_empty() || remote_in_use_not_smallest(&state).is_some();
            if !probing {
                probe_at = None;
            }
            let at = *probe_at.get_or_insert_with(|| tokio::time::Instant::now() + PROBE_EVERY);
            tokio::select! {
                changed = changes.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    continue;
                }
                () = tokio::time::sleep(smaller_in.unwrap_or_default()), if smaller_in.is_some() => continue,
                () = tokio::time::sleep_until(at), if probing => probe_at = None,
            }
            let asking = state.clone();
            let ask = move |id: String, port: u16| {
                let state = asking.clone();
                async move { answers(&state, &id, port).await }
            };
            for (id, port) in probe_round(&state.sinks, ask).await {
                logged(&state, &id, port, false, "relay", off_reason("relay"));
            }
            // The one in use is kept while it answers; not answering, the smallest one is taken (spec §4.1).
            if let Some((from, to, id, port)) = remote_in_use_not_smallest(&state) {
                if !answers(&state, &id, port).await && state.sinks.switch_to(to.clone()) {
                    state.sinks.log_switch(&from, &to, own_id(&state).as_deref(), "unreachable");
                }
            }
        }
    })
}

/// The sink that is chosen: the one in use (`Sinks::dest`).
pub fn chosen(state: &State) -> Option<Dest> {
    state.sinks.dest(own_id(state).as_deref())
}

/// The IPC `state` reply: every sink known here, and which one is chosen (`Sinks::ipc_list`).
pub fn ipc(state: &State) -> Value {
    let mut v = ok(json!({"sinks": state.sinks.ipc_list(own_id(state).as_deref())}));
    if let Some(s) = state.sinks.switched() {
        v["switched"] = s;
    }
    v
}

/// What to tell each of `hosts`: the sinks of `sinks` not on that host that it was not told
/// (`on: true`), and the ones it was told that are gone (`on: false`). A host with nothing to
/// be told is left out.
pub fn tell_plan(hosts: &[String], sinks: &[(String, u16)], told: &Told) -> Vec<(String, Vec<Say>)> {
    let mut plan = Vec::new();
    for host in hosts {
        // A host is never told of its own sink: not `on`, and so not `off` either.
        let knows: Vec<&Say> = told.get(host).into_iter().flatten().filter(|(id, _, _)| id != host).collect();
        let want: Vec<&(String, u16)> = sinks.iter().filter(|(id, _)| id != host).collect();
        let mut say: Vec<Say> = knows
            .iter()
            .filter(|(id, _, _)| !want.iter().any(|(w, _)| w == id))
            .map(|(id, port, _)| (id.clone(), *port, false))
            .collect();
        say.extend(
            want.iter().filter(|(id, port)| !knows.iter().any(|(k, p, _)| k == id && p == port)).map(|(id, port)| (id.clone(), *port, true)),
        );
        if !say.is_empty() {
            plan.push((host.clone(), say));
        }
    }
    plan
}

/// `host` now knows `(id, port, on)`. A host's own sink is not bookkept: it is never told of it.
fn note(told: &mut Told, host: &str, id: &str, port: u16, on: bool) {
    if host == id {
        return;
    }
    let knows = told.entry(host.to_string()).or_default();
    knows.retain(|(k, _, _)| k != id);
    if on {
        knows.push((id.to_string(), port, true));
    }
}

/// The tell loop: a round at start when a sink is known, at every change, and every
/// `TELL_EVERY` while a sink is known or an `on: false` is still to be told. With neither, it
/// only waits for a change: no file is read, nothing is sent.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut changes = state.sinks.subscribe();
        let mut told = Told::new();
        // The host list as the last round read it: a device on it then and gone now was taken off.
        let mut listed: Option<Vec<String>> = None;
        let mut due = any(&state);
        loop {
            if due {
                round(&state, &mut told, &mut listed, &mut changes).await;
            }
            let periodic = any(&state) || told.values().any(|v| !v.is_empty());
            tokio::select! {
                changed = changes.changed() => if changed.is_err() { return },
                _ = tokio::time::sleep(TELL_EVERY), if periodic => {}
            }
            due = true;
        }
    })
}

fn any(state: &State) -> bool {
    state.sinks.local().is_some() || !state.sinks.remote().is_empty()
}

/// One round: drops the sinks of devices taken off `hosts.json` since the last round (`listed`), then tells every
/// known device what it was not told yet. A sink on a device that was never on the list stays: the relay key is all
/// the center service asks for (center spec §11), so a device need not be added to be used for it.
async fn round(state: &Arc<State>, told: &mut Told, listed: &mut Option<Vec<String>>, changes: &mut watch::Receiver<u64>) {
    let own = own_id(state);
    let now = known_ids(&state.home);
    let sinks: Vec<String> = state.sinks.remote().into_iter().map(|(id, _)| id).collect();
    for id in taken_off(listed.as_deref(), now.as_deref(), &sinks) {
        forget(state, &id, "hosts");
    }
    if now.is_some() {
        *listed = now;
    }
    // This round sees the table as it is now, the forgets above included: they do not call for
    // another round. A change from here on does.
    changes.borrow_and_update();
    for (from, id, port, on) in state.sinks.take_heard() {
        note(told, &from, &id, port, on);
    }
    let hosts: Vec<String> = known_hosts(&state.home).into_iter().map(|h| h.id).filter(|h| Some(h) != own.as_ref()).collect();
    told.retain(|h, _| hosts.contains(h));
    let mut sinks = state.sinks.remote();
    if let (Some(own), Some(port)) = (&own, state.sinks.local()) {
        sinks.push((own.clone(), port));
    }
    let plan = tell_plan(&hosts, &sinks, told);
    if plan.is_empty() {
        return;
    }
    let mut sends = JoinSet::new();
    for (host, say) in plan {
        let state = state.clone();
        sends.spawn(async move {
            let mut done = Vec::new();
            for (id, port, on) in say {
                let op = Op::StateSink { id: id.clone(), port, on };
                let got = tokio::time::timeout(crate::ipc::HOSTS_WAIT, pipe::set(&state, &host, &op)).await;
                done.push(((id, port, on), matches!(got, Ok(Ok(_)) | Ok(Err(PipeErr::Old)))));
            }
            (host, done)
        });
    }
    let (mut sent, mut failed) = (0, 0);
    while let Some(Ok((host, done))) = sends.join_next().await {
        for ((id, port, on), told_it) in done {
            if told_it {
                sent += 1;
                note(told, &host, &id, port, on);
            } else {
                failed += 1;
            }
        }
    }
    state.log.event(Lvl::Info, "state_sink_told", json!({"sent": sent, "failed": failed}));
}

/// Of the devices with a sink (`sinks`), those on the host list `before` and not on `now`. No list now (no file,
/// or one that cannot be read) takes nobody off; neither does a first look (`before` None).
fn taken_off(before: Option<&[String]>, now: Option<&[String]>, sinks: &[String]) -> Vec<String> {
    let (Some(before), Some(now)) = (before, now) else { return vec![] };
    sinks.iter().filter(|id| before.contains(id) && !now.contains(id)).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_device_taken_off_the_list_loses_its_sink() {
        let v = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let sinks = v(&["111111111", "222222222"]);
        // 222 was never listed: it stays.
        assert_eq!(taken_off(Some(&v(&["111111111"])), Some(&v(&["111111111"])), &sinks), Vec::<String>::new());
        // 111 was listed and is gone.
        assert_eq!(taken_off(Some(&v(&["111111111", "333333333"])), Some(&v(&["333333333"])), &sinks), v(&["111111111"]));
        assert_eq!(taken_off(None, Some(&v(&[])), &sinks), Vec::<String>::new());
        assert_eq!(taken_off(Some(&v(&["111111111"])), None, &sinks), Vec::<String>::new());
    }

    fn s(id: &str, port: u16) -> (String, u16) {
        (id.to_string(), port)
    }

    #[test]
    fn the_relay_list_adds_and_takes_back_only_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        assert!(sinks.learn("333333333", 8102)); // heard elsewhere
        assert_eq!(sinks.relay_list(&[s("111111111", 8102)], &[]), vec![("111111111".to_string(), 8102, true)]);
        // Restarted: the mark is kept on disk. Gone from the list, it is not dropped at once any more (reliability
        // step 1, A1): it waits to be tried (`unlisted`).
        let (sinks, _) = Sinks::load(dir.path());
        assert_eq!(sinks.relay_list(&[], &[]), vec![]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)]);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102), s("333333333", 8102)], "what the relay never told of stays");
        // Told by the relay, then gone from its list. This used to drop it even though it was heard elsewhere
        // first; now a sink with another source is kept (reliability spec §4.1 「另有出处的不删」): only the
        // relay's mark goes, and it is not tried.
        sinks.relay_list(&[s("333333333", 8102)], &[]);
        assert_eq!(sinks.relay_list(&[], &[]), vec![]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)]);
        assert!(sinks.remote().contains(&s("333333333", 8102)));
    }

    #[test]
    fn an_empty_relay_list_drops_nothing_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        assert_eq!(sinks.relay_list(&[], &[]), vec![]);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)]);
    }

    #[test]
    fn a_sink_heard_only_from_the_relay_is_dropped_after_three_misses() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        sinks.relay_list(&[], &[]);
        assert_eq!(sinks.probed("111111111", false), None);
        assert_eq!(sinks.probed("111111111", false), None);
        assert_eq!(sinks.probed("111111111", false), Some(8102));
        assert!(sinks.remote().is_empty());
        assert!(sinks.unlisted().is_empty());
        // Gone on disk too.
        let (again, _) = Sinks::load(dir.path());
        assert!(again.remote().is_empty());
        // One not waiting to be tried is not touched.
        assert_eq!(sinks.probed("222222222", false), None);
    }

    #[test]
    fn an_answer_clears_the_misses() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        sinks.relay_list(&[], &[]);
        for answered in [false, false, true, false, false] {
            assert_eq!(sinks.probed("111111111", answered), None);
        }
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)], "still tried: the relay does not list it");
    }

    #[test]
    fn listed_again_is_no_longer_probed() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        sinks.relay_list(&[], &[]);
        assert_eq!(sinks.probed("111111111", false), None);
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        assert!(sinks.unlisted().is_empty());
        // Its misses are gone with it: three more are needed once it is unlisted again.
        sinks.relay_list(&[], &[]);
        assert_eq!(sinks.probed("111111111", false), None);
        assert_eq!(sinks.probed("111111111", false), None);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
    }

    #[test]
    fn a_sink_with_another_source_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        // Heard by a notice or a share list first.
        assert!(sinks.learn("111111111", 8102));
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        assert_eq!(sinks.relay_list(&[], &[]), vec![]);
        assert!(sinks.unlisted().is_empty());
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
        // On `hosts.json` (the second argument): the same.
        sinks.relay_list(&[s("222222222", 8103)], &[]);
        assert_eq!(sinks.relay_list(&[], &["222222222".to_string()]), vec![]);
        assert!(sinks.unlisted().is_empty());
        assert_eq!(sinks.remote(), vec![s("111111111", 8102), s("222222222", 8103)]);
        // Forgotten (its share gone, an `on: false`): that is still the end of it.
        assert!(sinks.forget("111111111"));
        assert_eq!(sinks.remote(), vec![s("222222222", 8103)]);
    }

    #[test]
    fn a_notice_passed_on_does_not_keep_a_sink() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        // Another device told of 111 (it heard it from the relay too): that is no source of its own.
        let heard = ("222222222".to_string(), "111111111".to_string(), 8102, true);
        assert_eq!(sinks.change("111111111", Some(8102), Some(heard), false), None);
        sinks.relay_list(&[], &[]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)]);
        // 111 itself telling of it vouches, and it is no longer tried.
        let heard = ("111111111".to_string(), "111111111".to_string(), 8102, true);
        assert_eq!(sinks.change("111111111", Some(8102), Some(heard), true), None);
        assert!(sinks.unlisted().is_empty());
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
    }

    fn unlisted_111(dir: &Path) -> Sinks {
        let (sinks, _) = Sinks::load(dir);
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        sinks.relay_list(&[], &[]);
        sinks
    }

    #[tokio::test]
    async fn probe_round_drops_after_three_rounds_without_an_answer() {
        let dir = tempfile::tempdir().unwrap();
        let sinks = unlisted_111(dir.path());
        let ask = |_: String, _: u16| async { false };
        assert_eq!(probe_round(&sinks, ask).await, vec![]);
        assert_eq!(probe_round(&sinks, ask).await, vec![]);
        assert_eq!(probe_round(&sinks, ask).await, vec![s("111111111", 8102)]);
        assert!(sinks.remote().is_empty());
        assert_eq!(probe_round(&sinks, ask).await, vec![], "nothing is left to try");
    }

    #[tokio::test]
    async fn probe_round_keeps_one_that_answers() {
        let dir = tempfile::tempdir().unwrap();
        let sinks = unlisted_111(dir.path());
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..10 {
            let asked = asked.clone();
            let ask = move |id: String, port: u16| {
                assert_eq!((id.as_str(), port), ("111111111", 8102));
                asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async { true }
            };
            assert_eq!(probe_round(&sinks, ask).await, vec![]);
        }
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 10);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
    }

    #[tokio::test]
    async fn a_sink_in_hosts_json_is_never_probed() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.relay_list(&[s("111111111", 8102)], &[]);
        sinks.relay_list(&[], &["111111111".to_string()]);
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        for _ in 0..5 {
            let asked = asked.clone();
            let ask = move |_: String, _: u16| {
                asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                async { false }
            };
            assert_eq!(probe_round(&sinks, ask).await, vec![]);
        }
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
    }

    #[test]
    fn every_drop_says_why() {
        assert_eq!(off_reason("shares"), Some("unshared"));
        assert_eq!(off_reason("outbox"), Some("unshared"));
        assert_eq!(off_reason("notice"), Some("told_off"));
        assert_eq!(off_reason("hosts"), Some("taken_off"));
        assert_eq!(off_reason("relay"), Some("relay_gone_unreachable"));
    }

    #[test]
    fn old_saved_files_still_load() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"[{"id":"111111111","port":8102,"relay":true}]"#).unwrap();
        let (sinks, why) = Sinks::load(dir.path());
        assert_eq!(why, None);
        assert_eq!(sinks.remote(), vec![s("111111111", 8102)]);
        // The relay's mark was read: gone from its list, it waits to be tried.
        sinks.relay_list(&[], &[]);
        assert_eq!(sinks.unlisted(), vec![s("111111111", 8102)]);
        // Learned elsewhere: the mark of another source is kept over a restart.
        assert!(sinks.learn("222222222", 8103));
        let (again, _) = Sinks::load(dir.path());
        again.relay_list(&[s("222222222", 8103)], &[]);
        again.relay_list(&[], &[]);
        assert_eq!(again.unlisted(), vec![s("111111111", 8102)], "222 has another source: not tried");
        assert!(again.remote().contains(&s("222222222", 8103)));
    }

    #[test]
    fn the_smallest_id_wins() {
        // Before any is in use the smallest ID is taken. Once one is in use it is kept while it is there
        // (`the_sink_in_use_is_kept_while_it_answers`), so every case here starts from a table not used yet: this
        // test used to learn 111 after 222 had been chosen and still expect 111 (reliability step 1, A3).
        let dir = tempfile::tempdir().unwrap();
        let (sinks, why) = Sinks::load(dir.path());
        assert_eq!(why, None);
        assert_eq!(sinks.dest(Some("333333333")), None);
        assert!(sinks.learn("222222222", 1));
        assert!(sinks.learn("111111111", 2));
        let fresh = |local: Option<u16>| {
            let (sinks, _) = Sinks::load(dir.path());
            sinks.set_local(local);
            sinks
        };
        assert!(sinks.set_local(Some(3)));
        assert!(!sinks.set_local(Some(3)));
        assert_eq!(sinks.dest(Some("333333333")), Some(Dest::Remote { id: "111111111".into(), port: 2 }));
        assert_eq!(fresh(Some(3)).dest(Some("000000001")), Some(Dest::Local(3)));
        assert_eq!(fresh(Some(3)).dest(None), Some(Dest::Local(3)));
        assert_eq!(fresh(None).dest(None), Some(Dest::Remote { id: "111111111".into(), port: 2 }));
    }

    #[test]
    fn the_sink_in_use_is_kept_while_it_answers() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let me = Some("999999999");
        let remote = |id: &str, port| Some(Dest::Remote { id: id.into(), port });
        assert!(sinks.learn("222222222", 8102));
        assert_eq!(sinks.dest(me), remote("222222222", 8102));
        assert_eq!(sinks.would_switch(me), None);
        assert!(sinks.learn("111111111", 8103));
        assert_eq!(sinks.dest(me), remote("222222222", 8102), "in use: kept");
        assert_eq!(sinks.would_switch(me), Some((Key::Remote("222222222".into()), Key::Remote("111111111".into()))));
        assert!(matches!(sinks.switch_check(me, Instant::now()), Switch::In(_)), "not yet: it is new");
        // A new port of the one in use is still that one.
        assert!(sinks.learn("222222222", 9000));
        assert_eq!(sinks.dest(me), remote("222222222", 9000));
        let mut rx = sinks.subscribe();
        rx.borrow_and_update();
        assert!(sinks.switch_to(Key::Remote("111111111".into())));
        assert!(rx.has_changed().unwrap(), "the outbox follows a switch");
        assert_eq!(sinks.dest(me), remote("111111111", 8103));
        assert_eq!(sinks.would_switch(me), None);
        assert!(!sinks.switch_to(Key::Remote("333333333".into())), "not known: not switched to");
        // The last switch is kept for `rapp doctor` (reliability step 1 §7.7).
        assert_eq!(sinks.switched(), None);
        sinks.log_switch(&Key::Remote("222222222".into()), &Key::Remote("111111111".into()), me, "smaller");
        let s = sinks.switched().unwrap();
        assert_eq!((&s["from"], &s["to"], &s["reason"]), (&json!("222222222"), &json!("111111111"), &json!("smaller")));
        assert!(s["at"].as_u64().is_some_and(|t| t > 1_700_000_000));
        // This device's own one in use: kept too.
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(3));
        assert_eq!(sinks.dest(Some("555555555")), Some(Dest::Local(3)));
        assert!(sinks.learn("000000001", 4));
        assert_eq!(sinks.dest(Some("555555555")), Some(Dest::Local(3)));
        assert_eq!(sinks.would_switch(Some("555555555")), Some((Key::Local, Key::Remote("000000001".into()))));
    }

    #[test]
    fn the_smaller_one_wins_after_five_minutes() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let me = Some("999999999");
        let (old, new) = (Key::Remote("222222222".into()), Key::Remote("111111111".into()));
        let mins = |m: u64, s: u64| Duration::from_secs(m * 60 + s);
        assert!(sinks.learn("222222222", 8102));
        assert!(sinks.dest(me).is_some());
        assert_eq!(sinks.switch_check(me, Instant::now() + mins(10, 0)), Switch::No, "nothing smaller");
        assert!(sinks.learn("111111111", 8103));
        let t = Instant::now();
        assert!(matches!(sinks.switch_check(me, t + mins(4, 59)), Switch::In(d) if d <= Duration::from_secs(1)));
        assert_eq!(sinks.switch_check(me, t + mins(5, 0)), Switch::Now(old.clone(), new.clone()));
        // Gone in between and back: the five minutes start over.
        assert!(sinks.forget("111111111"));
        assert!(sinks.learn("111111111", 8103));
        let t = Instant::now();
        assert!(matches!(sinks.switch_check(me, t + mins(4, 59)), Switch::In(_)));
        assert_eq!(sinks.switch_check(me, t + mins(5, 0)), Switch::Now(old, new.clone()));
        assert!(sinks.switch_to(new));
        assert_eq!(sinks.dest(me), Some(Dest::Remote { id: "111111111".into(), port: 8103 }));
        assert_eq!(sinks.switch_check(me, t + mins(10, 0)), Switch::No);
        // This device's own one in use does not win for ever either.
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(3));
        assert_eq!(sinks.dest(Some("555555555")), Some(Dest::Local(3)));
        assert!(sinks.learn("000000001", 4));
        let t = Instant::now();
        assert!(matches!(sinks.switch_check(Some("555555555"), t + mins(4, 59)), Switch::In(_)));
        assert_eq!(sinks.switch_check(Some("555555555"), t + mins(5, 0)), Switch::Now(Key::Local, Key::Remote("000000001".into())));
    }

    #[test]
    fn the_relays_smaller_one_needs_two_lists_in_a_row() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let me = Some("999999999");
        let later = || Instant::now() + SWITCH_AFTER;
        assert!(sinks.learn("222222222", 8102));
        assert!(sinks.dest(me).is_some());
        // Told of once by the relay: five minutes are not enough.
        sinks.relay_list(&[s("111111111", 8103)], &[]);
        assert_eq!(sinks.switch_check(me, later()), Switch::No);
        // On the next list too: switched to.
        let mut rx = sinks.subscribe();
        rx.borrow_and_update();
        sinks.relay_list(&[s("111111111", 8103)], &[]);
        assert!(rx.has_changed().unwrap(), "the probe loop hears of the second list");
        let now = Switch::Now(Key::Remote("222222222".into()), Key::Remote("111111111".into()));
        assert_eq!(sinks.switch_check(me, later()), now);
        // Off a list in between: two more in a row are needed.
        sinks.relay_list(&[], &[]);
        sinks.relay_list(&[s("111111111", 8103)], &[]);
        assert_eq!(sinks.switch_check(me, later()), Switch::No);
        sinks.relay_list(&[s("111111111", 8103)], &[]);
        assert_eq!(sinks.switch_check(me, later()), now);
        // Heard of from the device itself as well: the five minutes are enough.
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        assert!(sinks.learn("222222222", 8102));
        assert!(sinks.dest(me).is_some());
        sinks.relay_list(&[s("111111111", 8103)], &[]);
        // Its own notice (or share list): vouched for.
        sinks.change("111111111", Some(8103), None, true);
        assert!(matches!(sinks.switch_check(me, later()), Switch::Now(..)));
    }

    #[test]
    fn a_sink_that_is_dropped_hands_over_to_the_smallest() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let me = Some("999999999");
        assert!(sinks.learn("222222222", 8102));
        assert_eq!(sinks.dest(me), Some(Dest::Remote { id: "222222222".into(), port: 8102 }));
        assert!(sinks.learn("333333333", 8104));
        assert!(sinks.learn("111111111", 8103));
        assert!(sinks.forget("222222222"));
        assert_eq!(sinks.dest(me), Some(Dest::Remote { id: "111111111".into(), port: 8103 }));
        // A smaller one coming up changes nothing.
        sinks.relay_list(&[s("000000001", 8105)], &[]);
        assert_eq!(sinks.dest(me), Some(Dest::Remote { id: "111111111".into(), port: 8103 }));
        // This device's own one gone: the smallest of the rest.
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(3));
        assert_eq!(sinks.dest(Some("000000000")), Some(Dest::Local(3)));
        sinks.set_local(None);
        assert_eq!(sinks.dest(Some("000000000")), Some(Dest::Remote { id: "000000001".into(), port: 8105 }));
        // None left: none, and the next one known is taken as new.
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        assert!(sinks.learn("222222222", 1));
        assert!(sinks.dest(me).is_some());
        assert!(sinks.forget("222222222"));
        assert_eq!(sinks.dest(me), None);
        assert!(sinks.learn("333333333", 2));
        assert!(sinks.learn("111111111", 3));
        assert_eq!(sinks.dest(me), Some(Dest::Remote { id: "111111111".into(), port: 3 }));
    }

    #[test]
    fn ipc_says_which_are_on_the_relay_list() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(3));
        assert!(sinks.learn("333333333", 8104)); // heard elsewhere
        sinks.relay_list(&[s("111111111", 8102), s("222222222", 8103)], &[]);
        sinks.relay_list(&[s("222222222", 8103)], &[]); // 111 waits to be tried
        let list = sinks.ipc_list(Some("999999999"));
        let marks: Vec<(Value, Value, Value, Value)> =
            list.iter().map(|v| (v["id"].clone(), v["relay"].clone(), v["kept"].clone(), v["chosen"].clone())).collect();
        assert_eq!(
            marks,
            vec![
                (json!("111111111"), json!(false), json!(true), json!(true)),
                (json!("222222222"), json!(true), json!(false), json!(false)),
                (json!("333333333"), json!(false), json!(false), json!(false)),
                (json!("999999999"), json!(false), json!(false), json!(false)),
            ]
        );
        assert_eq!(list[3]["local"], json!(true));
        assert_eq!(list[0]["port"], json!(8102));
    }

    #[test]
    fn learned_sinks_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let mut rx = sinks.subscribe();
        assert!(sinks.learn("222222222", 8102));
        assert!(rx.has_changed().unwrap());
        rx.borrow_and_update();
        assert!(!sinks.learn("222222222", 8102), "the same again is no change");
        assert!(!rx.has_changed().unwrap());
        assert!(sinks.learn("111111111", 8103));
        let (again, why) = Sinks::load(dir.path());
        assert_eq!(why, None);
        assert_eq!(again.remote(), sinks.remote());
        assert_eq!(again.remote(), [s("111111111", 8103), s("222222222", 8102)]);
        assert!(sinks.forget("111111111") && sinks.forget("222222222"));
        assert!(!sinks.forget("222222222"));
        let text: Value = serde_json::from_slice(&std::fs::read(dir.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(text, json!([]));
        // An unreadable file is no sinks, and says why.
        std::fs::write(dir.path().join(FILE), "{ not json").unwrap();
        let (bad, why) = Sinks::load(dir.path());
        assert!(why.is_some() && bad.remote().is_empty());
    }

    #[test]
    fn a_share_list_without_the_kind_forgets() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        let (me, id) = (Some("999999999"), "222222222");
        // What `saw` does with what `seen` says.
        let saw = |id: &str, items: &[Value]| {
            if let Some(port) = seen(me, id, items) {
                sinks.change(id, port, None, true);
            }
        };
        saw(id, &[json!({"port": 8000}), json!({"port": 8102, "kind": "state"})]);
        assert_eq!(sinks.remote(), [s(id, 8102)]);
        saw(id, &[json!({"port": 8102})]);
        assert!(sinks.remote().is_empty());
        // Not a device ID, or this device itself: the list is not looked at.
        assert_eq!(seen(me, "gpu1", &[json!({"port": 8102, "kind": "state"})]), None);
        assert_eq!(seen(me, "999999999", &[json!({"port": 8102, "kind": "state"})]), None);
        assert_eq!(seen(me, id, &[json!({"port": 0, "kind": "state"})]), Some(None));
    }

    #[test]
    fn what_to_tell_each_host() {
        let hosts = ["111111111".to_string(), "222222222".to_string()];
        let on = |id: &str, port| (id.to_string(), port, true);
        let off = |id: &str, port| (id.to_string(), port, false);
        let mut told = Told::new();
        // Nothing known, nothing told: nothing to say.
        assert!(tell_plan(&hosts, &[], &told).is_empty());
        // A sink on 222222222: the other host is told, 222222222 is not told about itself.
        let sinks = [s("222222222", 8102)];
        assert_eq!(tell_plan(&hosts, &sinks, &told), [("111111111".to_string(), vec![on("222222222", 8102)])]);
        // Told the same before: nothing to say.
        told.insert("111111111".into(), vec![on("222222222", 8102)]);
        assert!(tell_plan(&hosts, &sinks, &told).is_empty());
        // A second sink elsewhere: both hosts hear of it, the sink's host too.
        let sinks = [s("222222222", 8102), s("333333333", 8102)];
        assert_eq!(
            tell_plan(&hosts, &sinks, &told),
            [("111111111".to_string(), vec![on("333333333", 8102)]), ("222222222".to_string(), vec![on("333333333", 8102)])]
        );
        // A new port is told as `on` (the receiver replaces the old one), not `off` first.
        let moved = [s("222222222", 9000)];
        assert_eq!(tell_plan(&hosts[..1], &moved, &told), [("111111111".to_string(), vec![on("222222222", 9000)])]);
        // Gone: the host told of it hears `off`.
        assert_eq!(tell_plan(&hosts, &[], &told), [("111111111".to_string(), vec![off("222222222", 8102)])]);
        // Once `off` is told, nothing is left to say.
        note(&mut told, "111111111", "222222222", 8102, false);
        assert!(tell_plan(&hosts, &[], &told).is_empty());
        // A host never hears of its own sink, either way: 222222222 told of its own (it said so
        // itself) and that sink gone is nothing to say to 222222222.
        let mut told = Told::new();
        told.insert("222222222".into(), vec![on("222222222", 8102)]);
        assert!(tell_plan(&hosts[1..], &[], &told).is_empty());
        assert!(tell_plan(&hosts[1..], &[s("222222222", 8102)], &told).is_empty());
    }
}