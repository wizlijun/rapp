//! What a phone changes in a document (live documents step 2), all the way: the queue of its app, a real service, and the file.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use rapp_wire::Key;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const DOC: &str = "# Plan\n\nfirst step\n\nsecond step\n\nthird step\n";

struct Desk {
    a: Rig,
    key: Key,
    f: PathBuf,
    addr: String,
}

impl Desk {
    async fn start() -> Desk {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        let (f, addr) = a.hand(WORK, "plan.md", DOC.as_bytes()).await;
        let list = a.ipc(json!({"cmd":"components"})).await;
        let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
        let r = a.ipc(json!({"cmd":"set_component","id":"docs","rev":it["rev"],"on":true,"config":{"write":true}})).await;
        assert_eq!(r["ok"], true, "{r}");
        Desk { a, key, f, addr }
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.f).unwrap()
    }

    async fn rows(&self) -> Vec<Value> {
        self.a.ipc(json!({"cmd":"doc_log","path":self.f})).await["rows"].as_array().unwrap().clone()
    }

    /// The phone's app puts `what`, changed on `base`, into its queue.
    async fn change(&self, p: &mut Phone, base: &str, what: Value) -> String {
        let base = rapp_docs::rev(base.as_bytes());
        let r = p.call(json!({"cmd":"doc_do","id":self.a.id,"addr":self.addr,"base":base,"do":what})).await;
        assert_eq!((&r["event"], &r["ok"]), (&json!("doc_do"), &json!(true)), "{r}");
        r["mid"].as_str().unwrap().to_string()
    }

    async fn read(&self, p: &mut Phone, what: &str) -> Value {
        p.call(json!({"cmd":"doc_read","id":self.a.id,"addr":self.addr,"what":what,"rev":""})).await
    }
}

fn edit(old: &str, new: &str) -> Value {
    json!({"kind":"edit","edit":{"heading":"Plan","old":old,"new":new,"before":"\n","after":"\n"}})
}

/// Until nothing is left in the queue.
async fn all_gone(p: &mut Phone) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let r = p.call(json!({"cmd":"doc_out"})).await;
        if r["items"].as_array().unwrap().is_empty() {
            return;
        }
        assert!(Instant::now() < end, "{r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn it_is_in_the_file() {
    let d = Desk::start().await;
    let mut p = Phone::of(&d.a, &d.key).await;
    let mid = d.change(&mut p, DOC, edit("first step", "1st\n\nand more")).await;
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "1st\n\nand more"));
    let rows = d.rows().await;
    assert_eq!((rows.len(), &rows[0]["how"]), (2, &json!("app")), "{rows:?}");
    // Asked for again: that is known, and nothing is written twice.
    let edit = json!({"heading":"Plan","old":"first step","new":"1st","before":"","after":""});
    let r = d.a.ipc(json!({"cmd":"doc_put","path":d.f,"mid":mid,"base":"","edit":edit})).await;
    assert_eq!((&r["ok"], &r["n"]), (&json!(true), &json!(2)), "{r}");
    let r = d.read(&mut p, "log").await;
    assert_eq!(r["rows"].as_array().unwrap().len(), 2, "{r}");
}

/// Written with no network, one on another and one in another paragraph, while a program writes there.
#[tokio::test]
async fn what_was_written_offline_goes_in_order() {
    let d = Desk::start().await;
    let gate = LanGate::start().await;
    gate.forward_to(a_addr(&d.a.svc));
    gate.open();
    let mut p = Phone::start(&d.key, &d.a.id, &gate.addr());
    let r = p.call(json!({"cmd":"login_host","id":d.a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "logged_in", "{r}");
    gate.close();
    d.change(&mut p, DOC, edit("first step", "1st")).await;
    d.change(&mut p, DOC, edit("1st", "first of all")).await;
    d.change(&mut p, DOC, edit("third step", "3rd")).await;
    std::fs::write(&d.f, DOC.replace("second", "another second")).unwrap();
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(d.text(), DOC.replace("second", "another second"));
    gate.open();
    all_gone(&mut p).await;
    assert_eq!(d.text(), "# Plan\n\nfirst of all\n\nanother second step\n\n3rd\n");
}

/// The way there breaks again and again: every change is made, and once.
#[tokio::test]
async fn a_bad_line_changes_nothing() {
    let d = Desk::start().await;
    let gate = LanGate::start().await;
    gate.forward_to(a_addr(&d.a.svc));
    gate.open();
    let mut p = Phone::start(&d.key, &d.a.id, &gate.addr());
    let r = p.call(json!({"cmd":"login_host","id":d.a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "logged_in", "{r}");
    let mut old = "first step".to_string();
    for i in 1..=12u64 {
        let new = format!("first {i}");
        d.change(&mut p, &d.text(), edit(&old, &new)).await;
        old = new;
        tokio::time::sleep(Duration::from_millis(i * 7 % 40)).await;
        gate.close();
        tokio::time::sleep(Duration::from_millis(100)).await;
        gate.open();
    }
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "first 12"));
    let rows = d.rows().await;
    let texts = rows.iter().filter(|r| r["how"] == "app").count();
    // Those that waited together may have become one.
    assert!((1..=12).contains(&texts) && rows.len() == texts + 1, "{rows:?}");
}

#[tokio::test]
async fn both_changed_it_and_the_person_chooses() {
    let d = Desk::start().await;
    let mut p = Phone::of(&d.a, &d.key).await;
    d.a.ipc(json!({"cmd":"doc_open","path":d.f,"term":WORK})).await;
    while d.rows().await.is_empty() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    std::fs::write(&d.f, DOC.replace("first step", "theirs")).unwrap();
    d.change(&mut p, DOC, edit("first step", "mine")).await;
    let end = Instant::now() + Duration::from_secs(20);
    let c = loop {
        let r = d.read(&mut p, "asks").await;
        if let Some(c) = r["conflicts"].as_array().and_then(|c| c.first()) {
            break c.clone();
        }
        assert!(Instant::now() < end, "{r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!((&c["was"], &c["mine"], &c["now"]), (&json!("first step"), &json!("mine"), &json!("theirs")), "{c}");
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "theirs"));
    d.change(&mut p, "", json!({"kind":"pick","conflict":c["id"],"take":"both"})).await;
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "theirs\n\nmine"));
    assert_eq!(d.read(&mut p, "asks").await["conflicts"], json!([]));
}

