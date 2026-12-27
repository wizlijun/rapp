//! `adopt` (adopt-term spec §2.1–§2.3): a person hands a text terminal of this device to its Host, or takes it back. Only the
//! list changes: who opened the terminal (`by`) stays as it was, so no gate lets the Host do more (§2.6).
//!
//! Where the request comes from is the process that ran it ([`AdoptReq::caller_pid`], found in a terminal by [`Worker::run_in`]),
//! never what it says. A person (the app, or a process in no terminal of rApp's) hands one over at once; from any terminal of
//! rApp's a card on the terminal to hand over waits for a person to allow it. A terminal is taken back at once by a person, by
//! the Host and by any terminal that is not one of the Host's (§2.3).

use super::*;
use crate::serve::adopt::{self, Entry, MAX_ADOPTED};
#[cfg(feature = "full")]
use rapp_patrol::people::{self, Node, Whose};
/// Without `full` (the JetKVM build) there is no Host, so nobody is one of its people.
#[cfg(not(feature = "full"))]
type Whose = ();
#[cfg(not(feature = "full"))]
const STEPS: usize = 8;
#[cfg(feature = "full")]
const STEPS: usize = rapp_patrol::people::STEPS;
use std::collections::BTreeMap;

/// Why a terminal may not be handed to the Host: `{"error": CANNOT, "why": …, "msg": …}`.
pub const CANNOT: &str = "cannot adopt";
/// The Host already has [`MAX_ADOPTED`] terminals handed to it.
pub const FULL: &str = "adopt full";
/// There is no Host at work on this device (no Host Agent terminal marked).
pub const NO_HOST: &str = "no host";
/// A terminal of the Host's (one handed to it, its crew, those they opened) may not take one back itself.
pub const CREW: &str = "crew";

/// What an `adopt` asks. `caller_pid` is the process that ran the command; `here` this device's id.
#[derive(Deserialize, Debug)]
pub struct AdoptReq {
    pub term: String,
    /// Take it back.
    #[serde(default)]
    pub off: bool,
    /// The service made sure a person asks (the app of a paired device): at once.
    #[serde(default)]
    pub person: bool,
    #[serde(default)]
    pub caller_pid: Option<u32>,
    #[serde(default)]
    pub here: Option<String>,
    /// How long to wait for a person, as `--hold`.
    #[serde(default)]
    pub hold: Option<u64>,
    /// Ask a person on a card though it comes from no terminal here: the service could not make sure a person asks (another
    /// device, not said to be the app).
    #[serde(default)]
    pub ask: bool,
}

/// The answer of [CANNOT]: `why` in a word, `msg` in words for a person and as their code (`adopt_<why>`, i18n spec §2.3).
fn cannot(id: &str, why: &str, msg: &str) -> Value {
    json!({ "error": CANNOT, "why": why, "msg": msg, "msg_code": format!("adopt_{why}"), "term": id })
}

impl Worker {
    /// Whether the terminal `id` is handed to the Host.
    pub(crate) fn is_adopted(&self, id: &str) -> bool {
        super::super::lock(&self.adopted).contains_key(id)
    }

    /// Hands `id` to the Host, or takes it back; written down at once. Every watch hears it now. Whether it changed.
    pub(super) fn set_adopted(&self, id: &str, on: bool) -> bool {
        let map = {
            let mut m = super::super::lock(&self.adopted);
            let changed = if on { m.insert(id.to_string(), Entry { at: super::super::unix_now() }).is_none() } else { m.remove(id).is_some() };
            if !changed {
                return false;
            }
            m.clone()
        };
        self.adopted_changed(&map);
        true
    }

    fn adopted_changed(&self, map: &BTreeMap<String, Entry>) {
        if let Err(e) = adopt::save(&self.opts.pty_dir, map) {
            eprintln!("{{\"ev\":\"adopt_unsaved\",\"err\":{}}}", json!(e.to_string()));
        }
        #[cfg(unix)]
        self.restart_retain();
        self.rescan.send_modify(|g| *g += 1);
    }

