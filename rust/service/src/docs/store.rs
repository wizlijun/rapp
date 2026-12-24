//! The versions of the documents that were open for watching (live documents spec §5.3), in `<home>/docs/`:
//!
//! ```text
//! docs.json               {"version":1,"epoch":"e_…","docs":{"d_…":{"path":"…"}}}
//! d_…/log.ndjson          a line for each version
//! d_…/v/<rev>             the content of one, the same only once
//! d_…/done.ndjson         what each change was answered
//! docs.json.bad-<ms>      a list that made no sense, as it was; the newest 3
//! lost/<ms>/d_…           folders of a list that is gone, set aside then
//! open.json               the documents kept open (`open.rs`)
//! work/, tmp/             writes that are under way (`write.rs`)
//! d_…/edits, conflicts    what a person changed, and what they have to choose about (`put.rs`)
//! ```
//!
//! Nothing is made before the first version. What cannot be kept is still counted, in memory: an update is told of all the
//! same. Every call here blocks.

use rapp_docs::log::{How, Row};
use rapp_docs::{doc_id, prune};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const CAP: u64 = 500 * 1024 * 1024;
/// How many lists that made no sense are kept.
const BAD_LISTS: usize = 3;
/// After a list was made again, folders nobody opened the document of are set aside after this, and what was set aside goes
/// after as long.
const ASIDE_MS: u64 = 30 * 24 * 60 * 60 * 1000;
/// What a person wrote stays for so long, whatever else goes.
const PERSON_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// What a version came to be kept as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub doc: String,
    /// Another one: the store was made anew, and `n` is not to be compared with one from before.
    pub epoch: String,
    pub n: u64,
    pub rev: String,
    /// When this version was first seen (Unix milliseconds); of one that came while nobody looked, when its file last changed.
    pub at: u64,
    /// Whether it is on the disk; if not, see [`Store::trouble`].
    pub stored: bool,
    /// It was not the last one already.
    pub new: bool,
}

/// Who made a version, besides how: what its line in the log says of that. None: not known, and not written.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Sign<'a> {
    pub by: Option<&'a str>,
    pub mid: Option<&'a str>,
    pub term: Option<&'a str>,
    pub from: Option<&'a str>,
}

/// Why versions are not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// What must stay takes all there is: nothing more is written, though versions are kept still.
    KeptFull,
    Full,
    Unwritable,
}

/// Writes a file only this user can read, on the disk once it returns; `true`: at its end, else in its place.
type Write = Arc<dyn Fn(&Path, &[u8], bool) -> std::io::Result<()> + Send + Sync>;

/// `docs.json`.
#[derive(Serialize, Deserialize, Clone, Debug)]
struct Index {
    version: u32,
    epoch: String,
    /// When it was made again because the one before made no sense (Unix milliseconds): there may be folders of documents
    /// it does not name yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rebuilt: Option<u64>,
    docs: BTreeMap<String, Entry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Entry {
    path: String,
}

impl Index {
    fn new() -> Index {
        Index { version: 1, epoch: format!("e_{}", rapp_net::crypto::random_hex(4)), rebuilt: None, docs: BTreeMap::new() }
    }
}

/// What is known of one document.
#[derive(Default)]
struct Doc {
    /// The lines on the disk.
    rows: Vec<Row>,
    /// The newest version, on the disk or not.
    last: Option<Row>,
    /// The log ends in half a line, or has a bad one: it is written whole the next time.
    mend: bool,
}

#[derive(Default)]
struct Inner {
    /// As on the disk, or as it is to be once it can be written.
    index: Option<Index>,
    /// `docs.json` was there.
    on_disk: bool,
    docs: BTreeMap<String, Doc>,
}

pub struct Store {
    dir: PathBuf,
    write: Write,
    inner: Mutex<Inner>,
    /// By itself: it is asked for where nothing may wait for the disk.
    trouble: Mutex<Option<Trouble>>,
    /// The most all contents may take.
    cap: u64,
    /// What must stay takes more than that.
    kept_full: AtomicBool,
}

impl Store {
    /// Touches nothing.
    pub fn new(home: &Path) -> Store {
        Store::with(home, Arc::new(to_disk))
    }

    fn with(home: &Path, write: Write) -> Store {
        Store { dir: home.join("docs"), write, inner: Mutex::default(), trouble: Mutex::default(), cap: CAP, kept_full: AtomicBool::new(false) }
    }

    /// The document at `path` was seen to be `bytes`: a new version, unless that is what it was. `unseen_ms`: nobody was
    /// looking until now, and this is when the file itself says it last changed.
    pub fn note(&self, path: &Path, bytes: &[u8], now_ms: u64, unseen_ms: Option<u64>) -> Kept {
        // Opening the document is no change of it.
        let came_ms = unseen_ms.map_or(now_ms, |c| c.min(now_ms));
        self.put(path, bytes, now_ms, came_ms, (How::External, Sign::default()))
    }

    /// `bytes` were just written to the document at `path`: a new version, unless that is what it was.
    #[cfg(test)]
    pub(super) fn add(&self, path: &Path, bytes: &[u8], now_ms: u64, how: How, by: Option<&str>, mid: Option<&str>) -> Kept {
        self.add_signed(path, bytes, now_ms, how, Sign { by, mid, ..Sign::default() })
    }

    /// The same, with who made it as far as that is known (step 3 spec §8.1).
    pub(super) fn add_signed(&self, path: &Path, bytes: &[u8], now_ms: u64, how: How, sign: Sign) -> Kept {
        self.put(path, bytes, now_ms, now_ms, (how, sign))
    }

