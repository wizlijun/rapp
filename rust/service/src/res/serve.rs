//! Session files between devices: what another device asks of this one (`request`), and asking another for a session's
//! list (`list_of`). Getting a file from another is `fetch`, sending it one is `send`, making one into a link `link`.

use super::grants::{Grant, How};
use super::local::{alive, here, in_time, list, now_ms, open, saved, size_of};
use super::there::open_there;
use super::{name, store, BROKEN, IDLE};
use crate::activity::Activity;
use crate::peer::log_request;
use crate::state::{Peer, State};
use rapp_conn::res::fetch::{fill, made_anew, MAX_MTIME};
use rapp_conn::res::send::send;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

/// How long another device has for its list, finding a way to it included: less than the 30 s `rapp res` waits.
const LIST_WAIT: Duration = Duration::from_secs(25);

/// How long this device takes to find a reply for another: that one gives up after 20 s, and then closes the direct
/// connection it holds with everything on it.
pub(super) const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// How long the other device has to take a reply; it gives up on one after 20 s itself.
const TAKE_WAIT: Duration = Duration::from_secs(20);

/// The same after the bytes of a file: what is still on its way (1 MiB in a channel) can take minutes through a slow relay.
const TAKE_FILE_WAIT: Duration = Duration::from_secs(300);

/// `res_list`, `res_dir`, `res_get`, `res_preview`, `res_put`, `res_open` or `res_link` from another device, behind the gate of the terminal requests. The access record
/// has the op and the result only: never a session, path or name; of a list only a refusal.
pub async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> anyhow::Result<()> {
    let r = match op {
        Op::ResList { term, dirs } => {
            let r = match crate::term::allowed(state) {
                Err(e) => err(&e),
                Ok(_) => in_time(ANSWER_WAIT, async { Ok(list(state, &term, dirs).await) }).await.unwrap_or_else(|r| r),
            };
            // Asked again and again while a terminal is in view, so a success writes nothing.
            if r["ok"] != true {
                log_request(state, peer, json!({"op": "res_list"}), &r);
            }
            r
        }
        Op::ResDir { term, path } => {
            let r = match crate::term::allowed(state) {
                Err(e) => err(&e),
                Ok(_) => in_time(ANSWER_WAIT, async { Ok(super::dir::list(state, &term, &path, ("out", peer.id.clone())).await) }).await.unwrap_or_else(|r| r),
            };
            log_request(state, peer, json!({"op": "res_dir"}), &r);
            r
        }
        // A person tapped what the session said (rt-doc-open): found, it is on the list, and `res_get` gets it then.
        Op::ResFind { term, path } => {
            let r = match crate::term::allowed(state) {
                Err(e) => err(&e),
                Ok(_) => in_time(ANSWER_WAIT, async { Ok(super::find::find(state, &term, &path).await) }).await.unwrap_or_else(|r| r),
            };
            log_request(state, peer, json!({"op": "res_find"}), &r);
            r
        }
        Op::ResOpen { term, path } => {
            let r = open_there(state, &term, &path, ("out", peer.id.clone())).await;
            log_request(state, peer, json!({"op": "res_open"}), &r);
            r
        }
        Op::ResLink { term, path, base, key, days } => {
            let r = super::link::serve(state, peer, &term, &path, (base, key, days)).await;
            log_request(state, peer, json!({"op": "res_link"}), &r);
            r
        }
        Op::ResGet { term, path, offset, ui } => {
            give(state, s, peer, (&term, &path), offset, ui).await;
            return Ok(());
        }
        Op::ResPreview { term, path, offset, ui } => {
            super::preview::give(state, s, peer, (&term, &path), offset, ui).await;
            return Ok(());
        }
        // Its `offset` is only what the sender supposes: the reply says where to begin.
        Op::ResPut { term, name, size, mtime, again, .. } => {
            take(state, s, peer, (&term, &name), (size, mtime), again).await;
            return Ok(());
        }
        _ => return write_json(&mut s, &err("unknown op")).await,
    };
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// Until the other side closes, `wait` at most. In a channel through the relay, a stream that is dropped loses what its
/// window (1 MiB) does not let out yet: it is kept until the other side has it all. What that one still sends is thrown away.
pub(crate) async fn taken(s: &mut Pipe, wait: Duration) {
    let _ = timeout(wait, tokio::io::copy(s, &mut tokio::io::sink())).await;
}

/// `r` alone, kept until the other side has it.
pub(super) async fn reply(mut s: Pipe, r: &Value) {
    if write_json(&mut s, r).await.is_ok() {
        let _ = timeout(IDLE, s.shutdown()).await;
        taken(&mut s, TAKE_WAIT).await;
    }
}

/// `res_get`: `{"ok":true,"size","mtime"}` and the bytes of the file from `offset` on, or the refusal alone.
async fn give(state: &Arc<State>, s: Pipe, peer: &Peer, (term, path): (&str, &str), offset: u64, ui: bool) {
    let ts = now_ms();
    let opened = match crate::term::allowed(state) {
        Err(e) => Err(err(&e)),
        Ok(_) => in_time(ANSWER_WAIT, open(state, term, path, ui, ("out", peer.id.clone()))).await,
    };
    let r = match &opened {
        Ok(f) => ok(json!({"size": f.size, "mtime": f.mtime})),
        Err(r) => r.clone(),
    };
    log_request(state, peer, json!({"op": "res_get"}), &r);
    let (path, out) = match opened {
        Ok(f) => (f.path.to_string_lossy().into_owned(), Ok(Out { file: f.file, size: f.size, mtime: f.mtime })),
        Err(_) => (path.to_string(), Err(r["error"].as_str().unwrap_or("failed"))),
    };
    hand(state, s, peer, Line { op: "get", ts, term, path, ui }, offset, &r, out).await;
}

/// What a reply to `res_get` or `res_preview` sends behind its head.
pub(super) struct Out {
    pub file: File,
    pub size: u64,
    /// As the head has it.
    pub mtime: u64,
}

/// The line in the trace of a reply: its `op` (`get`, `preview`), when it was asked, and the path, links followed once
/// the file was opened.
pub(super) struct Line<'a> {
    pub op: &'a str,
    pub ts: u64,
    pub term: &'a str,
    pub path: String,
    pub ui: bool,
}

