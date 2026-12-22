//! Live documents (spec 2026-12-21-rapp-live-doc-design): the component, `doc_watch` between devices, and the phone's hub
//! that follows a document, all with a real service.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use serde_json::{json, Value};
use std::time::Duration;

fn item(list: &Value) -> Value {
    list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap_or_else(|| panic!("no docs: {list}")).clone()
}

/// `docs` in the component list once `pred` takes it.
async fn wait_item(a: &Rig, pred: impl Fn(&Value) -> bool) -> Value {
    let end = tokio::time::Instant::now() + WAIT;
    loop {
        let it = item(&a.ipc(json!({"cmd":"components"})).await);
        if pred(&it) {
            return it;
        }
        assert!(tokio::time::Instant::now() < end, "never: {it}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn switch(a: &Rig, on: bool) {
    let r = a.ipc(json!({"cmd":"set_component","id":"docs","on":on})).await;
    assert_eq!(r["ok"], true, "{r}");
}

// ---- the component ----

#[tokio::test]
async fn off_by_default_and_leaves_no_trace() {
    let a = Rig::start_on(bins()).await;
    let list = a.ipc(json!({"cmd":"components"})).await;
    let it = item(&list);
    assert_eq!((&it["on"], &it["default"], &it["status"]), (&json!(false), &json!(false), &json!("off")), "{it}");
    assert_eq!((&it["name"], &it["name_code"], &it["desc_code"]), (&json!("实时文档"), &json!("comp_name_docs"), &json!("comp_desc_docs")));
    assert_eq!((&it["config_version"], &it["supported"]), (&json!(1), &json!(true)));
    assert_eq!(list["components"][0]["id"], "load", "the first one is still the load");
    assert!(!a.home.join("docs").exists());
}

#[tokio::test]
async fn switched_on_it_runs_and_still_makes_nothing() {
    let a = Rig::start_on(bins()).await;
    switch(&a, true).await;
    wait_item(&a, |it| it["status"] == "running").await;
    assert!(!a.home.join("docs").exists());
    let began = tokio::time::Instant::now();
    switch(&a, false).await;
    let it = wait_item(&a, |it| it["status"] == "off").await;
    assert_eq!(it["on"], false);
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    assert!(!a.home.join("docs").exists());
}

// ---- the request ----

use rapp_conn::Pipe;
use rapp_net::line::read_json;
use rapp_wire::{Identity, Key};
use std::path::Path;
use std::sync::Arc;

/// A with the fake terminal, 「实时文档」 on, and a device that logged in to it.
struct Pair {
    a: Rig,
    key: Key,
    b: Arc<Identity>,
}

impl Pair {
    async fn start() -> Pair {
        let p = Pair::off().await;
        switch(&p.a, true).await;
        p
    }

    async fn off() -> Pair {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        Pair { a, key, b: Arc::new(Identity::generate().unwrap()) }
    }

    async fn ask(&self, term: &str, path: &Path) -> Pipe {
        let op = json!({"op":"doc_watch","term":term,"path":path});
        let conn = dial2(a_addr(&self.a.svc), &self.b).await;
        hello_and_send(&conn, &self.b, &self.a.id, Some(&self.key), op).await.unwrap()
    }
}

async fn line(s: &mut Pipe) -> Value {
    tokio::time::timeout(WAIT, read_json(s)).await.expect("a line in time").unwrap()
}

/// The next line that says something.
async fn news(s: &mut Pipe) -> Value {
    loop {
        let v = line(s).await;
        if v["beat"] != true {
            return v;
        }
    }
}

async fn ended(s: &mut Pipe) {
    let end = tokio::time::timeout(WAIT, read_json(s)).await.expect("the end in time");
    assert!(end.is_err(), "{end:?}");
}

fn rev(text: &str) -> String {
    rapp_docs::rev(text.as_bytes())
}

#[tokio::test]
async fn the_first_line_says_how_it_stands() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", b"one").await;
    let mut s = p.ask(WORK, &f).await;
    let r = line(&mut s).await;
    assert_eq!((&r["ok"], &r["n"], &r["rev"], &r["size"], &r["state"]), (&json!(true), &json!(1), &json!(rev("one")), &json!(3), &json!("ok")), "{r}");
    assert_eq!((&r["doc"], &r["can"]), (&json!(rapp_docs::doc_id(f.to_str().unwrap())), &json!(["watch"])), "{r}");
    assert!(r["epoch"].as_str().unwrap().starts_with("e_") && r["at"].as_u64().unwrap() > 1_700_000_000_000, "{r}");
    std::fs::write(&f, "two!").unwrap();
    let r = news(&mut s).await;
    assert_eq!((&r["ok"], &r["n"], &r["rev"], &r["size"], &r["state"]), (&json!(true), &json!(2), &json!(rev("two!")), &json!(4), &json!("ok")), "{r}");
    std::fs::remove_file(&f).unwrap();
    assert_eq!(news(&mut s).await, json!({"ok":true,"state":"gone"}));
    std::fs::write(&f, "two!").unwrap();
    assert_eq!(news(&mut s).await["state"], "ok");
    // Only the op is in the record.
    let l = wait_log(&p.a.home, "request", |v| v["op"] == "doc_watch").await;
    assert_eq!(l["result"], "ok", "{l}");
    p.a.log_has_no("a.md");
}

#[tokio::test]
async fn what_is_refused_and_how() {
    let p = Pair::off().await;
    let (f, _) = p.a.hand(WORK, "a.md", b"one").await;
    let off = json!({"ok":false,"error":"component_off","component":"docs"});
    assert_eq!(line(&mut p.ask(WORK, &f).await).await, off);
    switch(&p.a, true).await;
    let refused = |e: &str| json!({"ok":false,"error":e});
    let other = p.a.file("b.md", "x");
    assert_eq!(line(&mut p.ask(WORK, Path::new(&other)).await).await, refused("not handed over"));
    let (big, _) = p.a.hand(WORK, "big.md", &vec![b'a'; 2 * 1024 * 1024 + 1]).await;
    assert_eq!(line(&mut p.ask(WORK, &big).await).await, refused("too big"));
    assert_eq!(line(&mut p.ask("term:pty:none", &f).await).await, refused("no session"));
    std::fs::remove_file(&f).unwrap();
    assert_eq!(line(&mut p.ask(WORK, &f).await).await, refused("gone"));
    // A phone asks again and again: what it is refused is not in the access record the user sees.
    let h = p.a.ipc(json!({"cmd":"history"})).await;
    assert!(!h.to_string().contains("doc_watch"), "{h}");
}

#[tokio::test]
async fn a_guest_may_not_watch() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", b"one").await;
    let guest = Identity::generate().unwrap();
    let conn = dial2(a_addr(&p.a.svc), &guest).await;
    let op = json!({"op":"doc_watch","term":WORK,"path":f});
    let mut s = hello_and_send_guest(&conn, &guest, &p.a.id, &p.key, op).await.unwrap();
    assert_eq!(line(&mut s).await, json!({"ok":false,"error":"password required"}));
    wait_log(&p.a.home, "guest_refused", |v| v["op"] == "doc_watch").await;
    assert!(!p.a.home.join("docs").exists());
}

