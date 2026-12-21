//! Looking at the documents that are open elsewhere (live documents spec §5.1). Each has a task of its own, so that a disk
//! that hangs holds up nobody else's. The component's `run` starts and ends them; without it nothing is looked at.

use super::store::Trouble;
use super::Docs;
use std::collections::BTreeMap;
use std::future::Future;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{watch, Notify};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{sleep, sleep_until, Instant};

/// How often a document is looked at.
const EVERY: Duration = Duration::from_millis(300);
/// One that changed is looked at again after this, until two looks in a row are the same.
const SETTLE: Duration = Duration::from_millis(200);
/// One that keeps changing is read all the same after this.
const MOST: Duration = Duration::from_secs(2);
/// Some programs empty a file before they write it: an empty one is given this much longer.
const EMPTY: Duration = Duration::from_secs(1);
/// One that is not there (any more) counts as gone after this.
const GONE_AFTER: Duration = Duration::from_secs(2);
/// A document is looked at for so long after the last one that watched it went: a lost connection is soon back.
const LINGER: Duration = Duration::from_secs(3);
/// The most documents at once, and the most bytes of one.
const MAX_DOCS: usize = 64;
pub const MAX_BYTES: u64 = 2 * 1024 * 1024;
/// How often the old versions are gone through.
const PRUNE_EVERY: Duration = Duration::from_secs(3600);

/// How a document is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocState {
    Ok,
    /// Git left marks of a conflict in it.
    Readonly,
    Gone,
    TooBig,
    /// The component was switched off.
    Off,
}

impl DocState {
    pub fn as_str(self) -> &'static str {
        match self {
            DocState::Ok => "ok",
            DocState::Readonly => "readonly",
            DocState::Gone => "gone",
            DocState::TooBig => "too_big",
            DocState::Off => "off",
        }
    }
}

/// A document as it was last seen. In a state other than `Ok` and `Readonly` the rest is of the last version there was
/// (`n` 0: none).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Now {
    pub doc: String,
    pub epoch: String,
    pub n: u64,
    pub rev: String,
    pub size: u64,
    /// When this version was first seen (Unix milliseconds).
    pub at: u64,
    pub state: DocState,
}

/// One who watches a document, until it is dropped.
pub struct Watching {
    /// None until it was looked at.
    pub now: watch::Receiver<Option<Now>>,
    docs: Arc<Docs>,
    path: PathBuf,
    id: u64,
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(e) = self.docs.open.lock().unwrap().get_mut(&self.path).filter(|e| e.id == self.id) {
            e.watchers -= 1;
            e.idle = Instant::now();
        }
        self.docs.wake.notify_one();
    }
}

/// A document that is watched, or was a moment ago.
struct Entry {
    id: u64,
    tx: watch::Sender<Option<Now>>,
    watchers: usize,
    /// Since when there are no watchers.
    idle: Instant,
}

/// What the requests and the running component share.
#[derive(Default)]
pub(super) struct Open(Mutex<BTreeMap<PathBuf, Entry>>);
