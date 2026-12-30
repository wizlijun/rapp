//! What this device answers about its own sessions: `res_add` (a program hands files over), the list of a session, and
//! opening a file on it.

use super::check::{denied, excluded_dir, hidden, lexical, may_read, nearest, Ask, Refuse};
use super::grants::{Grant, How, MAX_GRANTS};
use super::screen::InHistory;
use crate::state::State;
use rapp_conn::res::refs::refs_of;
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

/// How long the terminal worker, once it runs, has for one list of its sessions.
const LIST_WAIT: Duration = Duration::from_secs(10);
/// How long `alive` takes at most: waiting for its turn, starting the worker (up to 15 s) and asking twice would
/// together pass the 30 s that `rapp res` waits.
const ALIVE_WAIT: Duration = Duration::from_secs(25);

/// How long a list waits for the sizes of the files handed over.
const SIZE_WAIT: Duration = Duration::from_secs(3);

/// What `keep_only` counts from: the wall clock can be set, and on a Mac this one stands still during sleep.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Held from asking for the sessions until `keep_only`: an answer from before a session started must not drop the
/// list that session has since got.
static ASKING: Mutex<()> = Mutex::const_new(());

/// Milliseconds since the Unix epoch.
pub(crate) fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The data root and this device's id; `Err` is the reply without them (pre-login has no data root).
pub(super) fn here(state: &State) -> Result<(PathBuf, String), Value> {
    let data = state.own_name.data_root().ok_or_else(|| err("not supported"))?;
    let id = crate::sink::own_id(state).ok_or_else(|| err("no id yet"))?;
    Ok((data.to_path_buf(), id))
}

/// `r`, where a refusal for what this device itself lacks is told from the same of the other one it is about.
pub(super) fn own_lack(r: Value) -> Value {
    match r["error"].as_str() {
        Some("not supported") => err("no data here"),
        Some("no id yet") => err("no id here"),
        _ => r,
    }
}

/// Whether session `term` is running, as `Ok` or the `no session` reply. A session the answer leaves out may only be too
/// busy to report, so it is asked for once more. When the worker cannot be asked, `Err` is its own refusal.
pub async fn alive(state: &Arc<State>, term: &str) -> Result<(), Value> {
    in_time(ALIVE_WAIT, async {
        let _one = ASKING.lock().await;
        for _ in 0..2 {
            if running(state).await?.iter().any(|t| t == term) {
                return Ok(());
            }
        }
        Err(err(Refuse::NoSession.as_str()))
    })
    .await
}

/// `asked`, or the worker's silence as a refusal after `wait`.
pub(super) async fn in_time<T>(wait: Duration, asked: impl Future<Output = Result<T, Value>>) -> Result<T, Value> {
    tokio::time::timeout(wait, asked).await.unwrap_or_else(|_| Err(err("the terminal worker did not answer")))
}

/// The sessions the terminal worker says are running; the lists of the ended ones go (`Grants::keep_only`). `Err` is
/// the worker's own refusal, and then every list stays.
async fn running(state: &Arc<State>) -> Result<Vec<String>, Value> {
    let r = crate::term::local(state, &json!({"op": "list"}), LIST_WAIT).await;
    if r["ok"] != true {
        return Err(r);
    }
    let Some(rows) = r["terms"].as_array() else { return Err(err("bad reply from the terminal worker")) };
    let live: Vec<String> = rows.iter().filter(|t| t["dead"] != true).filter_map(|t| t["id"].as_str().map(String::from)).collect();
    state.res.keep_only(&live, START.elapsed().as_millis() as u64);
    saved(state).await;
    Ok(live)
}

/// Writes the lists to their file if they changed. A failure is one warning without the path and never fails the
/// request: the lists are right until the next restart. Blocks.
fn save(state: &State) {
    if let Err(why) = state.res.save() {
        state.log.event(Lvl::Warn, "res_lists_failed", json!({"err": why}));
    }
}

/// `save`, off the async threads.
pub(super) async fn saved(state: &Arc<State>) {
    if state.res.unsaved() {
        let state = state.clone();
        let _ = tokio::task::spawn_blocking(move || save(&state)).await;
    }
}

/// This user's home, where most of the denied places are. Without it nobody could tell them: then nothing is read or handed
/// over.
pub(crate) fn user_home() -> Result<PathBuf, &'static str> {
    rapp_net::config::user_home().ok_or("not supported")
}

