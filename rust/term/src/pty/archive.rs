//! `archive/`: the records of ended terminals past the newest 5000 (term-archive spec §2). One file `<key>.jsonl.gz` each,
//! gzip of a first line `{"archive":1,"snap":<snapshot>}` and then the timeline as it was, byte for byte. A file is written
//! once, under another name, and renamed into place: one that is there is whole.

use super::hist;
use super::saved::{self, private_dir, Loaded, Snapshot};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use serde_json::{json, Value};
use std::io::{BufRead as _, Read as _, Write as _};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How big the archive may grow; past that the oldest in it go (spec §2.3).
pub const MAX_BYTES: u64 = 2 << 30;
/// How much of a timeline is read back: one is at most [`hist::MAX_LOG`], and a resume and an end may follow that.
const MAX_TIMELINE: u64 = hist::MAX_LOG + (4 << 20);
/// The longest first line there is: a snapshot is at most 64 KB.
const MAX_HEAD: u64 = 128 << 10;
/// What the first line says it is.
const VERSION: u64 = 1;

pub fn dir(term_dir: &Path) -> PathBuf {
    term_dir.join("archive")
}

pub fn path(term_dir: &Path, key: &str) -> PathBuf {
    dir(term_dir).join(format!("{key}.jsonl.gz"))
}

/// Whether `key` is in the archive.
pub fn has(term_dir: &Path, key: &str) -> bool {
    saved::key_ok(key) && path(term_dir, key).is_file()
}

fn bad_key() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidInput, "bad key")
}

