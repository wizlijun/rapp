//! What a phone changed in a document of another device, till it is there (live documents step 2, §11): the phone's hub with
//! a device that takes changes as the spec says, and can be cut off at any step of that.
#![cfg(unix)]

mod common;
use common::devices::fake_device_with;
use common::res_rig::*;
use common::*;

use rapp_docs::edit::{apply, Applied, Edit};
use rapp_docs::rev;
use rapp_net::line::{err, ok, write_json};
use rapp_net::res_addr;
use rapp_wire::Key;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

const DESK: &str = "123456789";
const SOON: Duration = Duration::from_secs(10);
const DOC: &str = "# Plan\n\nfirst step\n\nsecond step\n\nthird step\n";

/// Where the connection goes while a change is asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    /// Before the device did anything.
    Before,
    /// It is done, and no answer went out.
    After,
    /// Half of the answer went out.
    Half,
}

#[derive(Default)]
struct State {
    /// The documents, by their paths.
    docs: HashMap<String, String>,
    /// How often each was written: the time of the file, too.
    writes: HashMap<String, u64>,
    /// Every request, in its order.
    seen: Vec<Value>,
    /// The answer to each change that was done, by its `mid`.
    done: HashMap<String, Value>,
    /// What was said to the notes.
    notes: Vec<Value>,
    /// What every change is answered instead of being done.
    refuse: HashMap<String, Value>,
    /// The next changes are cut off there.
    cuts: Vec<Cut>,
    /// What `doc_watch` says besides; None: a device of step 1.
    more: Option<Value>,
    /// The terminal that handed them over has ended.
    ended: bool,
    covered: Vec<Value>,
    /// How long an answer to a change takes.
    slow: Duration,
}

/// The other device.
struct Desk {
    st: Arc<Mutex<State>>,
    told: watch::Sender<u64>,
    at: String,
    _ep: quinn::Endpoint,
    key: Key,
}

fn may() -> Value {
    json!({"write":true,"why":null,"open":false,"note_rev":null,"conflicts":0,"covered":0})
}

impl Desk {
    fn start() -> Desk {
        let key = Key::new_local();
        let st = Arc::new(Mutex::new(State { more: Some(may()), ..State::default() }));
        let told = watch::channel(0).0;
        let (at, ep) = fake_device_with(&key, {
            let (st, told) = (st.clone(), told.clone());
            move |op, s, conn| Box::pin(serve(st.clone(), told.clone(), op, s, conn))
        });
        let desk = Desk { st, told, at, _ep: ep, key };
        desk.write("/d/a.md", DOC);
        desk
    }

    fn write(&self, path: &str, text: &str) {
        let mut st = self.st.lock().unwrap();
        st.docs.insert(path.into(), text.into());
        *st.writes.entry(path.into()).or_default() += 1;
        drop(st);
        self.told.send_modify(|n| *n += 1);
    }

    fn set(&self, f: impl FnOnce(&mut State)) {
        f(&mut self.st.lock().unwrap());
        self.told.send_modify(|n| *n += 1);
    }

    fn text(&self, path: &str) -> String {
        self.st.lock().unwrap().docs[path].clone()
    }

    /// The changes that came, by `mid`, in their order.
    fn asked(&self) -> Vec<String> {
        let st = self.st.lock().unwrap();
        st.seen.iter().filter_map(|op| op["mid"].as_str().map(String::from)).collect()
    }

    fn phone(&self) -> Phone {
        Phone::start(&self.key, DESK, &self.at)
    }