/// `path` as it goes on a list (links followed) and its size, or the `why` it is skipped. A denied place is told before
/// anything about what is in it.
pub(crate) fn fit(path: &Path, home: &Path, data: &Path) -> Result<(PathBuf, u64), &'static str> {
    if !path.is_absolute() {
        return Err("no file");
    }
    let canon = std::fs::canonicalize(path).ok();
    if denied(canon.as_deref().unwrap_or(&nearest(&lexical(path))), home, data) {
        return Err(Refuse::Denied.as_str());
    }
    // An address is text: a name that is not UTF-8 could never be asked for.
    let canon = canon.filter(|c| c.to_str().is_some()).ok_or("no file")?;
    match std::fs::metadata(&canon) {
        Ok(m) if m.is_file() => Ok((canon, m.len())),
        Ok(_) => Err("not a file"),
        Err(_) => Err("no file"),
    }
}

/// `path` as a folder goes on a list (links followed), or the `why` it is skipped, in the words of `fit`. Home, the root and
/// the system's own places are `denied` (`excluded_dir`); an app bundle is `not a file`, as it is to a person, and so is a
/// hidden folder (its resolved name starts with `.`: `.git`, `.config`), never one of the list.
pub(super) fn fit_dir(path: &Path, home: &Path, data: &Path) -> Result<PathBuf, &'static str> {
    if !path.is_absolute() {
        return Err("no file");
    }
    let canon = std::fs::canonicalize(path).ok();
    if denied(canon.as_deref().unwrap_or(&nearest(&lexical(path))), home, data) {
        return Err(Refuse::Denied.as_str());
    }
    let canon = canon.ok_or("no file")?;
    if excluded_dir(&canon, home) {
        return Err(Refuse::Denied.as_str());
    }
    let Some(text) = canon.to_str() else { return Err("no file") };
    let bundle = text.trim_end_matches(std::path::is_separator).to_lowercase().ends_with(".app");
    match std::fs::metadata(&canon) {
        Ok(m) if m.is_dir() && !bundle && !hidden(&canon) => Ok(canon),
        Ok(_) => Err("not a file"),
        Err(_) => Err("no file"),
    }
}

/// IPC `res_add` `{"term","paths"}`: puts the files on the session's list, the last one as the last to go when it is
/// full (in `list` one already there keeps its time and place). A folder goes on it as one, with `dir` in `added`. Each
/// path tried is one line in the trace. More paths than a list holds are refused: the first would be gone before the reply.
pub async fn add(state: &Arc<State>, cmd: &Value) -> Value {
    let (data, device) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let home = match user_home() {
        Ok(h) => h,
        Err(e) => return err(e),
    };
    let term = cmd["term"].as_str().unwrap_or("").to_string();
    let paths: Option<Vec<String>> = cmd["paths"].as_array().and_then(|a| a.iter().map(|p| p.as_str().map(String::from)).collect());
    let Some(paths) = paths else { return err("paths required") };
    if paths.len() > MAX_GRANTS {
        return err("too many");
    }
    if let Err(r) = alive(state, &term).await {
        return r;
    }
    let state = state.clone();
    let work = move || {
        let (mut added, mut skipped) = (Vec::new(), Vec::new());
        for asked in paths {
            let at = now_ms();
            let fitted = match fit(Path::new(&asked), &home, &data) {
                Err("not a file") => fit_dir(Path::new(&asked), &home, &data).map(|canon| (canon, 0, true)),
                f => f.map(|(canon, size)| (canon, size, false)),
            };
            let (path, bytes, result) = match fitted {
                Ok((canon, size, dir)) => {
                    let path = canon.to_string_lossy().into_owned();
                    let mut one = json!({"path": path, "addr": rapp_net::res_addr::format(&device, &term, &path)});
                    if dir {
                        one["dir"] = json!(true);
                    }
                    added.push(one);
                    state.res.add(&term, Grant { path: canon, how: How::Said, by: term.clone(), at, seen: None, ok: false, dir, opened: false });
                    (path, size, "ok")
                }
                Err(why) => {
                    skipped.push(json!({"path": asked, "why": why}));
                    (asked, 0, why)
                }
            };
            let line = json!({"ts": at, "op": "add", "dir": "local", "peer": null, "term": term, "path": path, "bytes": bytes,
                "how": How::Said.as_str(), "ui": false, "result": result});
            super::log::note(&state, &data, &device, &line);
        }
        save(&state);
        ok(json!({"added": added, "skipped": skipped}))
    };
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| err("failed"))
}

