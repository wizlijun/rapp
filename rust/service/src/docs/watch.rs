//! Looking at the documents that are open elsewhere (live documents spec §5.1). Each has a task of its own, so that a disk
//! that hangs holds up nobody else's. The component's `run` starts and ends them; without it nothing is looked at.

use super::open::Opened;
use super::place;
use super::store::{Store, Trouble};
use super::write::{self, Writing};
use super::Docs;
use crate::res::local::{now_ms, open_file};
use std::collections::{BTreeMap, BTreeSet};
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
    /// When this version was first seen (Unix milliseconds); of one that came while nobody looked, when its file last changed.
    pub at: u64,
    pub state: DocState,
}

/// One who watches a document, until it is dropped.
pub struct Watching {
    /// None until it was looked at.
    pub now: watch::Receiver<Option<Now>>,
    shared: Arc<Shared>,
    path: PathBuf,
    id: u64,
}

impl Watching {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        if let Some(e) = self.shared.open.lock().unwrap().get_mut(&self.path).filter(|e| e.id == self.id) {
            e.watchers -= 1;
            e.idle = Instant::now();
        }
        self.shared.wake.notify_one();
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
pub(super) struct Shared {
    /// The device's `local/`.
    pub home: PathBuf,
    pub store: Store,
    pub writing: Writing,
    /// By path, links followed.
    open: Mutex<BTreeMap<PathBuf, Entry>>,
    ids: AtomicU64,
    /// A document came or lost its last watcher, or a version was noted: the component looks at what there is to do.
    wake: Notify,
    crash: Notify,
    looks: AtomicU64,
    /// The component runs.
    running: watch::Sender<bool>,
    /// Documents may be written.
    pub write: watch::Sender<bool>,
    /// Goes up when something `Docs::more` says may have changed.
    pub more: watch::Sender<u64>,
    pub touched: Touched,
    /// The documents kept open.
    pub opened: Opened,
    /// What is held on phones (step 3 spec §6.3).
    pub holds: super::hold::Holds,
    /// Changes of persons that were overwritten, to be put back by themselves (step 3 spec §7), and when.
    pub redos: super::redo::Redos,
    /// What changed between versions, by the `rev` of the later one (step 3 spec §8.2).
    pub parts: super::redo::Parts,
}

/// The documents that changed and were not handed to the notes yet.
#[derive(Default)]
pub(super) struct Touched {
    pub docs: Mutex<BTreeSet<PathBuf>>,
    pub told: Notify,
}

impl Touched {
    pub fn add(&self, path: &Path) {
        self.docs.lock().unwrap().insert(path.into());
        self.told.notify_one();
    }
}

impl Shared {
    pub fn new(home: &Path) -> Shared {
        Shared::with(home, Store::new(home))
    }

    pub fn with(home: &Path, store: Store) -> Shared {
        Shared {
            home: home.into(),
            store,
            writing: Writing::default(),
            open: Mutex::default(),
            ids: AtomicU64::new(0),
            wake: Notify::new(),
            crash: Notify::new(),
            looks: AtomicU64::new(0),
            running: watch::channel(false).0,
            write: watch::channel(false).0,
            more: watch::channel(0).0,
            touched: Touched::default(),
            opened: Opened::default(),
            holds: Default::default(),
            redos: Default::default(),
            parts: Default::default(),
        }
    }

