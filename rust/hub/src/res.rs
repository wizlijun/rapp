//! Files that terminal sessions of other devices hand over (session-resources spec), for an app with no service (iOS,
//! Android): `{"cmd":"res_ls","id","term","dirs"?}` lists those of a session, folders too with `dirs`,
//! `{"cmd":"res_get","id","addr","ask_over"?,"refs"?}` gets one, with `{"event":"res_get_progress","addr","got","size"}` for
//! the document at most 4 times a second. `{"cmd":"res_preview","id","addr"}` gets a preview of a picture or video instead,
//! and tells as well how far the other device is with making it. `{"cmd":"res_stop","addr"}` breaks either off.
//! `{"cmd":"res_open","id","addr"}` opens one on its device, and `{"cmd":"res_dir","id","addr"}` lists a folder there.
//! `{"cmd":"res_link","id","term"?,"path","base","key","days"}` has one made into a public link there:
//! `{"event":"res_link","id","url","expires_at","updated"}`.
//! `{"cmd":"res_put","id","term","file","tag","again"?}` sends one into a session, with `{"event":"res_put_progress","tag","sent","size"}` at most 4 times a second, and
//! `{"cmd":"res_stop","tag"}` breaks that off. Where a file goes, how it gets there and the trace are the service's
//! (`rapp_conn::res`), and so are the words of the errors.

use crate::hosts::Host;
use crate::link::Refused;
use crate::Hub;
use anyhow::{bail, Context, Result};
use rapp_conn::res::dir::listed_anew;
use rapp_conn::res::fetch::{fetch, fetch_refs, linked_anew, made_anew, opened_anew, unasked, Giver, Want, BIG};
use rapp_conn::res::preview::{fetch_preview, kind_of, Kind, NO_PREVIEW};
use rapp_conn::res::send::{self, Source, Taker};
use rapp_conn::res::{log, store, BROKEN};
use rapp_conn::Pipe;
use rapp_net::line::err;
use rapp_net::log::Lvl;
use rapp_net::msg::{Op, Secret};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::watch;

/// What one `res_get`, `res_preview` or `res_put` is stopped by: true once it is to end.
pub(crate) type Stop = Arc<watch::Sender<bool>>;

/// One transfer: a get or a preview is told from others by its `addr`, a put by its `tag`.
struct Run {
    /// `addr` or `tag`.
    by: &'static str,
    which: String,
    stop: Weak<watch::Sender<bool>>,
}

/// The transfers that run.
#[derive(Default)]
pub(crate) struct Runs(Mutex<Vec<Run>>);

impl Runs {
    /// For a `res_get`, `res_preview` or `res_put` line, what it is stopped by; None for any other line. Called as the line is read: the
    /// commands run side by side, and a `res_stop` behind it must find it.
    pub(crate) fn read(&self, line: &str) -> Option<Stop> {
        let v: Value = serde_json::from_str(line).ok()?;
        let by = match v["cmd"].as_str()? {
            "res_get" | "res_preview" => "addr",
            "res_put" => "tag",
            _ => return None,
        };
        let stop = Stop::new(watch::Sender::new(false));
        let mut runs = self.0.lock().unwrap();
        runs.retain(|r| r.stop.strong_count() > 0);
        runs.push(Run { by, which: v[by].as_str().unwrap_or_default().to_string(), stop: Arc::downgrade(&stop) });
        Some(stop)
    }

    fn stop(&self, by: &str, which: &str) {
        for s in self.0.lock().unwrap().iter().filter(|r| r.by == by && r.which == which).filter_map(|r| r.stop.upgrade()) {
            s.send_replace(true);
        }
    }
}

/// Another device, until the transfer is stopped or the app is in the background. `far`: where how much of a file is here
/// goes, `(got, size)`.
pub(crate) struct Other<'a> {
    pub(crate) hub: &'a Hub,
    pub(crate) host: Host,
    pub(crate) stop: Stop,
    pub(crate) far: Option<watch::Sender<(u64, u64)>>,
}

impl Other<'_> {
    /// In the background it cannot be asked (`Hub::request`), so then it is offline.
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        let mut stop = self.stop.subscribe();
        tokio::select! {
            r = self.hub.request(&self.host, op) => r.map(|(s, head, _)| (s, head)).map_err(|e| why(&e)),
            _ = stop.wait_for(|on| *on) => Err(BROKEN.into()),
        }
    }

    async fn unwanted(&self) {
        let (mut stop, mut hushed) = (self.stop.subscribe(), self.hub.hushed.subscribe());
        tokio::select! {
            _ = stop.wait_for(|on| *on) => {}
            _ = hushed.wait_for(|on| *on) => {}
        }
    }
}

