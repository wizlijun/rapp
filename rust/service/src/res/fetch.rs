//! Getting a file that a session of another device handed over (spec §4.2, get).

use super::local::{here, now_ms, open, own_lack};
use super::store::{self, Held};
use super::{BROKEN, CHUNK, IDLE};
use crate::activity::Activity;
use crate::ipc::Asker;
use crate::pipe::PipeErr;
use crate::state::State;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::File;
use std::future::Future;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// How often the other device is asked before its file counts as one that does not stop changing.
const ASKS: usize = 5;
/// The last ms of the year 9999: a file's time past this is not taken for one.
pub(super) const MAX_MTIME: u64 = 253_402_300_799_999;

/// What is wanted, and from where.
struct Want<'a> {
    device: &'a str,
    term: &'a str,
    path: &'a str,
    ui: bool,
    asker: Asker,
}

/// The file as the header of the reply has it, and how many of its bytes the part has.
struct Head {
    have: u64,
    size: u64,
    mtime: u64,
}

/// IPC `res_get` `{"addr","ui"}`: the file of that address as a path on this device, with one line in the trace. An
/// address of this very device gives the file itself. When `asker` goes away the transfer is broken off.
pub async fn get(state: &Arc<State>, cmd: &Value, asker: Asker) -> Value {
    let (data, own) = match here(state) {
        Ok(h) => h,
        Err(r) => return own_lack(r),
    };
    let addr = cmd["addr"].as_str().and_then(rapp_net::res_addr::parse).filter(|(d, ..)| rapp_net::crypto::is_valid_id(d));
    let Some((device, term, path)) = addr else { return err("bad address") };
    let (ts, mine, ui) = (now_ms(), device == own, cmd["ui"] == true);
    let mut moved = 0;
    let r = if mine {
        match open(state, &term, &path, ui).await {
            Ok(f) => {
                if f.tapped {
                    super::log::tapped(state, ts, ("local", None), &term, &f.path).await;
                }
                ok(json!({"path": f.path.to_string_lossy(), "bytes": f.size, "fresh": false}))
            }
            Err(r) => own_lack(r),
        }
    } else {
        match store::local_path(&data, &device, &path) {
            Ok(dest) => fetch(state, &data, &dest, &Want { device: &device, term: &term, path: &path, ui, asker }, &mut moved).await,
            Err("bad address") => return err("bad address"),
            Err(e) => err(e),
        }
    };
    let result = r["error"].as_str().or(r["why"].as_str()).unwrap_or("ok");
    let (dir, peer) = if mine { ("local", None) } else { ("in", Some(&device)) };
    let line = json!({"ts": ts, "op": "get", "dir": dir, "peer": peer, "term": term, "path": path, "bytes": moved, "how": null, "ui": ui, "result": result});
    super::log::noted(state, data, own, line).await;
    r
}

/// The reply for a file of another device. Where that one cannot be asked, or no longer has the file, the copy from before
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

/// What comes as a failure on the way to a device, but is an answer: that one's to the hello, or the relay's to this
/// device's key. Only a person can do something about it.
const ANSWERS: [&str; 7] = ["not trusted", "host key mismatch", "password required", "bad password", "bad key", "key changed", "relay identity mismatch"];

/// Why a device could not be asked, as the reply has it. Whatever else went wrong on the way is `offline`, whichever side
/// it is on: its text is in no words of the user's, and may have addresses in it.
fn unasked(e: PipeErr) -> String {
    match e {
        PipeErr::Other(why) if !ANSWERS.contains(&why.as_str()) => PipeErr::Offline.as_str().into(),
        e => e.as_str().into(),
    }
}

/// `op` to `device`: the stream behind its reply, and the reply, which is `ok`. Any other is the error.
pub(super) async fn ask(state: &State, device: &str, op: &Op, asker: &Asker) -> Result<(Pipe, Value), String> {
    let (s, head) = tokio::select! {
        r = crate::pipe::stream(state, device, op) => r.map_err(unasked)?,
        _ = asker.gone() => return Err(BROKEN.into()),
    };
    if head["ok"] != true {
        return Err(refusal(&head));
    }
    Ok((s, head))
}

/// The error of a reply that is not `ok`.
pub(super) fn refusal(reply: &Value) -> String {
    reply["error"].as_str().unwrap_or("bad reply").into()
}