    /// The entry of the document at `path`, made if there is none.
    fn entry<'a>(&self, open: &'a mut BTreeMap<PathBuf, Entry>, path: &Path) -> &'a mut Entry {
        open.entry(path.into()).or_insert_with(|| {
            let id = self.ids.fetch_add(1, Ordering::Relaxed);
            Entry { id, tx: watch::channel(None).0, watchers: 0, idle: Instant::now() }
        })
    }

    /// Something `Docs::more` says may have changed: those who watch are told if it did.
    pub fn tell_more(&self) {
        self.more.send_modify(|n| *n += 1);
    }

    /// The documents that are looked at now.
    pub fn watched(&self) -> Vec<PathBuf> {
        self.open.lock().unwrap().keys().cloned().collect()
    }

    /// Another document is kept open, or one is not any more.
    pub fn changed_list(&self) {
        self.wake.notify_one();
        self.tell_more();
    }

    /// Changes what those who watch the document at `path` know, if anybody does.
    pub fn told(&self, path: &Path, change: impl FnOnce(&mut Now)) {
        let open = self.open.lock().unwrap();
        if let Some(e) = open.get(path).filter(|e| e.tx.borrow().is_some()) {
            say(&e.tx, path, change);
        }
    }
}

impl Docs {
    /// Watches the document at `real` (links followed), together with whoever does already. `Err`: `too many` are.
    pub fn watch(&self, real: PathBuf) -> Result<Watching, &'static str> {
        let s = &self.shared;
        let mut open = s.open.lock().unwrap();
        let watched = |e: &Entry| e.watchers > 0;
        if !open.get(&real).is_some_and(watched) && open.values().filter(|e| watched(e)).count() >= MAX_DOCS {
            return Err("too many");
        }
        let e = s.entry(&mut open, &real);
        e.watchers += 1;
        let watching = Watching { now: e.tx.subscribe(), shared: s.clone(), path: real, id: e.id };
        drop(open);
        s.wake.notify_one();
        Ok(watching)
    }

    /// How often any document was looked at so far (tests).
    pub fn looks(&self) -> u64 {
        self.shared.looks.load(Ordering::Relaxed)
    }

    /// The running component fails once (tests).
    pub fn crash_next(&self) {
        self.shared.crash.notify_one();
    }

    /// Whether the component runs, now and whenever that changes.
    pub(super) fn running(&self) -> watch::Receiver<bool> {
        self.shared.running.subscribe()
    }

    /// Wakes when something [`Docs::more`] says may have changed.
    pub(super) fn more_told(&self) -> watch::Receiver<u64> {
        self.shared.more.subscribe()
    }

    /// [`Docs::run_on`] of a component that is switched off when it is stopped.
    #[cfg(test)]
    pub(super) async fn run(&self, stopped: impl Future<Output = ()>, says: impl Fn(Option<Trouble>)) -> anyhow::Result<()> {
        self.run_on(stopped, says, || None).await
    }

    /// The component: looks at the documents that are watched until `stopped`, and then tells every watcher `Off`, unless
    /// `stays` says that it is run again at once, and whether documents may be written then. `says` is told how the versions
    /// are kept, at the start and whenever that changes. After an `Err` it is run again, and goes on with those that are
    /// still watched.
    pub(super) async fn run_on(
        &self,
        stopped: impl Future<Output = ()>,
        says: impl Fn(Option<Trouble>),
        stays: impl Fn() -> Option<bool>,
    ) -> anyhow::Result<()> {
        let s = &self.shared;
        // Before anybody may write again.
        let shared = s.clone();
        tokio::task::spawn_blocking(move || {
            shared.recover();
            // From the disk, the first time.
            shared.opened();
        })
        .await?;
        let mut up = Up::now(s);
        let mut tasks = JoinSet::new();
        let mut on: BTreeMap<u64, AbortHandle> = BTreeMap::new();
        let mut told = None;
        let mut prune_at = Instant::now() + PRUNE_EVERY;
        let mut stopped = std::pin::pin!(stopped);
        loop {
            let (mut new, mut next) = (false, prune_at);
            let stay: BTreeSet<PathBuf> = s.opened().into_iter().map(|o| o.path).collect();
            {
                let mut open = s.open.lock().unwrap();
                open.retain(|p, e| e.watchers > 0 || stay.contains(p) || e.idle.elapsed() < LINGER);
                for p in &stay {
                    s.entry(&mut open, p);
                }
                on.retain(|id, task| {
                    let stays = open.values().any(|e| e.id == *id);
                    if !stays {
                        task.abort();
                    }
                    stays
                });
                for (path, e) in open.iter() {
                    if e.watchers == 0 && !stay.contains(path) {
                        next = next.min(e.idle + LINGER);
                    }
                    if let std::collections::btree_map::Entry::Vacant(v) = on.entry(e.id) {
                        v.insert(tasks.spawn(follow(s.clone(), path.clone(), e.tx.clone())));
                        new = true;
                    }
                }
            }
            let trouble = s.store.trouble();
            if told != Some(trouble) {
                told = Some(trouble);
                says(trouble);
            }
            if new || Instant::now() >= prune_at {
                prune_at = Instant::now() + PRUNE_EVERY;
                let s = s.clone();
                tokio::task::spawn_blocking(move || {
                    s.store.prune(now_ms());
                    // It may have found that there is no room.
                    s.wake.notify_one();
                });
            }
            tokio::select! {
                biased;
                _ = &mut stopped => break,
                _ = s.crash.notified() => anyhow::bail!("told to fail"),
                Some(ended) = tasks.join_next() => if ended.is_err_and(|e| e.is_panic()) {
                    anyhow::bail!("looking at a document crashed");
                },
                _ = s.wake.notified() => {}
                _ = sleep_until(next) => {}
            }
        }
        let next = stays();
        // Before anything else: nothing is written once it was switched off.
        s.write.send_replace(next.unwrap_or(false));
        // None of them says anything after this.
        tasks.shutdown().await;
        if next.is_some() {
            up.stays = true;
            self.tell_more();
            return Ok(());
        }
        for (_, e) in std::mem::take(&mut *s.open.lock().unwrap()) {
            e.tx.send_modify(|now| {
                if let Some(now) = now {
                    now.state = DocState::Off;
                }
            });
        }
        Ok(())
    }
}