/// The rest of a reply to `res_get` or `res_preview` once its access record is written: `head`, then the bytes of `out` from
/// `offset` on, and `line` in the trace with what went; `Err` is the result when nothing goes behind the head. No line when
/// nothing lies behind `offset`: the other device has it all, or only wants to know the size.
pub(super) async fn hand(state: &Arc<State>, mut s: Pipe, peer: &Peer, line: Line<'_>, offset: u64, head: &Value, out: Result<Out, &str>) {
    let told = write_json(&mut s, head).await.is_ok();
    let had = matches!(&out, Ok(o) if o.size <= offset && offset > 0);
    let (bytes, result, wait) = match out {
        Err(why) => (0, why, TAKE_WAIT),
        Ok(o) => {
            let mut bytes = 0;
            // No update restarts the service while bytes move.
            let result = if told { send(&mut s, o.file, (offset, o.size, o.mtime), |_| state.activity.touch(), &mut bytes).await } else { BROKEN };
            (bytes, result, TAKE_FILE_WAIT)
        }
    };
    if let (false, Ok((data, device))) = (had, here(state)) {
        let Line { op, ts, term, path, ui } = line;
        let how = state.res.list(term).iter().find(|g| g.path.to_str() == Some(&path)).map(|g| g.how.as_str());
        let line = json!({"ts": ts, "op": op, "dir": "out", "peer": peer.id, "term": term, "path": path, "bytes": bytes, "how": how, "ui": ui, "result": result});
        super::log::noted(state, data, device, line).await;
    }
    // A stream given up here must not end like one whose file changed: it is left open until the other side gives
    // it up too, which it does after the same time.
    if result != BROKEN {
        let _ = timeout(IDLE, s.shutdown()).await;
    }
    taken(&mut s, wait).await;
}

/// How long a put `again` waits for the one before it, which may still be on its way to its place.
const AGAIN_WAIT: Duration = Duration::from_secs(5);