#[tokio::test]
async fn switched_off_it_says_so_and_stops_looking() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", b"one").await;
    let mut s = p.ask(WORK, &f).await;
    assert_eq!(line(&mut s).await["state"], "ok");
    let began = tokio::time::Instant::now();
    switch(&p.a, false).await;
    assert_eq!(news(&mut s).await, json!({"ok":true,"state":"off"}));
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    ended(&mut s).await;
    let looks = p.a.svc.docs().looks();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(p.a.svc.docs().looks(), looks);
    // On again, it can be watched again, and the versions go on.
    switch(&p.a, true).await;
    std::fs::write(&f, "two").unwrap();
    assert_eq!(line(&mut p.ask(WORK, &f).await).await["n"], 2);
}

#[tokio::test]
async fn the_session_s_end_is_told() {
    let p = Pair::start().await;
    let rows = |rows: Value| std::fs::write(p.a.home.join("term.json"), json!({"allow":true,"fake_rows":rows}).to_string()).unwrap();
    rows(json!(["00000000000000aa"]));
    let (f, _) = p.a.hand("term:pty:00000000000000aa", "a.md", b"one").await;
    let mut s = p.ask("term:pty:00000000000000aa", &f).await;
    assert_eq!(line(&mut s).await["state"], "ok");
    rows(json!([]));
    assert_eq!(news(&mut s).await, json!({"ok":true,"state":"ended"}));
    ended(&mut s).await;
}

/// A run that failed is no reason to go on as if all were well: the watch ends without a word, and the phone asks again.
#[tokio::test]
async fn a_crash_ends_the_watch_without_a_word() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", b"one").await;
    let mut s = p.ask(WORK, &f).await;
    assert_eq!(line(&mut s).await["state"], "ok");
    p.a.svc.docs().crash_next();
    ended(&mut s).await;
    wait_item(&p.a, |it| it["status"] == "error").await;
    assert_eq!(p.a.ipc(json!({"cmd":"status"})).await["ok"], true);
}

// ---- the phone's hub ----

use common::devices::fake_device_with;
use rapp_net::line::{err, ok, write_json};
use rapp_net::res_addr;
use std::sync::Mutex;
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SOON: Duration = Duration::from_secs(10);

/// A with the fake terminal and 「实时文档」 on, a phone logged in to it, and a document the phone has open.
struct Open {
    a: Rig,
    key: Key,
    p: Phone,
    f: std::path::PathBuf,
    addr: String,
}

impl Open {
    async fn start() -> Open {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        switch(&a, true).await;
        let mut p = Phone::of(&a, &key).await;
        let (f, addr) = a.hand(WORK, "a.md", b"one").await;
        assert_eq!(p.get(&a.id, &addr).await["fresh"], true);
        Open { a, key, p, f, addr }
    }

    async fn watch(&mut self, fetch: bool) {
        follow(&mut self.p, "r1", &self.a.id, &self.addr, fetch).await;
    }

    async fn event(&mut self, state: &str) -> Value {
        event(&mut self.p, state, SOON).await
    }

    fn copy(&self) -> Vec<u8> {
        std::fs::read(self.p.copy(&self.a.id, &self.f)).unwrap()
    }

    /// How often A was asked for `op` so far.
    fn asked(&self, op: &str) -> usize {
        log_events(&self.a.home).iter().filter(|v| v["ev"] == "request" && v["op"] == op).count()
    }
}