/// `Shared::running` as long as it lives, however the run ends.
struct Up {
    shared: Arc<Shared>,
    /// The next run begins at once: nobody need notice.
    stays: bool,
}

impl Up {
    fn now(s: &Arc<Shared>) -> Up {
        s.running.send_replace(true);
        Up { shared: s.clone(), stays: false }
    }
}

impl Drop for Up {
    fn drop(&mut self) {
        if self.stays {
            return;
        }
        // Nobody looks any more, so how the documents stand is not known. Told before the end of the run: who asks in between
        // must not hear how one was.
        for e in self.shared.open.lock().unwrap().values() {
            e.tx.send_replace(None);
        }
        self.shared.running.send_replace(false);
    }
}

/// What tells one state of a file from another without reading it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    mtime: Option<std::time::SystemTime>,
    /// The file itself, and when anything of it last changed: the size and the time of a change can be set back.
    #[cfg(unix)]
    inode: (u64, i64, i64),
}

impl Stamp {
    /// When the file says it last changed (Unix milliseconds).
    fn changed_ms(&self) -> Option<u64> {
        self.mtime?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as u64)
    }
}

/// The regular file at `path`; None: there is none (any more), and a link in its place is none either.
fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    Some(Stamp {
        size: m.len(),
        mtime: m.modified().ok(),
        #[cfg(unix)]
        inode: {
            use std::os::unix::fs::MetadataExt;
            (m.ino(), m.ctime(), m.ctime_nsec())
        },
    })
}

/// What came of reading a document.
enum Read1 {
    /// Its bytes, and whether it stayed as it was meanwhile.
    Bytes(Vec<u8>, bool),
    TooBig,
    /// It is not there, or cannot be read.
    No,
}

fn read(path: &Path, before: Stamp) -> Read1 {
    if before.size > MAX_BYTES {
        return Read1::TooBig;
    }
    // A link further up may have taken the place of a folder.
    if std::fs::canonicalize(path).ok().as_deref() != Some(path) {
        return Read1::No;
    }
    let Ok((file, _)) = open_file(path) else { return Read1::No };
    let mut bytes = Vec::with_capacity(before.size as usize);
    match file.take(MAX_BYTES + 1).read_to_end(&mut bytes) {
        Err(_) => Read1::No,
        Ok(n) if n as u64 > MAX_BYTES => Read1::TooBig,
        Ok(_) => Read1::Bytes(bytes, stamp(path) == Some(before)),
    }
}