/// What a file that is sent here finds.
enum Place {
    New(Inbox),
    /// It was taken before, and is this.
    Taken(PathBuf),
}

/// Where a file that is being sent here goes.
struct Inbox {
    /// The part, open behind its first `have` bytes.
    part: File,
    have: u64,
    /// `store::sent_path`.
    at: PathBuf,
    name: String,
    claim: store::Claim,
}

/// The place for `name` from the device `from`, which says itself who it is: that only picks the directory, and whose files a
/// put `again` may find. `Err` is the refusal as a reply.
async fn place(state: &Arc<State>, from: Option<&str>, (term, name): (&str, &str), (size, mtime): (u64, u64), again: bool, ts: u64) -> Result<Place, Value> {
    let (data, _) = here(state)?;
    let from = from.ok_or_else(|| err("no device id"))?;
    if mtime > MAX_MTIME {
        return Err(err("bad request"));
    }
    alive(state, term).await?;
    let (day, name) = (crate::ai_usage::time::day((ts / 1000) as i64).replace('-', ""), name::safe_name(name));
    let at = store::sent_path(&data, from, &day, &name, size, mtime);
    let until = Instant::now() + AGAIN_WAIT;
    let claim = loop {
        match store::Claim::take(&at) {
            Some(c) => break c,
            None if again && Instant::now() < until => tokio::time::sleep(Duration::from_millis(50)).await,
            None => return Err(err("busy")),
        }
    };
    let (state, term, from) = (state.clone(), term.to_string(), from.to_string());
    let work = move || {
        // Behind the claim: whoever had it before has put its file on the list.
        if let Some(p) = again.then(|| taken_before(&state.res.list(&term), &from, &name, size, mtime)).flatten() {
            return Ok(Place::Taken(p));
        }
        let have = store::start_of(store::look(&at).1, size, mtime);
        let part = store::open_part(&data, &at, have).map_err(|e| store::why(&e))?;
        Ok(Place::New(Inbox { part, have, at, name, claim }))
    };
    let opened: Result<Place, &str> = tokio::task::spawn_blocking(work).await.map_err(|_| err("failed"))?;
    opened.map_err(err)
}

/// The file that the device `from` has put into the session of `grants` as `name` (`safe_name`), if it is still there as it came:
/// of this size and time, as a part is compared by. When there are more, the one of that very name, else the last.
fn taken_before(grants: &[Grant], from: &str, name: &str, size: u64, mtime: u64) -> Option<PathBuf> {
    let named = |p: &Path, exact| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| if exact { n == name } else { name::made_of(n, name) });
    let same = |p: &Path| size_of(p) == Some(size) && store::look(p).0.is_some_and(|h| h.mtime == mtime);
    let find = |exact| grants.iter().rev().find(|g| g.how == How::Put && g.by == from && named(&g.path, exact) && same(&g.path));
    find(true).or_else(|| find(false)).map(|g| g.path.clone())
}