    fn put(&self, path: &Path, bytes: &[u8], now_ms: u64, came_ms: u64, (how, sign): (How, Sign)) -> Kept {
        let Sign { by, mid, term, from } = sign;
        let path = path.to_string_lossy();
        let (doc, rev) = (doc_id(&path), rapp_docs::rev(bytes));
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let read = self.open(inner, now_ms);
        let index = inner.index.as_ref().expect("opened");
        let (epoch, known) = (index.epoch.clone(), index.docs.contains_key(&doc));
        if !inner.docs.contains_key(&doc) {
            // Left by a store whose list is gone: not this one's. If the list was made again, it is the document's all the same.
            let stranger = !known && read.is_ok() && index.rebuilt.is_none();
            let aside = if stranger { self.set_aside(&doc, now_ms) } else { Ok(()) };
            match aside.and_then(|()| self.load(&doc)) {
                Ok(d) => drop(inner.docs.insert(doc.clone(), d)),
                // As if there were none, and the log is not touched as long as it cannot be read.
                Err(e) => {
                    *self.trouble.lock().unwrap() = Some(trouble_of(&e));
                    return Kept { doc, epoch, n: 1, rev, at: came_ms, stored: false, new: true };
                }
            }
        }
        let d = inner.docs.get_mut(&doc).expect("loaded");
        let same = d.last.as_ref().filter(|l| l.rev == rev);
        let new = same.is_none();
        let row = match same {
            Some(l) => l.clone(),
            None => Row {
                n: d.last.as_ref().map_or(0, |l| l.n) + 1,
                rev,
                prev: d.last.as_ref().map(|l| l.rev.clone()),
                at: came_ms,
                how,
                by: by.map(String::from),
                mid: mid.map(String::from),
                bytes: bytes.len() as u64,
                term: term.map(String::from),
                from: from.map(String::from),
            },
        };
        let stored = if d.rows.last().is_some_and(|l| l.n == row.n) {
            if !known && read.is_ok() {
                // As it was, in a folder the list made again does not name yet. If that fails, it is done the next time.
                let _ = self.list(inner, &doc, &path);
            }
            true
        } else {
            let kept = read.and_then(|()| self.keep(inner, &doc, &path, &row, bytes));
            *self.trouble.lock().unwrap() = kept.as_ref().err().map(trouble_of);
            kept.is_ok()
        };
        let (n, rev, at) = (row.n, row.rev.clone(), row.at);
        inner.docs.get_mut(&doc).expect("loaded").last = Some(row);
        Kept { doc, epoch, n, rev, at, stored, new }
    }

    /// Where all of it is.
    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    /// The folder of the document at `path`; there once a version of it was kept.
    pub(super) fn folder(&self, path: &Path) -> PathBuf {
        self.dir.join(doc_id(&path.to_string_lossy()))
    }

    /// Makes the folder of `at`, if that is in the store.
    pub(super) fn make_room(&self, at: &Path) -> std::io::Result<()> {
        for d in at.ancestors().skip(1).take_while(|d| d.starts_with(&self.dir)).collect::<Vec<_>>().into_iter().rev() {
            private_dir(d)?;
        }
        Ok(())
    }

    /// Writes a file of the store as the store does: private, on the disk once it returns; with `add` at its end.
    pub(super) fn save(&self, at: &Path, bytes: &[u8], add: bool) -> std::io::Result<()> {
        self.make_room(at)?;
        (self.write)(at, bytes, add && at.exists())
    }

    /// The versions of the document at `path`, the oldest first.
    pub(super) fn rows(&self, path: &Path, now_ms: u64) -> Vec<Row> {
        let doc = doc_id(&path.to_string_lossy());
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let _ = self.open(inner, now_ms);
        if !inner.docs.contains_key(&doc) {
            let index = inner.index.as_ref().expect("opened");
            // A folder the list does not name is somebody else's, unless the list was made again.
            if !index.docs.contains_key(&doc) && index.rebuilt.is_none() {
                return vec![];
            }
            let Ok(d) = self.load(&doc) else { return vec![] };
            inner.docs.insert(doc.clone(), d);
        }
        inner.docs[&doc].rows.clone()
    }

    /// The content of version `rev` of the document at `path`; None when it is not kept (any more).
    pub(super) fn content(&self, path: &Path, rev: &str) -> Option<Vec<u8>> {
        // It is a name of a file.
        let good = rev.len() == 64 && rev.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
        good.then(|| std::fs::read(self.folder(path).join("v").join(rev)).ok()).flatten()
    }

    /// Puts `bytes` where the content of a version goes, before there is a line for it.
    pub(super) fn hold(&self, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let at = self.folder(path).join("v").join(rapp_docs::rev(bytes));
        if at.exists() {
            return Ok(());
        }
        self.save(&at, bytes, false)
    }

    /// What the change `mid` of the document at `path` was answered, if it was: the last answer stands. A change of a person
    /// that was written in part and kept as copies too is first answered as written, then as a conflict (step 3 spec §6.2).
    pub(super) fn answered(&self, path: &Path, mid: &str) -> Option<Value> {
        let text = std::fs::read(self.folder(path).join("done.ndjson")).ok()?;
        let said = |l: &str| serde_json::from_str::<Value>(l).ok().filter(|v| v["mid"] == mid).map(|v| v["answer"].clone());
        String::from_utf8_lossy(&text).lines().rev().find_map(said)
    }

    /// Keeps the answer to `mid`, for when it is asked again.
    pub(super) fn answer(&self, path: &Path, mid: &str, now_ms: u64, answer: &Value) -> std::io::Result<()> {
        // `prune` takes the old ones out.
        let _mine = self.inner.lock().unwrap();
        let at = self.folder(path).join("done.ndjson");
        // One that was cut off must not spoil this one.
        let whole = std::fs::read(&at).map_or(true, |b| b.is_empty() || b.ends_with(b"\n"));
        let line = format!("{}{}\n", if whole { "" } else { "\n" }, json!({"mid": mid, "at": now_ms, "answer": answer}));
        self.save(&at, line.as_bytes(), true)
    }

