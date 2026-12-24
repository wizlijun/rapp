//! Documents the app has open that another device has (live documents spec §6.1). `{"cmd":"doc_watch","tag","on":true,"id",
//! "addr","fetch"}` follows one, `{"cmd":"doc_watch","tag","on":false}` ends that; neither is answered. The device tells when
//! the document changes, and then the copy here is brought up to date with `res_get`: the app only hears how it stands,
//! `{"event":"doc","tag","state"}` with
//!
//! - `live`: the copy at `path` is the document as it is now (`rev`, `n`, `at`); `fresh`: it is another than the app was last
//!   told of, and is to be read again; `git`: Git left marks of a conflict in it;
//! - `catching`, `late`: it is not, for a second, for ten;
//! - `away` (`why`: `no_net`, `offline`): the device cannot be asked, which is tried again by itself;
//! - `still` (`why`: `off`, `old`, `login`, `gone`, `ended`, `too_big`, `denied`): nothing more comes, but after `gone`.
//!
//! Of a device that knows step 2 the app also hears `{"event":"doc_more","tag","more","out":{"waiting","stuck"},"view"}`: what
//! may be done with the document (its device's words, or the last it said while it cannot be asked), how many changes of it
//! are not there yet (`docs_out`), and the text with those in it, "" when that is the copy itself. It comes before the `doc`
//! event that it goes with, and again whenever any of it changed, the text of `view` too.
//!
//! `fetch`: the person asked for it, so the file is got first, whatever the device says to following it; a `still` then has
//! `path` and `fresh`. It never ends or marks what else goes on with that device (`link::BESIDE`).

use crate::{docs_moved, docs_out};
use crate::link::BESIDE;
use crate::res::{asked, bring, why, Asked, Other, Stop};
use crate::Hub;
use anyhow::Result;
use rapp_conn::netq::Level;
use rapp_conn::res::{fetch::fetch_refs, refs, store};
use rapp_conn::Pipe;
use rapp_net::line::read_json;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::{sleep, sleep_until, timeout, Instant};

/// Without a line for so long the device is gone: it sends one every 20 s.
const SILENT: Duration = Duration::from_secs(40);
/// The waits before a document is asked for again, the last one from then on.
const WAITS: [u64; 5] = [1, 2, 4, 8, 15];
/// One document is got at most this often.
const GET_EVERY: Duration = Duration::from_secs(1);
/// When the app hears that the copy is behind, and that it still is.
const CATCHING: Duration = Duration::from_secs(1);
const LATE: Duration = Duration::from_secs(10);
/// A device that was heard for so long is asked again at once when it is lost.
const STEADY: Duration = Duration::from_secs(5);
/// How long the pictures of a document hold up its text.
const REFS_WAIT: Duration = Duration::from_secs(3);
/// What a device answers that cannot follow the document right now; its terminal worker may not be up yet (`WORKER` too).
pub(crate) const NOT_NOW: [&str; 5] = ["not ready", "the terminal worker did not answer", "the terminal worker closed", "failed", "too many"];
pub(crate) const WORKER: &str = "terminal worker unreachable";
/// What it answers before anybody logged in there.
pub(crate) const NOT_UP: [&str; 2] = ["not available before login", "other user"];

/// The `rev` of what the app shows; None until that is looked up.
type Shown = Arc<Mutex<Option<Option<String>>>>;

/// A document that is followed.
struct Run {
    task: AbortHandle,
    dest: PathBuf,
    shown: Shown,
}

/// The documents that are followed, by the app's tag.
#[derive(Default)]
pub(crate) struct Docs(Mutex<HashMap<String, Run>>);

impl Docs {
    fn stop(&self, tag: &str) {
        if let Some(run) = self.0.lock().unwrap().remove(tag) {
            run.task.abort();
        }
    }

    pub(crate) fn stop_all(&self) {
        for (_, run) in self.0.lock().unwrap().drain() {
            run.task.abort();
        }
    }
}

