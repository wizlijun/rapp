//! The input history of every device (`inputs`): records by `id`, each given a growing `seq`;
//! the same `id` again replaces the record under a new `seq`. Kept for good in append-only files,
//! one per month; only a user's `drop` deletes whole months. Its API is `api/inputs.md`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::builtin::{open_meta, Builtin, Disk, Fut};
use crate::entry::{now, reply, Body, Ctx};
use crate::web::{bad, new_store, not_allowed, not_found, param_u64, read_object, reply_raw, save_failed, too_large, MAX_BODY};
use crate::{disk, Log};

/// The most an `add` body may take.
pub const MAX_ADD_BODY: usize = 4 * 1024 * 1024;
/// The most records one `add` may carry.
pub const MAX_RECORDS: usize = 2000;
/// `since` without a `limit`, and the most it gives at once.
pub const LIMIT_DEFAULT: u64 = 1000;
pub const LIMIT_MAX: u64 = 5000;

/// One record that counts: the newest of its `id`.
struct Live {
    seq: u64,
    month: String,
    /// The record, serialized.
    rec: String,
    /// The bytes of its line.
    len: u64,
}

#[derive(Default)]
struct Month {
    /// Records of the month that count.
    count: u64,
    /// Its file's bytes (old lines of replaced records included); in memory, its records' lines.
    bytes: u64,
}

struct Inputs {
    store: String,
    /// The highest `seq` given out.
    last: u64,
    by_id: HashMap<String, Live>,
    /// `seq` → `id`, for the records that count.
    by_seq: BTreeMap<u64, String>,
    months: BTreeMap<String, Month>,
    /// `<data>/inputs`; None in memory mode.
    dir: Option<PathBuf>,
}

/// `YYYY-MM`, month 01 to 12.
pub fn is_month(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..].iter().all(u8::is_ascii_digit)
        && matches!(&s[5..], "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
}

/// The month of Unix seconds `secs`, in UTC.
pub fn utc_month(secs: u64) -> String {
    // Days to a civil date (Howard Hinnant's days_from_civil, inverted).
    let z = (secs / 86_400) as i64 + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}")
}

/// A record's month: the first 7 characters of its `ts`, or `received` when they are not a month.
fn month_of(rec: &Map<String, Value>, received: &str) -> String {
    match rec.get("ts").and_then(Value::as_str).and_then(|t| t.get(..7)) {
        Some(m) if is_month(m) => m.to_string(),
        _ => received.to_string(),
    }
}

fn line(seq: u64, rec: &str) -> String {
    format!("{{\"seq\":{seq},\"rec\":{rec}}}\n")
}

fn file_of(month: &str) -> String {
    format!("{month}.ndjson")
}

/// A record as `add` takes it: an object with a string `id`, not empty.
fn id_of(rec: &Map<String, Value>) -> Option<&str> {
    rec.get("id").and_then(Value::as_str).filter(|i| !i.is_empty())
}

impl Inputs {
    fn new() -> Inputs {
        Inputs { store: new_store(), last: 0, by_id: HashMap::new(), by_seq: BTreeMap::new(), months: BTreeMap::new(), dir: None }
    }

    /// Makes `rec` the one of `id` unless a newer one is there. `count_bytes`: its line adds to the
    /// month's bytes (not when the bytes are a file's size, read at start).
    fn insert(&mut self, id: String, seq: u64, month: String, rec: String, len: u64, count_bytes: bool) {
        if let Some(old) = self.by_id.get(&id) {
            if old.seq >= seq {
                return;
            }
            self.by_seq.remove(&old.seq);
            let (old_month, old_len) = (old.month.clone(), old.len);
            if let Some(m) = self.months.get_mut(&old_month) {
                m.count = m.count.saturating_sub(1);
                // In memory the replaced record is gone; a file keeps its old line.
                if self.dir.is_none() {
                    m.bytes = m.bytes.saturating_sub(old_len);
                    if m.count == 0 && m.bytes == 0 {
                        self.months.remove(&old_month);
                    }
                }
            }
        }
        let m = self.months.entry(month.clone()).or_default();
        m.count += 1;
        if count_bytes {
            m.bytes += len;
        }
        self.by_seq.insert(seq, id.clone());
        self.by_id.insert(id, Live { seq, month, rec, len });
    }

