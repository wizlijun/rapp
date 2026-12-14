//! The directory (`who`, spec 2026-12-14-rapp-who-directory-design §6): what each Host takes on and
//! which services run on its device. Each entry by `id`, each write a new version; every version and
//! every up/down flip is a line of one append-only file, and the newest version of each `id` is the
//! table. The last report of each service (`seen`) is in a file of its own, written about a second
//! after it changes. Its API is `api/who.md`.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use rapp_who::{base_check, parse_id, Id, LOG_MAX, MAX_ENTRIES, MAX_ENTRY};
use serde_json::{json, Map, Value};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::builtin::{open_meta, Builtin, Disk, Fut};
use crate::entry::{reply, Body, Ctx};
use crate::web::{bad, decode, new_store, not_allowed, not_found, param, param_u64, read_object, reply_raw, save_failed, MAX_BODY};
use crate::{disk, Log};

const LOG: &str = "log.ndjson";
const SEEN: &str = "seen.json";
/// `seen.json` is written this long after a change, batching the reports that come meanwhile.
const SEEN_AFTER: Duration = Duration::from_secs(1);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// What a service's last check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Up,
    Down,
}

impl State {
    fn parse(s: &str) -> Option<State> {
        match s {
            "up" => Some(State::Up),
            "down" => Some(State::Down),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            State::Up => "up",
            State::Down => "down",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    state: State,
    at: u64,
}

/// The newest version of an entry that is there.
struct Cur {
    v: u64,
    at: u64,
    rec: Map<String, Value>,
}

/// A line of the history: its `id` and `at` to pick it by, and the line itself.
struct Line {
    id: String,
    at: u64,
    json: String,
}

/// Why a write is refused.
#[derive(Debug)]
pub(crate) enum Refused {
    /// Not an id of §5, or the record does not match it.
    Bad,
    /// `base` is not the version there (0: there is none); the one there.
    Conflict(u64),
    NotFound,
    /// A new id while the directory has [`MAX_ENTRIES`].
    Full,
    /// The line could not be appended: nothing changed.
    Io(std::io::Error),
}

pub(crate) struct Who {
    store: String,
    /// The highest `seq` given out.
    seq: u64,
    entries: BTreeMap<String, Cur>,
    /// The last version of each id ever written, deletes included: a deleted id written again goes on
    /// from there, so its history reads in order.
    last_v: HashMap<String, u64>,
    seen: BTreeMap<String, Seen>,
    /// Every line, oldest first.
    history: Vec<Line>,
    /// The bytes of the history's lines, newlines included.
    bytes: u64,
    /// `<data>/who`; None in memory mode.
    dir: Option<PathBuf>,
    /// `log.ndjson` is there but could not be read: the table is empty only because of that, and a
    /// write would start its versions and seq over. Every write is refused until a restart reads it.
    unread: bool,
}

/// What a `POST /who/v1/seen` did.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Reported {
    /// The flips, in order.
    pub flipped: Vec<(String, State)>,
    /// How many reports were taken (flips or not).
    pub taken: usize,
}

impl Who {
    pub(crate) fn new() -> Who {
        Who {
            store: new_store(),
            seq: 0,
            entries: BTreeMap::new(),
            last_v: HashMap::new(),
            seen: BTreeMap::new(),
            history: Vec::new(),
            bytes: 0,
            dir: None,
            unread: false,
        }
    }

    /// Keeps a line in the history (its file has it already, or the load is reading it).
    fn take(&mut self, id: &str, at: u64, json: String) {
        self.bytes += json.len() as u64 + 1;
        self.history.push(Line { id: id.to_string(), at, json });
    }