/// Follows a good `doc_watch` line, or ends that; false for any other line. Called as the lines are read, so that an end
/// right behind a start is one.
pub(crate) fn read(hub: &Arc<Hub>, line: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return false };
    let (Some("doc_watch"), Some(tag), Some(on)) = (v["cmd"].as_str(), v["tag"].as_str(), v["on"].as_bool()) else { return false };
    if !on {
        hub.docs.stop(tag);
        return true;
    }
    let Ok(dest) = place(hub, &v) else { return false };
    let mut runs = hub.docs.0.lock().unwrap();
    // Started again (「刷新」): the app shows what it was last told of, which may not be what is on the disk by now.
    let was = runs.remove(tag).inspect(|run| run.task.abort());
    let shown = was.filter(|run| run.dest == dest).map(|run| run.shown).unwrap_or_default();
    let doc = Doc {
        hub: hub.clone(),
        tag: tag.into(),
        dest: dest.clone(),
        shown: shown.clone(),
        have: None,
        got: false,
        said: Value::Null,
        behind: None,
        next_get: Instant::now(),
        fails: 0,
        doubt: false,
        more: More::new(hub, tag, &v, &dest),
        v: v.clone(),
    };
    let task = tokio::spawn(doc.run(v["fetch"] == true)).abort_handle();
    runs.insert(tag.into(), Run { task, dest, shown });
    true
}

/// Where the copy of the document of `v` is.
fn place(hub: &Hub, v: &Value) -> Result<PathBuf> {
    let a = asked(hub, v)?;
    store::local_path(&a.data, a.id, &a.path).map_err(|e| anyhow::anyhow!(e))
}

/// The document as its device last told it.
#[derive(Clone)]
struct Told {
    rev: String,
    n: Value,
    at: Value,
    git: bool,
}

/// What follows once a device was listened to.
enum Next {
    /// Nothing: the app was told why.
    End,
    /// It is asked again at once.
    Now,
    /// It is asked again after a wait.
    Later,
}

struct Doc {
    hub: Arc<Hub>,
    /// The command.
    v: Value,
    tag: String,
    /// The copy here.
    dest: PathBuf,
    shown: Shown,
    /// The `rev` of the copy, as far as is known.
    have: Option<String>,
    /// The person asked for the file, and it came.
    got: bool,
    /// The last event.
    said: Value,
    /// Since when the copy may not be the document as it is now.
    behind: Option<Instant>,
    next_get: Instant,
    /// How often in a row it could not be got, or was not what the device had told of.
    fails: usize,
    /// The copy looks like the file there, but is not: the next get must not go by that.
    doubt: bool,
    more: More,
}

/// What the app is told in `doc_more`.
struct More {
    key: docs_out::Key,
    /// The private directory the changes are in.
    home: PathBuf,
    /// The text with the changes in it goes here.
    view: PathBuf,
    /// What the device said of the document; Null when it said nothing, or does not know step 2.
    says: Value,
    /// The last event, and the `rev` of the text at `view` then.
    said: Option<(Value, Option<String>)>,
    changed: watch::Receiver<u64>,
}

impl More {
    fn new(hub: &Hub, tag: &str, v: &Value, dest: &Path) -> More {
        let home = hub.at_home().0;
        let addr = v["addr"].as_str().and_then(rapp_net::res_addr::parse);
        let key = addr.map(|(id, _, path)| (id, rapp_docs::doc_id(&path))).unwrap_or_default();
        let view = docs_out::view_path(&home, tag);
        debug_assert_ne!(view, dest);
        More { key, home, view, says: Value::Null, said: None, changed: hub.docs_out.changed() }
    }
}

/// Cut off when dropped.
struct Cut<T>(JoinHandle<T>);

impl<T> Drop for Cut<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// A get that runs by itself: dropped, it is told to end, and keeps what has come (`Runs`).
struct Getting {
    stop: Stop,
    task: JoinHandle<Got>,
}

