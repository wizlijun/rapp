//! Getting a file that a session of another device handed over (spec §4.2, get), and reading the list of one.

use super::store::{self, Held};
use super::{log, refs, BROKEN, CHUNK, IDLE};
use crate::Pipe;
use rapp_net::line::{err, ok};
use rapp_net::msg::Op;
use rapp_net::res_addr;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::File;
use std::future::Future;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{timeout, timeout_at, Instant};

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
    /// Its preview (`res_preview`), not the file.
    pub preview: bool,
}

/// The other device, as the one who gets a file from it reaches it.
pub trait Giver: Sync {
    /// `op` to it: the stream behind its reply, and the reply, which is `ok`. Any other is the error, and so is what kept
    /// it from being asked (`unasked`), or `BROKEN` once `unwanted` is done.
    fn ask(&self, op: &Op) -> impl Future<Output = Result<(Pipe, Value), String>> + Send;

    /// Some bytes came.
    fn moves(&self);

    /// `got` bytes of the file of `size` are here.
    fn progress(&self, _got: u64, _size: u64) {}

    /// Once the file is no longer wanted; never, while it is.
    fn unwanted(&self) -> impl Future<Output = ()> + Send;
}

/// The file as the header of the reply has it, and how many of its bytes the part has.
struct Head {
    have: u64,
    size: u64,
    mtime: u64,
}

/// How `bring` ended, with the size of the file and the header of the reply.
enum Brought {
    /// The copy was the same.
    Same(u64, Value),
    New(u64, Value),
    /// More must come than `Want::ask_over`: nothing did.
    Big(u64),
    /// The preview is being made: how far (%), and how many files are before it.
    Making(u8, u32),
    /// The original is to be got instead of a preview.
    Original,
}

/// The error of a get that moved nothing because of `Want::ask_over`.
pub const BIG: &str = "big";

/// Makes `dest` (`store::local_path`) the file of `giver` as it is now: `{"ok":true,"path","bytes","fresh"}`. Where that one
/// cannot be asked, or no longer has the file, the copy from before does (`stale`, with `why` and `at`). The error `BIG` has
/// the `size` of the file with it. `moved` counts the bytes that came.
///
/// With `Want::preview`, `dest` is `store::preview_path`: the reply has `orig`, `w` and `h` as the other device tells them,
/// a stale one its `bytes`; or it is `{"ok":true,"making":true,"pct","ahead"}` or `{"ok":true,"original":true}`.
pub async fn fetch(data: &Path, dest: &Path, giver: &impl Giver, want: &Want<'_>, moved: &mut u64) -> Value {
    let Some(_claim) = store::Claim::take(dest) else { return err("busy") };
    let at = dest.to_path_buf();
    let Ok((copy, part)) = tokio::task::spawn_blocking(move || store::look(&at)).await else { return err("failed") };
    let path = dest.to_string_lossy();
    let got = |bytes, fresh, head: &Value| {
        let mut r = ok(json!({"path": path, "bytes": bytes, "fresh": fresh}));
        if want.preview {
            about_preview(head, &mut r);
        }
        r
    };
    match (bring(data, dest, giver, want, copy, part, moved).await, copy) {
        (Ok(Brought::Same(bytes, head)), _) => got(bytes, false, &head),
        (Ok(Brought::New(bytes, head)), _) => got(bytes, true, &head),
        (Ok(Brought::Big(size)), _) => {
            let mut r = err(BIG);
            r["size"] = json!(size);
            r
        }
        (Ok(Brought::Making(pct, ahead)), _) => ok(json!({"making": true, "pct": pct, "ahead": ahead})),
        (Ok(Brought::Original), _) => ok(json!({"original": true})),
        (Err(why), Some(c)) if matches!(why.as_str(), "offline" | "gone" | "no session") => {
            let mut r = ok(json!({"path": path, "stale": true, "why": why, "at": c.at}));
            if want.preview {
                r["bytes"] = json!(c.size);
            }
            r
        }
        (Err(why), _) => err(&why),
    }
}

/// Most pixels a preview is taken to have on a side.
const MAX_SIDE: u64 = 100_000;

