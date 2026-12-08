//! `hist/`: a file `<key>.jsonl` for the timeline of each terminal. Whoever makes the file has the key, so no process has
//! to give them out; `.last` is the last one given.

use super::mask;
use super::saved::private_dir;
use crate::by::By;
use crate::key;
use serde::Serialize;
use serde_json::Value;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How long an empty timeline stays that is no terminal's.
const EMPTY_KEEP: Duration = Duration::from_secs(86_400);
/// The size a timeline may grow to. From then on only [`Line::Resume`] and [`Line::End`] are written.
pub const MAX_LOG: u64 = 20 << 20;
/// The most that [`page`] reads at once.
const PAGE: u64 = 2 << 20;
/// How much of a screen [`shot`] keeps.
const MAX_LINES: usize = 200;
const MAX_TEXT: usize = 16 << 10;

/// One line of a timeline: something that happened, and the Unix second it did.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Line {
    Open {
        at: u64,
        /// The terminal whose command did it; none when a person did.
        #[serde(skip_serializing_if = "Option::is_none")]
        by: Option<By>,
    },
    Resume {
        at: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        by: Option<By>,
    },
    /// The user's input. A command without a text is one that was not kept, as it may hold a secret.
    In {
        at: u64,
        src: Src,
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// The text is not all of it.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
    },
    /// Another program is in front.
    Prog { at: u64, prog: String },
    /// The program stopped: its status ([`Ps`](super::ps::Ps)), and what was on the screen.
    Stop {
        at: u64,
        state: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        seq: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        prog: Option<String>,
        text: String,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        cut: bool,
    },
    /// As [`saved::End`](super::saved::End).
    End {
        at: u64,
        how: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        by: Option<By>,
    },
    /// So many were not written, as they came too fast.
    Lost { at: u64, n: u64 },
    /// The timeline is at [`MAX_LOG`].
    Full { at: u64 },
}

/// Where input came from.
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Src {
    /// Sent as a text, by a viewer or a command.
    Text,
    /// Reported by the shell.
    Cmd,
    /// Typed. What, is not kept.
    Keys,
}

impl Line {
    fn at(&self) -> u64 {
        match *self {
            Line::Open { at, .. }
            | Line::Resume { at, .. }
            | Line::In { at, .. }
            | Line::Prog { at, .. }
            | Line::Stop { at, .. }
            | Line::End { at, .. }
            | Line::Lost { at, .. }
            | Line::Full { at } => at,
        }
    }
}

fn dir(term_dir: &Path) -> PathBuf {
    term_dir.join("hist")
}

pub fn path(term_dir: &Path, key: &str) -> PathBuf {
    dir(term_dir).join(format!("{key}.jsonl"))
}

/// Takes the next key for a new terminal, at the second `now`, by making its empty file. Called with
/// [`name_lock`](super::local::name_lock) held. Without it two callers still never get the same key, but one whose file was
/// deleted could be given again.
pub fn claim(term_dir: &Path, now: u64) -> std::io::Result<String> {
    let d = dir(term_dir);
    private_dir(&d)?;
    let last = d.join(".last");
    let mut key = key::after(std::fs::read_to_string(&last).ok().as_deref(), now);
    loop {
        match make(&path(term_dir, &key)) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => key = key::after(Some(&key), now),
            made => break made?,
        }
    }
    // The key is taken already: without this the files alone say which ones are.
    let _ = note(&last, &key);
    Ok(key)
}

/// Makes the empty file `p`, 0600 (or private ACL on Windows); one that is there is an error.
fn make(p: &Path) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    o.mode(0o600);
    o.open(p)?;
    #[cfg(windows)]
    rapp_net::private::file(p)?;
    Ok(())
}

/// Writes `key` over what is in `.last`. Keys are all of one length, so the file is never empty on the way.
fn note(last: &Path, key: &str) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(false);
    #[cfg(unix)]
    o.mode(0o600);
    let mut f = o.open(last)?;
    f.write_all(key.as_bytes())?;
    f.set_len(key.len() as u64)
}

