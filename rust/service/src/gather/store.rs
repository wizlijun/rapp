//! `gather` on this device (project canvas spec §5–§6): `<local>/gather/` holds what has not reached the center
//! service yet (`pending.ndjson`, in the order it came), what the center service refused (`refused.ndjson`, plan
//! P8), and what was pulled from it (`cache.ndjson`, each record with the `seq` the center service gave it, and
//! `meta.json`: `{"store","seq","at"}`). Storage only: the pusher and puller sit on top of it.

use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const PENDING: &str = "pending.ndjson";
pub const REFUSED: &str = "refused.ndjson";
pub const CACHE: &str = "cache.ndjson";
pub const META: &str = "meta.json";
/// `open` rewrites `cache.ndjson` once its replaced (or unreadable) lines are more than this and more than the
/// records still in it.
const REWRITE_AFTER: usize = 1000;

type Rec = Map<String, Value>;

pub struct Store {
    dir: PathBuf,
    pending: Vec<Rec>,
    /// The newest pulled record of each `id`, by `seq`.
    cache: HashMap<String, Rec>,
    meta: Meta,
}

/// `meta.json`: the center service's store the cache came from, how far it was pulled, and when.
#[derive(Default)]
struct Meta {
    store: Option<String>,
    seq: u64,
    at: Option<u64>,
}

fn id_of(r: &Rec) -> Option<&str> {
    r.get("id").and_then(Value::as_str)
}

fn seq_of(r: &Rec) -> u64 {
    r.get("seq").and_then(Value::as_u64).unwrap_or(0)
}

/// Keeps `r` unless the cache has its `id` under a higher `seq`; one without an `id` is dropped.
fn insert(cache: &mut HashMap<String, Rec>, r: Rec) {
    let Some(id) = id_of(&r) else { return };
    if cache.get(id).is_none_or(|old| seq_of(old) <= seq_of(&r)) {
        cache.insert(id.to_string(), r);
    }
}

fn ndjson(recs: &[Rec]) -> String {
    recs.iter().map(|r| Value::Object(r.clone()).to_string() + "\n").collect()
}

/// The records of `<dir>/<name>` and how many lines it has. A line cut off by a crash (or any line that is not a
/// JSON object) is passed over; a file not ending its last line gets its end, so the next append starts a line of
/// its own.
fn load(dir: &Path, name: &str) -> (Vec<Rec>, usize) {
    let Ok(mut bytes) = fs::read(dir.join(name)) else { return (Vec::new(), 0) };
    if bytes.last().is_some_and(|b| *b != b'\n') && append(dir, name, b"\n").is_ok() {
        bytes.push(b'\n');
    }
    let lines: Vec<&[u8]> = bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()).collect();
    let recs = lines.iter().filter_map(|l| serde_json::from_slice::<Rec>(l).ok()).collect();
    (recs, lines.len())
}