/// `res_put`: `{"ok":true,"have"}`, then the bytes from `have` to `size` come, and `{"ok":true,"path","addr"}` once the file
/// is in its place and on the session's list; or the refusal, at any point. One line in the trace. `again`: one that was taken
/// before is not taken twice; then `have` is all of it, and its path follows at once.
async fn take(state: &Arc<State>, mut s: Pipe, peer: &Peer, (term, name): (&str, &str), (size, mtime): (u64, u64), again: bool) {
    let ts = now_ms();
    let ready = match crate::term::allowed(state) {
        Err(e) => Err(err(&e)),
        Ok(_) => in_time(ANSWER_WAIT, place(state, peer.id.as_deref(), (term, name), (size, mtime), again, ts)).await,
    };
    let r = match &ready {
        Ok(Place::New(i)) => ok(json!({"have": i.have})),
        Ok(Place::Taken(_)) => ok(json!({"have": size})),
        Err(r) => r.clone(),
    };
    log_request(state, peer, json!({"op": "res_put"}), &r);
    // To one that is gone it makes no difference: nothing comes from there either.
    tell(&mut s, &r).await;
    let (mut path, mut bytes, mut last) = (name.to_string(), 0, None);
    let mut result = r["error"].as_str().unwrap_or("ok");
    let there = |path: &str| {
        let addr = here(state).map(|(_, device)| rapp_net::res_addr::format(&device, term, path)).ok();
        ok(json!({"path": told_path(path), "addr": addr}))
    };
    match ready {
        Err(_) => {}
        Ok(Place::Taken(p)) => {
            path = p.to_string_lossy().into_owned();
            last = Some(there(&path));
        }
        Ok(Place::New(i)) => {
            path = i.at.with_file_name(&i.name).to_string_lossy().into_owned();
            let (told, kept) = keep(&mut s, i, size, mtime, &state.activity, &mut bytes).await;
            let reply = match kept {
                Ok((p, claim)) => {
                    path = p.to_string_lossy().into_owned();
                    let by = peer.id.clone().unwrap_or_default();
                    state.res.add(term, Grant { path: p, how: How::Put, by, at: now_ms(), seen: None, ok: false, dir: false, opened: false });
                    drop(claim);
                    saved(state).await;
                    there(&path)
                }
                Err(e) => {
                    result = e;
                    err(e)
                }
            };
            last = (!told).then_some(reply);
        }
    }
    if let Ok((data, device)) = here(state) {
        let line = json!({"ts": ts, "op": "put", "dir": "in", "peer": peer.id, "term": term, "path": path, "bytes": bytes, "how": How::Put.as_str(), "ui": false, "result": result});
        super::log::noted(state, data, device, line).await;
    }
    if let Some(r) = last {
        tell(&mut s, &r).await;
    }
    let _ = timeout(IDLE, s.shutdown()).await;
    taken(&mut s, TAKE_WAIT).await;
}

/// `path` (links followed) as programs take it: on Windows one on a drive comes as `\\?\C:\…`, which many do not. Any other
/// with that start means something else without it.
fn told_path(path: &str) -> &str {
    match path.strip_prefix(r"\\?\") {
        Some(p) if matches!(p.as_bytes(), [d, b':', b'\\', ..] if d.is_ascii_alphabetic()) => p,
        _ => path,
    }
}

async fn tell(s: &mut Pipe, reply: &Value) {
    let _ = timeout(IDLE, write_json(s, reply)).await;
}

/// The rest of a file out of `s` into its part, and that into its place: the path, and the claim, which is to be held until the
/// file is on the list (`place`). What goes wrong on the way is told at
/// once (then the first value is true): the sender has more to send, and putting the part on the disk can take a while.
/// A stream that just ends may be a lost sender's too, so the part stays.
async fn keep(s: &mut Pipe, i: Inbox, size: u64, mtime: u64, activity: &Activity, moved: &mut u64) -> (bool, Result<(PathBuf, store::Claim), &'static str>) {
    let Inbox { part, have, at, name, claim } = i;
    let (part, end) = fill(s, part, size - have, BROKEN, (|_| activity.touch(), std::future::pending()), moved).await;
    if let Err(e) = end {
        tell(s, &err(e)).await;
    }
    let work = move || store::settle_new(part, &at, &name, mtime, end).map(|p| (p, claim));
    (end.is_err(), tokio::task::spawn_blocking(work).await.unwrap_or(Err("failed")))
}