/// Makes `dest` the file as it is now: its size, and whether anything had to be done. The first reply tells whether the
/// copy is still the same, so it is asked for what follows a copy of that size: nothing. Only then is it known whether
/// `part` is the start of this file, and what to ask for.
async fn bring(state: &State, data: &Path, dest: &Path, want: &Want<'_>, copy: Option<Held>, part: Option<Held>, moved: &mut u64) -> Result<(u64, bool), String> {
    let mut offset = copy.or(part).map_or(0, |h| h.size);
    for _ in 0..ASKS {
        let op = Op::ResGet { term: want.term.into(), path: want.path.into(), offset, ui: want.ui };
        let (s, head) = ask(state, want.device, &op, &want.asker).await?;
        let (Some(size), Some(mtime)) = (head["size"].as_u64(), head["mtime"].as_u64().filter(|t| *t <= MAX_MTIME)) else {
            return Err("bad reply".into());
        };
        if copy.is_some_and(|c| (c.size, c.mtime) == (size, mtime)) {
            return Ok((size, false));
        }
        let have = store::start_of(part, size, mtime);
        if have == offset {
            let used = (&state.activity, &want.asker);
            receive(s, data, dest, Head { have, size, mtime }, used, moved).await?;
            return Ok((size, true));
        }
        offset = have;
    }
    Err("changed".into())
}

/// The bytes from `have` to `size` out of `s`, behind those of the part, and the part in its place. A stream that ends
/// before that is the other device's way to say that the file changed; a connection that is lost is an error on it.
async fn receive(mut s: Pipe, data: &Path, dest: &Path, Head { have, size, mtime }: Head, (activity, asker): (&Activity, &Asker), moved: &mut u64) -> Result<(), &'static str> {
    let (root, at) = (data.to_path_buf(), dest.to_path_buf());
    let opened = tokio::task::spawn_blocking(move || store::open_part(&root, &at, have)).await;
    let f = opened.map_err(|_| "failed")?.map_err(|e| store::why(&e))?;
    let (f, end) = fill(&mut s, f, size - have, "changed", (activity, asker.gone()), moved).await;
    let at = dest.to_path_buf();
    tokio::task::spawn_blocking(move || store::settle(f, &at, mtime, end)).await.map_err(|_| "failed")?
}

/// Writes `left` bytes out of `s` into the part `f`; `moved` counts them. It ends early as `short` when the stream does, as
/// `BROKEN` when that stands still or is lost, or once `gone` is done, and with the reason when the part cannot be
/// written. No update restarts the service while bytes move (`activity`).
pub(super) async fn fill(s: &mut Pipe, f: File, mut left: u64, short: &'static str, (activity, gone): (&Activity, impl Future<Output = ()>), moved: &mut u64) -> (File, Result<(), &'static str>) {
    let (mut f, mut buf, mut end) = (tokio::fs::File::from_std(f), vec![0; CHUNK], Ok(()));
    let mut gone = std::pin::pin!(gone);
    while left > 0 && end.is_ok() {
        let most = left.min(CHUNK as u64) as usize;
        let got = tokio::select! {
            r = timeout(IDLE, s.read(&mut buf[..most])) => r,
            _ = &mut gone => {
                end = Err(BROKEN);
                break;
            }
        };
        end = match got {
            Ok(Ok(0)) => Err(short),
            Ok(Ok(n)) => {
                activity.touch();
                (*moved, left) = (*moved + n as u64, left - n as u64);
                f.write_all(&buf[..n]).await.map_err(|e| store::why(&e))
            }
            Ok(Err(_)) | Err(_) => Err(BROKEN),
        };
    }
    // Writes are only handed on by `write_all`: the last one's error comes out here.
    let flushed = f.flush().await.map_err(|e| store::why(&e));
    (f.into_std().await, end.and(flushed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::attended;
    use std::time::Duration;

    #[test]
    fn what_was_no_answer_is_offline() {
        for why in ["relay unreachable: invalid remote address: 10.0.0.2:0", "no reply", "timed out", "stream closed", "limit", "connection lost", ""] {
            assert_eq!(unasked(PipeErr::Other(why.into())), "offline", "{why}");
        }
        assert_eq!(unasked(PipeErr::Offline), "offline");
        for why in ANSWERS {
            assert_eq!(unasked(PipeErr::Other(why.into())), why);
        }
        assert_eq!(unasked(PipeErr::NoKey), "no key");
        assert_eq!(unasked(PipeErr::Refused("denied".into())), "denied");
    }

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
        let (head, used, (_program, conn)) = (Head { have: 0, size: 5000, mtime: 1_700_000_000_123 }, Activity::default(), tokio::io::duplex(1));
        let mut conn = tokio::io::BufReader::new(conn);
        let (root, at, count, activity) = (t.path(), &dest, &mut moved, &used);
        let r = tokio::select! {
            r = attended(&mut conn, |asker| async move { receive(Box::new(near), root, at, head, (activity, &asker), count).await }) => r,
            _ = slow => unreachable!(),
        };
        assert!(!used.quiet_for(Duration::from_secs(600)), "an update waits for it");
        assert_eq!((r, moved), (Err(BROKEN), 1050));
        assert_eq!(began.elapsed().as_secs(), 5 * 59 + 60);
        let (copy, part) = store::look(&dest);
        assert_eq!((copy, part.map(|p| (p.size, p.mtime))), (None, Some((1050, 1_700_000_000_123))));
    }
}