    /// Drops the versions that are not to stay (`rapp_docs::prune`): what a person wrote and what was there before it stays,
    /// and so does a copy they have to choose about yet. What cannot be done now is done the next time.
    pub fn prune(&self, now_ms: u64) {
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        // Nothing was ever kept: nothing is made for this.
        if !self.dir.join("docs.json").exists() || self.open(inner, now_ms).is_err() {
            return;
        }
        let index = inner.index.as_ref().expect("opened");
        let mut ids: Vec<String> = index.docs.keys().cloned().collect();
        let waits = index.rebuilt.is_some_and(|at| now_ms.saturating_sub(at) <= ASIDE_MS);
        for name in names(&self.dir).filter(|n| n.starts_with("d_") && !index.docs.contains_key(n)) {
            if waits {
                // Its document may still be opened: it counts like the others.
                ids.push(name);
            } else {
                // What a store whose list is gone left behind.
                let _ = self.set_aside(&name, now_ms);
            }
        }
        let mut stay: Vec<(String, Vec<Row>)> = vec![];
        // What of it is not to be dropped to make room, in bytes; the rest goes by age.
        let mut fixed = 0;
        let mut free: Vec<(String, Vec<Row>)> = vec![];
        for id in &ids {
            if !inner.docs.contains_key(id) {
                let Ok(d) = self.load(id) else { continue };
                inner.docs.insert(id.clone(), d);
            }
            let rows = &inner.docs[id].rows;
            let (keep, person) = (prune::keep(rows, now_ms), by_person(rows, now_ms));
            let rows: Vec<Row> = rows.iter().filter(|r| person.contains(&r.n) || keep.binary_search(&r.n).is_ok()).cloned().collect();
            let theirs: Vec<Row> = rows.iter().filter(|r| person.contains(&r.n)).cloned().collect();
            fixed += size_of(&theirs) + self.prune_asks(id, now_ms);
            let used = prune::used(&theirs);
            let last = rows.last().map(|r| r.n);
            let others = rows.iter().filter(|r| !person.contains(&r.n) || Some(r.n) == last);
            // The same content is there once.
            let others = others.map(|r| if used.contains(r.rev.as_str()) { Row { bytes: 0, ..r.clone() } } else { r.clone() });
            free.push((id.clone(), others.collect()));
            stay.push((id.clone(), rows));
        }
        self.prune_lost(now_ms, fixed + free.iter().map(|(_, rows)| size_of(rows)).sum::<u64>());
        let over = prune::over(&free, self.cap.saturating_sub(fixed));
        for (id, rows) in &mut free {
            rows.retain(|r| !over.iter().any(|(d, n)| d == id && *n == r.n));
        }
        let total = fixed + free.iter().map(|(_, rows)| size_of(rows)).sum::<u64>();
        self.kept_full.store(total > self.cap, Ordering::Relaxed);
        for (id, mut rows) in stay {
            rows.retain(|r| !over.iter().any(|(d, n)| *d == id && *n == r.n));
            let d = inner.docs.get_mut(&id).expect("loaded");
            // The lines go before the contents they name.
            if rows.len() != d.rows.len() {
                if (self.write)(&self.dir.join(&id).join("log.ndjson"), lines(&rows).as_bytes(), false).is_err() {
                    continue;
                }
                (d.rows, d.mend) = (rows, false);
            }
            let used = prune::used(&d.rows);
            for f in std::fs::read_dir(self.dir.join(&id).join("v")).into_iter().flatten().flatten() {
                if !f.file_name().to_str().is_some_and(|n| used.contains(n)) {
                    let _ = std::fs::remove_file(f.path());
                }
            }
        }
    }

    /// The store may take `cap` bytes at most (tests).
    #[cfg(test)]
    pub(super) fn with_cap(mut self, cap: u64) -> Store {
        self.cap = cap;
        self
    }

    /// Why the last version was not kept; None once one is again.
    pub fn trouble(&self) -> Option<Trouble> {
        (*self.trouble.lock().unwrap()).or(self.takes_no_more().then_some(Trouble::KeptFull))
    }

    /// Whether what must stay takes all there is: nothing more is written.
    pub(super) fn takes_no_more(&self) -> bool {
        self.kept_full.load(Ordering::Relaxed)
    }

    /// Makes `inner.index` the one on the disk, or a new one when there is none (any more). `Err`: it cannot be read;
    /// there is one in memory all the same.
    fn open(&self, inner: &mut Inner, now_ms: u64) -> std::io::Result<()> {
        let at = self.dir.join("docs.json");
        let read = match std::fs::metadata(&at) {
            Ok(_) if inner.on_disk => return Ok(()),
            Ok(_) => std::fs::read(&at),
            Err(e) => Err(e),
        };
        match read {
            Ok(b) => {
                let index = match serde_json::from_slice(&b) {
                    Ok(index) => index,
                    Err(_) => self.make_again(inner, &b, now_ms)?,
                };
                *inner = Inner { index: Some(index), on_disk: true, docs: BTreeMap::new() };
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                if inner.on_disk || inner.index.is_none() {
                    *inner = Inner { index: Some(Index::new()), ..Inner::default() };
                }
            }
            Err(e) => {
                inner.index.get_or_insert_with(Index::new);
                return Err(e);
            }
        }
        Ok(())
    }

    /// A new list in the place of one that makes no sense (`bad`), which is kept beside it first. `Err`: the bad one is
    /// still there, and `inner` has the new one.
    fn make_again(&self, inner: &mut Inner, bad: &[u8], now_ms: u64) -> std::io::Result<Index> {
        // The same one as the last time, when it could not be written.
        if inner.on_disk || inner.index.as_ref().is_none_or(|i| i.rebuilt.is_none()) {
            *inner = Inner { index: Some(Index { rebuilt: Some(now_ms), ..Index::new() }), ..Inner::default() };
        }
        let index = inner.index.clone().expect("just put there");
        let mut kept: Vec<(u64, PathBuf)> = names(&self.dir)
            .filter_map(|n| Some((n.strip_prefix("docs.json.bad-")?.parse().ok()?, self.dir.join(&n))))
            .collect();
        kept.sort();
        if !kept.iter().any(|(_, p)| std::fs::read(p).is_ok_and(|b| b == bad)) {
            let at = kept.last().map_or(now_ms, |(last, _)| now_ms.max(last + 1));
            let to = self.dir.join(format!("docs.json.bad-{at}"));
            (self.write)(&to, bad, false)?;
            kept.push((at, to));
        }
        (self.write)(&self.dir.join("docs.json"), &serde_json::to_vec(&index)?, false)?;
        for (_, p) in &kept[..kept.len().saturating_sub(BAD_LISTS)] {
            let _ = std::fs::remove_file(p);
        }
        Ok(index)
    }