    /// Takes back `dir`: `meta.json` for the store and the highest seq a drop removed, then every
    /// month file, the newest line of each `id` counting. Lines that cannot be read are skipped.
    fn open(&mut self, dir: PathBuf, log: &Log) {
        let meta = open_meta(&dir, log, "inputs");
        self.store = meta["store"].as_str().unwrap_or_default().to_string();
        self.last = meta.get("seq").and_then(Value::as_u64).unwrap_or(0);
        self.dir = Some(dir.clone());
        let mut skipped = 0u64;
        let names: Vec<String> = fs::read_dir(&dir)
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        for name in names {
            let Some(month) = name.strip_suffix(".ndjson").filter(|m| is_month(m)) else { continue };
            let Ok(mut bytes) = fs::read(dir.join(&name)) else {
                skipped += 1;
                continue;
            };
            // A line cut off by a crash: end it, so the next append starts a line of its own.
            if bytes.last().is_some_and(|b| *b != b'\n') && disk::append(&dir, &name, b"\n").is_ok() {
                bytes.push(b'\n');
            }
            self.months.entry(month.to_string()).or_default().bytes = bytes.len() as u64;
            for l in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                let v: Option<Value> = serde_json::from_slice(l).ok();
                let seq = v.as_ref().and_then(|v| v["seq"].as_u64());
                // Any seq read was given out once: the next one is past it.
                self.last = self.last.max(seq.unwrap_or(0));
                match (seq, v.as_ref().and_then(|v| v["rec"].as_object())) {
                    (Some(seq), Some(rec)) if id_of(rec).is_some() => {
                        let rec_s = Value::Object(rec.clone()).to_string();
                        let id = id_of(rec).unwrap_or_default().to_string();
                        self.insert(id, seq, month.to_string(), rec_s, l.len() as u64 + 1, false);
                    }
                    _ => skipped += 1,
                }
            }
        }
        if skipped > 0 {
            log.emit("load_skipped", json!({"block": "inputs", "lines": skipped}));
        }
    }

    /// Gives each record the next `seq` and keeps it (appended to its month's file first). Ok: the
    /// last `seq` given (the highest so far when there are none).
    fn add(&mut self, recs: Vec<(String, String, String)>) -> std::io::Result<u64> {
        let first = self.last + 1;
        let mut lines: BTreeMap<&str, String> = BTreeMap::new();
        for (i, (_, month, rec)) in recs.iter().enumerate() {
            lines.entry(month).or_default().push_str(&line(first + i as u64, rec));
        }
        // Moved on even when a write fails, so no seq is given twice.
        self.last += recs.len() as u64;
        if let Some(dir) = &self.dir {
            for (month, text) in &lines {
                disk::append(dir, &file_of(month), text.as_bytes())?;
            }
            for (month, text) in &lines {
                self.months.entry(month.to_string()).or_default().bytes += text.len() as u64;
            }
        }
        let in_memory = self.dir.is_none();
        for (i, (id, month, rec)) in recs.into_iter().enumerate() {
            let seq = first + i as u64;
            let len = line(seq, &rec).len() as u64;
            self.insert(id, seq, month, rec, len, in_memory);
        }
        Ok(self.last)
    }

    /// `GET /inputs/v1/since`, serialized.
    fn since(&self, after: u64, limit: u64) -> String {
        let mut it = self.by_seq.range(after.saturating_add(1)..);
        let mut recs = Vec::new();
        let mut seq = self.last;
        for (s, id) in it.by_ref().take(limit as usize) {
            recs.push(format!("{{\"seq\":{s},\"rec\":{}}}", self.by_id[id].rec));
            seq = *s;
        }
        let more = it.next().is_some();
        format!("{{\"store\":{},\"seq\":{seq},\"more\":{more},\"records\":[{}]}}", json!(self.store), recs.join(","))
    }

    /// Deletes every month before `before` (its file and its records). Ok: how many records went.
    fn drop_before(&mut self, before: &str) -> std::io::Result<u64> {
        let months: Vec<String> = self.months.keys().take_while(|m| m.as_str() < before).cloned().collect();
        if let (Some(dir), false) = (&self.dir, months.is_empty()) {
            // The highest seq may be in what goes: kept, so the next one is still higher.
            let meta = json!({"store": self.store, "seq": self.last});
            disk::write(dir, "meta.json", meta.to_string().as_bytes())?;
        }
        let (mut gone, mut failed) = (BTreeSet::new(), None);
        for m in months {
            if let Some(dir) = &self.dir {
                if let Err(e) = disk::remove(dir, &file_of(&m)) {
                    failed = Some(e);
                    break;
                }
            }
            self.months.remove(&m);
            gone.insert(m);
        }
        let (by_seq, mut dropped) = (&mut self.by_seq, 0);
        self.by_id.retain(|_, l| {
            let keep = !gone.contains(&l.month);
            if !keep {
                by_seq.remove(&l.seq);
                dropped += 1;
            }
            keep
        });
        failed.map_or(Ok(dropped), Err)
    }

    fn months(&self) -> Value {
        let months: Vec<Value> =
            self.months.iter().map(|(m, i)| json!({"month": m, "count": i.count, "bytes": i.bytes})).collect();
        json!({ "months": months })
    }
}

