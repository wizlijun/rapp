//! Previews of pictures and videos handed over here, for a phone or tablet elsewhere (spec §18): made when one is first
//! asked for, one at a time and at a low priority, and kept in `local/previews/` until the original changes. Only a Mac
//! makes them (`MacConvert`); elsewhere every answer is `no preview`.

use super::local::{here, in_time, now_ms, open, open_file, Open};
use super::serve::{hand, reply, Line, Out, ANSWER_WAIT};
use super::store;
use crate::peer::log_request;
use crate::state::{Peer, State};
use rapp_conn::res::preview::{kind_of, Kind, NO_PREVIEW};
use rapp_conn::Pipe;
use rapp_net::line::{err, ok};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// What makes previews on this device. Every call blocks, and ends by `until`.
pub trait Convert: Send + Sync {
    /// The pixels of the picture at `src`.
    fn image_size(&self, src: &Path) -> Result<(u32, u32), String>;
    /// `src` as a JPEG of quality 85 at `dst`, `longest` pixels on its longer side (None: of the same size).
    fn image(&self, src: &Path, dst: &Path, longest: Option<u32>, until: Instant) -> Result<(), String>;
    /// `src` as a smaller MP4 at `dst`; `pct` is told how far it is.
    fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String>;
}

/// How long one preview may take from its turn, and how much the kept ones may take up together.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub wait: Duration,
    pub most: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { wait: Duration::from_secs(10 * 60), most: 2 << 30 }
    }
}

/// What another device that asks for a preview is told.
#[derive(Debug)]
pub enum Answer {
    /// The preview, open; `w`/`h`: its pixels, where known.
    Ready { file: File, size: u64, w: Option<u32>, h: Option<u32> },
    /// It is being made (`ahead` 0), or waits behind `ahead` others.
    Making { pct: u8, ahead: u32 },
    /// A preview would not be much smaller: the original is to be got.
    Original,
    /// None can be made.
    Cannot,
}

/// Originals smaller than these are their own previews.
const IMAGE_FROM: u64 = 1 << 20;
const VIDEO_FROM: u64 = 10 << 20;

/// The longest the short side of a picture's preview is, and the most pixels it has (spec §18 3).
const SHORT_SIDE: u64 = 1536;
const PIXELS: f64 = 12_000_000.0;

/// How much of a video preview's `moov` box is read to find its pixels.
const MOOV_MOST: u64 = 4 << 20;

/// The previews of this device: the queue of those being made and what it knows of the ones it could not make.
pub struct Previews(Arc<Mutex<Inner>>);

struct Inner {
    convert: Option<Arc<dyn Convert>>,
    limits: Limits,
    /// The one being made first, then those that wait.
    queue: VecDeque<Arc<Job>>,
    /// How far the first one is.
    pct: u8,
    /// A worker takes them from the queue.
    working: bool,
    /// The versions (size, time) of originals that no preview could be made of, by its place: until the file changes or the
    /// service restarts.
    failed: HashMap<PathBuf, (u64, u64)>,
}

/// One preview to make.
struct Job {
    /// Where it goes: `<root>/<below(path)>.<ext>`.
    at: PathBuf,
    root: PathBuf,
    kind: Kind,
    /// The original as `open` gave it. The converter reads `path`, which has to be this very file before and after.
    file: File,
    path: PathBuf,
    size: u64,
    mtime: u64,
}

impl Default for Previews {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        let convert: Option<Arc<dyn Convert>> = Some(Arc::new(MacConvert));
        #[cfg(target_os = "linux")]
        let convert: Option<Arc<dyn Convert>> = LinuxConvert::detect().map(|c| Arc::new(c) as Arc<dyn Convert>);
        #[cfg(windows)]
        let convert: Option<Arc<dyn Convert>> = Some(Arc::new(super::preview_win::WinConvert));
        #[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
        let convert = None;
        Previews::with(convert, Limits::default())
    }
}

impl Previews {
    pub fn with(convert: Option<Arc<dyn Convert>>, limits: Limits) -> Previews {
        let inner = Inner { convert, limits, queue: VecDeque::new(), pct: 0, working: false, failed: HashMap::new() };
        Previews(Arc::new(Mutex::new(inner)))
    }

    /// Puts another converter and limits into the previews of a service a test has started.
    #[cfg(test)]
    pub fn use_for_tests(&self, convert: Option<Arc<dyn Convert>>, limits: Limits) {
        let mut i = lock(&self.0);
        (i.convert, i.limits) = (convert, limits);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        lock(&self.0)
    }

    /// The preview of `src` kept in `root` (`local/previews`), or what there is instead. One that is neither kept nor being
    /// made is put in the queue.
    pub async fn answer(&self, root: &Path, src: &Open) -> Answer {
        let Some((kind, path)) = src.path.to_str().and_then(|p| Some((kind_of(p)?, p))) else { return Answer::Cannot };
        if self.lock().convert.is_none() {
            return Answer::Cannot;
        }
        let from = if kind == Kind::Image { IMAGE_FROM } else { VIDEO_FROM };
        if src.size < from {
            return Answer::Original;
        }
        let Some(at) = place(root, path, kind) else { return Answer::Cannot };
        let (look, version) = (at.clone(), (src.size, src.mtime));
        match tokio::task::spawn_blocking(move || kept(&look, version)).await {
            Ok(Some(kept)) => return kept,
            Ok(None) => {}
            Err(_) => return Answer::Cannot,
        }
        let mut i = self.lock();
        if i.failed.get(&at) == Some(&version) {
            return Answer::Cannot;
        }
        let ahead = match i.queue.iter().position(|j| j.at == at) {
            Some(n) => n,
            None => {
                let Ok(file) = src.file.try_clone() else { return Answer::Cannot };
                let job = Job { at, root: root.to_path_buf(), kind, file, path: src.path.clone(), size: src.size, mtime: src.mtime };
                i.queue.push_back(Arc::new(job));
                if !std::mem::replace(&mut i.working, true) {
                    let inner = self.0.clone();
                    tokio::task::spawn_blocking(move || work(&inner));
                }
                i.queue.len() - 1
            }
        };
        Answer::Making { pct: if ahead == 0 { i.pct } else { 0 }, ahead: ahead as u32 }
    }
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

/// Makes what is in the queue, one after the other, and ends once it is empty.
fn work(inner: &Mutex<Inner>) {
    loop {
        let (job, convert, limits) = {
            let mut i = lock(inner);
            match (i.queue.front().cloned(), i.convert.clone()) {
                (Some(job), Some(convert)) => (job, convert, i.limits),
                _ => {
                    i.queue.clear();
                    i.working = false;
                    return;
                }
            }
        };
        let pct = |p: u8| lock(inner).pct = p;
        let made = std::panic::catch_unwind(AssertUnwindSafe(|| make(&job, &*convert, limits, &pct))).unwrap_or(Err("failed"));
        let mut i = lock(inner);
        if made.is_ok() {
            i.failed.remove(&job.at);
        } else {
            i.failed.insert(job.at.clone(), (job.size, job.mtime));
        }
        i.queue.pop_front();
        i.pct = 0;
    }
}

/// Where the preview of the file at `path` is kept: its path below `root`, and the end of the preview's name.
fn place(root: &Path, path: &str, kind: Kind) -> Option<PathBuf> {
    // Windows `canonicalize` prefixes local drive paths with `\\?\`; strip it so `store::below` maps `C:\...` to `C/...`.
    let clean = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut name = store::below(clean).ok()?.into_os_string();
    name.push(".");
    name.push(kind.ext());
    Some(root.join(name))
}

/// What is known of the preview at `at`, beside it: the original's size and time, the preview's pixels, or that the original
/// is to be got.
fn json_of(at: &Path) -> PathBuf {
    let mut p = at.as_os_str().to_os_string();
    p.push(".json");
    p.into()
}

/// Where the preview at `at` is made. The converters take what to make from the end of the name.
fn part_of(at: &Path, kind: Kind) -> PathBuf {
    let mut p = at.as_os_str().to_os_string();
    p.push(".part.");
    p.push(kind.ext());
    p.into()
}

/// What the `.json` of a preview says.
struct Meta {
    size: u64,
    mtime: u64,
    w: Option<u32>,
    h: Option<u32>,
    original: bool,
}

fn meta_of(at: &Path) -> Option<Meta> {
    let (f, m) = open_file(&json_of(at)).ok()?;
    if m.len() > 4096 {
        return None;
    }
    let v: Value = serde_json::from_reader(f).ok()?;
    let side = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
    Some(Meta { size: v["size"].as_u64()?, mtime: v["mtime"].as_u64()?, w: side("w"), h: side("h"), original: v["original"] == true })
}

/// The preview at `at` of the original of this `version` (size, time), if it is kept. Its `.json` gets the time it was used.
fn kept(at: &Path, version: (u64, u64)) -> Option<Answer> {
    let meta = meta_of(at).filter(|m| (m.size, m.mtime) == version)?;
    let answer = if meta.original {
        Answer::Original
    } else {
        let (file, m) = open_file(at).ok()?;
        Answer::Ready { file, size: m.len(), w: meta.w, h: meta.h }
    };
    let _ = stamp(&json_of(at), SystemTime::now());
    Some(answer)
}

/// Gives the regular file at `path` this time. It is opened to write, as Windows wants for that; a link is not followed.
fn stamp(path: &Path, time: SystemTime) -> std::io::Result<()> {
    let mut opts = File::options();
    opts.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let f = opts.open(path)?;
    if !f.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    f.set_modified(time)
}

/// Whether the file at the job's path is still the one `open` gave: no link, the same file, of the same size and time.
fn same_file(job: &Job) -> Result<(), &'static str> {
    let (now, held) = (fs::symlink_metadata(&job.path), job.file.metadata());
    let (Ok(now), Ok(held)) = (now, held) else { return Err("changed") };
    let version = |m: &fs::Metadata| (m.len(), store::mtime_ms(m)) == (job.size, job.mtime);
    (now.is_file() && version(&now) && version(&held) && same_inode(&now, &held)).then_some(()).ok_or("changed")
}

