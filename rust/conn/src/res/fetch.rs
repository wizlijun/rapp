//! Getting a file that a session of another device handed over (spec §4.2, get), and reading the list of one.

use super::store::{self, Held};
use super::{BROKEN, CHUNK, IDLE};
use crate::Pipe;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::fs::File;
use std::future::Future;
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::timeout;

/// How often the other device is asked before its file counts as one that does not stop changing.
const ASKS: usize = 5;
/// The last ms of the year 9999: a file's time past this is not taken for one.
pub const MAX_MTIME: u64 = 253_402_300_799_999;
/// Most ways one file is written that a list tells.
pub const MAX_SEEN: usize = 8;
/// Longest way to write a file that is taken from another device, in bytes; the terminal worker finds no longer ones.
const MAX_SEEN_LEN: usize = 1024;

/// What is wanted of the other device.
pub struct Want<'a> {
    pub term: &'a str,
    pub path: &'a str,
    /// A person tapped it.
    pub ui: bool,
    /// Only when no more bytes than this must come; None: however many.
    pub ask_over: Option<u64>,
}

/// The other device, as the one who gets a file from it reaches it.
pub trait Giver: Sync {
    /// `op` to it: the stream behind its reply, and the reply, which is `ok`. Any other is the error, and so is what kept
    /// it from being asked (`unasked`), or `BROKEN` once `unwanted` is done.
    fn ask(&self, op: &Op) -> impl Future<Output = Result<(Pipe, Value), String>> + Send;

    /// Some bytes came.
    fn moves(&self);

    /// Once the file is no longer wanted; never, while it is.
    fn unwanted(&self) -> impl Future<Output = ()> + Send;
}

/// The file as the header of the reply has it, and how many of its bytes the part has.
struct Head {
    have: u64,
    size: u64,
    mtime: u64,
}

/// How `bring` ended, with the size of the file.
enum Brought {
    /// The copy was the same.
    Same(u64),
    New(u64),
    /// More must come than `Want::ask_over`: nothing did.
    Big(u64),
}

/// The error of a get that moved nothing because of `Want::ask_over`.
pub const BIG: &str = "big";

/// Makes `dest` (`store::local_path`) the file of `giver` as it is now: `{"ok":true,"path","bytes","fresh"}`. Where that one
/// cannot be asked, or no longer has the file, the copy from before does (`stale`, with `why` and `at`). The error `BIG` has
/// the `size` of the file with it. `moved` counts the bytes that came.
pub async fn fetch(data: &Path, dest: &Path, giver: &impl Giver, want: &Want<'_>, moved: &mut u64) -> Value {
    let Some(_claim) = store::Claim::take(dest) else { return err("busy") };
    let at = dest.to_path_buf();
    let Ok((copy, part)) = tokio::task::spawn_blocking(move || store::look(&at)).await else { return err("failed") };
    let path = dest.to_string_lossy();
    match (bring(data, dest, giver, want, copy, part, moved).await, copy) {
        (Ok(Brought::Same(bytes)), _) => ok(json!({"path": path, "bytes": bytes, "fresh": false})),
        (Ok(Brought::New(bytes)), _) => ok(json!({"path": path, "bytes": bytes, "fresh": true})),
        (Ok(Brought::Big(size)), _) => {
            let mut r = err(BIG);
            r["size"] = json!(size);
            r
        }
        (Err(why), Some(c)) if matches!(why.as_str(), "offline" | "gone" | "no session") => ok(json!({"path": path, "stale": true, "why": why, "at": c.at})),
        (Err(why), _) => err(&why),
    }
}

/// What comes as a failure on the way to a device, but is an answer: that one's to the hello, or the relay's to this
/// device's key. Only a person can do something about it.
pub const ANSWERS: [&str; 7] = ["not trusted", "host key mismatch", "password required", "bad password", "bad key", "key changed", "relay identity mismatch"];

/// Why a device could not be asked, as the reply has it. Whatever else went wrong on the way is `offline`, whichever side
/// it is on: its text is in no words of the user's, and may have addresses in it.
pub fn unasked(why: &str) -> &str {
    if ANSWERS.contains(&why) {
        why
    } else {
        "offline"
    }
}

/// The error of a reply that is not `ok`.
pub fn refusal(reply: &Value) -> String {
    reply["error"].as_str().unwrap_or("bad reply").into()
}

