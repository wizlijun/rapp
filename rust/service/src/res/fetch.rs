//! Getting a file that a session of another device handed over (spec §4.2, get).

use super::local::{here, now_ms, open};
use super::store::{self, Held};
use super::{CHUNK, IDLE};
use crate::state::State;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// How often the other device is asked before its file counts as one that does not stop changing.
const ASKS: usize = 5;
/// The last ms of the year 9999: a file's time past this is not taken for one.
const MAX_MTIME: u64 = 253_402_300_799_999;

/// What is wanted, and from where.
struct Want<'a> {
    device: &'a str,
    term: &'a str,
    path: &'a str,
    ui: bool,
}

/// IPC `res_get` `{"addr","ui"}`: the file of that address as a path on this device, with one line in the trace. An
/// address of this very device gives the file itself.
pub async fn get(state: &Arc<State>, cmd: &Value) -> Value {
    let (data, own) = match here(state) {
        Ok(h) => h,
        Err(r) => return r,
    };
    let addr = cmd["addr"].as_str().and_then(rapp_net::res_addr::parse).filter(|(d, ..)| rapp_net::crypto::is_valid_id(d));
    let Some((device, term, path)) = addr else { return err("bad address") };
    let (ts, mine, ui) = (now_ms(), device == own, cmd["ui"] == true);
    let mut moved = 0;
    let r = if mine {
        match open(state, &term, &path, ui).await {
            Ok(f) => ok(json!({"path": f.path.to_string_lossy(), "bytes": f.size, "fresh": false})),
            Err(r) => r,
        }
    } else {
        let Some(dest) = store::local_path(&data, &device, &path) else { return err("bad address") };
        fetch(state, &data, &dest, &Want { device: &device, term: &term, path: &path, ui }, &mut moved).await
    };
    let result = r["error"].as_str().or(r["why"].as_str()).unwrap_or("ok");
    let (dir, peer) = if mine { ("local", None) } else { ("in", Some(&device)) };
    let line = json!({"ts": ts, "op": "get", "dir": dir, "peer": peer, "term": term, "path": path, "bytes": moved, "how": null, "ui": ui, "result": result});
    super::log::noted(state, data, own, line).await;
    r
}

/// The reply for a file of another device. Where that one is not there, or no longer has the file, the copy from before
/// does (`stale`). `moved` counts the bytes that came.
async fn fetch(state: &State, data: &Path, dest: &Path, want: &Want<'_>, moved: &mut u64) -> Value {
    let Some(_claim) = store::Claim::take(dest) else { return err("busy") };
    let at = dest.to_path_buf();
    let Ok((copy, part)) = tokio::task::spawn_blocking(move || store::look(&at)).await else { return err("failed") };
    let path = dest.to_string_lossy();
    match (bring(state, data, dest, want, copy, part, moved).await, copy) {
        (Ok((bytes, fresh)), _) => ok(json!({"path": path, "bytes": bytes, "fresh": fresh})),
        (Err(why), Some(c)) if matches!(why.as_str(), "offline" | "gone" | "no session") => ok(json!({"path": path, "stale": true, "why": why, "at": c.at})),
        (Err(why), _) => err(&why),
    }
}

/// Makes `dest` the file as it is now: its size, and whether anything had to be done. The first reply tells whether the
/// copy is still the same, so it is asked for what follows a copy of that size: nothing. Only then is it known whether
/// `part` is the start of this file, and what to ask for.
async fn bring(state: &State, data: &Path, dest: &Path, want: &Want<'_>, copy: Option<Held>, part: Option<Held>, moved: &mut u64) -> Result<(u64, bool), String> {
    let mut offset = copy.or(part).map_or(0, |h| h.size);
    for _ in 0..ASKS {
        let op = Op::ResGet { term: want.term.into(), path: want.path.into(), offset, ui: want.ui };
        let (s, head) = crate::pipe::stream(state, want.device, &op).await.map_err(|e| e.as_str().to_string())?;
        if head["ok"] != true {
            return Err(head["error"].as_str().unwrap_or("bad reply").into());
        }
        let (Some(size), Some(mtime)) = (head["size"].as_u64(), head["mtime"].as_u64().filter(|t| *t <= MAX_MTIME)) else {
            return Err("bad reply".into());
        };
        if copy.is_some_and(|c| (c.size, c.mtime) == (size, mtime)) {
            return Ok((size, false));
        }
        let have = part.filter(|p| p.mtime == mtime && p.size <= size).map_or(0, |p| p.size);
        if have == offset {
            receive(s, data, dest, have, size, mtime, moved).await?;
            return Ok((size, true));
        }
        offset = have;
    }
    Err("changed".into())
}

/// The bytes from `have` to `size` out of `s`, behind those of the part, and the part in its place. A stream that ends
/// before that is the other device's way to say that the file got shorter; a connection that is lost is an error on it.
async fn receive(mut s: Pipe, data: &Path, dest: &Path, have: u64, size: u64, mtime: u64, moved: &mut u64) -> Result<(), &'static str> {
    let (root, at) = (data.to_path_buf(), dest.to_path_buf());
    let opened = tokio::task::spawn_blocking(move || store::open_part(&root, &at, have)).await;
    let mut f = tokio::fs::File::from_std(opened.map_err(|_| "failed")?.map_err(|e| store::why(&e))?);
    let (mut left, mut buf) = (size - have, vec![0; CHUNK]);
    let mut end = Ok(());
    while left > 0 && end.is_ok() {
        let most = left.min(CHUNK as u64) as usize;
        end = match timeout(IDLE, s.read(&mut buf[..most])).await {
            Ok(Ok(0)) => Err("changed"),
            Ok(Ok(n)) => {
                (*moved, left) = (*moved + n as u64, left - n as u64);
                f.write_all(&buf[..n]).await.map_err(|e| store::why(&e))
            }
            Ok(Err(_)) | Err(_) => Err("broken off"),
        };
    }
    // Writes are only handed on by `write_all`: the last one's error comes out here.
    let flushed = f.flush().await.map_err(|e| store::why(&e));
    let (f, at) = (f.into_std().await, dest.to_path_buf());
    tokio::task::spawn_blocking(move || store::settle(f, &at, mtime, end.and(flushed))).await.map_err(|_| "failed")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test(start_paused = true)]
    async fn a_stream_that_stands_still_is_given_up_and_the_part_kept() {
        let t = tempfile::tempdir().unwrap();
        let dest = store::local_path(t.path(), "123456789", "/d/a").unwrap();
        let (mut far, near) = tokio::io::duplex(1 << 20);
        far.write_all(&[1; 1000]).await.unwrap();
        let (began, mut moved) = (tokio::time::Instant::now(), 0);
        let slow = async {
            // Slow is not still: there is no limit on the whole.
            for _ in 0..5 {
                tokio::time::sleep(IDLE - Duration::from_secs(1)).await;
                far.write_all(&[2; 10]).await.unwrap();
            }
            std::future::pending::<()>().await
        };
        let r = tokio::select! {
            r = receive(Box::new(near), t.path(), &dest, 0, 5000, 1_700_000_000_123, &mut moved) => r,
            _ = slow => unreachable!(),
        };
        assert_eq!((r, moved), (Err("broken off"), 1050));
        assert_eq!(began.elapsed().as_secs(), 5 * 59 + 60);
        let (copy, part) = store::look(&dest);
        assert_eq!((copy, part.map(|p| (p.size, p.mtime))), (None, Some((1050, 1_700_000_000_123))));
    }
}