/// Deletes the timeline of `key`; whether there was one.
pub fn remove(term_dir: &Path, key: &str) -> bool {
    key::ok(key) && std::fs::remove_file(path(term_dir, key)).is_ok()
}

/// Deletes the timelines that nothing was written in for a day, but for those whose key `keep` takes. A terminal that failed
/// to start leaves one.
pub fn sweep(term_dir: &Path, keep: impl Fn(&str) -> bool) {
    let Ok(entries) = std::fs::read_dir(dir(term_dir)) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(key) = name.strip_suffix(".jsonl").filter(|k| key::ok(k) && !keep(k)) else { continue };
        let Ok(m) = e.metadata() else { continue };
        let age = m.modified().ok().and_then(|t| t.elapsed().ok());
        if m.is_file() && m.len() == 0 && age.is_some_and(|a| a > EMPTY_KEEP) {
            remove(term_dir, key);
        }
    }
}

/// The timeline of one terminal, open for its holder to write.
pub struct Log {
    file: File,
    /// The file may end in the middle of a line.
    torn: bool,
}

impl Log {
    /// Opens the timeline of `key`, and makes it when there is none. Nothing is written yet.
    pub fn open(term_dir: &Path, key: &str) -> std::io::Result<Log> {
        key_only(key)?;
        private_dir(&dir(term_dir))?;
        let p = path(term_dir, key);
        let mut o = std::fs::OpenOptions::new();
        o.read(true).append(true).create(true);
        #[cfg(unix)]
        o.mode(0o600);
        let mut file = open_plain(&mut o, &p)?;
        rapp_net::private::file(&p)?;
        let mut last = *b"\n";
        if file.metadata()?.len() > 0 {
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
        }
        Ok(Log { file, torn: last != *b"\n" })
    }

    /// Writes `l` at the end, all at once and without waiting for the disk. Nothing is written when the timeline is full, but
    /// for [`Line::Resume`] and [`Line::End`].
    pub fn add(&mut self, l: &Line) -> std::io::Result<()> {
        let size = self.file.metadata()?.len();
        if size >= MAX_LOG && !matches!(l, Line::Resume { .. } | Line::End { .. }) {
            return Ok(());
        }
        let mut buf = Vec::new();
        if self.torn {
            buf.push(b'\n');
        }
        put(&mut buf, l)?;
        // Together with the line that fills it, so that the size alone tells whether it was said.
        if size < MAX_LOG && size + buf.len() as u64 >= MAX_LOG {
            put(&mut buf, &Line::Full { at: l.at() })?;
        }
        let done = self.file.write_all(&buf);
        self.torn = done.is_err();
        done
    }

    /// Waits until all of it is on the disk.
    pub fn sync(&mut self) -> std::io::Result<()> {
        self.file.sync_all()
    }
}

fn put(buf: &mut Vec<u8>, l: &Line) -> std::io::Result<()> {
    serde_json::to_writer(&mut *buf, l)?;
    buf.push(b'\n');
    Ok(())
}

/// An error unless `key` is one: it becomes a file name.
fn key_only(key: &str) -> std::io::Result<()> {
    key::ok(key).then_some(()).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a key"))
}

/// Opens `p` as `o` says. A link, or anything else that is not a plain file, is refused.
fn open_plain(o: &mut std::fs::OpenOptions, p: &Path) -> std::io::Result<File> {
    let refused = || std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a plain file");
    // Not waiting is for a pipe, which would wait for somebody at its other end.
    #[cfg(unix)]
    o.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    #[cfg(not(unix))]
    if std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(refused());
    }
    let f = o.open(p)?;
    if !f.metadata()?.is_file() {
        return Err(refused());
    }
    Ok(f)
}

