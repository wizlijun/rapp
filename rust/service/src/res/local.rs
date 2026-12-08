//! What this device answers about its own sessions: `res_add` (a program hands files over), the list of a session, and
//! opening a file on it.

use super::check::{denied, lexical, may_read, nearest, Ask, Refuse};
use super::grants::{Grant, How, MAX_GRANTS};
use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::fs::{File, Metadata};
use std::future::Future;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long the terminal worker, once it runs, has for one list of its sessions.
const LIST_WAIT: Duration = Duration::from_secs(10);
/// How long `alive` takes at most: waiting for its turn, starting the worker (up to 15 s) and asking twice would
/// together pass the 30 s that `rapp res` waits.
const ALIVE_WAIT: Duration = Duration::from_secs(25);

/// What `keep_only` counts from: the wall clock can be set, and on a Mac this one stands still during sleep.
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

/// Held from asking for the sessions until `keep_only`: an answer from before a session started must not drop the
/// list that session has since got.
static ASKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Milliseconds since the Unix epoch.
pub(super) fn now_ms() -> u64 {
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
pub(super) fn user_home() -> Result<PathBuf, &'static str> {
    rapp_net::config::user_home().ok_or("not supported")
}

/// `path` as it goes on a list (links followed) and its size, or the `why` it is skipped. A denied place is told before
/// anything about what is in it.
pub(super) fn fit(path: &Path, home: &Path, data: &Path) -> Result<(PathBuf, u64), &'static str> {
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

/// IPC `res_add` `{"term","paths"}`: puts the files on the session's list, the last one as the last to go when it is
/// full (in `list` one already there keeps its time and place). Each path tried is one line in the trace. More paths than
/// a list holds are refused: the first would be gone before the reply.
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
            let (path, bytes, result) = match fit(Path::new(&asked), &home, &data) {
                Ok((canon, size)) => {
                    let path = canon.to_string_lossy().into_owned();
                    added.push(json!({"path": path, "addr": rapp_net::res_addr::format(&device, &term, &path)}));
                    state.res.add(&term, Grant { path: canon, how: How::Said, by: term.clone(), at, seen: None, ok: false });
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

/// What session `term` of this device has handed over and what files are on its screen, oldest first; `size` is null once
/// the file is gone. `seen`: the ways it is written on the screen now; not there when it is not.
pub async fn list(state: &Arc<State>, term: &str) -> Value {
    let (_, device) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    if let Err(r) = alive(state, term).await {
        return r;
    }
    let seen = super::screen::look(state, term).await;
    let (mut grants, term) = (state.res.list(term), term.to_string());
    // One handed over again has a new place but its old time.
    grants.sort_by_key(|g| g.at);
    let work = move || {
        let items: Vec<Value> = grants
            .iter()
            .map(|g| {
                let path = g.path.to_string_lossy();
                let size = size_of(&g.path);
                let mut item = json!({"addr": rapp_net::res_addr::format(&device, &term, &path), "path": path, "how": g.how.as_str(), "by": g.by,
                    "at": g.at, "size": size, "exists": size.is_some()});
                if let Some(seen) = seen.get(&g.path) {
                    item["seen"] = json!(seen);
                }
                item
            })
            .collect();
        ok(json!({"device": device, "term": term, "items": items}))
    };
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|_| err("failed"))
}

/// A handed-over file, open for reading; size and time (ms) are those of the open file.
pub struct Open {
    pub file: File,
    /// Links followed.
    pub path: PathBuf,
    pub size: u64,
    pub mtime: u64,
    /// This was a person's first tap on a file found on the screen: whoever asked writes it to the trace (`log::tapped`).
    pub tapped: bool,
}

/// The only way to the bytes of a file: `may_read`, then the path that gives, never the one asked for. `path` may be as
/// in an address; `ui`: a person tapped it, which is kept on the list. `Err` is the refusal as a reply.
pub async fn open(state: &Arc<State>, term: &str, path: &str, ui: bool) -> Result<Open, Value> {
    let (data, _) = here(state)?;
    alive(state, term).await?;
    // In an address a `/` stands before the drive.
    let path = PathBuf::from(if cfg!(windows) { path.strip_prefix('/').unwrap_or(path) } else { path });
    let (state, term) = (state.clone(), term.to_string());
    let work = move || {
        let (home, grants) = (user_home()?, state.res.list(&term));
        let path = may_read(&Ask { alive: true, grants: &grants, path: &path, ui, home: &home, data: &data }).map_err(Refuse::as_str)?;
        let (file, m) = open_file(&path)?;
        let tapped = ui && state.res.mark_ok(&term, &path);
        if tapped {
            save(&state);
        }
        Ok(Open { file, path, size: m.len(), mtime: super::store::mtime_ms(&m), tapped })
    };
    let opened: Result<Open, &str> = tokio::task::spawn_blocking(work).await.map_err(|_| err("failed"))?;
    opened.map_err(err)
}

/// The regular file at `path`. What may have taken its place since it was checked is not opened: a link is not
/// followed, and a pipe not waited for. `gone` when there is no such file any more, `cannot read` when there is.
pub(super) fn open_file(path: &Path) -> Result<(File, Metadata), &'static str> {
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
fn size_of(path: &Path) -> Option<u64> {
    let m = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    (std::fs::canonicalize(path).ok()? == path).then_some(m.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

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
