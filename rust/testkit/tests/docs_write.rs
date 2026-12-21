//! Live documents, step 2 (spec 2026-12-21-rapp-live-doc-step2-design): what another device and this computer's own
//! programs may ask of a document besides watching it, all with a real service.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use rapp_conn::Pipe;
use rapp_net::line::read_json_max;
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

/// A with the fake terminal, and a device that logged in to it.
struct Pair {
    a: Rig,
    key: Key,
    b: Arc<Identity>,
}

impl Pair {
    /// 「实时文档」 is off.
    async fn off() -> Pair {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        Pair { a, key, b: Arc::new(Identity::generate().unwrap()) }
    }

    /// It is on, and nothing may be written.
    async fn start() -> Pair {
        let p = Pair::off().await;
        p.set(json!({"on":true})).await;
        p
    }

    /// Changes the component: `on`, `config`.
    async fn set(&self, more: Value) -> Value {
        let list = self.a.ipc(json!({"cmd":"components"})).await;
        let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
        let mut cmd = json!({"cmd":"set_component","id":"docs","rev":it["rev"]});
        cmd.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        self.a.ipc(cmd).await
    }

    async fn send(&self, op: Value) -> Pipe {
        let conn = dial2(a_addr(&self.a.svc), &self.b).await;
        hello_and_send(&conn, &self.b, &self.a.id, Some(&self.key), op).await.unwrap()
    }

    /// What the device hears when it asks `op`.
    async fn ask(&self, op: Value) -> Value {
        line(&mut self.send(op).await).await
    }

    async fn watch(&self, f: &Path, v: u64) -> Pipe {
        let mut op = json!({"op":"doc_watch","term":WORK,"path":f});
        if v > 0 {
            op["v"] = json!(v);
        }
        self.send(op).await
    }
}

async fn line(s: &mut Pipe) -> Value {
    tokio::time::timeout(WAIT, read_json_max(s, 1 << 20)).await.expect("a line in time").unwrap()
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

const MD: &str = "# One\n\nfirst\n\nsecond\n";

/// Every request of step 2 about `f`; those that write come last.
fn all(f: &Path) -> ([Value; 5], [Value; 5]) {
    let of = |op: &str, more: Value| {
        let mut v = json!({"op": op, "term": WORK, "path": f});
        v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        v
    };
    let edit = json!({"heading":"One","old":"first","new":"FIRST","before":"","after":""});
    (
        [of("doc_notes", json!({})), of("doc_log", json!({})), of("doc_get", json!({"rev":""})), of("doc_asks", json!({})), json!({"op":"doc_list"})],
        [
            of("doc_put", json!({"mid":"m-1","base":"","edit":edit})),
            of("doc_note", json!({"mid":"m-2","act":{"do":"add","kind":"note","quote":"first","heading":"One","before":"","after":"","text":"n"}})),
            of("doc_pick", json!({"mid":"m-3","id":"c_1","take":"mine"})),
            of("doc_restore", json!({"mid":"m-4","rev":rapp_docs::rev(MD.as_bytes())})),
            of("doc_skip", json!({"mid":"m-5","of":"m-1"})),
        ],
    )
}

/// The same as this computer's own programs ask it.
fn local(op: &Value) -> Value {
    let mut v = op.clone();
    v["cmd"] = v["op"].take();
    v.as_object_mut().unwrap().retain(|k, _| k != "op" && k != "term");
    v
}

fn as_it_is(f: &Path) -> (Vec<u8>, std::time::SystemTime, Vec<std::ffi::OsString>) {
    let mut beside: Vec<_> = std::fs::read_dir(f.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
    beside.sort();
    (std::fs::read(f).unwrap(), std::fs::metadata(f).unwrap().modified().unwrap(), beside)
}

#[tokio::test]
async fn writing_is_off_by_default() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let was = as_it_is(&f);
    let off = json!({"ok":false,"error":"write_off"});
    let (reads, writes) = all(&f);
    for op in &writes {
        assert_eq!(p.ask(op.clone()).await, off, "{op}");
        assert_eq!(p.a.ipc(local(op)).await, off, "{op}");
    }
    for op in &reads {
        assert_ne!(p.ask(op.clone()).await["error"], "write_off", "{op}");
        assert_ne!(p.a.ipc(local(op)).await["error"], "write_off", "{op}");
    }
    assert!(as_it_is(&f) == was);
    p.a.log_has_no("a.md");
}

#[tokio::test]
async fn off_is_off_for_all() {
    let p = Pair::off().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let off = json!({"ok":false,"error":"component_off","component":"docs"});
    let (reads, writes) = all(&f);
    for op in reads.iter().chain(&writes) {
        assert_eq!(p.ask(op.clone()).await, off, "{op}");
        assert_eq!(p.a.ipc(local(op)).await, off, "{op}");
    }
    assert!(!p.a.home.join("docs").exists());
}

#[tokio::test]
async fn a_guest_gets_none_of_them() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let was = as_it_is(&f);
    let guest = Identity::generate().unwrap();
    let (reads, writes) = all(&f);
    for op in reads.iter().chain(&writes) {
        let conn = dial2(a_addr(&p.a.svc), &guest).await;
        let mut s = hello_and_send_guest(&conn, &guest, &p.a.id, &p.key, op.clone()).await.unwrap();
        assert_eq!(line(&mut s).await, json!({"ok":false,"error":"password required"}), "{op}");
        wait_log(&p.a.home, "guest_refused", |v| v["op"] == op["op"]).await;
    }
    assert!(as_it_is(&f) == was);
}

