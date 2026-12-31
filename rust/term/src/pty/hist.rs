//! `hist/`: a file `<key>.jsonl` for the timeline of each terminal. Whoever makes the file has the key, so no process has
//! to give them out; `.last` is the last one given.

use super::mask::{self, unkept::Unkept};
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
pub(crate) const PAGE: u64 = 2 << 20;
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
        /// Which way the command it pre-types takes its program's conversation up ([`Fill::how`](super::resume::Fill::how)):
        /// `none` when it pre-types none.
        #[serde(skip_serializing_if = "Option::is_none")]
        convo: Option<String>,
        /// The command it pre-types, as a command is kept (no handle of a conversation in it, nothing that may be a secret).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cmd: Option<String>,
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
    /// So many were not written, as they came too fast or the file could not be written.
    Lost { at: u64, n: u64 },
    /// A report of the program was dropped, or a part of it, or something other than the program ended its question
    /// ([`PsLost`](super::ps::PsLost)): why, and the state; never what it said. One like the one before is not written again.
    PsLost {
        at: u64,
        why: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        state: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        prog: Option<String>,
    },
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
    pub fn at(&self) -> u64 {
        match *self {
            Line::Open { at, .. }
            | Line::Resume { at, .. }
            | Line::In { at, .. }
            | Line::Prog { at, .. }
            | Line::Stop { at, .. }
            | Line::End { at, .. }
            | Line::Lost { at, .. }
            | Line::PsLost { at, .. }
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

/// Deletes the timeline of `key`; whether there was one. An error: it is there still, for all that is known.
pub fn remove(term_dir: &Path, key: &str) -> std::io::Result<bool> {
    if !key::ok(key) {
        return Ok(false);
    }
    match std::fs::remove_file(path(term_dir, key)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        r => r.map(|()| true),
    }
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
            let _ = remove(term_dir, key);
        }
    }
}