/// The lines of the timeline of `key` from the byte `from` on, as many as are whole in 2 MB, and where the next page begins;
/// none when this is the last. What is no line of a timeline (one cut off by a crash) is left out.
pub fn page(term_dir: &Path, key: &str, from: u64) -> std::io::Result<(Vec<Value>, Option<u64>)> {
    key_only(key)?;
    let mut f = open_plain(std::fs::OpenOptions::new().read(true), &path(term_dir, key))?;
    let size = f.metadata()?.len();
    // With the byte before, which tells whether a line begins at `from`. If not, the rest of that line is passed over.
    let start = from.saturating_sub(1);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    f.take(PAGE).read_to_end(&mut buf)?;
    let end = start + buf.len() as u64;
    let skip = if from == 0 { 0 } else { buf.iter().position(|&b| b == b'\n').map_or(buf.len(), |n| n + 1) };
    let (mut lines, first) = (&buf[skip..], start + skip as u64);
    let mut next = None;
    if end < size {
        let whole = lines.iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
        lines = &lines[..whole];
        // A line that is longer than a page is none of ours: on to its end.
        next = Some(Some(first + whole as u64).filter(|&n| n > from).unwrap_or(end));
    }
    let line = |l| serde_json::from_slice::<Value>(l).ok().filter(Value::is_object);
    Ok((lines.split(|&b| b == b'\n').filter_map(line).collect(), next))
}

/// What a timeline keeps of a screen ([`Emu::plain`](super::grid::Emu::plain)), and whether something is missing at its
/// beginning. Wrapped rows become one line again and secrets are masked before anything is cut: a piece of a secret could not be
/// told from other text.
pub fn shot(rows: Vec<(String, bool)>) -> (String, bool) {
    let (mut text, mut seams) = (String::new(), Vec::new());
    for (row, goes_on) in rows {
        text.push_str(&row);
        if goes_on {
            seams.push(text.len());
        } else {
            text.push('\n');
        }
    }
    let text = mask::mask_joined(&text, &seams);
    let lines: Vec<&str> = text.trim_end().split('\n').map(str::trim_end).collect();
    let over = lines.len().saturating_sub(MAX_LINES);
    let mut text = lines[over..].join("\n");
    let mut from = text.len().saturating_sub(MAX_TEXT);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    text.drain(..from);
    (text, over > 0 || from > 0)
}

#[cfg(test)]
mod tests {
    use super::super::grid::Emu;
    use super::*;

    const NOW: u64 = 1_796_734_500;

    #[test]
    fn keys_of_one_second_follow_each_other() {
        let d = tempfile::tempdir().unwrap();
        let keys: Vec<String> = (0..3).map(|_| claim(d.path(), NOW).unwrap()).collect();
        assert_eq!(keys, ["1796734500T00", "1796734500T01", "1796734500T02"]);
        assert!(keys.iter().all(|k| std::fs::read(path(d.path(), k)).unwrap().is_empty()));
        // Its file is gone, and the key is still not given again.
        std::fs::remove_file(path(d.path(), &keys[2])).unwrap();
        assert_eq!(claim(d.path(), NOW).unwrap(), "1796734500T03");
        // Nor an earlier one when the clock goes back.
        assert_eq!(claim(d.path(), NOW - 3600).unwrap(), "1796734500T04");
        assert_eq!(claim(d.path(), NOW + 1).unwrap(), "1796734501T00");
    }

    #[test]
    fn without_the_last_key_the_files_still_count() {
        let d = tempfile::tempdir().unwrap();
        claim(d.path(), NOW).unwrap();
        let last = d.path().join("hist/.last");
        for (junk, want) in [(&b"what is this"[..], "1796734500T01"), (b"", "1796734500T02"), (b"\xff\xfe, and much longer", "1796734500T03")] {
            std::fs::write(&last, junk).unwrap();
            assert_eq!(claim(d.path(), NOW).unwrap(), want);
            assert_eq!(std::fs::read_to_string(&last).unwrap(), want);
        }
        std::fs::remove_file(&last).unwrap();
        assert_eq!(claim(d.path(), NOW).unwrap(), "1796734500T04");
    }

