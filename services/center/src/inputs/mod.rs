//! The input history of every device (`inputs`): records by `id`, each given a growing `seq`;
//! the same `id` again replaces the record under a new `seq`. Kept for good in append-only files,
//! one per month; only a user's `drop` deletes whole months. Its API is `api/inputs.md`.

#[cfg(test)]
use std::fs; // for tests.rs, which reads the month files
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{now, reply, Body, Ctx};
use crate::ledger::{id_of, Entry, Ledger};
use crate::web::{bad, not_allowed, not_found, param_u64, read_object, reply_raw, save_failed, too_large, MAX_BODY};
use crate::Log;

pub use crate::ledger::is_month;
pub use rapp_gather::utc_month;

/// The most an `add` body may take.
pub const MAX_ADD_BODY: usize = 4 * 1024 * 1024;
/// The most records one `add` may carry.
pub const MAX_RECORDS: usize = 2000;
/// `since` without a `limit`, and the most it gives at once.
pub const LIMIT_DEFAULT: u64 = 1000;
pub const LIMIT_MAX: u64 = 5000;

/// The input history: a ledger whose records have no tag and come wrapped (`{"seq":n,"rec":{…}}`).
struct Inputs(Ledger);

impl Deref for Inputs {
    type Target = Ledger;
    fn deref(&self) -> &Ledger {
        &self.0
    }
}

impl DerefMut for Inputs {
    fn deref_mut(&mut self) -> &mut Ledger {
        &mut self.0
    }
}

/// A record's month: the first 7 characters of its `ts`, or `received` when they are not a month.
fn month_of(rec: &Map<String, Value>, received: &str) -> String {
    match rec.get("ts").and_then(Value::as_str).and_then(|t| t.get(..7)) {
        Some(m) if is_month(m) => m.to_string(),
        _ => received.to_string(),
    }
}

impl Inputs {
    fn new() -> Inputs {
        Inputs(Ledger::new("inputs"))
    }

    fn open(&mut self, dir: PathBuf, log: &Log) {
        self.0.open(dir, log, |_| None);
    }

    /// Records as `(id, month, record serialized)`.
    fn add(&mut self, recs: Vec<(String, String, String)>) -> std::io::Result<u64> {
        self.0.add(recs.into_iter().map(|(id, month, rec)| Entry { id, month, tag: None, rec }).collect())
    }

    /// `GET /inputs/v1/since`, serialized.
    fn since(&self, after: u64, limit: u64) -> String {
        self.0.since(after, limit, None, false)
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
        self.lock().mem_size()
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
