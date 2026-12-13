//! The project data service (`gather`, spec `2026-12-13-rapp-project-canvas-design.md` §5–§6):
//! records checked by `rapp-gather`, kept by `id` in a [`Ledger`] tagged by `scope`, each given a
//! growing `seq` (the same `id` again replaces the record), filed by the UTC month of `at`. Kept
//! for good; only a user's `drop` deletes whole months. Its API is `api/gather.md`.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{reply, Body, Ctx};
use crate::ledger::{is_month, Entry, Ledger};
use crate::web::{bad, not_allowed, not_found, param, param_u64, read_object, reply_raw, save_failed, too_large, MAX_BODY};
use crate::Log;

use rapp_gather::{check, utc_month, MAX_ADD_BODY, MAX_RECORDS};

/// `since` without a `limit`, and the most it gives at once.
pub const LIMIT_DEFAULT: u64 = 1000;
pub const LIMIT_MAX: u64 = 5000;

/// What `since?scope=` picks a record by: its `scope`.
fn scope_of(rec: &Map<String, Value>) -> Option<String> {
    rec.get("scope").and_then(Value::as_str).map(str::to_string)
}

fn refused(why: String) -> Response<Body> {
    reply(StatusCode::BAD_REQUEST, json!({ "error": why }))
}

pub(crate) struct GatherBlock {
    ledger: Mutex<Ledger>,
}

impl GatherBlock {
    pub(crate) fn new() -> GatherBlock {
        GatherBlock { ledger: Mutex::new(Ledger::new("gather")) }
    }

    fn lock(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for GatherBlock {
    fn name(&self) -> &'static str {
        "gather"
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("gather")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(self.route(cx, req, rest))
    }

    fn open(&self, dir: Option<PathBuf>, log: &Log) {
        if let Some(dir) = dir {
            self.lock().open(dir, log, scope_of);
        }
    }

    fn mem_size(&self) -> u64 {
        self.lock().mem_size()
    }
}

/// The records of an `add` body as ledger entries, each without a client's `seq` (the ledger's
/// flat `since` puts the service's in) and checked. Err: why the whole batch is refused.
fn entries(list: Vec<Value>) -> Result<Vec<Entry>, String> {
    let mut out = Vec::with_capacity(list.len());
    for (i, r) in list.into_iter().enumerate() {
        let n = i + 1;
        let Value::Object(mut r) = r else { return Err(format!("第 {n} 条：不是一组键值")) };
        r.remove("seq");
        if let Err(b) = check(&r) {
            return Err(match b.id {
                Some(id) => format!("第 {n} 条（id {id}）：{}", b.why),
                None => format!("第 {n} 条：{}", b.why),
            });
        }
        // check made sure of both.
        let id = r.get("id").and_then(Value::as_str).unwrap_or_default().to_string();
        let month = utc_month(r.get("at").and_then(Value::as_u64).unwrap_or_default());
        let tag = scope_of(&r);
        out.push(Entry { id, month, tag, rec: Value::Object(r).to_string() });
    }
    Ok(out)
}

impl GatherBlock {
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
        let recs = match entries(list) {
            Ok(r) => r,
            Err(why) => return refused(why),
        };
        let n = recs.len();
        let added = {
            let mut l = self.lock();
            let r = l.add(recs);
            if let (Ok(seq), true) = (&r, n > 0) {
                cx.publish([json!({"what": "gather.added", "seq": seq})]);
            }
            r
        };
        match added {
            Ok(seq) => {
                cx.log.emit("gather", json!({"added": n}));
                reply(StatusCode::OK, json!({ "seq": seq }))
            }
            Err(e) => {
                cx.log.emit("save_failed", json!({"block": "gather", "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }

    fn since(&self, req: &Request<Incoming>) -> Response<Body> {
        let q = req.uri().query();
        let (Ok(after), Ok(limit)) = (param_u64(q, "seq"), param_u64(q, "limit")) else { return bad() };
        let scope = match param(q, "scope") {
            None => None,
            Some(None) => return bad(),
            Some(Some(s)) => Some(s).filter(|s| !s.is_empty()),
        };
        let limit = limit.unwrap_or(LIMIT_DEFAULT);
        if limit == 0 {
            return bad();
        }
        reply_raw(StatusCode::OK, self.lock().since(after.unwrap_or(0), limit.min(LIMIT_MAX), scope.as_deref(), true))
    }

    async fn drop_months(&self, cx: &Ctx, req: Request<Incoming>) -> Response<Body> {
        let body = match read_object(req, MAX_BODY).await {
            Ok(b) => b,
            Err(r) => return r.reply(),
        };
        let Some(before) = body.get("before").and_then(Value::as_str).filter(|b| is_month(b)) else { return bad() };
        let dropped = {
            let mut l = self.lock();
            let r = l.drop_before(before);
            if r.is_ok() {
                cx.publish([json!({"what": "gather.dropped", "before": before})]);
            }
            r
        };
        match dropped {
            Ok(n) => {
                cx.log.emit("gather", json!({"dropped": n}));
                reply(StatusCode::OK, json!({ "dropped": n }))
            }
            Err(e) => {
                cx.log.emit("save_failed", json!({"block": "gather", "kind": format!("{:?}", e.kind())}));
                save_failed()
            }
        }
    }
}
