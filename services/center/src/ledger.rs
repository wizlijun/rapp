//! A ledger: records by `id`, each given a growing `seq`; the same `id` again replaces the record
//! under a new `seq` (or, for a ledger that keeps the first, is skipped). Kept for good in
//! append-only files, one per month (lines `{"seq":n,"rec":{…}}`, or `{"seq":n,"got":t,"rec":{…}}`
//! when the block stamps when it received them); only `drop_before` deletes whole months.
//! `inputs`, `gather` and `pos` keep their records here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::PathBuf;

use serde_json::{json, Map, Value};

use crate::builtin::open_meta;
use crate::web::new_store;
use crate::{disk, Log};

/// One record that counts: the newest of its `id`.
struct Live {
    seq: u64,
    month: String,
    /// What `since` can pick it by.
    tag: Option<String>,
    /// When the service received it (Unix seconds), for blocks that stamp it.
    got: Option<u64>,
    /// The record, serialized.
    rec: String,
    /// The bytes of its line.
    len: u64,
}

#[derive(Default)]
struct Month {
    /// Records of the month that count.
    count: u64,
    /// Its file's bytes (old lines of replaced records included); in memory, its records' lines.
    bytes: u64,
}

/// A record for `add`: its `id`, its month (`YYYY-MM`), its tag, when it was received (only for
/// blocks that stamp it: it goes in its line and in a wrapped `since`) and the record serialized.
pub(crate) struct Entry {
    pub id: String,
    pub month: String,
    pub tag: Option<String>,
    pub got: Option<u64>,
    pub rec: String,
}

pub(crate) struct Ledger {
    pub(crate) store: String,
    /// The highest `seq` given out.
    last: u64,
    by_id: HashMap<String, Live>,
    /// `seq` → `id`, for the records that count.
    by_seq: BTreeMap<u64, String>,
    months: BTreeMap<String, Month>,
    /// `<data>/<block>`; None in memory mode.
    dir: Option<PathBuf>,
    /// The builtin's name, for log lines and `meta.json`.
    block: &'static str,
    /// The same `id` again is skipped, not taken under a new `seq`.
    keep_first: bool,
}

/// `YYYY-MM`, month 01 to 12.
pub fn is_month(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..].iter().all(u8::is_ascii_digit)
        && matches!(&s[5..], "01" | "02" | "03" | "04" | "05" | "06" | "07" | "08" | "09" | "10" | "11" | "12")
}

/// A record's `id`: a string, not empty.
pub(crate) fn id_of(rec: &Map<String, Value>) -> Option<&str> {
    rec.get("id").and_then(Value::as_str).filter(|i| !i.is_empty())
}

/// `{"seq":n,"rec":{…}}`, with `"got":t` between when there is one.
fn wrapped(seq: u64, got: Option<u64>, rec: &str) -> String {
    match got {
        Some(t) => format!("{{\"seq\":{seq},\"got\":{t},\"rec\":{rec}}}"),
        None => format!("{{\"seq\":{seq},\"rec\":{rec}}}"),
    }
}

fn line(seq: u64, got: Option<u64>, rec: &str) -> String {
    wrapped(seq, got, rec) + "\n"
}

/// `rec` (an object, serialized) with `"seq":seq` as its first key. `rec` must not have a `seq`
/// key of its own (the caller removes a client's before `add`), or the reply would hold two.
fn with_seq(seq: u64, rec: &str) -> String {
    debug_assert!(
        serde_json::from_str::<Map<String, Value>>(rec).map_or(true, |m| !m.contains_key("seq")),
        "a flat record keeps no seq of its own"
    );
    match rec.strip_prefix('{').map(str::trim_start) {
        Some(rest) if rest.starts_with('}') => format!("{{\"seq\":{seq}}}"),
        Some(rest) => format!("{{\"seq\":{seq},{rest}"),
        None => format!("{{\"seq\":{seq}}}"),
    }
}