#[cfg(unix)]
fn same_inode(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    use std::os::unix::fs::MetadataExt;
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

#[cfg(not(unix))]
fn same_inode(_: &fs::Metadata, _: &fs::Metadata) -> bool {
    true
}

/// What came of a conversion.
enum Made {
    /// Its pixels, where known.
    Preview(Option<(u32, u32)>),
    /// It is not much smaller than the original.
    Original,
}

/// Makes the preview of `job` and keeps it, or keeps that the original is to be got, and the oldest go while they take up
/// more than `limits.most`. The preview is renamed into its place with the original's time, which is what the other device
/// is told, and its `.json` is written last. `Err`: no preview of this version.
fn make(job: &Job, convert: &dyn Convert, limits: Limits, pct: &(dyn Fn(u8) + Sync)) -> Result<(), &'static str> {
    let until = Instant::now() + limits.wait;
    // It was asked for again while it was being made. A `.json` whose preview is not there is left over, and made anew.
    if meta_of(&job.at).is_some_and(|m| (m.size, m.mtime) == (job.size, job.mtime) && (m.original || job.at.is_file())) {
        return Ok(());
    }
    same_file(job)?;
    store::private_dir(&job.root).map_err(|_| "cannot write")?;
    fs::create_dir_all(job.at.parent().ok_or("bad name")?).map_err(|_| "cannot write")?;
    // What is there is of another version.
    let _ = fs::remove_file(&job.at);
    let _ = fs::remove_file(json_of(&job.at));
    let part = part_of(&job.at, job.kind);
    let _ = fs::remove_file(&part);
    let meta = converted(job, convert, &part, until, pct).and_then(|made| match made {
        Made::Original => Ok(json!({"size": job.size, "mtime": job.mtime, "original": true})),
        Made::Preview(sides) => {
            stamp(&part, UNIX_EPOCH + Duration::from_millis(job.mtime)).map_err(|_| "cannot write")?;
            fs::rename(&part, &job.at).map_err(|_| "cannot write")?;
            let mut meta = json!({"size": job.size, "mtime": job.mtime});
            if let Some((w, h)) = sides {
                (meta["w"], meta["h"]) = (json!(w), json!(h));
            }
            Ok(meta)
        }
    });
    let _ = fs::remove_file(&part);
    let meta = meta?;
    // Before the preview can be found: once it is, what it leaves is there.
    prune(&job.root, limits.most, &job.at);
    if fs::write(json_of(&job.at), meta.to_string()).is_err() {
        let _ = fs::remove_file(&job.at);
        return Err("cannot write");
    }
    Ok(())
}

/// The original of `job` converted into `part`.
fn converted(job: &Job, convert: &dyn Convert, part: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<Made, &'static str> {
    // What a converter says has paths in it.
    let sides = match job.kind {
        Kind::Image => {
            let (w, h) = convert.image_size(&job.path).map_err(|_| "failed")?;
            let longest = scale(w, h);
            convert.image(&job.path, part, longest, until).map_err(|_| "failed")?;
            Some(longest.map_or((w, h), |z| scaled(w, h, z)))
        }
        Kind::Video => {
            convert.video(&job.path, part, until, pct).map_err(|_| "failed")?;
            mp4_sides(part)
        }
    };
    if Instant::now() > until {
        return Err("too long");
    }
    // What it read may have been another file, and nothing of that may leave this device.
    same_file(job)?;
    let made = fs::symlink_metadata(part).ok().filter(|m| m.is_file() && m.len() > 0).ok_or("nothing made")?;
    if made.len().saturating_mul(10) >= job.size.saturating_mul(7) {
        return Ok(Made::Original);
    }
    Ok(Made::Preview(sides.filter(|(w, h)| *w > 0 && *h > 0)))
}

/// Removes the previews used longest ago, each with its `.json`, until all in `root` take up at most `most`; never `made`.
/// A link in there is neither followed nor counted.
fn prune(root: &Path, most: u64, made: &Path) {
    let mut found = Vec::new();
    files_in(root, &mut found);
    let mut total: u64 = found.iter().map(|(_, len, _)| len).sum();
    if total <= most {
        return;
    }
    // By preview: its files, what they take up, when it was last used, and whether that is its `.json`'s time.
    let mut sets: HashMap<PathBuf, (Vec<PathBuf>, u64, SystemTime, bool)> = HashMap::new();
    for (path, len, time) in found {
        let json = path.extension().is_some_and(|e| e == "json");
        let set = sets.entry(if json { path.with_extension("") } else { path.clone() }).or_insert((Vec::new(), 0, UNIX_EPOCH, false));
        set.0.push(path);
        set.1 += len;
        if json {
            (set.2, set.3) = (time, true);
        } else if !set.3 {
            set.2 = set.2.max(time);
        }
    }
    let mut sets: Vec<_> = sets.into_iter().filter(|(at, _)| at != made).map(|(_, set)| set).collect();
    sets.sort_by_key(|set| set.2);
    for (paths, len, ..) in sets {
        if total <= most {
            break;
        }
        for p in &paths {
            let _ = fs::remove_file(p);
        }
        total = total.saturating_sub(len);
        let mut dir = paths[0].parent();
        while let Some(d) = dir.filter(|d| *d != root && d.starts_with(root) && fs::remove_dir(d).is_ok()) {
            dir = d.parent();
        }
    }
}