/// What the header of a preview tells of it into the reply `r`: numbers only, and sides that can be.
fn about_preview(head: &Value, r: &mut Value) {
    if let Some(orig) = head["orig"].as_u64() {
        r["orig"] = json!(orig);
    }
    for side in ["w", "h"] {
        if let Some(n) = head[side].as_u64().filter(|n| *n <= MAX_SIDE) {
            r[side] = json!(n);
        }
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
        let (term, path, ui) = (want.term.into(), want.path.into(), want.ui);
        let op = if want.preview { Op::ResPreview { term, path, offset, ui } } else { Op::ResGet { term, path, offset, ui } };
        let (s, head) = giver.ask(&op).await?;
        if want.preview && head["making"] == true {
            let pct = head["pct"].as_u64().unwrap_or(0).min(100) as u8;
            return Ok(Brought::Making(pct, head["ahead"].as_u64().unwrap_or(0).try_into().unwrap_or(u32::MAX)));
        }
        if want.preview && head["original"] == true {
            return Ok(Brought::Original);
        }
        let (Some(size), Some(mtime)) = (head["size"].as_u64(), head["mtime"].as_u64().filter(|t| *t <= MAX_MTIME)) else {
            return Err("bad reply".into());
        };
        if copy.is_some_and(|c| (c.size, c.mtime) == (size, mtime)) {
            return Ok(Brought::Same(size, head));
        }
        let have = store::start_of(part, size, mtime);
        if want.ask_over.is_some_and(|most| size - have > most) {
            return Ok(Brought::Big(size));
        }
        if have == offset {
            receive(s, data, dest, Head { have, size, mtime }, giver, moved).await?;
            return Ok(Brought::New(size, head));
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
    giver.progress(have, size);
    let moves = |n| {
        giver.moves();
        giver.progress(have + n, size);
    };
    let (f, end) = fill(&mut s, f, size - have, "changed", (moves, giver.unwanted()), moved).await;
    let at = dest.to_path_buf();
    tokio::task::spawn_blocking(move || store::settle(f, &at, mtime, end)).await.map_err(|_| "failed")?
}

/// Writes `left` bytes out of `s` into the part `f`; `moved` counts them. It ends early as `short` when the stream does, as
/// `BROKEN` when that stands still or is lost, or once `gone` is done, and with the reason when the part cannot be
/// written. `moves` is called whenever some came, with the bytes written so far.
pub async fn fill(s: &mut Pipe, f: File, mut left: u64, short: &'static str, (moves, gone): (impl Fn(u64), impl Future<Output = ()>), moved: &mut u64) -> (File, Result<(), &'static str>) {
    let (mut f, mut buf, mut end, mut wrote) = (tokio::fs::File::from_std(f), vec![0; CHUNK], Ok(()), 0);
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
                (*moved, left) = (*moved + n as u64, left - n as u64);
                let written = f.write_all(&buf[..n]).await.map_err(|e| store::why(&e));
                if written.is_ok() {
                    wrote += n as u64;
                    moves(wrote);
                }
                written
            }
            Ok(Err(_)) | Err(_) => Err(BROKEN),
        };
    }
    // Writes are only handed on by `write_all`: the last one's error comes out here.
    let flushed = f.flush().await.map_err(|e| store::why(&e));
    (f.into_std().await, end.and(flushed))
}

/// Most bytes that come for what one document refers to.
const REFS_BYTES: u64 = 20 << 20;
/// How long that may take, the list of the session included.
const REFS_WAIT: Duration = Duration::from_secs(15);

/// `giver` for what a document refers to: until then, and for so many bytes more.
struct Limited<'a, G> {
    giver: &'a G,
    until: Instant,
    left: Mutex<u64>,
}

impl<G: Giver> Giver for Limited<'_, G> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        let (s, head) = timeout_at(self.until, self.giver.ask(op)).await.unwrap_or_else(|_| Err(BROKEN.into()))?;
        if let Op::ResGet { offset, .. } = op {
            // Taken off before they come: those of other files come at the same time.
            let comes = head["size"].as_u64().unwrap_or(0).saturating_sub(*offset);
            let mut left = self.left.lock().unwrap();
            *left = left.checked_sub(comes).ok_or(BIG)?;
        }
        Ok((s, head))
    }

    fn moves(&self) {
        self.giver.moves();
    }

    async fn unwanted(&self) {
        let _ = timeout_at(self.until, self.giver.unwanted()).await;
    }
}

