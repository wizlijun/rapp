//! The outbox: while a state service is known, the terminal session lists go through the diff
//! into the 200-event cache, and from there to the chosen service (spec §7).
//! `diff`/`cache` are the pure logic, `send` speaks HTTP to the service, `pump` is the one task
//! that feeds and sends; this file runs it: which service, which source, and `rapp center`.

mod cache;
mod diff;
mod pump;
pub(crate) mod send;

pub use cache::Cache;
pub use diff::Diff;
#[cfg(test)]
pub use pump::pump;
pub use pump::{backoff, PumpEnd, Stats};
pub use send::{Dial, DialErr};

use crate::pipe::{self, PipeErr};
use crate::sink::{self, Dest, Sinks};
use crate::state::State;
use rapp_net::log::{Log, Lvl};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinHandle;

/// While terminal sessions are off, `term.json` is looked at again this often (or when IPC
/// `set_term` pokes). Only the file is read: no worker is started.
pub const SOURCE_RETRY: Duration = Duration::from_secs(60);
/// A worker watch that ended is opened again after this long.
const REWATCH: Duration = Duration::from_secs(2);
/// Session lists waiting for the pump, at most.
const LISTS_MAX: usize = 64;
/// `emit` events waiting for the pump, at most; the oldest goes first.
const EMITS_MAX: usize = 50;

/// Who the events are from.
#[derive(Clone, Debug)]
pub struct Me {
    pub fp: String,
    pub id: Option<String>,
    /// This device's name, read for each event: a rename shows in the next one.
    pub device: crate::own_name::Name,
    pub epoch: String,
    /// Where `n` comes from: the outbox's, shared by every pump run.
    pub numbers: Numbers,
}

/// The event numbers of one start of `rapp-service`. Every pump run (and its cache) takes from
/// the same counter, so `n` only rises within the epoch (spec §6): a run that started again from
/// 1 would be taken by the service as events it has seen.
#[derive(Clone, Debug)]
pub struct Numbers(Arc<AtomicU64>);

impl Default for Numbers {
    fn default() -> Self {
        Numbers(Arc::new(AtomicU64::new(1)))
    }
}

impl Numbers {
    /// The next number.
    pub fn take(&self) -> u64 {
        self.0.fetch_add(1, Ordering::Relaxed)
    }
}

/// A fresh epoch: 6 random hex characters.
pub fn new_epoch() -> String {
    use rand::Rng;
    let n: u32 = rand::rng().random_range(0..0x100_0000);
    format!("{n:06x}")
}

/// What the outbox is doing, on `State`.
pub struct Outbox {
    stats: Mutex<Stats>,
    /// The service it sends to now; None when there is none.
    dest: Mutex<Option<Dest>>,
    /// Woken when terminal sessions may have been turned on.
    poke: Notify,
    /// The numbers of this start, for every run.
    numbers: Numbers,
    /// `emit` bodies the pump has not taken yet.
    emits: Mutex<VecDeque<Value>>,
    /// Woken when `emits` got one.
    emit_wake: Notify,
    /// Woken when this device was renamed: the run starts again, so what it sends carries the new name.
    rename: Notify,
    /// Woken each time the pump connects to the service: `own_name` writes the name then.
    pub connected: Notify,
}

impl Outbox {
    pub fn new() -> Outbox {
        Outbox { stats: Mutex::default(), dest: Mutex::new(None), poke: Notify::new(), numbers: Numbers::default(), emits: Mutex::default(), emit_wake: Notify::new(), rename: Notify::new(), connected: Notify::new() }
    }