impl Drop for Getting {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

/// What came of a get.
struct Got {
    /// The `rev` of the copy now.
    rev: Option<String>,
    /// The device had the file, and it is here.
    ok: bool,
    /// The copy was taken for the file as it is.
    same: bool,
}

impl Doc {
    async fn run(mut self, fetch: bool) {
        let hub = self.hub.clone();
        let (mut pause, mut wake) = (hub.pause_watch(), hub.net.wake.subscribe());
        pause.mark_unchanged();
        wake.mark_unchanged();
        self.have = rev_of(&self.dest).await;
        self.shown.lock().unwrap().get_or_insert_with(|| self.have.clone());
        let (home, key) = (self.more.home.clone(), self.more.key.clone());
        let was = tokio::task::spawn_blocking(move || {
            let moves = docs_moved::load(&home);
            (docs_out::remembered(&home, &key), docs_moved::now_at(&moves, &key), docs_moved::came_from(&moves, &key))
        });
        let (was, gone, came) = was.await.unwrap_or_default();
        self.more.says = was.unwrap_or_default();
        // Another device keeps it now: the app opens that one instead (step 3 spec §12.3).
        if let Some((first, to)) = gone {
            let ev = docs_moved::moved_event(Some(&self.tag), &first.from, &to, first.at);
            let h = hub.clone();
            let _ = tokio::spawn(async move { h.emit(ev, &None).await }).await;
        }
        if let Some(s) = came {
            docs_moved::look_back(&hub, self.more.key.clone(), s);
        }
        self.more.changed.mark_changed();
        let mut first = fetch;
        let mut tries = 0;
        loop {
            // In the background nothing goes out.
            while hub.quiet() {
                if pause.wait_for(|p| !*p).await.is_err() {
                    return;
                }
                self.unsure();
            }
            let next = tokio::select! {
                next = self.listen(&mut first, &mut tries) => next,
                // What there was is dropped: whether it still lives does not show.
                _ = roused(&hub, &mut pause, &mut wake) => {
                    tries = 0;
                    self.unsure();
                    continue;
                }
            };
            let wait = match next {
                Next::End => break,
                Next::Now => continue,
                Next::Later => Duration::from_secs(WAITS[tries.min(WAITS.len() - 1)]),
            };
            tries += 1;
            tokio::select! {
                _ = self.meanwhile(sleep(wait)) => {}
                _ = roused(&hub, &mut pause, &mut wake) => {
                    tries = 0;
                    self.unsure();
                }
            }
        }
        // Nothing more comes from there, but what the person wrote may still wait.
        self.behind = None;
        self.meanwhile(std::future::pending::<()>()).await;
    }

    /// The copy may be old by now. The time counts from here, also for one that was behind already.
    fn unsure(&mut self) {
        if self.said["state"] != "away" && !self.said.is_null() {
            self.behind = Some(Instant::now());
        }
    }