    /// Moves the folder `doc`, if there is one, to `lost/`.
    fn set_aside(&self, doc: &str, now_ms: u64) -> std::io::Result<()> {
        let from = self.dir.join(doc);
        if !from.exists() {
            return Ok(());
        }
        let lost = self.dir.join("lost");
        let to = (now_ms..).map(|ms| lost.join(ms.to_string())).find(|d| !d.join(doc).exists()).expect("one is free");
        private_dir(&lost)?;
        private_dir(&to)?;
        std::fs::rename(from, to.join(doc))
    }

    /// Keeps `bytes`, which can be no version of the document at `path`, in `lost/`.
    pub(super) fn put_aside(&self, path: &Path, bytes: &[u8], now_ms: u64) -> std::io::Result<()> {
        let at = self.dir.join("lost").join(now_ms.to_string()).join(doc_id(&path.to_string_lossy()));
        self.save(&at.join(format!("{}.late", rapp_net::crypto::random_hex(4))), bytes, false)
    }

    /// Drops what was settled, changed and answered long ago in folder `id`; how many bytes the copies take that a person has
    /// to choose about yet.
    fn prune_asks(&self, id: &str, now_ms: u64) -> u64 {
        let old = |v: &Value| v["at"].as_u64().is_some_and(|at| now_ms.saturating_sub(at) > ASIDE_MS);
        let mut waiting = 0;
        for (kind, may) in [("conflicts", true), ("edits", false)] {
            let dir = self.dir.join(id).join(kind);
            for p in names(&dir).map(|n| dir.join(n)) {
                let Ok(b) = std::fs::read(&p) else { continue };
                let Ok(v) = serde_json::from_slice::<Value>(&b) else { continue };
                if may && v["state"] == "open" {
                    waiting += b.len() as u64;
                } else if old(&v) {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let done = self.dir.join(id).join("done.ndjson");
        if let Ok(text) = std::fs::read_to_string(&done) {
            let stays = |l: &&str| serde_json::from_str::<Value>(l).is_ok_and(|v| !old(&v));
            let left: String = text.lines().filter(stays).flat_map(|l| [l, "\n"]).collect();
            if left.len() != text.len() {
                let _ = (self.write)(&done, left.as_bytes(), false);
            }
        }
        waiting
    }

    /// Drops what was set aside long ago, and the oldest of the rest as long as all contents, `others` bytes without
    /// these, take too much.
    fn prune_lost(&self, now_ms: u64, others: u64) {
        let lost = self.dir.join("lost");
        let mut all: Vec<(u64, PathBuf, u64)> = names(&lost)
            .filter_map(|n| {
                let (at, p) = (n.parse().ok()?, lost.join(&n));
                let bytes = bytes_in(&p);
                Some((at, p, bytes))
            })
            .collect();
        all.sort();
        let mut total = others + all.iter().map(|(_, _, b)| b).sum::<u64>();
        for (at, p, bytes) in all {
            if total > self.cap || now_ms.saturating_sub(at) > ASIDE_MS {
                let _ = std::fs::remove_dir_all(p);
                total -= bytes;
            }
        }
    }

    /// Names `doc` in `docs.json`, unless it is.
    fn list(&self, inner: &mut Inner, doc: &str, path: &str) -> std::io::Result<()> {
        let index = inner.index.as_mut().expect("opened");
        if !inner.on_disk || !index.docs.contains_key(doc) {
            let mut next = index.clone();
            next.docs.insert(doc.into(), Entry { path: path.into() });
            (self.write)(&self.dir.join("docs.json"), &serde_json::to_vec(&next)?, false)?;
            (*index, inner.on_disk) = (next, true);
        }
        Ok(())
    }

    fn load(&self, doc: &str) -> std::io::Result<Doc> {
        let bytes = match std::fs::read(self.dir.join(doc).join("log.ndjson")) {
            Ok(b) => b,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Doc::default()),
            Err(e) => return Err(e),
        };
        let text = String::from_utf8_lossy(&bytes);
        let (rows, bad) = rapp_docs::log::parse(&text);
        Ok(Doc { last: rows.last().cloned(), rows, mend: bad > 0 || !(text.is_empty() || text.ends_with('\n')) })
    }

    /// Puts `row` of `doc` on the disk: its place in the list first, then its content, then its line.
    fn keep(&self, inner: &mut Inner, doc: &str, path: &str, row: &Row, bytes: &[u8]) -> std::io::Result<()> {
        let at = self.dir.join(doc);
        for d in [&self.dir, &at, &at.join("v")] {
            private_dir(d)?;
        }
        self.list(inner, doc, path)?;
        let content = at.join("v").join(&row.rev);
        if !content.exists() {
            (self.write)(&content, bytes, false)?;
        }
        let d = inner.docs.get_mut(doc).expect("loaded");
        let log = at.join("log.ndjson");
        if d.mend || !log.exists() {
            let all: Vec<Row> = d.rows.iter().chain([row]).cloned().collect();
            (self.write)(&log, lines(&all).as_bytes(), false)?;
            d.mend = false;
        } else if let Err(e) = (self.write)(&log, row.line().as_bytes(), true) {
            // Part of the line may be there.
            d.mend = true;
            return Err(e);
        }
        d.rows.push(row.clone());
        Ok(())
    }
}

/// The names in `dir`; none if it cannot be read.
fn names(dir: &Path) -> impl Iterator<Item = String> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok())
}

/// The bytes of all files in `dir`, however deep.
fn bytes_in(dir: &Path) -> u64 {
    let of = |e: std::fs::DirEntry| match e.metadata() {
        Ok(m) if m.is_dir() => bytes_in(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    };
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(of).sum()
}

/// The `n` of what a person wrote in the last 30 days, and of what was there before each.
fn by_person(rows: &[Row], now_ms: u64) -> std::collections::HashSet<u64> {
    let theirs = |r: &Row| r.how == How::App && now_ms.saturating_sub(r.at) <= PERSON_MS;
    rows.iter().enumerate().filter(|(_, r)| theirs(r)).flat_map(|(i, r)| [r.n, rows[i.saturating_sub(1)].n]).collect()
}

/// What the contents of `rows` take, the same one only once.
fn size_of(rows: &[Row]) -> u64 {
    let mut seen = std::collections::HashSet::new();
    rows.iter().filter(|r| seen.insert(&r.rev)).map(|r| r.bytes).sum()
}

fn lines(rows: &[Row]) -> String {
    rows.iter().map(Row::line).collect()
}

fn trouble_of(e: &std::io::Error) -> Trouble {
    match e.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Trouble::Full,
        _ => Trouble::Unwritable,
    }
}

/// Makes `d`, for this user only, unless it is there.
fn private_dir(d: &Path) -> std::io::Result<()> {
    if d.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(d)?;
    rapp_net::private::dir(d)
}

/// [`Write`] as it is.
fn to_disk(path: &Path, bytes: &[u8], add: bool) -> std::io::Result<()> {
    if add {
        let mut f = std::fs::OpenOptions::new().append(true).open(path)?;
        f.write_all(bytes)?;
        return f.sync_all();
    }
    rapp_net::config::write_private(path, bytes).map_err(|e| match e.downcast::<std::io::Error>() {
        Ok(e) => e,
        Err(e) => std::io::Error::other(e),
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    const DOC: &str = "/Users/x/a.md";
    const T0: u64 = 1_797_822_000_000;

    fn text(home: &Path) -> String {
        std::fs::read_to_string(dir_of(home).join("log.ndjson")).unwrap()
    }

    fn dir_of(home: &Path) -> PathBuf {
        home.join("docs").join(rapp_docs::doc_id(DOC))
    }

    fn revs(home: &Path) -> Vec<String> {
        let mut all: Vec<String> =
            std::fs::read_dir(dir_of(home).join("v")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }

    #[test]
    fn nothing_is_made_until_the_first_version() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        s.prune(T0);
        assert!(!t.path().join("docs").exists());
        assert_eq!(s.trouble(), None);
        let k = s.note(Path::new(DOC), b"one", T0, None);
        assert_eq!((k.n, k.stored, k.at, k.rev), (1, true, T0, rapp_docs::rev(b"one")));
        assert_eq!(k.doc, rapp_docs::doc_id(DOC));
        assert!(k.epoch.starts_with("e_") && k.epoch.len() == 10, "{}", k.epoch);
        let index: serde_json::Value = serde_json::from_slice(&std::fs::read(t.path().join("docs/docs.json")).unwrap()).unwrap();
        assert_eq!(index, serde_json::json!({"version": 1, "epoch": k.epoch, "docs": {k.doc: {"path": DOC}}}));
        assert_eq!(std::fs::read(dir_of(t.path()).join("v").join(rapp_docs::rev(b"one"))).unwrap(), b"one");
    }

    #[test]
    fn the_same_content_is_one_version() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        let one = s.note(Path::new(DOC), b"one", T0, None);
        let again = s.note(Path::new(DOC), b"one", T0 + 5, None);
        assert_eq!((again.n, again.at), (1, T0));
        assert_eq!(text(t.path()).lines().count(), 1);
        let two = s.note(Path::new(DOC), b"two", T0 + 10, None);
        assert_eq!((two.n, two.at), (2, T0 + 10));
        let (rows, bad) = rapp_docs::log::parse(&text(t.path()));
        assert_eq!((rows.len(), bad), (2, 0));
        assert_eq!((rows[1].prev.as_deref(), rows[1].how, rows[1].bytes), (Some(one.rev.as_str()), How::External, 3));
        let back = s.note(Path::new(DOC), b"one", T0 + 20, None);
        assert_eq!((back.n, &back.rev), (3, &one.rev));
        assert_eq!(revs(t.path()).len(), 2);
    }

    /// It may have been like that for a week.
    #[test]
    fn a_version_nobody_saw_come_is_from_when_the_file_changed() {
        const WEEK: u64 = 7 * 24 * 3_600_000;
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        assert_eq!(s.note(Path::new(DOC), b"one", T0, Some(T0 - WEEK)).at, T0 - WEEK);
        assert_eq!(rapp_docs::log::parse(&text(t.path())).0[0].at, T0 - WEEK);
        // The next one was seen to come.
        let two = s.note(Path::new(DOC), b"two", T0 + 10, None);
        assert_eq!((two.n, two.at), (2, T0 + 10));
        // One that came while nobody looked was found, and one that was known already stays from when it was.
        let three = s.note(Path::new(DOC), b"three", T0 + WEEK, Some(T0 + 20));
        assert_eq!((three.n, three.at), (3, T0 + 20));
        assert_eq!(s.note(Path::new(DOC), b"three", T0 + WEEK, Some(T0 + 30)).at, T0 + 20);
        let four = s.note(Path::new(DOC), b"four", T0 + WEEK, Some(T0 + 2 * WEEK));
        assert_eq!((four.n, four.at), (4, T0 + WEEK), "not from the future either");
        let ahead = s.note(Path::new("/Users/x/b.md"), b"one", T0, Some(T0 + WEEK));
        assert_eq!(ahead.at, T0, "a file from the future is from now");
        assert_eq!(s.note(Path::new("/Users/x/c.md"), b"one", T0, None).at, T0);
    }

    #[test]
    fn versions_go_on_after_a_restart() {
        let t = tempfile::tempdir().unwrap();
        let one = Store::new(t.path()).note(Path::new(DOC), b"one", T0, None);
        let s = Store::new(t.path());
        let same = s.note(Path::new(DOC), b"one", T0 + 1, None);
        assert_eq!((same.n, &same.epoch), (1, &one.epoch));
        let two = s.note(Path::new(DOC), b"two", T0 + 2, None);
        assert_eq!((two.n, two.epoch), (2, one.epoch));
    }

    #[test]
    fn a_cut_log_goes_on() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"one", T0, None);
        s.note(Path::new(DOC), b"two", T0 + 1, None);
        let (log, all) = (dir_of(t.path()).join("log.ndjson"), text(t.path()));
        std::fs::write(&log, &all[..all.len() - 20]).unwrap();
        let k = Store::new(t.path()).note(Path::new(DOC), b"three", T0 + 2, None);
        assert_eq!((k.n, k.stored), (2, true), "the cut one is not known any more");
        let (rows, bad) = rapp_docs::log::parse(&text(t.path()));
        assert_eq!((rows.iter().map(|r| r.n).collect::<Vec<_>>(), bad), (vec![1, 2], 0));
        assert_eq!(rows[1].rev, rapp_docs::rev(b"three"));
    }

