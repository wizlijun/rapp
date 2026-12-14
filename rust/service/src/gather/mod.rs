//! `gather` on this device (project canvas spec §5–§6): what `rapp gather` hands over is filled in (plan P2–P3),
//! checked and held in `<local>/gather/` before the reply; one task sends what is held to the chosen center
//! service, in batches within its limits, and keeps the pulled copy (plan P4) for `gather_ls`. The center service is
//! reached the way the outbox reaches it. The log has counts only, never what a record says.

pub mod store;
#[cfg(test)]
mod tests;

use crate::outbox::send::{connect, Conn};
use crate::outbox::{backoff, Dial, StateDial};
use crate::state::{unix_now, State};
use rapp_gather::{MAX_ADD_BODY, MAX_RECORDS};
use rapp_net::line::{err, ok};
use rapp_net::log::{Log, Lvl};
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::Store;
use tokio::sync::{watch, Notify};
use tokio::task::JoinHandle;
use tokio::time::timeout;

type Rec = Map<String, Value>;

/// Records a `since` asks for at once, and the most pages one pull takes.
const PAGE: u64 = 1000;
const PAGES_MAX: usize = 20;
/// The most a `gather_ls` waits for its pull; then it lists what this device has.
const PULL_WAIT: Duration = Duration::from_secs(3);
/// A dial, a health check or one request that takes longer than this has failed (as the outbox's).
const WAIT: Duration = Duration::from_secs(30);
/// A center service without `gather` is looked at again after this long (or when another one is chosen).
const OLD_AGAIN: Duration = Duration::from_secs(600);
/// How long `gather_add` waits for the terminal list (for `by.who` and `by.name`).
const TERMS_WAIT: Duration = Duration::from_secs(2);
/// The most of a `since` reply read, and of a `/v1/routes` one.
const PAGE_BYTES: usize = 64 << 20;
const ROUTES_BYTES: usize = 64 * 1024;
/// The most `by.name` takes (`record.schema.json`).
const NAME_MAX: usize = 64;

/// What is known of the chosen center service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not looked at yet (or another one was just chosen).
    Unknown,
    /// It has `gather`.
    Ok,
    /// There is none.
    NoCenter,
    /// It has no `gather` in its `/v1/routes`: records stay here.
    TooOld,
}

/// Who pushed a record (`by.who`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Host,
    Person,
    Program,
}

impl Who {
    pub fn as_str(self) -> &'static str {
        match self {
            Who::Host => "host",
            Who::Person => "person",
            Who::Program => "program",
        }
    }

    pub fn parse(s: &str) -> Option<Who> {
        match s {
            "host" => Some(Who::Host),
            "person" => Some(Who::Person),
            "program" => Some(Who::Program),
            _ => None,
        }
    }
}

/// What a record is filled in from (plan P3): this device's id, the terminal it came from (`RAPP_TERM`), who and
/// what name.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub device: &'a str,
    pub session: Option<&'a str>,
    /// `ref.session` as given (`rapp gather add --session`, `<device id>/<terminal>`): used before `session`.
    pub ref_session: Option<&'a str>,
    pub who: Who,
    pub name: &'a str,
}

/// The `gather` of this device, on `State`.
pub struct Gather {
    dir: PathBuf,
    /// Opened on first use, so a service that never uses it (`--prelogin`) writes nothing.
    store: Mutex<Option<Store>>,
    /// Woken by `gather_add`: there is something to send.
    wake: Notify,
    status: Mutex<Status>,
    /// One pull at a time: two would race over the cursor.
    pulling: tokio::sync::Mutex<()>,
}

impl Gather {
    /// `dir` is `<local>/gather`.
    pub fn new(dir: PathBuf) -> Gather {
        Gather { dir, store: Mutex::new(None), wake: Notify::new(), status: Mutex::new(Status::Unknown), pulling: Default::default() }
    }

    fn with<R>(&self, f: impl FnOnce(&mut Store) -> R) -> R {
        let mut g = self.store.lock().unwrap_or_else(|e| e.into_inner());
        f(g.get_or_insert_with(|| Store::open(self.dir.clone())))
    }

    pub fn status(&self) -> Status {
        *self.status.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn set_status(&self, s: Status) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = s;
    }