fn file_of(month: &str) -> String {
    format!("{month}.ndjson")
}

impl Ledger {
    pub(crate) fn new(block: &'static str) -> Ledger {
        Ledger {
            store: new_store(),
            last: 0,
            by_id: HashMap::new(),
            by_seq: BTreeMap::new(),
            months: BTreeMap::new(),
            dir: None,
            block,
            keep_first: false,
        }
    }

    /// A ledger where the same `id` again is skipped: the first record of an `id` is kept for good.
    pub(crate) fn keeping_first(block: &'static str) -> Ledger {
        Ledger { keep_first: true, ..Ledger::new(block) }
    }

    /// Whether the same `id` again is skipped.
    pub(crate) fn keeps_first(&self) -> bool {
        self.keep_first
    }

    /// The highest `seq` given out.
    pub(crate) fn last(&self) -> u64 {
        self.last
    }

    /// Makes `new` the one of `id` unless a newer one is there (with `keep_first`, an older one).
    /// `count_bytes`: its line adds to the month's bytes (not when the bytes are a file's size,
    /// read at start).
    fn insert(&mut self, id: String, new: Live, count_bytes: bool) {
        if let Some(old) = self.by_id.get(&id) {
            let kept = if self.keep_first { old.seq <= new.seq } else { old.seq >= new.seq };
            if kept {
                return;
            }
            self.by_seq.remove(&old.seq);
            let (old_month, old_len) = (old.month.clone(), old.len);
            if let Some(m) = self.months.get_mut(&old_month) {
                m.count = m.count.saturating_sub(1);
                // In memory the replaced record is gone; a file keeps its old line.
                if self.dir.is_none() {
                    m.bytes = m.bytes.saturating_sub(old_len);
                    if m.count == 0 && m.bytes == 0 {
                        self.months.remove(&old_month);
                    }
                }
            }
        }
        let m = self.months.entry(new.month.clone()).or_default();
        m.count += 1;
        if count_bytes {
            m.bytes += new.len;
        }
        self.by_seq.insert(new.seq, id.clone());
        self.by_id.insert(id, new);
    }