/// What the phone of step 1 hears is what it heard.
#[tokio::test]
async fn an_older_phone_hears_what_it_heard() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let r = line(&mut p.watch(&f, 0).await).await;
    let mut keys: Vec<&String> = r.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["at", "can", "doc", "epoch", "n", "ok", "rev", "size", "state"]);
    assert_eq!(r["can"], json!(["watch"]));
    let r = line(&mut p.watch(&f, 2).await).await;
    assert_eq!(r["can"], json!(["watch"]), "{r}");
    assert_eq!(r["more"], json!({"write":false,"why":"off","open":false,"note_rev":null,"conflicts":0,"covered":0}), "{r}");
}

#[tokio::test]
async fn the_switch_is_a_setting() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let (mut new, mut old) = (p.watch(&f, 2).await, p.watch(&f, 0).await);
    assert_eq!(line(&mut new).await["more"]["write"], false);
    assert_eq!(line(&mut old).await["ok"], true);
    for bad in [json!({"write":1}), json!({"x":true}), json!([true]), json!({"write":true,"x":1})] {
        let r = p.set(json!({"config":bad})).await;
        assert!(r["error"].as_str().is_some_and(|e| e.starts_with("bad config")), "{r}");
    }
    assert_eq!(p.set(json!({"config":{"write":true}})).await["ok"], true);
    let r = news(&mut new).await;
    assert_eq!((&r["ok"], &r["more"]["write"], &r["more"]["why"]), (&json!(true), &json!(true), &Value::Null), "{r}");
    assert!(r.get("state").is_none(), "{r}");
    assert_eq!(p.set(json!({"config":{"write":false}})).await["ok"], true);
    let r = news(&mut new).await;
    assert_eq!((&r["more"]["write"], &r["more"]["why"]), (&json!(false), &json!("off")), "{r}");
    let (_, writes) = all(&f);
    assert_eq!(p.ask(writes[0].clone()).await["error"], "write_off");
    // Both went on through it, and the one of step 1 heard nothing of it.
    std::fs::write(&f, "new").unwrap();
    for s in [&mut new, &mut old] {
        let r = news(s).await;
        assert_eq!((&r["rev"], &r["n"]), (&json!(rapp_docs::rev(b"new")), &json!(2)), "{r}");
    }
    // Off is told as before.
    p.set(json!({"on":false})).await;
    assert_eq!(news(&mut old).await, json!({"ok":true,"state":"off"}));
}

/// Why one document cannot be written while others can.
#[tokio::test]
async fn why_not_is_told_with_the_first_line() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    std::fs::create_dir_all(p.a.files.join("v/.notemd")).unwrap();
    std::fs::create_dir_all(p.a.files.join("v/ssot")).unwrap();
    std::fs::write(p.a.files.join("v/.notemd/vault-id"), "x").unwrap();
    let marks = "<<<<<<< a\nx\n=======\ny\n>>>>>>> b\n";
    for (name, text, why) in [("a.md", MD, json!(null)), ("v/ssot/a.md", MD, json!("vault")), ("v/b.md", MD, json!(null)), ("v/b.note.md", "- x\n", json!("kind")), ("git.md", marks, json!("git"))] {
        let (f, _) = p.a.hand(WORK, name, text.as_bytes()).await;
        let mut s = p.watch(&f, 2).await;
        let r = line(&mut s).await;
        assert_eq!((&r["more"]["write"], &r["more"]["why"]), (&json!(why.is_null()), &why), "{name}: {r}");
        if name == "git.md" {
            std::fs::write(&f, MD).unwrap();
            // In either order.
            let two = [news(&mut s).await, news(&mut s).await];
            assert!(two.iter().any(|l| l["state"] == "ok"), "{two:?}");
            assert!(two.iter().any(|l| l["more"]["write"] == true && l["more"]["why"].is_null()), "{two:?}");
        }
    }
}

/// What a phone sends to change a paragraph.
fn put(f: &Path, mid: &str, heading: &str, old: &str, new: &str) -> Value {
    json!({"op":"doc_put","term":WORK,"path":f,"mid":mid,"base":rapp_docs::rev(&std::fs::read(f).unwrap()),
        "edit":{"heading":heading,"old":old,"new":new,"before":"","after":""}})
}

/// The line of `who` in the document.
fn word(f: &Path, who: &str) -> String {
    let t = std::fs::read_to_string(f).unwrap();
    t.lines().find(|l| l.starts_with(who)).unwrap_or_default().to_string()
}

