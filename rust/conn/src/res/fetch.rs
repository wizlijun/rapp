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
            let want = Want { term, path: &path, ui: true, ask_over: Some(*giver.left.lock().unwrap()) };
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
    let (_, list) = giver.ask(&Op::ResList { term: term.into() }).await.ok()?;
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

#[cfg(test)]
mod tests {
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
    }

    impl Has {
        fn new(files: impl IntoIterator<Item = (String, usize, usize)>) -> Has {
            let files = files.into_iter().map(|(path, size, sends)| (path, (vec![7; size], sends))).collect();
            Has { files, asked: Mutex::default(), open: Default::default(), stop: watch::Sender::new(false) }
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
}
