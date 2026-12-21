//! Notes on a live document (live documents step 2, §9), with a real service: a device asks, an agent on that computer reads
//! it there and answers, and the device hears of it.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use rapp_conn::Pipe;
use rapp_net::line::read_json_max;
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DOC: &str = "# Plan\n\n## Steps\n\nFirst the cache, then the database.\n\nWe look at it twice.\n";
const NOTED: &str = "# Plan\n\n## Steps\n\n{==First the cache, then the database==}{>>smaller steps?<<}.\n\nWe look at it twice.\n";

/// A service with a document in a vault, which may be written, and a device that logged in.
struct Desk {
    a: Rig,
    key: Key,
    b: Arc<Identity>,
    f: PathBuf,
}

impl Desk {
    async fn start() -> Desk {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        let (f, _) = a.hand(WORK, "plan.md", DOC.as_bytes()).await;
        std::fs::create_dir(f.with_file_name(".notemd")).unwrap();
        std::fs::write(f.with_file_name(".notemd").join("vault-id"), "x").unwrap();
        let d = Desk { a, key, b: Arc::new(Identity::generate().unwrap()), f };
        d.set(json!({"on": true, "config": {"write": true}})).await;
        d
    }

    async fn set(&self, more: Value) {
        let list = self.a.ipc(json!({"cmd":"components"})).await;
        let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
        let mut cmd = json!({"cmd":"set_component","id":"docs","rev":it["rev"]});
        cmd.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let r = self.a.ipc(cmd).await;
        assert_eq!(r["ok"], true, "{r}");
    }

    async fn send(&self, op: Value) -> Pipe {
        let conn = dial2(a_addr(&self.a.svc), &self.b).await;
        hello_and_send(&conn, &self.b, &self.a.id, Some(&self.key), op).await.unwrap()
    }

    async fn ask(&self, op: &str, more: Value) -> Value {
        line(&mut self.send(self.with("op", op, more)).await).await
    }

    /// What a program on that computer hears.
    async fn local(&self, cmd: &str, more: Value) -> Value {
        self.a.ipc(self.with("cmd", cmd, more)).await
    }