#[tokio::test]
async fn overwritten_and_brought_back() {
    let d = Desk::start().await;
    let mut p = Phone::of(&d.a, &d.key).await;
    d.a.ipc(json!({"cmd":"doc_open","path":d.f,"term":WORK})).await;
    let mid = d.change(&mut p, DOC, edit("first step", "mine")).await;
    all_gone(&mut p).await;
    std::fs::write(&d.f, DOC.replace("third", "3rd")).unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let r = d.read(&mut p, "asks").await;
        if r["covered"][0]["mid"] == json!(mid) {
            break;
        }
        assert!(Instant::now() < end, "{r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    d.change(&mut p, "", json!({"kind":"redo","of":mid})).await;
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "mine").replace("third", "3rd"));
    assert_eq!(d.read(&mut p, "asks").await["covered"], json!([]));
    // And the whole of it back to how it was.
    let rev = rapp_docs::rev(DOC.as_bytes());
    d.change(&mut p, "", json!({"kind":"restore","rev":rev})).await;
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC);
    let r = p.call(json!({"cmd":"doc_read","id":d.a.id,"what":"list"})).await;
    assert_eq!((&r["docs"][0]["path"], &r["docs"][0]["rev"]), (&json!(d.f), &json!(rev)), "{r}");
    let r = p.call(json!({"cmd":"doc_read","id":d.a.id,"addr":d.addr,"what":"version","rev":rev})).await;
    assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap_or_else(|| panic!("{r}"))).unwrap(), DOC);
}

/// Twice at the same paragraph with no network, and somebody else at it too: one thing to choose, with what is there now.
#[tokio::test]
async fn twice_offline_and_theirs_is_one_choice() {
    let d = Desk::start().await;
    let gate = LanGate::start().await;
    gate.forward_to(a_addr(&d.a.svc));
    gate.open();
    let mut p = Phone::start(&d.key, &d.a.id, &gate.addr());
    let r = p.call(json!({"cmd":"login_host","id":d.a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "logged_in", "{r}");
    d.a.ipc(json!({"cmd":"doc_open","path":d.f,"term":WORK})).await;
    while d.rows().await.is_empty() {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    gate.close();
    d.change(&mut p, DOC, edit("first step", "1st")).await;
    // By now it was tried.
    tokio::time::sleep(Duration::from_secs(3)).await;
    d.change(&mut p, DOC, edit("1st", "first of all")).await;
    std::fs::write(&d.f, DOC.replace("first step", "theirs")).unwrap();
    gate.open();
    all_gone(&mut p).await;
    let c = d.read(&mut p, "asks").await["conflicts"].clone();
    assert_eq!((c.as_array().unwrap().len(), &c[0]["mine"], &c[0]["now"]), (1, &json!("first of all"), &json!("theirs")), "{c}");
    d.change(&mut p, "", json!({"kind":"pick","conflict":c[0]["id"],"take":"mine"})).await;
    all_gone(&mut p).await;
    assert_eq!(d.text(), DOC.replace("first step", "first of all"));
}

/// A document that was opened for good is there for a phone that has never seen it, also when its terminal has ended or it
/// was opened in none.
#[tokio::test]
async fn an_open_document_comes_without_its_terminal() {
    const TERM: &str = "term:pty:00000000000000aa";
    let d = Desk::start().await;
    let rows = |rows: Value| std::fs::write(d.a.home.join("term.json"), json!({"allow":true,"fake_rows":rows}).to_string()).unwrap();
    rows(json!(["00000000000000aa"]));
    let (f, _) = d.a.hand(TERM, "a.md", b"# A\n\none\n").await;
    let g = d.a.files.join("b.md");
    std::fs::write(&g, "# B\n\none\n").unwrap();
    for (f, term) in [(&f, TERM), (&g, "")] {
        assert_eq!(d.a.ipc(json!({"cmd":"doc_open","path":f,"term":term})).await["ok"], true);
    }
    rows(json!([]));
    let mut p = Phone::of(&d.a, &d.key).await;
    let r = p.call(json!({"cmd":"doc_read","id":d.a.id,"what":"list"})).await;
    let docs = r["docs"].as_array().unwrap().clone();
    assert_eq!(docs.len(), 2, "{r}");
    for (doc, text) in docs.iter().zip(["# A\n\none\n", "# B\n\none\n"]) {
        let addr = doc["addr"].as_str().unwrap();
        let r = p.get(&d.a.id, addr).await;
        assert_eq!(r["event"], "res_get", "{addr} {r}");
        assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap(), text);
        let edit = json!({"kind":"edit","edit":{"heading":"","old":"one","new":"two","before":"","after":""}});
        let r = p.call(json!({"cmd":"doc_do","id":d.a.id,"addr":addr,"base":"","do":edit})).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    all_gone(&mut p).await;
    assert_eq!((std::fs::read_to_string(&f).unwrap().as_str(), std::fs::read_to_string(&g).unwrap().as_str()), ("# A\n\ntwo\n", "# B\n\ntwo\n"));
}
