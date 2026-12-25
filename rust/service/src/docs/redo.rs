//! Two things of step 3 that go along with versions: a change of a person that a program wrote over is put back by itself,
//! once (spec §7), and what each version changed is told with it (§8.2).

use super::put::{good_name, Kept, Stands};
use super::watch::Shared;
use super::{At, Docs, Who};
use crate::res::local::now_ms;
use rapp_docs::log::How;
use rapp_net::line::err;
use rapp_net::msg::DocEdit;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// A change is put back once nobody changed the document for so long.
pub const QUIET: Duration = Duration::from_secs(5);
/// Who puts it back.
pub const BY: &str = "rApp";
/// How many versions of a list are told what they changed, at most, and how long that may take altogether.
pub(super) const PARTS_OF: Duration = Duration::from_secs(3);
/// So many parts are told of a version; of more, how many.
const PARTS: usize = 5;
/// What is remembered of so many versions at most.
const PARTS_KEPT: usize = 4096;

/// The changes to be put back: the document and the change.
#[derive(Default)]
pub(super) struct Redos {
    due: Mutex<Vec<(PathBuf, String)>>,
    told: Notify,
    /// [QUIET]; a test has a shorter one.
    pub quiet: Mutex<Option<Duration>>,
}

/// What changed in a version, by the `rev` of the one before and its own: `{"parts":[…],"more"?}`.
#[derive(Default)]
pub(super) struct Parts(Mutex<HashMap<String, Value>>);

impl Shared {
    /// The change `mid` of the document at `real` was just overwritten: it is put back once it is quiet.
    pub(super) fn redo_later(&self, real: &Path, mid: &str) {
        let mut due = self.redos.due.lock().unwrap();
        if !due.iter().any(|(p, m)| p == real && m == mid) {
            due.push((real.into(), mid.into()));
        }
        self.redos.told.notify_one();
    }

    /// Those waiting to be put back (tests).
    #[cfg(test)]
    pub(super) fn redos_due(&self) -> Vec<(PathBuf, String)> {
        self.redos.due.lock().unwrap().clone()
    }

    fn quiet(&self) -> Duration {
        self.redos.quiet.lock().unwrap().unwrap_or(QUIET)
    }

    /// What version `n` (`rev`, the one before it `prev`) changed, if both are kept.
    pub(super) fn parts_of(&self, path: &Path, prev: &str, rev: &str) -> Option<Value> {
        let key = format!("{prev}>{rev}");
        if let Some(v) = self.parts.0.lock().unwrap().get(&key) {
            return Some(v.clone());
        }
        let text = |r: &str| self.store.content(path, r).map(|b| super::put::bare(&String::from_utf8_lossy(&b)).into_owned());
        let (a, b) = (text(prev)?, text(rev)?);
        let (rows, more) = rapp_docs::diff::parts(&a, &b, PARTS);
        let mut v = json!({"parts": rows});
        if more > 0 {
            v["more"] = json!(more);
        }
        let mut kept = self.parts.0.lock().unwrap();
        if kept.len() >= PARTS_KEPT {
            kept.clear();
        }
        kept.insert(key, v.clone());
        Some(v)
    }
}

impl Docs {
    /// Puts back what is due, each once the document was quiet for [QUIET], as long as the component runs.
    pub(super) async fn redo_all(self: &Arc<Self>) -> std::convert::Infallible {
        loop {
            let _ = tokio::time::timeout(Duration::from_secs(1), self.shared.redos.told.notified()).await;
            let due = std::mem::take(&mut *self.shared.redos.due.lock().unwrap());
            let mut later = vec![];
            for (real, mid) in due {
                let last = self.shared.store.rows(&real, now_ms()).pop().map_or(0, |r| r.at);
                if now_ms().saturating_sub(last) < self.shared.quiet().as_millis() as u64 {
                    later.push((real, mid));
                    continue;
                }
                let docs = self.clone();
                let _ = tokio::task::spawn_blocking(move || docs.redo(&real, &mid)).await;
            }
            self.shared.redos.due.lock().unwrap().extend(later);
        }
    }

    /// Puts the change `mid` of the document at `real` back, as `rApp`, if it is still overwritten and was never put back
    /// by itself: on what is there now, merged (step 3 spec §7). Blocks.
    pub(super) fn redo(&self, real: &Path, mid: &str) -> Value {
        let s = &self.shared;
        let redo_mid = format!("redo-{mid}");
        if !self.may_write() || !good_name(&redo_mid) {
            return err("bad_args");
        }
        // Kept on another computer now: not written here.
        if let Some(no) = s.moved_refusal(real) {
            return no;
        }
        let file = s.store.folder(real).join("edits").join(format!("{mid}.json"));
        let Some(mut k) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Kept>(&b).ok()) else { return err("gone") };
        if k.state != Stands::Covered || k.auto.is_some() {
            return err("gone");
        }
        // Never twice, whatever happens next.
        k.auto = Some(now_ms());
        if s.store.save(&file, &serde_json::to_vec(&k).unwrap_or_default(), false).is_err() {
            return err("full");
        }
        let base = std::fs::read(real).map(|b| rapp_docs::rev(&b)).unwrap_or_default();
        let at = At { real: real.into(), term: String::new(), open: false };
        let who = Who { name: Some(BY.into()), how: How::Merge, cli: false, term: None, from: None };
        let e = DocEdit { heading: k.heading.clone(), old: k.old.clone(), new: k.new.clone(), before: String::new(), after: String::new() };
        let a = self.put(&at, &redo_mid, &base, &e, Some(mid), &who);
        let again = s.store.folder(real).join("edits").join(format!("{redo_mid}.json"));
        if let Some(mut r) = std::fs::read(&again).ok().and_then(|b| serde_json::from_slice::<Kept>(&b).ok()) {
            // This one is not put back by itself again: when it is overwritten too, the person is only told.
            r.auto = k.auto;
            let _ = s.store.save(&again, &serde_json::to_vec(&r).unwrap_or_default(), false);
        }
        s.tell_more();
        a
    }
}