/// Two programs change their own paragraphs right in the file, as they do, while a person changes a third one.
#[tokio::test(flavor = "multi_thread")]
async fn two_agents_and_a_phone() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let (f, _) = p.a.hand(WORK, "a.md", b"# T\n\none 0\n\n## Two\n\ntwo 0\n\n## Phone\n\nphone 0\n").await;
    // The programs do not write over each other: that is not ours to mend.
    let turn = Arc::new(std::sync::Mutex::new(()));
    let agents: Vec<_> = ["one", "two"]
        .into_iter()
        .map(|who| {
            let (f, turn) = (f.clone(), turn.clone());
            std::thread::spawn(move || {
                for i in 1..=50 {
                    let one = turn.lock().unwrap();
                    let was = word(&f, who);
                    if !was.is_empty() {
                        let text = std::fs::read_to_string(&f).unwrap();
                        std::fs::write(&f, text.replace(&was, &format!("{who} {i}"))).unwrap();
                    }
                    drop(one);
                    std::thread::sleep(std::time::Duration::from_millis(20 + i % 7));
                }
            })
        })
        .collect();
    let mut last = "phone 0".to_string();
    for i in 1..=50 {
        let new = format!("phone {i}");
        let r = p.ask(put(&f, &format!("m-{i}"), "Phone", &last, &new)).await;
        if r["error"] == "conflict" {
            // The person sees both, and wants theirs.
            let pick = json!({"op":"doc_pick","term":WORK,"path":f,"mid":format!("p-{i}"),"id":r["conflict"],"take":"mine"});
            assert_eq!(p.ask(pick).await["ok"], true, "{i}");
        } else {
            assert_eq!(r["ok"], true, "{i}: {r}");
        }
        last = new;
    }
    for a in agents {
        a.join().unwrap();
    }
    // Until the old files were looked at once more.
    tokio::time::sleep(std::time::Duration::from_secs(4)).await;
    assert_eq!((word(&f, "one"), word(&f, "two")), ("one 50".into(), "two 50".into()));
    if word(&f, "phone") != "phone 50" {
        // A program wrote its older copy over it: that is told, and brings it back.
        let asks = p.ask(json!({"op":"doc_asks","term":WORK,"path":f})).await;
        let c = asks["covered"].as_array().unwrap().iter().find(|c| c["new"] == "phone 50").unwrap_or_else(|| panic!("{asks}")).clone();
        let mut again = put(&f, "m-again", "Phone", c["old"].as_str().unwrap(), "phone 50");
        again["redo"] = c["mid"].clone();
        assert_eq!(p.ask(again).await["ok"], true);
        assert_eq!(word(&f, "phone"), "phone 50");
    }
}

/// Neither what is written nor where is in the log of the service.
#[tokio::test]
async fn nothing_names_it_in_the_logs() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let (f, _) = p.a.hand(WORK, "zebra.md", MD.as_bytes()).await;
    let mut s = p.watch(&f, 2).await;
    assert_eq!(line(&mut s).await["more"]["write"], true);
    assert_eq!(p.ask(put(&f, "m-1", "One", "first", "giraffe")).await["ok"], true);
    let r = news(&mut s).await;
    assert_eq!((&r["n"], &r["state"]), (&json!(2), &json!("ok")), "{r}");
    std::fs::write(&f, MD.replace("first", "walrus")).unwrap();
    let r = p.ask(put(&f, "m-2", "One", "giraffe", "lemur")).await;
    assert_eq!(r["error"], "conflict");
    while news(&mut s).await["more"]["conflicts"] != 1 {}
    let pick = json!({"op":"doc_pick","term":WORK,"path":f,"mid":"m-3","id":r["conflict"],"take":"file"});
    assert_eq!(p.ask(pick).await["ok"], true);
    while news(&mut s).await["more"]["conflicts"] != 0 {}
    assert_eq!(p.a.ipc(local(&put(&f, "m-4", "One", "nothing of it", "okapi"))).await["error"], "conflict");
    p.ask(json!({"op":"doc_skip","term":WORK,"path":f,"mid":"m-5","of":"m-1"})).await;
    wait_log(&p.a.home, "request", |v| v["op"] == "doc_skip").await;
    for word in ["zebra", "giraffe", "walrus", "lemur", "okapi", "nothing of it", "first"] {
        p.a.log_has_no(word);
    }
}

/// The phone tries again and again: what it is refused is not in the record of accesses the user sees.
#[tokio::test]
async fn what_is_refused_is_not_in_the_record() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    for op in all(&f).1 {
        p.ask(op.clone()).await;
        let l = wait_log(&p.a.home, "request", |v| v["op"] == op["op"]).await;
        assert_eq!(l["result"], "write_off", "{l}");
    }
    let h = p.a.ipc(json!({"cmd":"history"})).await;
    assert!(!h.to_string().contains("doc_"), "{h}");
}