/// The timeline of one terminal, open for its holder to write.
pub struct Log {
    file: File,
    path: PathBuf,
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
        Ok(Log { file, path: p, torn: last != *b"\n" })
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
        self.append(size, &buf, |f, b| f.write_all(b))
    }

    /// Adds `buf` to a file of `size` bytes with `write`. A part that was written before it failed is taken back, or `size` would
    /// tell that the timeline is full.
    fn append(&mut self, size: u64, buf: &[u8], write: impl Fn(&mut File, &[u8]) -> std::io::Result<()>) -> std::io::Result<()> {
        let done = write(&mut self.file, buf);
        self.torn = match done {
            Ok(()) => false,
            Err(_) => self.shorten(size).is_err() || self.torn,
        };
        done
    }

    /// Windows does not let a file be shortened that was opened to add to it, so it is opened once more.
    fn shorten(&self, size: u64) -> std::io::Result<()> {
        open_plain(std::fs::OpenOptions::new().write(true), &self.path)?.set_len(size)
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
pub(super) fn open_plain(o: &mut std::fs::OpenOptions, p: &Path) -> std::io::Result<File> {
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
    page_within(term_dir, key, from, PAGE)
}

/// [`page`] of at most `max` bytes. A line longer than that is left out.
pub fn page_within(term_dir: &Path, key: &str, from: u64, max: u64) -> std::io::Result<(Vec<Value>, Option<u64>)> {
    let (lines, next) = page_with_starts(term_dir, key, from, max)?;
    Ok((lines.into_iter().map(|(_, l)| l).collect(), next))
}

/// Where a page that holds about the last `tail` bytes of the timeline of `key` begins: [`page_with_starts`] passes over
/// the line that byte is in. None (no file) is an error, as for a page.
pub(crate) fn tail_from(term_dir: &Path, key: &str, tail: u64) -> std::io::Result<u64> {
    key_only(key)?;
    let f = open_plain(std::fs::OpenOptions::new().read(true), &path(term_dir, key))?;
    Ok(f.metadata()?.len().saturating_sub(tail))
}

/// The lines of a page, each with the byte it begins at, and where the next page begins.
pub(crate) type Starts = (Vec<(u64, Value)>, Option<u64>);

/// [`page_within`], with the byte each line begins at: a page can begin there.
pub(crate) fn page_with_starts(term_dir: &Path, key: &str, from: u64, max: u64) -> std::io::Result<Starts> {
    key_only(key)?;
    let mut f = open_plain(std::fs::OpenOptions::new().read(true), &path(term_dir, key))?;
    // Windows rejects seeking past the filesystem's maximum offset (e.g. u64::MAX / 2) with ERROR_INVALID_PARAMETER.
    if from >= f.metadata()?.len() {
        return Ok((Vec::new(), None));
    }
    // With the byte before, which tells whether a line begins at `from`. If not, the rest of that line is passed over.
    let start = from.saturating_sub(1);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = Vec::new();
    f.take(max).read_to_end(&mut buf)?;
    Ok(window(&buf, start, from, max))
}

/// [`page_with_starts`] of a whole timeline `data` held in memory (one from the archive), the bytes counted as in its file.
pub(crate) fn page_in(data: &[u8], from: u64, max: u64) -> Starts {
    let at = usize::try_from(from).unwrap_or(usize::MAX);
    if at >= data.len() {
        return (Vec::new(), None);
    }
    let start = from.saturating_sub(1);
    let first = at.saturating_sub(1);
    let end = first.saturating_add(usize::try_from(max).unwrap_or(usize::MAX)).min(data.len());
    window(&data[first..end], start, from, max)
}

/// The page in `buf`, the bytes of a timeline from `start` on, at most `max` of them, for a page that begins at `from`: `start`
/// is the byte before it, unless it is the first.
fn window(buf: &[u8], start: u64, from: u64, max: u64) -> Starts {
    let end = start + buf.len() as u64;
    let skip = if from == 0 { 0 } else { buf.iter().position(|&b| b == b'\n').map_or(buf.len(), |n| n + 1) };
    let (mut lines, first) = (&buf[skip..], start + skip as u64);
    let mut next = None;
    // A page that is not full has the end of the file, which may have grown since it was opened.
    if buf.len() as u64 == max {
        let whole = lines.iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
        lines = &lines[..whole];
        // A line that is longer than a page is none of ours: on to its end.
        next = Some(Some(first + whole as u64).filter(|&n| n > from).unwrap_or(end));
    }
    let line = |l| serde_json::from_slice::<Value>(l).ok().filter(Value::is_object);
    let mut at = first;
    let mut out = Vec::new();
    for l in lines.split(|&b| b == b'\n') {
        if let Some(v) = line(l) {
            out.push((at, v));
        }
        at += l.len() as u64 + 1;
    }
    (out, next)
}

/// What a timeline keeps of a screen ([`Emu::plain`](super::grid::Emu::plain)), and whether something is missing at its
/// beginning. Wrapped rows become one line again and secrets are masked before anything is cut: a piece of a secret could not be
/// told from other text. For the same reason there are rows from `above` the screen, so many, which are not kept. Lines with a
/// command that was `unkept` are masked whole.
pub fn shot(rows: Vec<(String, bool)>, above: usize, unkept: &Unkept) -> (String, bool) {
    let found = unkept.find(&rows);
    let (mut text, mut seams, mut keep, mut spans) = (String::new(), Vec::new(), 0, Vec::new());
    for (n, (row, goes_on)) in rows.into_iter().enumerate() {
        let from = text.len();
        text.push_str(&row);
        spans.push((from, text.len()));
        if goes_on {
            seams.push(text.len());
        } else {
            text.push('\n');
        }
        if n < above {
            keep = text.len();
        }
    }
    let known = found.into_iter().map(|(first, last)| (spans[first].0, spans[last].1)).collect();
    let text = mask::mask_joined(&text, &seams, keep, known);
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

    fn shot(rows: Vec<(String, bool)>, above: usize) -> (String, bool) {
        super::shot(rows, above, &Unkept::default())
    }

    /// A timeline from the archive is paged as its file was: the same lines, at the same bytes, the same next page.
    #[test]
    fn a_timeline_in_memory_pages_as_its_file() {
        let d = tempfile::tempdir().unwrap();
        let key = "1796734500T00";
        let long = format!("{{\"t\":\"in\",\"at\":3,\"text\":\"{}\"}}\n", "y".repeat(300));
        let data = format!("{{\"t\":\"open\",\"at\":1}}\nnot json\n{{\"t\":\"in\",\"at\":2,\"text\":\"x\"}}\n{long}[1]\n{{\"t\":\"end\",\"at\":4,\"how\":\"ended\"}}\n{{\"t\":\"lo");
        std::fs::create_dir_all(d.path().join("hist")).unwrap();
        std::fs::write(path(d.path(), key), &data).unwrap();
        for max in [1, 20, 64, 200, 400, 1 << 20] {
            for from in 0..=data.len() as u64 + 2 {
                let file = page_with_starts(d.path(), key, from, max).unwrap();
                assert_eq!(page_in(data.as_bytes(), from, max), file, "from {from}, max {max}");
            }
        }
        assert_eq!(page_in(data.as_bytes(), u64::MAX / 2, PAGE), (vec![], None));
        assert_eq!(page_in(b"", 0, PAGE), (vec![], None));
    }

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
            (Line::Resume { at: 1, by: Some(by), convo: None, cmd: None }, r#"{"t":"resume","at":1,"by":{"dev":"d","term":"term:pty:x","name":"boss"}}"#),
            (Line::Resume { at: 1, by: None, convo: some("latest"), cmd: None }, r#"{"t":"resume","at":1,"convo":"latest"}"#),
            (Line::Resume { at: 1, by: None, convo: some("id"), cmd: some("claude --model haiku") }, r#"{"t":"resume","at":1,"convo":"id","cmd":"claude --model haiku"}"#),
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

    /// As on a full disk, which may take a part of it, when that cannot be taken back.
    #[test]
    fn a_line_after_a_failed_one_is_whole() {
        let d = tempfile::tempdir().unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        let good = std::mem::replace(&mut log.file, File::open(path(d.path(), &key)).unwrap());
        let there = std::mem::replace(&mut log.path, d.path().join("gone"));
        assert!(log.add(&said(1)).is_err());
        (log.file, log.path) = (good, there);
        log.file.write_all(b"{\"t\":\"in").unwrap();
        log.add(&said(2)).unwrap();
        assert_eq!(read(d.path(), &key), [json(&said(2))]);
    }

    /// Half of the line that fills the timeline was written: the next one fills it.
    #[test]
    fn a_failed_line_does_not_count() {
        let d = tempfile::tempdir().unwrap();
        let before = MAX_LOG - 20;
        let key = long(d.path(), before);
        let mut log = Log::open(d.path(), &key).unwrap();
        let half = |f: &mut File, b: &[u8]| f.write_all(&b[..30]).and(Err(std::io::ErrorKind::StorageFull.into()));
        assert!(log.append(before, &[b'x'; 50], half).is_err());
        // Also when the file had half a line already.
        log.file.write_all(b"{").unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        assert!(log.append(before + 1, &[b'x'; 50], half).is_err());
        log.add(&said(1)).unwrap();
        log.add(&said(2)).unwrap();
        assert_eq!(page(d.path(), &key, before).unwrap().0, [&said(1), &Line::Full { at: NOW }].map(json));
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
        let (resume, end) = (Line::Resume { at: NOW, by: None, convo: None, cmd: None }, Line::End { at: NOW, how: "exited".into(), by: None });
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
    fn page_within_stops_at_max() {
        let d = tempfile::tempdir().unwrap();
        let key = claim(d.path(), NOW).unwrap();
        let mut log = Log::open(d.path(), &key).unwrap();
        let want: Vec<Value> = (0..100)
            .map(|n| {
                let l = Line::Prog { at: NOW + n, prog: "x".repeat(1000) };
                log.add(&l).unwrap();
                json(&l)
            })
            .collect();
        let (mut got, mut next) = page_within(d.path(), &key, 0, 48 << 10).unwrap();
        assert!(got.len() <= 48 && next.is_some(), "{} {next:?}", got.len());
        while let Some(from) = next {
            let (lines, n) = page_within(d.path(), &key, from, 48 << 10).unwrap();
            assert!(!lines.is_empty() && lines.len() <= 48, "{}", lines.len());
            got.extend(lines);
            next = n;
        }
        assert!(got == want, "{} lines of {}", got.len(), want.len());
        // A page begins where any of its lines does.
        let (with, _) = page_with_starts(d.path(), &key, 0, 48 << 10).unwrap();
        for (n, (at, l)) in with.iter().enumerate() {
            assert_eq!((&page_within(d.path(), &key, *at, 48 << 10).unwrap().0[0], l), (&want[n], &want[n]), "{at}");
        }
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
        let (rows, above) = e.plain();
        shot(rows, above)
    }

    /// [`shot`] of rows that no emulator wrapped.
    fn kept(rows: &str) -> String {
        shot(rows.split('\n').map(|r| (r.to_string(), false)).collect(), 0).0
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
        let behind = |n| format!("{}end", "x\r\n".repeat(n));
        let want = |first: &str, n| (format!("{first}\n{}end", "x\n".repeat(n)), false);
        // Wrapped by the emulator, and broken by the program.
        assert_eq!(seen(80, &format!("one\r\nKEY={}\r\n{}", secret(), behind(22))), want("‹密钥›", 22));
        let key = api_key();
        let (a, b) = key.split_at(70);
        assert_eq!(seen(80, &format!("one\r\n  KEY={a}\r\n  {b} it is\r\n{}", behind(22))), want("  ‹密钥› it is", 22));
        assert_eq!(seen(80, &format!("one\r\n  KEY={a}\r\n  {b}\r\n{}", behind(23))), want("x", 22));
    }

    /// Dim text from the cursor on is left out, and so is what it wrapped to.
    #[test]
    fn a_wrapped_suggestion_leaves_no_piece_of_a_secret() {
        let text = format!("one\r\n$ \x1b[90mexport KEY={}\x1b[0m\x1b[A\r\x1b[2C", secret());
        assert_eq!(seen(80, &text), ("one\n$".into(), false));
        assert_eq!(seen(40, &text.replace("\x1b[A", "\x1b[3A")), ("one\n$".into(), false));
    }

    /// Letters and digits, no 8 of them twice.
    fn random(len: usize, n: u32) -> String {
        random_of(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789", len, n)
    }

    fn random_of(chars: &[u8], len: usize, mut n: u32) -> String {
        let mut next = || {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            char::from(chars[(n >> 16) as usize % chars.len()])
        };
        (0..len).map(|_| next()).collect()
    }

    /// Of 108 characters, as Anthropic's are.
    fn api_key() -> String {
        format!("sk-ant-api03-{}", random(95, 7))
    }

    /// The first 8 characters of `key` in a row that are in `text`.
    fn piece<'a>(key: &'a str, text: &str) -> Option<&'a str> {
        (0..=key.len() - 8).map(|i| &key[i..i + 8]).find(|p| text.contains(p))
    }

    /// How programs draw the row `n` of a text.
    type Layout = fn(usize, &str) -> String;
    const LAYOUTS: [(&str, Layout); 17] = [
        ("bare", |_, s| s.into()),
        ("indented", |_, s| format!("  {s}")),
        ("box", |_, s| format!("│ {s} │")),
        ("heavy box", |_, s| format!("┃  {s}  ┃")),
        ("ASCII box", |_, s| format!("| {s} |")),
        ("bar", |_, s| format!("▌ {s}")),
        ("added", |_, s| format!("+ {s}")),
        ("removed", |_, s| format!("- {s}")),
        ("quoted", |_, s| format!("> {s}")),
        ("prompt", |n, s| format!("│ {} {s} │", if n == 0 { '>' } else { ' ' })),
        ("numbers", |n, s| format!("{:>4} {s}", n + 8)),
        ("numbers of lines", |n, s| if n == 0 { format!("{:>4} {s}", 8) } else { format!("     {s}") }),
        ("diff", |n, s| format!("{:>4} │ + {s}", n + 8)),
        ("pane to the right", |n, s| format!("{s} │ src/file{n}.rs")),
        ("column to the right", |n, s| format!("  {s}  Some1 of {n} files")),
        ("pane to the left", |n, s| format!("src/file{n}.rs   │ {s}")),
        ("panes on both sides", |n, s| format!("│ file{n} │ + {s} │ x{n}  Other2 text │")),
    ];

    /// A program that breaks lines itself leaves no mark that a row goes on.
    #[test]
    fn a_broken_secret_leaves_no_piece_in_any_layout() {
        let password = format!("p{}/{}#{}", random(20, 3), random(20, 4), random(20, 5));
        let secrets = [
            ("KEY=", api_key(), " it is"),
            ("-H 'Authorization: Bearer ", random(70, 1), "' it is"),
            ("Authorization: Basic ", random(70, 2) + "==", ""),
            ("{\"authorization\":\"", random(70, 6), "\"}"),
            ("git clone https://someone:", random(60, 8), "@h.example/x.git it is"),
            ("URL=postgres://someone:", password, "@db:5432/x"),
        ];
        for (layout, draw) in LAYOUTS {
            for (name, secret, behind) in &secrets {
                for width in [37, 58] {
                    // So every place in it is at the end of a row once.
                    for before in 0..width {
                        let text = format!("{}{name}{secret}{behind}", "x".repeat(before.max(1) - 1) + &" ".repeat(before.min(1)));
                        let rows = (0..text.len()).step_by(width).map(|i| &text[i..text.len().min(i + width)]);
                        let drawn: Vec<String> = rows.enumerate().map(|(n, r)| draw(n, &format!("{r:width$}"))).collect();
                        // The widest text there is, and not nearly.
                        for other in ["above", &"wide ".repeat(30)] {
                            let text = kept(&format!("{other}\n\n{}\n\nthe end", drawn.join("\n")));
                            assert_eq!(piece(secret, &text), None, "{layout}, {width}, {before}:\n{text}");
                            assert!(text.contains("‹密钥›") && text.ends_with("\n\nthe end"), "{text}");
                        }
                    }
                }
            }
        }
    }

    /// `text` in rows of at most `width`, broken behind blanks, hyphens and dots, and anywhere in what is still too long.
    fn broken_at_marks(text: &str, width: usize) -> Vec<String> {
        let mut rows = vec![String::new()];
        for word in text.split_inclusive([' ', '-', '.']) {
            if rows[rows.len() - 1].len() + word.trim_end().len() > width {
                rows.push(String::new());
            }
            for c in word.chars() {
                if rows[rows.len() - 1].len() == width {
                    rows.push(String::new());
                }
                rows.last_mut().unwrap().push(c);
            }
        }
        rows
    }

    /// The rows end anywhere, not only where there is no place for more.
    #[test]
    fn a_secret_broken_behind_hyphens_and_dots_leaves_no_piece() {
        assert_eq!(broken_at_marks("KEY=sk-ant-0123456789", 8), ["KEY=sk-", "ant-", "01234567", "89"]);
        let url_safe = |len, n| random_of(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", len, n);
        for n in 0..12 {
            let secrets = [
                ("KEY=", format!("sk-ant-api03-{}", url_safe(95, n)), ""),
                ("the key is ", format!("sk-proj-{}", url_safe(156, 100 + n)), " and more"),
                ("curl -H 'Authorization: Bearer ", format!("eyJ{}.eyJ{}.{}", url_safe(33, 200 + n), url_safe(120, 300 + n), url_safe(43, 400 + n)), "' https://h"),
            ];
            for (name, secret, behind) in &secrets {
                for width in 40..120 {
                    let rows = broken_at_marks(&format!("{name}{secret}{behind}"), width);
                    for (layout, draw) in LAYOUTS.into_iter().filter(|(l, _)| ["bare", "box", "pane to the right"].contains(l)) {
                        let drawn: Vec<String> = rows.iter().enumerate().map(|(n, r)| draw(n, &format!("{r:width$}"))).collect();
                        for other in ["above", &"wide ".repeat(30)] {
                            let text = kept(&format!("{other}\n\n{}\n\nthe end", drawn.join("\n")));
                            assert_eq!(piece(secret, &text), None, "{layout}, {width}:\n{}\n{text}", drawn.join("\n"));
                        }
                    }
                }
            }
        }
    }

    /// As vim does with `set number`: it fills the row, and the next one begins with the blanks below the number.
    #[test]
    fn a_wrapped_row_may_have_an_edge() {
        let key = api_key();
        for edge in ["    ", "  │ ", "│", "  "] {
            for before in 1..70 {
                let text = format!("  1 {} {key}", "x".repeat(before));
                let (first, rest) = text.split_at(80);
                let (text, _) = seen(80, &format!("{first}{edge}{rest} it is\r\nnext"));
                assert_eq!(piece(&key, &text), None, "{before} {text}");
                assert!(text.ends_with(" it is\nnext"), "{text}");
            }
        }
    }

    #[test]
    fn the_rows_of_a_broken_secret_stay() {
        let key = api_key();
        let box_of = |a: &str, b: &str, c: &str| format!("╭────╮\n│ > {a} │\n│   {b} │\n│   {c} │\n╰────╯\nnext");
        let text = kept(&box_of(&key[..50], &key[50..100], &format!("{} is it", &key[100..])));
        assert_eq!(text, box_of("‹密钥›", "‹密钥›", "‹密钥› is it"));
        // The last row of the terminal's own width, whose rest is a single character.
        let mut e = Emu::new(107, 5);
        e.feed(format!("{}\r\n{}\r\n\r\nnext", &key[..107], &key[107..]).as_bytes());
        assert_eq!(shot(e.plain().0, 0).0, "‹密钥›\n‹密钥›\n\nnext");
        // Beside other text.
        let panes = |a: &str, b: &str, c: &str| format!("a.rs  │ KEY={a} │ 1 Open1234\nb.rs  │ {b} │ 2 Shut1234\nc.rs  │ {c} it is │ 3");
        assert_eq!(kept(&panes(&key[..46], &key[46..96], &key[96..])), panes("‹密钥›", "‹密钥›", "‹密钥›"));
    }

    /// The names are not as wide as the secret above them, so at most one is taken for its rest.
    #[test]
    fn a_list_behind_a_secret_stays() {
        let list = "src/Main2.java\nsrc/Other3.java\nREADME2.md\nCargo123.toml\n";
        let text = kept(&format!("{}\nKEY={}\n{list}", "wide ".repeat(30), api_key()));
        assert!(text.ends_with(list.split_once('\n').unwrap().1.trim_end()), "{text}");
    }

    #[test]
    fn a_list_of_settings_keeps_its_names() {
        let key = api_key();
        for above in ["above".into(), "wide".repeat(50)] {
            let list = |a: &str, b: &str| format!("{above}\nA={a}\nOPENAI_ORG=org-x1\nB2_Key_Name={b}\nDEBUG=true\nURL=\"http://h\"");
            assert_eq!(kept(&list(&key, &key)), list("‹密钥›", "‹密钥›"));
        }
    }

    #[test]
    fn prose_behind_a_secret_stays() {
        let text = |key: &str, next: &str| format!("{}end\nSet it to {key}\n{next}", "wide ".repeat(10));
        let stays = |next: &str| kept(&text("sk-0123456789ab", next)) == text("‹密钥›", next);
        assert!(stays("and restart the service afterwards."));
        assert!(stays("afterwards restart it"));
        assert!(stays("Port8080: the one it listens on"));
        assert!(stays("- restart the service"));
        assert!(stays("重启服务"));
        // This could be the rest of it.
        assert!(!stays("Ab3dEf9hIj"));
    }

    #[test]
    fn a_secret_at_the_end_of_a_full_row_goes_on() {
        let row = |s: &str, on: bool| (s.to_string(), on);
        for (before, full) in [(26, true), (22, true), (21, false), (5, false)] {
            let before = "y".repeat(before);
            // A line of two rows is not as wide as both.
            let rows = vec![row(&"x".repeat(40), true), row("xx", false), row(&format!("{before} sk-0123456789"), false), row("ab it is", false)];
            let want = format!("{}\n{before} ‹密钥›\n{} it is", "x".repeat(42), if full { "‹密钥›" } else { "ab" });
            assert_eq!(shot(rows, 0), (want, false));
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
            let (text, cut) = shot(vec![("x".repeat(500), false), (format!("{} {}", secret(), "y".repeat(behind)), false)], 0);
            assert!(cut && text.len() <= MAX_TEXT && !text.contains('Q') && !text.contains("sk-"), "{behind}");
        }
    }

    #[test]
    fn a_character_at_the_16_kb_cut_is_whole() {
        for end in ["", "a", "ab"] {
            let all = format!("{}{end}", "中".repeat(MAX_TEXT));
            let (text, cut) = shot(vec![(all.clone(), false)], 0);
            assert!(cut && all.ends_with(&text) && (MAX_TEXT - 2..=MAX_TEXT).contains(&text.len()), "{}", text.len());
        }
        let all = "x".repeat(MAX_TEXT);
        assert_eq!(shot(vec![(all.clone(), false)], 0), (all, false));
    }

    #[test]
    fn the_last_200_lines_are_kept() {
        let rows = |n: usize| (0..n).map(|i| (i.to_string(), false)).collect::<Vec<_>>();
        let (text, cut) = shot(rows(250), 0);
        assert_eq!(text.lines().collect::<Vec<_>>(), (50..250).map(|i| i.to_string()).collect::<Vec<_>>());
        assert!(cut);
        // Blank ones at the end do not count.
        let blank = [(String::new(), false), ("  ".into(), true), (String::new(), false)];
        let (text, cut) = shot(rows(200).into_iter().chain(blank.clone()).collect(), 0);
        assert!(text.starts_with("0\n1\n") && text.ends_with("\n199") && !cut);
        // Nor does a wrapped one count twice.
        let (text, cut) = shot((0..400).map(|i| ("x".into(), i % 2 == 0)).collect(), 0);
        assert_eq!((text, cut), (vec!["xx"; 200].join("\n"), false));
        assert_eq!(shot(blank.to_vec(), 0), (String::new(), false));
        assert_eq!(shot(vec![], 0), (String::new(), false));
        // Those above the screen are not kept, nor missed.
        let (text, cut) = shot(rows(250), 50);
        assert!(text.starts_with("50\n51\n") && text.ends_with("\n249") && !cut);
        assert_eq!(shot(rows(5), 5), (String::new(), false));
    }
}