    /// Asks the device to tell how the document is, and keeps the copy at that as long as it does.
    async fn listen(&mut self, fetch: &mut bool, tries: &mut usize) -> Next {
        let hub = self.hub.clone();
        if *fetch {
            self.behind = Some(Instant::now());
            let mut getting = self.get(None);
            let got = self.meanwhile(&mut getting.task).await;
            *fetch = false;
            if let Ok(g) = got {
                self.got = g.ok;
                self.have = g.rev;
            }
        }
        let v = self.v.clone();
        // Removed from the list of devices meanwhile.
        let Ok(a) = asked(&hub, &v) else { return self.still("denied").await };
        // Step 3 only when the app knows it (step 3 spec §12.2): what more there is, it shows.
        let v = if self.v["v"] == 3 { 3 } else { 2 };
        let op = Op::DocWatch { term: a.term, path: a.path, have: self.have.clone().unwrap_or_default(), v };
        let asking = BESIDE.scope(true, hub.request(&a.host, &op));
        let (s, head) = match self.meanwhile(asking).await {
            Ok((s, head, _)) => (s, head),
            Err(e) => return self.refused(&why(&e), tries).await,
        };
        let began = Instant::now();
        let (mut lines, _reader) = lines_of(s);
        let mut want = None;
        if head["more"].is_null() {
            // An older one, or one that was put back to it.
            self.learn(Value::Null).await;
        }
        if let Some(next) = self.hear(head, &mut want).await {
            return next;
        }
        self.settle(&want, true).await;
        let mut getting: Option<Getting> = None;
        loop {
            let due = want.is_some() && self.behind.is_some() && getting.is_none();
            if due && Instant::now() >= self.next_get {
                self.next_get = Instant::now() + GET_EVERY;
                getting = Some(self.get(want.as_ref().map(|w: &Told| w.rev.clone())));
                continue;
            }
            let get_at = due.then_some(self.next_get);
            let tell_at = self.tell_at();
            tokio::select! {
                biased;
                got = async { (&mut getting.as_mut().expect("asked").task).await }, if getting.is_some() => {
                    getting = None;
                    let got = got.unwrap_or(Got { rev: self.have.clone(), ok: false, same: false });
                    let fits = want.as_ref().is_none_or(|w| got.rev.as_ref() == Some(&w.rev));
                    self.fails = if got.ok && fits { 0 } else { self.fails + 1 };
                    if self.fails > 0 {
                        let wait = WAITS[(self.fails - 1).min(WAITS.len() - 1)];
                        self.next_get = self.next_get.max(Instant::now() + Duration::from_secs(wait));
                    }
                    self.have = got.rev;
                    self.doubt = got.same && !fits;
                    self.settle(&want, false).await;
                }
                line = lines.recv() => {
                    let Some(line) = line else { break };
                    if let Some(next) = self.hear(line, &mut want).await {
                        return next;
                    }
                    self.settle(&want, false).await;
                }
                _ = sleep_until(get_at.unwrap_or(began)), if get_at.is_some() => {}
                _ = sleep_until(tell_at.unwrap_or(began)), if tell_at.is_some() => self.tell_behind().await,
                Ok(()) = self.more.changed.changed() => self.tell_more(false).await,
            }
        }
        // Lost. The copy is what it was, but that may not be so for long.
        self.unsure();
        if began.elapsed() < STEADY {
            return Next::Later;
        }
        *tries = 0;
        Next::Now
    }

    /// Takes in a line of the device. Some: that was the last one.
    async fn hear(&mut self, line: Value, want: &mut Option<Told>) -> Option<Next> {
        if line["beat"] == true {
            return None;
        }
        if line["more"].is_object() {
            self.learn(line["more"].clone()).await;
        }
        match line["state"].as_str() {
            Some(state @ ("ok" | "readonly")) => {
                let rev = line["rev"].as_str().unwrap_or_default().to_string();
                if want.as_ref().is_none_or(|w| w.rev != rev) {
                    // Another version: that the last ones could not be got says nothing about it.
                    self.fails = 0;
                    self.next_get = self.next_get.min(Instant::now() + GET_EVERY);
                }
                *want = Some(Told { rev, n: line["n"].clone(), at: line["at"].clone(), git: state == "readonly" });
                None
            }
            // It may come back.
            Some("gone") => {
                *want = None;
                self.still("gone").await;
                None
            }
            Some("off") => Some(self.still("off").await),
            Some("ended") => Some(self.still("ended").await),
            Some("too_big") => Some(self.still("too_big").await),
            _ => None,
        }
    }

    /// Tells the app that the copy is the document, when it is; else the copy is behind. `first`: the device was just asked.
    async fn settle(&mut self, want: &Option<Told>, first: bool) {
        let Some(want) = want else { return };
        if self.have.as_ref() != Some(&want.rev) {
            let away = self.said["state"] == "away";
            self.behind.get_or_insert_with(Instant::now);
            if away {
                self.tell(json!({"state": "catching"})).await;
            }
            return;
        }
        let fresh = self.app_is_behind();
        if fresh {
            let pictures = pictures(self.hub.clone(), self.v.clone(), self.dest.clone());
            self.meanwhile(pictures).await;
        }
        self.behind = None;
        self.app_has_it();
        let ev = json!({"state": "live", "rev": want.rev, "n": want.n, "at": want.at, "path": self.dest, "fresh": fresh, "git": want.git});
        if fresh || first || self.said != ev {
            self.tell(ev).await;
        }
    }