pub(crate) struct InputsBlock {
    inputs: Mutex<Inputs>,
}

impl InputsBlock {
    pub(crate) fn new() -> InputsBlock {
        InputsBlock { inputs: Mutex::new(Inputs::new()) }
    }

    fn lock(&self) -> MutexGuard<'_, Inputs> {
        self.inputs.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for InputsBlock {
    fn name(&self) -> &'static str {
        "inputs"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("inputs")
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
        self.lock().months.values().map(|m| m.bytes).sum()
    }
}

impl InputsBlock {
    async fn route(&self, cx: &Ctx, req: Request<Incoming>, rest: &str) -> Response<Body> {
        let Some(path) = rest.strip_prefix("/v1/") else { return not_found() };
        let want = match path {
            "add" | "drop" => Method::POST,
            "since" | "months" => Method::GET,
            _ => return not_found(),
        };
        if *req.method() != want {
            return not_allowed();
        }
        match path {
            "add" => self.add(cx, req).await,
            "drop" => self.drop_months(cx, req).await,
            "since" => self.since(&req),
            _ => reply(StatusCode::OK, self.lock().months()),
        }
    }

    async fn add(&self, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
        let mut body = match read_object(req, MAX_ADD_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(Value::Array(list)) = body.remove("records") else { return bad() };
        if list.len() > MAX_RECORDS {
            return too_large();
        }
        let received = utc_month(now());
        let mut recs = Vec::with_capacity(list.len());
        for r in list {
            let Value::Object(r) = r else { return bad() };
            let Some(id) = id_of(&r).map(str::to_string) else { return bad() };
            let month = month_of(&r, &received);
            recs.push((id, month, Value::Object(r).to_string()));
        }
        let n = recs.len();
        let added = {
            let mut i = self.lock();
            let r = i.add(recs);
            if let (Ok(seq), true) = (&r, n > 0) {
                cx.publish([json!({"what": "inputs.added", "seq": seq})]);
            }
            r
        };
        match added {
            Ok(seq) => {
                cx.log.emit("inputs", json!({"added": n}));
                reply(StatusCode::OK, json!({ "seq": seq }))
            }
            Err(e) => {
                cx.log.emit("save_failed", json!({"block": "inputs", "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }

    fn since(&self, req: &Request<Incoming>) -> Response<Body> {
        let q = req.uri().query();
        let (Ok(after), Ok(limit)) = (param_u64(q, "seq"), param_u64(q, "limit")) else { return bad() };
        let limit = limit.unwrap_or(LIMIT_DEFAULT);
        if limit == 0 {
            return bad();
        }
        reply_raw(StatusCode::OK, self.lock().since(after.unwrap_or(0), limit.min(LIMIT_MAX)))
    }

    async fn drop_months(&self, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
        let body = match read_object(req, MAX_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(before) = body.get("before").and_then(Value::as_str).filter(|b| is_month(b)) else { return bad() };
        let dropped = {
            let mut i = self.lock();
            let r = i.drop_before(before);
            if r.is_ok() {
                cx.publish([json!({"what": "inputs.dropped", "before": before})]);
            }
            r
        };
        match dropped {
            Ok(n) => {
                cx.log.emit("inputs", json!({"dropped": n}));
                reply(StatusCode::OK, json!({ "dropped": n }))
            }
            Err(e) => {
                cx.log.emit("save_failed", json!({"block": "inputs", "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }
}

#[cfg(test)]
mod tests;