impl Giver for Other<'_> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        self.ask(op).await
    }

    /// Nothing here waits for a transfer to end.
    fn moves(&self) {}

    fn progress(&self, got: u64, size: u64) {
        if let Some(far) = &self.far {
            far.send_replace((got, size));
        }
    }

    async fn unwanted(&self) {
        self.unwanted().await
    }
}

/// Another device that is sent a file of `size` bytes; `far` has how much of it is there, and that.
struct To<'a> {
    other: Other<'a>,
    size: u64,
    far: watch::Sender<(u64, u64)>,
}

impl Taker for To<'_> {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        self.other.ask(op).await
    }

    fn moves(&self, sent: u64) {
        self.far.send_replace((sent, self.size));
    }

    async fn unwanted(&self) {
        self.other.unwanted().await
    }
}

/// The device's refusal, or why it could not be asked (`unasked`). To a host forced onto the relay, the relay's answer
/// comes behind `relay unreachable: `.
pub(crate) fn why(e: &anyhow::Error) -> String {
    if let Some(r) = e.downcast_ref::<Refused>() {
        return r.error.clone();
    }
    for c in e.chain().map(|c| c.to_string()) {
        let said = unasked(c.trim_start_matches("relay unreachable: "));
        if said != "offline" {
            return said.into();
        }
    }
    "offline".into()
}

/// The data root whose private directory `home` is.
fn data_root(home: &Path) -> Option<PathBuf> {
    home.parent().filter(|root| rapp_net::config::local(root) == home).map(PathBuf::from)
}

pub(crate) async fn list(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let term = v["term"].as_str().context("missing term")?;
    let op = Op::ResList { term: term.into(), dirs: v["dirs"] == true };
    let reply = match hub.request(&hub.host(id)?, &op).await {
        Ok((_, r, _)) => made_anew(&r, id, term),
        Err(e) => err(&why(&e)),
    };
    match reply["error"].as_str() {
        None => {
            let mut ev = json!({"event":"res_ls","id":id,"term":term,"items":reply["items"]});
            if let Some(looked) = reply.get("looked") {
                ev["looked"] = looked.clone();
            }
            if let Some(opens) = reply.get("opens") {
                ev["opens"] = opens.clone();
            }
            Ok(ev)
        }
        Some("unknown op") => Ok(json!({"event":"res_ls","id":id,"term":term,"unsupported":true})),
        Some(e) => bail!("{e}"),
    }
}

/// What is right in the folder of `addr` on device `id`: `{"event":"res_dir","id","path","items","more"}` as
/// `listed_anew` has them; a refusal, `unknown op` from an older device too, is the error.
pub(crate) async fn dir(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let (term, path) = place(v, id)?;
    let reply = match hub.request(&hub.host(id)?, &Op::ResDir { term: term.clone(), path }).await {
        Ok((_, r, _)) => listed_anew(&r, id, &term),
        Err(e) => err(&why(&e)),
    };
    match reply["error"].as_str() {
        None => Ok(json!({"event":"res_dir","id":id,"path":reply["path"],"items":reply["items"],"more":reply["more"]})),
        Some(e) => bail!("{e}"),
    }
}

/// What `path`, as a person saw it written in session `term` of device `id` (its Host's answer in the round table), is there
/// (rt-doc-open): `{"event":"res_find","id","path","addr","dir"}`, now on that session's list for a person's `res_get`. The
/// address is made here, of `id`. A refusal (`not handed over`: not said there; `gone`; `denied`; `no session`; `unknown op`
/// from an older device) is the error.
pub(crate) async fn find(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let term = v["term"].as_str().filter(|t| !t.is_empty()).context("missing term")?;
    let path = v["path"].as_str().filter(|p| !p.is_empty()).context("missing path")?;
    let reply = match hub.request(&hub.host(id)?, &Op::ResFind { term: term.into(), path: path.into() }).await {
        Ok((_, r, _)) => r,
        Err(e) => err(&why(&e)),
    };
    if let Some(e) = reply["error"].as_str() {
        bail!("{e}");
    }
    let found = reply["path"].as_str().filter(|p| !p.is_empty()).context("bad reply")?;
    Ok(json!({"event":"res_find","id":id,"path":found,"addr":rapp_net::res_addr::format(id, term, found),"dir":reply["dir"] == true}))
}