    /// The device did not take the request.
    async fn refused(&mut self, why: &str, tries: &mut usize) -> Next {
        let still = match why {
            "component_off" => "off",
            "unknown op" => "old",
            "password required" | "bad password" | "not trusted" => "login",
            "no session" => "ended",
            "too big" => "too_big",
            "gone" => {
                self.still("gone").await;
                *tries = WAITS.len();
                return Next::Later;
            }
            w if NOT_NOW.contains(&w) || w.starts_with(WORKER) => {
                self.behind.get_or_insert_with(Instant::now);
                if self.said["state"] == "away" {
                    self.tell(json!({"state": "catching"})).await;
                }
                return Next::Later;
            }
            // Given up as the app went to the background: it is asked again after that.
            "offline" if self.hub.quiet() => return Next::Now,
            w if w == "offline" || NOT_UP.contains(&w) => {
                let why = if self.hub.net_level() == Some(Level::Down) { "no_net" } else { "offline" };
                self.behind = None;
                let ev = json!({"state": "away", "why": why});
                if self.said != ev {
                    self.tell(ev).await;
                }
                return Next::Later;
            }
            _ => "denied",
        };
        self.still(still).await
    }

    async fn still(&mut self, why: &str) -> Next {
        self.behind = None;
        let mut ev = json!({"state": "still", "why": why});
        if self.got {
            ev["path"] = json!(self.dest);
            ev["fresh"] = json!(self.app_is_behind());
            self.app_has_it();
        }
        if self.said != ev {
            self.tell(ev).await;
        }
        Next::End
    }

    /// Whether the app shows another version than the copy.
    fn app_is_behind(&self) -> bool {
        self.shown.lock().unwrap().as_ref() != Some(&self.have)
    }

    /// It is told of the copy next, and nothing may come in between: this task can be cut off at any wait.
    fn app_has_it(&self) {
        *self.shown.lock().unwrap() = Some(self.have.clone());
    }

    /// When the app is next to hear that the copy is behind.
    fn tell_at(&self) -> Option<Instant> {
        let since = self.behind?;
        match self.said["state"].as_str() {
            Some("late" | "away") => None,
            Some("catching") => Some(since + LATE),
            _ => Some(since + CATCHING),
        }
    }

    async fn tell_behind(&mut self) {
        let late = self.behind.is_some_and(|since| since.elapsed() >= LATE);
        self.tell(json!({"state": if late { "late" } else { "catching" }})).await;
    }

    /// `work` to its end; the app hears when that takes long.
    async fn meanwhile<T>(&mut self, work: impl Future<Output = T>) -> T {
        let mut work = std::pin::pin!(work);
        loop {
            let at = self.tell_at();
            tokio::select! {
                biased;
                r = &mut work => return r,
                _ = sleep_until(at.unwrap_or_else(Instant::now)), if at.is_some() => self.tell_behind().await,
                Ok(()) = self.more.changed.changed() => self.tell_more(false).await,
            }
        }
    }

    /// The device said what may be done with the document; Null: it knows nothing of that.
    async fn learn(&mut self, says: Value) {
        if says["write"] == true && self.more.says["write"] != true {
            self.hub.docs_out.again();
        }
        if self.more.says != says {
            self.more.says = says.clone();
            let (home, key) = (self.more.home.clone(), self.more.key.clone());
            let _ = tokio::task::spawn_blocking(move || docs_out::remember(&home, &key, says.is_object().then_some(&says))).await;
        }
        if !self.more.says.is_null() || self.more.said.is_some() {
            self.tell_more(true).await;
        }
    }