/// One document, as it is looked at.
struct Doc {
    shared: Arc<Shared>,
    path: PathBuf,
    tx: watch::Sender<Option<Now>>,
    /// The file as it was last taken in.
    last: Option<Stamp>,
    /// The `.note.md` beside it, as it was last seen; None: not looked at yet.
    note: Option<Option<Stamp>>,
}

async fn follow(shared: Arc<Shared>, path: PathBuf, tx: watch::Sender<Option<Now>>) {
    let mut doc = Doc { shared, path, tx, last: None, note: None };
    let mut missing: Option<Instant> = None;
    loop {
        if doc.step().await {
            missing = None;
        } else if missing.get_or_insert_with(Instant::now).elapsed() >= GONE_AFTER {
            doc.last = None;
            say(&doc.tx, &doc.path, |now| now.state = DocState::Gone);
        }
        sleep(EVERY).await;
    }
}

impl Doc {
    async fn look(&mut self) -> Option<Stamp> {
        self.shared.looks.fetch_add(1, Ordering::Relaxed);
        let path = self.path.clone();
        let work = move || (stamp(&path), place::companion(&path).and_then(|p| stamp(&p)));
        let (seen, note) = tokio::task::spawn_blocking(work).await.ok()?;
        // Its notes are written there by note.md too.
        if self.note.replace(note).is_some_and(|was| was != note) {
            self.shared.touched.add(&self.path);
            self.shared.tell_more();
        }
        seen
    }

    /// Looks once, and takes in what changed. False: there is no file that can be read.
    async fn step(&mut self) -> bool {
        let Some(mut seen) = self.look().await else { return false };
        if self.last == Some(seen) {
            return true;
        }
        // Read at once the first time: nothing says that it is being written.
        let mut steady = self.tx.borrow().is_none();
        let had = self.tx.borrow().as_ref().is_some_and(|n| n.size > 0);
        let began = Instant::now();
        loop {
            let waited = began.elapsed();
            let emptied = seen.size == 0 && had && waited < SETTLE + EMPTY;
            if (steady && !emptied) || waited >= MOST {
                // None: it changed while it was read.
                if let Some(there) = self.take(seen, waited >= MOST).await {
                    return there;
                }
            }
            sleep(SETTLE).await;
            let Some(next) = self.look().await else { return false };
            steady = next == seen;
            seen = next;
        }
    }

    /// Reads the file, seen as `seen`, and says what it is. None: it changed meanwhile, unless it is taken `anyway`.
    /// `Some(false)`: it cannot be read.
    async fn take(&mut self, seen: Stamp, anyway: bool) -> Option<bool> {
        let (path, shared, tx) = (self.path.clone(), self.shared.clone(), self.tx.clone());
        // What it is at the first look, it may have been for long.
        let unseen_ms = if self.tx.borrow().is_none() { seen.changed_ms() } else { None };
        let work = move || {
            // Until it is told: what is written meanwhile comes after it, for everybody.
            let lock = shared.writing.lock(&path);
            let _mine = write::hold(&lock);
            match read(&path, seen) {
                Read1::Bytes(_, false) if !anyway => return None,
                Read1::Bytes(bytes, _) => {
                    let kept = shared.saw(&path, &bytes, unseen_ms);
                    let marks = rapp_docs::has_conflict_marks(&String::from_utf8_lossy(&bytes));
                    let state = if marks { DocState::Readonly } else { DocState::Ok };
                    let size = bytes.len() as u64;
                    let next = Now { doc: kept.doc, epoch: kept.epoch, n: kept.n, rev: kept.rev, size, at: kept.at, state };
                    if say(&tx, &path, |now| *now = next) {
                        shared.touched.add(&path);
                    }
                    // How it was kept may be told anew.
                    shared.wake.notify_one();
                }
                Read1::TooBig => drop(say(&tx, &path, |now| now.state = DocState::TooBig)),
                Read1::No => return Some(false),
            }
            Some(true)
        };
        // A panic there is one here.
        let got = tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| std::panic::resume_unwind(e.into_panic()));
        if got == Some(true) {
            self.last = Some(seen);
        }
        got
    }
}