    /// IPC `gather_add` once its context is known: each record filled in and checked (one bad one and none is held),
    /// then held on disk, and only then the reply. `has_dest`: a center service is chosen.
    pub fn add(&self, recs: &[Value], cx: &Ctx, now: u64, has_dest: bool) -> Value {
        let ids = self.with(|s| {
            let taken = s.taken();
            let mut seen = HashSet::new();
            let mut held = Vec::with_capacity(recs.len());
            for (i, r) in recs.iter().enumerate() {
                let n = i + 1;
                let Value::Object(r) = r else { return Err(format!("第 {n} 条：要写成 {{…}} 这样的一条记录")) };
                let made = !r.contains_key("id");
                let mut r = fill(r.clone(), cx, now);
                // The center service keeps one record per `id`: a made one that repeats any other would replace it. 24 random
                // bits of one second do repeat, about once in six batches of 2500.
                while made && r.get("id").and_then(Value::as_str).is_some_and(|id| taken(id) || seen.contains(id)) {
                    r.insert("id".into(), json!(new_id(cx.device, id_at(&r, now))));
                }
                // The service's; one sent is dropped there anyway.
                r.remove("seq");
                if let Err(b) = rapp_gather::check(&r) {
                    return Err(format!("第 {n} 条：{}", b.why));
                }
                if let Some(id) = r.get("id").and_then(Value::as_str) {
                    seen.insert(id.to_string());
                }
                held.push(r);
            }
            drop(taken);
            let ids: Vec<Value> = held.iter().map(|r| r["id"].clone()).collect();
            s.hold(held).map_err(|e| format!("这台电脑上写不进去：{e}"))?;
            Ok(ids)
        });
        let ids = match ids {
            Ok(ids) => ids,
            Err(why) => return err(&why),
        };
        self.wake.notify_one();
        let why = match (has_dest, self.status()) {
            (false, _) => "no_center",
            (true, Status::TooOld) => "too_old",
            (true, _) => "queued",
        };
        ok(json!({"sink": why == "queued", "why": why, "ids": ids}))
    }

    /// IPC `gather_ls`: pulled first when there is a center service to pull from (within `PULL_WAIT`), then what
    /// this device has, only of `scope` when there is one: the records, the ids not sent yet, and where it is from.
    pub async fn ls<D: Dial>(&self, dial: Option<&D>, scope: Option<&str>) -> Value {
        let why = match dial {
            None => Some("no_center"),
            Some(d) => match timeout(PULL_WAIT, self.look(d)).await {
                Ok(Ok(true)) => None,
                Ok(Ok(false)) => Some("too_old"),
                _ => Some("offline"),
            },
        };
        let mut v = self.with(|s| {
            let in_scope = |r: &Rec| scope.is_none_or(|sc| r.get("scope").and_then(Value::as_str) == Some(sc));
            let held = s.pending();
            let mut seen = HashSet::new();
            let pending: Vec<&str> =
                held.iter().filter(|r| in_scope(r)).filter_map(|r| r.get("id").and_then(Value::as_str)).filter(|id| seen.insert(*id)).collect();
            let from = if why.is_none() { "center" } else { "local" };
            ok(json!({"records": s.records(scope), "pending": pending, "from": from, "synced_at": s.synced_at()}))
        });
        if let Some(why) = why {
            v["why"] = json!(why);
        }
        v
    }