/// Packs the record `s`, its snapshot and its timeline, into the archive, as far as the disk; the size of the file. Nothing
/// is deleted here: what was packed is still where it was.
pub fn put(term_dir: &Path, s: &Snapshot) -> std::io::Result<u64> {
    if !saved::key_ok(&s.key) {
        return Err(bad_key());
    }
    let d = dir(term_dir);
    private_dir(&d)?;
    let tmp = d.join(format!(".{}.{}.tmp", s.key, std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    let packed = (|| {
        let mut z = GzEncoder::new(new_private(&tmp)?, Compression::default());
        let snap = Snapshot { archived: false, ..s.clone() };
        serde_json::to_writer(&mut z, &json!({ "archive": VERSION, "snap": snap }))?;
        z.write_all(b"\n")?;
        match hist::open_plain(std::fs::OpenOptions::new().read(true), &hist::path(term_dir, &s.key)) {
            Ok(mut t) => {
                std::io::copy(&mut t, &mut z)?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let f = z.finish()?;
        f.sync_all()?;
        let size = f.metadata()?.len();
        drop(f);
        #[cfg(windows)]
        rapp_net::private::file(&tmp)?;
        Ok(size)
    })();
    match packed {
        Ok(size) => saved::put(&tmp, &path(term_dir, &s.key)).map(|()| size),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// Makes the file `p` to write, 0600 (a private ACL on Windows once written); one that is there is an error.
fn new_private(p: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(p)
}

/// The snapshot in the first line `line` of the archive of `key`, marked as [`archived`](Snapshot::archived).
fn snap_of(line: &[u8], key: &str) -> Option<Snapshot> {
    let v: Value = serde_json::from_slice(line).ok()?;
    if v["archive"].as_u64() != Some(VERSION) {
        return None;
    }
    let s: Snapshot = serde_json::from_value(v["snap"].clone()).ok()?;
    (s.key == key).then_some(Snapshot { archived: true, ..s })
}

/// Whether reading failed for what is in the file, not for the disk: then it never will be read.
fn spoilt(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{InvalidData, InvalidInput, UnexpectedEof};
    matches!(e.kind(), InvalidData | InvalidInput | UnexpectedEof)
}

fn open(term_dir: &Path, key: &str) -> std::io::Result<std::io::BufReader<GzDecoder<std::fs::File>>> {
    if !saved::key_ok(key) {
        return Err(std::io::Error::from(std::io::ErrorKind::NotFound));
    }
    let f = hist::open_plain(std::fs::OpenOptions::new().read(true), &path(term_dir, key))?;
    Ok(std::io::BufReader::new(GzDecoder::new(f)))
}

/// The snapshot of `key` in the archive, as [`saved::load`] tells it: only the first line is unpacked.
pub fn head(term_dir: &Path, key: &str) -> Loaded {
    let r = match open(term_dir, key) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Loaded::Missing,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => return Loaded::Bad,
        Err(_) => return Loaded::Unreadable,
    };
    let mut line = Vec::new();
    match r.take(MAX_HEAD).read_until(b'\n', &mut line) {
        Ok(_) => {}
        Err(e) if spoilt(&e) => return Loaded::Bad,
        Err(_) => return Loaded::Unreadable,
    }
    match snap_of(line.strip_suffix(b"\n").unwrap_or(&line), key) {
        Some(s) => Loaded::Snap(Box::new(s)),
        None => Loaded::Bad,
    }
}

/// The record of `key` in the archive: its snapshot, and its timeline as it was, at most so much of it. A file that is no
/// archive of `key` is an `InvalidData` error.
pub fn read(term_dir: &Path, key: &str) -> std::io::Result<(Snapshot, Vec<u8>)> {
    let mut r = open(term_dir, key)?;
    let mut line = Vec::new();
    r.by_ref().take(MAX_HEAD).read_until(b'\n', &mut line)?;
    let not_one = || std::io::Error::new(std::io::ErrorKind::InvalidData, "not an archive of this key");
    let snap = snap_of(line.strip_suffix(b"\n").ok_or_else(not_one)?, key).ok_or_else(not_one)?;
    let mut timeline = Vec::new();
    r.take(MAX_TIMELINE).read_to_end(&mut timeline)?;
    Ok((snap, timeline))
}

/// Takes the record of `key` out of the archive and puts it back where it was, timeline first: as if it had never been in it.
/// Its snapshot. Not when it has a snapshot or a timeline there already: `AlreadyExists`.
pub fn take(term_dir: &Path, key: &str) -> std::io::Result<Snapshot> {
    let (snap, timeline) = read(term_dir, key)?;
    let line = hist::path(term_dir, key);
    let there = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_file() || m.len() > 0);
    if saved::path(term_dir, key).exists() || there(&line) {
        return Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists));
    }
    if !timeline.is_empty() {
        let d = line.parent().unwrap_or(term_dir);
        private_dir(d)?;
        let tmp = d.join(format!(".{key}.{}.tmp", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let written = new_private(&tmp).and_then(|mut f| {
            f.write_all(&timeline)?;
            f.sync_all()
        });
        #[cfg(windows)]
        let written = written.and_then(|()| rapp_net::private::file(&tmp));
        if let Err(e) = written {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        saved::put(&tmp, &line)?;
    }
    let snap = Snapshot { archived: false, ..snap };
    saved::write(term_dir, &snap)?;
    // Were it left, the snapshot would count before it: it goes the next time this one is archived.
    let _ = std::fs::remove_file(path(term_dir, key));
    Ok(snap)
}

/// Deletes the archive of `key`; whether there was one. An error: it is there still, for all that is known.
pub fn remove(term_dir: &Path, key: &str) -> std::io::Result<bool> {
    if !saved::key_ok(key) {
        return Ok(false);
    }
    match std::fs::remove_file(path(term_dir, key)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        r => r.map(|()| true),
    }
}

/// One file of the archive.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub key: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// Its inode (0 on Windows): with the time and size, what tells whether it is another file.
    pub ino: u64,
}

/// The files of the archive, in no order; none when there is no archive. What is left of a write that never finished, an
/// hour later, is deleted.
pub fn list(term_dir: &Path) -> std::io::Result<Vec<Entry>> {
    let entries = match std::fs::read_dir(dir(term_dir)) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut out = Vec::new();
    for e in entries {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        if name.starts_with('.') {
            if m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a.as_secs() > 3600) {
                let _ = std::fs::remove_file(e.path());
            }
            continue;
        }
        let Some(key) = name.strip_suffix(".jsonl.gz").filter(|k| saved::key_ok(k)) else { continue };
        if !m.is_file() {
            continue;
        }
        #[cfg(unix)]
        let ino = std::os::unix::fs::MetadataExt::ino(&m);
        #[cfg(not(unix))]
        let ino = 0;
        out.push(Entry { key: key.to_string(), size: m.len(), modified: m.modified().ok(), ino });
    }
    Ok(out)
}

/// How many are in the archive, and how many bytes they take.
pub fn tally(entries: &[Entry]) -> (usize, u64) {
    (entries.len(), entries.iter().map(|e| e.size).sum())
}

/// Deletes the oldest in the archive (the first archived) until it takes no more than `max` bytes; how many went.
pub fn trim(term_dir: &Path, max: u64) -> std::io::Result<usize> {
    let mut all = list(term_dir)?;
    let mut total = tally(&all).1;
    if total <= max {
        return Ok(0);
    }
    all.sort_by(|a, b| (a.modified, &a.key).cmp(&(b.modified, &b.key)));
    let mut gone = 0;
    for e in all {
        if total <= max {
            break;
        }
        if remove(term_dir, &e.key)? {
            gone += 1;
        }
        total -= e.size;
    }
    Ok(gone)
}

#[cfg(test)]
mod tests {
    use super::super::saved::End;
    use super::*;
    use std::time::Duration;

    fn k(n: u64) -> String {
        format!("{n:016x}")
    }

    fn snap(n: u64) -> Snapshot {
        let end = End { how: "ended".into(), at: 1000 + n, ..Default::default() };
        Snapshot { v: 1, key: k(n), name: format!("t{n}"), started: n, saved: 1000 + n, end: Some(end), ..Default::default() }
    }

    fn timeline(d: &Path, n: u64, text: &str) {
        std::fs::create_dir_all(d.join("hist")).unwrap();
        std::fs::write(hist::path(d, &k(n)), text).unwrap();
    }

    #[test]
    fn what_goes_in_comes_out_as_it_was() {
        let d = tempfile::tempdir().unwrap();
        let text = format!("{{\"t\":\"open\",\"at\":1}}\n{}\n{{\"t\":\"end\"", "{\"t\":\"in\",\"at\":2,\"text\":\"x\"}\n".repeat(500));
        timeline(d.path(), 1, &text);
        let size = put(d.path(), &snap(1)).unwrap();
        assert!(size > 0 && size < text.len() as u64 / 5, "{size}");
        assert_eq!(std::fs::metadata(path(d.path(), &k(1))).unwrap().len(), size);
        let want = Snapshot { archived: true, ..snap(1) };
        assert_eq!(head(d.path(), &k(1)), Loaded::Snap(Box::new(want.clone())));
        assert_eq!(read(d.path(), &k(1)).unwrap(), (want, text.into_bytes()));
        // Still where it was.
        assert!(hist::path(d.path(), &k(1)).exists());
        assert!(has(d.path(), &k(1)) && !has(d.path(), &k(2)) && !has(d.path(), "../x"));
    }

    #[test]
    fn one_without_a_timeline_has_none() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &snap(1)).unwrap();
        assert_eq!(read(d.path(), &k(1)).unwrap().1, b"");
    }

    #[cfg(unix)]
    #[test]
    fn it_is_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &snap(1)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir(d.path())), mode(&path(d.path(), &k(1)))), (0o700, 0o600));
    }

    #[test]
    fn another_file_is_none() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &snap(1)).unwrap();
        std::fs::copy(path(d.path(), &k(1)), path(d.path(), &k(2))).unwrap();
        assert_eq!(head(d.path(), &k(2)), Loaded::Bad, "another key's");
        assert_eq!(read(d.path(), &k(2)).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
        std::fs::write(path(d.path(), &k(3)), b"not gzip at all").unwrap();
        assert_eq!(head(d.path(), &k(3)), Loaded::Bad, "no gzip");
        let mut z = GzEncoder::new(Vec::new(), Compression::default());
        z.write_all(b"{\"snap\":{}}\n").unwrap();
        std::fs::write(path(d.path(), &k(4)), z.finish().unwrap()).unwrap();
        assert_eq!(head(d.path(), &k(4)), Loaded::Bad, "no version");
        assert_eq!(head(d.path(), &k(5)), Loaded::Missing);
        assert_eq!(head(d.path(), "../x"), Loaded::Missing);
    }

    #[test]
    fn a_record_taken_out_is_where_it_was() {
        let d = tempfile::tempdir().unwrap();
        timeline(d.path(), 1, "{\"t\":\"open\",\"at\":1}\n");
        put(d.path(), &snap(1)).unwrap();
        hist::remove(d.path(), &k(1)).unwrap();
        assert_eq!(take(d.path(), &k(1)).unwrap(), snap(1));
        assert_eq!(saved::read(d.path(), &k(1)), Some(snap(1)));
        assert_eq!(std::fs::read_to_string(hist::path(d.path(), &k(1))).unwrap(), "{\"t\":\"open\",\"at\":1}\n");
        assert!(!has(d.path(), &k(1)));
        assert_eq!(take(d.path(), &k(1)).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn nothing_is_taken_out_over_what_is_there() {
        let d = tempfile::tempdir().unwrap();
        timeline(d.path(), 1, "{}\n");
        put(d.path(), &snap(1)).unwrap();
        assert_eq!(take(d.path(), &k(1)).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists, "a timeline");
        hist::remove(d.path(), &k(1)).unwrap();
        timeline(d.path(), 1, "");
        saved::write(d.path(), &Snapshot { name: "new".into(), ..snap(1) }).unwrap();
        assert_eq!(take(d.path(), &k(1)).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists, "a snapshot");
        assert_eq!(saved::read(d.path(), &k(1)).unwrap().name, "new");
        assert!(has(d.path(), &k(1)));
        std::fs::remove_file(saved::path(d.path(), &k(1))).unwrap();
        // An empty timeline is one a terminal that never started left.
        assert_eq!(take(d.path(), &k(1)).unwrap(), snap(1));
    }

    #[test]
    fn past_the_most_the_first_archived_go() {
        let d = tempfile::tempdir().unwrap();
        let t0 = SystemTime::now() - Duration::from_secs(3600);
        for n in 1..=5 {
            timeline(d.path(), n, &"x".repeat(1000 * n as usize));
            put(d.path(), &snap(n)).unwrap();
            let f = std::fs::File::options().write(true).open(path(d.path(), &k(n))).unwrap();
            // The newest first: the time, not the key, says which is older.
            f.set_modified(t0 + Duration::from_secs(10 * (6 - n))).unwrap();
        }
        let all = list(d.path()).unwrap();
        let (n, bytes) = tally(&all);
        assert_eq!(n, 5);
        assert_eq!(trim(d.path(), bytes).unwrap(), 0);
        let size = |n: u64| all.iter().find(|e| e.key == k(n)).unwrap().size;
        assert_eq!(trim(d.path(), bytes - size(5) - size(4) + 1).unwrap(), 2);
        let mut left: Vec<String> = list(d.path()).unwrap().into_iter().map(|e| e.key).collect();
        left.sort();
        assert_eq!(left, [1, 2, 3].map(k));
        assert_eq!(trim(d.path(), 0).unwrap(), 3);
        assert_eq!(list(d.path()).unwrap(), []);
    }

    #[test]
    fn a_write_that_never_finished_is_none() {
        let d = tempfile::tempdir().unwrap();
        put(d.path(), &snap(1)).unwrap();
        let old = dir(d.path()).join(".x.1.tmp");
        std::fs::write(&old, b"x").unwrap();
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(7200)).unwrap();
        let new = dir(d.path()).join(".y.1.tmp");
        std::fs::write(&new, b"x").unwrap();
        std::fs::write(dir(d.path()).join("notes.txt"), b"x").unwrap();
        assert_eq!(list(d.path()).unwrap().into_iter().map(|e| e.key).collect::<Vec<_>>(), [k(1)]);
        assert!(!old.exists() && new.exists());
        assert_eq!(list(&d.path().join("none")).unwrap(), []);
    }
}