    /// Takes back `dir`: `meta.json` for the store, then `log.ndjson` from the start (lines that cannot
    /// be read skipped, a line cut off by a crash ended), then `seen.json`, which may be behind the
    /// log's flips by about a second: for each id the newer of the two counts.
    pub(crate) fn open(&mut self, dir: PathBuf, log: &Log) {
        let meta = open_meta(&dir, log, "who");
        self.store = meta["store"].as_str().unwrap_or_default().to_string();
        self.dir = Some(dir.clone());
        let mut skipped = 0u64;
        let mut bytes = match std::fs::read(dir.join(LOG)) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                log.emit("load_failed", json!({"block": "who", "file": LOG, "kind": format!("{:?}", e.kind())}));
                self.unread = true;
                return;
            }
        };
        if bytes.last().is_some_and(|b| *b != b'\n') && disk::append(&dir, LOG, b"\n").is_ok() {
            bytes.push(b'\n');
        }
        for l in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let v: Option<Value> = serde_json::from_slice(l).ok();
            // Any seq read was given out once: the next one is past it.
            self.seq = self.seq.max(v.as_ref().and_then(|v| v["seq"].as_u64()).unwrap_or(0));
            if !v.as_ref().is_some_and(|v| self.replay(v)) {
                skipped += 1;
            }
        }
        if skipped > 0 {
            log.emit("load_skipped", json!({"block": "who", "lines": skipped}));
        }
        let why = match disk::read(&dir, SEEN) {
            Ok(None) => return,
            Ok(Some(b)) => match serde_json::from_slice::<Map<String, Value>>(&b) {
                Ok(m) => {
                    for (id, s) in m {
                        let (Some(state), Some(at)) = (s["state"].as_str().and_then(State::parse), s["at"].as_u64()) else { continue };
                        if self.entries.contains_key(&id) && self.seen.get(&id).is_none_or(|o| at > o.at) {
                            self.seen.insert(id, Seen { state, at });
                        }
                    }
                    return;
                }
                Err(_) => "parse".to_string(),
            },
            Err(why) => why,
        };
        disk::move_aside(&dir, SEEN);
        log.emit("load_failed", json!({"block": "who", "file": SEEN, "kind": why}));
    }

    /// One line of `log.ndjson` taken back; false when it is not one.
    fn replay(&mut self, v: &Value) -> bool {
        let (Some(_), Some(id), Some(at)) = (v["seq"].as_u64(), v["id"].as_str(), v["at"].as_u64()) else { return false };
        if parse_id(id).is_none() {
            return false;
        }
        let id = id.to_string();
        if let Some(s) = v.get("seen") {
            let Some(state) = s.as_str().and_then(State::parse) else { return false };
            if self.entries.contains_key(&id) {
                self.seen.insert(id.clone(), Seen { state, at });
            }
        } else {
            let Some(ver) = v["v"].as_u64() else { return false };
            match &v["rec"] {
                Value::Null => {
                    self.entries.remove(&id);
                    self.seen.remove(&id);
                }
                Value::Object(rec) if base_check(&id, rec).is_ok() => {
                    self.entries.insert(id.clone(), Cur { v: ver, at, rec: rec.clone() });
                }
                _ => return false,
            }
            let last = self.last_v.entry(id.clone()).or_default();
            *last = (*last).max(ver);
        }
        self.take(&id, at, v.to_string());
        true
    }

    /// Err while `log.ndjson` could not be read at load.
    fn writable(&self) -> std::io::Result<()> {
        match self.unread {
            true => Err(std::io::Error::other("log.ndjson could not be read at load")),
            false => Ok(()),
        }
    }

    /// Appends `text` to the file (in memory mode, nothing).
    fn append(&self, text: &str) -> std::io::Result<()> {
        match &self.dir {
            Some(dir) => disk::append(dir, LOG, text.as_bytes()),
            None => Ok(()),
        }
    }

    /// The version there now, 0 when there is none.
    fn current(&self, id: &str) -> u64 {
        self.entries.get(id).map_or(0, |c| c.v)
    }

    /// A new version of `id` (`rec: None` a delete), its line appended first. Ok: its `v`.
    fn write(&mut self, id: &str, rec: Option<Map<String, Value>>, now: u64) -> Result<u64, Refused> {
        let v = self.last_v.get(id).copied().unwrap_or(0) + 1;
        let by = match &rec {
            Some(r) => r.get("device").cloned().unwrap_or(Value::Null),
            None => parse_id(id).map_or(Value::Null, |i| json!(i.device())),
        };
        // Moved on even when the append fails, so no seq is given twice.
        self.seq += 1;
        let line = json!({"seq": self.seq, "id": id, "v": v, "at": now, "by": by, "rec": rec}).to_string();
        self.append(&(line.clone() + "\n")).map_err(Refused::Io)?;
        self.last_v.insert(id.to_string(), v);
        match rec {
            Some(rec) => {
                self.entries.insert(id.to_string(), Cur { v, at: now, rec });
            }
            None => {
                self.entries.remove(id);
                self.seen.remove(id);
            }
        }
        self.take(id, now, line);
        Ok(v)
    }

    /// `PUT /who/v1/entry/<id>`: the record as a new version, when `base` (if given) is the one there.
    pub(crate) fn put(&mut self, id: &str, rec: Map<String, Value>, base: Option<u64>, now: u64) -> Result<u64, Refused> {
        base_check(id, &rec).map_err(|_| Refused::Bad)?;
        self.writable().map_err(Refused::Io)?;
        let cur = self.current(id);
        if base.is_some_and(|b| b != cur) {
            return Err(Refused::Conflict(cur));
        }
        if cur == 0 && self.entries.len() >= MAX_ENTRIES {
            return Err(Refused::Full);
        }
        self.write(id, Some(rec), now)
    }

    /// `DELETE /who/v1/entry/<id>`: a version that says it is gone.
    pub(crate) fn delete(&mut self, id: &str, base: Option<u64>, now: u64) -> Result<u64, Refused> {
        if parse_id(id).is_none() {
            return Err(Refused::Bad);
        }
        self.writable().map_err(Refused::Io)?;
        let cur = self.current(id);
        if cur == 0 {
            return Err(Refused::NotFound);
        }
        if base.is_some_and(|b| b != cur) {
            return Err(Refused::Conflict(cur));
        }
        self.write(id, None, now)
    }

    /// `POST /who/v1/seen`: only services' reports are taken; ids not in the table, and reports
    /// older than the one there, are left alone. A report's `at` is first brought back to `now` at
    /// the latest, so one clock ahead cannot hold off every report after it. A first report or a
    /// change of state is a flip: a line of the history. Err: their lines could not be appended (or
    /// the log was not read at load), and nothing changed.
    pub(crate) fn seen(&mut self, items: Vec<(String, State, u64)>, now: u64) -> std::io::Result<Reported> {
        self.writable()?;
        let mut next: BTreeMap<String, Seen> = BTreeMap::new();
        let mut flips = Vec::new();
        let mut taken = 0;
        for (id, state, at) in items {
            let at = at.min(now);
            if !matches!(parse_id(&id), Some(Id::Svc { .. })) || !self.entries.contains_key(&id) {
                continue;
            }
            let prev = next.get(&id).or_else(|| self.seen.get(&id)).copied();
            if prev.is_some_and(|p| at < p.at) {
                continue;
            }
            if prev.is_none_or(|p| p.state != state) {
                flips.push((id.clone(), state, at));
            }
            next.insert(id, Seen { state, at });
            taken += 1;
        }
        let first = self.seq + 1;
        self.seq += flips.len() as u64;
        let lines: Vec<String> = flips
            .iter()
            .enumerate()
            .map(|(i, (id, state, at))| json!({"seq": first + i as u64, "id": id, "seen": state.as_str(), "at": at}).to_string())
            .collect();
        if !lines.is_empty() {
            self.append(&lines.iter().map(|l| format!("{l}\n")).collect::<String>())?;
        }
        for ((id, _, at), line) in flips.iter().zip(lines) {
            self.take(id, *at, line);
        }
        self.seen.extend(next);
        Ok(Reported { flipped: flips.into_iter().map(|(id, state, _)| (id, state)).collect(), taken })
    }

    /// `GET /who/v1/all`.
    pub(crate) fn all(&self) -> Value {
        let entries: Map<String, Value> =
            self.entries.iter().map(|(id, c)| (id.clone(), json!({"v": c.v, "at": c.at, "rec": c.rec}))).collect();
        json!({"store": self.store, "seq": self.seq, "entries": entries, "seen": self.seen_value()})
    }

    fn seen_value(&self) -> Value {
        let m: Map<String, Value> =
            self.seen.iter().map(|(id, s)| (id.clone(), json!({"state": s.state.as_str(), "at": s.at}))).collect();
        Value::Object(m)
    }

    /// What `seen.json` holds.
    pub(crate) fn seen_json(&self) -> Vec<u8> {
        self.seen_value().to_string().into_bytes()
    }

    /// `GET /who/v1/log`, serialized: the newest first, at most [`LOG_MAX`], only `id`'s and only
    /// those after `since` when given.
    pub(crate) fn log(&self, id: Option<&str>, since: Option<u64>) -> String {
        let items: Vec<&str> = self
            .history
            .iter()
            .rev()
            .filter(|l| id.is_none_or(|i| l.id == i) && since.is_none_or(|s| l.at > s))
            .take(LOG_MAX)
            .map(|l| l.json.as_str())
            .collect();
        format!("{{\"items\":[{}]}}", items.join(","))
    }

    /// The bytes it would take on disk: the history's lines, and `seen.json` once there is a report.
    fn mem_size(&self) -> u64 {
        self.bytes + if self.seen.is_empty() { 0 } else { self.seen_json().len() as u64 }
    }
}