/// Changes what is known of the document at `path`; those that watch it hear of it only if it is another then, which it says.
fn say(tx: &watch::Sender<Option<Now>>, path: &Path, change: impl FnOnce(&mut Now)) -> bool {
    tx.send_if_modified(|now| {
        let mut next = now.clone().unwrap_or_else(|| Now {
            doc: rapp_docs::doc_id(&path.to_string_lossy()),
            epoch: String::new(),
            n: 0,
            rev: String::new(),
            size: 0,
            at: now_ms(),
            state: DocState::Gone,
        });
        change(&mut next);
        let other = now.as_ref() != Some(&next);
        *now = Some(next);
        other
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::task::JoinHandle;

    const SOON: Duration = Duration::from_secs(5);

    /// A running component and a folder for documents.
    struct Rig {
        docs: Arc<Docs>,
        files: PathBuf,
        run: JoinHandle<anyhow::Result<()>>,
        _dirs: [tempfile::TempDir; 2],
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            self.run.abort();
        }
    }

    fn rig() -> Rig {
        let (home, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let docs = Arc::new(Docs::new(home.path()));
        let run = tokio::spawn({
            let docs = docs.clone();
            async move { docs.run(std::future::pending(), |_| {}).await }
        });
        let at = std::fs::canonicalize(files.path()).unwrap();
        Rig { docs, files: at, run, _dirs: [home, files] }
    }

    impl Rig {
        fn doc(&self, text: &str) -> PathBuf {
            let p = self.files.join("a.md");
            std::fs::write(&p, text).unwrap();
            p
        }
    }

    /// What the document is once `pred` takes it, and all it was until then.
    async fn until(w: &mut Watching, pred: impl Fn(&Now) -> bool) -> (Now, Vec<Now>) {
        let mut seen = vec![];
        let done = tokio::time::timeout(SOON, async {
            loop {
                let now = w.now.borrow_and_update().clone();
                if let Some(now) = now {
                    seen.push(now.clone());
                    if pred(&now) {
                        return now;
                    }
                }
                w.now.changed().await.unwrap();
            }
        })
        .await;
        let now = done.unwrap_or_else(|_| panic!("never: {seen:?}"));
        (now, seen)
    }

    async fn is(w: &mut Watching, text: &str) -> (Now, Vec<Now>) {
        let rev = rapp_docs::rev(text.as_bytes());
        until(w, |n| n.rev == rev && n.state == DocState::Ok).await
    }

    #[tokio::test]
    async fn three_ways_of_saving_are_seen() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        let (first, _) = is(&mut w, "one").await;
        assert_eq!((first.n, first.size), (1, 3));
        // Over what was there.
        std::fs::write(&p, "two").unwrap();
        let (now, mut seen) = is(&mut w, "two").await;
        assert_eq!(now.n, 2);
        // Beside it, and put in its place.
        let beside = r.files.join("a.md.new");
        std::fs::write(&beside, "three").unwrap();
        std::fs::rename(&beside, &p).unwrap();
        seen.extend(is(&mut w, "three").await.1);
        // Taken away, and made again a moment later.
        std::fs::remove_file(&p).unwrap();
        sleep(Duration::from_millis(500)).await;
        std::fs::write(&p, "four").unwrap();
        let (now, more) = is(&mut w, "four").await;
        seen.extend(more);
        assert_eq!((now.n, now.epoch), (4, first.epoch));
        assert!(seen.iter().all(|n| n.state == DocState::Ok), "{seen:?}");
    }

    /// A file nobody touched for a week does not say that it changed just now, because somebody opened it: not the first
    /// time, and not when it changed since the last time.
    #[tokio::test]
    async fn a_version_nobody_saw_come_is_from_when_the_file_changed() {
        let r = rig();
        let p = r.doc("one");
        let day = 24 * 3_600_000;
        let (week_ago, two_days_ago) = (now_ms() - 7 * day, now_ms() - 2 * day);
        let date = |ms| {
            let to = std::time::UNIX_EPOCH + Duration::from_millis(ms);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(to).unwrap();
        };
        date(week_ago);
        let mut w = r.docs.watch(p.clone()).unwrap();
        assert_eq!(is(&mut w, "one").await.0.at, week_ago);
        // Closed, changed, and opened again.
        drop(w);
        sleep(LINGER + SETTLE + EVERY).await;
        std::fs::write(&p, "one and a half").unwrap();
        date(two_days_ago);
        let mut w = r.docs.watch(p.clone()).unwrap();
        let (now, _) = is(&mut w, "one and a half").await;
        assert_eq!((now.n, now.at), (2, two_days_ago));
        let before = now_ms();
        std::fs::write(&p, "two").unwrap();
        let at = is(&mut w, "two").await.0.at;
        assert!((before..=now_ms()).contains(&at), "{at}");
    }

    #[tokio::test]
    async fn thirty_changes_end_on_the_last() {
        let r = rig();
        let p = r.doc("0");
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "0").await;
        for i in 1..=30 {
            std::fs::write(&p, format!("change {i}")).unwrap();
            sleep(Duration::from_millis(50)).await;
        }
        is(&mut w, "change 30").await;
        sleep(Duration::from_secs(1)).await;
        assert_eq!(w.now.borrow().as_ref().unwrap().rev, rapp_docs::rev(&std::fs::read(&p).unwrap()));
    }

    /// The size and the time of the last change are as before.
    #[cfg(unix)]
    #[tokio::test]
    async fn the_same_size_and_time_is_still_a_change() {
        let r = rig();
        let p = r.doc("one");
        let time = std::fs::metadata(&p).unwrap().modified().unwrap();
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        std::fs::write(&p, "two").unwrap();
        std::fs::File::options().write(true).open(&p).unwrap().set_modified(time).unwrap();
        is(&mut w, "two").await;
    }

    #[tokio::test]
    async fn an_emptied_file_is_waited_for() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        std::fs::write(&p, "").unwrap();
        sleep(Duration::from_millis(300)).await;
        std::fs::write(&p, "two").unwrap();
        let (now, seen) = is(&mut w, "two").await;
        assert!(seen.iter().all(|n| n.rev != rapp_docs::rev(b"")), "{seen:?}");
        assert_eq!(now.n, 2);
        // One that stays empty is just that.
        std::fs::write(&p, "").unwrap();
        is(&mut w, "").await;
    }

    #[tokio::test]
    async fn gone_after_two_seconds_and_back() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        let (one, _) = is(&mut w, "one").await;
        std::fs::remove_file(&p).unwrap();
        let began = Instant::now();
        let (gone, _) = until(&mut w, |n| n.state == DocState::Gone).await;
        assert!(began.elapsed() >= Duration::from_millis(1900), "{:?}", began.elapsed());
        assert_eq!((&gone.rev, gone.n), (&one.rev, 1));
        std::fs::write(&p, "one").unwrap();
        assert_eq!(is(&mut w, "one").await.0.n, 1, "the same content is the same version");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_in_its_place_is_gone() {
        let r = rig();
        let p = r.doc("one");
        let other = r.files.join("secret.md");
        std::fs::write(&other, "secret").unwrap();
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        std::fs::remove_file(&p).unwrap();
        std::os::unix::fs::symlink(&other, &p).unwrap();
        let (now, seen) = until(&mut w, |n| n.state == DocState::Gone).await;
        assert_eq!(now.rev, rapp_docs::rev(b"one"));
        assert!(seen.iter().all(|n| n.rev != rapp_docs::rev(b"secret")), "{seen:?}");
    }

    /// A folder on the way to it was replaced by a link to another one that has a file of the same name.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_link_further_up_is_not_followed_either() {
        let r = rig();
        let (dir, other) = (r.files.join("d"), r.files.join("e"));
        for (d, text) in [(&dir, "one"), (&other, "secret")] {
            std::fs::create_dir(d).unwrap();
            std::fs::write(d.join("a.md"), text).unwrap();
        }
        let mut w = r.docs.watch(dir.join("a.md")).unwrap();
        is(&mut w, "one").await;
        std::fs::rename(&dir, r.files.join("was")).unwrap();
        std::os::unix::fs::symlink(&other, &dir).unwrap();
        let (now, seen) = until(&mut w, |n| n.state == DocState::Gone).await;
        assert_eq!(now.rev, rapp_docs::rev(b"one"));
        assert!(seen.iter().all(|n| n.rev != rapp_docs::rev(b"secret")), "{seen:?}");
    }

    #[tokio::test]
    async fn git_marks_are_readonly() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        let marks = "<<<<<<< HEAD\nx\n=======\ny\n>>>>>>> other\n";
        std::fs::write(&p, marks).unwrap();
        let (now, _) = until(&mut w, |n| n.state == DocState::Readonly).await;
        assert_eq!((now.rev, now.n), (rapp_docs::rev(marks.as_bytes()), 2));
        std::fs::write(&p, "two").unwrap();
        is(&mut w, "two").await;
    }

    #[tokio::test]
    async fn over_two_megabytes_is_too_big() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        std::fs::write(&p, vec![b'a'; MAX_BYTES as usize + 1]).unwrap();
        let (now, _) = until(&mut w, |n| n.state == DocState::TooBig).await;
        assert_eq!(now.n, 1);
        std::fs::write(&p, vec![b'a'; MAX_BYTES as usize]).unwrap();
        let (now, _) = until(&mut w, |n| n.state == DocState::Ok).await;
        assert_eq!((now.n, now.size), (2, MAX_BYTES));
    }

    #[tokio::test]
    async fn nobody_looking_no_looks() {
        let r = rig();
        let mut w = r.docs.watch(r.doc("one")).unwrap();
        is(&mut w, "one").await;
        drop(w);
        // Still looked at for whoever comes back.
        let before = r.docs.looks();
        sleep(Duration::from_secs(1)).await;
        assert!(r.docs.looks() > before);
        sleep(Duration::from_secs(4)).await;
        let before = r.docs.looks();
        sleep(Duration::from_secs(1)).await;
        assert_eq!(r.docs.looks(), before);
        assert!(r.docs.shared.open.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn two_watchers_one_look() {
        let r = rig();
        let p = r.doc("one");
        let (mut a, mut b) = (r.docs.watch(p.clone()).unwrap(), r.docs.watch(p.clone()).unwrap());
        is(&mut a, "one").await;
        is(&mut b, "one").await;
        let before = r.docs.looks();
        sleep(Duration::from_secs(1)).await;
        let looks = r.docs.looks() - before;
        assert!((1..=5).contains(&looks), "{looks}");
        drop(a);
        std::fs::write(&p, "two").unwrap();
        is(&mut b, "two").await;
    }

    /// One kept open is looked at though nobody watches, and every version stays.
    #[tokio::test]
    async fn nobody_looks_and_it_is_kept() {
        let r = rig();
        let p = r.doc("one");
        assert_eq!(r.docs.open_doc(&p, "t", "name")["ok"], true);
        let rows = || r.docs.shared.store.rows(&p, now_ms()).len();
        for (i, text) in ["one", "two", "three", "four"].iter().enumerate() {
            std::fs::write(&p, text).unwrap();
            sleep(Duration::from_secs(1)).await;
            assert_eq!(rows(), i + 1);
        }
        // Not any more.
        assert_eq!(r.docs.close_doc(&p)["ok"], true);
        sleep(Duration::from_millis(500)).await;
        let looks = r.docs.looks();
        std::fs::write(&p, "five").unwrap();
        sleep(Duration::from_secs(1)).await;
        assert_eq!((rows(), r.docs.looks()), (4, looks));
    }

    #[tokio::test]
    async fn thirty_three_is_too_many() {
        let r = rig();
        let doc = |i: usize| {
            let p = r.files.join(format!("{i}.md"));
            std::fs::write(&p, "x").unwrap();
            p
        };
        for i in 0..32 {
            assert_eq!(r.docs.open_doc(&doc(i), "t", "")["ok"], true, "{i}");
        }
        assert_eq!(r.docs.open_doc(&doc(32), "t", ""), rapp_net::line::err("too many"));
        // Once more is none more.
        assert_eq!(r.docs.open_doc(&doc(1), "t2", "")["ok"], true);
        // The phones have their own.
        let _w: Vec<Watching> = (100..164).map(|i| r.docs.watch(doc(i)).unwrap()).collect();
        assert_eq!(r.docs.close_doc(&doc(3))["ok"], true);
        assert_eq!(r.docs.open_doc(&doc(32), "t", "")["ok"], true);
        assert_eq!(r.docs.close_doc(&doc(3)), rapp_net::line::err("not open"));
    }

    #[tokio::test]
    async fn sixty_four_at_most() {
        let r = rig();
        let docs: Vec<Watching> = (0..64).map(|i| r.docs.watch(r.files.join(format!("{i}.md"))).unwrap()).collect();
        assert_eq!(r.docs.watch(r.files.join("more.md")).err(), Some("too many"));
        // One more who watches the same is none more.
        assert!(r.docs.watch(r.files.join("1.md")).is_ok());
        drop(docs);
        assert!(r.docs.watch(r.files.join("more.md")).is_ok());
    }

    #[tokio::test]
    async fn a_run_that_failed_is_gone_on_with_and_one_that_was_stopped_says_off() {
        let r = rig();
        let p = r.doc("one");
        let mut w = r.docs.watch(p.clone()).unwrap();
        is(&mut w, "one").await;
        r.docs.crash_next();
        let mut running = r.docs.running();
        tokio::time::timeout(SOON, running.wait_for(|r| !r)).await.unwrap().unwrap();
        std::fs::write(&p, "two").unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let run = tokio::spawn({
            let docs = r.docs.clone();
            async move { docs.run(async { drop(stopped.await) }, |_| {}).await }
        });
        is(&mut w, "two").await;
        stop.send(()).unwrap();
        run.await.unwrap().unwrap();
        assert_eq!(w.now.borrow().as_ref().unwrap().state, DocState::Off);
        let looks = r.docs.looks();
        sleep(Duration::from_millis(700)).await;
        assert_eq!(r.docs.looks(), looks);
    }

    /// Through every way it is seen, a document is only read.
    #[tokio::test]
    async fn a_document_is_never_written() {
        let r = rig();
        let p = r.doc("one");
        let as_is = |p: &Path| {
            let m = std::fs::metadata(p).unwrap();
            (std::fs::read(p).unwrap(), m.permissions(), m.modified().unwrap())
        };
        let mut w = r.docs.watch(p.clone()).unwrap();
        let long = "x".repeat(MAX_BYTES as usize + 1);
        for text in ["one", "two", "", "<<<<<<< a\n=======\n>>>>>>> b\n", &long, "three"] {
            std::fs::write(&p, text).unwrap();
            let was = as_is(&p);
            sleep(Duration::from_millis(1700)).await;
            assert!(as_is(&p) == was, "{} bytes", text.len());
        }
        is(&mut w, "three").await;
        let mut names: Vec<_> = std::fs::read_dir(&r.files).unwrap().map(|e| e.unwrap().file_name()).collect();
        names.sort();
        assert_eq!(names, ["a.md"], "nothing beside it");
    }
}