/// The regular files below `dir`: path, size and time. Links are not followed.
fn files_in(dir: &Path, found: &mut Vec<(PathBuf, u64, SystemTime)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        match fs::symlink_metadata(&path) {
            Ok(m) if m.is_dir() => files_in(&path, found),
            Ok(m) if m.is_file() => found.push((path, m.len(), m.modified().unwrap_or(UNIX_EPOCH))),
            _ => {}
        }
    }
}

/// The `-Z` of `sips` for a picture of `w`×`h`: its longer side once the short side is at most `SHORT_SIDE` and it has at
/// most `PIXELS`. None: it is not made smaller.
pub fn scale(w: u32, h: u32) -> Option<u32> {
    let (short, long) = (u64::from(w.min(h)), u64::from(w.max(h)));
    if short == 0 {
        return None;
    }
    let by_short = long * SHORT_SIDE / short;
    let by_pixels = (long as f64 * (PIXELS / (short * long) as f64).sqrt()).floor() as u64;
    let z = by_short.min(by_pixels);
    (z < long).then(|| z.max(1) as u32)
}

/// The pixels of a picture of `w`×`h` made `z` on its longer side.
pub(super) fn scaled(w: u32, h: u32, z: u32) -> (u32, u32) {
    let side = |short: u32, long: u32| ((u64::from(short) * u64::from(z) + u64::from(long) / 2) / u64::from(long)).max(1) as u32;
    if w >= h {
        (z, side(h, w))
    } else {
        (side(w, h), z)
    }
}

/// The pixels in what `sips -g pixelWidth -g pixelHeight` prints.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn sips_size(out: &str) -> Option<(u32, u32)> {
    let find = |key: &str| out.lines().find_map(|l| l.trim().strip_prefix(key)?.trim().parse::<u32>().ok()).filter(|n| *n > 0);
    Some((find("pixelWidth:")?, find("pixelHeight:")?))
}

/// The last line `<name> progress:  40.00% complete` that `avconvert --progress` printed, as a whole percentage.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn avconvert_pct(chunk: &str) -> Option<u8> {
    chunk.split(['\r', '\n']).rev().find_map(|l| {
        let n = l.split_once("progress:")?.1.trim().strip_suffix("% complete")?;
        Some(n.trim().parse::<f64>().ok()?.clamp(0.0, 100.0) as u8)
    })
}

/// The header of the MP4 box at the start of `b`: its length, and the size of the box. `left`: how far its container goes on.
fn box_head(b: &[u8], left: u64) -> Option<(usize, u64)> {
    let n = |r: std::ops::Range<usize>| b.get(r).map(|s| s.iter().fold(0u64, |a, x| a << 8 | u64::from(*x)));
    let (head, size) = match n(0..4)? {
        1 => (16, n(8..16)?),
        0 => (8, left),
        size => (8, size),
    };
    (size >= head as u64).then_some((head, size))
}

/// The boxes in `bytes` one after the other: type and body. The last may be cut short.
fn boxes(bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let (head, size) = box_head(rest, rest.len() as u64)?;
        let end = size.min(rest.len() as u64) as usize;
        let (kind, body) = (rest.get(4..8)?, rest.get(head..end)?);
        rest = &rest[end..];
        Some((kind, body))
    })
}

/// The pixels of the first track of an MP4 that has some, from the `tkhd` of a `trak` in its `moov`.
pub fn mp4_size(bytes: &[u8]) -> Option<(u32, u32)> {
    let (_, moov) = boxes(bytes).find(|(kind, _)| *kind == b"moov")?;
    boxes(moov).filter(|(kind, _)| *kind == b"trak").find_map(|(_, trak)| {
        let (_, tkhd) = boxes(trak).find(|(kind, _)| *kind == b"tkhd")?;
        let at = match tkhd.first()? {
            0 => 76,
            1 => 88,
            _ => return None,
        };
        let side = |i: usize| Some(u32::from_be_bytes(tkhd.get(i..i + 4)?.try_into().ok()?) >> 16);
        Some((side(at)?, side(at + 4)?)).filter(|(w, h)| *w > 0 && *h > 0)
    })
}

/// `mp4_size` of the MP4 at `path`. Its `moov` is looked for among the boxes at the top, wherever it is: `avconvert` writes
/// it behind the picture data.
fn mp4_sides(path: &Path) -> Option<(u32, u32)> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut at = 0;
    while at < len {
        f.seek(SeekFrom::Start(at)).ok()?;
        let mut head = Vec::new();
        (&mut f).take(16).read_to_end(&mut head).ok()?;
        let (_, size) = box_head(&head, len - at)?;
        if head.get(4..8)? == b"moov" {
            let mut moov = Vec::new();
            f.seek(SeekFrom::Start(at)).ok()?;
            (&mut f).take(size.min(MOOV_MOST)).read_to_end(&mut moov).ok()?;
            return mp4_size(&moov);
        }
        at = at.checked_add(size)?;
    }
    None
}

/// `res_preview`: behind the same gate and checks as `res_get`, the head of the preview with `orig` (the original's size) and
/// its pixels, then its bytes from `offset` on; or `{"ok":true,"making":true,"pct","ahead"}` while it is made,
/// `{"ok":true,"original":true}`, `no preview`, or the refusal. Asks that are only told it is being made leave no access
/// record and no line in the trace: the phone asks every second.
pub async fn give(state: &Arc<State>, s: Pipe, peer: &Peer, (term, path): (&str, &str), offset: u64, ui: bool) {
    let ts = now_ms();
    let opened = match crate::term::allowed(state) {
        Err(e) => Err(err(&e)),
        Ok(_) => in_time(ANSWER_WAIT, open(state, term, path, ui, ("out", peer.id.clone()))).await,
    };
    let (head, path, out) = match opened {
        Err(r) => (r, path.to_string(), None),
        Ok(f) => {
            let answer = match here(state) {
                Ok((data, _)) => state.previews.answer(&rapp_net::config::local(&data).join("previews"), &f).await,
                Err(_) => Answer::Cannot,
            };
            let (head, out) = match answer {
                Answer::Making { pct, ahead } => return reply(s, &ok(json!({"making": true, "pct": pct, "ahead": ahead}))).await,
                Answer::Original => (ok(json!({"original": true})), None),
                Answer::Cannot => (err(NO_PREVIEW), None),
                Answer::Ready { file, size, w, h } => {
                    let mut head = ok(json!({"size": size, "mtime": f.mtime, "orig": f.size}));
                    if let (Some(w), Some(h)) = (w, h) {
                        (head["w"], head["h"]) = (json!(w), json!(h));
                    }
                    (head, Some(Out { file, size, mtime: f.mtime }))
                }
            };
            (head, f.path.to_string_lossy().into_owned(), out)
        }
    };
    log_request(state, peer, json!({"op": "res_preview"}), &head);
    let out = out.ok_or(head["error"].as_str().unwrap_or("original"));
    hand(state, s, peer, Line { op: "preview", ts, term, path, ui }, offset, &head, out).await;
}

/// Previews with what every Mac has: `sips` and `avconvert`.
#[cfg(target_os = "macos")]
pub struct MacConvert;

#[cfg(target_os = "macos")]
impl MacConvert {
    const SIPS: &str = "/usr/bin/sips";
    const AVCONVERT: &str = "/usr/bin/avconvert";
    /// How long reading the size of a picture may take.
    const LOOK_WAIT: Duration = Duration::from_secs(60);
    /// The most of what a tool prints that is kept.
    const OUT_MOST: usize = 64 << 10;