async fn follow(p: &mut Phone, tag: &str, id: &str, addr: &str, fetch: bool) {
    p.hub.send(json!({"cmd":"doc_watch","tag":tag,"on":true,"id":id,"addr":addr,"fetch":fetch})).await;
}

/// The next event of the hub, if one comes within `wait`.
async fn next(p: &mut Phone, wait: Duration) -> Option<Value> {
    let end = tokio::time::Instant::now() + wait;
    loop {
        // `Hub::next` itself gives up after 15 s without one.
        let some = end.min(tokio::time::Instant::now() + SOON);
        match tokio::time::timeout_at(some, p.hub.next()).await {
            Ok(v) => return Some(v),
            Err(_) if tokio::time::Instant::now() >= end => return None,
            Err(_) => {}
        }
    }
}

/// The next `doc` event with `state`; those before it are dropped.
async fn event(p: &mut Phone, state: &str, wait: Duration) -> Value {
    let end = Instant::now() + wait;
    let mut seen = vec![];
    while let Some(v) = next(p, end.saturating_duration_since(Instant::now())).await {
        if v["event"] == "doc" && v["state"] == state {
            return v;
        }
        seen.push(v);
    }
    panic!("no {state}: {seen:?}")
}

/// The next `live` event that says `rev`.
async fn live(p: &mut Phone, rev: &str, wait: Duration) -> Value {
    let end = Instant::now() + wait;
    loop {
        let v = event(p, "live", end.saturating_duration_since(Instant::now())).await;
        if v["rev"] == rev {
            return v;
        }
    }
}

#[tokio::test]
async fn a_change_reaches_the_phone() {
    let mut o = Open::start().await;
    o.watch(false).await;
    let v = o.event("live").await;
    let copy = o.p.copy(&o.a.id, &o.f);
    assert_eq!((&v["tag"], &v["fresh"], &v["git"], &v["n"], &v["path"]), (&json!("r1"), &json!(false), &json!(false), &json!(1), &json!(copy)), "{v}");
    assert_eq!(v["rev"], rev("one"));
    std::fs::write(&o.f, "two").unwrap();
    let v = o.event("live").await;
    assert_eq!((&v["fresh"], &v["n"], &v["rev"]), (&json!(true), &json!(2), &json!(rev("two"))), "{v}");
    assert_eq!(o.copy(), b"two");
    let marks = "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
    std::fs::write(&o.f, marks).unwrap();
    let v = o.event("live").await;
    assert_eq!((&v["git"], &v["fresh"]), (&json!(true), &json!(true)), "{v}");
    std::fs::remove_file(&o.f).unwrap();
    let v = o.event("still").await;
    assert_eq!(v, json!({"event":"doc","tag":"r1","state":"still","why":"gone"}));
    std::fs::write(&o.f, "three").unwrap();
    assert_eq!(live(&mut o.p, &rev("three"), SOON).await["fresh"], true);
}

#[tokio::test]
async fn thirty_changes_end_the_same() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    let (gets, began) = (o.asked("res_get"), Instant::now());
    for i in 1..=30 {
        std::fs::write(&o.f, format!("change {i}\n").repeat(i)).unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    let last = std::fs::read(&o.f).unwrap();
    live(&mut o.p, &rapp_docs::rev(&last), SOON).await;
    assert_eq!(o.copy(), last);
    let (gets, secs) = (o.asked("res_get") - gets, began.elapsed().as_secs() as usize);
    assert!((1..=secs + 2).contains(&gets), "{gets} gets in {secs} s");
}

#[tokio::test]
async fn same_size_and_time_is_still_fetched() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    let time = std::fs::metadata(&o.f).unwrap().modified().unwrap();
    std::fs::write(&o.f, "two").unwrap();
    std::fs::File::options().write(true).open(&o.f).unwrap().set_modified(time).unwrap();
    assert_eq!(live(&mut o.p, &rev("two"), SOON).await["fresh"], true);
    assert_eq!(o.copy(), b"two");
}

/// A phone that reaches `a` through the relay only, and has no link yet.
async fn far_phone(rig: &RelayRig, a: &Rig, hub: impl FnOnce(&Path, &Path) -> Hub) -> Phone {
    let fp = a.ipc(json!({"cmd":"status"})).await["fp"].clone();
    Phone::start_with(&rig.key, &a.id, "127.0.0.1:1", |home, bins| {
        let access = json!({"id": PHONE, "relay": rig.addr, "key": rig.key.to_string()});
        rapp_net::config::write_json(&home.join("service.json"), &access).unwrap();
        let hosts = json!([{"id": a.id, "name": "mini", "password": "", "lan": [], "fp": fp, "route": "relay"}]);
        std::fs::write(home.join("hosts.json"), hosts.to_string()).unwrap();
        hub(home, bins)
    })
}

async fn on_relay(rig: &RelayRig) -> Rig {
    let a = Rig::start_with(bins(), json!({"relay": rig.addr, "key": rig.key.to_string()})).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    switch(&a, true).await;
    a
}

#[tokio::test]
async fn the_first_request_through_the_relay_works() {
    let rig = RelayRig::start().await;
    let a = on_relay(&rig).await;
    let (f, addr) = a.hand(WORK, "a.md", b"one").await;
    let mut p = far_phone(&rig, &a, Hub::start_owning).await;
    assert_eq!(p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await["event"], "logged_in");
    follow(&mut p, "r1", &a.id, &addr, false).await;
    assert_eq!(event(&mut p, "live", SOON).await["fresh"], true, "there was no copy yet");
    std::fs::write(&f, "two").unwrap();
    assert_eq!(live(&mut p, &rev("two"), SOON).await["fresh"], true);
    assert_eq!(std::fs::read(p.copy(&a.id, &f)).unwrap(), b"two");
}