/// The session and the path of the `addr` in `v`, which is one of device `id`.
fn place(v: &Value, id: &str) -> Result<(String, String)> {
    let addr = v["addr"].as_str().and_then(rapp_net::res_addr::parse).filter(|(d, ..)| d == id && rapp_net::crypto::is_valid_id(d));
    addr.map(|(_, term, path)| (term, path)).context("bad address")
}

/// The file of `addr`, opened on its device for a person here: `{"event":"res_open","id","app","name"}` with the app there.
/// None of it comes here, and the trace is that device's.
pub(crate) async fn open(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let (term, path) = place(v, id)?;
    let reply = match hub.request(&hub.host(id)?, &Op::ResOpen { term, path }).await {
        Ok((_, r, _)) => opened_anew(&r),
        Err(e) => err(&why(&e)),
    };
    match reply["error"].as_str() {
        None => Ok(json!({"event":"res_open","id":id,"app":reply["app"],"name":reply["name"]})),
        Some(e) => bail!("{e}"),
    }
}

/// The file `path` of device `id`, handed over by session `term` (none: any session there), made into a public link
/// by that device with the settings `base`, `key` and `days`: `{"event":"res_link","id","url","expires_at","updated"}`.
/// A file `too big` is named in the error event; any other refusal, `unknown op` from an older device too, is the error.
pub(crate) async fn link(hub: &Hub, v: &Value) -> Result<Value> {
    let id = v["id"].as_str().context("missing id")?;
    let path = v["path"].as_str().filter(|p| !p.is_empty()).context("missing path")?;
    let text = |k: &str| v[k].as_str().unwrap_or_default().to_string();
    let days = v["days"].as_u64().and_then(|d| u16::try_from(d).ok()).context("bad settings")?;
    let op = Op::ResLink { term: text("term"), path: path.into(), base: text("base"), key: Secret(text("key")), days };
    let reply = match hub.request(&hub.host(id)?, &op).await {
        Ok((_, r, _)) => linked_anew(&r),
        // Its name of a file that is too big too.
        Err(e) => match e.downcast_ref::<Refused>() {
            Some(r) => linked_anew(&r.reply),
            None => err(&why(&e)),
        },
    };
    match (reply["error"].as_str(), reply.get("name")) {
        (None, _) => Ok(json!({"event":"res_link","id":id,"url":reply["url"],"expires_at":reply["expires_at"],"updated":reply["updated"]})),
        (Some(e), Some(name)) => Ok(json!({"event":"error","error":e,"name":name})),
        (Some(e), None) => bail!("{e}"),
    }
}

/// What a `res_get` or `res_preview` is for: device `id` and the `addr` there, the session and the path of that, and the data
/// root and private directory here.
pub(crate) struct Asked<'v> {
    pub(crate) id: &'v str,
    addr: &'v str,
    pub(crate) term: String,
    pub(crate) path: String,
    pub(crate) host: Host,
    pub(crate) home: PathBuf,
    pub(crate) data: PathBuf,
}

pub(crate) fn asked<'v>(hub: &Hub, v: &'v Value) -> Result<Asked<'v>> {
    let id = v["id"].as_str().context("missing id")?;
    let (term, path) = place(v, id)?;
    let addr = v["addr"].as_str().unwrap_or_default();
    let host = hub.host(id)?;
    let home = hub.at_home().0;
    let data = data_root(&home).context("no data here")?;
    Ok(Asked { id, addr, term, path, host, home, data })
}

