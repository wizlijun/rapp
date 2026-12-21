//! The versions of the documents that were open for watching (live documents spec §5.3), in `<home>/docs/`:
//!
//! ```text
//! docs.json               {"version":1,"epoch":"e_…","docs":{"d_…":{"path":"…"}}}
//! d_…/log.ndjson          a line for each version
//! d_…/v/<rev>             the content of one, the same only once
//! ```
//!
//! Nothing is made before the first version. What cannot be kept is still counted, in memory: an update is told of all the
//! same. Every call here blocks.

use rapp_docs::log::{How, Row};
use rapp_docs::{doc_id, prune};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The most all contents may take.
const CAP: u64 = 500 * 1024 * 1024;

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
}

/// Why versions are not kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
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
    docs: BTreeMap<String, Entry>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct Entry {
    path: String,
}

impl Index {
    fn new() -> Index {
        Index { version: 1, epoch: format!("e_{}", rapp_net::crypto::random_hex(4)), docs: BTreeMap::new() }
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
}

impl Store {
    /// Touches nothing.
    pub fn new(home: &Path) -> Store {
        Store::with(home, Arc::new(to_disk))
    }

    fn with(home: &Path, write: Write) -> Store {
        Store { dir: home.join("docs"), write, inner: Mutex::default(), trouble: Mutex::default() }
    }

    /// The document at `path` was seen to be `bytes`: a new version, unless that is what it was. `unseen_ms`: nobody was
    /// looking until now, and this is when the file itself says it last changed.
    pub fn note(&self, path: &Path, bytes: &[u8], now_ms: u64, unseen_ms: Option<u64>) -> Kept {
        // Opening the document is no change of it.
        let came_ms = unseen_ms.map_or(now_ms, |c| c.min(now_ms));
        let path = path.to_string_lossy();
        let (doc, rev) = (doc_id(&path), rapp_docs::rev(bytes));
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        let read = self.open(inner);
        let epoch = inner.index.as_ref().expect("opened").epoch.clone();
        if !inner.docs.contains_key(&doc) {
            let known = inner.index.as_ref().is_some_and(|i| i.docs.contains_key(&doc));
            if !known && read.is_ok() {
                // Left by a store whose list is gone: not this one's.
                let _ = std::fs::remove_dir_all(self.dir.join(&doc));
            }
            match self.load(&doc) {
                Ok(d) => drop(inner.docs.insert(doc.clone(), d)),
                // As if there were none, and the log is not touched as long as it cannot be read.
                Err(e) => {
                    *self.trouble.lock().unwrap() = Some(trouble_of(&e));
                    return Kept { doc, epoch, n: 1, rev, at: came_ms, stored: false };
                }
            }
        }
        let d = inner.docs.get_mut(&doc).expect("loaded");
        let same = d.last.as_ref().filter(|l| l.rev == rev);
        let row = match same {
            Some(l) => l.clone(),
            None => Row {
                n: d.last.as_ref().map_or(0, |l| l.n) + 1,
                rev,
                prev: d.last.as_ref().map(|l| l.rev.clone()),
                at: came_ms,
                how: How::External,
                by: None,
                mid: None,
                bytes: bytes.len() as u64,
            },
        };
        let stored = if d.rows.last().is_some_and(|l| l.n == row.n) {
            true
        } else {
            let kept = read.and_then(|()| self.keep(inner, &doc, &path, &row, bytes));
            *self.trouble.lock().unwrap() = kept.as_ref().err().map(trouble_of);
            kept.is_ok()
        };
        let (n, rev, at) = (row.n, row.rev.clone(), row.at);
        inner.docs.get_mut(&doc).expect("loaded").last = Some(row);
        Kept { doc, epoch, n, rev, at, stored }
    }

    /// Drops the versions that are not to stay (`rapp_docs::prune`). What cannot be done now is done the next time.
    pub fn prune(&self, now_ms: u64) {
        let mut guard = self.inner.lock().unwrap();
        let inner = &mut *guard;
        // Nothing was ever kept: nothing is made for this.
        if !self.dir.join("docs.json").exists() || self.open(inner).is_err() {
            return;
        }
        let ids: Vec<String> = inner.index.as_ref().expect("opened").docs.keys().cloned().collect();
        // What a store whose list is gone left behind would never be counted.
        for f in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if f.file_name().to_str().is_some_and(|n| n.starts_with("d_") && !ids.iter().any(|i| i == n)) {
                let _ = std::fs::remove_dir_all(f.path());
            }
        }
        let mut stay: Vec<(String, Vec<Row>)> = vec![];
        for id in &ids {
            if !inner.docs.contains_key(id) {
                let Ok(d) = self.load(id) else { continue };
                inner.docs.insert(id.clone(), d);
            }
            let rows = &inner.docs[id].rows;
            let keep = prune::keep(rows, now_ms);
            stay.push((id.clone(), rows.iter().filter(|r| keep.binary_search(&r.n).is_ok()).cloned().collect()));
        }
        let over = prune::over(&stay, CAP);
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

    /// Why the last version was not kept; None once one is again.
    pub fn trouble(&self) -> Option<Trouble> {
        *self.trouble.lock().unwrap()
    }

    /// Makes `inner.index` the one on the disk, or a new one when there is none (any more). `Err`: it cannot be read;
    /// there is one in memory all the same.
    fn open(&self, inner: &mut Inner) -> std::io::Result<()> {
        let at = self.dir.join("docs.json");
        let read = match std::fs::metadata(&at) {
            Ok(_) if inner.on_disk => return Ok(()),
            Ok(_) => std::fs::read(&at),
            Err(e) => Err(e),
        };
        match read {
            Ok(b) => {
                inner.docs.clear();
                // One that makes no sense is replaced: the store is made anew.
                inner.index = Some(serde_json::from_slice(&b).unwrap_or_else(|_| Index::new()));
                inner.on_disk = true;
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
        let index = inner.index.as_mut().expect("opened");
        let at = self.dir.join(doc);
        for d in [&self.dir, &at, &at.join("v")] {
            private_dir(d)?;
        }
        if !inner.on_disk || !index.docs.contains_key(doc) {
            let mut next = index.clone();
            next.docs.insert(doc.into(), Entry { path: path.into() });
            (self.write)(&self.dir.join("docs.json"), &serde_json::to_vec(&next)?, false)?;
            (*index, inner.on_disk) = (next, true);
        }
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
mod tests {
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
    fn failing(home: &Path, kind: std::io::ErrorKind) -> (Store, Arc<AtomicBool>) {
        let full = Arc::new(AtomicBool::new(false));
        let up = full.clone();
        let write: Write = Arc::new(move |p, b, add| if up.load(Ordering::SeqCst) { Err(kind.into()) } else { to_disk(p, b, add) });
        (Store::with(home, write), full)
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
