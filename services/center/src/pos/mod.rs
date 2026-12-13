//! The location log of every device (`pos`, spec `2026-12-14-rapp-pos-report-design.md` §10):
//! records kept by `id` in a [`Ledger`] that keeps the first (the same `id` again is skipped),
//! each given a growing `seq` in the order they arrive and stamped with when they were received,
//! filed by the month of `ts`. Kept for good, no `drop`. Its API is `api/pos.md`; its requests
//! are served by [`ledger_http`](crate::ledger_http).

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::Request;
use serde_json::{Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::devices::is_id;
use crate::entry::{now, Ctx};
use crate::inputs::{month_of, utc_month};
use crate::ledger::{id_of, Entry, Ledger};
use crate::ledger_http::{route, LedgerBlock};
use crate::web::MAX_BODY;
use crate::Log;

/// A record as `add` takes it: an object with a non-empty string `id`, a string `ts`, a `device`
/// of 9 digits (the first not 0), and numbers `lat` and `lon`.
fn valid(r: &Map<String, Value>) -> bool {
    id_of(r).is_some()
        && r.get("ts").is_some_and(Value::is_string)
        && r.get("device").and_then(Value::as_str).is_some_and(is_id)
        && r.get("lat").is_some_and(Value::is_number)
        && r.get("lon").is_some_and(Value::is_number)
}

pub(crate) struct PosBlock {
    ledger: Mutex<Ledger>,
}

impl PosBlock {
    pub(crate) fn new() -> PosBlock {
        PosBlock { ledger: Mutex::new(Ledger::keeping_first("pos")) }
    }

    fn lock(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Builtin for PosBlock {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("pos")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(route(self, cx, req, rest))
    }

    fn open(&self, dir: Option<PathBuf>, log: &Log) {
        if let Some(dir) = dir {
            self.lock().open(dir, log, |_| None);
        }
    }

    fn mem_size(&self) -> u64 {
        self.lock().mem_size()
    }
}

impl LedgerBlock for PosBlock {
    const NAME: &'static str = "pos";
    const MAX_RECORDS: usize = 500;
    const MAX_ADD_BODY: usize = MAX_BODY;
    const TOO_MANY_IS_BAD: bool = true;
    const DROP: bool = false;

    fn with_ledger<R>(&self, f: impl FnOnce(&mut Ledger) -> R) -> R {
        f(&mut self.lock())
    }

    /// Each record checked by [`valid`], else the batch is a plain bad request; each stamped with
    /// now.
    fn entries(&self, list: Vec<Value>) -> Result<Vec<Entry>, String> {
        let got = now();
        let received = utc_month(got);
        let mut recs = Vec::with_capacity(list.len());
        for r in list {
            let Value::Object(r) = r else { return Err("bad request".into()) };
            if !valid(&r) {
                return Err("bad request".into());
            }
            let id = id_of(&r).unwrap_or_default().to_string();
            let month = month_of(&r, &received);
            recs.push(Entry { id, month, tag: None, got: Some(got), rec: Value::Object(r).to_string() });
        }
        Ok(recs)
    }

    /// Records wrapped with when they were received: `{"seq":n,"got":t,"rec":{…}}`.
    fn since(&self, _query: Option<&str>, after: u64, limit: u64) -> Option<String> {
        Some(self.lock().since(after, limit, None, false))
    }
}

#[cfg(test)]
mod tests;
