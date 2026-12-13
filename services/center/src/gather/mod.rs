//! The project data service (`gather`, spec `2026-12-13-rapp-project-canvas-design.md` §5–§6):
//! records checked by `rapp-gather`, kept by `id` in a [`Ledger`] tagged by `scope`, each given a
//! growing `seq` (the same `id` again replaces the record), filed by the UTC month of `at`. Kept
//! for good; only a user's `drop` deletes whole months. Its API is `api/gather.md`; its requests
//! are served by [`ledger_http`](crate::ledger_http).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::Request;
use serde_json::{Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::Ctx;
use crate::ledger::{Entry, Ledger};
use crate::ledger_http::{route, LedgerBlock};
use crate::web::param;
use crate::Log;

use rapp_gather::{check, utc_month};

/// What `since?scope=` picks a record by: its `scope`.
fn scope_of(rec: &Map<String, Value>) -> Option<String> {
    rec.get("scope").and_then(Value::as_str).map(str::to_string)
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
        Self::NAME
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("gather")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(route(self, cx, req, rest))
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

impl LedgerBlock for GatherBlock {
    const NAME: &'static str = "gather";

    fn with_ledger<R>(&self, f: impl FnOnce(&mut Ledger) -> R) -> R {
        f(&mut self.lock())
    }

    /// Each record without a client's `seq` (the ledger's flat `since` puts the service's in),
    /// then checked; the first that fails refuses the batch with its place, its `id` and why.
    fn entries(&self, list: Vec<Value>) -> Result<Vec<Entry>, String> {
        let mut out = Vec::with_capacity(list.len());
        for (i, r) in list.into_iter().enumerate() {
            let n = i + 1;
            let Value::Object(mut r) = r else { return Err(format!("第 {n} 条：要写成 {{…}} 这样的一条记录")) };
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
            out.push(Entry { id, month, tag, got: None, rec: Value::Object(r).to_string() });
        }
        Ok(out)
    }

    /// Records flat, only those of `scope` when it is given and not empty.
    fn since(&self, query: Option<&str>, after: u64, limit: u64) -> Option<String> {
        let scope = match param(query, "scope") {
            None => None,
            Some(None) => return None,
            Some(Some(s)) => Some(s).filter(|s| !s.is_empty()),
        };
        Some(self.lock().since(after, limit, scope.as_deref(), true))
    }
}