    /// Pulls from the service `d` reaches, after making sure it has `gather`; false: it has not. One found too old
    /// before is looked at again: once upgraded, the sending task is woken and does not wait out `OLD_AGAIN`.
    async fn look<D: Dial>(&self, d: &D) -> Result<bool, &'static str> {
        let mut c = open(d).await?;
        let was = self.status();
        if was != Status::Ok {
            if !has_gather(&mut c).await? {
                self.set_status(Status::TooOld);
                return Ok(false);
            }
            self.set_status(Status::Ok);
            if was == Status::TooOld {
                self.wake.notify_one();
            }
        }
        self.pull(&mut c).await?;
        Ok(true)
    }

    /// Takes what is new in the center service since the cursor, page by page (at most `PAGES_MAX`). From another
    /// service (another `store`) than the cache's, from the start: its `seq`s are not the cache's.
    async fn pull(&self, c: &mut Conn) -> Result<(), &'static str> {
        let _one = self.pulling.lock().await;
        let (mut store, mut seq) = self.with(|s| s.cursor());
        for _ in 0..PAGES_MAX {
            let (status, body) = c.get(&format!("/gather/v1/since?seq={seq}&limit={PAGE}"), PAGE_BYTES).await?;
            if status != 200 {
                return Err("status");
            }
            let v: Value = serde_json::from_slice(&body).map_err(|_| "reply")?;
            let (Some(from), Some(last)) = (v["store"].as_str(), v["seq"].as_u64()) else { return Err("reply") };
            if store.as_deref() != Some(from) && seq != 0 {
                (store, seq) = (None, 0);
                continue;
            }
            let records: Vec<Rec> = v["records"].as_array().map(|a| a.iter().filter_map(|r| r.as_object().cloned()).collect()).unwrap_or_default();
            self.with(|s| s.take_page(from, records, last, unix_now())).map_err(|_| "disk")?;
            (store, seq) = (Some(from.to_string()), last);
            if v["more"] != true {
                break;
            }
        }
        Ok(())
    }
}

/// Fills in what `rec` does not have (plan P2–P3): `by.device`, `by.who`, `by.name`, an `id`
/// (`<device>-<at>-<6 hex>`, `at` being `now` when the record has none) and, for a card, `ref.session`: the one
/// given, else `<device>/<terminal>` for a card from a terminal. What it has is kept.
pub fn fill(mut rec: Rec, cx: &Ctx, now: u64) -> Rec {
    if let Value::Object(by) = rec.entry("by").or_insert_with(|| json!({})) {
        by.entry("device").or_insert_with(|| json!(cx.device));
        by.entry("who").or_insert_with(|| json!(cx.who.as_str()));
        let name: String = cx.name.chars().take(NAME_MAX).collect();
        if !name.is_empty() {
            by.entry("name").or_insert_with(|| json!(name));
        }
    }
    if !rec.contains_key("id") {
        rec.insert("id".into(), json!(new_id(cx.device, id_at(&rec, now))));
    }
    let session = cx.ref_session.map(str::to_string).or_else(|| cx.session.map(|term| format!("{}/{term}", cx.device)));
    if let (Some(session), false) = (session, rapp_gather::is_link(&rec)) {
        if let Value::Object(r) = rec.entry("ref").or_insert_with(|| json!({})) {
            r.entry("session").or_insert_with(|| json!(session));
        }
    }
    rec
}

/// `ref.session` from `rapp gather add --session` (plan A20): `<terminal>` is this device's (`own`);
/// `<device>/<terminal>` names the device by what `resolve` makes its id of (an id, or a name this device knows). The
/// terminal as it is stored (`key::stored_id`): a key typed in lower case still names it.
pub fn ref_session(given: &str, own: &str, resolve: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let Some((dev, term)) = given.split_once('/') else { return Ok(format!("{own}/{}", rapp_term::key::stored_id(given))) };
    if dev.is_empty() || term.is_empty() {
        return Err("--session 要写成 <设备>/<终端>".into());
    }
    let id = resolve(dev).ok_or_else(|| format!("不认识设备 {dev}"))?;
    Ok(format!("{id}/{}", rapp_term::key::stored_id(term)))
}

/// The second in a new id: the record's `at`, or `now` when it has none.
fn id_at(rec: &Rec, now: u64) -> u64 {
    rec.get("at").and_then(Value::as_u64).unwrap_or(now)
}

fn new_id(device: &str, at: u64) -> String {
    use rand::Rng;
    let n: u32 = rand::rng().random_range(0..0x100_0000);
    format!("{device}-{at}-{n:06x}")
}

/// `by.who` when the record has none: what the command gave; else `host` in the Host Agent's terminal and in the
/// terminals it opened (their `by.term`), `person` anywhere else. `rows`: this device's terminal list.
pub fn who(given: Option<Who>, rows: &[Value], session: Option<&str>) -> Who {
    if let Some(w) = given {
        return w;
    }
    let host = |id: &str| rows.iter().any(|r| r["id"] == id && r["host_agent"] == true);
    match session.and_then(|s| rows.iter().find(|r| r["id"] == s)) {
        Some(row) if row["host_agent"] == true || row["by"]["term"].as_str().is_some_and(host) => Who::Host,
        _ => Who::Person,
    }
}

