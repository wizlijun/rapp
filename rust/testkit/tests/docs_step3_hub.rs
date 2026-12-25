//! The phone's hub with live documents step 3 (spec 2026-12-24-rapp-live-doc-step3-design, §9.2, §6.3, §11, §12.3): two
//! versions side by side, holding a part, and another computer keeping a document. Against devices the test plays, as the
//! service of step 3 answers.
#![cfg(unix)]

mod common;
use common::devices::fake_device_as;
use common::res_rig::*;
use common::*;

use rapp_docs::edit::{apply, Applied, Edit};
use rapp_docs::rev;
use rapp_net::line::{err, ok, write_json};
use rapp_net::res_addr;
use rapp_wire::Key;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

/// The computer a document is on, and another one of the same person.
const DESK: &str = "123456789";
const OTHER: &str = "234567891";
const SOON: Duration = Duration::from_secs(10);
const DOC: &str = "# Plan\n\nfirst step\n\nsecond step\n\nthird step\n";
const HOME: &str = r#"{"vault":"v-1","rel":"plan/a.md"}"#;

#[derive(Default)]
struct State {
    docs: HashMap<String, String>,
    /// Every version there was, by its rev.
    versions: HashMap<String, String>,
    /// The log, the oldest first: {"n","rev","at","how","by",…}.
    log: Vec<Value>,
    seen: Vec<Value>,
    /// The answers to changes that were done, by mid.
    done: HashMap<String, Value>,
    /// What doc_watch says besides.
    more: Value,
    /// What doc_find answers.
    find: Option<Value>,
    /// What a change that was written says besides: `merged` (step 3 spec §12.1).
    merged: bool,
    /// A change is written, and its answer never comes: the line broke on its way back. Asked again, it is answered.
    stall: bool,
    /// Told that the document is kept on another one: a change it did not do is refused.
    moved: bool,
}

struct Desk {
    st: Arc<Mutex<State>>,
    told: watch::Sender<u64>,
    at: String,
    _ep: quinn::Endpoint,
}

impl Desk {
    fn start(id: &'static str, key: &Key) -> Desk {
        let name = if id == DESK { "mini" } else { "MacBook Air" };
        let st = Arc::new(Mutex::new(State {
            more: json!({"write":true,"why":null,"open":false,"note_rev":null,"conflicts":0,"covered":0,"merge":true,"home":serde_json::from_str::<Value>(HOME).unwrap()}),
            ..State::default()
        }));
        let told = watch::channel(0).0;
        let (at, ep) = fake_device_as(id, name, key, {
            let (st, told) = (st.clone(), told.clone());
            move |op, s, _conn| Box::pin(serve(st.clone(), told.clone(), op, s))
        });
        Desk { st, told, at, _ep: ep }
    }