    /// Tells the app what may be done with the document and what of its changes is not there yet, if it was told otherwise.
    /// `known`: what the device says is as it is now; else the app is only told what it could not know from before.
    async fn tell_more(&mut self, known: bool) {
        let (hub, key, dest, view) = (self.hub.clone(), self.more.key.clone(), self.dest.clone(), self.more.view.clone());
        let work = move || {
            let count = hub.docs_out.count(&key);
            // It came from another device (step 3 spec §11.4, §11.5).
            let came = docs_moved::came_from(&docs_moved::load(&hub.at_home().0), &key).map(|s| {
                let from = json!({"id": s.from.id, "name": s.from.name, "addr": s.from.addr});
                json!({"from": from, "at": s.at, "behind": hub.docs_out.moved.behind(&key)})
            });
            let copy = std::fs::read(&dest).ok().and_then(|b| String::from_utf8(b).ok());
            let over = copy.and_then(|text| hub.docs_out.over(&key, &text));
            // One that cannot be written is not shown: the app has the copy.
            let over = over.filter(|text| rapp_net::config::write_private(&view, text.as_bytes()).is_ok());
            (count, over.map(|text| rapp_docs::rev(text.as_bytes())), came)
        };
        let Ok((count, over, came)) = tokio::task::spawn_blocking(work).await else { return };
        if self.more.said.is_none() && !known && count == docs_out::Count::default() {
            return;
        }
        let view = over.as_ref().map_or(json!(""), |_| json!(self.more.view));
        let mut out = json!({"waiting": count.waiting, "stuck": count.stuck});
        if self.hub.docs_out.merged(&self.more.key) {
            out["merged"] = json!(true);
        }
        let mut ev = json!({"event": "doc_more", "tag": self.tag, "more": self.more.says, "out": out, "view": view});
        if let Some(came) = came {
            ev["switched"] = came;
        }
        let next = Some((ev.clone(), over));
        if self.more.said != next {
            self.more.said = next;
            let hub = self.hub.clone();
            let _ = tokio::spawn(async move { hub.emit(ev, &None).await }).await;
        }
    }

    /// The event `ev`, whole even if this task is cut off meanwhile.
    async fn tell(&mut self, ev: Value) {
        // First: with a new copy goes the text that has the changes in it.
        self.tell_more(!self.more.says.is_null()).await;
        self.said = ev.clone();
        let mut line = json!({"event": "doc", "tag": self.tag});
        line.as_object_mut().expect("an object").extend(ev.as_object().expect("an object").clone());
        let hub = self.hub.clone();
        let _ = tokio::spawn(async move { hub.emit(line, &None).await }).await;
    }