/// How many of `recs` (from the first) go in one `add`: at most `MAX_RECORDS`, in a body of at most `MAX_ADD_BODY`
/// bytes. One that is larger alone still goes alone (to be refused): nothing is stuck behind it.
fn first_batch(recs: &[Rec]) -> usize {
    let mut size = r#"{"records":[]}"#.len();
    let mut n = 0;
    for r in recs.iter().take(MAX_RECORDS) {
        let len = serde_json::to_string(r).map_or(0, |s| s.len()) + usize::from(n > 0);
        if n > 0 && size + len > MAX_ADD_BODY {
            break;
        }
        size += len;
        n += 1;
    }
    n
}

/// A checked connection to the service `d` reaches.
async fn open<D: Dial>(d: &D) -> Result<Conn, &'static str> {
    let pipe = timeout(WAIT, d.dial()).await.map_err(|_| "timeout")?.map_err(|_| "dial")?;
    timeout(WAIT, connect(pipe)).await.map_err(|_| "timeout")?
}

/// Whether the service lists `gather` in its `/v1/routes` (one without that route is older still).
async fn has_gather(c: &mut Conn) -> Result<bool, &'static str> {
    let (status, body) = timeout(WAIT, c.get("/v1/routes", ROUTES_BYTES)).await.map_err(|_| "timeout")??;
    match status {
        200 => {
            let v: Value = serde_json::from_slice(&body).map_err(|_| "reply")?;
            Ok(v["routes"].as_array().is_some_and(|rs| rs.iter().any(|r| r["name"] == "gather")))
        }
        404 => Ok(false),
        _ => Err("status"),
    }
}

/// How one round of sending ended.
#[derive(Debug, PartialEq, Eq)]
enum Round {
    /// Nothing is left to send (or what was refused is set aside).
    Done,
    /// The service has no `gather`: everything stays held.
    TooOld,
}

/// One round: connect, look at the routes, send what is held in batches. A 2xx takes the batch off `pending` (only
/// then: a reply lost on the way sends it again, which only replaces it); a 400 or a 413 sets it aside (plan P8);
/// any other status or a drop ends the round, and the batch is sent again later. Once anything was taken, one pull, so `gather_ls` still has it.
async fn round<D: Dial>(g: &Gather, d: &D, log: &Log) -> Result<Round, &'static str> {
    let mut c = open(d).await?;
    if !has_gather(&mut c).await? {
        g.set_status(Status::TooOld);
        return Ok(Round::TooOld);
    }
    g.set_status(Status::Ok);
    let mut taken = false;
    loop {
        let pending = g.with(|s| s.pending());
        let n = first_batch(&pending);
        if n == 0 {
            break;
        }
        let body = json!({"records": &pending[..n]});
        let (status, _) = timeout(WAIT, c.post_json("/gather/v1/add", &body)).await.map_err(|_| "timeout")??;
        match status {
            200..=299 => {
                g.with(|s| s.sent(n)).map_err(|_| "disk")?;
                taken = true;
            }
            400 | 413 => {
                log.event(Lvl::Warn, "gather_refused", json!({"n": n, "status": status}));
                g.with(|s| s.refuse(n)).map_err(|_| "disk")?;
            }
            _ => return Err("status"),
        }
    }
    if taken {
        // Not having it pulled now only means `gather_ls` pulls it.
        let _ = timeout(WAIT, g.pull(&mut c)).await;
    }
    Ok(Round::Done)
}

/// The sending task, for as long as the service runs: a round when it starts, when the chosen center service changes
/// and when `gather_add` held something; after a failure, again after `backoff`; an old service is looked at again
/// after `OLD_AGAIN`, or sooner when `gather_add` held something or `gather_ls` found it upgraded.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let dial = || dest(&state);
        run(&state.gather, state.sinks.subscribe(), dial, &state.log).await;
    })
}

