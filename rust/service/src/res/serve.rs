//! Session files between devices: what another device asks of this one (`request`), and asking another for a session's
//! list (`list_of`). Getting a file from another is `fetch`, sending it one is `send`.

use super::fetch::{fill, MAX_MTIME};
use super::grants::{Grant, How};
use super::local::{alive, here, in_time, list, now_ms, open, saved};
use super::screen::MAX_SEEN;
use super::{name, store, BROKEN, CHUNK, IDLE};
use crate::activity::Activity;
use crate::peer::log_request;
use crate::state::{Peer, State};
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWrite, AsyncWriteExt};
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

/// Longest way to write a file that is taken from another device, in bytes; the terminal worker finds no longer ones.
const MAX_SEEN_LEN: usize = 1024;

/// `res_list`, `res_get` or `res_put` from another device, behind the gate of the terminal requests. The access record
/// has the op and the result only: never a session, path or name.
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
    log_request(state, peer, json!({"op": "res_list"}), &r);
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
/// the trace, but none when the other device already had it all.
async fn give(state: &Arc<State>, mut s: Pipe, peer: &Peer, (term, path): (&str, &str), offset: u64, ui: bool) {
    let ts = now_ms();
    let opened = match crate::term::allowed(state) {
        Err(e) => Err(err(&e)),
        Ok(_) => in_time(ANSWER_WAIT, open(state, term, path, ui)).await,
    };
    let r = match &opened {
        Ok(f) => ok(json!({"size": f.size, "mtime": f.mtime})),
        Err(r) => r.clone(),
    };
    log_request(state, peer, json!({"op": "res_get"}), &r);
    if let Some(f) = opened.as_ref().ok().filter(|f| f.tapped) {
        super::log::tapped(state, ts, ("out", peer.id.as_deref()), term, &f.path).await;
    }
    let told = write_json(&mut s, &r).await.is_ok();
    let had = matches!(&opened, Ok(f) if f.size == offset && offset > 0);
    let (path, bytes, result, wait) = match opened {
        Err(_) => (path.to_string(), 0, r["error"].as_str().unwrap_or("failed"), TAKE_WAIT),
        Ok(f) => {
            let mut bytes = 0;
            let result = if told { send(&mut s, f.file, (offset, f.size, f.mtime), &state.activity, &mut bytes).await } else { BROKEN };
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

/// Sends the bytes of `file` from `offset` to `size`; `sent` counts them. `ok`, `changed` (it no longer has the `size` and
/// `mtime` the other side was told) or `BROKEN` (so does one that cannot be read on). What was read before a file is
/// written over does not go with what is read after, so the last bytes are only sent once all of them are known to be of
/// one version: without those the other side has no whole file. No update restarts the service while bytes move (`activity`).
pub(super) async fn send(s: &mut (impl AsyncWrite + Unpin), file: File, (offset, size, mtime): (u64, u64, u64), activity: &Activity, sent: &mut u64) -> &'static str {
    let (mut file, mut buf) = (tokio::fs::File::from_std(file), vec![0; CHUNK]);
    let mut left = size.saturating_sub(offset);
    if left > 0 && file.seek(std::io::SeekFrom::Start(offset)).await.is_err() {
        return BROKEN;
    }
    while left > 0 {
        let most = left.min(CHUNK as u64) as usize;
        let mut out = match timeout(IDLE, file.read(&mut buf[..most])).await {
            Ok(Ok(n)) if n > 0 => &buf[..n],
            Ok(Ok(_)) => return "changed",
            _ => return BROKEN,
        };
        if out.len() as u64 == left {
            match file.metadata().await {
                Ok(m) if (m.len(), store::mtime_ms(&m)) == (size, mtime) => {}
                Ok(_) => return "changed",
                Err(_) => return BROKEN,
            }
        }
        while !out.is_empty() {
            match timeout(IDLE, s.write(out)).await {
                Ok(Ok(n)) if n > 0 => {
                    activity.touch();
                    (out, left, *sent) = (&out[n..], left - n as u64, *sent + n as u64);
                }
                _ => return BROKEN,
            }
        }
    }
    "ok"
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
                ok(json!({"path": path, "addr": addr}))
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

async fn tell(s: &mut Pipe, reply: &Value) {
    let _ = timeout(IDLE, write_json(s, reply)).await;
}

/// The rest of a file out of `s` into its part, and that into its place: the path. What goes wrong on the way is told at
/// once (then the first value is true): the sender has more to send, and putting the part on the disk can take a while.
/// A stream that just ends may be a lost sender's too, so the part stays.
async fn keep(s: &mut Pipe, i: Inbox, size: u64, mtime: u64, activity: &Activity, moved: &mut u64) -> (bool, Result<PathBuf, &'static str>) {
    let Inbox { part, have, at, name, claim } = i;
    let (part, end) = fill(s, part, size - have, BROKEN, (activity, std::future::pending()), moved).await;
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

/// The reply of device `id` with nothing taken at its word: only the known fields, each of its type, and addresses
/// that lead to that device and session whatever it wrote there. An item without a path is left out.
fn made_anew(reply: &Value, id: &str, term: &str) -> Value {
    if reply["ok"] != true {
        return err(reply["error"].as_str().unwrap_or("bad reply"));
    }
    let Some(items) = reply["items"].as_array() else { return err("bad reply") };
    let item = |i: &Value| {
        let path = i["path"].as_str().filter(|p| !p.is_empty())?;
        let mut item = json!({"addr": rapp_net::res_addr::format(id, term, path), "path": path, "how": i["how"].as_str(), "by": i["by"].as_str(),
            "at": i["at"].as_u64(), "size": i["size"].as_u64(), "exists": i["exists"] == true});
        let seen = i["seen"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let seen: Vec<&str> = seen.filter(|s| !s.is_empty() && s.len() <= MAX_SEEN_LEN).take(MAX_SEEN).collect();
        if !seen.is_empty() {
            item["seen"] = json!(seen);
        }
        Some(item)
    };
    ok(json!({"device": id, "term": term, "items": items.iter().filter_map(item).collect::<Vec<Value>>()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A file of 300 000 bytes, open for reading, and for changing.
    fn files() -> (std::fs::File, std::fs::File) {
        let mut w = tempfile::NamedTempFile::new().unwrap();
        w.write_all(&vec![7; 300_000]).unwrap();
        (w.reopen().unwrap(), w.into_file())
    }

    /// What `send` gives for `file` as it was told with `size` and `mtime`, and how many bytes came.
    async fn sent_as(file: std::fs::File, offset: u64, size: u64, mtime: u64) -> ((u64, &'static str), usize) {
        let (near, mut far) = tokio::io::duplex(1000);
        let mut near: Pipe = Box::new(near);
        let mut got = Vec::new();
        let give = async move {
            let mut sent = 0;
            let end = send(&mut near, file, (offset, size, mtime), &Activity::default(), &mut sent).await;
            (sent, end)
        };
        let (r, n) = tokio::join!(give, far.read_to_end(&mut got));
        (r, n.unwrap())
    }

    fn time(f: &std::fs::File) -> u64 {
        store::mtime_ms(&f.metadata().unwrap())
    }

    /// The same, told with the time it has now.
    async fn sent(file: std::fs::File, offset: u64, size: u64) -> ((u64, &'static str), usize) {
        let mtime = time(&file);
        sent_as(file, offset, size, mtime).await
    }

    #[test]
    fn made_anew_takes_only_text_as_seen() {
        let seen = |seen: Value| made_anew(&ok(json!({"items": [{"path": "/a", "seen": seen}]})), "123456789", "t")["items"][0].get("seen").cloned();
        assert_eq!(seen(json!(["docs/a", 5, null, ["x"], {"a": 1}, "", "./a"])), Some(json!(["docs/a", "./a"])));
        for none in [json!(null), json!("docs/a"), json!({"a": "b"}), json!([]), json!([5, ""])] {
            assert_eq!(seen(none.clone()), None, "{none}");
        }
        let (fits, long) = ("长".repeat(341) + "a", "长".repeat(342));
        assert_eq!((fits.len(), seen(json!([long, fits]))), (1024, Some(json!([fits]))));
        let many: Vec<String> = (0..12).map(|i| format!("./{i}")).collect();
        assert_eq!(seen(json!(many)), Some(json!(many[..8])));
    }

    #[tokio::test]
    async fn exactly_what_was_announced_is_sent() {
        assert_eq!(sent(files().0, 0, 300_000).await, ((300_000, "ok"), 300_000));
        assert_eq!(sent(files().0, 299_000, 300_000).await, ((1000, "ok"), 1000));
        for offset in [300_000, 300_001, u64::MAX] {
            assert_eq!(sent(files().0, offset, 300_000).await, ((0, "ok"), 0));
        }
        let empty = tempfile::tempfile().unwrap();
        assert_eq!(sent(empty, 0, 0).await, ((0, "ok"), 0));
    }

    #[tokio::test]
    async fn the_last_bytes_of_a_file_that_changed_are_not_sent() {
        // In whole chunks: what was sent before the last one.
        let before = 300_000 / CHUNK as u64 * CHUNK as u64;
        // It has grown since, or got shorter.
        let (r, mut w) = files();
        w.write_all(&[8; 1000]).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((before, "changed"), before as usize));
        let (r, w) = files();
        w.set_len(200_000).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((200_000, "changed"), 200_000));
        // Written over: the size is the same, the time is not. A time is told in ms, so less than one is no change.
        let at = |us| std::time::UNIX_EPOCH + Duration::from_micros(us);
        for (us, want) in [(1_700_000_000_123_000, (300_000, "ok")), (1_700_000_000_123_456, (300_000, "ok")), (1_700_000_000_124_000, (before, "changed")), (1_600_000_000_000_000, (before, "changed"))] {
            let (r, w) = files();
            w.set_modified(at(us)).unwrap();
            assert_eq!(sent_as(r, 0, 300_000, 1_700_000_000_123).await, (want, want.0 as usize), "{us}");
        }
        let (r, _w) = files();
        assert_eq!(sent_as(r, 299_000, 300_000, 1).await, ((0, "changed"), 0), "one chunk is the last");
    }

    #[tokio::test]
    async fn a_file_that_cannot_be_read_has_not_changed() {
        let t = tempfile::NamedTempFile::new().unwrap();
        let w = std::fs::File::options().write(true).open(t.path()).unwrap();
        assert_eq!(sent(w, 0, 300_000).await, ((0, BROKEN), 0));
        #[cfg(unix)]
        {
            // No place in it can be gone to.
            let (r, _w) = std::io::pipe().unwrap();
            assert_eq!(sent(std::os::fd::OwnedFd::from(r).into(), 1000, 300_000).await, ((0, BROKEN), 0));
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_reader_that_stands_still_is_given_up() {
        let (near, _far) = tokio::io::duplex(1000);
        let mut near: Pipe = Box::new(near);
        let (began, used) = (tokio::time::Instant::now(), Activity::default());
        let (file, mut sent) = (files().0, 0);
        let mtime = time(&file);
        assert_eq!(send(&mut near, file, (0, 300_000, mtime), &used, &mut sent).await, BROKEN);
        assert_eq!((sent, began.elapsed()), (1000, IDLE));
        assert!(!used.quiet_for(Duration::from_secs(600)), "an update waits for it");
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