/// What session `term` of the device `id` has handed over, in the shape of this device's own list, or why not: its
/// refusal as it is (`unknown op` from an older version), or what kept it from being asked. `dirs`: folders too.
pub async fn list_of(state: &State, id: &str, term: &str, dirs: bool) -> Value {
    let op = Op::ResList { term: term.to_string(), dirs };
    match tokio::time::timeout(LIST_WAIT, crate::pipe::request(state, id, &op)).await {
        Ok(Ok(r)) => made_anew(&r, id, term),
        Ok(Err(e)) => err(e.as_str()),
        Err(_) => err("no reply"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[tokio::test]
    async fn an_update_waits_while_a_file_is_got_from_here() {
        let d = crate::term_cmd::tests::dev(|req| (req["op"] == "list").then(|| json!({"terms": [{"id": "t"}]}))).await;
        let (state, long) = (&d.svc.state, Duration::from_secs(600));
        let f = std::fs::canonicalize(d.dir.path()).unwrap().join("a.md");
        std::fs::write(&f, "hello").unwrap();
        state.res.add("t", Grant { path: f.clone(), how: How::Said, by: "t".into(), at: 1, seen: None, ok: false, dir: false, opened: false });
        let peer = Peer { addr: String::new(), name: None, id: None, path: "lan", fp: None, guest: false };
        let (near, mut far) = tokio::io::duplex(1000);
        assert!(state.activity.quiet_for(long));
        let got = async {
            let head = rapp_net::line::read_json(&mut far).await.unwrap();
            let mut bytes = [0; 5];
            far.read_exact(&mut bytes).await.unwrap();
            drop(far);
            (head["size"].clone(), bytes)
        };
        let ((), got) = tokio::join!(give(state, Box::new(near), &peer, ("t", f.to_str().unwrap()), 0, false), got);
        assert_eq!(got, (json!(5), *b"hello"));
        assert!(!state.activity.quiet_for(long));
    }

    /// What `res_preview` of `path` from `offset` on, asked with `ui`, gives: the head and the bytes behind it.
    #[cfg(unix)]
    async fn preview_of(state: &Arc<State>, peer: &Peer, path: &Path, offset: u64) -> (Value, Vec<u8>) {
        let (near, mut far) = tokio::io::duplex(1 << 16);
        let got = async move {
            let head = rapp_net::line::read_json(&mut far).await.unwrap();
            let mut bytes = Vec::new();
            far.read_to_end(&mut bytes).await.unwrap();
            (head, bytes)
        };
        let ((), got) = tokio::join!(super::super::preview::give(state, Box::new(near), peer, ("t", path.to_str().unwrap()), offset, true), got);
        got
    }

    /// Only a Mac makes previews: on Windows the paths of temporary directories are not ones a preview is kept for.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_preview_is_given_once_it_is_made() {
        use super::super::preview::{tests::fake, Limits};
        use rapp_conn::res::preview::NO_PREVIEW;
        let d = crate::term_cmd::tests::dev(|req| (req["op"] == "list").then(|| json!({"terms": [{"id": "t"}]}))).await;
        let state = &d.svc.state;
        let f = Arc::new(fake(Some(1000)));
        state.previews.use_for_tests(Some(f.clone()), Limits::default());
        let dir = std::fs::canonicalize(d.dir.path()).unwrap();
        let (png, txt, other) = (dir.join("a.png"), dir.join("a.txt"), dir.join("b.png"));
        for p in [&png, &other] {
            File::create(p).unwrap().set_len(6_000_000).unwrap();
        }
        std::fs::write(&txt, "hello").unwrap();
        for p in [&png, &txt] {
            state.res.add("t", Grant { path: p.clone(), how: How::Said, by: "t".into(), at: 1, seen: None, ok: false, dir: false, opened: false });
        }
        let peer = Peer { addr: String::new(), name: None, id: None, path: "lan", fp: None, guest: false };
        assert_eq!(preview_of(state, &peer, &png, 0).await, (ok(json!({"making": true, "pct": 0, "ahead": 0})), vec![]));
        let end = Instant::now() + Duration::from_secs(10);
        let (head, bytes) = loop {
            let r = preview_of(state, &peer, &png, 0).await;
            if r.0["making"] != true || Instant::now() > end {
                break r;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        };
        let mtime = store::mtime_ms(&std::fs::metadata(&png).unwrap());
        assert_eq!(head, ok(json!({"size": 1000, "mtime": mtime, "orig": 6_000_000, "w": 2048, "h": 1536})));
        assert_eq!(bytes.len(), 1000);
        // The access record: one entry, none for the asks that were told to wait.
        state.log.flush();
        let logs: String = std::fs::read_dir(dir.join("logs")).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
        let entries: Vec<Value> = logs.lines().map(|l| serde_json::from_str(l).unwrap()).filter(|v: &Value| v["op"] == "res_preview" || v["ev"] == "repeat").collect();
        assert_eq!(entries.iter().map(|v| (v["ev"].clone(), v["result"].clone())).collect::<Vec<_>>(), [(json!("request"), json!("ok"))]);
        // At the end: nothing more goes.
        let (head, bytes) = preview_of(state, &peer, &png, 1000).await;
        assert_eq!((head["size"].clone(), bytes.len()), (json!(1000), 0));
        assert_eq!(preview_of(state, &peer, &txt, 0).await, (err(NO_PREVIEW), vec![]));
        assert_eq!(preview_of(state, &peer, &other, 0).await, (err("not handed over"), vec![]));
        assert_eq!(f.calls(), 1);
        let trace = dir.join("devices").join(crate::term_cmd::tests::ID).join("res-log");
        let lines: Vec<Value> = std::fs::read_dir(trace).unwrap().flat_map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect::<Vec<Value>>()).collect();
        let of = |p: &Path| lines.iter().filter(|l| l["op"] == "preview" && l["path"] == p.to_str().unwrap()).map(|l| (l["bytes"].clone(), l["result"].clone())).collect::<Vec<_>>();
        assert_eq!(of(&png), [(json!(1000), json!("ok"))], "{lines:?}");
        assert_eq!(of(&txt), [(json!(0), json!(NO_PREVIEW))]);
        assert_eq!(of(&other), [(json!(0), json!("not handed over"))]);
    }

    #[test]
    fn told_path_table() {
        assert_eq!(told_path(r"\\?\C:\a\b.png"), r"C:\a\b.png");
        for same in [r"\\?\UNC\s\x", "/a/b", r"C:\a", r"\\?\Volume{1}\a", r"\\?\C:", r"\\s\x", ""] {
            assert_eq!(told_path(same), same);
        }
    }

    /// An inbox for `a.md` of 300 000 bytes in `t`.
    fn inbox_in(t: &std::path::Path) -> Inbox {
        let at = store::sent_path(t, "123456789", "20261207", "a.md", 300_000, 1_700_000_000_123);
        let part = store::open_part(t, &at, 0).unwrap();
        Inbox { part, have: 0, claim: store::Claim::take(&at).unwrap(), at, name: "a.md".into() }
    }

    #[tokio::test]
    async fn a_part_that_cannot_be_written_is_told_before_the_rest_comes() {
        let t = tempfile::tempdir().unwrap();
        let mut i = inbox_in(t.path());
        let part = i.at.with_file_name("a.md.300000.1700000000123.rapp-part");
        i.part = File::open(&part).unwrap();
        let (near, mut far) = tokio::io::duplex(1000);
        let (mut near, mut moved, used): (Pipe, _, _) = (Box::new(near), 0, Activity::default());
        let sender = async {
            // Sends until it hears something.
            let (mut r, mut w) = tokio::io::split(&mut far);
            tokio::select! {
                said = rapp_net::line::read_json(&mut r) => said.unwrap(),
                _ = async { while w.write_all(&[7; 1000]).await.is_ok() {} } => unreachable!(),
            }
        };
        let (kept, said) = tokio::join!(keep(&mut near, i, 300_000, 1_700_000_000_123, &used, &mut moved), sender);
        assert_eq!((kept.0, kept.1.err(), said), (true, Some("cannot write"), err("cannot write")));
        assert!(moved < 300_000 && part.exists(), "{moved}");
        assert!(!used.quiet_for(Duration::from_secs(600)), "an update waits for it");
    }

    #[tokio::test(start_paused = true)]
    async fn a_sender_that_stands_still_is_given_up_and_the_part_kept() {
        let t = tempfile::tempdir().unwrap();
        let i = inbox_in(t.path());
        let (at, (near, mut far)) = (i.at.clone(), tokio::io::duplex(10_000));
        let (mut near, mut moved): (Pipe, _) = (Box::new(near), 0);
        far.write_all(&[7; 1000]).await.unwrap();
        let began = tokio::time::Instant::now();
        let r = keep(&mut near, i, 300_000, 1_700_000_000_123, &Activity::default(), &mut moved).await;
        assert_eq!((r.0, r.1.err(), moved, began.elapsed()), (true, Some(BROKEN), 1000, IDLE));
        assert_eq!(store::start_of(store::look(&at).1, 300_000, 1_700_000_000_123), 1000);
        assert!(store::Claim::take(&at).is_some(), "free again");
    }

    /// Between its place and the list a file is nowhere to be found by a put `again`.
    #[tokio::test]
    async fn a_file_is_claimed_until_it_is_on_the_list() {
        let t = tempfile::tempdir().unwrap();
        let i = inbox_in(t.path());
        let (at, (near, mut far)) = (i.at.clone(), tokio::io::duplex(300_000));
        far.write_all(&vec![7; 300_000]).await.unwrap();
        let (mut near, mut moved): (Pipe, _) = (Box::new(near), 0);
        let (_, kept) = keep(&mut near, i, 300_000, 1_700_000_000_123, &Activity::default(), &mut moved).await;
        let (path, claim) = kept.ok().unwrap();
        assert!(path.exists() && store::Claim::take(&at).is_none());
        drop(claim);
        assert!(store::Claim::take(&at).is_some());
    }

    #[tokio::test]
    async fn a_put_again_waits_for_the_one_before_it() {
        let d = crate::term_cmd::tests::dev(|req| (req["op"] == "list").then(|| json!({"terms": [{"id": "t"}]}))).await;
        let (state, ts) = (&d.svc.state, now_ms());
        let place = |again| place(state, Some("123456789"), ("t", "a.md"), (5, 1_700_000_000_123), again, ts);
        let Ok(Place::New(i)) = place(true).await else { panic!("never taken") };
        let began = Instant::now();
        assert_eq!(place(false).await.err(), Some(err("busy")));
        assert!(began.elapsed() < AGAIN_WAIT);
        // It does not end in time.
        assert_eq!(place(true).await.err(), Some(err("busy")));
        assert!(began.elapsed() >= AGAIN_WAIT);
        let (near, mut far) = tokio::io::duplex(100);
        let (mut near, mut moved, used): (Pipe, _, _) = (Box::new(near), 0, Activity::default());
        let before = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            far.write_all(b"hello").await.unwrap();
            let (path, claim) = keep(&mut near, i, 5, 1_700_000_000_123, &used, &mut moved).await.1.ok().unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
            state.res.add("t", Grant { path: path.clone(), how: How::Put, by: "123456789".into(), at: 1, seen: None, ok: false, dir: false, opened: false });
            drop(claim);
            path
        };
        let (path, again) = tokio::join!(before, place(true));
        assert!(matches!(again, Ok(Place::Taken(p)) if p == path));
    }

    #[test]
    fn only_what_this_device_put_there_was_taken_before() {
        let t = tempfile::tempdir().unwrap();
        let dir = std::fs::canonicalize(t.path()).unwrap();
        let grant = |name: &str, how| {
            let path = dir.join(name);
            std::fs::write(&path, "hello").unwrap();
            File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_millis(1_700_000_000_123)).unwrap();
            Grant { path, how, by: "123456789".into(), at: 1, seen: None, ok: false, dir: false, opened: false }
        };
        let find = |g: &[Grant], from, size, mtime| taken_before(g, from, "a.md", size, mtime).map(|p| p.file_name().unwrap().to_str().unwrap().to_string());
        let put = [grant("a.md", How::Put), grant("a-2.md", How::Put), grant("b.md", How::Put)];
        let ask = |g: &[Grant]| find(g, "123456789", 5, 1_700_000_000_123);
        assert_eq!(ask(&put).as_deref(), Some("a.md"), "its very name, though the other came later");
        assert_eq!(ask(&[grant("a-2.md", How::Put), grant("a-3.md", How::Put)]).as_deref(), Some("a-3.md"), "the last");
        assert_eq!(ask(&put[2..]), None);
        assert_eq!(ask(&[grant("a.md", How::Said)]), None);
        for (from, size, mtime) in [("234567891", 5, 1_700_000_000_123), ("123456789", 6, 1_700_000_000_123), ("123456789", 5, 1_700_000_000_124), ("123456789", 5, 0)] {
            assert_eq!(find(&put, from, size, mtime), None, "{from} {size} {mtime}");
        }
        std::fs::remove_file(dir.join("a.md")).unwrap();
        assert_eq!(ask(&put).as_deref(), Some("a-2.md"), "the other is gone");
    }
}