    /// Takes off the list those that are ended, exited, cleared or have no record (spec §2.1.1); `live` are those alive now.
    pub(crate) fn prune_adopted(&self, live: &[Status]) {
        let map = {
            let mut m = super::super::lock(&self.adopted);
            let before = m.len();
            m.retain(|id, _| {
                let alive = live.iter().any(|s| pty_id(s) == *id);
                adopt::keeps(key::named(id).and_then(|k| saved::read(&self.opts.pty_dir, &k)).as_ref(), alive)
            });
            if m.len() == before {
                return;
            }
            m.clone()
        };
        self.adopted_changed(&map);
    }

    /// The terminals of `live` as the rule of the Host's people sees them (§2.1.3).
    #[cfg(not(feature = "full"))]
    pub(super) fn people_of(&self, _live: &[Status]) -> BTreeMap<String, Whose> {
        BTreeMap::new()
    }

    /// The terminals of `live` as the rule of the Host's people sees them (§2.1.3).
    #[cfg(feature = "full")]
    pub(super) fn people_of(&self, live: &[Status]) -> BTreeMap<String, Whose> {
        let here = super::super::lock(&self.here).clone();
        let nodes: Vec<Node> = live
            .iter()
            .map(|s| Node {
                id: pty_id(s),
                by: s.by().map(|b| (b.dev.clone(), b.term.clone())),
                host_agent: self.is_host(s),
                adopted: self.is_adopted(&pty_id(s)),
                dead: false,
            })
            .collect();
        people::host_people(here.as_deref(), &nodes, &[])
    }

    /// How many handed over count against [`MAX_ADOPTED`] (§2.1.2): alive, or taken away and to be opened again (not stopped);
    /// not those put away.
    fn adopted_count(&self, live: &[Status]) -> usize {
        let ids: Vec<String> = super::super::lock(&self.adopted).keys().cloned().collect();
        ids.iter()
            .filter(|id| {
                live.iter().any(|s| pty_id(s) == **id)
                    || key::named(id).and_then(|k| saved::read(&self.opts.pty_dir, &k)).is_some_and(|s| s.restorable())
                        && self.restart.entry(id).stopped.is_none()
            })
            .count()
    }

    /// Hands `id` to the Host, counted and written under the open lock (§2.1.2 C6): two at once never make one too many.
    pub(super) async fn adopt_now(&self, id: &str) -> Value {
        let _one = self.opening.lock().await;
        if self.is_adopted(id) {
            return json!({ "ok": true, "term": id, "adopted": true, "changed": false });
        }
        let (live, _) = self.sure_statuses().await;
        self.prune_adopted(&live);
        if self.adopted_count(&live) >= MAX_ADOPTED {
            return json!({ "error": FULL, "term": id });
        }
        self.set_adopted(id, true);
        json!({ "ok": true, "term": id, "adopted": true, "changed": true })
    }

    /// `adopt` (spec §2.3): hands `req.term` to this device's Host, or with `off` takes it back. The answer: `adopted` as it is
    /// now, with `changed`; else why not (`no host`, `cannot adopt`, `adopt full`, `crew`), or `waiting` / `denied` for a card.
    pub(crate) async fn adopt_cmd(&self, req: &AdoptReq, gone: impl Future<Output = ()>) -> Value {
        if let Some(h) = req.here.as_deref() {
            self.heard_here(h);
        }
        let here = super::super::lock(&self.here).clone().unwrap_or_default();
        // The terminal the command was run in: by its process, never by what it says.
        let from = match req.caller_pid.filter(|_| !req.person) {
            Some(pid) => match self.run_in(pid).await {
                Ok(s) => s,
                Err(e) => return json!({ "error": e, "term": req.term }),
            },
            None => None,
        };
        let st = match self.resolve(&req.term).await {
            Ok(st) => st,
            Err(e) => {
                // Put away, say: it may still be taken back, by its id.
                if req.off && e["error"] == code::NOT_FOUND && is_term(&req.term) && self.is_adopted(&req.term) {
                    let (live, _) = self.sure_statuses().await;
                    if let Some(v) = self.crew_refused(from.as_ref(), &live, &req.term) {
                        return v;
                    }
                    self.set_adopted(&req.term, false);
                    return json!({ "ok": true, "term": req.term, "adopted": false, "changed": true });
                }
                return e;
            }
        };
        let id = pty_id(&st);
        let (live, _) = self.sure_statuses().await;
        if req.off {
            if let Some(v) = self.crew_refused(from.as_ref(), &live, &id) {
                return v;
            }
            let changed = self.set_adopted(&id, false);
            return json!({ "ok": true, "term": id, "adopted": false, "changed": changed });
        }
        if self.is_adopted(&id) {
            return json!({ "ok": true, "term": id, "adopted": true, "changed": false });
        }
        if super::super::lock(&self.host).is_none() {
            return json!({ "error": NO_HOST, "term": id });
        }
        if let Some(v) = self.not_to_adopt(&st, &live, &here) {
            return v;
        }
        if from.is_none() && !req.ask {
            return self.adopt_now(&id).await;
        }
        // From a terminal of rApp's: a person says.
        if self.adopted_count(&live) >= MAX_ADOPTED {
            return json!({ "error": FULL, "term": id });
        }
        let caller = from.as_ref().map(|f| Caller { dev: here.clone(), term: pty_id(f) });
        let host = super::super::lock(&self.host).clone();
        let hosts = caller.as_ref().is_some_and(|c| host.as_deref() == Some(c.term.as_str()) || self.people_of(&live).contains_key(&c.term));
        let who = caller.as_ref().and_then(|c| Asker::new(&here, Some(c), None));
        self.adopt_card(who, hosts, &st, req.hold, gone).await
    }