    /// Queue an `emit` event body for the central service and wake the pump. False (nothing kept)
    /// when there is no service to send to.
    pub fn emit(&self, body: Value) -> bool {
        if self.dest.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
            return false;
        }
        let mut q = self.emits.lock().unwrap_or_else(|e| e.into_inner());
        if q.len() >= EMITS_MAX {
            q.pop_front();
        }
        q.push_back(body);
        drop(q);
        self.emit_wake.notify_one();
        true
    }

    /// What `emit` queued, oldest first.
    fn take_emits(&self) -> Vec<Value> {
        self.emits.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect()
    }

    /// This device was renamed (IPC `set_name`): the run for the chosen service starts again with the new name, so
    /// the service hears it with the snap that follows (and pushes it to the apps watching it).
    pub fn renamed(&self) {
        self.rename.notify_one();
    }

    /// Terminal sessions may have been turned on: look at `term.json` now, not at the next retry.
    pub fn poke(&self) {
        self.poke.notify_one();
    }

    /// A new start, for `dest`: nothing cached, nothing sent yet.
    fn reset(&self, dest: Option<Dest>) {
        *self.stats.lock().unwrap_or_else(|e| e.into_inner()) = Stats::default();
        *self.dest.lock().unwrap_or_else(|e| e.into_inner()) = dest;
        // Queued for the run before: not for this one.
        self.emits.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// The `outbox` of IPC `state`: the pump's `Stats` and `dest` (`{"local":port}`, `{"id","port"}`
/// or null). No device names.
pub fn status(state: &State) -> Value {
    status_of(&state.outbox)
}

fn status_of(o: &Outbox) -> Value {
    let mut v = serde_json::to_value(o.stats.lock().unwrap_or_else(|e| e.into_inner()).clone()).unwrap_or_default();
    v["dest"] = match o.dest.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        Some(Dest::Local(port)) => json!({"local": port}),
        Some(Dest::Remote { id, port }) => json!({"id": id, "port": port}),
        None => Value::Null,
    };
    v
}

/// Runs the outbox for as long as the service runs: nothing at all while no state service is
/// known; otherwise a pump to the chosen one, fed by this device's terminal sessions.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        // Once per start of `rapp-service` (spec §6): the service then waits for this epoch's snap.
        let epoch = new_epoch();
        let me = || {
            let cfg = state.cfg.lock().unwrap();
            Me { fp: state.identity.fp.to_string(), id: cfg.id.clone(), device: state.own_name.name.clone(), epoch: epoch.clone(), numbers: state.outbox.numbers.clone() }
        };
        let run = |dest: Dest| run_dest(state.clone(), me(), dest);
        let forget = |id: &str| sink::forget(&state, id, "outbox");
        follow(&state.sinks, || sink::own_id(&state), &state.outbox, &state.log, forget, run).await;
    })
}

/// Follows the chosen service: `run(dest)` while it stays the chosen one, started again for a new
/// one, stopped (its cache with it) when there is none. A remote service whose share is gone is
/// forgotten (`forget`, which changes `sinks`). Returns only when `sinks` is gone.
async fn follow<R, F>(
    sinks: &Sinks,
    own_id: impl Fn() -> Option<String>,
    outbox: &Outbox,
    log: &Log,
    forget: impl Fn(&str) -> bool,
    mut run: R,
) where
    R: FnMut(Dest) -> F,
    F: Future<Output = PumpEnd>,
{
    let mut changes = sinks.subscribe();
    loop {
        changes.borrow_and_update();
        let dest = sinks.dest(own_id().as_deref());
        outbox.reset(dest.clone());
        let Some(dest) = dest else {
            if changes.changed().await.is_err() {
                return;
            }
            continue;
        };
        let known = sinks.known();
        if known >= 2 {
            let (id, port, local) = match &dest {
                Dest::Local(port) => (own_id(), *port, true),
                Dest::Remote { id, port } => (Some(id.clone()), *port, false),
            };
            log.event(Lvl::Info, "outbox_sink", json!({"id": id, "port": port, "local": local, "known": known}));
        }
        let running = run(dest.clone());
        tokio::pin!(running);
        let end = loop {
            tokio::select! {
                end = &mut running => break Some(end),
                () = outbox.rename.notified() => break None,
                changed = changes.changed() => {
                    if changed.is_err() {
                        return;
                    }
                    if sinks.dest(own_id().as_deref()).as_ref() != Some(&dest) {
                        break None;
                    }
                }
            }
        };
        if end.is_some() {
            // The run is over and its cache gone with it: `rapp center` must not show what it had.
            outbox.reset(Some(dest.clone()));
        }
        // Stopped for another service (or none), or for a rename: start over at once. Gone: forget it, which is a
        // change. Anything else (or a forget that changed nothing) waits for a change, so a
        // service that keeps ending is not run again and again.
        let forgot = match (&end, &dest) {
            (None, _) => continue,
            (Some(PumpEnd::Gone), Dest::Remote { id, .. }) => forget(id),
            _ => false,
        };
        if !forgot && changes.changed().await.is_err() {
            return;
        }
    }
}