/// `fit`.
type Fit = fn(&Path, &Path, &Path) -> Result<(PathBuf, u64), &'static str>;
/// `fit_dir`.
type FitDir = fn(&Path, &Path, &Path) -> Result<PathBuf, &'static str>;

/// What looks at the files and folders of a list. A test has one that hangs, as on a mount whose server is gone.
#[derive(Clone, Copy)]
pub(super) struct Disk {
    pub fit: Fit,
    pub fit_dir: FitDir,
    pub size_of: fn(&Path) -> Option<u64>,
    pub dir_there: fn(&Path) -> bool,
}

/// What `work` gives, off the async threads; None when it has not ended by `until`. One that hangs cannot be stopped: it
/// keeps its `turn`, so that nobody starts another one until then.
pub(super) async fn in_turn<T: Send + 'static>(until: tokio::time::Instant, turn: Arc<Mutex<()>>, work: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let work = async {
        let mine = turn.lock_owned().await;
        let work = move || {
            let _mine = mine;
            work()
        };
        tokio::task::spawn_blocking(work).await.ok()
    };
    tokio::time::timeout_at(until, work).await.ok().flatten()
}

/// The sizes of the files at `paths` (none: gone), as far as they are known after `SIZE_WAIT`. A folder (`true` beside
/// its path) that is still there has size 0.
async fn sizes(disk: Disk, turn: Arc<Mutex<()>>, paths: Vec<(PathBuf, bool)>) -> HashMap<PathBuf, Option<u64>> {
    if paths.is_empty() {
        return HashMap::new();
    }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let work = move || {
        for (p, dir) in paths {
            let size = if dir { (disk.dir_there)(&p).then_some(0) } else { (disk.size_of)(&p) };
            // Nobody waits any more.
            if tx.send((p, size)).is_err() {
                break;
            }
        }
    };
    in_turn(tokio::time::Instant::now() + SIZE_WAIT, turn, work).await;
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

/// What session `term` of this device has handed over and what files are on its screen, oldest first; `size` is null once
/// the file is gone, and when the disk does not tell in time. `seen`: the ways it is written on the screen now; not there
/// when it is not. `looked`: the screen was read and checked for this; else nothing is known of what is there. `opens`, only
/// where it is so: the files can be opened on this device (`there`). `dirs`: the asker knows folders, so they are on it too,
/// with `dir` and no `size`; one that does not would take them for files.
pub async fn list(state: &Arc<State>, term: &str, dirs: bool) -> Value {
    list_on(Disk { fit, fit_dir, size_of, dir_there }, state, term, dirs).await
}

async fn list_on(disk: Disk, state: &Arc<State>, term: &str, dirs: bool) -> Value {
    let (data, device) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let roots = super::grants::Grants::roots_of(&data);
    if let Err(r) = alive(state, term).await {
        return r;
    }
    let (shown, looked) = super::screen::look(disk, state, term).await;
    let mut grants = state.res.list(term);
    grants.retain(|g| dirs || !g.dir);
    // One handed over again has a new place but its old time.
    grants.sort_by_key(|g| g.at);
    // What only the screen names is `look`'s to look at: anything can be written there.
    let rest = grants.iter().filter(|g| !g.untapped() && !shown.contains_key(&g.path)).map(|g| (g.path.clone(), g.dir)).collect();
    let sizes = sizes(disk, state.res.turns(term).sizes, rest).await;
    let item = |g: &Grant| {
        let path = g.path.to_string_lossy();
        let on = shown.get(&g.path);
        let size = on.map_or_else(|| sizes.get(&g.path).copied().flatten(), |s| s.size);
        let mut item = json!({"addr": rapp_net::res_addr::format(&device, term, &path), "path": path, "how": g.how.as_str(), "by": g.by,
            "at": g.at, "size": size.filter(|_| !g.dir), "exists": size.is_some()});
        if g.dir {
            item["dir"] = json!(true);
        }
        if let Some(s) = on.filter(|s| !s.seen.is_empty()) {
            item["seen"] = json!(s.seen);
        }
        // What `Grants::said` does not count.
        if g.how == How::Said && super::grants::Grants::own(&roots, &g.path) {
            item["own"] = json!(true);
        }
        item
    };
    let mut r = ok(json!({"device": device, "term": term, "looked": looked, "items": grants.iter().map(item).collect::<Vec<Value>>()}));
    if crate::workers::opens_files(state) {
        r["opens"] = json!(true);
    }
    r
}

/// The owner opened `path` (links followed), a file of this device, in rApp's window by its path (`rapp view`, rt-docs):
/// every session that handed it over has it as opened. Off the async threads; a list that cannot be written is a warning.
pub async fn opened_here(state: &Arc<State>, path: PathBuf) {
    let state = state.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let mut any = false;
        for term in state.res.terms_with(&path) {
            any |= state.res.mark_opened(&term, &path);
        }
        if any {
            save(&state);
        }
    })
    .await;
}

