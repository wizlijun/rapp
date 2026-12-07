//! Session files between devices: what another device asks of this one (`request`), and asking another for a session's
//! list (`list_of`). Getting a file from another is `fetch`.

use super::local::{here, in_time, list, now_ms, open};
use super::{BROKEN, CHUNK, IDLE};
use crate::activity::Activity;
use crate::peer::log_request;
use crate::state::{Peer, State};
use anyhow::Result;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, write_json};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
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
/// has the op and the result only: never a session, path or name.
pub async fn request(state: &Arc<State>, mut s: Pipe, peer: &Peer, op: Op) -> Result<()> {
    if let Op::ResGet { term, path, offset, ui } = op {
        give(state, s, peer, (&term, &path), offset, ui).await;
        return Ok(());
    }
    let what = match op {
        Op::ResList { .. } => json!({"op": "res_list"}),
        Op::ResPut { .. } => json!({"op": "res_put"}),
        _ => json!({}),
    };
    let r = match crate::term::allowed(state) {
        Err(e) => err(&e),
        Ok(_) => match op {
            Op::ResList { term } => in_time(ANSWER_WAIT, async { Ok(list(state, &term).await) }).await.unwrap_or_else(|r| r),
            _ => err("unknown op"),
        },
    };
    log_request(state, peer, what, &r);
    write_json(&mut s, &r).await?;
    s.shutdown().await?;
    taken(&mut s, TAKE_WAIT).await;
    Ok(())
}

/// Until the other side closes, `wait` at most. In a channel through the relay, a stream that is dropped loses what its
/// window (1 MiB) does not let out yet: it is kept until the other side has it all.
async fn taken(s: &mut Pipe, wait: Duration) {
    let _ = timeout(wait, s.read(&mut [0u8; 1])).await;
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
    let told = write_json(&mut s, &r).await.is_ok();
    let had = matches!(&opened, Ok(f) if f.size == offset && offset > 0);
    let (path, bytes, result, wait) = match opened {
        Err(_) => (path.to_string(), 0, r["error"].as_str().unwrap_or("failed"), TAKE_WAIT),
        Ok(f) => {
            let (bytes, result) = if told { send(&mut s, f.file, offset, f.size, &state.activity).await } else { (0, BROKEN) };
            (f.path.to_string_lossy().into_owned(), bytes, result, TAKE_FILE_WAIT)
        }
    };
    if let (false, Ok((data, device))) = (had, here(state)) {
        let how = state.res.list(term).iter().find(|g| g.path.to_str() == Some(&path)).map(|g| g.how.as_str());
        let line = json!({"ts": ts, "op": "get", "dir": "out", "peer": peer.id, "term": term, "path": path, "bytes": bytes, "how": how, "ui": ui, "result": result});
        super::log::noted(state, data, device, line).await;
    }
    // A stream given up here must not end like one whose file got shorter: it is left open until the other side gives
    // it up too, which it does after the same time.
    if result != BROKEN {
        let _ = timeout(IDLE, s.shutdown()).await;
    }
    taken(&mut s, wait).await;
}

/// Sends the bytes of `file` from `offset` to `size`, never more, however long it is by now. How many went, and `ok`,
/// `changed` (the file ended before `size`) or `BROKEN` (so does one that cannot be read on). No update restarts the
/// service while bytes move (`activity`).
async fn send(s: &mut Pipe, file: std::fs::File, offset: u64, size: u64, activity: &Activity) -> (u64, &'static str) {
    let (mut file, mut buf, mut sent) = (tokio::fs::File::from_std(file), vec![0; CHUNK], 0);
    let all = size.saturating_sub(offset);
    if all > 0 && file.seek(std::io::SeekFrom::Start(offset)).await.is_err() {
        return (0, BROKEN);
    }
    while sent < all {
        let most = (all - sent).min(CHUNK as u64) as usize;
        let mut out = match timeout(IDLE, file.read(&mut buf[..most])).await {
            Ok(Ok(n)) if n > 0 => &buf[..n],
            Ok(Ok(_)) => return (sent, "changed"),
            _ => return (sent, BROKEN),
        };
        while !out.is_empty() {
            match timeout(IDLE, s.write(out)).await {
                Ok(Ok(n)) if n > 0 => {
                    activity.touch();
                    (out, sent) = (&out[n..], sent + n as u64);
                }
                _ => return (sent, BROKEN),
            }
        }
    }
    (sent, "ok")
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
        Some(json!({"addr": rapp_net::res_addr::format(id, term, path), "path": path, "how": i["how"].as_str(), "by": i["by"].as_str(),
            "at": i["at"].as_u64(), "size": i["size"].as_u64(), "exists": i["exists"] == true}))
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

    /// What `send` gives, and how many bytes came.
    async fn sent(file: std::fs::File, offset: u64, size: u64) -> ((u64, &'static str), usize) {
        let (near, mut far) = tokio::io::duplex(1000);
        let mut near: Pipe = Box::new(near);
        let mut got = Vec::new();
        let give = async move { send(&mut near, file, offset, size, &Activity::default()).await };
        let (r, n) = tokio::join!(give, far.read_to_end(&mut got));
        (r, n.unwrap())
    }

    #[tokio::test]
    async fn exactly_what_was_announced_is_sent() {
        assert_eq!(sent(files().0, 0, 300_000).await, ((300_000, "ok"), 300_000));
        assert_eq!(sent(files().0, 299_000, 300_000).await, ((1000, "ok"), 1000));
        for offset in [300_000, 300_001, u64::MAX] {
            assert_eq!(sent(files().0, offset, 300_000).await, ((0, "ok"), 0));
        }
        // It has grown since, or got shorter.
        let (r, mut w) = files();
        w.write_all(&[8; 1000]).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((300_000, "ok"), 300_000));
        let (r, w) = files();
        w.set_len(200_000).unwrap();
        assert_eq!(sent(r, 0, 300_000).await, ((200_000, "changed"), 200_000));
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
        assert_eq!(send(&mut near, files().0, 0, 300_000, &used).await, (1000, BROKEN));
        assert_eq!(began.elapsed(), IDLE);
        assert!(!used.quiet_for(Duration::from_secs(600)), "an update waits for it");
    }
}