/// The terminal of an address has ended.
const NO_SESSION: &str = "no session";
/// A document that is kept open there is here within this.
const OPEN_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Only the app sends this, for a person's tap: so it always asks as one (`ui`). One line in the trace; none when more than
/// `ask_over` bytes must come: then nothing does, and the answer is `{"event":"res_get","id","big":true,"size"}`.
/// `refs`: what a document refers to comes too, as far as it does (`fetch_refs`), before the answer, which is about the
/// document alone; so is `res_get_progress`.
pub(crate) async fn get(hub: &Hub, v: &Value, stop: Stop) -> Result<Value> {
    let a = asked(hub, v)?;
    let (far, at) = watch::channel((0, 0));
    let other = Other { hub, host: a.host.clone(), stop, far: Some(far) };
    let (r, copy) = Box::pin(bring(hub, &a, &other, v["ask_over"].as_u64(), Some(at))).await?;
    let Asked { id, term, path, home, data, .. } = a;
    if r["error"] == BIG {
        return Ok(json!({"event":"res_get","id":id,"big":true,"size":r["size"]}));
    }
    if r["error"] == NO_SESSION || r["why"] == NO_SESSION {
        // It may be a document that is kept open there without its terminal.
        let work = Box::pin(super::docs::kept_open(hub, v));
        if let Ok(Ok((path, bytes))) = tokio::time::timeout(OPEN_WAIT, work).await {
            return Ok(json!({"event":"res_get","id":id,"path":path,"bytes":bytes,"fresh":true}));
        }
    }
    if let Some(e) = r["error"].as_str() {
        bail!("{e}");
    }
    if let Some(copy) = copy.filter(|_| v["refs"] == true) {
        for line in Box::pin(fetch_refs(&data, id, &other, &term, &path, &copy)).await {
            note(hub, home.clone(), data.clone(), line).await;
        }
    }
    let mut ev = json!({"event":"res_get","id":id});
    for k in ["path", "bytes", "fresh", "stale", "why", "at"] {
        if let Some(x) = r.get(k) {
            ev[k] = x.clone();
        }
    }
    Ok(ev)
}

/// Gets the file of `a` from `other`: the reply of `fetch`, and the copy here when it is that file now. `at`: a person waits
/// for it, and hears how far it is (`Other::far`). One line in the trace; without `at` only when bytes came. None for `BIG`.
pub(crate) async fn bring(hub: &Hub, a: &Asked<'_>, other: &Other<'_>, ask_over: Option<u64>, at: Option<watch::Receiver<(u64, u64)>>) -> Result<(Value, Option<PathBuf>)> {
    let Asked { id, addr, term, path, home, data, .. } = a;
    let (ts, mut moved, waits) = (now_ms(), 0, at.is_some());
    let mut copy = None;
    let r = match store::local_path(data, id, path) {
        Ok(dest) => {
            let want = Want { term, path, ui: true, ask_over, preview: false };
            // In a box, as the other long ones here: in a debug build the way down is near the end of a thread's stack.
            let work = Box::pin(fetch(data, &dest, other, &want, &mut moved));
            // Not the answer to the request, so without its `req`.
            let tell = |got, size| async move { hub.emit(json!({"event":"res_get_progress","addr":addr,"got":got,"size":size}), &None).await };
            let r = match at {
                Some(at) => send::telling(work, at, tell).await,
                None => work.await,
            };
            copy = (r["ok"] == true && r["stale"] != true).then_some(dest);
            r
        }
        Err("bad address") => bail!("bad address"),
        Err(e) => err(e),
    };
    if r["error"] != BIG && (waits || moved > 0) {
        note(hub, home.clone(), data.clone(), log::got(ts, Some(*id), (term, path), true, moved, &r)).await;
    }
    Ok((r, copy))
}