/// What an open document hears must not mark the device as one that asks for its password. The hub's own watches of an online
/// device do that by themselves, so here presence made its only round before the device was in the list.
#[tokio::test]
async fn a_guest_is_told_to_log_in_and_the_device_is_not_marked() {
    let rig = RelayRig::start().await;
    let a = on_relay(&rig).await;
    let (_, addr) = a.hand(WORK, "a.md", b"one").await;
    let fp = a.ipc(json!({"cmd":"status"})).await["fp"].clone();
    for (route, lan) in [("relay", vec![]), ("auto", vec![a_addr(&a.svc).to_string()])] {
        let mut home = std::path::PathBuf::new();
        let mut p = Phone::start_with(&rig.key, &a.id, "127.0.0.1:1", |h, b| {
            home = h.to_path_buf();
            let access = json!({"id": PHONE, "relay": rig.addr, "key": rig.key.to_string()});
            rapp_net::config::write_json(&h.join("service.json"), &access).unwrap();
            std::fs::write(h.join("hosts.json"), "[]").unwrap();
            Hub::start_with_presence(h, b, Duration::from_secs(600))
        });
        tokio::time::sleep(Duration::from_millis(500)).await;
        let hosts = json!([{"id": a.id, "name": "mini", "password": "", "lan": lan, "fp": fp, "route": route}]);
        std::fs::write(home.join("hosts.json"), hosts.to_string()).unwrap();
        assert_eq!(p.call(json!({"cmd":"set_home","dir":home})).await["event"], "home_set");
        for fetch in [false, true] {
            follow(&mut p, "r1", &a.id, &addr, fetch).await;
            // A mark would be told at once.
            let mut told = vec![];
            while let Some(v) = next(&mut p, Duration::from_secs(2)).await {
                assert_ne!(v["event"], "presence", "{route}: {v}");
                told.extend(Some(v).filter(|v| v["event"] == "doc" && v["state"] == "still"));
            }
            assert_eq!(told, [json!({"event":"doc","tag":"r1","state":"still","why":"login"})], "{route}");
        }
        // A request of the person does mark it.
        p.send(json!({"cmd":"res_ls","id":a.id,"term":WORK})).await;
        let end = Instant::now() + SOON;
        while next(&mut p, SOON).await.expect("told")["event"] != "presence" {
            assert!(Instant::now() < end);
        }
    }
}

#[tokio::test]
async fn old_and_off_devices() {
    let key = Key::new_local();
    let (at, _ep) = fake_device(&key, err("unknown op"));
    let mut p = Phone::start(&key, "123456789", &at);
    let addr = res_addr::format("123456789", WORK, "/d/a.md");
    follow(&mut p, "r1", "123456789", &addr, false).await;
    assert_eq!(event(&mut p, "still", SOON).await, json!({"event":"doc","tag":"r1","state":"still","why":"old"}));

    // One from before live documents gives the file all the same.
    let (at, _ep) = fake_device_with(&key, |op, mut s, _| {
        Box::pin(async move {
            if op["op"] == "res_get" {
                let _ = write_json(&mut s, &ok(json!({"size": 3, "mtime": 1_700_000_000_000u64}))).await;
                let _ = s.write_all(b"one").await;
            } else {
                let _ = write_json(&mut s, &err("unknown op")).await;
            }
            let _ = s.shutdown().await;
        })
    });
    let mut p = Phone::start(&key, "123456789", &at);
    follow(&mut p, "r1", "123456789", &addr, true).await;
    let v = event(&mut p, "still", SOON).await;
    assert_eq!((&v["why"], &v["fresh"], &v["path"]), (&json!("old"), &json!(true), &json!(p.copy("123456789", Path::new("/d/a.md")))), "{v}");

    let mut o = Open::start().await;
    switch(&o.a, false).await;
    o.watch(false).await;
    assert_eq!(o.event("still").await, json!({"event":"doc","tag":"r1","state":"still","why":"off"}));
    o.watch(true).await;
    let v = o.event("still").await;
    assert_eq!((&v["why"], &v["fresh"]), (&json!("off"), &json!(false)), "{v}");
    std::fs::write(&o.f, "two").unwrap();
    o.watch(true).await;
    let v = o.event("still").await;
    assert_eq!((&v["why"], &v["fresh"], &v["path"]), (&json!("off"), &json!(true), &json!(o.p.copy(&o.a.id, &o.f))), "{v}");
    assert_eq!(o.copy(), b"two");
    // Switched off while it is followed.
    switch(&o.a, true).await;
    o.watch(false).await;
    o.event("live").await;
    switch(&o.a, false).await;
    assert_eq!(o.event("still").await["why"], "off");
}

/// `Open`, but the phone reaches A through a gate that can be shut.
async fn gated() -> (Open, LanGate) {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    switch(&a, true).await;
    let gate = LanGate::start().await;
    gate.forward_to(a_addr(&a.svc));
    gate.open();
    let mut p = Phone::start(&key, &a.id, &gate.addr());
    assert_eq!(p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await["event"], "logged_in");
    let (f, addr) = a.hand(WORK, "a.md", b"one").await;
    assert_eq!(p.get(&a.id, &addr).await["fresh"], true);
    (Open { a, key, p, f, addr }, gate)
}