    /// A new version of \`path\`, by \`by\` and so on.
    fn write(&self, path: &str, text: &str, who: Value) {
        let mut st = self.st.lock().unwrap();
        write_in(&mut st, path, text, who);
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

    fn seen(&self, op: &str) -> Vec<Value> {
        self.st.lock().unwrap().seen.iter().filter(|o| o["op"] == op).cloned().collect()
    }

    async fn until(&self, what: &str, is: impl Fn(&State) -> bool) {
        let end = Instant::now() + 2 * SOON;
        while !is(&self.st.lock().unwrap()) {
            assert!(Instant::now() < end, "never {what}: {:?}", self.st.lock().unwrap().seen);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

fn write_in(st: &mut State, path: &str, text: &str, who: Value) {
    let r = rev(text.as_bytes());
    st.docs.insert(path.into(), text.into());
    st.versions.insert(r.clone(), text.into());
    let n = st.log.len() as u64 + 1;
    let mut row = json!({"n": n, "rev": r, "at": 1_797_000_000_000u64 + n, "how": "external", "by": null, "bytes": text.len()});
    row.as_object_mut().unwrap().extend(who.as_object().cloned().unwrap_or_default());
    st.log.push(row);
}

async fn reply(s: &mut rapp_conn::Pipe, v: &Value) {
    let _ = write_json(s, v).await;
    let _ = s.shutdown().await;
}

async fn serve(st: Arc<Mutex<State>>, told: watch::Sender<u64>, op: Value, mut s: rapp_conn::Pipe) {
    let path = op["path"].as_str().unwrap_or_default().to_string();
    st.lock().unwrap().seen.push(op.clone());
    match op["op"].as_str().unwrap() {
        "doc_watch" => follow(st, told, op, s).await,
        "res_get" | "doc_get" => {
            let text = {
                let st = st.lock().unwrap();
                match op["rev"].as_str().filter(|r| !r.is_empty()) {
                    Some(r) => st.versions.get(r).cloned(),
                    None => st.docs.get(&path).cloned(),
                }
            };
            let Some(text) = text else { return reply(&mut s, &err("gone")).await };
            let head = if op["op"] == "res_get" {
                ok(json!({"size": text.len(), "mtime": 1_797_000_000_000u64 + st.lock().unwrap().log.len() as u64}))
            } else {
                ok(json!({"size": text.len(), "rev": rev(text.as_bytes())}))
            };
            let _ = write_json(&mut s, &head).await;
            let _ = s.write_all(text.as_bytes()).await;
            let _ = s.shutdown().await;
        }
        "doc_log" => {
            let rows: Vec<Value> = st.lock().unwrap().log.iter().rev().cloned().collect();
            reply(&mut s, &ok(json!({"rows": rows}))).await
        }
        "doc_put" => {
            let r = {
                let mut st = st.lock().unwrap();
                let mid = op["mid"].as_str().unwrap().to_string();
                match st.done.get(&mid).cloned() {
                    Some(r) => r,
                    None if st.moved => err("moved"),
                    None => {
                        let word = |k: &str| op["edit"][k].as_str().unwrap_or_default().to_string();
                        let edit = Edit { heading: word("heading"), old: word("old"), new: word("new"), before: word("before"), after: word("after") };
                        let r = match st.docs.get(&path).map(|t| apply(t, &edit)) {
                            Some(Applied::New { text, .. }) => {
                                write_in(&mut st, &path, &text, json!({"how":"phone","by":"My iPhone","mid":mid}));
                                let mut r = ok(json!({"n": st.log.len(), "rev": rev(text.as_bytes())}));
                                if st.merged {
                                    r["merged"] = json!(true);
                                }
                                r
                            }
                            Some(Applied::Already) => ok(json!({"n": st.log.len()})),
                            Some(Applied::Conflict) => json!({"ok":false,"error":"conflict","conflict":"c_1"}),
                            None => err("not handed over"),
                        };
                        st.done.insert(mid, r.clone());
                        if st.stall {
                            Value::Null
                        } else {
                            r
                        }
                    }
                }
            };
            told.send_modify(|n| *n += 1);
            if r.is_null() {
                return tokio::time::sleep(Duration::from_secs(120)).await;
            }
            reply(&mut s, &r).await
        }
        "doc_find" => {
            let r = st.lock().unwrap().find.clone().unwrap_or_else(|| err("not here"));
            reply(&mut s, &r).await
        }
        "doc_take" => {
            let r = {
                let mut st = st.lock().unwrap();
                // Kept here again, if it was told otherwise.
                st.moved = false;
                match st.docs.get(&path) {
                    Some(t) => ok(json!({"addr": format!("rapp://{OTHER}/doc:{}", path), "rev": rev(t.as_bytes()), "n": st.log.len()})),
                    None => err("not here"),
                }
            };
            reply(&mut s, &r).await
        }
        "doc_note" => {
            let r = {
                let mut st = st.lock().unwrap();
                let mid = op["mid"].as_str().unwrap().to_string();
                st.done.entry(mid).or_insert_with(|| ok(json!({"key":"k","state":"waiting"}))).clone()
            };
            reply(&mut s, &r).await
        }
        "doc_moved" => {
            st.lock().unwrap().moved = !op["to"].is_null();
            reply(&mut s, &ok(json!({}))).await
        }
        "doc_hold" => reply(&mut s, &ok(json!({}))).await,
        _ => reply(&mut s, &err("unknown op")).await,
    }
}

/// Tells how a document is whenever that is another than it was.
async fn follow(st: Arc<Mutex<State>>, told: watch::Sender<u64>, op: Value, mut s: rapp_conn::Pipe) {
    let path = op["path"].as_str().unwrap().to_string();
    let mut told = told.subscribe();
    let mut last = (String::new(), Value::Null);
    loop {
        told.borrow_and_update();
        let now = {
            let st = st.lock().unwrap();
            let more = if op["v"].as_u64().unwrap_or(0) >= 2 { st.more.clone() } else { Value::Null };
            st.docs.get(&path).map(|text| (rev(text.as_bytes()), more, st.log.len(), text.len()))
        };
        let Some((now, more, n, size)) = now else { return reply(&mut s, &err("not handed over")).await };
        let mut line = ok(json!({}));
        if last.0 != now {
            let more = json!({"doc":"d","epoch":"e_1","n":n,"rev":now,"size":size,"at":1,"state":"ok","can":["watch"]});
            line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        }
        if !more.is_null() && last.1 != more {
            line["more"] = more.clone();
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

/// A phone that knows both computers: the first one behind a gate that can be closed.
async fn phone_of(key: &Key, desk: &Desk, other: &Desk) -> (Phone, LanGate) {
    let gate = LanGate::start().await;
    gate.forward_to(desk.at.parse().unwrap());
    gate.open();
    let hosts = json!([{"id": DESK, "name": "mini", "lan": [gate.addr()]}, {"id": OTHER, "name": "MacBook Air", "lan": [other.at]}]);
    let p = Phone::start_with(key, DESK, &gate.addr(), move |home, bins| {
        std::fs::write(home.join("hosts.json"), hosts.to_string()).unwrap();
        Hub::start_owning(home, bins)
    });
    (p, gate)
}

fn addr(path: &str) -> String {
    res_addr::format(DESK, WORK, path)
}

fn edit(old: &str, new: &str) -> Value {
    json!({"kind":"edit","edit":{"heading":"Plan","old":old,"new":new,"before":"\n","after":"\n"}})
}

async fn change_it(p: &mut Phone, id: &str, addr: &str, what: Value) -> String {
    let r = p.call(json!({"cmd":"doc_do","id":id,"addr":addr,"base":rev(DOC.as_bytes()),"do":what})).await;
    assert_eq!((&r["event"], &r["ok"]), (&json!("doc_do"), &json!(true)), "{r}");
    r["mid"].as_str().unwrap().to_string()
}

async fn left(p: &mut Phone) -> Vec<Value> {
    p.call(json!({"cmd":"doc_out"})).await["items"].as_array().unwrap().clone()
}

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

async fn open(p: &mut Phone, tag: &str, id: &str, addr: &str, v: Option<u64>) {
    let mut cmd = json!({"cmd":"doc_watch","tag":tag,"on":true,"id":id,"addr":addr,"fetch":true});
    if let Some(v) = v {
        cmd["v"] = json!(v);
    }
    p.hub.send(cmd).await;
}

async fn live(p: &mut Phone, tag: &str) -> Value {
    event(p, |v| v["event"] == "doc" && v["tag"] == tag && v["state"] == "live").await
}

// ---- two versions side by side (§9.2) ----

#[tokio::test]
async fn two_versions_side_by_side_and_who_changed_each_part() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    let v2 = DOC.replace("first step", "the first step, done");
    desk.write("/d/a.md", &v2, json!({"how":"cli","by":"claude","term":"rapp-3","from":"MacBook Air"}));
    let v3 = format!("{v2}\nfourth step\n");
    desk.write("/d/a.md", &v3, json!({"how":"phone","by":"My iPhone"}));
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    let ask = |a: &str, b: &str| json!({"cmd":"doc_read","id":DESK,"addr":addr("/d/a.md"),"what":"compare","a":a,"b":b});
    let r = p.call(ask(&rev(DOC.as_bytes()), &rev(v3.as_bytes()))).await;
    assert_eq!((&r["event"], &r["what"], &r["id"]), (&json!("doc_read"), &json!("compare"), &json!(DESK)), "{r}");
    assert_eq!(r["sum"], json!({"changed":1,"added":1,"removed":0}), "{r}");
    let parts = r["parts"].as_array().unwrap();
    let at = |what: &str| parts.iter().position(|p| p["do"] == what).unwrap();
    assert_eq!(parts[at("changed")]["b"], "the first step, done");
    let who: HashMap<u64, Value> = r["who"].as_array().unwrap().iter().map(|w| (w["part"].as_u64().unwrap(), w.clone())).collect();
    let changed = &who[&(at("changed") as u64)];
    assert_eq!((&changed["n"], &changed["by"], &changed["term"], &changed["from"]), (&json!(2), &json!("claude"), &json!("rapp-3"), &json!("MacBook Air")), "{r}");
    assert_eq!((&who[&(at("added") as u64)]["n"], &who[&(at("added") as u64)]["by"]), (&json!(3), &json!("My iPhone")));
    assert_eq!(who.len(), 2, "only parts that changed: {r}");
    assert_eq!((&r["a"], &r["b"]), (&json!(rev(DOC.as_bytes())), &json!(rev(v3.as_bytes()))));

    // With the copy here, which is the document as it is now.
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    live(&mut p, "r1").await;
    let now = p.call(ask(&rev(DOC.as_bytes()), "")).await;
    assert_eq!((&now["parts"], &now["sum"], &now["who"], &now["b"]), (&r["parts"], &r["sum"], &r["who"], &json!(rev(v3.as_bytes()))), "{now}");

    // One that the device does not have any more.
    assert_eq!(p.call(ask(&"0".repeat(64), "")).await, failed("gone"));
    assert_eq!(p.call(ask("x", "")).await, failed("bad rev"));
}

#[tokio::test]
async fn who_is_not_said_over_fifty_versions() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    for i in 0..51 {
        desk.write("/d/a.md", &DOC.replace("third step", &format!("third step {i}")), json!({"by":"claude"}));
    }
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    let last = desk.text("/d/a.md");
    let r = p.call(json!({"cmd":"doc_read","id":DESK,"addr":addr("/d/a.md"),"what":"compare","a":rev(DOC.as_bytes()),"b":rev(last.as_bytes())})).await;
    assert_eq!((&r["sum"]["changed"], &r["who"]), (&json!(1), &json!([])), "{r}");
    // Fifty are looked at.
    let from = DOC.replace("third step", "third step 0");
    let r = p.call(json!({"cmd":"doc_read","id":DESK,"addr":addr("/d/a.md"),"what":"compare","a":rev(from.as_bytes()),"b":rev(last.as_bytes())})).await;
    assert_eq!(r["who"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r["who"][0]["n"], 52, "{r}");
}

// ---- holding a part (§6.3) ----

#[tokio::test]
async fn a_hold_goes_to_the_device_as_it_is_said() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    let part = json!({"heading":"Plan","old":"second step"});
    p.hub.send(json!({"cmd":"doc_hold","id":DESK,"addr":addr("/d/a.md"),"part":part,"off":false})).await;
    desk.until("held", |st| st.seen.iter().any(|o| o["op"] == "doc_hold")).await;
    p.hub.send(json!({"cmd":"doc_hold","id":DESK,"addr":addr("/d/a.md"),"part":part,"off":true})).await;
    desk.until("let go", |st| st.seen.iter().filter(|o| o["op"] == "doc_hold").count() == 2).await;
    let holds = desk.seen("doc_hold");
    assert_eq!(holds[0], json!({"op":"doc_hold","term":WORK,"path":"/d/a.md","part":part}));
    assert_eq!(holds[1]["off"], true);
    // Nothing is answered: what comes next is the answer to the next question.
    let r = p.call(json!({"cmd":"doc_out"})).await;
    assert_eq!(r["event"], "doc_out", "{r}");
}

#[tokio::test]
async fn a_new_app_asks_for_step_3_and_an_old_one_does_not() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    let more = event(&mut p, |v| v["event"] == "doc_more").await;
    assert_eq!((&more["more"]["merge"], &more["more"]["home"]["vault"]), (&json!(true), &json!("v-1")), "{more}");
    open(&mut p, "r2", DESK, &addr("/d/a.md"), None).await;
    live(&mut p, "r2").await;
    let vs: Vec<Value> = desk.seen("doc_watch").iter().map(|o| o["v"].clone()).collect();
    assert_eq!(vs, [json!(3), json!(2)]);
}

// ---- another computer keeps it (§11) ----

/// The document is on DESK; OTHER has the same one at /e/a.md, with one paragraph more.
async fn two_with_one_document(key: &Key) -> (Desk, Desk, String) {
    let (desk, other) = (Desk::start(DESK, key), Desk::start(OTHER, key));
    desk.write("/d/a.md", DOC, json!({}));
    let there = format!("{DOC}\nfourth step\n");
    other.write("/e/a.md", &there, json!({}));
    other.set(|st| st.find = Some(ok(json!({"path":"/e/a.md","rev":rev(there.as_bytes()),"n":1,"size":there.len(),"at":1_797_000_000_001u64}))));
    (desk, other, there)
}

#[tokio::test]
async fn while_it_is_offline_another_takes_it_with_what_waits() {
    let key = Key::new_local();
    let (desk, other, there) = two_with_one_document(&key).await;
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.open();
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    live(&mut p, "r1").await;
    // Offline: what is changed waits on the phone.
    gate.close();
    p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    let mut mids = vec![];
    for (old, new) in [("first step", "1st"), ("second step", "2nd"), ("third step", "3rd")] {
        mids.push(change_it(&mut p, DESK, &addr("/d/a.md"), edit(old, new)).await);
    }
    let r = p.call(json!({"cmd":"doc_where","id":DESK,"addr":addr("/d/a.md")})).await;
    assert_eq!((&r["event"], &r["ok"], &r["unsent"]), (&json!("doc_where"), &json!(true), &json!(3)), "{r}");
    assert_eq!(r["home"], serde_json::from_str::<Value>(HOME).unwrap());
    let found = r["there"].as_array().unwrap();
    assert_eq!(found.len(), 1, "{r}");
    assert_eq!((&found[0]["id"], &found[0]["name"], &found[0]["path"]), (&json!(OTHER), &json!("MacBook Air"), &json!("/e/a.md")), "{r}");
    assert_eq!(found[0]["sum"], json!({"changed":0,"added":1,"removed":0}), "{r}");
    assert_eq!(found[0]["parts"].as_array().unwrap().len(), 5, "{r}");

    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/a.md"}})).await;
    assert_eq!((&r["event"], &r["ok"], &r["id"]), (&json!("doc_switch"), &json!(true), &json!(OTHER)), "{r}");
    let new_addr = r["addr"].as_str().unwrap().to_string();
    assert_eq!(res_addr::parse(&new_addr).map(|(d, _, p)| (d, p)), Some((OTHER.into(), "/e/a.md".into())), "{r}");
    let take = &other.seen("doc_take")[0];
    assert_eq!((&take["path"], &take["from"]["device"], &take["from"]["name"], &take["from"]["path"]), (&json!("/e/a.md"), &json!(DESK), &json!("mini"), &json!("/d/a.md")), "{take}");
    assert_eq!(take["from"]["rev"], rev(DOC.as_bytes()));

    // What waited goes there, each once, and nothing to the one that is away.
    all_gone(&mut p, 2 * SOON).await;
    assert_eq!(other.text("/e/a.md"), there.replace("first step", "1st").replace("second step", "2nd").replace("third step", "3rd"));
    let went: Vec<String> = other.seen("doc_put").iter().map(|o| o["mid"].as_str().unwrap().to_string()).collect();
    let mut once = went.clone();
    once.dedup();
    assert_eq!(once, mids, "in their order: {went:?}");
    assert!(other.seen("doc_put").iter().all(|o| o["path"] == "/e/a.md" && o["base"] == rev(DOC.as_bytes())));
    assert!(desk.seen("doc_put").is_empty());

    // Opened again where it was, the app is told where it is now.
    open(&mut p, "r2", DESK, &addr("/d/a.md"), Some(3)).await;
    let moved = event(&mut p, |v| v["event"] == "doc_moved" && v["tag"] == "r2").await;
    assert_eq!((&moved["from"]["id"], &moved["from"]["addr"]), (&json!(DESK), &json!(addr("/d/a.md"))), "{moved}");
    assert_eq!((&moved["to"]["id"], &moved["to"]["name"], &moved["to"]["addr"]), (&json!(OTHER), &json!("MacBook Air"), &json!(new_addr)), "{moved}");

    // Back online, the first one hears of it.
    gate.open();
    p.hub.send(json!({"cmd":"net_changed"})).await;
    desk.until("told", |st| st.seen.iter().any(|o| o["op"] == "doc_moved")).await;
    let told = &desk.seen("doc_moved")[0];
    assert_eq!((&told["path"], &told["to"]["device"], &told["to"]["name"], &told["to"]["path"]), (&json!("/d/a.md"), &json!(OTHER), &json!("MacBook Air"), &json!("/e/a.md")), "{told}");
    // Once.
    p.hub.send(json!({"cmd":"net_changed"})).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(desk.seen("doc_moved").len(), 1);
}

#[tokio::test]
async fn a_switch_is_kept_over_a_restart_and_says_what_changed_there() {
    let key = Key::new_local();
    let (desk, other, _there) = two_with_one_document(&key).await;
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.open();
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    live(&mut p, "r1").await;
    gate.close();
    p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/a.md"}})).await;
    let new_addr = r["addr"].as_str().unwrap().to_string();
    // The first one was changed meanwhile by somebody there.
    desk.write("/d/a.md", &DOC.replace("second step", "second step, by the agent there"), json!({"by":"codex"}));
    let p = {
        let Phone { hub, root, reqs, _dirs } = p;
        let home = hub.home.clone();
        drop(hub);
        Phone { hub: Hub::start_owning(&home, _dirs[1].path()), root, reqs, _dirs }
    };
    let mut p = p;
    // The new one says where it came from; once the first one can be asked, how much is new there.
    open(&mut p, "r3", OTHER, &new_addr, Some(3)).await;
    let m = event(&mut p, |v| v["event"] == "doc_more" && v["switched"].is_object()).await;
    assert_eq!((&m["switched"]["from"]["id"], &m["switched"]["from"]["name"]), (&json!(DESK), &json!("mini")), "{m}");
    gate.open();
    p.hub.send(json!({"cmd":"net_changed"})).await;
    let m = event(&mut p, |v| v["event"] == "doc_more" && v["switched"]["behind"] == 1).await;
    assert_eq!(m["switched"]["from"]["addr"], addr("/d/a.md"));
    let r = p.call(json!({"cmd":"doc_behind","id":OTHER,"addr":new_addr})).await;
    assert_eq!((&r["ok"], &r["name"], &r["sum"]), (&json!(true), &json!("mini"), &json!({"changed":1,"added":0,"removed":0})), "{r}");
    let changed = r["parts"].as_array().unwrap().iter().find(|p| p["do"] == "changed").cloned().unwrap();
    assert_eq!((&changed["a"], &changed["b"]), (&json!("second step"), &json!("second step, by the agent there")));
}

#[tokio::test]
async fn nothing_to_switch_to() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.open();
    // Not in a vault or a repository: there is no home.
    desk.set(|st| st.more = json!({"write":true,"why":null,"open":false,"note_rev":null,"conflicts":0,"covered":0,"merge":true}));
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    live(&mut p, "r1").await;
    let r = p.call(json!({"cmd":"doc_where","id":DESK,"addr":addr("/d/a.md")})).await;
    assert_eq!(r, json!({"event":"doc_where","ok":true,"home":null,"there":[],"unsent":0}));
    // With one, none has it.
    desk.set(|st| st.more["home"] = serde_json::from_str(HOME).unwrap());
    event(&mut p, |v| v["event"] == "doc_more" && v["more"]["home"].is_object()).await;
    let r = p.call(json!({"cmd":"doc_where","id":DESK,"addr":addr("/d/a.md")})).await;
    assert_eq!((&r["home"]["vault"], &r["there"]), (&json!("v-1"), &json!([])), "{r}");
    // A take that is refused is said, and nothing is moved.
    gate.close();
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/none.md"}})).await;
    assert_eq!(r, json!({"event":"doc_switch","ok":false,"error":"not here"}));
}

#[tokio::test]
async fn one_that_can_be_asked_is_not_switched_from() {
    let key = Key::new_local();
    let (desk, other, _there) = two_with_one_document(&key).await;
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.open();
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/a.md"}})).await;
    assert_eq!(r, json!({"event":"doc_switch","ok":false,"error":"online"}));
    assert!(other.seen("doc_take").is_empty());
}

#[tokio::test]
async fn after_a_switch_what_is_changed_where_it_was_goes_where_it_is() {
    let key = Key::new_local();
    let (desk, other, _there) = two_with_one_document(&key).await;
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.close();
    // A pick and a putting back are of the conflicts and versions there: they stay; a change and a note go.
    let mids = [
        change_it(&mut p, DESK, &addr("/d/a.md"), edit("first step", "1st")).await,
        change_it(&mut p, DESK, &addr("/d/a.md"), json!({"kind":"pick","conflict":"c_1","take":"mine"})).await,
        change_it(&mut p, DESK, &addr("/d/a.md"), json!({"kind":"note","act":{"do":"add","kind":"note","quote":"second step","heading":"Plan","before":"","after":"","text":"n"}})).await,
    ];
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/a.md"}})).await;
    assert_eq!(r["ok"], true, "{r}");
    // Made where it was after the switch: it goes there too.
    let late = change_it(&mut p, DESK, &addr("/d/a.md"), edit("third step", "3rd")).await;
    other.until("written", |st| st.docs["/e/a.md"].contains("3rd")).await;
    let items = left(&mut p).await;
    let stays: Vec<(&str, &str)> = items.iter().map(|i| (i["mid"].as_str().unwrap(), i["id"].as_str().unwrap())).collect();
    assert_eq!(stays, [(mids[1].as_str(), DESK)], "{items:?}");
    let went: Vec<String> = other.seen("doc_put").iter().map(|o| o["mid"].as_str().unwrap().to_string()).collect();
    assert!(went.contains(&mids[0]) && went.contains(&late), "{went:?}");
    assert!(other.seen("doc_pick").is_empty());
}

#[tokio::test]
async fn a_write_that_was_merged_is_told() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    desk.set(|st| st.merged = true);
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    open(&mut p, "r1", DESK, &addr("/d/a.md"), Some(3)).await;
    live(&mut p, "r1").await;
    change_it(&mut p, DESK, &addr("/d/a.md"), edit("first step", "1st")).await;
    let m = event(&mut p, |v| v["event"] == "doc_more" && v["out"]["merged"] == true && v["out"]["waiting"] == 0).await;
    assert_eq!(m["out"]["stuck"], 0, "{m}");
    // The next one that is not merged takes it back.
    desk.set(|st| st.merged = false);
    change_it(&mut p, DESK, &addr("/d/a.md"), edit("second step", "2nd")).await;
    event(&mut p, |v| v["event"] == "doc_more" && v["out"]["waiting"] == 0 && v["out"].get("merged").is_none()).await;
}

#[tokio::test]
async fn a_bad_hold_is_dropped_without_a_word() {
    let key = Key::new_local();
    let (desk, other) = (Desk::start(DESK, &key), Desk::start(OTHER, &key));
    desk.write("/d/a.md", DOC, json!({}));
    let (mut p, _gate) = phone_of(&key, &desk, &other).await;
    p.hub.send(json!({"cmd":"doc_hold","id":DESK,"addr":addr("/d/a.md"),"part":{"heading":"Plan","old":" "}})).await;
    p.hub.send(json!({"cmd":"doc_hold","id":DESK,"addr":addr("/d/a.md")})).await;
    let r = p.call(json!({"cmd":"doc_out"})).await;
    assert_eq!(r["event"], "doc_out");
    let end = tokio::time::Instant::now() + Duration::from_millis(300);
    while let Ok(v) = tokio::time::timeout_at(end, p.hub.next()).await {
        assert_ne!(v["event"], "error", "{v}");
    }
    assert!(desk.seen("doc_hold").is_empty());
}

/// Back where it came from while both can be asked (§11.5): the one it leaves is told first, and the change that was on
/// its way there is asked again there: it was written there, so it is not written on the other one too.
#[tokio::test]
async fn back_while_both_can_be_asked_and_what_was_on_its_way() {
    let key = Key::new_local();
    let (desk, other, there) = two_with_one_document(&key).await;
    let (mut p, gate) = phone_of(&key, &desk, &other).await;
    gate.close();
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":DESK,"addr":addr("/d/a.md")},"to":{"id":OTHER,"path":"/e/a.md"}})).await;
    assert_eq!(r["ok"], true, "{r}");
    let new_addr = r["addr"].as_str().unwrap().to_string();
    gate.open();
    // A change goes there; its answer does not come back.
    other.set(|st| st.stall = true);
    let mid = change_it(&mut p, OTHER, &new_addr, edit("first step", "1st")).await;
    other.until("sent", |st| st.seen.iter().any(|o| o["op"] == "doc_put" && o["mid"] == mid.as_str())).await;
    other.set(|st| st.stall = false);
    // Not to another one while both can be asked.
    desk.set(|st| st.find = Some(ok(json!({"path":"/d/a.md","rev":rev(DOC.as_bytes()),"n":1,"size":DOC.len(),"at":1}))));
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":OTHER,"addr":new_addr},"to":{"id":"999999999","path":"/x.md"}})).await;
    assert_eq!(r["ok"], false, "{r}");
    let r = p.call(json!({"cmd":"doc_switch","from":{"id":OTHER,"addr":new_addr},"to":{"id":DESK,"path":""}})).await;
    assert_eq!((&r["ok"], &r["id"]), (&json!(true), &json!(DESK)), "{r}");
    // Told before the other one took it.
    let seen_there = other.seen("doc_moved");
    assert_eq!((seen_there.len(), &seen_there[0]["to"]["device"]), (1, &json!(DESK)), "{seen_there:?}");
    assert_eq!(desk.seen("doc_take").len(), 1);
    // The one on its way was asked again there, by its mid, and is done: it is not written where it is now.
    all_gone(&mut p, 2 * SOON).await;
    assert_eq!(other.seen("doc_put").iter().filter(|o| o["mid"] == mid.as_str()).count(), 2);
    assert!(desk.seen("doc_put").is_empty(), "{:?}", desk.seen("doc_put"));
    assert_eq!(other.text("/e/a.md"), there.replace("first step", "1st"));
    assert_eq!(desk.text("/d/a.md"), DOC);
    // What is changed now goes to the first one.
    let later = change_it(&mut p, DESK, &addr("/d/a.md"), edit("second step", "2nd")).await;
    desk.until("written", |st| st.docs["/d/a.md"].contains("2nd")).await;
    assert!(desk.seen("doc_put").iter().all(|o| o["mid"] == later.as_str()));
}