/// Gets what the document `path` of `device` refers to, `got` being its copy: each file to the same place relative to it.
/// A person opened the document, so these are asked for as by one. What does not come, for whatever reason, is left out. One
/// line for the trace for each file that bytes came for.
pub async fn fetch_refs(data: &Path, device: &str, giver: &impl Giver, term: &str, path: &str, got: &Path) -> Vec<Value> {
    let giver = Limited { giver, until: Instant::now() + REFS_WAIT, left: Mutex::new(REFS_BYTES) };
    let files = Mutex::new(referred(&giver, device, term, path, got).await.unwrap_or_default().into_iter());
    let lines = Mutex::new(Vec::new());
    let next = || files.lock().unwrap().next();
    let one_by_one = || async {
        while let Some(path) = next() {
            let Ok(dest) = store::local_path(data, device, &path) else { continue };
            let (ts, mut moved) = (store::now_ms(), 0);
            let want = Want { term, path: &path, ui: true, ask_over: Some(*giver.left.lock().unwrap()), preview: false };
            let r = fetch(data, &dest, &giver, &want, &mut moved).await;
            if moved > 0 {
                lines.lock().unwrap().push(log::got(ts, Some(device), (term, &path), true, moved, &r));
            }
        }
    };
    let mut all = std::pin::pin!(async { tokio::join!(one_by_one(), one_by_one(), one_by_one(), one_by_one()) });
    tokio::select! {
        biased;
        _ = giver.unwanted() => {
            files.lock().unwrap().by_ref().for_each(drop);
            // Those on their way end by themselves, and their parts are kept.
            all.await;
        }
        _ = &mut all => {}
    }
    let lines = std::mem::take(&mut *lines.lock().unwrap());
    lines
}

/// The files that the document names and that are on the list of its session, with their paths as in an address: there a
/// path is written in one way only, whatever the device writes. Any other is not asked for: the refusals would fill that
/// device's trace.
async fn referred(giver: &impl Giver, device: &str, term: &str, path: &str, got: &Path) -> Option<Vec<String>> {
    let in_addr = |addr: &str| res_addr::parse(addr).map(|(.., path)| path);
    let doc = in_addr(&res_addr::format(device, term, path)).filter(|p| refs::known(Path::new(p)))?;
    let copy = got.to_path_buf();
    let look = move || {
        let mut files = refs::named(&refs::text(&copy)?, doc.rsplit_once('/')?.0);
        files.retain(|f| *f != doc);
        Some(files)
    };
    let mut files = tokio::task::spawn_blocking(look).await.ok()?.filter(|f| !f.is_empty())?;
    let (_, list) = giver.ask(&Op::ResList { term: term.into(), dirs: false }).await.ok()?;
    let list = made_anew(&list, device, term);
    let listed: HashSet<String> = list["items"].as_array()?.iter().filter_map(|i| in_addr(i["addr"].as_str()?)).collect();
    files.retain(|f| listed.contains(f));
    Some(files)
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
        if i["own"] == true {
            item["own"] = json!(true);
        }
        if i["dir"] == true {
            item["dir"] = json!(true);
        }
        Some(item)
    };
    let mut r = ok(json!({"device": id, "term": term, "items": items.iter().filter_map(item).collect::<Vec<Value>>()}));
    // An older device does not say.
    if let Some(looked) = reply["looked"].as_bool() {
        r["looked"] = json!(looked);
    }
    if reply["opens"] == true {
        r["opens"] = json!(true);
    }
    r
}

/// A device's reply to `res_open`, in the same way: the app it opened the file in, with its name.
pub fn opened_anew(reply: &Value) -> Value {
    if reply["ok"] != true {
        return err(&refusal(reply));
    }
    match (reply["app"].as_str(), reply["name"].as_str()) {
        (Some(app), Some(name)) if !app.is_empty() => ok(json!({"app": app, "name": name})),
        _ => err("bad reply"),
    }
}