#[tokio::test]
async fn a_dead_link_catches_up() {
    let (mut o, gate) = gated().await;
    o.watch(false).await;
    o.event("live").await;
    gate.close();
    for i in 1..=10 {
        std::fs::write(&o.f, format!("offline {i}")).unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    let v = event(&mut o.p, "away", Duration::from_secs(50)).await;
    assert_eq!(v, json!({"event":"doc","tag":"r1","state":"away","why":"offline"}));
    assert_eq!(o.copy(), b"one", "what there was can still be read");
    gate.open();
    assert_eq!(live(&mut o.p, &rev("offline 10"), Duration::from_secs(16)).await["fresh"], true);
    assert_eq!(o.copy(), b"offline 10");
}

#[tokio::test]
async fn a_changed_network_tries_at_once() {
    let (mut o, gate) = gated().await;
    gate.close();
    // The link of the get is still up as far as the hub knows.
    o.p.hub.send(json!({"cmd":"net_changed"})).await;
    std::fs::write(&o.f, "two").unwrap();
    o.watch(false).await;
    event(&mut o.p, "away", SOON).await;
    // Past the fifth try: the next one is 15 s off.
    tokio::time::sleep(Duration::from_secs(19)).await;
    gate.open();
    let began = Instant::now();
    o.p.hub.send(json!({"cmd":"net_changed"})).await;
    assert_eq!(live(&mut o.p, &rev("two"), SOON).await["fresh"], true);
    assert!(began.elapsed() < Duration::from_secs(1), "{:?}", began.elapsed());
}

#[tokio::test]
async fn back_from_the_background_it_asks_again() {
    let hubs: [fn(&Path, &Path) -> Hub; 2] = [Hub::start_quiet_owning, Hub::start_owning];
    for (quiet, hub) in [true, false].into_iter().zip(hubs) {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        switch(&a, true).await;
        let mut p = Phone::start_with(&key, &a.id, &a_addr(&a.svc).to_string(), hub);
        assert_eq!(p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await["event"], "logged_in");
        let (f, addr) = a.hand(WORK, "a.md", b"one").await;
        let mut o = Open { a, key, p, f, addr };
        o.watch(false).await;
        o.event("live").await;
        o.p.hub.send(json!({"cmd":"presence","paused":true})).await;
        // Past the grace: every connection of a quiet hub is closed.
        tokio::time::sleep(Duration::from_millis(2500)).await;
        let asked = (o.asked("doc_watch"), o.asked("res_get"));
        std::fs::write(&o.f, "two").unwrap();
        if quiet {
            assert_eq!(next(&mut o.p, Duration::from_secs(3)).await, None);
            assert_eq!((o.asked("doc_watch"), o.asked("res_get")), asked, "nothing went out");
        } else {
            live(&mut o.p, &rev("two"), SOON).await;
        }
        let began = Instant::now();
        o.p.hub.send(json!({"cmd":"presence","paused":false})).await;
        // The one that is not quiet had it already, and still asks: its connection may be dead without a sign.
        assert_eq!(live(&mut o.p, &rev("two"), SOON).await["fresh"], quiet);
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
        assert_eq!((o.copy(), o.asked("doc_watch")), (b"two".to_vec(), asked.0 + 1));
    }
}

#[tokio::test]
async fn a_failed_watch_keeps_the_session() {
    let key = Key::new_local();
    let conns = Arc::new(Mutex::new(Vec::new()));
    let (at, _ep) = fake_device_with(&key, {
        let conns = conns.clone();
        move |op, mut s, conn| {
            conns.lock().unwrap().push(conn.stable_id());
            Box::pin(async move {
                if op["op"] == "open" {
                    write_json(&mut s, &ok(json!({"token":"t"}))).await.unwrap();
                    let (mut r, mut w) = tokio::io::split(s);
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                } else {
                    // No answer on this stream; the connection is fine.
                    let _ = s.shutdown().await;
                }
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"open","id":"123456789","app":"a","embed":true})).await;
    let mut session = tokio::net::TcpStream::connect(("127.0.0.1", r["port"].as_u64().unwrap() as u16)).await.unwrap();
    follow(&mut p, "r1", "123456789", &res_addr::format("123456789", WORK, "/d/a.md"), false).await;
    let end = Instant::now() + SOON;
    // The open and three tries at the document.
    while conns.lock().unwrap().len() < 4 {
        assert!(Instant::now() < end, "{conns:?}");
        if let Some(v) = next(&mut p, Duration::from_millis(200)).await {
            assert_ne!(v["event"], "closed", "{v}");
        }
    }
    session.write_all(b"ping").await.unwrap();
    session.read_exact(&mut [0; 4]).await.expect("the session goes on");
    let conns = conns.lock().unwrap().clone();
    assert!(conns.iter().all(|c| *c == conns[0]), "one connection: {conns:?}");
}

#[tokio::test]
async fn off_stops_it() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    o.p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    std::fs::write(&o.f, "two").unwrap();
    assert_eq!(next(&mut o.p, Duration::from_secs(2)).await, None);
    // An end right behind a start is one.
    o.watch(false).await;
    o.p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    assert_eq!(next(&mut o.p, Duration::from_secs(2)).await, None);
    // One that makes no sense is said to.
    let r = o.p.call(json!({"cmd":"doc_watch","tag":"r1","on":true,"id":o.a.id,"addr":"nowhere"})).await;
    assert_eq!(r["event"], "error", "{r}");
}

/// Two pages, two tags: the end of one is none of the other's.
#[tokio::test]
async fn each_page_has_its_own() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    follow(&mut o.p, "r2", &o.a.id, &o.addr, false).await;
    assert_eq!(o.event("live").await["tag"], "r2");
    o.p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    std::fs::write(&o.f, "two").unwrap();
    let v = o.event("live").await;
    assert_eq!((&v["tag"], &v["fresh"]), (&json!("r2"), &json!(true)), "{v}");
}

#[tokio::test]
async fn new_pictures_come_along() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    let png = o.a.files.join("p.png");
    std::fs::write(&png, b"\x89PNG").unwrap();
    std::fs::write(&o.f, "![p](p.png)\n").unwrap();
    o.event("live").await;
    assert_eq!(std::fs::read(o.p.copy(&o.a.id, &png)).unwrap(), b"\x89PNG");
}