    /// Takes back `dir`: `meta.json` for the store and the highest seq a drop removed, then every
    /// month file, the newest line of each `id` counting, tagged by `tag_of`. Lines that cannot be
    /// read are skipped.
    pub(crate) fn open(&mut self, dir: PathBuf, log: &Log, tag_of: fn(&Map<String, Value>) -> Option<String>) {
        let meta = open_meta(&dir, log, self.block);
        self.store = meta["store"].as_str().unwrap_or_default().to_string();
        self.last = meta.get("seq").and_then(Value::as_u64).unwrap_or(0);
        self.dir = Some(dir.clone());
        let mut skipped = 0u64;
        let names: Vec<String> = fs::read_dir(&dir)
            .map(|rd| rd.flatten().filter_map(|e| e.file_name().into_string().ok()).collect())
            .unwrap_or_default();
        for name in names {
            let Some(month) = name.strip_suffix(".ndjson").filter(|m| is_month(m)) else { continue };
            let Ok(mut bytes) = fs::read(dir.join(&name)) else {
                skipped += 1;
                continue;
            };
            // A line cut off by a crash: end it, so the next append starts a line of its own.
            if bytes.last().is_some_and(|b| *b != b'\n') && disk::append(&dir, &name, b"\n").is_ok() {
                bytes.push(b'\n');
            }
            self.months.entry(month.to_string()).or_default().bytes = bytes.len() as u64;
            for l in bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
                let v: Option<Value> = serde_json::from_slice(l).ok();
                let seq = v.as_ref().and_then(|v| v["seq"].as_u64());
                // Any seq read was given out once: the next one is past it.
                self.last = self.last.max(seq.unwrap_or(0));
                match (seq, v.as_ref().and_then(|v| v["rec"].as_object())) {
                    (Some(seq), Some(rec)) if id_of(rec).is_some() => {
                        let rec_s = Value::Object(rec.clone()).to_string();
                        let id = id_of(rec).unwrap_or_default().to_string();
                        let got = v.as_ref().and_then(|v| v["got"].as_u64());
                        let live = Live { seq, month: month.to_string(), tag: tag_of(rec), got, rec: rec_s, len: l.len() as u64 + 1 };
                        self.insert(id, live, false);
                    }
                    _ => skipped += 1,
                }
            }
        }
        if skipped > 0 {
            log.emit("load_skipped", json!({"block": self.block, "lines": skipped}));
        }
    }

    /// Gives each record the next `seq` and keeps it (appended to its month's file first). With
    /// `keep_first`, records whose `id` is known (or came earlier in `recs`) are left out first and
    /// take no `seq`. Ok: the last `seq` given (the highest so far when there are none).
    pub(crate) fn add(&mut self, mut recs: Vec<Entry>) -> std::io::Result<u64> {
        if self.keep_first {
            let mut seen = HashSet::new();
            recs.retain(|e| !self.by_id.contains_key(&e.id) && seen.insert(e.id.clone()));
        }
        let first = self.last + 1;
        let mut lines: BTreeMap<&str, String> = BTreeMap::new();
        for (i, e) in recs.iter().enumerate() {
            lines.entry(&e.month).or_default().push_str(&line(first + i as u64, e.got, &e.rec));
        }
        // Moved on even when a write fails, so no seq is given twice.
        self.last += recs.len() as u64;
        if let Some(dir) = &self.dir {
            for (month, text) in &lines {
                disk::append(dir, &file_of(month), text.as_bytes())?;
            }
            for (month, text) in &lines {
                self.months.entry(month.to_string()).or_default().bytes += text.len() as u64;
            }
        }
        let in_memory = self.dir.is_none();
        for (i, e) in recs.into_iter().enumerate() {
            let seq = first + i as u64;
            let len = line(seq, e.got, &e.rec).len() as u64;
            self.insert(e.id, Live { seq, month: e.month, tag: e.tag, got: e.got, rec: e.rec, len }, in_memory);
        }
        Ok(self.last)
    }

    /// A `since` reply, serialized: up to `limit` records after `after`, only those of `tag` when
    /// there is one. Each is `{"seq":n,"rec":{…}}` (`{"seq":n,"got":t,"rec":{…}}` when it was
    /// stamped), or with `flat` the record with `"seq":n` in it. Its `seq` is the last record's, or
    /// the highest given when there are none.
    pub(crate) fn since(&self, after: u64, limit: u64, tag: Option<&str>, flat: bool) -> String {
        let mut it = self
            .by_seq
            .range(after.saturating_add(1)..)
            .map(|(s, id)| (*s, &self.by_id[id]))
            .filter(|(_, l)| tag.is_none() || l.tag.as_deref() == tag);
        let mut recs = Vec::new();
        let mut seq = self.last;
        for (s, l) in it.by_ref().take(limit as usize) {
            recs.push(if flat { with_seq(s, &l.rec) } else { wrapped(s, l.got, &l.rec) });
            seq = s;
        }
        let more = it.next().is_some();
        format!("{{\"store\":{},\"seq\":{seq},\"more\":{more},\"records\":[{}]}}", json!(self.store), recs.join(","))
    }

    /// Deletes every month before `before` (its file and its records). Ok: how many records went.
    pub(crate) fn drop_before(&mut self, before: &str) -> std::io::Result<u64> {
        let months: Vec<String> = self.months.keys().take_while(|m| m.as_str() < before).cloned().collect();
        if let (Some(dir), false) = (&self.dir, months.is_empty()) {
            // The highest seq may be in what goes: kept, so the next one is still higher.
            let meta = json!({"store": self.store, "seq": self.last});
            disk::write(dir, "meta.json", meta.to_string().as_bytes())?;
        }
        let (mut gone, mut failed) = (BTreeSet::new(), None);
        for m in months {
            if let Some(dir) = &self.dir {
                if let Err(e) = disk::remove(dir, &file_of(&m)) {
                    failed = Some(e);
                    break;
                }
            }
            self.months.remove(&m);
            gone.insert(m);
        }
        let (by_seq, mut dropped) = (&mut self.by_seq, 0);
        self.by_id.retain(|_, l| {
            let keep = !gone.contains(&l.month);
            if !keep {
                by_seq.remove(&l.seq);
                dropped += 1;
            }
            keep
        });
        failed.map_or(Ok(dropped), Err)
    }

    pub(crate) fn months(&self) -> Value {
        let months: Vec<Value> =
            self.months.iter().map(|(m, i)| json!({"month": m, "count": i.count, "bytes": i.bytes})).collect();
        json!({ "months": months })
    }

    /// The bytes of every month.
    pub(crate) fn mem_size(&self) -> u64 {
        self.months.values().map(|m| m.bytes).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, tag: &str) -> Entry {
        let rec = json!({"id": id, "scope": tag}).to_string();
        Entry { id: id.to_string(), month: "2026-12".to_string(), tag: Some(tag.to_string()), got: None, rec }
    }

    fn since(l: &Ledger, after: u64, limit: u64, tag: Option<&str>, flat: bool) -> Value {
        serde_json::from_str(&l.since(after, limit, tag, flat)).unwrap()
    }

    fn scope_of(rec: &Map<String, Value>) -> Option<String> {
        rec.get("scope").and_then(Value::as_str).map(str::to_string)
    }

    #[test]
    fn since_filters_by_tag_and_flat_puts_seq_inside() {
        let mut l = Ledger::new("test");
        assert_eq!(l.add(vec![entry("x1", "a"), entry("x2", "b"), entry("x3", "a")]).unwrap(), 3);
        let all = since(&l, 0, 10, Some("a"), true);
        assert_eq!(all["records"], json!([{"seq": 1, "id": "x1", "scope": "a"}, {"seq": 3, "id": "x3", "scope": "a"}]));
        assert_eq!((all["seq"].as_u64(), all["more"].as_bool()), (Some(3), Some(false)));
        assert_eq!(all["store"].as_str().map(str::len), Some(16));
        let page = since(&l, 0, 1, Some("a"), true);
        assert_eq!(page["records"], json!([{"seq": 1, "id": "x1", "scope": "a"}]));
        assert_eq!((page["seq"].as_u64(), page["more"].as_bool()), (Some(1), Some(true)));
        // Nothing of the tag after: the highest seq given.
        let none = since(&l, 3, 10, Some("b"), true);
        assert_eq!((none["records"].clone(), none["seq"].as_u64(), none["more"].as_bool()), (json!([]), Some(3), Some(false)));
        // Not flat, no tag: every record wrapped as inputs gives it.
        let wrapped = since(&l, 1, 10, None, false);
        assert_eq!(wrapped["records"], json!([{"seq": 2, "rec": {"id": "x2", "scope": "b"}}, {"seq": 3, "rec": {"id": "x3", "scope": "a"}}]));
    }

    #[test]
    fn open_takes_tags_from_tag_of() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("test");
        let mut l = Ledger::new("test");
        l.open(dir.clone(), &Log::new(|_| {}), scope_of);
        l.add(vec![entry("x1", "a"), entry("x2", "b")]).unwrap();
        let mut m = Ledger::new("test");
        m.open(dir, &Log::new(|_| {}), scope_of);
        assert_eq!(m.store, l.store);
        assert_eq!(since(&m, 0, 10, Some("b"), true)["records"], json!([{"seq": 2, "id": "x2", "scope": "b"}]));
        assert_eq!(m.mem_size(), l.mem_size());
    }
}