    /// As two processes would without the name lock.
    #[test]
    fn two_at_once_never_get_the_same() {
        let d = tempfile::tempdir().unwrap();
        let some = || (0..200).map(|_| claim(d.path(), NOW).unwrap()).collect::<Vec<_>>();
        let (a, b) = std::thread::scope(|on| {
            let (a, b) = (on.spawn(some), on.spawn(some));
            (a.join().unwrap(), b.join().unwrap())
        });
        let all: std::collections::HashSet<String> = a.into_iter().chain(b).collect();
        assert_eq!(all.len(), 400);
    }

    #[cfg(unix)]
    #[test]
    fn it_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let hist = d.path().join("hist");
        std::fs::create_dir(&hist).unwrap();
        std::fs::set_permissions(&hist, std::fs::Permissions::from_mode(0o755)).unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&hist), mode(&path(d.path(), &key)), mode(&hist.join(".last"))), (0o700, 0o600, 0o600));
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_directory_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("elsewhere");
        std::fs::create_dir(&real).unwrap();
        std::os::unix::fs::symlink(&real, d.path().join("hist")).unwrap();
        assert!(claim(d.path(), NOW).is_err());
        assert_eq!(std::fs::read_dir(&real).unwrap().count(), 0);
    }

    fn json(l: &Line) -> Value {
        serde_json::to_value(l).unwrap()
    }

    fn said(n: usize) -> Line {
        Line::In { at: NOW, src: Src::Text, text: Some(format!("第 {n} 句")), cut: false }
    }

    fn read(d: &Path, key: &str) -> Vec<Value> {
        let (lines, next) = page(d, key, 0).unwrap();
        assert_eq!(next, None);
        lines
    }

    #[test]
    fn lines_as_they_are_written() {
        let by = By { dev: "d".into(), term: "term:pty:x".into(), name: "boss".into() };
        let some = |s: &str| Some(s.to_string());
        for (line, want) in [
            (Line::Open { at: 1, by: None }, r#"{"t":"open","at":1}"#),
            (Line::Resume { at: 1, by: Some(by) }, r#"{"t":"resume","at":1,"by":{"dev":"d","term":"term:pty:x","name":"boss"}}"#),
            (Line::In { at: 1, src: Src::Text, text: some("a\nb"), cut: true }, r#"{"t":"in","at":1,"src":"text","text":"a\nb","cut":true}"#),
            (Line::In { at: 1, src: Src::Cmd, text: None, cut: false }, r#"{"t":"in","at":1,"src":"cmd"}"#),
            (Line::In { at: 1, src: Src::Keys, text: None, cut: false }, r#"{"t":"in","at":1,"src":"keys"}"#),
            (Line::Prog { at: 1, prog: "vim".into() }, r#"{"t":"prog","at":1,"prog":"vim"}"#),
            (
                Line::Stop { at: 1, state: "blocked".into(), kind: some("question"), seq: 7, prog: some("claude"), text: "x".into(), cut: true },
                r#"{"t":"stop","at":1,"state":"blocked","kind":"question","seq":7,"prog":"claude","text":"x","cut":true}"#,
            ),
            (
                Line::Stop { at: 1, state: "done".into(), kind: None, seq: 7, prog: None, text: String::new(), cut: false },
                r#"{"t":"stop","at":1,"state":"done","seq":7,"text":""}"#,
            ),
            (Line::End { at: 1, how: "exited".into(), by: None }, r#"{"t":"end","at":1,"how":"exited"}"#),
            (Line::Lost { at: 1, n: 3 }, r#"{"t":"lost","at":1,"n":3}"#),
            (Line::Full { at: 1 }, r#"{"t":"full","at":1}"#),
        ] {
            assert_eq!(serde_json::to_string(&line).unwrap(), want);
        }
    }

    #[test]
    fn a_line_goes_behind_the_others() {
        let d = tempfile::tempdir().unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        assert!(std::fs::read(path(d.path(), &key)).unwrap().is_empty(), "opening writes nothing");
        log.add(&said(1)).unwrap();
        log.add(&said(2)).unwrap();
        log.sync().unwrap();
        drop(log);
        Log::open(d.path(), &key).unwrap().add(&said(3)).unwrap();
        assert_eq!(read(d.path(), &key), [json(&said(1)), json(&said(2)), json(&said(3))]);
        assert_eq!(std::fs::read_to_string(path(d.path(), &key)).unwrap().lines().count(), 3);
    }

    /// A holder that was killed, or a power cut.
    #[test]
    fn half_a_line_at_the_end_spoils_no_other() {
        let whole = serde_json::to_vec(&said(2)).unwrap();
        // The third ends in the middle of a character, and of the last only the line break is missing.
        for (half, good) in [(&b"{\"t\":\"in"[..], false), (b"\0\0\0\0", false), (&whole[..whole.len() - 8], false), (&whole, true)] {
            let d = tempfile::tempdir().unwrap();
            let key = claim(d.path(), NOW).unwrap();
            Log::open(d.path(), &key).unwrap().add(&said(1)).unwrap();
            let mut f = std::fs::OpenOptions::new().append(true).open(path(d.path(), &key)).unwrap();
            f.write_all(half).unwrap();
            let mut want = vec![json(&said(1))];
            want.extend(good.then(|| json(&said(2))));
            assert_eq!(read(d.path(), &key), want, "before the next line");
            let mut log = Log::open(d.path(), &key).unwrap();
            log.add(&said(3)).unwrap();
            log.add(&said(4)).unwrap();
            want.extend([json(&said(3)), json(&said(4))]);
            assert_eq!(read(d.path(), &key), want);
        }
    }

    /// As on a full disk, which may take a part of it.
    #[test]
    fn a_line_after_a_failed_one_is_whole() {
        let d = tempfile::tempdir().unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        let good = std::mem::replace(&mut log.file, File::open(path(d.path(), &key)).unwrap());
        assert!(log.add(&said(1)).is_err());
        log.file = good;
        log.file.write_all(b"{\"t\":\"in").unwrap();
        log.add(&said(2)).unwrap();
        assert_eq!(read(d.path(), &key), [json(&said(2))]);
    }

    /// A timeline of `size` bytes, all but empty on the disk.
    fn long(d: &Path, size: u64) -> String {
        let key = claim(d, NOW).unwrap();
        let mut f = std::fs::OpenOptions::new().write(true).open(path(d, &key)).unwrap();
        f.seek(SeekFrom::Start(size - 1)).unwrap();
        f.write_all(b"\n").unwrap();
        key
    }

    #[test]
    fn past_20_mb_only_resume_and_end_are_written() {
        let d = tempfile::tempdir().unwrap();
        let before = MAX_LOG - 100;
        let key = long(d.path(), before);
        let mut log = Log::open(d.path(), &key).unwrap();
        let (resume, end) = (Line::Resume { at: NOW, by: None }, Line::End { at: NOW, how: "exited".into(), by: None });
        (0..10).for_each(|n| log.add(&said(n)).unwrap());
        log.add(&end).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        log.add(&resume).unwrap();
        (0..10).for_each(|n| log.add(&said(n)).unwrap());
        log.add(&Line::Lost { at: NOW, n: 1 }).unwrap();
        log.add(&end).unwrap();
        let (lines, next) = page(d.path(), &key, before).unwrap();
        let full = Line::Full { at: NOW };
        assert_eq!(lines, [&said(0), &said(1), &full, &end, &resume, &end].map(json));
        assert_eq!(next, None);
    }

    #[test]
    fn pages_put_together_are_the_whole_file() {
        let d = tempfile::tempdir().unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        let mut want = Vec::new();
        for n in 0..700 {
            let l = Line::Prog { at: NOW, prog: "中文".repeat(n * 7 % 2700) };
            log.add(&l).unwrap();
            want.push(json(&l));
        }
        // Longer than a page: none of ours, and those around it are still read.
        log.file.write_all(&b"5 ".repeat(PAGE as usize * 5 / 4)).unwrap();
        log.file.write_all(b"{}\n").unwrap();
        for n in 700..1000 {
            log.add(&said(n)).unwrap();
            want.push(json(&said(n)));
        }
        let (mut got, mut from, mut pages) = (Vec::new(), 0, 0);
        loop {
            let (lines, next) = page(d.path(), &key, from).unwrap();
            got.extend(lines);
            pages += 1;
            let Some(next) = next else { break };
            assert!(next > from && next - from <= PAGE, "{from} {next}");
            from = next;
        }
        assert!(pages > 4, "{pages}");
        assert!(got == want, "{} lines of {}", got.len(), want.len());
        // Behind the end there is nothing.
        let size = std::fs::metadata(path(d.path(), &key)).unwrap().len();
        assert_eq!(page(d.path(), &key, size).unwrap(), (vec![], None));
        assert_eq!(page(d.path(), &key, u64::MAX / 2).unwrap(), (vec![], None));
    }

    #[test]
    fn only_a_key_names_a_timeline() {
        let d = tempfile::tempdir().unwrap();
        for key in ["../x", "", "1796734500t00"] {
            assert!(Log::open(d.path(), key).is_err() && page(d.path(), key, 0).is_err(), "{key}");
        }
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
        assert_eq!(page(d.path(), "1796734500T00", 0).unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }

    /// A restored terminal of an older version has none.
    #[cfg(unix)]
    #[test]
    fn a_missing_timeline_is_made_private() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let key = "0123456789abcdef";
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let file = path(d.path(), key);
        Log::open(d.path(), key).unwrap().add(&said(1)).unwrap();
        assert_eq!((mode(&d.path().join("hist")), mode(&file)), (0o700, 0o600));
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        Log::open(d.path(), key).unwrap().add(&said(2)).unwrap();
        assert_eq!(mode(&file), 0o600);
        assert_eq!(read(d.path(), key).len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_timeline_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let real = d.path().join("elsewhere");
        std::fs::write(&real, "{}\n").unwrap();
        std::fs::create_dir(d.path().join("hist")).unwrap();
        let key = "1796734500T00";
        std::os::unix::fs::symlink(&real, path(d.path(), key)).unwrap();
        assert!(Log::open(d.path(), key).is_err() && page(d.path(), key, 0).is_err());
        assert_eq!(std::fs::read(&real).unwrap(), b"{}\n");
    }

    /// What is kept of a screen of `cols` × 24 after `bytes`.
    fn seen(cols: u16, bytes: &str) -> (String, bool) {
        let mut e = Emu::new(cols, 24);
        e.feed(bytes.as_bytes());
        shot(e.plain())
    }

    /// Of 120 characters. No other text in the tests has a Q.
    fn secret() -> String {
        format!("sk-{}", "Q".repeat(117))
    }

    #[test]
    fn a_wrapped_secret_leaves_no_piece() {
        let key = secret();
        for before in 0..=80 {
            let text = format!("{} {key} after\r\nnext", "x".repeat(before));
            let want = format!("{} ‹密钥› after\nnext", "x".repeat(before));
            assert_eq!(seen(80, &text), (want, false), "{before}");
        }
        // The word before it, a wide character that did not fit in the row, and one of many rows.
        for (cols, text, want) in [
            (80, format!("{}Bearer abc", "x ".repeat(37)), format!("{}Bearer ‹密钥›", "x ".repeat(37))),
            (80, format!("{}中{key}", "x".repeat(79)), format!("{}中‹密钥›", "x".repeat(79))),
            (80, format!("{}https://u:{}@h/x", "x ".repeat(32), "Q".repeat(90)), format!("{}https://‹密钥›@h/x", "x ".repeat(32))),
            (7, format!("KEY={key}中文"), "KEY=‹密钥›中文".into()),
        ] {
            assert_eq!(seen(cols, &text), (want, false));
        }
    }

    /// Its first row is above the screen, and the rest has nothing a secret can be told by.
    #[test]
    fn a_secret_half_scrolled_off_leaves_no_piece() {
        let text = format!("one\r\nKEY={}\r\n{}end", secret(), "x\r\n".repeat(22));
        assert_eq!(seen(80, &text), (format!("KEY=‹密钥›\n{}end", "x\n".repeat(22)), false));
    }

    /// Dim text from the cursor on is left out, and so is what it wrapped to.
    #[test]
    fn a_wrapped_suggestion_leaves_no_piece_of_a_secret() {
        let text = format!("one\r\n$ \x1b[90mexport KEY={}\x1b[0m\x1b[A\r\x1b[2C", secret());
        assert_eq!(seen(80, &text), ("one\n$".into(), false));
        assert_eq!(seen(40, &text.replace("\x1b[A", "\x1b[3A")), ("one\n$".into(), false));
    }

    /// Of 108 characters, as Anthropic's are. No 8 of them are twice in it.
    fn api_key() -> String {
        let mut n = 7_u32;
        let mut next = || {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-"[(n >> 16) as usize % 64])
        };
        format!("sk-ant-api03-{}", (0..95).map(|_| next()).collect::<String>())
    }

    /// The first 8 characters of `key` in a row that are in `text`.
    fn piece<'a>(key: &'a str, text: &str) -> Option<&'a str> {
        (0..=key.len() - 8).map(|i| &key[i..i + 8]).find(|p| text.contains(p))
    }

    /// A program that breaks lines itself leaves no mark that a row goes on.
    #[test]
    fn a_secret_the_program_broke_leaves_no_piece() {
        let key = api_key();
        assert_eq!(key.len(), 108);
        for (left, right) in [("", ""), ("  ", ""), ("│ ", " │"), ("┃  ", "  ┃"), ("| ", " |"), ("▌ ", "")] {
            // Over 2 rows, and over 3; with words before it one more.
            for width in [60, 54, 40, 36] {
                for (name, kind) in [("", ""), ("Authorization: ", "Bearer "), ("Authorization: ", "Basic ")] {
                    for before in 0..width {
                        // The key begins anywhere in the row; the names before it are in one piece.
                        let text = format!("{}{name}{kind}{key}", "x ".repeat(before / 2) + &" ".repeat(before % 2));
                        if (text.len() - key.len()) / width != before / width {
                            continue;
                        }
                        let rows: Vec<&str> = (0..text.len()).step_by(width).map(|i| &text[i..text.len().min(i + width)]).collect();
                        let drawn: String = rows.iter().map(|r| format!("{left}{r:width$}{right}\r\n")).collect();
                        // The widest text there is, and not nearly.
                        for other in ["", &"wide ".repeat(19)] {
                            let (seen, _) = seen(100, &format!("{other}\r\n{drawn}\r\nthe end"));
                            assert_eq!(piece(&key, &seen), None, "{left} {width} {before}\n{seen}");
                            assert!(seen.contains("‹密钥›") && seen.ends_with("\nthe end"), "{seen}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_rows_of_a_broken_secret_stay() {
        let key = api_key();
        let box_of = |a: &str, b: &str, c: &str| format!("╭────╮\n│ > {a} │\n│   {b} │\n│   {c} │\n╰────╯\nnext");
        let rows = |s: String| s.split('\n').map(|r| (r.to_string(), false)).collect::<Vec<_>>();
        let (text, _) = shot(rows(box_of(&key[..50], &key[50..100], &format!("{} is it", &key[100..]))));
        assert_eq!(text, box_of("‹密钥›", "‹密钥›", "‹密钥› is it"));
        // The last row of the terminal's own width, whose rest is a single character.
        let mut e = Emu::new(107, 5);
        e.feed(format!("{}\r\n{}\r\n\r\nnext", &key[..107], &key[107..]).as_bytes());
        assert_eq!(shot(e.plain()).0, "‹密钥›\n‹密钥›\n\nnext");
    }

    #[test]
    fn a_list_of_settings_keeps_its_names() {
        let key = api_key();
        for above in ["above".into(), "wide".repeat(50)] {
            let list = |a: &str, b: &str| format!("{above}\nA={a}\nOPENAI_ORG=org-x1\nB2_Key_Name={b}\nDEBUG=true\nURL=\"http://h\"");
            let rows = list(&key, &key).split('\n').map(|r| (r.to_string(), false)).collect();
            assert_eq!(shot(rows).0, list("‹密钥›", "‹密钥›"));
        }
    }

    #[test]
    fn prose_behind_a_secret_stays() {
        let text = |key: &str, next: &str| format!("{}end\nSet it to {key}\n{next}", "wide ".repeat(10));
        let kept = |next: &str| {
            let rows = text("sk-0123456789ab", next).split('\n').map(|r| (r.to_string(), false)).collect();
            shot(rows).0 == text("‹密钥›", next)
        };
        assert!(kept("and restart the service afterwards."));
        assert!(kept("afterwards restart it"));
        assert!(kept("Port8080: the one it listens on"));
        assert!(kept("重启服务"));
        // This could be the rest of it.
        assert!(!kept("Ab3dEf9hIj"));
    }

    #[test]
    fn a_secret_at_the_end_of_a_full_row_goes_on() {
        let row = |s: &str, on: bool| (s.to_string(), on);
        for (before, full) in [(26, true), (22, true), (21, false), (5, false)] {
            let before = "y".repeat(before);
            // A line of two rows is not as wide as both.
            let rows = vec![row(&"x".repeat(40), true), row("xx", false), row(&format!("{before} sk-0123456789"), false), row("ab it is", false)];
            let want = format!("{}\n{before} ‹密钥›\n{} it is", "x".repeat(42), if full { "‹密钥›" } else { "ab" });
            assert_eq!(shot(rows), (want, false));
        }
    }

    /// The row was wrapped, and then the program wrote something else into the next one.
    #[test]
    fn a_secret_behind_a_row_that_is_not_its_own_is_masked() {
        let (text, _) = seen(80, &format!("{}\r\x1b[2K{}", "x".repeat(81), secret()));
        assert_eq!(text, format!("{}‹密钥›", "x".repeat(80)));
    }

    #[test]
    fn a_secret_at_the_16_kb_cut_leaves_no_piece() {
        for behind in MAX_TEXT - 150..MAX_TEXT + 30 {
            let (text, cut) = shot(vec![("x".repeat(500), false), (format!("{} {}", secret(), "y".repeat(behind)), false)]);
            assert!(cut && text.len() <= MAX_TEXT && !text.contains('Q') && !text.contains("sk-"), "{behind}");
        }
    }

    #[test]
    fn a_character_at_the_16_kb_cut_is_whole() {
        for end in ["", "a", "ab"] {
            let all = format!("{}{end}", "中".repeat(MAX_TEXT));
            let (text, cut) = shot(vec![(all.clone(), false)]);
            assert!(cut && all.ends_with(&text) && (MAX_TEXT - 2..=MAX_TEXT).contains(&text.len()), "{}", text.len());
        }
        let all = "x".repeat(MAX_TEXT);
        assert_eq!(shot(vec![(all.clone(), false)]), (all, false));
    }

    #[test]
    fn the_last_200_lines_are_kept() {
        let rows = |n: usize| (0..n).map(|i| (i.to_string(), false)).collect::<Vec<_>>();
        let (text, cut) = shot(rows(250));
        assert_eq!(text.lines().collect::<Vec<_>>(), (50..250).map(|i| i.to_string()).collect::<Vec<_>>());
        assert!(cut);
        // Blank ones at the end do not count.
        let blank = [(String::new(), false), ("  ".into(), true), (String::new(), false)];
        let (text, cut) = shot(rows(200).into_iter().chain(blank.clone()).collect());
        assert!(text.starts_with("0\n1\n") && text.ends_with("\n199") && !cut);
        // Nor does a wrapped one count twice.
        let (text, cut) = shot((0..400).map(|i| ("x".into(), i % 2 == 0)).collect());
        assert_eq!((text, cut), (vec!["xx"; 200].join("\n"), false));
        assert_eq!(shot(blank.to_vec()), (String::new(), false));
        assert_eq!(shot(vec![]), (String::new(), false));
    }
}