/// The way to the chosen center service, if there is one.
fn dest(state: &Arc<State>) -> Option<StateDial> {
    state.sinks.dest(crate::sink::own_id(state).as_deref()).map(|dest| StateDial { state: state.clone(), dest })
}

async fn run<D: Dial>(g: &Gather, mut changes: watch::Receiver<u64>, dial: impl Fn() -> Option<D>, log: &Log) {
    let mut fails = 0;
    loop {
        changes.borrow_and_update();
        // How long to wait at most, and whether `wake` ends it sooner.
        let (wait, wakes) = match dial() {
            None => {
                g.set_status(Status::NoCenter);
                (None, true)
            }
            Some(d) => match round(g, &d, log).await {
                Ok(Round::Done) => {
                    fails = 0;
                    (None, true)
                }
                Ok(Round::TooOld) => {
                    fails = 0;
                    (Some(OLD_AGAIN), true)
                }
                Err(_) => {
                    fails += 1;
                    (Some(backoff(fails)), false)
                }
            },
        };
        let until: std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> = match (wait, wakes) {
            (None, _) => Box::pin(g.wake.notified()),
            (Some(t), true) => Box::pin(async move {
                let _ = timeout(t, g.wake.notified()).await;
            }),
            (Some(t), false) => Box::pin(tokio::time::sleep(t)),
        };
        tokio::select! {
            () = until => {}
            changed = changes.changed() => {
                if changed.is_err() {
                    return;
                }
                // Another service, maybe: what was known is of the one before.
                g.set_status(Status::Unknown);
                fails = 0;
            }
        }
    }
}

/// IPC `gather_add`: `{"records":[…],"session"?,"who"?,"for_session"?}`. The record's own `by.who` comes first, then
/// `who`, then the terminal's (`who` above). `for_session` (`--session` as written) only sets `ref.session`; a device
/// it names that is not known holds nothing. Refused when this device has no id yet: none is made up.
pub(crate) async fn add_ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let Some(recs) = cmd["records"].as_array() else { return err("records") };
    let given = match cmd.get("who").filter(|w| !w.is_null()) {
        None => None,
        Some(w) => match w.as_str().and_then(Who::parse) {
            Some(w) => Some(w),
            None => return err("who 只能是 host、person、program"),
        },
    };
    let session = cmd["session"].as_str().filter(|s| !s.is_empty());
    let Some(device) = crate::sink::own_id(state) else { return err("这台电脑还没有设备 ID") };
    let for_session = match cmd["for_session"].as_str().filter(|s| !s.is_empty()) {
        None => None,
        Some(v) => {
            let resolve = |d: &str| match crate::ipc::device_or_id(state, d) {
                crate::ipc::Device::Local => Some(device.clone()),
                crate::ipc::Device::Remote(id, _) => Some(id),
                crate::ipc::Device::Unknown => None,
            };
            match ref_session(v, &device, resolve) {
                Ok(s) => Some(s),
                Err(why) => return err(&why),
            }
        }
    };
    let rows = match session {
        Some(_) => terms(state).await,
        None => Vec::new(),
    };
    let term_name = session.and_then(|s| rows.iter().find(|r| r["id"] == s)).and_then(|r| r["name"].as_str()).filter(|n| !n.is_empty());
    let name = term_name.map_or_else(|| state.own_name.name.get(), str::to_string);
    let cx = Ctx { device: &device, session, ref_session: for_session.as_deref(), who: who(given, &rows, session), name: &name };
    let has_dest = state.sinks.dest(Some(&device)).is_some();
    state.gather.add(recs, &cx, unix_now(), has_dest)
}

/// This device's terminal list; none when it cannot be had soon.
async fn terms(state: &Arc<State>) -> Vec<Value> {
    let r = timeout(TERMS_WAIT, crate::term::local(state, &json!({"op": "told"}), TERMS_WAIT)).await.unwrap_or_default();
    r["terms"].as_array().cloned().unwrap_or_default()
}

/// IPC `gather_ls`: `{"scope"?}`.
pub(crate) async fn ls_ipc(state: &Arc<State>, cmd: &Value) -> Value {
    let scope = cmd["scope"].as_str().filter(|s| !s.is_empty());
    state.gather.ls(dest(state).as_ref(), scope).await
}