    /// What `tool` printed, run with `args` at background priority for CPU and disk; killed at `until`. `seen` is told what
    /// it prints, on either stream, as it comes, from the start of the line it is on. None of it goes into a log: it has
    /// paths in it.
    fn run(tool: &str, args: &[&std::ffi::OsStr], until: Instant, seen: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
        use std::process::{Command, Stdio};
        let mut cmd = Command::new("/usr/sbin/taskpolicy");
        cmd.arg("-b").arg(tool).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| e.kind().to_string())?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        std::thread::scope(|scope| {
            let printed = scope.spawn(move || stdout.map(|s| Self::read(s, seen)).unwrap_or_default());
            scope.spawn(move || stderr.map(|s| Self::read(s, seen)));
            let ended = loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => break Ok(()),
                    Ok(Some(status)) => break Err(status.to_string()),
                    Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
                    Ok(None) => break Err("too long".to_string()),
                    Err(e) => break Err(e.kind().to_string()),
                }
            };
            if ended.is_err() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let printed = printed.join().unwrap_or_default();
            ended.map(|()| printed)
        })
    }

    /// What comes out of `out` until it ends, at most `OUT_MOST` of it; `seen` as in `run`.
    fn read(mut out: impl Read, seen: &(dyn Fn(&str) + Sync)) -> String {
        let (mut all, mut line, mut buf) = (String::new(), String::new(), [0; 4096]);
        while let Ok(n @ 1..) = out.read(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]);
            if all.len() < Self::OUT_MOST {
                all.push_str(&text);
            }
            line.push_str(&text);
            seen(&line);
            match line.rfind(['\r', '\n']) {
                Some(end) => drop(line.drain(..=end)),
                None if line.len() > Self::OUT_MOST => line.clear(),
                None => {}
            }
        }
        all
    }
}

#[cfg(target_os = "macos")]
impl Convert for MacConvert {
    fn image_size(&self, src: &Path) -> Result<(u32, u32), String> {
        let args = ["-g", "pixelWidth", "-g", "pixelHeight"].map(std::ffi::OsStr::new);
        let out = Self::run(Self::SIPS, &[&args[..], &[src.as_os_str()]].concat(), Instant::now() + Self::LOOK_WAIT, &|_| {})?;
        sips_size(&out).ok_or_else(|| "no size".to_string())
    }

    fn image(&self, src: &Path, dst: &Path, longest: Option<u32>, until: Instant) -> Result<(), String> {
        let longest = longest.map(|z| z.to_string());
        let mut args = ["-s", "format", "jpeg", "-s", "formatOptions", "85"].map(std::ffi::OsStr::new).to_vec();
        if let Some(z) = &longest {
            args.extend(["-Z", z].map(std::ffi::OsStr::new));
        }
        args.extend([src.as_os_str(), "--out".as_ref(), dst.as_os_str()]);
        Self::run(Self::SIPS, &args, until, &|_| {}).map(drop)
    }

    /// At most 1280×720 H.264, never larger than the original. `Preset1280x720` keeps a high bit rate whatever is shown: a
    /// 4.3 MB HEVC clip came out at 11.8 MB, where `PresetAppleM4V720pHD` made 1.9 MB of it, and 28 MB of a 60 MB 1080p
    /// one (35 MB). That preset writes only `.m4v`, an MP4 by another name: it is written beside `dst` and renamed.
    fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
        let o = std::ffi::OsStr::new;
        let m4v = dst.with_extension("m4v");
        let args = [o("-p"), o("PresetAppleM4V720pHD"), o("-s"), src.as_os_str(), o("-o"), m4v.as_os_str(), o("--progress"), o("--replace")];
        let seen = |text: &str| {
            if let Some(p) = avconvert_pct(text) {
                pct(p);
            }
        };
        let made = Self::run(Self::AVCONVERT, &args, until, &seen).and_then(|_| fs::rename(&m4v, dst).map_err(|e| e.to_string()));
        if made.is_err() {
            let _ = fs::remove_file(&m4v);
        }
        made.map(drop)
    }
}

/// The pixels in what `ffprobe -show_entries stream=width,height -of csv=p=0:s=x` prints (with optional rotation swap).
#[cfg(target_os = "linux")]
fn ffprobe_size(out: &str) -> Option<(u32, u32)> {
    let mut dims = None;
    let mut swap = false;
    for raw in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if dims.is_none() {
            if let Some((w, h)) = raw.split_once('x') {
                if let (Ok(w), Ok(h)) = (w.trim().parse::<u32>(), h.trim().parse::<u32>()) {
                    if w > 0 && h > 0 {
                        dims = Some((w, h));
                        continue;
                    }
                }
            }
        }
        if let Ok(rot) = raw.parse::<i32>() {
            if rot.abs() % 180 == 90 {
                swap = true;
            }
        }
    }
    dims.map(|(w, h)| if swap { (h, w) } else { (w, h) })
}

/// The total duration in microseconds from `ffprobe -show_entries format=duration -of default=nw=1:nk=1`.
#[cfg(target_os = "linux")]
fn ffprobe_duration_us(out: &str) -> Option<u64> {
    out.lines()
        .find_map(|l| l.trim().parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s > 0.0)
        .map(|s| (s * 1_000_000.0) as u64)
        .filter(|us| *us > 0)
}

/// The last percentage from `ffmpeg -progress pipe:1` output (`out_time_us=` / `progress=end`).
#[cfg(target_os = "linux")]
fn ffmpeg_pct(chunk: &str, total_us: u64) -> Option<u8> {
    if total_us == 0 {
        return None;
    }
    chunk.lines().rev().find_map(|l| {
        let l = l.trim();
        if l == "progress=end" {
            return Some(100);
        }
        let us = l.strip_prefix("out_time_us=")?.trim().parse::<i64>().ok()?;
        if us < 0 {
            return None;
        }
        Some(((us as u128 * 100) / u128::from(total_us)).min(100) as u8)
    })
}

/// Previews on Linux / Omarchy with `ffprobe` and `ffmpeg`, run at background CPU priority (`nice -n 10`).
#[cfg(target_os = "linux")]
pub struct LinuxConvert {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    nice: Option<PathBuf>,
}

#[cfg(target_os = "linux")]
impl LinuxConvert {
    const LOOK_WAIT: Duration = Duration::from_secs(60);
    const OUT_MOST: usize = 64 << 10;

    /// Returns `Some` when both `ffmpeg` and `ffprobe` are installed; `None` degrades gracefully to `no preview`.
    pub fn detect() -> Option<Self> {
        Some(Self {
            ffmpeg: Self::find_tool("ffmpeg")?,
            ffprobe: Self::find_tool("ffprobe")?,
            nice: Self::find_tool("nice"),
        })
    }

    fn find_tool(name: &str) -> Option<PathBuf> {
        if let Some(path) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path) {
                let p = dir.join(name);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
        let fallback = PathBuf::from("/usr/bin").join(name);
        fallback.is_file().then_some(fallback)
    }