    /// A store whose writes fail with `kind` while the flag is up.
    pub(in crate::docs) fn failing(home: &Path, kind: std::io::ErrorKind) -> (Store, Arc<AtomicBool>) {
        let full = Arc::new(AtomicBool::new(false));
        let up = full.clone();
        let write: Write = Arc::new(move |p, b, add| if up.load(Ordering::SeqCst) { Err(kind.into()) } else { to_disk(p, b, add) });
        (Store::with(home, write), full)
    }

    /// What a person wrote stays, and what was there before it, though both are of the same ten minutes as others.
    #[test]
    fn what_a_person_wrote_stays_thirty_days() {
        const MIN: u64 = 60_000;
        const DAY: u64 = 24 * 60 * MIN;
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        let t0 = T0 / (10 * MIN) * (10 * MIN);
        let doc = Path::new(DOC);
        for (i, text) in ["one", "two", "three", "four", "five"].iter().enumerate() {
            let how = if *text == "three" { How::App } else { How::Cli };
            s.add(doc, text.as_bytes(), t0 + i as u64 * MIN, how, None, None);
        }
        let left = |s: &Store, now| s.rows(doc, now).iter().map(|r| r.n).collect::<Vec<_>>();
        s.prune(t0 + 2 * DAY);
        assert_eq!(left(&s, t0), [2, 3, 5]);
        for text in ["two", "three", "five"] {
            assert_eq!(s.content(doc, &rapp_docs::rev(text.as_bytes())).unwrap(), text.as_bytes());
        }
        s.prune(t0 + 31 * DAY);
        assert_eq!(left(&s, t0), [5]);
    }