/// A device's reply to `res_link`, in the same way: the address it made (a web address), when that ends (ms; null:
/// never) and whether it was made before. A refusal of a file that is `too big` keeps the name of that file.
pub fn linked_anew(reply: &Value) -> Value {
    if reply["ok"] != true {
        let mut r = err(&refusal(reply));
        if let (Some("too big"), Some(name)) = (r["error"].as_str(), reply["name"].as_str()) {
            r["name"] = json!(name);
        }
        return r;
    }
    let url = reply["url"].as_str().filter(|u| u.starts_with("https://") || u.starts_with("http://"));
    let ends = &reply["expires_at"];
    match (url, reply["updated"].as_bool()) {
        (Some(url), Some(updated)) if ends.is_null() || ends.is_u64() => ok(json!({"url": url, "expires_at": ends, "updated": updated})),
        _ => err("bad reply"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::preview::{fetch_preview, Kind, MAKING_MOST, NO_PREVIEW, POLL_EVERY};
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::sync::watch;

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

    #[test]
    fn made_anew_tells_that_files_can_be_opened_there() {
        let opens = |o: Value| made_anew(&ok(json!({"items": [], "opens": o})), "123456789", "t").get("opens").cloned();
        assert_eq!(opens(json!(true)), Some(json!(true)));
        for none in [json!(false), json!(null), json!(1), json!("true")] {
            assert_eq!(opens(none.clone()), None, "{none}");
        }
    }

    #[test]
    fn made_anew_tells_which_items_are_folders() {
        let dir = |d: Value| made_anew(&ok(json!({"items": [{"path": "/a", "dir": d}]})), "123456789", "t")["items"][0].get("dir").cloned();
        assert_eq!(dir(json!(true)), Some(json!(true)));
        for none in [json!(false), json!(null), json!(1), json!("yes"), json!("true")] {
            assert_eq!(dir(none.clone()), None, "{none}");
        }
    }

    #[test]
    fn made_anew_tells_which_files_are_the_service_s_own() {
        let own = |o: Value| made_anew(&ok(json!({"items": [{"path": "/a", "own": o}]})), "123456789", "t")["items"][0].get("own").cloned();
        assert_eq!(own(json!(true)), Some(json!(true)));
        for none in [json!(false), json!(null), json!(1), json!("true")] {
            assert_eq!(own(none.clone()), None, "{none}");
        }
    }

    #[test]
    fn opened_anew_takes_only_an_app_and_its_name() {
        let r = opened_anew(&ok(json!({"app": "com.apple.Preview", "name": "预览", "more": 1})));
        assert_eq!(r, ok(json!({"app": "com.apple.Preview", "name": "预览"})));
        assert_eq!(opened_anew(&err("runnable")), err("runnable"));
        for bad in [json!({}), json!({"app": "a"}), json!({"name": "n"}), json!({"app": "", "name": "n"}), json!({"app": 1, "name": "n"})] {
            assert_eq!(opened_anew(&ok(bad.clone())), err("bad reply"), "{bad}");
        }
    }

    #[test]
    fn linked_anew_takes_only_a_web_address_and_its_end() {
        let r = linked_anew(&ok(json!({"url": "https://s/a", "expires_at": 5, "updated": true, "more": 1})));
        assert_eq!(r, ok(json!({"url": "https://s/a", "expires_at": 5, "updated": true})));
        let r = linked_anew(&ok(json!({"url": "http://127.0.0.1:9/f/x.png", "expires_at": null, "updated": false})));
        assert_eq!(r, ok(json!({"url": "http://127.0.0.1:9/f/x.png", "expires_at": null, "updated": false})));
        assert_eq!(linked_anew(&err("unknown op")), err("unknown op"));
        let mut big = err("too big");
        big["name"] = json!("a.png");
        assert_eq!(linked_anew(&big), big);
        let mut other = err("gone");
        other["name"] = json!("a.png");
        assert_eq!(linked_anew(&other), err("gone"));
        for bad in [
            json!({}),
            json!({"url": "https://s/a", "expires_at": 5}),
            json!({"url": "file:///etc/passwd", "expires_at": 5, "updated": true}),
            json!({"url": "https://s/a", "expires_at": "5", "updated": true}),
            json!({"url": "https://s/a", "expires_at": -1, "updated": true}),
            json!({"expires_at": 5, "updated": true}),
        ] {
            assert_eq!(linked_anew(&ok(bad.clone())), err("bad reply"), "{bad}");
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

    /// A device whose session has handed over `files`, each with its bytes and how many of them it sends before it stands
    /// still.
    struct Has {
        files: HashMap<String, (Vec<u8>, usize)>,
        /// The paths it was asked for, each time.
        asked: Mutex<Vec<String>>,
        /// How many questions are open, and how many were at most.
        open: [AtomicUsize; 2],
        stop: watch::Sender<bool>,
        /// What `progress` was told.
        told: Mutex<Vec<(u64, u64)>>,
    }

    impl Has {
        fn new(files: impl IntoIterator<Item = (String, usize, usize)>) -> Has {
            let files = files.into_iter().map(|(path, size, sends)| (path, (vec![7; size], sends))).collect();
            Has { files, asked: Mutex::default(), open: Default::default(), stop: watch::Sender::new(false), told: Mutex::default() }
        }

        /// What `fetch_refs` gives as (path, bytes, result), sorted, for the document `path` with `text`.
        async fn refs(&self, data: &Path, path: &str, text: &str) -> Vec<(String, u64, String)> {
            let copy = store::local_path(data, "123456789", path).unwrap();
            std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
            std::fs::write(&copy, text).unwrap();
            let s = |v: &Value| v.as_str().unwrap().to_string();
            let lines = fetch_refs(data, "123456789", self, "t", path, &copy).await;
            let mut lines: Vec<_> = lines.iter().map(|l| (s(&l["path"]), l["bytes"].as_u64().unwrap(), s(&l["result"]))).collect();
            lines.sort();
            lines
        }

        fn asked(&self) -> Vec<String> {
            let mut asked = self.asked.lock().unwrap().clone();
            asked.sort();
            asked.dedup();
            asked
        }
    }

    impl Giver for Has {
        async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
            let (mut far, near) = tokio::io::duplex(1 << 16);
            let Op::ResGet { path, offset, .. } = op else {
                let items: Vec<Value> = self.files.keys().map(|p| json!({"path": p})).collect();
                return Ok((Box::new(near), ok(json!({"items": items}))));
            };
            self.asked.lock().unwrap().push(path.clone());
            let open = self.open[0].fetch_add(1, Ordering::SeqCst) + 1;
            self.open[1].fetch_max(open, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(1)).await;
            self.open[0].fetch_sub(1, Ordering::SeqCst);
            // In an address Windows' paths are written in another way.
            let windows = format!(r"\\?\{}", path[1..].replace('/', r"\"));
            let (bytes, sends) = self.files.get(path).or(self.files.get(&windows)).cloned().ok_or("not handed over")?;
            let head = ok(json!({"size": bytes.len(), "mtime": 1_700_000_000_123u64}));
            let from = (*offset).min(bytes.len() as u64) as usize;
            tokio::spawn(async move {
                let _ = far.write_all(&bytes[from..sends.max(from)]).await;
                if sends < bytes.len() {
                    std::future::pending::<()>().await;
                }
            });
            Ok((Box::new(near), head))
        }

        fn moves(&self) {}

        fn progress(&self, got: u64, size: u64) {
            self.told.lock().unwrap().push((got, size));
        }

        async fn unwanted(&self) {
            let _ = self.stop.subscribe().wait_for(|on| *on).await;
        }
    }

    /// A document that refers to `names`.
    fn text_of(names: &[String]) -> String {
        names.iter().map(|n| format!("![]({n})\n")).collect()
    }

    #[tokio::test]
    async fn only_what_is_listed_is_asked_for_and_four_at_a_time() {
        let t = tempfile::tempdir().unwrap();
        let names: Vec<String> = (10..30).map(|i| format!("img/{i}.png")).collect();
        let at = |n: &String| format!("/d/{n}");
        let has = Has::new(names.iter().map(|n| (at(n), 5, 5)).chain([("/d/other.png".into(), 5, 5), ("/d/a.md".into(), 5, 5)]));
        let text = text_of(&names) + "![](none.png) ![](../up.png) [me](a.md)";
        let want: Vec<_> = names.iter().map(|n| (at(n), 5, "ok".to_string())).collect();
        assert_eq!(has.refs(t.path(), "/d/a.md", &text).await, want);
        assert_eq!(has.asked(), names.iter().map(at).collect::<Vec<_>>());
        assert_eq!(has.open[1].load(Ordering::SeqCst), 4);
        assert_eq!(std::fs::read(t.path().join("files/from/123456789/d/img/10.png")).unwrap(), [7; 5]);
        // No bytes, no line. Only documents refer to others.
        assert_eq!(has.refs(t.path(), "/d/a.md", &text).await, []);
        has.asked.lock().unwrap().clear();
        assert_eq!(has.refs(t.path(), "/d/a.txt", &text).await, []);
        assert!(has.asked().is_empty());
    }

    #[tokio::test]
    async fn the_paths_of_windows_are_compared_as_in_an_address() {
        let t = tempfile::tempdir().unwrap();
        let has = Has::new([(r"\\?\C:\t\docs\img\a.png".into(), 5, 5)]);
        assert_eq!(has.refs(t.path(), "/C:/t/docs/a.md", "![](img/a.png)").await, [("/C:/t/docs/img/a.png".into(), 5, "ok".into())]);
        assert!(t.path().join("files/from/123456789/C/t/docs/img/a.png").exists());
    }

    #[tokio::test]
    async fn what_comes_with_a_document_is_at_most_20_mb_together() {
        let t = tempfile::tempdir().unwrap();
        let big = 8 << 20;
        let names = ["1", "2", "3", "small"].map(String::from);
        let has = Has::new(names.iter().map(|n| (format!("/d/{n}"), if n == "small" { 5 } else { big })).map(|(path, size)| (path, size, size)));
        let got = has.refs(t.path(), "/d/a.md", &text_of(&names)).await;
        let sizes: Vec<u64> = got.iter().map(|l| l.1).collect();
        assert_eq!(sizes, [big as u64, big as u64, 5], "{got:?}");
        // What is here takes none of it: the rest comes the next time.
        let got = has.refs(t.path(), "/d/a.md", &text_of(&names)).await;
        assert_eq!(got.iter().map(|l| l.1).collect::<Vec<_>>(), [big as u64], "{got:?}");
    }

    #[tokio::test(start_paused = true)]
    async fn what_comes_with_a_document_has_15_seconds() {
        let t = tempfile::tempdir().unwrap();
        let names = ["1", "2", "3"].map(String::from);
        let has = Has::new(names.iter().map(|n| (format!("/d/{n}"), 5, if n == "2" { 3 } else { 5 })));
        let began = Instant::now();
        let got = has.refs(t.path(), "/d/a.md", &text_of(&names)).await;
        assert_eq!(began.elapsed().as_secs(), 15);
        let line = |n: &str, bytes, result: &str| (format!("/d/{n}"), bytes, result.to_string());
        assert_eq!(got, [line("1", 5, "ok"), line("2", 3, "broken off"), line("3", 5, "ok")]);
        // The next one goes on from there.
        let (copy, part) = store::look(&t.path().join("files/from/123456789/d/2"));
        assert_eq!((copy, part.map(|p| (p.size, p.mtime))), (None, Some((3, 1_700_000_000_123))));
    }

    #[tokio::test]
    async fn once_the_document_is_unwanted_no_more_files_are_asked_for() {
        let t = tempfile::tempdir().unwrap();
        let names: Vec<String> = (0..9).map(|i| i.to_string()).collect();
        let has = Has::new(names.iter().map(|n| (format!("/d/{n}"), 5, 3)));
        let stop = async {
            let part = |n: &str| t.path().join(format!("files/from/123456789/d/{n}.rapp-part"));
            while !["0", "1", "2", "3"].iter().all(|n| std::fs::metadata(part(n)).is_ok_and(|m| m.len() == 3)) {
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            has.stop.send_replace(true);
        };
        let text = text_of(&names);
        let (got, ()) = timeout(Duration::from_secs(10), async { tokio::join!(has.refs(t.path(), "/d/a.md", &text), stop) }).await.unwrap();
        assert!(got.len() == 4 && got.iter().all(|l| l.2 == BROKEN), "{got:?}");
        assert_eq!(has.asked(), ["/d/0", "/d/1", "/d/2", "/d/3"]);
    }

    const MTIME: u64 = 1_700_000_000_123;

    fn want(path: &str) -> Want<'_> {
        Want { term: "t", path, ui: true, ask_over: None, preview: false }
    }

    #[tokio::test]
    async fn progress_is_told_as_bytes_come() {
        let t = tempfile::tempdir().unwrap();
        let has = Has::new([("/d/big".into(), 300_000, 300_000)]);
        let dest = store::local_path(t.path(), "123456789", "/d/big").unwrap();
        let mut part = store::open_part(t.path(), &dest, 0).unwrap();
        std::io::Write::write_all(&mut part, &[7; 100_000]).unwrap();
        store::settle(part, &dest, MTIME, Err(BROKEN)).unwrap_err();
        let mut moved = 0;
        let r = fetch(t.path(), &dest, &has, &want("/d/big"), &mut moved).await;
        assert_eq!((r["fresh"].clone(), moved), (json!(true), 200_000), "{r}");
        let told = has.told.lock().unwrap().clone();
        assert!(told.len() > 2, "{told:?}");
        assert_eq!((told[0], told[told.len() - 1]), ((100_000, 300_000), (300_000, 300_000)));
        assert!(told.windows(2).all(|w| w[0].0 < w[1].0 && w[1].1 == 300_000), "{told:?}");
        // What comes with a document is not told.
        let has = Has::new([("/d/a.md".into(), 5, 5), ("/d/b.png".into(), 5, 5)]);
        assert_eq!(has.refs(t.path(), "/d/a.md", "![](b.png)").await.len(), 1);
        assert!(has.told.lock().unwrap().is_empty());
    }

    type Reply = Result<(Value, Vec<u8>), String>;

    /// A device that answers `res_preview` from a script, the bytes of the preview behind a reply with a size. The last
    /// reply is given for ever.
    struct Script {
        replies: Mutex<std::collections::VecDeque<Reply>>,
        /// What it was asked, and when.
        asked: Mutex<Vec<(Op, Instant)>>,
        stop: watch::Sender<bool>,
    }

    impl Script {
        fn new(replies: impl IntoIterator<Item = Reply>) -> Script {
            Script { replies: Mutex::new(replies.into_iter().collect()), asked: Mutex::default(), stop: watch::Sender::new(false) }
        }

        fn offsets(&self) -> Vec<u64> {
            self.asked.lock().unwrap().iter().map(|(op, _)| match op {
                Op::ResPreview { offset, .. } => *offset,
                _ => unreachable!(),
            }).collect()
        }
    }

    impl Giver for Script {
        async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
            self.asked.lock().unwrap().push((op.clone(), Instant::now()));
            let Op::ResPreview { offset, .. } = op else { return Err("unknown op".into()) };
            let reply = {
                let mut replies = self.replies.lock().unwrap();
                if replies.len() > 1 { replies.pop_front() } else { replies.front().cloned() }.unwrap()
            };
            let (head, bytes) = reply?;
            let (mut far, near) = tokio::io::duplex(1 << 16);
            let from = (*offset).min(bytes.len() as u64) as usize;
            tokio::spawn(async move { far.write_all(&bytes[from..]).await });
            Ok((Box::new(near), head))
        }

        fn moves(&self) {}

        async fn unwanted(&self) {
            let _ = self.stop.subscribe().wait_for(|on| *on).await;
        }
    }

    fn making(pct: u8, ahead: u32) -> Reply {
        Ok((ok(json!({"making": true, "pct": pct, "ahead": ahead})), vec![]))
    }

    fn ready() -> Reply {
        Ok((ok(json!({"size": 5, "mtime": MTIME, "orig": 6_500_000, "w": 2048, "h": 1536})), vec![3; 5]))
    }

    /// What `fetch_preview` gives for `/d/a.png`, with what `making` was told.
    async fn preview(data: &Path, giver: &Script, moved: &mut u64) -> (Value, Vec<(u8, u32)>) {
        let mut seen = Vec::new();
        let r = fetch_preview(data, "123456789", giver, &want("/d/a.png"), |pct, ahead| seen.push((pct, ahead)), moved).await;
        (r, seen)
    }

    fn the_preview(data: &Path) -> std::path::PathBuf {
        store::preview_path(data, "123456789", "/d/a.png", Kind::Image).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn a_preview_comes_after_it_is_made() {
        let t = tempfile::tempdir().unwrap();
        let script = Script::new([making(0, 1), making(40, 0), ready()]);
        let mut moved = 0;
        let (r, seen) = preview(t.path(), &script, &mut moved).await;
        assert_eq!(seen, [(0, 1), (40, 0)]);
        let dest = the_preview(t.path());
        let path = dest.to_string_lossy();
        assert_eq!(r, ok(json!({"path": path, "bytes": 5, "fresh": true, "orig": 6_500_000, "w": 2048, "h": 1536})));
        assert_eq!((store::look(&dest).0.map(|c| (c.size, c.mtime)), moved), (Some((5, MTIME)), 5));
        assert_eq!(std::fs::read(&dest).unwrap(), [3; 5]);
        let asked = script.asked.lock().unwrap().clone();
        assert!(asked.iter().all(|(op, _)| *op == Op::ResPreview { term: "t".into(), path: "/d/a.png".into(), offset: 0, ui: true }));
        let gaps: Vec<Duration> = asked.windows(2).map(|w| w[1].1 - w[0].1).collect();
        assert_eq!(gaps, [POLL_EVERY; 2]);
    }

    #[tokio::test]
    async fn the_original_is_wanted() {
        let t = tempfile::tempdir().unwrap();
        let mut moved = 0;
        let original = Script::new([Ok((ok(json!({"original": true})), vec![]))]);
        assert_eq!(preview(t.path(), &original, &mut moved).await.0, ok(json!({"original": true})));
        assert!(!t.path().join("files").exists(), "nothing written");
        for why in [NO_PREVIEW, "unknown op", "not handed over"] {
            assert_eq!(preview(t.path(), &Script::new([Err(why.into())]), &mut moved).await.0, err(why));
        }
        // A file that has none is not asked for.
        let script = Script::new([ready()]);
        let r = fetch_preview(t.path(), "123456789", &script, &want("/d/a.txt"), |_, _| {}, &mut moved).await;
        assert_eq!((r, script.offsets().len(), moved), (err(NO_PREVIEW), 0, 0));
    }

    #[tokio::test]
    async fn only_numbers_are_taken_for_the_original_and_the_pixels() {
        let t = tempfile::tempdir().unwrap();
        let odd = Ok((ok(json!({"size": 5, "mtime": MTIME, "orig": "6", "w": 100_001, "h": 100_000})), vec![3; 5]));
        let (r, _) = preview(t.path(), &Script::new([odd]), &mut 0).await;
        assert_eq!((r.get("orig"), r.get("w"), r["h"].clone()), (None, None, json!(100_000)), "{r}");
    }

    #[tokio::test]
    async fn a_preview_that_is_here_is_not_sent_again() {
        let t = tempfile::tempdir().unwrap();
        let script = Script::new([ready()]);
        let mut moved = 0;
        preview(t.path(), &script, &mut moved).await;
        let (r, _) = preview(t.path(), &script, &mut moved).await;
        let path = the_preview(t.path()).to_string_lossy().to_string();
        assert_eq!(r, ok(json!({"path": path, "bytes": 5, "fresh": false, "orig": 6_500_000, "w": 2048, "h": 1536})));
        assert_eq!((script.offsets(), moved), (vec![0, 5], 5));
    }

    #[tokio::test(start_paused = true)]
    async fn polling_ends_when_the_device_is_gone() {
        let t = tempfile::tempdir().unwrap();
        let gone = || Script::new([making(10, 0), Err("offline".into())]);
        assert_eq!(preview(t.path(), &gone(), &mut 0).await.0, err("offline"));
        // The one from before, with its size: the person still sees what it is.
        preview(t.path(), &Script::new([ready()]), &mut 0).await;
        let dest = the_preview(t.path());
        let at = store::look(&dest).0.unwrap().at;
        let (r, seen) = preview(t.path(), &gone(), &mut 0).await;
        assert_eq!(seen, [(10, 0)]);
        assert_eq!(r, ok(json!({"path": dest.to_string_lossy(), "stale": true, "why": "offline", "at": at, "bytes": 5})));
        // No longer wanted while it waits: no more asks.
        let script = Script::new([making(10, 2)]);
        let began = Instant::now();
        let r = fetch_preview(t.path(), "123456789", &script, &want("/d/b.png"), |_, _| {
            script.stop.send_replace(true);
        }, &mut 0).await;
        assert_eq!((r, script.offsets().len(), began.elapsed()), (err(BROKEN), 1, Duration::ZERO));
    }

    #[tokio::test(start_paused = true)]
    async fn polling_gives_up_after_15_minutes() {
        let t = tempfile::tempdir().unwrap();
        let script = Script::new([making(50, 0)]);
        let began = Instant::now();
        let (r, seen) = preview(t.path(), &script, &mut 0).await;
        assert_eq!((r, began.elapsed()), (err(NO_PREVIEW), MAKING_MOST));
        assert_eq!((seen.len(), script.offsets().len()), (901, 901));
    }
}