    fn run(&self, tool: &Path, args: &[&std::ffi::OsStr], until: Instant, seen: &(dyn Fn(&str) + Sync)) -> Result<String, String> {
        use std::process::{Command, Stdio};
        let mut cmd = match &self.nice {
            Some(nice) => {
                let mut c = Command::new(nice);
                c.args(["-n", "10"]).arg(tool);
                c
            }
            None => Command::new(tool),
        };
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().map_err(|e| e.kind().to_string())?;
        let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
        std::thread::scope(|scope| {
            let printed = scope.spawn(move || stdout.map(|s| Self::read(s, seen)).unwrap_or_default());
            scope.spawn(move || stderr.map(|s| Self::read(s, &|_| {})));
            let ended = loop {
                match child.try_wait() {
                    Ok(Some(status)) if status.success() => break Ok(()),
                    Ok(Some(status)) => break Err(status.to_string()),
                    Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(200)),
                    Ok(None) => break Err("too long".to_string()),
                    Err(e) => break Err(e.kind().to_string()),
                }
            };
            if ended.is_err() {
                let _ = child.kill();
                let _ = child.wait();
            }
            let printed = printed.join().unwrap_or_default();
            ended.map(|()| printed)
        })
    }

    fn read(mut out: impl Read, seen: &(dyn Fn(&str) + Sync)) -> String {
        let (mut all, mut line, mut buf) = (String::new(), String::new(), [0; 4096]);
        while let Ok(n @ 1..) = out.read(&mut buf) {
            let text = String::from_utf8_lossy(&buf[..n]);
            if all.len() < Self::OUT_MOST {
                all.push_str(&text);
            }
            line.push_str(&text);
            seen(&line);
            match line.rfind(['\r', '\n']) {
                Some(end) => drop(line.drain(..=end)),
                None if line.len() > Self::OUT_MOST => line.clear(),
                None => {}
            }
        }
        all
    }
}

#[cfg(target_os = "linux")]
impl Convert for LinuxConvert {
    fn image_size(&self, src: &Path) -> Result<(u32, u32), String> {
        let o = std::ffi::OsStr::new;
        let args = [
            o("-v"), o("error"),
            o("-protocol_whitelist"), o("file"),
            o("-select_streams"), o("v:0"),
            o("-show_entries"), o("stream=width,height:stream_side_data=rotation"),
            o("-of"), o("csv=p=0:s=x"),
            src.as_os_str(),
        ];
        let out = self.run(&self.ffprobe, &args, Instant::now() + Self::LOOK_WAIT, &|_| {})?;
        ffprobe_size(&out).ok_or_else(|| "no size".to_string())
    }

    fn image(&self, src: &Path, dst: &Path, longest: Option<u32>, until: Instant) -> Result<(), String> {
        let o = std::ffi::OsStr::new;
        let filter = longest.map(|z| format!("scale=w='min({z},iw)':h='min({z},ih)':force_original_aspect_ratio=decrease"));
        let mut args: Vec<&std::ffi::OsStr> = vec![
            o("-y"), o("-v"), o("error"),
            o("-protocol_whitelist"), o("file"),
            o("-i"), src.as_os_str(),
            o("-frames:v"), o("1"),
        ];
        if let Some(vf) = &filter {
            args.extend([o("-vf"), o(vf)]);
        }
        args.extend([o("-q:v"), o("3"), o("-f"), o("mjpeg"), dst.as_os_str()]);
        self.run(&self.ffmpeg, &args, until, &|_| {}).map(drop)
    }

    fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
        let o = std::ffi::OsStr::new;
        let probe_args = [
            o("-v"), o("error"),
            o("-protocol_whitelist"), o("file"),
            o("-show_entries"), o("format=duration"),
            o("-of"), o("default=nw=1:nk=1"),
            src.as_os_str(),
        ];
        let total_us = self
            .run(&self.ffprobe, &probe_args, Instant::now() + Self::LOOK_WAIT, &|_| {})
            .ok()
            .and_then(|s| ffprobe_duration_us(&s))
            .unwrap_or(0);
        let vf = "scale='min(1280,iw)':'min(720,ih)':force_original_aspect_ratio=decrease,scale='max(2,trunc(iw/2)*2)':'max(2,trunc(ih/2)*2)'";
        let args = [
            o("-y"), o("-v"), o("error"),
            o("-protocol_whitelist"), o("file"),
            o("-i"), src.as_os_str(),
            o("-vf"), o(vf),
            o("-c:v"), o("libx264"),
            o("-preset"), o("veryfast"),
            o("-crf"), o("26"),
            o("-pix_fmt"), o("yuv420p"),
            o("-movflags"), o("+faststart"),
            o("-c:a"), o("aac"),
            o("-b:a"), o("96k"),
            o("-progress"), o("pipe:1"),
            o("-nostats"),
            o("-f"), o("mp4"),
            dst.as_os_str(),
        ];
        let seen = |text: &str| {
            if let Some(p) = ffmpeg_pct(text, total_us) {
                pct(p);
            }
        };
        self.run(&self.ffmpeg, &args, until, &seen).map(drop)
    }
}