/// A preview of a picture or a video, for a person (`ui`), as `preview_event` has it. The original is to be got as usual
/// instead when the copy of it here is the file as it is now: that is asked first, and nothing comes for it. So it is when
/// there is a copy of it here and the other device cannot be asked (`CANNOT_ASK`), and no preview from before: then the app
/// shows that copy, as `res_get` gives it, with when it is from. While the other
/// device makes the preview, `{"event":"res_preview_progress","addr","pct","ahead"}` whenever one of them changes; while
/// it comes, `res_get_progress`. One line in the trace (`preview`) when bytes came or it failed; none for the original.
pub(crate) async fn preview(hub: &Hub, v: &Value, stop: Stop) -> Result<Value> {
    let Asked { id, addr, term, path, host, home, data } = asked(hub, v)?;
    let Some(kind) = kind_of(&path) else { return Ok(original(id)) };
    let original_here = match store::local_path(&data, id, &path) {
        Err("bad address") => bail!("bad address"),
        dest => dest.ok(),
    };
    let (ts, mut moved) = (now_ms(), 0);
    let mut other = Other { hub, host, stop, far: None };
    let here = match original_here {
        Some(dest) => copy_here(&data, &dest, &other, (&term, &path)).await,
        None => Here::No,
    };
    // A copy that the other device cannot be asked about is shown as it was before previews: as the copy from before.
    if matches!(here, Here::AsItIs | Here::Only) {
        return Ok(original(id));
    }
    let (far, at) = watch::channel((0, 0));
    other.far = Some(far);
    let (made, making_at) = watch::channel((0, 0));
    let mut last = None;
    let making = move |pct: u8, ahead: u32| {
        if last.replace((pct, ahead)) != Some((pct, ahead)) {
            made.send_replace((pct.into(), ahead.into()));
        }
    };
    let want = Want { term: &term, path: &path, ui: true, ask_over: None, preview: true };
    // Neither is the answer to the request, so without its `req`.
    let got = |got, size| async move { hub.emit(json!({"event":"res_get_progress","addr":addr,"got":got,"size":size}), &None).await };
    let far_made = |pct, ahead| async move { hub.emit(json!({"event":"res_preview_progress","addr":addr,"pct":pct,"ahead":ahead}), &None).await };
    let work = fetch_preview(&data, id, &other, &want, making, &mut moved);
    let r = send::telling(send::telling(work, at, got), making_at, far_made).await;
    let ev = match r["error"].as_str() {
        Some(why) if matches!(here, Here::Older) && CANNOT_ASK.contains(&why) => Ok(original(id)),
        _ => preview_event(id, kind, &r),
    };
    let failed = r["ok"] != true || r["stale"] == true;
    if ev.as_ref().map_or(true, |e| e["original"] != true) && (moved > 0 || failed) {
        let mut line = log::got(ts, Some(id), (&term, &path), true, moved, &r);
        line["op"] = json!("preview");
        note(hub, home, data, line).await;
    }
    ev
}

/// Why the other device cannot be asked for a file, so that the copy from before is what there is.
const CANNOT_ASK: [&str; 3] = ["offline", "gone", "no session"];

/// The copy of the original here, next to the file of the other device as it is now.
enum Here {
    /// There is none.
    No,
    /// It is that file.
    AsItIs,
    /// It is another version, or what it is was not found out.
    Older,
    /// The other device cannot be asked (`CANNOT_ASK`): it is the file as far as is known.
    Only,
}

/// What the copy at `dest` is of the file of `giver`. Nothing comes for it, and nothing is written to the trace.
async fn copy_here(data: &Path, dest: &Path, giver: &Other<'_>, (term, path): (&str, &str)) -> Here {
    let at = dest.to_path_buf();
    if !tokio::task::spawn_blocking(move || store::look(&at).0.is_some()).await.unwrap_or(false) {
        return Here::No;
    }
    let r = fetch(data, dest, giver, &Want { term, path, ui: true, ask_over: Some(0), preview: false }, &mut 0).await;
    match (&r["ok"], &r["stale"], r["why"].as_str()) {
        (Value::Bool(true), Value::Bool(true), Some(why)) if CANNOT_ASK.contains(&why) => Here::Only,
        (Value::Bool(true), Value::Bool(true), _) => Here::Older,
        (Value::Bool(true), ..) => Here::AsItIs,
        _ => Here::Older,
    }
}

/// The answer that the original of a file of device `id` is to be got instead of a preview.
fn original(id: &str) -> Value {
    json!({"event":"res_preview","id":id,"original":true})
}

/// The answer to `res_preview` from the reply `r` of `fetch_preview` for a file of device `id` that is of `kind`:
/// `{"event":"res_preview","id","path","bytes","fresh"?,"kind","orig"?,"w"?,"h"?,"stale"?,"why"?,"at"?}`, where a side of 0 is
/// not known; `original` when the device says so, has no preview of it or knows none; or the error.
fn preview_event(id: &str, kind: Kind, r: &Value) -> Result<Value> {
    match r["error"].as_str() {
        Some(NO_PREVIEW | "unknown op") => return Ok(original(id)),
        Some(e) => bail!("{e}"),
        None if r["original"] == true => return Ok(original(id)),
        None => {}
    }
    let mut ev = json!({"event":"res_preview","id":id,"kind":kind.as_str()});
    for k in ["path", "bytes", "fresh", "orig", "stale", "why", "at"] {
        if let Some(x) = r.get(k) {
            ev[k] = x.clone();
        }
    }
    for side in ["w", "h"] {
        if let Some(n) = r[side].as_u64().filter(|n| *n > 0) {
            ev[side] = json!(n);
        }
    }
    Ok(ev)
}