    /// A person has to choose yet: that is not thrown away. What was settled long ago is.
    #[test]
    fn an_open_conflict_keeps_its_file() {
        const DAY: u64 = 24 * 3_600_000;
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        let doc = Path::new(DOC);
        s.note(doc, b"one", T0, None);
        let dir = dir_of(t.path());
        let put = |name: &str, v: Value| s.save(&dir.join(name), v.to_string().as_bytes(), false).unwrap();
        put("conflicts/c_open.json", json!({"at": T0, "state": "open"}));
        put("conflicts/c_old.json", json!({"at": T0, "state": "mine"}));
        put("conflicts/c_new.json", json!({"at": T0 + 20 * DAY, "state": "mine"}));
        put("edits/m-old.json", json!({"at": T0, "state": "covered"}));
        put("edits/m-new.json", json!({"at": T0 + 20 * DAY, "state": "ok"}));
        s.answer(doc, "m-old", T0, &json!({"ok": true})).unwrap();
        s.answer(doc, "m-new", T0 + 20 * DAY, &json!({"ok": true})).unwrap();
        s.prune(T0 + 29 * DAY);
        assert!(dir.join("conflicts/c_old.json").exists() && dir.join("edits/m-old.json").exists() && s.answered(doc, "m-old").is_some());
        s.prune(T0 + 31 * DAY);
        let left = |d: &str| {
            let mut all: Vec<String> = names(&dir.join(d)).collect();
            all.sort();
            all
        };
        assert_eq!((left("conflicts"), left("edits")), (vec!["c_new.json".to_string(), "c_open.json".into()], vec!["m-new.json".to_string()]));
        assert!(s.answered(doc, "m-old").is_none() && s.answered(doc, "m-new").is_some());
    }

