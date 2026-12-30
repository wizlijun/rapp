//! What is right in a folder of a session's list (spec §19), for a person to look into: one level only. Whether a file
//! in it may then be read is `may_read`'s to say. Asking another device for one is `ask`.

use super::check::{may_list, Ask, Refuse};
use super::fetch::{addressed, unasked};
use super::grants::{Grant, How};
use super::local::{alive, asked_path, dir_there, fit, fit_dir, here, in_turn, now_ms, own_lack, saved, size_of, user_home, Disk};
use super::screen::InHistory;
use super::store::mtime_ms;
use crate::state::State;
use rapp_conn::res::dir::{listed_anew, MAX_ENTRIES};
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::DirEntry;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long reading a folder may take: one on a mount whose server is gone never ends.
const DIR_WAIT: Duration = Duration::from_secs(10);

/// How long another device has for its answer, finding a way to it included: less than the 30 s `rapp` waits.
const ASK_WAIT: Duration = Duration::from_secs(25);

/// `entries`. A test has one that hangs.
type Read = fn(&Path, &[Grant]) -> std::io::Result<(Vec<Value>, u64)>;

/// The folder `path` (as in an address) of the list of session `term` of this device: `{"ok":true,"path","items","more"?}`
/// with `path` the folder's, links followed, and `items` as `entries` has them; or the refusal. Listing it is a person's
/// tap on the folder: the first one is in the trace with `from` (its `dir` and `peer`), as for a file. Every listing is
/// one line in the trace too, a refusal as well.
pub async fn list(state: &Arc<State>, term: &str, path: &str, from: (&'static str, Option<String>)) -> Value {
    list_on(entries, DIR_WAIT, state, term, path, from).await
}

async fn list_on(read: Read, wait: Duration, state: &Arc<State>, term: &str, path: &str, from: (&'static str, Option<String>)) -> Value {
    let (data, device) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let (ts, asked) = (now_ms(), asked_path(path));
    let read = match alive(state, term).await {
        Ok(()) => match read_in_time(read, wait, state, term, asked.clone(), data.clone()).await {
            // As for a file (`local::open`): one in the history is on the list again (SF-261213-35).
            Err(r) if r["error"] == Refuse::NotHandedOver.as_str() => {
                let disk = Disk { fit, fit_dir, size_of, dir_there };
                match super::screen::in_history(disk, state, term, &asked, true).await {
                    InHistory::Listed => read_in_time(read, wait, state, term, asked.clone(), data.clone()).await,
                    InHistory::Gone => Err(err(Refuse::Gone.as_str())),
                    InHistory::Denied => Err(err(Refuse::Denied.as_str())),
                    InHistory::Not => Err(r),
                }
            }
            r => r,
        },
        Err(r) => Err(r),
    };
    let (r, path) = match read {
        Ok((canon, items, more)) => {
            let mut r = ok(json!({"path": canon.to_string_lossy(), "items": items}));
            if more > 0 {
                r["more"] = json!(more);
            }
            (r, canon)
        }
        Err(r) => (r, asked),
    };
    let how = state.res.list(term).iter().find(|g| g.dir && g.path == path).map(|g| g.how);
    let tapped = how.filter(|_| r["ok"] == true && state.res.mark_ok(term, &path, true));
    let line = json!({"ts": ts, "op": "dir", "dir": from.0, "peer": from.1, "term": term, "path": path.to_string_lossy(), "bytes": 0,
        "how": how.map(How::as_str), "ui": true, "result": r["error"].as_str().unwrap_or("ok")});
    let (state2, term) = (state.clone(), term.to_string());
    let note = move || {
        if let Some(how) = tapped {
            super::log::tapped(&state2, &data, &device, (from.0, from.1.as_deref()), &term, &path, how);
        }
        super::log::note(&state2, &data, &device, &line);
    };
    let _ = tokio::task::spawn_blocking(note).await;
    saved(state).await;
    r
}

/// The folder at `path` on the list of `term` (`may_list`), links followed, and what `read` finds in it; or the refusal.
/// Both may hang: after `wait` that is `cannot read`, and the next one waits for the session's turn as long as it does.
async fn read_in_time(read: Read, wait: Duration, state: &Arc<State>, term: &str, path: PathBuf, data: PathBuf) -> Result<(PathBuf, Vec<Value>, u64), Value> {
    let grants = state.res.list(term);
    let work = move || {
        let home = user_home()?;
        let canon = may_list(&Ask { alive: true, grants: &grants, path: &path, ui: true, home: &home, data: &data }).map_err(Refuse::as_str)?;
        let (items, more) = read(&canon, &grants).map_err(|e| if e.kind() == ErrorKind::NotFound { Refuse::Gone.as_str() } else { "cannot read" })?;
        Ok((canon, items, more))
    };
    let done = in_turn(tokio::time::Instant::now() + wait, state.res.turns(term).dir, work).await;
    done.unwrap_or(Err("cannot read")).map_err(err)
}

/// What is right in the folder `dir` (links followed), folders first, then files, each by name as a person reads it:
/// `{"name","path","dir"?:true,"size"?,"mtime","enter"?:true}` for the first `MAX_ENTRIES`, and how many more there are.
/// Links, hidden names, names that are not text, app bundles and whatever is neither file nor folder are left out, and so
/// is what cannot be looked at. `size` is a file's, `mtime` in ms; `enter`: a folder that is on the list itself
/// (`grants`), so it can be listed too. Blocks.
fn entries(dir: &Path, grants: &[Grant]) -> std::io::Result<(Vec<Value>, u64)> {
    let mut found: Vec<(bool, String, DirEntry)> = Vec::new();
    for e in std::fs::read_dir(dir)?.flatten() {
        // Not followed: a link is left out, as is what it leads to.
        let (Ok(name), Ok(kind)) = (e.file_name().into_string(), e.file_type()) else { continue };
        let folder = kind.is_dir();
        if name.starts_with('.') || !(folder || kind.is_file()) || (folder && name.to_lowercase().ends_with(".app")) {
            continue;
        }
        found.push((folder, name, e));
    }
    found.sort_by_cached_key(|(folder, name, _)| (!*folder, name.to_lowercase(), name.clone()));
    let more = found.len().saturating_sub(MAX_ENTRIES) as u64;
    let entry = |(folder, name, e): (bool, String, DirEntry)| {
        let m = e.metadata().ok()?;
        let path = dir.join(&name);
        let mut entry = json!({"name": name, "path": path.to_string_lossy(), "mtime": mtime_ms(&m)});
        if !folder {
            entry["size"] = json!(m.len());
        } else {
            entry["dir"] = json!(true);
            if grants.iter().any(|g| g.dir && g.path == path) {
                entry["enter"] = json!(true);
            }
        }
        Some(entry)
    };
    Ok((found.into_iter().take(MAX_ENTRIES).filter_map(entry).collect(), more))
}

/// IPC `res_dir` `{"addr"}`: the folder of that address, listed by its device, in the shape of `listed_anew`; or that
/// device's refusal (`unknown op` from an older one), or what kept it from being asked (`no reply` after `ASK_WAIT`).
pub async fn ask(state: &Arc<State>, cmd: &Value) -> Value {
    let own = match here(state) {
        Ok((_, own)) => own,
        Err(r) => return own_lack(r),
    };
    let Some((device, term, path)) = addressed(cmd) else { return err("bad address") };
    let r = if device == own {
        list(state, &term, &path, ("local", None)).await
    } else {
        let op = Op::ResDir { term: term.clone(), path };
        match tokio::time::timeout(ASK_WAIT, crate::pipe::request(state, &device, &op)).await {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => err(&unasked(e)),
            Err(_) => err("no reply"),
        }
    };
    listed_anew(&r, &device, &term)
}

// Every one of them uses real paths.
#[cfg(all(test, unix))]
mod tests {
    use super::super::local::tests::{service, T};
    use super::*;
    use crate::term_cmd::tests::{Dev, ID};
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    fn folder(path: PathBuf, how: How) -> Grant {
        Grant { path, how, by: T.into(), at: 1, seen: None, ok: false, dir: true, opened: false }
    }

    #[test]
    fn entries_table() {
        use std::os::unix::ffi::OsStrExt;
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap();
        fs::write(d.join("b.md"), "abc").unwrap();
        for f in ["A.txt", "报告 1.md", "-x.md", ".env"] {
            fs::write(d.join(f), "").unwrap();
        }
        for f in ["sub", "Zed", "Foo.app", "bar.APP", ".git"] {
            fs::create_dir(d.join(f)).unwrap();
        }
        std::os::unix::fs::symlink(d.join("b.md"), d.join("l.md")).unwrap();
        std::os::unix::fs::symlink(d.join("sub"), d.join("l")).unwrap();
        let fifo = std::ffi::CString::new(d.join("pipe").to_str().unwrap()).unwrap();
        // SAFETY: a valid C string.
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
        // Only where the file system takes such a name: APFS does not.
        let _ = fs::write(d.join(std::ffi::OsStr::from_bytes(&[0x66, 0xff])), "");
        let (items, more) = entries(&d, &[folder(d.join("sub"), How::Screen)]).unwrap();
        let names: Vec<&str> = items.iter().map(|i| i["name"].as_str().unwrap()).collect();
        assert_eq!((names, more), (vec!["sub", "Zed", "-x.md", "A.txt", "b.md", "报告 1.md"], 0));
        assert_eq!(items[0], json!({"name": "sub", "path": d.join("sub"), "dir": true, "enter": true, "mtime": items[0]["mtime"]}));
        assert_eq!(items[1], json!({"name": "Zed", "path": d.join("Zed"), "dir": true, "mtime": items[1]["mtime"]}));
        assert_eq!(items[4], json!({"name": "b.md", "path": d.join("b.md"), "size": 3, "mtime": items[4]["mtime"]}));
        assert!(items.iter().all(|i| i["mtime"].as_u64().unwrap() > 1_700_000_000_000), "{items:?}");
    }

    #[test]
    fn a_big_folder_is_told_in_part() {
        let t = tempfile::tempdir().unwrap();
        let d = fs::canonicalize(t.path()).unwrap();
        for i in 0..MAX_ENTRIES + 1 {
            fs::write(d.join(format!("{i:04}.md")), "").unwrap();
        }
        for f in ["x", "y"] {
            fs::create_dir(d.join(f)).unwrap();
        }
        let (items, more) = entries(&d, &[]).unwrap();
        assert_eq!((items.len(), more), (MAX_ENTRIES, 3));
        assert_eq!((&items[0]["name"], &items[1]["name"], &items[2]["name"]), (&json!("x"), &json!("y"), &json!("0000.md")));
    }

    /// A service with the session `T`, which finds nothing on its screen, and its directory for files.
    async fn quiet() -> (Dev, PathBuf) {
        service(Some(json!({"ok": true, "term": T, "cwd": null, "paths": []}))).await
    }

    /// Every line of the trace so far, without `ts`.
    fn trace(d: &Dev) -> Vec<Value> {
        let log = d.dir.path().join("devices").join(ID).join("res-log");
        let text: String = fs::read_dir(&log).into_iter().flatten().map(|f| fs::read_to_string(f.unwrap().path()).unwrap()).collect();
        let line = |l: &str| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            assert!(v["ts"].take().as_u64().unwrap() > 1_700_000_000_000, "{v}");
            v
        };
        text.lines().map(line).collect()
    }

    fn line(op: &str, path: &Path, how: Value, result: &str) -> Value {
        json!({"ts": null, "op": op, "dir": "local", "peer": null, "term": T, "path": path, "bytes": 0, "how": how, "ui": true, "result": result})
    }

    #[tokio::test]
    async fn a_listing_is_a_tap() {
        let (d, files) = quiet().await;
        let (state, docs) = (&d.svc.state, files.join("docs"));
        fs::create_dir(&docs).unwrap();
        fs::write(docs.join("a.md"), "x").unwrap();
        state.res.add(T, folder(docs.clone(), How::Screen));
        let at = docs.to_str().unwrap();
        let r = list(state, T, at, ("local", None)).await;
        let a = json!({"name": "a.md", "path": docs.join("a.md"), "size": 1, "mtime": r["items"][0]["mtime"]});
        assert_eq!(r, ok(json!({"path": docs, "items": [a]})));
        assert!(state.res.list(T)[0].ok);
        let (tap, listed) = (line("ok", &docs, json!("screen"), "ok"), line("dir", &docs, json!("screen"), "ok"));
        assert_eq!(trace(&d), [tap.clone(), listed.clone()]);
        // Tapped once, a listing is only itself in the trace.
        assert_eq!(list(state, T, at, ("local", None)).await["ok"], true);
        assert_eq!(trace(&d), [tap.clone(), listed.clone(), listed.clone()]);
        // A folder that is not on the list.
        let other = files.join("other");
        fs::create_dir(&other).unwrap();
        assert_eq!(list(state, T, other.to_str().unwrap(), ("local", None)).await, err("not handed over"));
        assert_eq!(trace(&d)[3..], [line("dir", &other, Value::Null, "not handed over")]);
    }

    #[tokio::test]
    async fn a_folder_handed_over_is_tapped_as_handed_over() {
        let (d, files) = quiet().await;
        let (state, out) = (&d.svc.state, files.join("out"));
        fs::create_dir(&out).unwrap();
        state.res.add(T, folder(out.clone(), How::Said));
        assert_eq!(list(state, T, out.to_str().unwrap(), ("local", None)).await["ok"], true);
        assert_eq!(trace(&d), [line("ok", &out, json!("said"), "ok"), line("dir", &out, json!("said"), "ok")]);
    }

    static READS: AtomicUsize = AtomicUsize::new(0);

    /// `entries` once no `<dir>.hold` is there any more, as on a mount whose server is gone; counts its calls.
    fn hangs(dir: &Path, grants: &[Grant]) -> std::io::Result<(Vec<Value>, u64)> {
        READS.fetch_add(1, Ordering::SeqCst);
        while PathBuf::from(format!("{}.hold", dir.display())).exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        entries(dir, grants)
    }

    /// Paused time would not get there: tokio does not move it on while a blocking task runs. So the wait is short.
    #[tokio::test]
    async fn a_folder_that_hangs_answers_cannot_read() {
        let (d, files) = quiet().await;
        let (state, docs, wait) = (&d.svc.state, files.join("docs"), Duration::from_millis(300));
        fs::create_dir(&docs).unwrap();
        state.res.add(T, folder(docs.clone(), How::Said));
        let hold = files.join("docs.hold");
        fs::write(&hold, "").unwrap();
        let (at, began) = (docs.to_str().unwrap(), Instant::now());
        assert_eq!(list_on(hangs, wait, state, T, at, ("local", None)).await, err("cannot read"));
        assert!(began.elapsed() >= wait);
        // The session's list still answers; another listing is told the same, and starts no thread that hangs too.
        let l = tokio::time::timeout(Duration::from_secs(10), super::super::local::list(state, T, true)).await.expect("held up");
        assert_eq!(l["items"][0]["path"], json!(docs), "{l}");
        assert_eq!(list_on(hangs, wait, state, T, at, ("local", None)).await, err("cannot read"));
        assert_eq!(READS.load(Ordering::SeqCst), 1);
        assert_eq!(trace(&d).last(), Some(&line("dir", &docs, json!("said"), "cannot read")));
        // The mount is back.
        fs::remove_file(&hold).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while list_on(hangs, wait, state, T, at, ("local", None)).await["ok"] != true {
            assert!(Instant::now() < end, "still hangs");
        }
    }
}