/// A handed-over file, open for reading; size and time (ms) are those of the open file.
pub struct Open {
    pub file: File,
    /// Links followed.
    pub path: PathBuf,
    pub size: u64,
    pub mtime: u64,
}

/// The only way to the bytes of a file: `may_read`, then the path that gives, never the one asked for. `path` may be as
/// in an address; `ui`: a person tapped it, which is kept on the list, and the first time also in the trace with `from`
/// (its `dir` and `peer`); what a document refers to goes on the list each time. `Err` is the refusal as a reply.
/// A person's tap on one that is on no list is checked against the session's history (SF-261213-35, `screen::in_history`):
/// found there, it is on the list again and opened; written there but gone, that is the refusal.
pub async fn open(state: &Arc<State>, term: &str, path: &str, ui: bool, from: (&'static str, Option<String>)) -> Result<Open, Value> {
    let (data, device) = here(state)?;
    alive(state, term).await?;
    let path = asked_path(path);
    match open_listed(state, term, path.clone(), ui, from.clone(), (data.clone(), device.clone())).await {
        Err(r) if ui && r["error"] == Refuse::NotHandedOver.as_str() => {
            match super::screen::in_history(Disk { fit, fit_dir, size_of, dir_there }, state, term, &path, false).await {
                InHistory::Listed => open_listed(state, term, path, ui, from, (data, device)).await,
                InHistory::Gone => Err(err(Refuse::Gone.as_str())),
                InHistory::Denied => Err(err(Refuse::Denied.as_str())),
                InHistory::Not => Err(r),
            }
        }
        r => r,
    }
}

/// [`open`] of what is on the list as it is now.
async fn open_listed(state: &Arc<State>, term: &str, path: PathBuf, ui: bool, from: (&'static str, Option<String>), (data, device): (PathBuf, String)) -> Result<Open, Value> {
    let (state, term) = (state.clone(), term.to_string());
    let work = move || {
        let (home, grants) = (user_home()?, state.res.list(&term));
        let path = may_read(&Ask { alive: true, grants: &grants, path: &path, ui, home: &home, data: &data }).map_err(Refuse::as_str)?;
        let (file, m) = open_file(&path)?;
        // One from a folder that was opened joins the list as one tapped.
        if ui && (state.res.mark_ok(&term, &path, false) || state.res.add_tapped(&term, path.clone(), now_ms())) {
            // Here, not by whoever asked: that one may have given up by now, and the tap counts all the same.
            super::log::tapped(&state, &data, &device, (from.0, from.1.as_deref()), &term, &path, How::Screen);
            save(&state);
        }
        // The owner has seen it (rt-docs): only a person's tap, never a program that reads it (`rapp res get`).
        if ui && state.res.mark_opened(&term, &path) {
            save(&state);
        }
        if ui {
            // Every time: the document may refer to more than when it was handed over or opened before.
            for (path, _) in refs_of(&path, &file).iter().filter_map(|r| fit(r, &home, &data).ok()) {
                state.res.add(&term, Grant { path, how: How::Screen, by: term.clone(), at: now_ms(), seen: None, ok: false, dir: false, opened: false });
            }
        }
        Ok(Open { file, path, size: m.len(), mtime: super::store::mtime_ms(&m) })
    };
    let opened: Result<Open, &str> = tokio::task::spawn_blocking(work).await.map_err(|_| err("failed"))?;
    opened.map_err(err)
}

/// `path` as in an address, as a path here: on Windows a `/` stands before the drive.
pub(crate) fn asked_path(path: &str) -> PathBuf {
    PathBuf::from(if cfg!(windows) { path.strip_prefix('/').unwrap_or(path) } else { path })
}

/// The regular file at `path`. What may have taken its place since it was checked is not opened: a link is not
/// followed, and a pipe not waited for. `gone` when there is no such file any more, `cannot read` when there is.
pub(crate) fn open_file(path: &Path) -> Result<(File, Metadata), &'static str> {
    let mut opts = File::options();
    opts.read(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::custom_flags(&mut opts, libc::O_NOFOLLOW | libc::O_NONBLOCK);
    let opened = opts.open(path).and_then(|f| f.metadata().map(|m| (f, m)));
    match (opened, std::fs::symlink_metadata(path)) {
        (Ok((f, m)), _) if m.is_file() => Ok((f, m)),
        (Ok(_), _) => Err("gone"),
        (Err(_), Ok(m)) if !m.is_file() => Err("gone"),
        (Err(e), _) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Err("gone"),
        _ => Err("cannot read"),
    }
}

/// The size of the regular file still at `path` (canonical when it was listed). One that a link has taken the place of
/// is gone: nothing is told about where the link leads.
pub(super) fn size_of(path: &Path) -> Option<u64> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    (std::fs::canonicalize(path).ok()? == path).then_some(m.len())
}

/// Whether a folder is still at `path` (canonical when it was listed), as `size_of` for a file: not a link in its place.
pub(super) fn dir_there(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_dir()) && std::fs::canonicalize(path).is_ok_and(|c| c == path)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::term_cmd::tests::{dev, Dev, ID};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub(in crate::res) const T: &str = "term:pty:00000000000000aa";

    /// A service with the session `T`, whose terminal worker answers `paths` with `paths` (none: not at all), and a
    /// directory for files, links followed.
    pub(in crate::res) async fn service(paths: Option<Value>) -> (Dev, PathBuf) {
        let d = dev(move |req| if req["op"] == "list" { Some(json!({"terms": [{"id": T}]})) } else { paths.clone() }).await;
        let files = fs::canonicalize(d.dir.path()).unwrap().join("files");
        fs::create_dir(&files).unwrap();
        (d, files)
    }

    /// The file `name` in `dir`, one byte long and on the list of `T`.
    fn listed(d: &Dev, dir: &Path, name: &str, how: How) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "x").unwrap();
        d.svc.state.res.add(T, Grant { path: path.clone(), how, by: T.into(), at: 1, seen: None, ok: false, dir: false, opened: false });
        path
    }

    /// The items of the list of `T`, by file name: size, whether it is there, and `seen`. `looked`: what the list has to say
    /// about that.
    async fn items(d: &Dev, disk: Disk, looked: bool) -> Vec<(String, Value, Value, Value)> {
        let r = tokio::time::timeout(Duration::from_secs(10), list_on(disk, &d.svc.state, T, false)).await.expect("held up");
        assert_eq!(r["looked"], looked, "{r}");
        let name = |i: &Value| Path::new(i["path"].as_str().unwrap()).file_name().unwrap().to_str().unwrap().to_string();
        let mut all: Vec<_> = r["items"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|i| (name(i), i["size"].clone(), i["exists"].clone(), i["seen"].clone())).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    fn row(name: &str, size: Option<u64>, seen: Value) -> (String, Value, Value, Value) {
        (name.into(), json!(size), json!(size.is_some()), seen)
    }

    /// Returns once no `<path>.hold` is there any more; the end of a test takes it away too.
    fn held(path: &Path) {
        while path.with_extension("md.hold").exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    const DISK: Disk = Disk { fit, fit_dir, size_of, dir_there };

    /// The items of the list of `T` for one that knows folders (`dirs`) or not, by name, without `addr`, `path`, `how`,
    /// `by` and `at`.
    #[cfg(unix)]
    async fn listing(d: &Dev, dirs: bool) -> Vec<(String, Value)> {
        let r = tokio::time::timeout(Duration::from_secs(10), list_on(DISK, &d.svc.state, T, dirs)).await.expect("held up");
        let item = |i: &Value| {
            let name = Path::new(i["path"].as_str().unwrap()).file_name().unwrap().to_str().unwrap().to_string();
            let mut i = i.clone();
            for k in ["addr", "path", "how", "by", "at"] {
                i.as_object_mut().unwrap().remove(k);
            }
            (name, i)
        };
        let mut all: Vec<_> = r["items"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(item).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    /// A directory for files outside the data root, links followed.
    #[cfg(unix)]
    fn elsewhere() -> (tempfile::TempDir, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let at = fs::canonicalize(t.path()).unwrap();
        (t, at)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn folders_only_for_who_asks() {
        let (_t, cwd) = elsewhere();
        for dir in ["docs", "out/images", "old"] {
            fs::create_dir_all(cwd.join(dir)).unwrap();
        }
        fs::write(cwd.join("a.md"), "x").unwrap();
        let (d, _) = service(Some(json!({"ok": true, "term": T, "cwd": cwd, "paths": ["docs/", "out/images", "./a.md"]}))).await;
        // Found on the screen earlier, not there any more, and nobody opened it.
        d.svc.state.res.add(T, Grant { path: cwd.join("old"), how: How::Screen, by: T.into(), at: 1, seen: None, ok: false, dir: true, opened: false });
        let folder = |seen: &[&str]| {
            let mut v = json!({"size": null, "exists": true, "dir": true});
            if !seen.is_empty() {
                v["seen"] = json!(seen);
            }
            v
        };
        let file = ("a.md".to_string(), json!({"size": 1, "exists": true, "seen": ["./a.md"]}));
        let all = [file.clone(), ("docs".into(), folder(&["docs/"])), ("images".into(), folder(&["out/images"])), ("old".into(), folder(&[]))];
        assert_eq!(listing(&d, true).await, all);
        assert_eq!(listing(&d, false).await, [file]);
        assert_eq!(d.svc.state.res.list(T).len(), 4);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn no_system_folder_or_bundle_is_listed() {
        let (_t, cwd) = elsewhere();
        fs::create_dir(cwd.join("Foo.app")).unwrap();
        let (d, _) = service(Some(json!({"ok": true, "term": T, "cwd": cwd, "paths": ["/usr/bin", "/", "~/", "./Foo.app"]}))).await;
        assert_eq!(listing(&d, true).await, []);
        let bundle = cwd.join("Foo.app");
        let r = add(&d.svc.state, &json!({"term": T, "paths": [bundle, "/usr"]})).await;
        assert_eq!(r["added"], json!([]), "{r}");
        assert_eq!(r["skipped"], json!([{"path": bundle, "why": "not a file"}, {"path": "/usr", "why": "denied"}]));
        assert_eq!(d.svc.state.res.list(T), []);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_handed_over_folder() {
        let (_t, at) = elsewhere();
        let out = at.join("out");
        fs::create_dir(&out).unwrap();
        let (d, _) = service(Some(json!({"ok": true, "term": T, "cwd": null, "paths": []}))).await;
        let r = add(&d.svc.state, &json!({"term": T, "paths": [out]})).await;
        assert_eq!((&r["added"][0]["path"], &r["added"][0]["dir"]), (&json!(out), &json!(true)), "{r}");
        assert_eq!(d.svc.state.res.said(T, d.dir.path()), 0);
        assert_eq!(listing(&d, true).await, [("out".into(), json!({"size": null, "exists": true, "dir": true}))]);
        fs::remove_dir(&out).unwrap();
        assert_eq!(listing(&d, true).await, [("out".into(), json!({"size": null, "exists": false, "dir": true}))]);
        // A link in its place is not the folder.
        std::os::unix::fs::symlink(&at, &out).unwrap();
        assert_eq!(listing(&d, true).await, [("out".into(), json!({"size": null, "exists": false, "dir": true}))]);
    }

    #[cfg(unix)]
    #[test]
    fn fit_dir_table() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        for dir in [home.join(".ssh/d"), data.join("local"), root.join("d/e"), root.join("B.APP"), root.join("p/.git")] {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(root.join("a.md"), "abc").unwrap();
        let f = |p: PathBuf| fit_dir(&p, &home, &data);
        assert_eq!(f(root.join("d/../d/e")), Ok(root.join("d/e")));
        assert_eq!(f("d".into()), Err("no file"));
        assert_eq!(f(root.join("none")), Err("no file"));
        assert_eq!(f(root.join("a.md")), Err("not a file"));
        assert_eq!(f(root.join("B.APP")), Err("not a file"));
        // Hidden, by the name links lead to: no folder of the list, as a file is not.
        std::os::unix::fs::symlink(root.join("p/.git"), root.join("g")).unwrap();
        std::os::unix::fs::symlink(root.join("d/e"), root.join(".e")).unwrap();
        assert_eq!(f(root.join("p/.git")), Err("not a file"));
        assert_eq!(f(root.join("g")), Err("not a file"));
        assert_eq!(f(root.join(".e")), Ok(root.join("d/e")));
        assert_eq!(f(home.join(".ssh/d")), Err("denied"));
        assert_eq!(f(home.join(".ssh/none")), Err("denied"));
        assert_eq!(f(data.join("local")), Err("denied"));
        // Home itself.
        assert_eq!(f(home.clone()), Err("denied"));
    }

    #[tokio::test]
    async fn a_worker_that_finds_no_paths_still_gives_the_list() {
        let one = |paths: Option<Value>| async move {
            let (d, files) = service(paths.clone()).await;
            listed(&d, &files, "said.md", How::Said);
            assert_eq!(items(&d, DISK, false).await, [row("said.md", Some(1), Value::Null)], "{paths:?}");
        };
        // An older worker, an older terminal, nonsense, and no answer at all.
        tokio::join!(
            one(Some(json!({"error": "bad request"}))),
            one(Some(json!({"error": "unsupported", "term": T}))),
            one(Some(json!({"ok": true, "paths": {"a": 1}}))),
            one(None),
        );
    }

    #[tokio::test]
    async fn a_stuck_check_does_not_hold_up_the_list() {
        static CHECKS: AtomicUsize = AtomicUsize::new(0);
        let fit: Fit = |p, home, data| {
            if p.ends_with("stuck.md") {
                CHECKS.fetch_add(1, Ordering::SeqCst);
                held(p);
            }
            fit(p, home, data)
        };
        let disk = Disk { fit, ..DISK };
        let t = tempfile::tempdir().unwrap();
        let cwd = fs::canonicalize(t.path()).unwrap();
        let (d, _) = service(Some(json!({"ok": true, "term": T, "cwd": cwd, "paths": ["./stuck.md", "./said.md"]}))).await;
        listed(&d, &cwd, "said.md", How::Said);
        listed(&d, &cwd, "old.md", How::Screen);
        fs::write(cwd.join("stuck.md"), "xyz").unwrap();
        fs::write(cwd.join("stuck.md.hold"), "").unwrap();
        let stuck = [row("old.md", None, Value::Null), row("said.md", Some(1), Value::Null)];
        let (a, b) = tokio::join!(items(&d, disk, false), items(&d, disk, false));
        assert_eq!((&a[..], &b[..]), (&stuck[..], &stuck[..]));
        assert_eq!(items(&d, disk, false).await, stuck);
        assert_eq!(CHECKS.load(Ordering::SeqCst), 1, "one at a time");
        // The mount is back: so is the rest, at once.
        fs::remove_file(cwd.join("stuck.md.hold")).unwrap();
        let all = [row("old.md", Some(1), Value::Null), row("said.md", Some(1), json!(["./said.md"])), row("stuck.md", Some(3), json!(["./stuck.md"]))];
        assert_eq!(items(&d, disk, true).await, all);
        assert_eq!(CHECKS.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn a_stuck_file_that_was_handed_over_does_not_hold_up_the_list() {
        static SIZES: AtomicUsize = AtomicUsize::new(0);
        let disk = Disk {
            fit,
            fit_dir,
            dir_there,
            size_of: |p| {
                if p.ends_with("stuck.md") {
                    SIZES.fetch_add(1, Ordering::SeqCst);
                    held(p);
                }
                size_of(p)
            },
        };
        let (d, files) = service(Some(json!({"ok": true, "term": T, "cwd": null, "paths": []}))).await;
        listed(&d, &files, "a.md", How::Said);
        let path = listed(&d, &files, "stuck.md", How::Put);
        fs::write(files.join("stuck.md.hold"), "").unwrap();
        assert_eq!(items(&d, disk, true).await, [row("a.md", Some(1), Value::Null), row("stuck.md", None, Value::Null)]);
        items(&d, disk, true).await;
        assert_eq!(SIZES.load(Ordering::SeqCst), 1, "one at a time");
        fs::remove_file(path.with_extension("md.hold")).unwrap();
        assert_eq!(items(&d, disk, true).await, [row("a.md", Some(1), Value::Null), row("stuck.md", Some(1), Value::Null)]);
    }

    #[tokio::test]
    async fn a_tap_is_in_the_trace_though_nobody_waits_any_more() {
        let (d, files) = service(None).await;
        let (state, path) = (&d.svc.state, listed(&d, &files, "a.md", How::Screen));
        let kept = async {
            while !state.res.list(T)[0].ok {
                tokio::task::yield_now().await;
            }
        };
        // Whoever asked gives up the moment the tap is kept.
        tokio::select! {
            biased;
            _ = kept => {}
            r = open(state, T, path.to_str().unwrap(), true, ("out", Some("987654321".into()))) => drop(r.map_err(|e| panic!("{e}"))),
        }
        let log = d.dir.path().join("devices").join(ID).join("res-log");
        let text = || fs::read_dir(&log).into_iter().flatten().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect::<String>();
        let end = Instant::now() + Duration::from_secs(5);
        while !text().ends_with('\n') {
            assert!(Instant::now() < end, "no line");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let mut line: Value = serde_json::from_str(&text()).unwrap();
        assert!(line["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
        assert_eq!(line, json!({"ts": null, "op": "ok", "dir": "out", "peer": "987654321", "term": T, "path": path, "bytes": 0, "how": "screen", "ui": true, "result": "ok"}));
    }

    #[test]
    fn fit_table() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        let (home, data) = (root.join("home"), root.join("data"));
        fs::create_dir_all(home.join(".ssh/d")).unwrap();
        fs::create_dir_all(data.join("local")).unwrap();
        fs::create_dir_all(root.join("d")).unwrap();
        fs::write(root.join("a.md"), "abc").unwrap();
        let f = |p: PathBuf| fit(&p, &home, &data);
        assert_eq!(f(root.join("d/../a.md")), Ok((root.join("a.md"), 3)));
        assert_eq!(f("a.md".into()), Err("no file"));
        assert_eq!(f(root.join("none")), Err("no file"));
        assert_eq!(f(root.join("d")), Err("not a file"));
        // Denied comes before whether there is such a file, and before what it is.
        assert_eq!(f(home.join(".ssh/none")), Err("denied"));
        assert_eq!(f(home.join(".ssh/d")), Err("denied"));
        assert_eq!(f(root.join("d/../data/local/none")), Err("denied"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(home.join(".ssh"), root.join("l")).unwrap();
            assert_eq!(f(root.join("l/none")), Err("denied"));
            std::os::unix::fs::symlink(root.join("a.md"), root.join("b.md")).unwrap();
            assert_eq!(f(root.join("b.md")), Ok((root.join("a.md"), 3)));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn asking_for_the_sessions_ends_before_the_program_gives_up() {
        let began = tokio::time::Instant::now();
        let r = in_time(ALIVE_WAIT, std::future::pending::<Result<(), Value>>()).await;
        assert_eq!(r, Err(err("the terminal worker did not answer")));
        assert_eq!(began.elapsed(), Duration::from_secs(25));
        assert_eq!(in_time(ALIVE_WAIT, async { Ok(1) }).await, Ok(1));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_regular_file_is_opened() {
        let t = tempfile::tempdir().unwrap();
        let p = |n: &str| t.path().join(n);
        fs::write(p("a"), "abc").unwrap();
        std::os::unix::fs::symlink(p("a"), p("link")).unwrap();
        let fifo = std::ffi::CString::new(p("pipe").to_str().unwrap()).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        let len = |n: &str| open_file(&p(n)).map(|(_, m)| m.len());
        assert_eq!(len("a"), Ok(3));
        for n in ["link", "pipe", "none", ""] {
            assert_eq!(len(n), Err("gone"), "{n}");
        }
        fs::set_permissions(p("a"), std::os::unix::fs::PermissionsExt::from_mode(0o0)).unwrap();
        if File::open(p("a")).is_err() {
            assert_eq!(len("a"), Err("cannot read"), "it is still there");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_file_replaced_by_a_link_is_gone() {
        let t = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(t.path()).unwrap();
        fs::write(root.join("secret"), "abc").unwrap();
        fs::write(root.join("a"), "ab").unwrap();
        assert_eq!(size_of(&root.join("a")), Some(2));
        fs::remove_file(root.join("a")).unwrap();
        assert_eq!(size_of(&root.join("a")), None);
        std::os::unix::fs::symlink(root.join("secret"), root.join("a")).unwrap();
        assert_eq!(size_of(&root.join("a")), None);
    }
}