/// Sends a file the app has picked or made, for a person (`ui`), with one line in the trace:
/// `{"event":"res_put","id","tag","path","addr"}` with its path there. `again`: not the first one of it, and none
/// before succeeded, however it ended: it may be there. Only where there is no service: on a computer every file that leaves passes that one's check.
pub(crate) async fn put(hub: &Hub, v: &Value, stop: Stop) -> Result<Value> {
    hub.check_owns_access()?;
    let s = |k: &str| v[k].as_str().with_context(|| format!("missing {k}"));
    let (id, term, file, tag) = (s("id")?, s("term")?, s("file")?, s("tag")?);
    let host = hub.host(id)?;
    let home = hub.at_home().0;
    let data = data_root(&home).context("no data here")?;
    let (ts, mut moved) = (now_ms(), 0);
    let (asked, private) = (PathBuf::from(file), home.clone());
    let opened = tokio::task::spawn_blocking(move || source(&asked, &private)).await.unwrap_or(Err("failed"));
    let (path, r) = match opened {
        Err(e) => (file.to_string(), err(e)),
        Ok((path, src)) => {
            let (far, at) = watch::channel((0, src.size));
            let to = To { other: Other { hub, host, stop, far: None }, size: src.size, far };
            // Not the answer to the request, so without its `req`.
            let tell = |sent, size| async move { hub.emit(json!({"event":"res_put_progress","tag":tag,"sent":sent,"size":size}), &None).await };
            let sent = send::telling(send::put(&to, id, term, src, v["again"] == true, &mut moved), at, tell).await;
            (path.to_string_lossy().into_owned(), sent.unwrap_or_else(|e| err(&e)))
        }
    };
    note(hub, home, data, log::sent(ts, id, (term, &path), true, moved, &r)).await;
    if let Some(e) = r["error"].as_str() {
        bail!("{e}");
    }
    Ok(json!({"event":"res_put","id":id,"tag":tag,"path":r["path"],"addr":r["addr"]}))
}

/// The regular file at `path`, links followed, and open, or why not in the words of the service. The app has it from its own
/// container, so of the places the service denies only this device's private directory (`home`) is one here.
fn source(path: &Path, home: &Path) -> Result<(PathBuf, Source), &'static str> {
    if !path.is_absolute() {
        return Err("no file");
    }
    let name = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let path = std::fs::canonicalize(path).map_err(|_| "no file")?;
    if std::fs::canonicalize(home).map_or(true, |h| path.starts_with(h)) {
        return Err("denied");
    }
    // Before it is opened: a pipe would be waited for.
    if !std::fs::metadata(&path).map_err(|_| "no file")?.is_file() {
        return Err("not a file");
    }
    let opened = std::fs::File::open(&path).and_then(|f| f.metadata().map(|m| (f, m)));
    let (file, m) = opened.map_err(|_| "cannot read")?;
    // Something else may have taken its place since.
    if !m.is_file() {
        return Err("not a file");
    }
    Ok((path, Source { file, size: m.len(), mtime: store::mtime_ms(&m), name }))
}

/// Milliseconds since the Unix epoch.
fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Ends the puts of `tag`, or the gets of `addr`.
pub(crate) fn stop(hub: &Hub, v: &Value) -> Result<Value> {
    match v["tag"].as_str() {
        Some(tag) => hub.runs.stop("tag", tag),
        None => hub.runs.stop("addr", v["addr"].as_str().context("missing addr")?),
    }
    Ok(json!({"event":"res_stop"}))
}