/// Appends `bytes` to `<dir>/<name>` (0600 when new) in one write, on disk before it returns. A file whose last line is
/// cut (a write that failed halfway) gets its end first, so `bytes` start a line of their own; a write that fails is
/// cut back off where it can be.
fn append(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut opts = fs::OpenOptions::new();
    opts.create(true).read(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    let mut f = opts.open(dir.join(name))?;
    let len = f.metadata()?.len();
    let mut last = 0u8;
    if len > 0 {
        f.seek(SeekFrom::Start(len - 1))?;
        f.read_exact(std::slice::from_mut(&mut last))?;
    }
    let mut out = Vec::with_capacity(bytes.len() + 1);
    if len > 0 && last != b'\n' {
        out.push(b'\n');
    }
    out.extend_from_slice(bytes);
    if let Err(e) = f.write_all(&out).and_then(|()| f.sync_data()) {
        let _ = f.set_len(len);
        return Err(e);
    }
    Ok(())
}

/// Replaces `<dir>/<name>` whole (0600, through a temp file and a rename).
fn rewrite(dir: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    rapp_net::config::write_private(&dir.join(name), bytes).map_err(io::Error::other)
}

fn read_meta(dir: &Path) -> Meta {
    let v: Value = fs::read(dir.join(META)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Meta {
        store: v["store"].as_str().map(str::to_string),
        seq: v["seq"].as_u64().unwrap_or(0),
        at: v["at"].as_u64(),
    }
}

impl Store {
    /// `dir` is `<local>/gather`, made (private) when it is not there. What cannot be read counts as empty.
    pub fn open(dir: PathBuf) -> Store {
        let _ = fs::create_dir_all(&dir).and_then(|_| rapp_net::private::dir(&dir));
        let (pending, _) = load(&dir, PENDING);
        let (pulled, lines) = load(&dir, CACHE);
        let mut cache = HashMap::new();
        for r in pulled {
            insert(&mut cache, r);
        }
        let meta = read_meta(&dir);
        let s = Store { dir, pending, cache, meta };
        let stale = lines.saturating_sub(s.cache.len());
        if stale > REWRITE_AFTER && stale > s.cache.len() {
            let _ = rewrite(&s.dir, CACHE, ndjson(&s.cached()).as_bytes());
        }
        s
    }

    /// Adds `recs` to the end of `pending.ndjson`; returns once they are on disk.
    pub fn hold(&mut self, recs: Vec<Rec>) -> io::Result<()> {
        append(&self.dir, PENDING, ndjson(&recs).as_bytes())?;
        self.pending.extend(recs);
        Ok(())
    }

    /// Whether a record of an id is held or was pulled.
    pub fn taken(&self) -> impl Fn(&str) -> bool + '_ {
        let held: HashSet<&str> = self.pending.iter().filter_map(id_of).collect();
        move |id| held.contains(id) || self.cache.contains_key(id)
    }

    /// What has not reached the center service, in the order it came.
    pub fn pending(&self) -> Vec<Rec> {
        self.pending.clone()
    }

    /// The first `n` pending records reached the center service: `pending.ndjson` is rewritten without them.
    pub fn sent(&mut self, n: usize) -> io::Result<()> {
        let n = n.min(self.pending.len());
        rewrite(&self.dir, PENDING, ndjson(&self.pending[n..]).as_bytes())?;
        self.pending.drain(..n);
        Ok(())
    }

    /// The center service refused the first `n` pending records (plan P8): they move to `refused.ndjson`.
    /// Added there before they leave `pending.ndjson`, so a crash in between loses none.
    pub fn refuse(&mut self, n: usize) -> io::Result<()> {
        let n = n.min(self.pending.len());
        append(&self.dir, REFUSED, ndjson(&self.pending[..n]).as_bytes())?;
        self.sent(n)
    }

    /// One `since` reply from the center service `store`: its `records` (each with its `seq`) and `seq`. From another
    /// store than the cache's, the cache is emptied first, so two services' `seq`s are never mixed.
    pub fn take_page(&mut self, store: &str, records: Vec<Rec>, seq: u64, now: u64) -> io::Result<()> {
        if self.meta.store.as_deref() != Some(store) {
            rewrite(&self.dir, CACHE, b"")?;
            self.cache.clear();
            self.meta = Meta::default();
        }
        let records: Vec<Rec> = records.into_iter().filter(|r| id_of(r).is_some()).collect();
        append(&self.dir, CACHE, ndjson(&records).as_bytes())?;
        for r in records {
            insert(&mut self.cache, r);
        }
        let meta = json!({"store": store, "seq": seq, "at": now});
        rewrite(&self.dir, META, meta.to_string().as_bytes())?;
        self.meta = Meta { store: Some(store.to_string()), seq, at: Some(now) };
        Ok(())
    }

    /// The center service's store the cache is from, and the `seq` it was pulled to.
    pub fn cursor(&self) -> (Option<String>, u64) {
        (self.meta.store.clone(), self.meta.seq)
    }

    /// When the last pull succeeded.
    pub fn synced_at(&self) -> Option<u64> {
        self.meta.at
    }

    /// The newest record of each `id`: the pulled ones by `seq`, then the pending ones (newer than a pulled one of
    /// the same `id`, and the later of two pending ones wins), only those of `scope` when there is one.
    pub fn records(&self, scope: Option<&str>) -> Vec<Rec> {
        let last: HashMap<&str, usize> = self.pending.iter().enumerate().filter_map(|(i, r)| Some((id_of(r)?, i))).collect();
        let pending = self.pending.iter().enumerate().filter(|(i, r)| id_of(r).is_none_or(|id| last[id] == *i)).map(|(_, r)| r);
        let cached = self.cached().into_iter().filter(|r| id_of(r).is_some_and(|id| !last.contains_key(id)));
        let in_scope = |r: &Rec| scope.is_none_or(|s| r.get("scope").and_then(Value::as_str) == Some(s));
        cached.chain(pending.cloned()).filter(in_scope).collect()
    }

    /// The pulled records, by `seq`.
    fn cached(&self) -> Vec<Rec> {
        let mut out: Vec<Rec> = self.cache.values().cloned().collect();
        out.sort_by(|a, b| seq_of(a).cmp(&seq_of(b)).then_with(|| id_of(a).cmp(&id_of(b))));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rec(id: &str, scope: &str, title: &str) -> Map<String, Value> {
        json!({"id": id, "at": 1, "scope": scope, "layer": "personal", "by": {"device": "d", "who": "person"}, "kind": "note", "title": title})
            .as_object()
            .unwrap()
            .clone()
    }

    fn pulled(id: &str, title: &str, seq: u64) -> Map<String, Value> {
        let mut r = rec(id, "p", title);
        r.insert("seq".into(), json!(seq));
        r
    }

    fn ids(recs: &[Map<String, Value>]) -> Vec<String> {
        recs.iter().map(|r| r["id"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn hold_survives_reopen() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gather");
        let mut s = Store::open(dir.clone());
        s.hold(vec![rec("a", "p", "A"), rec("b", "p", "B")]).unwrap();
        let s = Store::open(dir.clone());
        assert_eq!(ids(&s.pending()), ["a", "b"]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!((mode(&dir), mode(&dir.join(PENDING))), (0o700, 0o600));
        }
    }

    #[test]
    fn sent_removes_the_first_n() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(d.path().join("gather"));
        s.hold(vec![rec("a", "p", "A"), rec("b", "p", "B")]).unwrap();
        s.hold(vec![rec("c", "p", "C")]).unwrap();
        s.sent(2).unwrap();
        assert_eq!(ids(&s.pending()), ["c"]);
        assert_eq!(ids(&Store::open(d.path().join("gather")).pending()), ["c"]);
        s.sent(5).unwrap();
        assert!(Store::open(d.path().join("gather")).pending().is_empty());
    }

    #[test]
    fn refuse_moves_to_refused_file() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gather");
        let mut s = Store::open(dir.clone());
        s.hold(vec![rec("a", "p", "A"), rec("b", "p", "B"), rec("c", "p", "C")]).unwrap();
        s.refuse(2).unwrap();
        assert_eq!(ids(&s.pending()), ["c"]);
        assert_eq!(ids(&Store::open(dir.clone()).pending()), ["c"]);
        let refused: Vec<Map<String, Value>> = fs::read_to_string(dir.join(REFUSED))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(ids(&refused), ["a", "b"]);
    }

    #[test]
    fn newest_per_id_wins() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(d.path().join("gather"));
        s.take_page("s1", vec![pulled("a", "old", 1), pulled("b", "B", 2)], 2, 100).unwrap();
        s.take_page("s1", vec![pulled("a", "new", 3)], 3, 101).unwrap();
        for s in [s, Store::open(d.path().join("gather"))] {
            let got = s.records(None);
            assert_eq!(ids(&got), ["b", "a"]);
            assert_eq!(got[1]["title"], "new");
            assert_eq!(s.cursor(), (Some("s1".to_string()), 3));
            assert_eq!(s.synced_at(), Some(101));
        }
    }

    #[test]
    fn pending_overrides_cache() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(d.path().join("gather"));
        s.take_page("s1", vec![pulled("a", "pulled", 1), pulled("b", "B", 2)], 2, 100).unwrap();
        s.hold(vec![rec("a", "p", "mine"), rec("c", "q", "C")]).unwrap();
        let got = s.records(None);
        assert_eq!(ids(&got), ["b", "a", "c"]);
        assert_eq!(got[1]["title"], "mine");
        assert_eq!(ids(&s.records(Some("q"))), ["c"]);
        assert_eq!(ids(&s.records(Some("p"))), ["b", "a"]);
    }

    #[test]
    fn new_store_resets_the_cache() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(d.path().join("gather"));
        assert_eq!((s.cursor(), s.synced_at()), ((None, 0), None));
        s.take_page("s1", vec![pulled("a", "A", 1), pulled("b", "B", 2), pulled("c", "C", 3)], 3, 100).unwrap();
        s.take_page("s2", vec![pulled("x", "X", 1)], 1, 200).unwrap();
        for s in [s, Store::open(d.path().join("gather"))] {
            assert_eq!(ids(&s.records(None)), ["x"]);
            assert_eq!(s.cursor(), (Some("s2".to_string()), 1));
            assert_eq!(s.synced_at(), Some(200));
        }
    }

    #[test]
    fn a_cut_last_line_is_skipped() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gather");
        let mut s = Store::open(dir.clone());
        s.take_page("s1", vec![pulled("a", "A", 1), pulled("b", "B", 2)], 2, 100).unwrap();
        s.hold(vec![rec("p1", "p", "P1")]).unwrap();
        for f in [CACHE, PENDING] {
            let mut o = fs::OpenOptions::new().append(true).open(dir.join(f)).unwrap();
            o.write_all(br#"{"id":"cut","sc"#).unwrap();
        }
        let mut s = Store::open(dir.clone());
        assert_eq!(ids(&s.records(None)), ["a", "b", "p1"]);
        // What comes next starts a line of its own.
        s.hold(vec![rec("p2", "p", "P2")]).unwrap();
        s.take_page("s1", vec![pulled("c", "C", 3)], 3, 101).unwrap();
        assert_eq!(ids(&Store::open(dir).records(None)), ["a", "b", "c", "p1", "p2"]);
    }

    /// A write that failed halfway in this run (after `open` mended the files) leaves a cut line: what comes next
    /// starts a line of its own, not glued onto it.
    #[test]
    fn a_cut_line_left_in_this_run_is_not_glued_onto() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gather");
        let mut s = Store::open(dir.clone());
        s.hold(vec![rec("a", "p", "A")]).unwrap();
        s.take_page("s1", vec![pulled("c1", "C1", 1)], 1, 100).unwrap();
        for f in [CACHE, PENDING] {
            let mut o = fs::OpenOptions::new().append(true).open(dir.join(f)).unwrap();
            o.write_all(br#"{"id":"cut","sc"#).unwrap();
        }
        s.hold(vec![rec("b", "p", "B")]).unwrap();
        s.take_page("s1", vec![pulled("c2", "C2", 2)], 2, 101).unwrap();
        assert_eq!(ids(&Store::open(dir).records(None)), ["c1", "c2", "a", "b"]);
    }

    #[test]
    fn many_replaced_lines_are_rewritten_on_open() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("gather");
        let mut s = Store::open(dir.clone());
        let page: Vec<_> = (1..=1200).map(|i| pulled("a", &i.to_string(), i)).collect();
        s.take_page("s1", page, 1200, 100).unwrap();
        let s = Store::open(dir.clone());
        assert_eq!(fs::read_to_string(dir.join(CACHE)).unwrap().lines().count(), 1);
        assert_eq!(s.records(None)[0]["title"], "1200");
        assert_eq!(s.cursor(), (Some("s1".to_string()), 1200));
    }
}