    /// Gets the file, unless the copy is `want` already: another page may have got it.
    fn get(&mut self, want: Option<String>) -> Getting {
        let (hub, v, dest) = (self.hub.clone(), self.v.clone(), self.dest.clone());
        let stop = Stop::new(watch::Sender::new(false));
        let doubt = std::mem::take(&mut self.doubt);
        let ending = stop.clone();
        let open = self.more.says["open"] == true;
        let work = async move {
            let rev = rev_of(&dest).await;
            if want.is_some() && rev == want {
                return Got { rev, ok: true, same: false };
            }
            if doubt {
                let at = dest.clone();
                let _ = tokio::task::spawn_blocking(move || store::doubt(&at)).await;
            }
            let got = async {
                let a = asked(&hub, &v)?;
                let other = Other { hub: &hub, host: a.host.clone(), stop: ending, far: None };
                bring(&hub, &a, &other, None, None).await
            };
            let r = got.await.map(|(r, _)| r).unwrap_or(Value::Null);
            let ok = r["ok"] == true && r["stale"] != true;
            if !ok && open {
                // Its terminal may have ended; the document is still one of those kept open there.
                if let Ok(rev) = again(&hub, &v, &dest).await {
                    return Got { rev: Some(rev), ok: true, same: false };
                }
            }
            Got { rev: rev_of(&dest).await, ok, same: ok && r["fresh"] != true }
        };
        Getting { stop, task: tokio::spawn(BESIDE.scope(true, work)) }
    }
}

/// Gets the document of a `res_get` by [`again`]: where its copy is, and how long it is.
pub(crate) async fn kept_open(hub: &Hub, v: &Value) -> Result<(PathBuf, u64)> {
    let dest = {
        let a = asked(hub, v)?;
        store::local_path(&a.data, a.id, &a.path).map_err(|e| anyhow::anyhow!(e))?
    };
    again(hub, v, &dest).await?;
    let bytes = tokio::fs::metadata(&dest).await?.len();
    Ok((dest, bytes))
}

/// Gets the document as it is now by the other way (`doc_get`), and gives its `rev`.
async fn again(hub: &Hub, v: &Value, dest: &Path) -> Result<String> {
    let Asked { term, path, host, data, .. } = asked(hub, v)?;
    let (rev, bytes) = docs_out::version(hub, &host, Op::DocGet { term, path, rev: String::new() }).await?;
    let dest = dest.to_path_buf();
    let work = move || -> Result<()> {
        let mut f = store::open_part(&data, &dest, 0)?;
        std::io::Write::write_all(&mut f, &bytes)?;
        // No time of the file there is known: the next `res_get` is not to go by this one (`store::doubt`).
        store::settle(f, &dest, 1, Ok(())).map_err(|e| anyhow::anyhow!(e))
    };
    tokio::task::spawn_blocking(work).await??;
    Ok(rev)
}

/// Once the app is back in the foreground or the network changed; with a hub that is quiet in the background, also when
/// the app goes there.
pub(crate) async fn roused(hub: &Hub, pause: &mut watch::Receiver<bool>, wake: &mut watch::Receiver<u64>) {
    loop {
        tokio::select! {
            Ok(()) = pause.changed() => if !*pause.borrow_and_update() || hub.quiet() {
                return;
            },
            Ok(()) = wake.changed() => return,
            else => std::future::pending().await,
        }
    }
}

/// The lines out of `s` until it ends or is silent. They are read by themselves: half a line must not be lost.
fn lines_of(mut s: Pipe) -> (mpsc::Receiver<Value>, Cut<()>) {
    let (tx, rx) = mpsc::channel(16);
    let read = async move {
        while let Ok(Ok(v)) = timeout(SILENT, read_json(&mut s)).await {
            if tx.send(v).await.is_err() {
                return;
            }
        }
    };
    (rx, Cut(tokio::spawn(read)))
}

/// The `rev` of the file at `path`; None when there is none.
async fn rev_of(path: &Path) -> Option<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || std::fs::read(path).ok().map(|b| rapp_docs::rev(&b))).await.ok().flatten()
}

/// Gets the pictures the document names that are not here yet. They go on coming when that takes longer than it may.
async fn pictures(hub: Arc<Hub>, v: Value, dest: PathBuf) {
    let work = async move {
        let Ok(a) = asked(&hub, &v) else { return };
        let (id, data, path) = (a.id.to_string(), a.data.clone(), a.path.clone());
        let at = dest.clone();
        let missing = move || {
            let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
            let named = refs::text(&at).map_or_else(Vec::new, |t| refs::named(&t, dir));
            named.iter().any(|f| store::local_path(&data, &id, f).is_ok_and(|p| !p.exists()))
        };
        if !tokio::task::spawn_blocking(missing).await.unwrap_or(false) {
            return;
        }
        let Asked { id, term, path, host, home, data, .. } = a;
        let other = Other { hub: &hub, host, stop: Stop::new(watch::Sender::new(false)), far: None };
        for line in fetch_refs(&data, id, &other, &term, &path, &dest).await {
            crate::res::note(&hub, home.clone(), data.clone(), line).await;
        }
    };
    let _ = timeout(REFS_WAIT, tokio::spawn(BESIDE.scope(true, work))).await;
}
