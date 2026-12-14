//! The input history of every device (`inputs`): records by `id`, each given a growing `seq`;
//! the same `id` again replaces the record under a new `seq`. Kept for good in append-only files,
//! one per month; only a user's `drop` deletes whole months. Its API is `api/inputs.md`; its
//! requests are served by [`ledger_http`](crate::ledger_http).

#[cfg(test)]
use std::fs; // for tests.rs, which reads the month files
use std::ops::{Deref, DerefMut};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use hyper::body::Incoming;
use hyper::Request;
use serde_json::{Map, Value};

use crate::builtin::{Builtin, Disk, Fut};
use crate::entry::{now, Ctx};
use crate::ledger::{id_of, Entry, Ledger};
#[cfg(test)]
use crate::ledger_http::LIMIT_DEFAULT; // for tests.rs
#[cfg(test)]
use serde_json::json; // for tests.rs
use crate::ledger_http::{route, LedgerBlock};
use crate::Log;

pub use crate::ledger::is_month;
pub use rapp_gather::utc_month;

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
pub(crate) fn month_of(rec: &Map<String, Value>, received: &str) -> String {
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
    #[cfg(test)]
    fn add(&mut self, recs: Vec<(String, String, String)>) -> std::io::Result<u64> {
        self.0.add(recs.into_iter().map(|(id, month, rec)| Entry { id, month, tag: None, got: None, rec }).collect())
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
        Self::NAME
    }

    fn version(&self) -> u32 {
        1
    }

    fn disk(&self) -> Disk {
        Disk::Dir("inputs")
    }

    fn handle<'a>(&'a self, cx: &'a Ctx, req: Request<Incoming>, rest: &'a str) -> Fut<'a> {
        Box::pin(route(self, cx, req, rest))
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

impl LedgerBlock for InputsBlock {
    const NAME: &'static str = "inputs";

    fn with_ledger<R>(&self, f: impl FnOnce(&mut Ledger) -> R) -> R {
        f(&mut self.lock())
    }

    /// Each record an object with a non-empty string `id`, else the batch is a plain bad request.
    fn entries(&self, list: Vec<Value>) -> Result<Vec<Entry>, String> {
        let received = utc_month(now());
        let mut recs = Vec::with_capacity(list.len());
        for r in list {
            let Value::Object(r) = r else { return Err("bad request".into()) };
            let Some(id) = id_of(&r).map(str::to_string) else { return Err("bad request".into()) };
            let month = month_of(&r, &received);
            recs.push(Entry { id, month, tag: None, got: None, rec: Value::Object(r).to_string() });
        }
        Ok(recs)
    }

    fn since(&self, _query: Option<&str>, after: u64, limit: u64) -> Option<String> {
        Some(self.lock().since(after, limit))
    }
}

#[cfg(test)]
mod tests;