    fn with(&self, name: &str, what: &str, more: Value) -> Value {
        let mut v = json!({name: what, "term": WORK, "path": self.f});
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        v
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.f).unwrap()
    }

    /// The one note there is, once it is as `is` says.
    async fn one(&self, is: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let v = self.ask("doc_notes", json!({})).await;
            let items = v["items"].as_array().unwrap_or_else(|| panic!("{v}"));
            assert!(items.len() < 2, "{v}");
            if let Some(it) = items.first().filter(|i| is(i)) {
                return it.clone();
            }
            assert!(Instant::now() < end, "{v}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn line(s: &mut Pipe) -> Value {
    tokio::time::timeout(Duration::from_secs(30), read_json_max(s, 1 << 20)).await.expect("a line in time").unwrap()
}

/// The `note_rev` of the next line that tells another one than `was`.
async fn other(s: &mut Pipe, was: &Value) -> Value {
    loop {
        let v = line(s).await;
        if v["more"].is_object() && v["more"]["note_rev"] != *was {
            return v["more"]["note_rev"].clone();
        }
    }
}

fn add(text: &str) -> Value {
    json!({"do":"add","kind":"question","quote":"First the cache, then the database","heading":"Steps","before":"\n\n","after":".\n","text":text})
}

fn beside(f: &Path) -> String {
    std::fs::read_to_string(f.with_file_name("plan.note.md")).unwrap_or_default()
}

#[tokio::test]
async fn a_question_and_its_answer() {
    let d = Desk::start().await;
    let mut w = d.send(d.with("op", "doc_watch", json!({"v":2}))).await;
    let first = line(&mut w).await;
    assert_eq!((&first["more"]["write"], &first["more"]["note_rev"]), (&json!(true), &Value::Null), "{first}");
    let r = d.ask("doc_note", json!({"mid":"m-1","act":add("smaller steps?")})).await;
    assert_eq!((&r["ok"], &r["state"]), (&json!(true), &json!("waiting")), "{r}");
    let key = r["key"].clone();
    let it = d.one(|i| i["state"] == "ok").await;
    assert_eq!((d.text().as_str(), &it["key"]), (NOTED, &key));
    // On that computer.
    let v = d.local("doc_notes", json!({})).await;
    assert_eq!((&v["home"], &v["items"][0]["text"], &v["items"][0]["status"]), (&json!("beside"), &json!("smaller steps?"), &json!("open")), "{v}");
    assert_eq!(d.local("doc_note", json!({"mid":"c-0","act":{"do":"close","key":key}})).await["error"], "bad_args");
    // What the device was told last is how it is now.
    let mut known = v["note_rev"].clone();
    while other(&mut w, &Value::Null).await != known {}
    let began = Instant::now();
    let r = d.local("doc_note", json!({"mid":"c-1","by":"claude/1","act":{"do":"reply","key":key,"text":"Yes: three."}})).await;
    assert_eq!((&r["ok"], &r["state"]), (&json!(true), &json!("ok")), "{r}");
    known = other(&mut w, &known).await;
    assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
    let it = d.one(|_| true).await;
    assert_eq!((&it["answer"]["text"], &it["answer"]["by"], &it["status"]), (&json!("Yes: three."), &json!("claude/1"), &json!("answered")), "{it}");
    // Somebody writes into the file beside it, as note.md does.
    let new = beside(&d.f).replace("status:: answered", "status:: adopted");
    std::fs::write(d.f.with_file_name("plan.note.md"), new).unwrap();
    other(&mut w, &known).await;
    assert_eq!(d.one(|_| true).await["status"], "adopted");
    d.a.log_has_no("smaller steps");
    d.a.log_has_no("plan.md");
}

#[tokio::test]
async fn a_mark_that_an_agent_dropped_is_back() {
    let d = Desk::start().await;
    let mut w = d.send(d.with("op", "doc_watch", json!({"v":2}))).await;
    line(&mut w).await;
    d.ask("doc_note", json!({"mid":"m-1","act":add("smaller steps?")})).await;
    d.one(|i| i["state"] == "ok").await;
    std::fs::write(&d.f, DOC.replace("twice", "three times")).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    while d.text() != NOTED.replace("twice", "three times") {
        assert!(Instant::now() < end, "{}", d.text());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// With the hub of the phone's app: saved there, sent, and written here.
#[tokio::test]
async fn from_the_queue_of_a_phone() {
    let d = Desk::start().await;
    let mut p = Phone::of(&d.a, &d.key).await;
    let addr = rapp_net::res_addr::format(&d.a.id, WORK, d.f.to_str().unwrap());
    let r = p.call(json!({"cmd":"doc_do","id":d.a.id,"addr":addr,"base":"","do":{"kind":"note","act":add("smaller steps?")}})).await;
    assert_eq!(r["ok"], true, "{r}");
    d.one(|i| i["state"] == "ok").await;
    assert_eq!(d.text(), NOTED);
    assert_eq!(p.call(json!({"cmd":"doc_out"})).await["items"], json!([]));
    let r = p.call(json!({"cmd":"doc_read","id":d.a.id,"addr":addr,"what":"notes"})).await;
    assert_eq!((&r["event"], &r["home"], &r["items"][0]["text"]), (&json!("doc_read"), &json!("beside"), &json!("smaller steps?")), "{r}");
}

#[tokio::test]
async fn it_goes_on_after_a_restart() {
    let mut d = Desk::start().await;
    let r = d.ask("doc_note", json!({"mid":"m-1","act":add("smaller steps?")})).await;
    assert_eq!(r["state"], "waiting", "{r}");
    let f = d.f.clone();
    d.a.restart(|_| assert_eq!(std::fs::read_to_string(&f).unwrap(), DOC)).await;
    // Nobody asks for it.
    let end = Instant::now() + Duration::from_secs(20);
    while !beside(&d.f).contains("status:: open") {
        assert!(Instant::now() < end, "{}", d.text());
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!((d.text().as_str(), beside(&d.f).matches("smaller steps?").count()), (NOTED, 1));
}

#[tokio::test]
async fn nothing_is_written_while_it_is_off() {
    let d = Desk::start().await;
    d.ask("doc_note", json!({"mid":"m-1","act":add("smaller steps?")})).await;
    d.set(json!({"config": {"write": false}})).await;
    assert_eq!(d.ask("doc_note", json!({"mid":"m-2","act":add("more?")})).await["error"], "write_off");
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!((d.text().as_str(), beside(&d.f).as_str()), (DOC, ""));
    assert_eq!(d.one(|_| true).await["state"], "waiting");
    d.set(json!({"config": {"write": true}})).await;
    d.one(|i| i["state"] == "ok").await;
    assert_eq!(d.text(), NOTED);
}