/// Writes `line` to this device's trace; without an id yet it has none. A failure is one warning without the path and
/// never fails the transfer.
pub(crate) async fn note(hub: &Hub, home: PathBuf, data: PathBuf, line: Value) {
    let work = move || match rapp_conn::settings::own_id(&home) {
        me if me.is_empty() => Ok(()),
        me => log::write(&data, &me, &line),
    };
    if let Ok(Err(e)) = tokio::task::spawn_blocking(work).await {
        hub.log.event(Lvl::Warn, "res_log_failed", json!({"err": e.kind().to_string()}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn errors_are_in_the_words_of_the_service() {
        let refused = |e: &str| crate::link::accepted(err(e)).unwrap_err();
        for e in ["gone", "no session", "terminal sessions are off", "unknown op"] {
            assert_eq!(why(&refused(e)), e);
        }
        for e in ["offline: no LAN address answered", "no address: add the host again as id@ip", "relay unreachable: 10.0.0.2:1: timed out", "no reply", "unknown id"] {
            assert_eq!(why(&anyhow!(e.to_string())), "offline", "{e}");
        }
        assert_eq!(why(&crate::pause::Background.into()), "offline");
        // Only a person can do something about these.
        assert_eq!(why(&anyhow!("password required")), "password required");
        assert_eq!(why(&anyhow!("bad key").context("enroll")), "bad key");
        assert_eq!(why(&anyhow!("relay unreachable: relay identity mismatch")), "relay identity mismatch");
    }

    #[test]
    fn the_data_root_is_above_its_private_directory() {
        assert_eq!(data_root(Path::new("/d/rapp/local")), Some("/d/rapp".into()));
        assert_eq!(data_root(Path::new("/d/rapp/local/")), Some("/d/rapp".into()));
        for other in ["/d/rapp", "/", ""] {
            assert_eq!(data_root(Path::new(other)), None, "{other}");
        }
    }

    #[test]
    fn a_stop_is_for_the_gets_of_its_address() {
        let gets = Runs::default();
        let read = |addr: &str| gets.read(&json!({"cmd":"res_get","addr":addr}).to_string()).unwrap();
        let (a, b, again) = (read("a"), read("b"), read("a"));
        let preview = gets.read(&json!({"cmd":"res_preview","id":"123456789","addr":"a"}).to_string()).unwrap();
        assert!(gets.read(r#"{"cmd":"res_stop","addr":"a"}"#).is_none() && gets.read("{").is_none());
        gets.stop("addr", "a");
        assert_eq!([&a, &b, &again, &preview].map(|s| *s.borrow()), [true, false, true, true]);
        // One that ended is forgotten, and the next is another.
        drop((a, again, preview));
        assert!(!*read("a").borrow());
        assert_eq!(gets.0.lock().unwrap().len(), 2);
    }

    #[test]
    fn a_preview_is_told_as_the_app_takes_it() {
        let original = json!({"event":"res_preview","id":"123456789","original":true});
        for r in [json!({"ok":true,"original":true}), err(NO_PREVIEW), err("unknown op")] {
            assert_eq!(preview_event("123456789", Kind::Image, &r).unwrap(), original, "{r}");
        }
        let r = json!({"ok":true,"path":"/p/a.jpg","bytes":2000,"fresh":true,"orig":9000,"w":1536,"h":2048});
        assert_eq!(
            preview_event("123456789", Kind::Image, &r).unwrap(),
            json!({"event":"res_preview","id":"123456789","path":"/p/a.jpg","bytes":2000,"fresh":true,"kind":"image","orig":9000,"w":1536,"h":2048})
        );
        // Sides of 0 are not known; a stale one has no `orig` and keeps why and since when.
        let r = json!({"ok":true,"path":"/p/v.mp4","bytes":2000,"stale":true,"why":"offline","at":1_700_000_000_000u64,"w":0,"h":0});
        assert_eq!(
            preview_event("123456789", Kind::Video, &r).unwrap(),
            json!({"event":"res_preview","id":"123456789","path":"/p/v.mp4","bytes":2000,"kind":"video","stale":true,"why":"offline","at":1_700_000_000_000u64})
        );
        for e in ["offline", BROKEN, "busy", "gone"] {
            assert_eq!(preview_event("123456789", Kind::Image, &err(e)).unwrap_err().to_string(), e);
        }
    }

    #[test]
    fn a_stop_by_tag_is_for_the_puts() {
        let runs = Runs::default();
        let read = |v: Value| runs.read(&v.to_string()).unwrap();
        let (get, put, other) = (read(json!({"cmd":"res_get","addr":"a"})), read(json!({"cmd":"res_put","tag":"a"})), read(json!({"cmd":"res_put","tag":"b"})));
        let on = || [&get, &put, &other].map(|s| *s.borrow());
        runs.stop("tag", "a");
        assert_eq!(on(), [false, true, false]);
        runs.stop("addr", "b");
        assert_eq!(on(), [false, true, false]);
        runs.stop("addr", "a");
        assert_eq!(on(), [true, true, false]);
    }
}