pub(crate) struct WhoBlock {
    who: Mutex<Who>,
    /// Wakes the task that writes `seen.json`.
    seen_changed: Arc<Notify>,
}

impl WhoBlock {
    pub(crate) fn new() -> WhoBlock {
        WhoBlock { who: Mutex::new(Who::new()), seen_changed: Arc::new(Notify::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Who> {
        self.who.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for WhoBlock {
    fn name(&self) -> &'static str {
        "who"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("who")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn open(&self, dir: Option<PathBuf>, log: &Log) {
        if let Some(dir) = dir {
            self.lock().open(dir, log);
        }
    }

    fn mem_size(&self) -> u64 {
        self.lock().mem_size()
    }

    /// With a data directory: writes `seen.json` about a second after the reports change. The entry's
    /// saver is only for [`Disk::File`].
    fn spawn(self: Arc<Self>, cx: Ctx) -> Option<JoinHandle<()>> {
        let dir = self.lock().dir.clone()?;
        Some(tokio::spawn(async move {
            loop {
                self.seen_changed.notified().await;
                tokio::time::sleep(SEEN_AFTER).await;
                let bytes = self.lock().seen_json();
                if let Err(e) = disk::write(&dir, SEEN, &bytes) {
                    cx.log.emit("save_failed", json!({"block": "who", "file": SEEN, "kind": format!("{:?}", e.kind())}));
                }
            }
        }))
    }
}

/// An id from a path segment: URL-decoded, the shape of §5.1 / §5.2.
fn path_id(seg: &str) -> Option<String> {
    decode(seg, false).filter(|id| parse_id(id).is_some())
}

impl WhoBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        let m = req.method().clone();
        match path {
            "all" | "log" if m != Method::GET => return not_allowed(),
            "seen" if m != Method::POST => return not_allowed(),
            "all" => return reply(StatusCode::OK, self.lock().all()),
            "log" => return self.get_log(req.uri().query()),
            "seen" => return self.post_seen(cx, req).await,
            _ => {}
        }
        let Some(seg) = path.strip_prefix("entry/").filter(|s| !s.contains('/')) else { return not_found() };
        if !matches!(m, Method::PUT | Method::DELETE) {
            return not_allowed();
        }
        let Some(id) = path_id(seg) else { return bad() };
        let Ok(base) = param_u64(req.uri().query(), "base") else { return bad() };
        let r = if m == Method::PUT {
            let rec = match read_object(req, MAX_ENTRY).await {
                Ok(r) => r,
                Err(r) => return r.reply(),
            };
            let mut w = self.lock();
            let r = w.put(&id, rec, base, now_ms());
            self.changed(cx, &id, &r, false);
            r
        } else {
            let mut w = self.lock();
            let r = w.delete(&id, base, now_ms());
            self.changed(cx, &id, &r, true);
            r
        };
        match r {
            Ok(v) => {
                cx.log.emit("who", json!({"op": if m == Method::PUT { "put" } else { "delete" }}));
                reply(StatusCode::OK, json!({ "v": v }))
            }
            Err(Refused::Bad) => bad(),
            Err(Refused::Conflict(v)) => reply(StatusCode::CONFLICT, json!({ "v": v })),
            Err(Refused::NotFound) => not_found(),
            Err(Refused::Full) => reply(StatusCode::PAYLOAD_TOO_LARGE, json!({"error": "too many entries"})),
            Err(Refused::Io(e)) => {
                cx.log.emit("save_failed", json!({"block": "who", "file": LOG, "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }

    /// Called under the lock, so watchers get the changes in the order they were made. A delete
    /// drops the id's report too, so `seen.json` is written again.
    fn changed(&self, cx: &Ctx, id: &str, r: &Result<u64, Refused>, deleted: bool) {
        if let Ok(v) = r {
            cx.publish([json!({"what": "who.changed", "id": id, "v": v})]);
            if deleted {
                self.seen_changed.notify_one();
            }
        }
    }

    fn get_log(&self, q: Option<&str>) -> Response<Body> {
        let id = match param(q, "id") {
            None => None,
            Some(Some(id)) if parse_id(&id).is_some() => Some(id),
            Some(_) => return bad(),
        };
        let Ok(since) = param_u64(q, "since") else { return bad() };
        reply_raw(StatusCode::OK, self.lock().log(id.as_deref(), since))
    }

    async fn post_seen(&self, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
        let body = match read_object(req, MAX_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(list) = body.get("items").and_then(Value::as_array) else { return bad() };
        let mut items = Vec::with_capacity(list.len());
        for i in list {
            let (Some(id), Some(state), Some(at)) =
                (i["id"].as_str(), i["state"].as_str().and_then(State::parse), i["at"].as_u64())
            else {
                return bad();
            };
            items.push((id.to_string(), state, at));
        }
        let r = {
            let mut w = self.lock();
            let r = w.seen(items, now_ms());
            if let Ok(Reported { flipped, .. }) = &r {
                if !flipped.is_empty() {
                    let mut ids: Vec<&str> = Vec::new();
                    for (id, _) in flipped {
                        if !ids.contains(&id.as_str()) {
                            ids.push(id);
                        }
                    }
                    cx.publish([json!({"what": "who.seen", "ids": ids})]);
                }
            }
            r
        };
        match r {
            Ok(Reported { flipped, taken }) => {
                if taken > 0 {
                    self.seen_changed.notify_one();
                }
                let flipped: Vec<Value> = flipped.iter().map(|(id, s)| json!({"id": id, "state": s.as_str()})).collect();
                reply(StatusCode::OK, json!({ "flipped": flipped }))
            }
            Err(e) => {
                cx.log.emit("save_failed", json!({"block": "who", "file": LOG, "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }
}

#[cfg(test)]
mod tests;