    async fn until(&self, what: &str, is: impl Fn(&State) -> bool) {
        let end = Instant::now() + 2 * SOON;
        while !is(&self.st.lock().unwrap()) {
            assert!(Instant::now() < end, "never {what}: {:?}", self.st.lock().unwrap().seen);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn mtime(st: &State, path: &str) -> u64 {
    1_797_000_000_000 + st.writes[path]
}

async fn serve(st: Arc<Mutex<State>>, told: watch::Sender<u64>, op: Value, mut s: rapp_conn::Pipe, conn: quinn::Connection) {
    let (name, path) = (op["op"].as_str().unwrap().to_string(), op["path"].as_str().unwrap_or_default().to_string());
    st.lock().unwrap().seen.push(op.clone());
    match name.as_str() {
        "doc_watch" => follow(st, told, op, s).await,
        "res_get" | "doc_get" => {
            let (head, bytes) = {
                let st = st.lock().unwrap();
                let text = st.docs[&path].clone().into_bytes();
                if st.ended && name == "res_get" {
                    (err("no session"), vec![])
                } else if name == "res_get" {
                    let from = (op["offset"].as_u64().unwrap_or(0) as usize).min(text.len());
                    (ok(json!({"size": text.len(), "mtime": mtime(&st, &path)})), text[from..].to_vec())
                } else {
                    (ok(json!({"size": text.len(), "rev": rev(&text)})), text)
                }
            };
            let _ = write_json(&mut s, &head).await;
            let _ = s.write_all(&bytes).await;
            let _ = s.shutdown().await;
        }
        "doc_asks" => {
            let covered = st.lock().unwrap().covered.clone();
            let _ = write_json(&mut s, &ok(json!({"conflicts":[],"covered":covered}))).await;
            let _ = s.shutdown().await;
        }
        "doc_put" | "doc_note" | "doc_pick" | "doc_restore" | "doc_skip" => {
            let (cut, slow) = {
                let mut st = st.lock().unwrap();
                let cut = if st.cuts.is_empty() { None } else { Some(st.cuts.remove(0)) };
                (cut, st.slow)
            };
            tokio::time::sleep(slow).await;
            if cut == Some(Cut::Before) {
                return conn.close(0u32.into(), b"cut");
            }
            let r = change(&mut st.lock().unwrap(), &op, &path);
            told.send_modify(|n| *n += 1);
            match cut {
                Some(Cut::After) => return conn.close(0u32.into(), b"cut"),
                Some(_) => {
                    let line = r.to_string();
                    let _ = s.write_all(&line.as_bytes()[..line.len() / 2]).await;
                    let _ = s.flush().await;
                    tokio::time::sleep(Duration::from_millis(30)).await;
                    return conn.close(0u32.into(), b"cut");
                }
                None => {}
            }
            let _ = write_json(&mut s, &r).await;
            let _ = s.shutdown().await;
        }
        _ => {
            let _ = write_json(&mut s, &err("unknown op")).await;
            let _ = s.shutdown().await;
        }
    }
}

/// Does a change, as the service does.
fn change(st: &mut State, op: &Value, path: &str) -> Value {
    let mid = op["mid"].as_str().unwrap().to_string();
    if let Some(r) = st.done.get(&mid) {
        return r.clone();
    }
    if let Some(r) = st.refuse.get(path) {
        return r.clone();
    }
    let r = if op["op"] == "doc_put" {
        let word = |k: &str| op["edit"][k].as_str().unwrap().to_string();
        let edit = Edit { heading: word("heading"), old: word("old"), new: word("new"), before: word("before"), after: word("after") };
        match apply(&st.docs[path], &edit) {
            Applied::New { text, .. } => {
                let r = ok(json!({"n": st.writes[path] + 1, "rev": rev(text.as_bytes())}));
                st.docs.insert(path.into(), text);
                *st.writes.get_mut(path).unwrap() += 1;
                r
            }
            Applied::Already => ok(json!({"n": st.writes[path], "rev": rev(st.docs[path].as_bytes())})),
            Applied::Conflict => json!({"ok":false,"error":"conflict","conflict":"c_1"}),
        }
    } else {
        st.notes.push(op.clone());
        ok(json!({"key":"k","state":"waiting"}))
    };
    st.done.insert(mid, r.clone());
    r
}

/// Tells how a document is whenever that is another than it was.
async fn follow(st: Arc<Mutex<State>>, told: watch::Sender<u64>, op: Value, mut s: rapp_conn::Pipe) {
    let path = op["path"].as_str().unwrap().to_string();
    let mut told = told.subscribe();
    let mut last = (String::new(), None);
    loop {
        told.borrow_and_update();
        let now = {
            let st = st.lock().unwrap();
            if st.ended && st.more.as_ref().is_none_or(|m| m["open"] != true) {
                Err(err("no session"))
            } else {
                Ok((rev(st.docs[&path].as_bytes()), st.more.clone().filter(|_| op["v"] == 2), st.writes[&path], st.docs[&path].len()))
            }
        };
        let (now, more, n, size) = match now {
            Ok(x) => x,
            Err(e) => {
                let _ = write_json(&mut s, &e).await;
                let _ = s.shutdown().await;
                return;
            }
        };
        let mut line = ok(json!({}));
        if last.0 != now {
            let more = json!({"doc":"d","epoch":"e_1","n":n,"rev":now,"size":size,"at":1,"state":"ok","can":["watch"]});
            line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        }
        if let Some(more) = more.clone().filter(|_| last.1 != more) {
            line["more"] = more;
        }
        if line.as_object().unwrap().len() > 1 && write_json(&mut s, &line).await.is_err() {
            return;
        }
        last = (now, more);
        if told.changed().await.is_err() {
            return;
        }
    }
}

// ---- the phone ----

fn addr(path: &str) -> String {
    res_addr::format(DESK, WORK, path)
}

/// `old` is a paragraph.
fn edit(old: &str, new: &str) -> Value {
    json!({"kind":"edit","edit":{"heading":"Plan","old":old,"new":new,"before":"\n","after":"\n"}})
}

fn note(quote: &str, text: &str) -> Value {
    json!({"kind":"note","act":{"do":"add","kind":"note","quote":quote,"heading":"Plan","before":"","after":"","text":text}})
}

/// Saves a change on the phone, and gives its `mid`.
async fn change_it(p: &mut Phone, path: &str, what: Value) -> String {
    let r = p.call(json!({"cmd":"doc_do","id":DESK,"addr":addr(path),"base":rev(DOC.as_bytes()),"do":what})).await;
    assert_eq!((&r["event"], &r["ok"]), (&json!("doc_do"), &json!(true)), "{r}");
    r["mid"].as_str().unwrap().to_string()
}

async fn left(p: &mut Phone) -> Vec<Value> {
    p.call(json!({"cmd":"doc_out"})).await["items"].as_array().unwrap().clone()
}

/// Until nothing waits on the phone.
async fn all_gone(p: &mut Phone, within: Duration) {
    let end = Instant::now() + within;
    loop {
        let items = left(p).await;
        if items.is_empty() {
            return;
        }
        assert!(Instant::now() < end, "still there: {items:?}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

/// One change once it is as `is` says.
async fn once(p: &mut Phone, mid: &str, is: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + SOON;
    loop {
        let items = left(p).await;
        let it = items.iter().find(|i| i["mid"] == mid).cloned().unwrap_or_default();
        if is(&it) {
            return it;
        }
        assert!(Instant::now() < end, "never: {it}");
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

async fn open(p: &mut Phone, path: &str) {
    p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":true,"id":DESK,"addr":addr(path),"fetch":true})).await;
}

/// The next event that `is` takes; those before it are dropped.
async fn event(p: &mut Phone, is: impl Fn(&Value) -> bool) -> Value {
    let end = tokio::time::Instant::now() + SOON;
    let mut seen = vec![];
    loop {
        match tokio::time::timeout_at(end, p.hub.next()).await {
            Ok(v) if is(&v) => return v,
            Ok(v) => seen.push(v),
            Err(_) => panic!("never: {seen:?}"),
        }
    }
}

async fn more(p: &mut Phone, is: impl Fn(&Value) -> bool) -> Value {
    event(p, |v| v["event"] == "doc_more" && is(v)).await
}

async fn live(p: &mut Phone) -> Value {
    event(p, |v| v["event"] == "doc" && v["state"] == "live").await
}

/// Off the network: the phone knows the device at an address where nobody is.
async fn unplugged(desk: &Desk) -> (Phone, LanGate) {
    let gate = LanGate::start().await;
    gate.forward_to(desk.at.parse().unwrap());
    (Phone::start(&desk.key, DESK, &gate.addr()), gate)
}

/// The phone's app killed and started again.
fn again(p: Phone) -> Phone {
    let Phone { hub, root, reqs, _dirs } = p;
    let home = hub.home.clone();
    drop(hub);
    Phone { hub: Hub::start_owning(&home, _dirs[1].path()), root, reqs, _dirs }
}

// ---- sending ----

#[tokio::test]
async fn one_at_a_time_in_order() {
    let desk = Desk::start();
    desk.set(|st| st.slow = Duration::from_millis(150));
    let mut p = desk.phone();
    let mut mids = vec![];
    for (old, new) in [("first step", "1st"), ("second step", "2nd"), ("third step", "3rd")] {
        mids.push(change_it(&mut p, "/d/a.md", edit(old, new)).await);
    }
    mids.push(change_it(&mut p, "/d/a.md", note("2nd", "n")).await);
    all_gone(&mut p, SOON).await;
    assert_eq!(desk.asked(), mids);
    assert_eq!(desk.text("/d/a.md"), "# Plan\n\n1st\n\n2nd\n\n3rd\n");
    assert!(!p.root.join("local/docs-out").join(DESK).read_dir().is_ok_and(|mut d| d.next().is_some()), "no file is left");
    p.log_has_no("a.md");
}

#[tokio::test]
async fn two_documents_do_not_wait_for_each_other() {
    let desk = Desk::start();
    desk.write("/d/b.md", DOC);
    desk.set(|st| drop(st.refuse.insert("/d/a.md".into(), err("busy"))));
    let mut p = desk.phone();
    let mid = change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    change_it(&mut p, "/d/b.md", edit("first step", "one")).await;
    desk.until("written", |st| st.docs["/d/b.md"].contains("one")).await;
    let it = once(&mut p, &mid, |i| !i["why"].is_null()).await;
    assert_eq!((&it["state"], &it["why"], &it["path"], &it["text"]), (&json!("waiting"), &json!("busy"), &json!("/d/a.md"), &json!("1st")), "{it}");
    desk.set(|st| st.refuse.clear());
    all_gone(&mut p, SOON).await;
}

#[tokio::test]
async fn a_lost_receipt_is_asked_again() {
    let desk = Desk::start();
    desk.set(|st| st.cuts = vec![Cut::After, Cut::After, Cut::Half]);
    let mut p = desk.phone();
    let mid = change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    all_gone(&mut p, 3 * SOON).await;
    let asked = desk.asked();
    assert!(asked.len() >= 4 && asked.iter().all(|m| *m == mid), "{asked:?}");
    assert_eq!(desk.st.lock().unwrap().writes["/d/a.md"], 2, "written once");
}

#[tokio::test]
async fn cut_at_every_step_twenty_times() {
    for cut in [Cut::Before, Cut::After, Cut::Half] {
        let desk = Desk::start();
        let lines: String = (0..20).map(|i| format!("this is line {i:02}\n\n")).collect();
        let doc = format!("# Plan\n\n{lines}");
        desk.write("/d/a.md", &doc);
        let mut p = desk.phone();
        for i in 0..20 {
            desk.set(|st| st.cuts = vec![cut]);
            change_it(&mut p, "/d/a.md", edit(&format!("this is line {i:02}"), &format!("THIS IS LINE {i:02}"))).await;
            all_gone(&mut p, SOON).await;
        }
        assert_eq!(desk.text("/d/a.md"), format!("# Plan\n\n{}", lines.to_uppercase()), "{cut:?}");
        let st = desk.st.lock().unwrap();
        assert_eq!((st.writes["/d/a.md"], st.done.len()), (22, 20), "{cut:?}");
    }
}

#[tokio::test]
async fn offline_edits_and_notes_survive_a_kill() {
    let desk = Desk::start();
    let (mut p, gate) = unplugged(&desk).await;
    let mut mids = vec![];
    for (old, new) in [("first step", "1st"), ("second step", "2nd"), ("third step", "3rd")] {
        mids.push(change_it(&mut p, "/d/a.md", edit(old, new)).await);
        mids.push(change_it(&mut p, "/d/a.md", note(new, "look")).await);
    }
    let mut p = again(p);
    let items = left(&mut p).await;
    assert_eq!(items.iter().map(|i| i["mid"].as_str().unwrap()).collect::<Vec<_>>(), mids);
    assert!(desk.asked().is_empty());
    gate.open();
    p.hub.send(json!({"cmd":"net_changed"})).await;
    all_gone(&mut p, 3 * SOON).await;
    assert_eq!(desk.text("/d/a.md"), "# Plan\n\n1st\n\n2nd\n\n3rd\n");
    let st = desk.st.lock().unwrap();
    assert_eq!((st.notes.len(), st.writes["/d/a.md"]), (3, 4), "each once");
}

#[tokio::test]
async fn off_there_waits_here() {
    let desk = Desk::start();
    let off = json!({"write":false,"why":"off","open":false,"note_rev":null,"conflicts":0,"covered":0});
    desk.set(|st| {
        st.more = Some(off);
        st.refuse.insert("/d/a.md".into(), err("write_off"));
    });
    let mut p = desk.phone();
    open(&mut p, "/d/a.md").await;
    more(&mut p, |v| v["more"]["write"] == false).await;
    let mid = change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    once(&mut p, &mid, |i| i["why"] == "off" && i["state"] == "waiting").await;
    // Long enough for the next try to be seconds away.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(left(&mut p).await.len(), 1);
    desk.set(|st| {
        st.refuse.clear();
        st.more = Some(may());
    });
    let began = Instant::now();
    desk.until("written", |st| st.docs["/d/a.md"].contains("1st")).await;
    assert!(began.elapsed() < Duration::from_secs(2), "{:?}", began.elapsed());

    // One that was put back to an older rApp.
    desk.set(|st| drop(st.refuse.insert("/d/a.md".into(), err("unknown op"))));
    let mid = change_it(&mut p, "/d/a.md", edit("second step", "2nd")).await;
    once(&mut p, &mid, |i| i["why"] == "old" && i["state"] == "waiting").await;
}

#[tokio::test]
async fn what_cannot_go_is_stuck_not_gone() {
    let desk = Desk::start();
    desk.write("/d/b.md", DOC);
    desk.set(|st| drop(st.refuse.insert("/d/a.md".into(), json!({"ok":false,"error":"unwritable","why":"vault"}))));
    let mut p = desk.phone();
    let mid = change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    let it = once(&mut p, &mid, |i| i["state"] == "stuck").await;
    assert_eq!((&it["why"], &it["text"], &it["kind"]), (&json!("vault"), &json!("1st"), &json!("edit")), "{it}");
    // Those behind it go.
    desk.set(|st| st.refuse.clear());
    change_it(&mut p, "/d/a.md", edit("second step", "2nd")).await;
    desk.until("written", |st| st.docs["/d/a.md"].contains("2nd")).await;
    let mut p = again(p);
    assert_eq!(left(&mut p).await.len(), 1, "a restart does not lose it, nor send it");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(desk.text("/d/a.md").contains("first step"));
    assert_eq!(p.call(json!({"cmd":"doc_drop","mid":mid})).await, json!({"event":"doc_drop","ok":true}));
    assert!(left(&mut p).await.is_empty());
    // One that both sides changed is kept there: here it is done with.
    change_it(&mut p, "/d/a.md", edit("no such step", "x")).await;
    all_gone(&mut p, SOON).await;
}

#[tokio::test]
async fn it_goes_without_a_page() {
    let desk = Desk::start();
    let mut p = desk.phone();
    change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    all_gone(&mut p, SOON).await;
    assert!(desk.st.lock().unwrap().seen.iter().all(|op| op["op"] == "doc_put"));
    assert!(desk.text("/d/a.md").contains("1st"));
}

#[tokio::test]
async fn in_the_background_nothing_goes() {
    let desk = Desk::start();
    let mut p = Phone::start_with(&desk.key, DESK, &desk.at, Hub::start_quiet_owning);
    p.hub.send(json!({"cmd":"presence","paused":true})).await;
    let mid = change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(desk.asked().is_empty());
    let it = once(&mut p, &mid, |i| i["state"] == "waiting").await;
    assert_eq!(it["why"], Value::Null, "it was not tried: {it}");
    p.hub.send(json!({"cmd":"presence","paused":false})).await;
    all_gone(&mut p, Duration::from_secs(3)).await;
}

#[tokio::test]
async fn what_was_overwritten_is_brought_back() {
    let desk = Desk::start();
    desk.set(|st| st.covered = vec![json!({"mid":"m-1","at":1,"n":2,"heading":"Plan","old":"first step","new":"1st"})]);
    let mut p = desk.phone();
    change_it(&mut p, "/d/a.md", json!({"kind":"redo","of":"m-1"})).await;
    all_gone(&mut p, SOON).await;
    assert!(desk.text("/d/a.md").contains("1st"));
    let put = desk.st.lock().unwrap().seen.iter().find(|op| op["op"] == "doc_put").cloned().unwrap();
    assert_eq!(put["redo"], "m-1");
    // One the device does not know any more is nothing to do.
    change_it(&mut p, "/d/a.md", json!({"kind":"redo","of":"m-9"})).await;
    all_gone(&mut p, SOON).await;
    // What makes no sense is said to.
    for bad in [json!({"kind":"x"}), edit("", "x"), json!({"kind":"note","act":{"do":"reply"}})] {
        let r = p.call(json!({"cmd":"doc_do","id":DESK,"addr":addr("/d/a.md"),"base":"","do":bad})).await;
        assert_eq!(r, json!({"event":"doc_do","ok":false,"error":"bad_args"}));
    }
}

// ---- what the page shows ----

fn view(v: &Value) -> String {
    std::fs::read_to_string(v["view"].as_str().unwrap()).unwrap()
}

#[tokio::test]
async fn what_is_waiting_shows_at_once() {
    let desk = Desk::start();
    let (p, gate) = unplugged(&desk).await;
    gate.open();
    let mut p = p;
    open(&mut p, "/d/a.md").await;
    let first = more(&mut p, |_| true).await;
    assert_eq!(first, json!({"event":"doc_more","tag":"r1","more":may(),"out":{"waiting":0,"stuck":0},"view":""}));
    let copy = PathBuf::from(live(&mut p).await["path"].as_str().unwrap());
    gate.close();
    let began = Instant::now();
    change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    // The answer is read by `call`, which drops what comes before it: the next one tells the same and more.
    change_it(&mut p, "/d/a.md", edit("second step", "2nd")).await;
    let v = more(&mut p, |v| v["out"]["waiting"] == 2).await;
    assert!(began.elapsed() < Duration::from_secs(2));
    assert_eq!(view(&v), "# Plan\n\n1st\n\n2nd\n\nthird step\n");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), DOC, "the copy is what the device has");
    // Killed, and opened again with nobody there: it is all known.
    let mut p = again(p);
    p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":true,"id":DESK,"addr":addr("/d/a.md"),"fetch":false})).await;
    let v = more(&mut p, |v| v["view"] != "").await;
    assert_eq!((&v["more"]["write"], &v["out"]["waiting"]), (&json!(true), &json!(2)), "{v}");
    assert_eq!(view(&v), "# Plan\n\n1st\n\n2nd\n\nthird step\n");
}

#[tokio::test]
async fn what_no_longer_fits_shows_theirs() {
    let desk = Desk::start();
    desk.set(|st| drop(st.refuse.insert("/d/a.md".into(), err("busy"))));
    let mut p = desk.phone();
    open(&mut p, "/d/a.md").await;
    live(&mut p).await;
    change_it(&mut p, "/d/a.md", edit("first step", "1st")).await;
    change_it(&mut p, "/d/a.md", edit("third step", "3rd")).await;
    more(&mut p, |v| v["out"]["waiting"] == 2 && v["view"] != "").await;
    desk.write("/d/a.md", &DOC.replace("first step", "another first step of theirs"));
    // The text with the changes is there before the page is told of the new copy.
    let v = more(&mut p, |_| true).await;
    assert_eq!(view(&v), "# Plan\n\nanother first step of theirs\n\nsecond step\n\n3rd\n");
    live(&mut p).await;
}

#[tokio::test]
async fn after_the_receipt_the_view_goes() {
    let desk = Desk::start();
    desk.set(|st| st.slow = Duration::from_millis(400));
    let mut p = desk.phone();
    open(&mut p, "/d/a.md").await;
    live(&mut p).await;
    p.send(json!({"cmd":"doc_do","id":DESK,"addr":addr("/d/a.md"),"base":"","do":edit("first step", "1st")})).await;
    // What a page shows: the view, or without one the copy as it is on the disk then.
    let copy = p.copy(DESK, std::path::Path::new("/d/a.md"));
    let mut counts = vec![];
    loop {
        let v = more(&mut p, |_| true).await;
        let shown = if v["view"] == "" { std::fs::read_to_string(&copy).unwrap() } else { view(&v) };
        assert!(shown.contains("1st"), "it went back to the old words: {v}");
        counts.push(v["out"]["waiting"].as_u64().unwrap());
        if v["view"] == "" {
            break;
        }
    }
    assert_eq!((counts[0], counts[counts.len() - 1]), (1, 0), "{counts:?}");
    live(&mut p).await;
}

#[tokio::test]
async fn an_older_device_has_no_more() {
    let desk = Desk::start();
    desk.set(|st| st.more = None);
    let mut p = desk.phone();
    open(&mut p, "/d/a.md").await;
    let v = event(&mut p, |v| v["event"] == "doc_more" || v["state"] == "live").await;
    assert_eq!(v["event"], "doc", "{v}");
    desk.write("/d/a.md", "new\n");
    let v = event(&mut p, |v| v["event"] == "doc_more" || v["state"] == "live").await;
    assert_eq!(v["event"], "doc", "{v}");
    // And one that does not know documents at all.
    let key = Key::new_local();
    let (at, _ep) = fake_device(&key, err("unknown op"));
    let mut p = Phone::start(&key, DESK, &at);
    p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":true,"id":DESK,"addr":addr("/d/a.md"),"fetch":false})).await;
    let v = event(&mut p, |v| v["event"] == "doc_more" || v["event"] == "doc").await;
    assert_eq!(v, json!({"event":"doc","tag":"r1","state":"still","why":"old"}));
}

#[tokio::test]
async fn an_open_document_after_its_terminal() {
    let desk = Desk::start();
    desk.set(|st| st.more = Some(json!({"write":true,"why":null,"open":true,"note_rev":null,"conflicts":0,"covered":0})));
    let mut p = desk.phone();
    open(&mut p, "/d/a.md").await;
    live(&mut p).await;
    desk.set(|st| st.ended = true);
    desk.write("/d/a.md", "after the end\n");
    let v = live(&mut p).await;
    assert_eq!((&v["fresh"], &v["rev"]), (&json!(true), &json!(rev(b"after the end\n"))), "{v}");
    assert_eq!(std::fs::read(v["path"].as_str().unwrap()).unwrap(), b"after the end\n");
}

#[tokio::test]
async fn the_device_is_asked_about_it() {
    let desk = Desk::start();
    desk.set(|st| st.covered = vec![json!({"mid":"m-1"})]);
    let mut p = desk.phone();
    let ask = |what: &str, rev: &str| json!({"cmd":"doc_read","id":DESK,"addr":addr("/d/a.md"),"what":what,"rev":rev});
    let r = p.call(ask("asks", "")).await;
    assert_eq!(r, json!({"event":"doc_read","id":DESK,"what":"asks","conflicts":[],"covered":[{"mid":"m-1"}]}));
    let r = p.call(ask("version", &rev(DOC.as_bytes()))).await;
    assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap(), DOC, "{r}");
    assert_eq!(p.call(ask("notes", "")).await, failed("unknown op"));
    assert_eq!(p.call(ask("version", "../x")).await, failed("bad rev"));
    assert_eq!(p.call(json!({"cmd":"doc_read","id":DESK,"what":"asks"})).await, failed("bad address"));
    let r = p.call(json!({"cmd":"doc_read","id":DESK,"what":"list"})).await;
    assert_eq!(r, failed("unknown op"));
}

/// What has not got to a device can be found without its document: the app hears how many there are, also when it starts.
#[tokio::test]
async fn how_many_are_left_is_told() {
    let desk = Desk::start();
    let (mut p, gate) = unplugged(&desk).await;
    p.send(json!({"cmd":"doc_do","id":DESK,"addr":addr("/d/a.md"),"base":"","do":edit("first step", "1st")})).await;
    let is = |n: Value| move |v: &Value| v["event"] == "docs_out" && v["devices"] == n;
    event(&mut p, is(json!({DESK: 1}))).await;
    let mut p = again(p);
    event(&mut p, is(json!({DESK: 1}))).await;
    gate.open();
    p.hub.send(json!({"cmd":"net_changed"})).await;
    event(&mut p, is(json!({}))).await;
}
