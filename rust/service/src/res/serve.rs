//! Session files between devices: what another device asks of this one (`request`), and asking another for a session's
//! list (`list_of`). Getting a file from another is `fetch`, sending it one is `send`.

use super::grants::{Grant, How};
use super::local::{alive, here, in_time, list, now_ms, open, saved};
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
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::time::timeout;

/// How long another device has for its list, finding a way to it included: less than the 30 s `rapp res` waits.
const LIST_WAIT: Duration = Duration::from_secs(25);

/// How long this device takes to find a reply for another: that one gives up after 20 s, and then closes the direct
/// connection it holds with everything on it.
const ANSWER_WAIT: Duration = Duration::from_secs(15);

/// How long the other device has to take a reply; it gives up on one after 20 s itself.
const TAKE_WAIT: Duration = Duration::from_secs(20);

/// The same after the bytes of a file: what is still on its way (1 MiB in a channel) can take minutes through a slow relay.
const TAKE_FILE_WAIT: Duration = Duration::from_secs(300);

/// `res_list`, `res_get` or `res_put` from another device, behind the gate of the terminal requests. The access record
/// has the op and the result only: never a session, path or name; of a list only a refusal.
pub async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> anyhow::Result<()> {
    let term = match op {
        Op::ResList { term } => term,
        Op::ResGet { term, path, offset, ui } => {
            give(state, s, peer, (&term, &path), offset, ui).await;
            return Ok(());
        }
        // Its `offset` is only what the sender supposes: the reply says where to begin.
        Op::ResPut { term, name, size, mtime, .. } => {
            take(state, s, peer, (&term, &name), size, mtime).await;
            return Ok(());
        }
        _ => return write_json(&mut s, &err("unknown op")).await,
    };
    let r = match crate::term::allowed(state) {
        Err(e) => err(&e),
        Ok(_) => in_time(ANSWER_WAIT, async { Ok(list(state, &term).await) }).await.unwrap_or_else(|r| r),
    };
    // Asked again and again while a terminal is in view, so a success writes nothing.
    if r["ok"] != true {
        log_request(state, peer, json!({"op": "res_list"}), &r);
    }
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// Until the other side closes, `wait` at most. In a channel through the relay, a stream that is dropped loses what its
/// window (1 MiB) does not let out yet: it is kept until the other side has it all. What that one still sends is thrown away.
async fn taken(s: &mut Pipe, wait: Duration) {
    let _ = timeout(wait, tokio::io::copy(s, &mut tokio::io::sink())).await;
}

/// `res_get`: `{"ok":true,"size","mtime"}` and the bytes of the file from `offset` on, or the refusal alone. One line in
/// the trace, but none when nothing lies behind `offset`: the other device has it all, or only wants to know the size.
async fn give(state: &Arc<State>, mut s: Pipe, peer: &Peer, (term, path): (&str, &str), offset: u64, ui: bool) {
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
    let told = write_json(&mut s, &r).await.is_ok();
    let had = matches!(&opened, Ok(f) if f.size <= offset && offset > 0);
    let (path, bytes, result, wait) = match opened {
        Err(_) => (path.to_string(), 0, r["error"].as_str().unwrap_or("failed"), TAKE_WAIT),
        Ok(f) => {
            let mut bytes = 0;
            // No update restarts the service while bytes move.
            let result = if told { send(&mut s, f.file, (offset, f.size, f.mtime), |_| state.activity.touch(), &mut bytes).await } else { BROKEN };
            (f.path.to_string_lossy().into_owned(), bytes, result, TAKE_FILE_WAIT)
        }
    };
    if let (false, Ok((data, device))) = (had, here(state)) {
        let how = state.res.list(term).iter().find(|g| g.path.to_str() == Some(&path)).map(|g| g.how.as_str());
        let line = json!({"ts": ts, "op": "get", "dir": "out", "peer": peer.id, "term": term, "path": path, "bytes": bytes, "how": how, "ui": ui, "result": result});
        super::log::noted(state, data, device, line).await;
    }
    // A stream given up here must not end like one whose file changed: it is left open until the other side gives
    // it up too, which it does after the same time.
    if result != BROKEN {
        let _ = timeout(IDLE, s.shutdown()).await;
    }
    taken(&mut s, wait).await;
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

/// The place for `name` from the device `from`, which says itself who it is: that only picks the directory. `Err` is the
/// refusal as a reply.
async fn inbox(state: &Arc<State>, from: Option<&str>, (term, name): (&str, &str), size: u64, mtime: u64, ts: u64) -> Result<Inbox, Value> {
    let (data, _) = here(state)?;
    let from = from.ok_or_else(|| err("no device id"))?;
    if mtime > MAX_MTIME {
        return Err(err("bad request"));
    }
    alive(state, term).await?;
    let (day, name) = (crate::ai_usage::time::day((ts / 1000) as i64).replace('-', ""), name::safe_name(name));
    let at = store::sent_path(&data, from, &day, &name, size, mtime);
    let work = move || {
        let claim = store::Claim::take(&at).ok_or("busy")?;
        let have = store::start_of(store::look(&at).1, size, mtime);
        let part = store::open_part(&data, &at, have).map_err(|e| store::why(&e))?;
        Ok(Inbox { part, have, at, name, claim })
    };
    let opened: Result<Inbox, &str> = tokio::task::spawn_blocking(work).await.map_err(|_| err("failed"))?;
    opened.map_err(err)
}

/// `res_put`: `{"ok":true,"have"}`, then the bytes from `have` to `size` come, and `{"ok":true,"path","addr"}` once the file
/// is in its place and on the session's list; or the refusal, at any point. One line in the trace.
async fn take(state: &Arc<State>, mut s: Pipe, peer: &Peer, (term, name): (&str, &str), size: u64, mtime: u64) {
    let ts = now_ms();
    let ready = match crate::term::allowed(state) {
        Err(e) => Err(err(&e)),
        Ok(_) => in_time(ANSWER_WAIT, inbox(state, peer.id.as_deref(), (term, name), size, mtime, ts)).await,
    };
    let r = match &ready {
        Ok(i) => ok(json!({"have": i.have})),
        Err(r) => r.clone(),
    };
    log_request(state, peer, json!({"op": "res_put"}), &r);
    // To one that is gone it makes no difference: nothing comes from there either.
    tell(&mut s, &r).await;
    let (mut path, mut bytes, mut last) = (name.to_string(), 0, None);
    let mut result = r["error"].as_str().unwrap_or("ok");
    if let Ok(i) = ready {
        path = i.at.with_file_name(&i.name).to_string_lossy().into_owned();
        let (told, kept) = keep(&mut s, i, size, mtime, &state.activity, &mut bytes).await;
        let reply = match kept {
            Ok(p) => {
                path = p.to_string_lossy().into_owned();
                let by = peer.id.clone().unwrap_or_default();
                state.res.add(term, Grant { path: p, how: How::Put, by, at: now_ms(), seen: None, ok: false });
                saved(state).await;
                let addr = here(state).map(|(_, device)| rapp_net::res_addr::format(&device, term, &path)).ok();
                ok(json!({"path": told_path(&path), "addr": addr}))
            }
            Err(e) => {
                result = e;
                err(e)
            }
        };
        last = (!told).then_some(reply);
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

/// The rest of a file out of `s` into its part, and that into its place: the path. What goes wrong on the way is told at
/// once (then the first value is true): the sender has more to send, and putting the part on the disk can take a while.
/// A stream that just ends may be a lost sender's too, so the part stays.
async fn keep(s: &mut Pipe, i: Inbox, size: u64, mtime: u64, activity: &Activity, moved: &mut u64) -> (bool, Result<PathBuf, &'static str>) {
    let Inbox { part, have, at, name, claim } = i;
    let (part, end) = fill(s, part, size - have, BROKEN, (|| activity.touch(), std::future::pending()), moved).await;
    if let Err(e) = end {
        tell(s, &err(e)).await;
    }
    let work = move || {
        let _claim = claim;
        store::settle_new(part, &at, &name, mtime, end)
    };
    (end.is_err(), tokio::task::spawn_blocking(work).await.unwrap_or(Err("failed")))
}

/// What session `term` of the device `id` has handed over, in the shape of this device's own list, or why not: its
/// refusal as it is (`unknown op` from an older version), or what kept it from being asked.
pub async fn list_of(state: &State, id: &str, term: &str) -> Value {
    let op = Op::ResList { term: term.to_string() };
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
        state.res.add("t", Grant { path: f.clone(), how: How::Said, by: "t".into(), at: 1, seen: None, ok: false });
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
        assert_eq!((kept, said), ((true, Err("cannot write")), err("cannot write")));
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
        assert_eq!((r, moved, began.elapsed()), ((true, Err(BROKEN)), 1000, IDLE));
        assert_eq!(store::start_of(store::look(&at).1, 300_000, 1_700_000_000_123), 1000);
        assert!(store::Claim::take(&at).is_some(), "free again");
    }
}