/// What makes a preview is tested where previews are made: a Mac, and its parts on Linux. On Windows the paths of the
/// temporary directories (`\\?\C:\…`) are not ones a preview is kept for.
#[cfg(test)]
#[cfg_attr(not(unix), allow(dead_code, unused_imports))]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::sync::Condvar;

    #[test]
    fn scale_table() {
        assert_eq!(scale(4000, 3000), Some(2048));
        assert_eq!(scale(3000, 4000), Some(2048));
        assert_eq!(scale(1170, 12000), Some(11094));
        assert_eq!(scale(3000, 3000), Some(1536));
        for (w, h) in [(1000, 800), (1536, 7000), (1, 100_000), (0, 0), (0, 5000)] {
            assert_eq!(scale(w, h), None, "{w}×{h}");
        }
        // Strips that are scaled: never to 0.
        assert_eq!(scale(1000, 100_000), Some(34641));
        assert_eq!(scale(1, 100_000_000), Some(34_641_016));
        assert_eq!((scaled(4000, 3000, 2048), scaled(1170, 12000, 11094), scaled(1, 100_000_000, 34_641_016)), ((2048, 1536), (1082, 11094), (1, 34_641_016)));
    }

    #[test]
    fn sips_size_table() {
        assert_eq!(sips_size("/p/a.png\n  pixelWidth: 4000\n  pixelHeight: 3000\n"), Some((4000, 3000)));
        for none in ["/p/a.png\n  pixelWidth: 4000\n", "/p/a.png\n  pixelWidth: <nil>\n  pixelHeight: 3000\n", "/p/a.png\n  pixelWidth: 0\n  pixelHeight: 3000\n", ""] {
            assert_eq!(sips_size(none), None, "{none:?}");
        }
    }

    #[test]
    fn avconvert_pct_table() {
        assert_eq!(avconvert_pct("x progress:  40.00% complete"), Some(40));
        assert_eq!(avconvert_pct("x progress:  5.50% complete\rx progress:  12.25% complete"), Some(12));
        assert_eq!(avconvert_pct("x progress:  12.25% complete\nx progress:  1"), Some(12), "the last one that is whole");
        assert_eq!(avconvert_pct("x progress:  100.00% complete\n"), Some(100));
        assert_eq!(avconvert_pct("x progress:  140.00% complete"), Some(100));
        for none in ["Output URL: file:///p/a.mp4", "", "x progress:  ab% complete"] {
            assert_eq!(avconvert_pct(none), None, "{none:?}");
        }
    }

    fn mp4_box(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        [&(body.len() as u32 + 8).to_be_bytes()[..], kind, body].concat()
    }

    /// A track whose `tkhd` of `version` says `w`×`h`.
    fn trak(version: u8, w: u32, h: u32) -> Vec<u8> {
        let at = if version == 0 { 76 } else { 88 };
        let mut body = vec![0; at + 8];
        body[0] = version;
        body[at..at + 4].copy_from_slice(&(w << 16).to_be_bytes());
        body[at + 4..at + 8].copy_from_slice(&(h << 16).to_be_bytes());
        mp4_box(b"trak", &mp4_box(b"tkhd", &body))
    }

    fn movie(traks: &[Vec<u8>]) -> Vec<u8> {
        let moov = [mp4_box(b"mvhd", &[0; 100]), traks.concat()].concat();
        [mp4_box(b"ftyp", b"isom"), mp4_box(b"moov", &moov), mp4_box(b"mdat", &[7; 64])].concat()
    }

    #[test]
    fn mp4_size_table() {
        assert_eq!(mp4_size(&movie(&[trak(0, 1280, 720)])), Some((1280, 720)));
        assert_eq!(mp4_size(&movie(&[trak(1, 720, 1280)])), Some((720, 1280)));
        assert_eq!(mp4_size(&movie(&[trak(0, 0, 0), trak(0, 640, 360)])), Some((640, 360)), "the sound comes first");
        assert_eq!(mp4_size(&[mp4_box(b"ftyp", b"isom"), mp4_box(b"mdat", &[0; 64])].concat()), None);
        let body = [mp4_box(b"mvhd", &[0; 92]), trak(0, 1920, 1080)].concat();
        let wide = [&1u32.to_be_bytes()[..], b"moov", &(16 + body.len() as u64).to_be_bytes(), &body].concat();
        assert_eq!(mp4_size(&wide), Some((1920, 1080)), "a 64-bit size");
        let whole = movie(&[trak(0, 1280, 720)]);
        for n in 0..whole.len() {
            assert!(matches!(mp4_size(&whole[..n]), None | Some((1280, 720))), "cut at {n}");
        }
        let (mut ftyp, mut moov) = (whole.clone(), whole.clone());
        ftyp[0..4].copy_from_slice(&u32::MAX.to_be_bytes());
        moov[12..16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert_eq!((mp4_size(&ftyp), mp4_size(&moov)), (None, Some((1280, 720))), "boxes past the end");
        for odd in [&[0, 0, 0, 4, b'm', b'o', b'o', b'v'][..], &[0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 2], &[0, 0, 0, 0, b'm', b'o', b'o', b'v']] {
            assert_eq!(mp4_size(odd), None, "{odd:?}");
        }
    }

    #[test]
    fn the_size_of_a_video_is_found_behind_its_pictures() {
        let t = tempfile::tempdir().unwrap();
        let m = [mp4_box(b"ftyp", b"isom"), mp4_box(b"mdat", &vec![0; 5 << 20]), mp4_box(b"moov", &trak(0, 1280, 720))].concat();
        fs::write(t.path().join("a.mp4"), m).unwrap();
        assert_eq!(mp4_sides(&t.path().join("a.mp4")), Some((1280, 720)));
        fs::write(t.path().join("b.mp4"), [0; 100]).unwrap();
        assert_eq!(mp4_sides(&t.path().join("b.mp4")), None);
    }

    /// Opened by a test.
    #[derive(Default, Clone)]
    pub(crate) struct Gate(Arc<(Mutex<bool>, Condvar)>);

    impl Gate {
        /// Until it is open; a test that fails before that lets it go after a while.
        pub(crate) fn wait(&self) {
            let (open, cv) = &*self.0;
            let _ = cv.wait_timeout_while(open.lock().unwrap(), Duration::from_secs(20), |o| !*o);
        }

        pub(crate) fn open(&self) {
            *self.0 .0.lock().unwrap() = true;
            self.0 .1.notify_all();
        }
    }

    type During = Box<dyn Fn(&Path, Instant, &(dyn Fn(u8) + Sync)) + Send + Sync>;

    /// A converter that writes `writes` bytes (None: no file at all), or fails. Pictures are 4000×3000. `during` is
    /// called inside each conversion first, with the source, the time it has and how to tell how far it is.
    pub(crate) struct Fake {
        pub(crate) writes: Option<u64>,
        pub(crate) fails: bool,
        pub(crate) during: During,
        calls: AtomicUsize,
        running: AtomicUsize,
        pub(crate) most: AtomicUsize,
    }

    pub(crate) fn fake(writes: Option<u64>) -> Fake {
        Fake { writes, fails: false, during: Box::new(|_, _, _| {}), calls: AtomicUsize::new(0), running: AtomicUsize::new(0), most: AtomicUsize::new(0) }
    }

    impl Fake {
        pub(crate) fn calls(&self) -> usize {
            self.calls.load(SeqCst)
        }

        fn run(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
            self.calls.fetch_add(1, SeqCst);
            self.most.fetch_max(self.running.fetch_add(1, SeqCst) + 1, SeqCst);
            (self.during)(src, until, pct);
            self.running.fetch_sub(1, SeqCst);
            if self.fails {
                return Err(format!("{} is broken", src.display()));
            }
            if let Some(n) = self.writes {
                File::create(dst).and_then(|f| f.set_len(n)).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
    }

    impl Convert for Fake {
        fn image_size(&self, _: &Path) -> Result<(u32, u32), String> {
            Ok((4000, 3000))
        }
        fn image(&self, src: &Path, dst: &Path, _: Option<u32>, until: Instant) -> Result<(), String> {
            self.run(src, dst, until, &|_| {})
        }
        fn video(&self, src: &Path, dst: &Path, until: Instant, pct: &(dyn Fn(u8) + Sync)) -> Result<(), String> {
            self.run(src, dst, until, pct)
        }
    }

    /// A directory for originals, links followed, and the previews' root in it.
    struct Dir {
        _t: tempfile::TempDir,
        at: PathBuf,
        root: PathBuf,
    }

    fn dir() -> Dir {
        let t = tempfile::tempdir().unwrap();
        let at = fs::canonicalize(t.path()).unwrap();
        Dir { root: at.join("previews"), at, _t: t }
    }

    /// A file of `size` bytes (none written).
    fn file_of(dir: &Path, name: &str, size: u64) -> PathBuf {
        let p = dir.join(name);
        File::create(&p).unwrap().set_len(size).unwrap();
        p
    }

    fn opened(path: &Path) -> Open {
        let file = File::open(path).unwrap();
        let m = file.metadata().unwrap();
        Open { file, path: path.into(), size: m.len(), mtime: store::mtime_ms(&m) }
    }

    fn set_mtime(path: &Path, ms: u64) {
        File::options().write(true).open(path).unwrap().set_modified(UNIX_EPOCH + Duration::from_millis(ms)).unwrap();
    }

    /// The answer for `src` once it is no longer being made.
    async fn made(p: &Previews, root: &Path, src: &Open) -> Answer {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match p.answer(root, src).await {
                Answer::Making { .. } if Instant::now() < end => tokio::time::sleep(Duration::from_millis(5)).await,
                a => return a,
            }
        }
    }

    fn files(root: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        files_in(root, &mut found);
        found.into_iter().map(|(p, ..)| p).collect()
    }

    fn previews(f: &Arc<Fake>, limits: Limits) -> Previews {
        Previews::with(Some(f.clone() as Arc<dyn Convert>), limits)
    }

    #[tokio::test]
    async fn small_files_are_their_own_preview() {
        let (d, f) = (dir(), Arc::new(fake(Some(10))));
        let p = previews(&f, Limits::default());
        for (name, size) in [("a.png", (1 << 20) - 1), ("v.mov", (10 << 20) - 1)] {
            let a = p.answer(&d.root, &opened(&file_of(&d.at, name, size))).await;
            assert!(matches!(a, Answer::Original), "{name}: {a:?}");
        }
        assert_eq!(f.calls(), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_preview_is_made_once_and_kept() {
        let (d, f) = (dir(), Arc::new(fake(Some(1000))));
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.png", 6_000_000);
        let a = p.answer(&d.root, &opened(&src)).await;
        assert!(matches!(a, Answer::Making { pct: 0, ahead: 0 }), "{a:?}");
        let a = made(&p, &d.root, &opened(&src)).await;
        assert!(matches!(a, Answer::Ready { size: 1000, w: Some(2048), h: Some(1536), .. }), "{a:?}");
        let at = PathBuf::from(format!("{}.jpg", d.root.join(store::below(src.to_str().unwrap()).unwrap()).display()));
        let mtime = opened(&src).mtime;
        assert_eq!(fs::metadata(&at).map(|m| (m.len(), store::mtime_ms(&m))).unwrap(), (1000, mtime), "with the original's time");
        let meta: Value = serde_json::from_slice(&fs::read(json_of(&at)).unwrap()).unwrap();
        assert_eq!(meta, json!({"size": 6_000_000, "mtime": mtime, "w": 2048, "h": 1536}));
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Ready { size: 1000, .. }));
        assert_eq!(f.calls(), 1);
        // After a restart.
        let f2 = Arc::new(fake(Some(1000)));
        let a = previews(&f2, Limits::default()).answer(&d.root, &opened(&src)).await;
        assert!(matches!(a, Answer::Ready { size: 1000, w: Some(2048), h: Some(1536), .. }), "{a:?}");
        assert_eq!(f2.calls(), 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_json_left_without_its_preview_is_made_again() {
        let (d, f) = (dir(), Arc::new(fake(Some(1000))));
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.png", 6_000_000);
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Ready { .. }));
        let at = place(&d.root, src.to_str().unwrap(), Kind::Image).unwrap();
        fs::remove_file(&at).unwrap();
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Making { .. }));
        let a = made(&p, &d.root, &opened(&src)).await;
        assert!(matches!(a, Answer::Ready { size: 1000, .. }), "{a:?}");
        assert_eq!((f.calls(), fs::metadata(&at).unwrap().len()), (2, 1000));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_changed_file_is_made_again() {
        let (d, f) = (dir(), Arc::new(fake(Some(1000))));
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.png", 6_000_000);
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Ready { .. }));
        set_mtime(&src, 1_700_000_000_123);
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Making { .. }));
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Ready { .. }));
        assert_eq!(f.calls(), 2);
        File::options().write(true).open(&src).unwrap().set_len(6_100_000).unwrap();
        set_mtime(&src, 1_700_000_000_123);
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Making { .. }));
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Ready { .. }));
        assert_eq!(f.calls(), 3);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_preview_not_30_percent_smaller_is_the_original() {
        let (d, f) = (dir(), Arc::new(fake(Some(4_300_000))));
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.png", 6_000_000);
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Original));
        let at = place(&d.root, src.to_str().unwrap(), Kind::Image).unwrap();
        assert_eq!(files(&d.root), [json_of(&at)]);
        let meta: Value = serde_json::from_slice(&fs::read(json_of(&at)).unwrap()).unwrap();
        assert_eq!(meta, json!({"size": 6_000_000, "mtime": opened(&src).mtime, "original": true}));
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Original));
        assert_eq!(f.calls(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_failure_is_no_preview_until_the_file_changes() {
        let (d, f) = (dir(), Arc::new(Fake { fails: true, ..fake(Some(1000)) }));
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.mov", 11 << 20);
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Cannot));
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Cannot));
        assert_eq!(f.calls(), 1);
        set_mtime(&src, 1_700_000_000_123);
        assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Making { .. }));
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Cannot));
        assert_eq!(f.calls(), 2);
        assert_eq!(files(&d.root), Vec::<PathBuf>::new());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_converter_that_writes_nothing_is_no_preview() {
        for writes in [None, Some(0)] {
            let (d, f) = (dir(), Arc::new(fake(writes)));
            let p = previews(&f, Limits::default());
            for (name, size) in [("a.png", 6_000_000), ("a.mp4", 11 << 20)] {
                let a = made(&p, &d.root, &opened(&file_of(&d.at, name, size))).await;
                assert!(matches!(a, Answer::Cannot), "{writes:?} {name}: {a:?}");
            }
            assert_eq!(files(&d.root), Vec::<PathBuf>::new());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn one_past_its_time_is_no_preview() {
        let d = dir();
        let given = Arc::new(Mutex::new(None));
        let seen = given.clone();
        let during: During = Box::new(move |_, until, _| {
            *seen.lock().unwrap() = Some(until);
            std::thread::sleep(until.saturating_duration_since(Instant::now()) + Duration::from_millis(30));
        });
        let f = Arc::new(Fake { during, ..fake(Some(1000)) });
        let p = previews(&f, Limits { wait: Duration::from_millis(50), ..Limits::default() });
        let asked = Instant::now();
        assert!(matches!(made(&p, &d.root, &opened(&file_of(&d.at, "a.png", 6_000_000))).await, Answer::Cannot));
        let until = given.lock().unwrap().unwrap();
        assert!(until >= asked + Duration::from_millis(50) && until < Instant::now(), "from its start");
        assert_eq!(files(&d.root), Vec::<PathBuf>::new());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn one_at_a_time_and_the_queue_is_told() {
        let (d, gate) = (dir(), Gate::default());
        let held = gate.clone();
        let during: During = Box::new(move |_, _, pct| {
            pct(40);
            held.wait();
        });
        let f = Arc::new(Fake { during, ..fake(Some(1000)) });
        let p = previews(&f, Limits::default());
        let srcs = ["a.mov", "b.m4v", "c.mp4"].map(|n| file_of(&d.at, n, 11 << 20));
        let mut first = Vec::new();
        for s in &srcs {
            first.push(p.answer(&d.root, &opened(s)).await);
        }
        assert!(
            matches!(first[..], [Answer::Making { ahead: 0, .. }, Answer::Making { pct: 0, ahead: 1 }, Answer::Making { pct: 0, ahead: 2 }]),
            "{first:?}"
        );
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match p.answer(&d.root, &opened(&srcs[0])).await {
                Answer::Making { pct: 40, ahead: 0 } => break,
                Answer::Making { .. } if Instant::now() < end => tokio::time::sleep(Duration::from_millis(5)).await,
                a => panic!("{a:?}"),
            }
        }
        gate.open();
        for s in &srcs {
            let a = made(&p, &d.root, &opened(s)).await;
            assert!(matches!(a, Answer::Ready { size: 1000, w: None, h: None, .. }), "{a:?}");
        }
        assert_eq!((f.calls(), f.most.load(SeqCst)), (3, 1));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn the_same_file_is_made_once() {
        let (d, gate) = (dir(), Gate::default());
        let held = gate.clone();
        let f = Arc::new(Fake { during: Box::new(move |_, _, _| held.wait()), ..fake(Some(1000)) });
        let p = previews(&f, Limits::default());
        let src = file_of(&d.at, "a.mov", 11 << 20);
        for _ in 0..2 {
            assert!(matches!(p.answer(&d.root, &opened(&src)).await, Answer::Making { ahead: 0, .. }));
        }
        gate.open();
        assert!(matches!(made(&p, &d.root, &opened(&src)).await, Answer::Ready { .. }));
        assert_eq!(f.calls(), 1);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_file_swapped_while_it_is_made_gives_no_preview() {
        for link in [false, true] {
            let d = dir();
            let src = file_of(&d.at, "a.png", 6_000_000);
            let (other, mtime) = (file_of(&d.at, "other.png", 6_000_000), opened(&src).mtime);
            set_mtime(&other, mtime);
            let during: During = Box::new(move |src, _, _| {
                fs::remove_file(src).unwrap();
                if link {
                    std::os::unix::fs::symlink(&other, src).unwrap();
                } else {
                    // Of the same size and time.
                    File::create(src).unwrap().set_len(6_000_000).unwrap();
                    set_mtime(src, mtime);
                }
            });
            let f = Arc::new(Fake { during, ..fake(Some(1000)) });
            let p = previews(&f, Limits::default());
            let a = made(&p, &d.root, &opened(&src)).await;
            assert!(matches!(a, Answer::Cannot), "link {link}: {a:?}");
            assert_eq!(files(&d.root), Vec::<PathBuf>::new(), "link {link}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn pruning_keeps_the_newest_and_stays_inside() {
        let d = dir();
        store::private_dir(&d.root).unwrap();
        let outside = d.at.join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("big.jpg"), vec![1; 100_000]).unwrap();
        fs::write(outside.join("big.jpg.json"), "{}").unwrap();
        set_mtime(&outside.join("big.jpg.json"), 1);
        std::os::unix::fs::symlink(&outside, d.root.join("out")).unwrap();
        std::os::unix::fs::symlink(outside.join("big.jpg"), d.root.join("lone.jpg")).unwrap();
        let f = Arc::new(fake(Some(4000)));
        // Three of them and their `.json`, not four.
        let p = previews(&f, Limits { most: 14_000, ..Limits::default() });
        let srcs = ["a", "b", "c", "d", "e"].map(|n| file_of(&d.at, &format!("{n}.png"), 2 << 20));
        let kept = || srcs.iter().map(|s| place(&d.root, s.to_str().unwrap(), Kind::Image).unwrap()).map(|at| at.exists() && json_of(&at).exists()).collect::<Vec<_>>();
        let pause = || tokio::time::sleep(Duration::from_millis(20));
        for s in &srcs[..3] {
            assert!(matches!(made(&p, &d.root, &opened(s)).await, Answer::Ready { .. }));
            pause().await;
        }
        assert!(matches!(p.answer(&d.root, &opened(&srcs[0])).await, Answer::Ready { .. }));
        pause().await;
        assert!(matches!(made(&p, &d.root, &opened(&srcs[3])).await, Answer::Ready { .. }));
        assert_eq!(kept(), [true, false, true, true, false]);
        pause().await;
        assert!(matches!(made(&p, &d.root, &opened(&srcs[4])).await, Answer::Ready { .. }));
        assert_eq!(kept(), [true, false, false, true, true]);
        assert_eq!(fs::metadata(outside.join("big.jpg")).unwrap().len(), 100_000);
        assert!(outside.join("big.jpg.json").exists());
        assert!(d.root.join("out").symlink_metadata().is_ok() && d.root.join("lone.jpg").symlink_metadata().is_ok());
    }

    #[tokio::test]
    async fn no_converter_no_preview() {
        let d = dir();
        let a = Previews::with(None, Limits::default()).answer(&d.root, &opened(&file_of(&d.at, "a.png", 6_000_000))).await;
        assert!(matches!(a, Answer::Cannot), "{a:?}");
    }

    /// The only test that runs a converter of the system.
    #[cfg(target_os = "macos")]
    #[test]
    fn sips_reads_and_scales_a_bmp() {
        let t = tempfile::tempdir().unwrap();
        let (w, h) = (300u32, 200u32);
        let row = (w * 3).div_ceil(4) * 4;
        let mut bmp = [&b"BM"[..], &(54 + row * h).to_le_bytes(), &[0; 4], &54u32.to_le_bytes()].concat();
        bmp.extend([&40u32.to_le_bytes()[..], &w.to_le_bytes(), &h.to_le_bytes(), &1u16.to_le_bytes(), &24u16.to_le_bytes()].concat());
        bmp.extend([0u32, row * h, 2835, 2835, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
        for y in 0..h {
            let mut line: Vec<u8> = (0..w).flat_map(|x| [x as u8, y as u8, 128]).collect();
            line.resize(row as usize, 0);
            bmp.extend(line);
        }
        let (src, dst) = (t.path().join("a.bmp"), t.path().join("a.bmp.jpg.part.jpg"));
        fs::write(&src, bmp).unwrap();
        assert_eq!(MacConvert.image_size(&src), Ok((300, 200)));
        MacConvert.image(&src, &dst, Some(150), Instant::now() + Duration::from_secs(30)).unwrap();
        assert_eq!(fs::read(&dst).unwrap()[..2], [0xFF, 0xD8]);
        assert_eq!(MacConvert.image_size(&dst), Ok((150, 100)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn ffprobe_and_ffmpeg_parsers() {
        assert_eq!(ffprobe_size("4000x3000\n"), Some((4000, 3000)));
        assert_eq!(ffprobe_size("4000x3000\n-90\n"), Some((3000, 4000)));
        assert_eq!(ffprobe_size("4000x3000\n180\n"), Some((4000, 3000)));
        assert_eq!(ffprobe_size("0x3000\n"), None);
        assert_eq!(ffprobe_size(""), None);
        assert_eq!(ffprobe_duration_us("12.500000\n"), Some(12_500_000));
        assert_eq!(ffprobe_duration_us("N/A\n"), None);
        assert_eq!(ffmpeg_pct("out_time_us=5000000\n", 10_000_000), Some(50));
        assert_eq!(ffmpeg_pct("out_time_us=15000000\n", 10_000_000), Some(100));
        assert_eq!(ffmpeg_pct("progress=end\n", 10_000_000), Some(100));
        assert_eq!(ffmpeg_pct("out_time_us=5000000\n", 0), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_ffmpeg_reads_scales_image_and_transcodes_video() {
        let Some(conv) = LinuxConvert::detect() else { return };
        let t = tempfile::tempdir().unwrap();
        let (w, h) = (300u32, 200u32);
        let row = (w * 3).div_ceil(4) * 4;
        let mut bmp = [&b"BM"[..], &(54 + row * h).to_le_bytes(), &[0; 4], &54u32.to_le_bytes()].concat();
        bmp.extend([&40u32.to_le_bytes()[..], &w.to_le_bytes(), &h.to_le_bytes(), &1u16.to_le_bytes(), &24u16.to_le_bytes()].concat());
        bmp.extend([0u32, row * h, 2835, 2835, 0, 0].iter().flat_map(|n| n.to_le_bytes()));
        for y in 0..h {
            let mut line: Vec<u8> = (0..w).flat_map(|x| [x as u8, y as u8, 128]).collect();
            line.resize(row as usize, 0);
            bmp.extend(line);
        }
        let (src, dst) = (t.path().join("a.bmp"), t.path().join("a.bmp.jpg.part"));
        fs::write(&src, bmp).unwrap();
        assert_eq!(conv.image_size(&src), Ok((300, 200)));
        conv.image(&src, &dst, Some(150), Instant::now() + Duration::from_secs(30)).unwrap();
        assert_eq!(fs::read(&dst).unwrap()[..2], [0xFF, 0xD8]);
        assert_eq!(conv.image_size(&dst), Ok((150, 100)));

        // Also verify video preview generation and faststart moov dimension parsing.
        let vsrc = t.path().join("in.mp4");
        let vdst = t.path().join("in.mp4.part");
        let status = std::process::Command::new(&conv.ffmpeg)
            .args(["-y", "-v", "error", "-f", "lavfi", "-i", "color=c=blue:s=320x240:d=1", "-c:v", "libx264", "-pix_fmt", "yuv420p"])
            .arg(&vsrc)
            .status()
            .unwrap();
        assert!(status.success());
        let pcts = Mutex::new(Vec::new());
        conv.video(&vsrc, &vdst, Instant::now() + Duration::from_secs(30), &|p| pcts.lock().unwrap().push(p)).unwrap();
        assert_eq!(mp4_sides(&vdst), Some((320, 240)));
        assert!(pcts.lock().unwrap().iter().any(|&p| p > 0), "expected progress updates");
    }
}