    #[test]
    fn full_of_what_must_stay_takes_no_more() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Store::new(t.path());
        let doc = Path::new(DOC);
        s.note(doc, &[b'0'; 100], T0, None);
        s.note(doc, &[b'1'; 100], T0 + 1, None);
        for i in 0..3u8 {
            s.add(doc, &[b'a' + i; 100], T0 + 2 + i as u64, How::App, None, None);
        }
        s.cap = 450;
        s.prune(T0 + 10);
        // The first goes; the four others are what a person wrote and what was there before.
        assert_eq!((s.rows(doc, T0).len(), s.trouble()), (4, None));
        s.cap = 350;
        s.prune(T0 + 10);
        assert_eq!((s.rows(doc, T0).len(), s.trouble()), (4, Some(Trouble::KeptFull)));
        // What others write is kept all the same, and that does not hide it.
        assert!(s.note(doc, b"more", T0 + 11, None).stored);
        assert_eq!(s.trouble(), Some(Trouble::KeptFull));
        // A copy that waits counts as well.
        s.cap = 500;
        s.prune(T0 + 12);
        assert_eq!(s.trouble(), None);
        let c = dir_of(t.path()).join("conflicts/c_1.json");
        s.save(&c, json!({"at": T0, "state": "open", "mine": "x".repeat(200)}).to_string().as_bytes(), false).unwrap();
        s.prune(T0 + 12);
        assert_eq!((s.trouble(), s.rows(doc, T0).len()), (Some(Trouble::KeptFull), 5));
    }

    #[test]
    fn a_full_disk_still_counts() {
        let t = tempfile::tempdir().unwrap();
        let (s, full) = failing(t.path(), std::io::ErrorKind::StorageFull);
        let one = s.note(Path::new(DOC), b"one", T0, None);
        full.store(true, Ordering::SeqCst);
        let two = s.note(Path::new(DOC), b"two", T0 + 1, None);
        assert_eq!((two.n, two.stored, &two.epoch), (2, false, &one.epoch));
        assert_eq!(s.trouble(), Some(Trouble::Full));
        let three = s.note(Path::new(DOC), b"three", T0 + 2, None);
        assert_eq!((three.n, three.stored), (3, false));
        full.store(false, Ordering::SeqCst);
        // The same content, only now it can be kept.
        let kept = s.note(Path::new(DOC), b"three", T0 + 3, None);
        assert_eq!((kept.n, kept.stored, s.trouble()), (3, true, None));
        assert_eq!(s.note(Path::new(DOC), b"four", T0 + 4, None).n, 4);
        let (rows, bad) = rapp_docs::log::parse(&text(t.path()));
        assert_eq!((rows.iter().map(|r| r.n).collect::<Vec<_>>(), bad), (vec![1, 3, 4], 0));
    }

    /// Full from the very first version on: the count still goes on in one epoch, and that is the one kept later.
    #[test]
    fn full_from_the_start_is_one_epoch() {
        let t = tempfile::tempdir().unwrap();
        let (s, full) = failing(t.path(), std::io::ErrorKind::PermissionDenied);
        full.store(true, Ordering::SeqCst);
        let one = s.note(Path::new(DOC), b"one", T0, None);
        let two = s.note(Path::new(DOC), b"two", T0 + 1, None);
        assert_eq!((one.n, two.n, &two.epoch, s.trouble()), (1, 2, &one.epoch, Some(Trouble::Unwritable)));
        full.store(false, Ordering::SeqCst);
        let three = s.note(Path::new(DOC), b"three", T0 + 2, None);
        assert_eq!((three.n, &three.epoch, three.stored, s.trouble()), (3, &one.epoch, true, None));
        assert_eq!(Store::new(t.path()).note(Path::new(DOC), b"four", T0 + 3, None).epoch, one.epoch);
    }

    #[test]
    fn a_deleted_store_is_a_new_epoch() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"one", T0, None);
        let two = s.note(Path::new(DOC), b"two", T0 + 1, None);
        std::fs::remove_dir_all(t.path().join("docs")).unwrap();
        let k = s.note(Path::new(DOC), b"two", T0 + 2, None);
        assert_eq!((k.n, k.stored), (1, true));
        assert_ne!(k.epoch, two.epoch);
        // Only the list of documents gone: what is left of the old store is not taken for the new one's.
        s.note(Path::new(DOC), b"three", T0 + 3, None);
        std::fs::remove_file(t.path().join("docs/docs.json")).unwrap();
        let k = s.note(Path::new(DOC), b"four", T0 + 4, None);
        assert_eq!(k.n, 1);
        assert_eq!(revs(t.path()), [rapp_docs::rev(b"four")]);
    }

    #[test]
    fn pruning_takes_the_lines_and_the_contents_nothing_uses() {
        const MIN: u64 = 60_000;
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        let old = (T0 - 3 * 24 * 60 * MIN) / (10 * MIN) * (10 * MIN);
        for (i, b) in [b"one", b"two", b"one", b"six"].iter().enumerate() {
            s.note(Path::new(DOC), *b, old + i as u64 * MIN, None);
        }
        // Half a write that was cut off, and a document no list names.
        std::fs::write(dir_of(t.path()).join("v/half.tmp"), "x").unwrap();
        std::fs::create_dir_all(t.path().join("docs/d_0000000000000000/v")).unwrap();
        s.note(Path::new(DOC), b"new", T0, None);
        s.prune(T0);
        let (rows, _) = rapp_docs::log::parse(&text(t.path()));
        assert_eq!(rows.iter().map(|r| r.n).collect::<Vec<_>>(), [4, 5]);
        let mut left = [rapp_docs::rev(b"six"), rapp_docs::rev(b"new")];
        left.sort();
        assert_eq!(revs(t.path()), left);
        assert!(!t.path().join("docs/d_0000000000000000").exists());
        assert_eq!(s.note(Path::new(DOC), b"one", T0 + 1, None).n, 6);
        assert_eq!(revs(t.path()).len(), 3);
    }

    /// Every folder of a document set aside in `lost/`.
    fn lost(home: &Path) -> Vec<PathBuf> {
        let dirs = |p: &Path| -> Vec<PathBuf> { std::fs::read_dir(p).into_iter().flatten().map(|e| e.unwrap().path()).collect() };
        let mut all: Vec<PathBuf> = dirs(&home.join("docs/lost")).iter().flat_map(|d| dirs(d)).collect();
        all.sort();
        all
    }

    /// The lists that made no sense, oldest first.
    fn bad_lists(home: &Path) -> Vec<PathBuf> {
        let all = std::fs::read_dir(home.join("docs")).unwrap().map(|e| e.unwrap().path());
        let mut all: Vec<PathBuf> =
            all.filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with("docs.json.bad-")).collect();
        all.sort();
        all
    }

    const DAY: u64 = 24 * 3_600_000;

    #[test]
    fn a_list_that_makes_no_sense_loses_no_version() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"one", T0, None);
        let two = s.note(Path::new(DOC), b"two", T0 + 1, None);
        std::fs::write(t.path().join("docs/docs.json"), "{\"vers").unwrap();
        let three = Store::new(t.path()).note(Path::new(DOC), b"three", T0 + 2, None);
        assert_eq!((three.n, three.stored), (3, true));
        assert_ne!(three.epoch, two.epoch);
        assert_eq!(text(t.path()).lines().count(), 3);
        let mut all = [rapp_docs::rev(b"one"), rapp_docs::rev(b"two"), rapp_docs::rev(b"three")];
        all.sort();
        assert_eq!(revs(t.path()), all);
        let bad = bad_lists(t.path());
        assert_eq!(bad.len(), 1);
        assert_eq!(std::fs::read(&bad[0]).unwrap(), b"{\"vers");
        // The new list is a good one, and the store goes on with it.
        assert_eq!(Store::new(t.path()).note(Path::new(DOC), b"four", T0 + 3, None).epoch, three.epoch);
    }

    /// Cut off right after the list was found bad: the folders are still those of a list that was made again.
    #[test]
    fn a_list_made_again_is_there_before_anything_else() {
        let t = tempfile::tempdir().unwrap();
        Store::new(t.path()).note(Path::new(DOC), b"one", T0, None);
        std::fs::write(t.path().join("docs/docs.json"), "").unwrap();
        Store::new(t.path()).prune(T0 + 1);
        assert_eq!(Store::new(t.path()).note(Path::new(DOC), b"two", T0 + 2, None).n, 2);
        assert_eq!(bad_lists(t.path()).len(), 1);
    }

    /// The bad one cannot be put aside: it stays where it is, and nothing is lost.
    #[test]
    fn a_bad_list_stays_until_it_can_be_kept() {
        let t = tempfile::tempdir().unwrap();
        Store::new(t.path()).note(Path::new(DOC), b"one", T0, None);
        std::fs::write(t.path().join("docs/docs.json"), "{\"vers").unwrap();
        let (s, full) = failing(t.path(), std::io::ErrorKind::StorageFull);
        full.store(true, Ordering::SeqCst);
        let two = s.note(Path::new(DOC), b"two", T0 + 1, None);
        assert_eq!((two.n, two.stored), (2, false));
        assert_eq!(std::fs::read(t.path().join("docs/docs.json")).unwrap(), b"{\"vers");
        full.store(false, Ordering::SeqCst);
        let two = s.note(Path::new(DOC), b"two", T0 + 2, None);
        assert_eq!((two.n, two.stored, bad_lists(t.path()).len()), (2, true, 1));
    }

    #[test]
    fn only_three_bad_lists_are_kept() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5u64 {
            Store::new(t.path()).note(Path::new(DOC), format!("{i}").as_bytes(), T0 + i, None);
            std::fs::write(t.path().join("docs/docs.json"), format!("bad {i}")).unwrap();
        }
        assert_eq!(Store::new(t.path()).note(Path::new(DOC), b"5", T0 + 5, None).n, 6);
        let kept: Vec<String> = bad_lists(t.path()).iter().map(|p| std::fs::read_to_string(p).unwrap()).collect();
        assert_eq!(kept, ["bad 2", "bad 3", "bad 4"]);
    }

    #[test]
    fn an_unclaimed_folder_stays_when_pruning() {
        let t = tempfile::tempdir().unwrap();
        let other = Path::new("/Users/x/b.md");
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"one", T0, None);
        s.note(other, b"uno", T0, None);
        std::fs::write(t.path().join("docs/docs.json"), "{\"vers").unwrap();
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"two", T0 + 1, None);
        s.prune(T0 + 2);
        let id = rapp_docs::doc_id("/Users/x/b.md");
        let (at, content) = (t.path().join("docs").join(&id), rapp_docs::rev(b"uno"));
        assert_eq!(std::fs::read(at.join("v").join(&content)).unwrap(), b"uno");
        Store::new(t.path()).prune(T0 + 29 * DAY);
        assert!(at.exists());
        Store::new(t.path()).prune(T0 + 31 * DAY);
        assert!(!at.exists());
        let aside = lost(t.path());
        assert_eq!(aside.len(), 1);
        assert!(aside[0].ends_with(&id));
        assert_eq!(std::fs::read(aside[0].join("v").join(&content)).unwrap(), b"uno");
        // And after as long again it goes for good.
        Store::new(t.path()).prune(T0 + 62 * DAY);
        assert!(lost(t.path()).is_empty());
        assert!(dir_of(t.path()).exists());
    }

    /// Opened again, and nothing had changed: that is enough to be in the list again.
    #[test]
    fn an_unchanged_document_is_claimed_too() {
        let t = tempfile::tempdir().unwrap();
        Store::new(t.path()).note(Path::new(DOC), b"one", T0, None);
        std::fs::write(t.path().join("docs/docs.json"), "{\"vers").unwrap();
        let k = Store::new(t.path()).note(Path::new(DOC), b"one", T0 + 1, None);
        assert_eq!((k.n, k.stored, k.at), (1, true, T0));
        assert_eq!(text(t.path()).lines().count(), 1);
        Store::new(t.path()).prune(T0 + 31 * DAY);
        assert!(dir_of(t.path()).exists() && lost(t.path()).is_empty());
    }

    #[test]
    fn a_list_that_is_gone_moves_the_old_ones_aside() {
        let t = tempfile::tempdir().unwrap();
        let s = Store::new(t.path());
        s.note(Path::new(DOC), b"one", T0, None);
        s.note(Path::new(DOC), b"two", T0 + 1, None);
        std::fs::remove_file(t.path().join("docs/docs.json")).unwrap();
        assert_eq!(s.note(Path::new(DOC), b"three", T0 + 2, None).n, 1);
        assert_eq!(revs(t.path()), [rapp_docs::rev(b"three")]);
        let aside = lost(t.path());
        assert_eq!(aside.len(), 1);
        assert_eq!(aside[0].file_name(), dir_of(t.path()).file_name());
        assert_eq!(std::fs::read(aside[0].join("v").join(rapp_docs::rev(b"one"))).unwrap(), b"one");
        assert_eq!(std::fs::read(aside[0].join("v").join(rapp_docs::rev(b"two"))).unwrap(), b"two");
        s.prune(T0 + 3);
        assert_eq!(lost(t.path()), aside);
    }

    #[test]
    fn lost_goes_first_over_the_cap() {
        let t = tempfile::tempdir().unwrap();
        let mut s = Store::new(t.path());
        s.note(Path::new(DOC), &[b'l'; 400], T0, None);
        std::fs::remove_file(t.path().join("docs/docs.json")).unwrap();
        for i in 0..4u8 {
            s.note(Path::new(DOC), &[b'0' + i; 100], T0 + 1 + i as u64, None);
        }
        s.cap = 100_000;
        s.prune(T0 + 10);
        assert_eq!((lost(t.path()).len(), revs(t.path()).len()), (1, 4));
        s.cap = 450;
        s.prune(T0 + 10);
        assert_eq!((lost(t.path()).len(), revs(t.path()).len()), (0, 4), "that was enough");
        s.cap = 250;
        s.prune(T0 + 10);
        assert_eq!(rapp_docs::log::parse(&text(t.path())).0.iter().map(|r| r.n).collect::<Vec<_>>(), [3, 4]);
    }

    #[cfg(unix)]
    #[test]
    fn only_this_user_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        Store::new(t.path()).note(Path::new(DOC), b"one", T0, None);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let doc = dir_of(t.path());
        for d in [t.path().join("docs"), doc.clone(), doc.join("v")] {
            assert_eq!(mode(&d), 0o700, "{}", d.display());
        }
        for f in [t.path().join("docs/docs.json"), doc.join("log.ndjson"), doc.join("v").join(rapp_docs::rev(b"one"))] {
            assert_eq!(mode(&f), 0o600, "{}", f.display());
        }
    }
}