/// One run for `dest`: the pump, fed by this device's terminal sessions. Dropped, it stops both
/// (the worker watch with them) and its cache is gone.
async fn run_dest(state: Arc<State>, me: Me, dest: Dest) -> PumpEnd {
    let (tx, rx) = mpsc::channel(LISTS_MAX);
    let dial = StateDial { state: state.clone(), dest };
    tokio::select! {
        end = pump::pump_with(me, rx, Some(&state.outbox), dial, &state.log, &state.outbox.stats) => end,
        () = terms(&state, tx) => PumpEnd::ListsClosed,
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// The terminal source (spec §7.3): every list of the worker's watch, while terminal sessions are
/// on. A watch that ends is opened again after `REWATCH` (the diff stays in the pump, so only real
/// changes come of it). Off: `term.json` is looked at every `SOURCE_RETRY`, or when poked; the
/// sessions told before are told gone (an empty list). Returns when the pump is gone.
async fn terms(state: &Arc<State>, tx: mpsc::Sender<(Value, u64)>) {
    let mut told = false;
    loop {
        let on = matches!(crate::term::config(state), Ok(c) if c.allow);
        if !on {
            if std::mem::take(&mut told) && tx.send((json!({"terms": [], "hosts": []}), now())).await.is_err() {
                return;
            }
            tokio::select! {
                _ = tokio::time::sleep(SOURCE_RETRY) => {}
                _ = state.outbox.poke.notified() => {}
            }
            continue;
        }
        if let Ok(mut watch) = crate::term::watch_local(state).await {
            while let Ok(Some(list)) = watch.next().await {
                if tx.send((list, now())).await.is_err() {
                    return;
                }
                told = true;
            }
        }
        tokio::time::sleep(REWATCH).await;
    }
}

/// Reaches the chosen service: this device's own port, or a forward to the other device's port
/// (the way `rapp pipe` goes, so no local port map is needed).
pub(crate) struct StateDial {
    pub(crate) state: Arc<State>,
    pub(crate) dest: Dest,
}

impl Dial for StateDial {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        match &self.dest {
            Dest::Local(port) => match tokio::net::TcpStream::connect(("127.0.0.1", *port)).await {
                Ok(tcp) => Ok(Box::new(tcp)),
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => Err(DialErr::Down("refused")),
                Err(_) => Err(DialErr::Down("io")),
            },
            Dest::Remote { id, port } => pipe::open(&self.state, id, *port).await.map(|(p, _)| p).map_err(dial_err),
        }
    }
}

/// `not shared`: the service is gone (spec §7.2). The rest is for now only.
fn dial_err(e: PipeErr) -> DialErr {
    match e {
        PipeErr::Refused(why) if why == "not shared" => DialErr::Gone,
        PipeErr::Offline => DialErr::Down("offline"),
        // "not allowed": the share is there but this device is not on its allow list. That is
        // about this device only, so it is not Gone: forgetting would make every device told of
        // the sink forget it too, the allowed ones included. Tried again after the backoff.
        PipeErr::Refused(_) => DialErr::Down("refused"),
        _ => DialErr::Down("io"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tokio::sync::mpsc;

    fn me() -> Me {
        Me { fp: "a".repeat(64), id: Some("111111111".into()), device: "mac".into(), epoch: "e1".into(), numbers: Numbers::default() }
    }

    #[test]
    fn epoch_is_six_hex() {
        let e = new_epoch();
        assert_eq!(e.len(), 6);
        assert!(e.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn lists_become_the_sample_events() {
        let lists = include_str!("../../../../services/center/api/samples/term-lists.ndjson");
        let want: Vec<Value> = include_str!("../../../../services/center/api/samples/term-events.ndjson")
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let mut diff = Diff::default();
        let mut cache = Cache::new(me());
        let mut snap = None;
        for line in lists.lines() {
            let v: Value = serde_json::from_str(line).unwrap();
            let at = v["at"].as_u64().unwrap();
            let first = !diff.ready();
            let bodies = diff.feed(&v["list"], at);
            if first {
                snap = Some(cache.snap(diff.snap(), at));
            }
            for b in bodies {
                cache.push(b, at);
            }
        }
        let mut got = vec![snap.unwrap()];
        got.extend(cache.head(50));
        assert_eq!(got, want);
    }

    /// Dials only once `open` is notified, and then says the share is gone.
    struct GoneDial(Arc<Notify>);

    impl Dial for GoneDial {
        async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
            self.0.notified().await;
            Err(DialErr::Gone)
        }
    }

    fn list(state: &str, seq: u64) -> Value {
        json!({"terms":[{"id":"term:pty:a","name":"a","dead":false,"ps":{"state":state,"seq":seq,"since":seq}}],"hosts":[]})
    }

    #[tokio::test(start_paused = true)]
    async fn a_gone_dest_clears_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        assert!(sinks.learn("222222222", 8102));
        let outbox = Outbox::new();
        let open = Arc::new(Notify::new());
        let (tx, rx) = mpsc::channel(16);
        let mut rx = Some(rx);
        let dests = Mutex::new(vec![]);
        let run = |dest: Dest| {
            dests.lock().unwrap().push(dest);
            let (rx, dial, outbox) = (rx.take(), GoneDial(open.clone()), &outbox);
            async move {
                match rx {
                    Some(rx) => pump(me(), rx, dial, &Log::none(), &outbox.stats).await,
                    None => std::future::pending().await,
                }
            }
        };
        let drive = async {
            for (i, (state, seq)) in [("idle", 0), ("working", 1), ("blocked", 2)].into_iter().enumerate() {
                tx.send((list(state, seq), i as u64)).await.unwrap();
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
            let st = status_of(&outbox);
            assert_eq!((st["active"].clone(), st["cached"].clone()), (json!(true), json!(2)), "{st}");
            assert_eq!(st["dest"], json!({"id": "222222222", "port": 8102}), "{st}");
            open.notify_one();
            tokio::time::sleep(Duration::from_millis(1)).await;
        };
        let log = Log::none();
        tokio::select! {
            _ = follow(&sinks, || None, &outbox, &log, |id| sinks.forget(id), run) => panic!("follow ended"),
            () = drive => {}
        }
        assert!(sinks.remote().is_empty(), "the gone service is forgotten");
        let st = status_of(&outbox);
        assert_eq!(st, json!({"active":false,"cached":0,"sent":0,"dropped":0,"refused":0,"last_ok":null,"up":false,"dest":null}));
        assert_eq!(dests.lock().unwrap().len(), 1, "no new run without a service");
    }

    #[tokio::test(start_paused = true)]
    async fn a_rename_starts_the_run_again_with_the_new_name() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(8102));
        let outbox = Outbox::new();
        let runs = Mutex::new(0);
        let run = |_: Dest| {
            *runs.lock().unwrap() += 1;
            std::future::pending::<PumpEnd>()
        };
        let drive = async {
            tokio::time::sleep(Duration::from_millis(1)).await;
            assert_eq!(*runs.lock().unwrap(), 1);
            outbox.renamed();
            tokio::time::sleep(Duration::from_millis(1)).await;
        };
        let log = Log::none();
        tokio::select! {
            _ = follow(&sinks, || None, &outbox, &log, |_| false, run) => panic!("follow ended"),
            () = drive => {}
        }
        assert_eq!(*runs.lock().unwrap(), 2, "the run starts again, so its events carry the new name");
    }

    #[tokio::test(start_paused = true)]
    async fn an_ended_run_leaves_no_stats() {
        let dir = tempfile::tempdir().unwrap();
        let (sinks, _) = Sinks::load(dir.path());
        sinks.set_local(Some(8102));
        let outbox = Outbox::new();
        let runs = Mutex::new(0);
        let run = |_: Dest| {
            *runs.lock().unwrap() += 1;
            let outbox = &outbox;
            async move {
                *outbox.stats.lock().unwrap() = Stats { active: true, up: true, cached: 3, sent: 7, ..Stats::default() };
                PumpEnd::ListsClosed
            }
        };
        let log = Log::none();
        tokio::select! {
            _ = follow(&sinks, || None, &outbox, &log, |_| false, run) => panic!("follow ended"),
            () = tokio::time::sleep(Duration::from_millis(1)) => {}
        }
        assert_eq!(*runs.lock().unwrap(), 1, "not run again without a change");
        let st = status_of(&outbox);
        assert_eq!(st, json!({"active":false,"cached":0,"sent":0,"dropped":0,"refused":0,"last_ok":null,"up":false,"dest":{"local":8102}}));
    }

    #[test]
    fn emit_without_dest_is_dropped() {
        let o = Outbox::new();
        assert!(!o.emit(json!({"t":"emit","level":"info","text":"x"})));
        let mut st = pump::State::new(me());
        st.take_emits(&o, 5);
        assert!(st.cache.head(1).is_empty());
    }

    #[test]
    fn emit_reaches_cache_with_src_emit() {
        let o = Outbox::new();
        o.reset(Some(Dest::Local(8102)));
        let body = json!({"t":"emit","src":"emit","level":"ask","text":"look","key":"plan:s","session":"term:pty:a"});
        assert!(o.emit(body));
        let mut st = pump::State::new(me());
        st.take_emits(&o, 7);
        let e = &st.cache.head(1)[0];
        assert_eq!((e["src"].as_str(), e["t"].as_str(), e["level"].as_str()), (Some("emit"), Some("emit"), Some("ask")));
        assert_eq!((e["text"].as_str(), e["key"].as_str(), e["session"].as_str()), (Some("look"), Some("plan:s"), Some("term:pty:a")));
        assert_eq!(e["at"], 7);
        assert!(o.emits.lock().unwrap().is_empty(), "drained");
    }

    #[test]
    fn emit_queue_keeps_the_newest_fifty() {
        let o = Outbox::new();
        o.reset(Some(Dest::Local(8102)));
        for i in 0..60 {
            o.emit(json!({"t":"emit","n":i}));
        }
        let q = o.take_emits();
        assert_eq!((q.len(), q[0]["n"].clone()), (50, json!(10)));
    }

    #[test]
    fn status_says_where_to() {
        let o = Outbox::new();
        assert_eq!(status_of(&o)["dest"], Value::Null);
        o.reset(Some(Dest::Local(8102)));
        assert_eq!(status_of(&o)["dest"], json!({"local": 8102}));
        o.reset(Some(Dest::Remote { id: "111111111".into(), port: 9000 }));
        assert_eq!(status_of(&o)["dest"], json!({"id": "111111111", "port": 9000}));
    }

    #[test]
    fn a_gone_share_is_gone_and_the_rest_is_down() {
        use crate::pipe::PipeErr;
        assert_eq!(dial_err(PipeErr::Refused("not shared".into())), DialErr::Gone);
        assert_eq!(dial_err(PipeErr::Refused("not allowed".into())), DialErr::Down("refused"));
        assert_eq!(dial_err(PipeErr::Offline), DialErr::Down("offline"));
        assert_eq!(dial_err(PipeErr::Refused("limit".into())), DialErr::Down("refused"));
        assert_eq!(dial_err(PipeErr::Other("x".into())), DialErr::Down("io"));
        assert_eq!(dial_err(PipeErr::Old), DialErr::Down("io"));
        assert_eq!(dial_err(PipeErr::Unsure), DialErr::Down("io"));
    }
}