/// Makes `dest` the file as it is now. The first reply tells whether the copy is still the same, so it is asked for what
/// follows a copy of that size: nothing. Only then is it known whether `part` is the start of this file, and what to ask
/// for. With a limit (`ask_over`) the first ask is for what lies behind any file: the size comes, and no byte.
async fn bring(data: &Path, dest: &Path, giver: &impl Giver, want: &Want<'_>, copy: Option<Held>, part: Option<Held>, moved: &mut u64) -> Result<Brought, String> {
    let mut offset = if want.ask_over.is_some() { u64::MAX } else { copy.or(part).map_or(0, |h| h.size) };
    for _ in 0..ASKS {
        let op = Op::ResGet { term: want.term.into(), path: want.path.into(), offset, ui: want.ui };
        let (s, head) = giver.ask(&op).await?;
        let (Some(size), Some(mtime)) = (head["size"].as_u64(), head["mtime"].as_u64().filter(|t| *t <= MAX_MTIME)) else {
            return Err("bad reply".into());
        };
        if copy.is_some_and(|c| (c.size, c.mtime) == (size, mtime)) {
            return Ok(Brought::Same(size));
        }
        let have = store::start_of(part, size, mtime);
        if want.ask_over.is_some_and(|most| size - have > most) {
            return Ok(Brought::Big(size));
        }
        if have == offset {
            receive(s, data, dest, Head { have, size, mtime }, giver, moved).await?;
            return Ok(Brought::New(size));
        }
        offset = have;
    }
    Err("changed".into())
}

/// The bytes from `have` to `size` out of `s`, behind those of the part, and the part in its place. A stream that ends
/// before that is the other device's way to say that the file changed; a connection that is lost is an error on it.
async fn receive(mut s: Pipe, data: &Path, dest: &Path, Head { have, size, mtime }: Head, giver: &impl Giver, moved: &mut u64) -> Result<(), &'static str> {
    let (root, at) = (data.to_path_buf(), dest.to_path_buf());
    let opened = tokio::task::spawn_blocking(move || store::open_part(&root, &at, have)).await;
    let f = opened.map_err(|_| "failed")?.map_err(|e| store::why(&e))?;
    let (f, end) = fill(&mut s, f, size - have, "changed", (|| giver.moves(), giver.unwanted()), moved).await;
    let at = dest.to_path_buf();
    tokio::task::spawn_blocking(move || store::settle(f, &at, mtime, end)).await.map_err(|_| "failed")?
}

/// Writes `left` bytes out of `s` into the part `f`; `moved` counts them. It ends early as `short` when the stream does, as
/// `BROKEN` when that stands still or is lost, or once `gone` is done, and with the reason when the part cannot be
/// written. `moves` is called whenever some came.
pub async fn fill(s: &mut Pipe, f: File, mut left: u64, short: &'static str, (moves, gone): (impl Fn(), impl Future<Output = ()>), moved: &mut u64) -> (File, Result<(), &'static str>) {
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
                moves();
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

/// The reply of device `id` with nothing taken at its word: only the known fields, each of its type, and addresses
/// that lead to that device and session whatever it wrote there. An item without a path is left out.
pub fn made_anew(reply: &Value, id: &str, term: &str) -> Value {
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
    let mut r = ok(json!({"device": id, "term": term, "items": items.iter().filter_map(item).collect::<Vec<Value>>()}));
    // An older device does not say.
    if let Some(looked) = reply["looked"].as_bool() {
        r["looked"] = json!(looked);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// Wants the file to the end, and counts how often some of it came.
    #[derive(Default)]
    struct Waits(AtomicUsize);

    impl Giver for Waits {
        async fn ask(&self, _: &Op) -> Result<(Pipe, Value), String> {
            unreachable!()
        }

        fn moves(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }

        async fn unwanted(&self) {
            std::future::pending().await
        }
    }

    #[test]
    fn what_was_no_answer_is_offline() {
        for why in ["relay unreachable: invalid remote address: 10.0.0.2:0", "no reply", "timed out", "stream closed", "limit", "connection lost", ""] {
            assert_eq!(unasked(why), "offline", "{why}");
        }
        for why in ANSWERS {
            assert_eq!(unasked(why), why);
        }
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

    #[test]
    fn made_anew_tells_whether_the_screen_was_looked_at() {
        let looked = |l: Value| made_anew(&ok(json!({"items": [], "looked": l})), "123456789", "t").get("looked").cloned();
        assert_eq!((looked(json!(true)), looked(json!(false))), (Some(json!(true)), Some(json!(false))));
        // An older device does not say.
        assert_eq!(made_anew(&ok(json!({"items": []})), "123456789", "t").get("looked"), None);
        for none in [json!(null), json!(1), json!("true")] {
            assert_eq!(looked(none.clone()), None, "{none}");
        }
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
        let (head, giver) = (Head { have: 0, size: 5000, mtime: 1_700_000_000_123 }, Waits::default());
        let r = tokio::select! {
            r = receive(Box::new(near), t.path(), &dest, head, &giver, &mut moved) => r,
            _ = slow => unreachable!(),
        };
        assert_eq!(giver.0.into_inner(), 6, "told each time");
        assert_eq!((r, moved), (Err(BROKEN), 1050));
        assert_eq!(began.elapsed().as_secs(), 5 * 59 + 60);
        let (copy, part) = store::look(&dest);
        assert_eq!((copy, part.map(|p| (p.size, p.mtime))), (None, Some((1050, 1_700_000_000_123))));
    }
}