#[tokio::test]
async fn nothing_names_the_document_in_the_logs() {
    let mut o = Open::start().await;
    let (f, addr) = o.a.hand(WORK, "geheim.md", b"one").await;
    (o.f, o.addr) = (f, addr);
    o.watch(true).await;
    o.event("live").await;
    std::fs::write(&o.f, "two").unwrap();
    live(&mut o.p, &rev("two"), SOON).await;
    std::fs::remove_file(&o.f).unwrap();
    o.event("still").await;
    switch(&o.a, false).await;
    o.watch(false).await;
    o.event("still").await;
    o.a.log_has_no("geheim");
    o.p.log_has_no("geheim");
    let _ = &o.key;
}

// ---- what the review found ----

/// A device whose `res_get` and `doc_watch` are answered by `answer`: the header or first line, and what follows it. A
/// followed document says nothing more. What was asked for is counted.
type Asks = Arc<Mutex<Vec<String>>>;

fn scripted(key: &Key, answer: impl Fn(&str, usize) -> (Duration, Value, Vec<u8>) + Send + Sync + 'static) -> (String, Asks, quinn::Endpoint) {
    let asks = Asks::default();
    let (seen, answer) = (asks.clone(), Arc::new(answer));
    let (at, ep) = fake_device_with(key, move |op, mut s, _| {
        let (seen, answer) = (seen.clone(), answer.clone());
        Box::pin(async move {
            let op = op["op"].as_str().unwrap().to_string();
            let nth = {
                let mut seen = seen.lock().unwrap();
                seen.push(op.clone());
                seen.iter().filter(|o| **o == op).count()
            };
            let (wait, head, rest) = answer(&op, nth);
            tokio::time::sleep(wait).await;
            let _ = write_json(&mut s, &head).await;
            let _ = s.write_all(&rest).await;
            if op == "doc_watch" && head["ok"] == true {
                std::future::pending::<()>().await
            }
            let _ = s.shutdown().await;
        })
    });
    (at, asks, ep)
}

fn is_now(text: &str) -> Value {
    ok(json!({"doc":"d","epoch":"e_1","n":1,"rev":rev(text),"size":text.len(),"at":1,"state":"ok","can":["watch"]}))
}

fn the_file(text: &str) -> (Value, Vec<u8>) {
    (ok(json!({"size": text.len(), "mtime": 1_700_000_000_000u64})), text.into())
}

const SHORT: Duration = Duration::from_millis(50);

/// While the component is down nobody knows whether the copy is the document as it is now.
#[tokio::test]
async fn after_a_crash_nothing_old_is_live() {
    let mut o = Open::start().await;
    o.watch(false).await;
    o.event("live").await;
    o.a.svc.docs().crash_next();
    wait_item(&o.a, |it| it["status"] == "error").await;
    std::fs::write(&o.f, "two").unwrap();
    let mut told = vec![];
    // The next run is 10 s after the failed one, and needs nobody.
    while let Some(v) = next(&mut o.p, Duration::from_secs(40)).await {
        if v["state"] == "live" {
            assert_eq!((&v["rev"], &v["fresh"]), (&json!(rev("two")), &json!(true)), "{v}, after {told:?}");
            break;
        }
        told.push(v["state"].clone());
    }
    assert!(told.contains(&json!("catching")), "the app hears that the copy may be old: {told:?}");
}