    /// Why the live terminal `st` may not be handed to the Host (§2.2.3), as the answer; none when it may.
    fn not_to_adopt(&self, st: &Status, live: &[Status], here: &str) -> Option<Value> {
        let id = pty_id(st);
        if self.is_host(st) {
            return Some(cannot(&id, "host", "这是 Host 自己"));
        }
        if self.people_of(live).contains_key(&id) {
            return Some(cannot(&id, "crew", "本来就归 Host 管"));
        }
        if self.is_risk(&id) {
            return Some(cannot(&id, "risk", "外部风险卡片不能交给 Host"));
        }
        // Up the chain of who opened it: each one on this device.
        let mut by = st.by().cloned();
        for _ in 0..STEPS {
            let Some(b) = by else { break };
            if b.dev != here {
                return Some(cannot(&id, "far", "是别的电脑开的"));
            }
            by = live.iter().find(|s| pty_id(s) == b.term).and_then(|s| s.by().cloned());
        }
        if st.key.is_none() {
            return Some(cannot(&id, "old", "这个终端太老，重启后回不来"));
        }
        None
    }

    /// The answer when `from` (the terminal the command was run in) may not take `id` back: it is one of the Host's (handed to
    /// it, its crew, those they opened; the Host itself may).
    fn crew_refused(&self, from: Option<&Status>, live: &[Status], id: &str) -> Option<Value> {
        let from = pty_id(from?);
        self.people_of(live).contains_key(&from).then(|| json!({ "error": CREW, "term": id }))
    }

    /// `adopted`: every terminal handed to the Host, as `rapp host status` shows them: alive or not, put away, to be opened
    /// again, stopped; when it was opened again.
    pub(crate) async fn adopted_list(&self) -> Value {
        let (live, _) = self.sure_statuses().await;
        self.prune_adopted(&live);
        let map = super::super::lock(&self.adopted).clone();
        let rows: Vec<Value> = map
            .iter()
            .map(|(id, e)| {
                let alive = live.iter().find(|s| pty_id(s) == *id);
                let snap = key::named(id).and_then(|k| saved::read(&self.opts.pty_dir, &k));
                let name = alive.map(|s| s.name.clone()).or_else(|| snap.as_ref().map(|s| s.name.clone())).unwrap_or_default();
                let parked = alive.is_none() && snap.as_ref().and_then(|s| s.end.as_ref()).is_some_and(|e| e.how == "parked");
                let stopped = self.restart.entry(id).stopped;
                let mut v = json!({ "id": id, "name": super::super::plain(name), "at": e.at, "alive": alive.is_some(), "parked": parked });
                if let Some(s) = alive {
                    v["st"] = json!(s.st());
                    if let Some(t) = self.restart.restarted(id, s.pid) {
                        v["restarted"] = json!(t);
                    }
                }
                if alive.is_none() && !parked {
                    v["stopped"] = json!(stopped.is_some());
                }
                v
            })
            .collect();
        json!({ "ok": true, "adopted": rows })
    }
}