#[tokio::test]
async fn a_slow_get_is_told() {
    let key = Key::new_local();
    let (at, _, _ep) = scripted(&key, |op, _| match op {
        "doc_watch" => (SHORT, is_now("one"), vec![]),
        _ => {
            let (head, text) = the_file("one");
            (Duration::from_secs(12), head, text)
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let began = Instant::now();
    follow(&mut p, "r1", "123456789", &res_addr::format("123456789", WORK, "/d/a.md"), false).await;
    let mut told = vec![];
    while told.last() != Some(&json!("live")) {
        let v = next(&mut p, Duration::from_secs(14)).await.expect("told");
        if v["event"] == "doc" {
            let after = [("catching", 1), ("late", 10), ("live", 12)].into_iter().find(|(s, _)| v["state"] == *s).expect("known").1;
            assert!(began.elapsed() >= Duration::from_secs(after), "{v} after {:?}", began.elapsed());
            told.push(v["state"].clone());
        }
    }
    assert_eq!(told, ["catching", "late", "live"]);
}

/// The time in the background is no time that the copy was behind.
#[tokio::test]
async fn a_long_pause_is_not_late() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    switch(&a, true).await;
    let mut p = Phone::start_with(&key, &a.id, &a_addr(&a.svc).to_string(), Hub::start_quiet_owning);
    assert_eq!(p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await["event"], "logged_in");
    let (_, addr) = a.hand(WORK, "a.md", b"one").await;
    follow(&mut p, "r1", &a.id, &addr, false).await;
    event(&mut p, "live", SOON).await;
    p.hub.send(json!({"cmd":"presence","paused":true})).await;
    tokio::time::sleep(Duration::from_secs(11)).await;
    p.hub.send(json!({"cmd":"presence","paused":false})).await;
    loop {
        let v = next(&mut p, SOON).await.expect("told");
        assert_ne!(v["state"], "late", "{v}");
        if v["state"] == "live" {
            return;
        }
    }
}

/// The person taps 「刷新」 while the new text is here already and its picture is waited for: the app was not told of that
/// text, so it must be now.
#[tokio::test]
async fn a_second_start_knows_what_the_app_was_told() {
    let key = Key::new_local();
    let text = "![p](p.png)";
    let (at, asks, _ep) = scripted(&key, move |op, _| match op {
        "doc_watch" => (SHORT, is_now(text), vec![]),
        "res_get" => {
            let (head, text) = the_file(text);
            (SHORT, head, text)
        }
        _ => (Duration::from_secs(60), Value::Null, vec![]),
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let addr = res_addr::format("123456789", WORK, "/d/a.md");
    follow(&mut p, "r1", "123456789", &addr, false).await;
    let end = Instant::now() + SOON;
    while !asks.lock().unwrap().iter().any(|op| op == "res_list") {
        assert!(Instant::now() < end, "the picture is asked for");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    follow(&mut p, "r1", "123456789", &addr, true).await;
    let v = event(&mut p, "live", SOON).await;
    assert_eq!(v["fresh"], true, "{v}");
    // Told now, so the next start has nothing new.
    follow(&mut p, "r1", "123456789", &addr, false).await;
    assert_eq!(event(&mut p, "live", SOON).await["fresh"], false);
}

/// A copy that is never what the device tells of is not got every second for as long as the page is open.
#[tokio::test]
async fn a_copy_that_never_fits_is_got_less_and_less() {
    let key = Key::new_local();
    let (at, asks, _ep) = scripted(&key, |op, _| match op {
        "doc_watch" => (SHORT, is_now("two"), vec![]),
        _ => {
            let (head, text) = the_file("one");
            (SHORT, head, text)
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    follow(&mut p, "r1", "123456789", &res_addr::format("123456789", WORK, "/d/a.md"), false).await;
    while let Some(v) = next(&mut p, Duration::from_secs(9)).await {
        assert_ne!(v["state"], "live", "{v}");
        if v["state"] == "late" {
            break;
        }
    }
    let gets = asks.lock().unwrap().iter().filter(|op| *op == "res_get").count();
    // Got at 0, 1, 3 and 7 s; one that starts anew asks twice.
    assert!((2..=8).contains(&gets), "{gets} gets in 10 s");
}

/// Right after the service there started anew, its terminal worker may not be up yet.
#[tokio::test]
async fn what_passes_is_asked_again() {
    let key = Key::new_local();
    let (at, _, _ep) = scripted(&key, |op, nth| match (op, nth) {
        ("doc_watch", 1) => (SHORT, err("terminal worker unreachable: connection refused"), vec![]),
        ("doc_watch", 2) => (SHORT, err("the terminal worker closed"), vec![]),
        ("doc_watch", 3) => (SHORT, err("too many"), vec![]),
        ("doc_watch", _) => (SHORT, is_now("one"), vec![]),
        _ => {
            let (head, text) = the_file("one");
            (SHORT, head, text)
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    follow(&mut p, "r1", "123456789", &res_addr::format("123456789", WORK, "/d/a.md"), false).await;
    loop {
        let v = next(&mut p, Duration::from_secs(20)).await.expect("told");
        assert_ne!(v["state"], "still", "{v}");
        if v["state"] == "live" {
            return;
        }
    }
}

// ---- the whole way ----

/// Three times: it fails, is seen to have failed, and is switched off and on. The terminal in use notices nothing.
#[tokio::test]
async fn three_crashes_leave_the_terminal_alone() {
    let mut o = Open::start().await;
    let r = o.p.call(json!({"cmd":"open","id":o.a.id,"app":WORK,"embed":true})).await;
    let (port, token) = (r["port"].as_u64().unwrap() as u16, r["token"].as_str().unwrap().to_string());
    let mut session = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    session.write_all(format!("{token}\n").as_bytes()).await.unwrap();
    let hello = tokio::time::timeout(WAIT, read_json(&mut session)).await.unwrap().unwrap();
    assert_eq!(hello["t"], "hello", "{hello}");
    o.watch(false).await;
    o.event("live").await;
    for i in 1..=3 {
        o.a.svc.docs().crash_next();
        wait_item(&o.a, |it| it["status"] == "error").await;
        session.write_all(b"ping\n").await.unwrap();
        let mut echo = [0; 5];
        tokio::time::timeout(WAIT, session.read_exact(&mut echo)).await.expect("the terminal answers").unwrap();
        assert_eq!(&echo, b"ping\n");
        switch(&o.a, false).await;
        switch(&o.a, true).await;
        wait_item(&o.a, |it| it["status"] == "running").await;
        // Whoever asked while it was off was told so, and asks again when the page is opened again.
        o.watch(false).await;
        let text = format!("after crash {i}");
        std::fs::write(&o.f, &text).unwrap();
        live(&mut o.p, &rev(&text), Duration::from_secs(20)).await;
    }
    session.write_all(b"ping\n").await.unwrap();
    tokio::time::timeout(WAIT, session.read_exact(&mut [0; 5])).await.expect("the terminal answers").unwrap();
}

#[tokio::test]
async fn a_full_disk_still_updates() {
    use std::os::unix::fs::PermissionsExt;
    let mut o = Open::start().await;
    let store = o.a.home.join("docs");
    std::fs::create_dir_all(&store).unwrap();
    let mode = |m| std::fs::set_permissions(&store, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    o.watch(false).await;
    o.event("live").await;
    std::fs::write(&o.f, "two").unwrap();
    assert_eq!(live(&mut o.p, &rev("two"), SOON).await["fresh"], true);
    let it = wait_item(&o.a, |it| it["status"] == "degraded").await;
    assert_eq!(it["reason_codes"][0]["code"], "comp_docs_unwritable", "{it}");
    // Once there is room again, versions are kept again.
    mode(0o700);
    std::fs::write(&o.f, "three").unwrap();
    live(&mut o.p, &rev("three"), SOON).await;
    wait_item(&o.a, |it| it["status"] == "running").await;
}

/// From the write to the event that has the app read the copy again: 20 changes, sorted.
async fn delays(o: &mut Open, way: &str) {
    o.watch(false).await;
    o.event("live").await;
    let mut took = vec![];
    for i in 0..20 {
        tokio::time::sleep(Duration::from_millis(1500 + 37 * i)).await;
        let text = format!("change {i}\n").repeat(200);
        std::fs::write(&o.f, &text).unwrap();
        let began = Instant::now();
        live(&mut o.p, &rev(&text), SOON).await;
        took.push(began.elapsed().as_millis());
    }
    println!("{way}: {took:?}");
    took.sort();
    println!("{way}: 19th of 20 {} ms, most {} ms", took[18], took[19]);
}

/// `cargo test -p rapp-testkit --test docs latency_table -- --ignored --nocapture`
#[tokio::test]
#[ignore = "measures"]
async fn latency_table() {
    delays(&mut Open::start().await, "direct").await;
    let rig = RelayRig::start().await;
    let a = on_relay(&rig).await;
    let (f, addr) = a.hand(WORK, "a.md", b"one").await;
    let mut p = far_phone(&rig, &a, Hub::start_owning).await;
    assert_eq!(p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await["event"], "logged_in");
    assert_eq!(p.get(&a.id, &addr).await["fresh"], true);
    let key = rig.key.to_string().parse().unwrap();
    delays(&mut Open { a, key, p, f, addr }, "relay").await;
}

/// The CPU time of this process so far, which runs the service.
fn cpu() -> f64 {
    let ps = std::process::Command::new("ps").args(["-o", "cputime=", "-p", &std::process::id().to_string()]).output().unwrap();
    let text = String::from_utf8(ps.stdout).unwrap();
    text.trim().split(':').fold(0.0, |all, part| all * 60.0 + part.parse::<f64>().unwrap())
}

/// Twenty documents of 20 KB looked at by one device for an hour, one changed every minute, against the same hour with the
/// component off. `RAPP_DOCS_MINUTES`: other than 60.
/// `cargo test -p rapp-testkit --test docs twenty_documents_for_an_hour -- --ignored --nocapture`
#[tokio::test]
#[ignore = "takes two hours"]
async fn twenty_documents_for_an_hour() {
    let minutes: u64 = std::env::var("RAPP_DOCS_MINUTES").map_or(60, |m| m.parse().unwrap());
    let p = Pair::off().await;
    let mut files = vec![];
    for i in 0..20 {
        files.push(p.a.hand(WORK, &format!("{i}.md"), "x".repeat(20_000).as_bytes()).await.0);
    }
    let mut spent = vec![];
    for on in [false, true] {
        let mut watches = vec![];
        if on {
            switch(&p.a, true).await;
            wait_item(&p.a, |it| it["status"] == "running").await;
            for f in &files {
                let mut s = p.ask(WORK, f).await;
                assert_eq!(line(&mut s).await["state"], "ok");
                watches.push(tokio::spawn(async move { while read_json(&mut s).await.is_ok() {} }));
            }
        }
        let was = cpu();
        for m in 0..minutes {
            std::fs::write(&files[m as usize % 20], format!("{on} {m}").repeat(2_000)).unwrap();
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        spent.push(cpu() - was);
        assert!(watches.iter().all(|w| !w.is_finished()), "all were watched to the end");
    }
    let share = (spent[1] - spent[0]) / (minutes as f64 * 60.0) * 100.0;
    println!("{minutes} min each: off {:.2} s, on {:.2} s of CPU time; {share:.2} % more", spent[0], spent[1]);
    assert!(share <= 1.0);
}
