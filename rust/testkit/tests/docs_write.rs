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
        self.watch_in(WORK, f, v).await
    }

    async fn watch_in(&self, term: &str, f: &Path, v: u64) -> Pipe {
        let mut op = json!({"op":"doc_watch","term":term,"path":f});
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

/// The answer to `doc_get` and what comes behind it.
async fn get(p: &Pair, term: &str, f: &Path, rev: &str) -> (Value, Vec<u8>) {
    let mut s = p.send(json!({"op":"doc_get","term":term,"path":f,"rev":rev})).await;
    let r = line(&mut s).await;
    let mut b = vec![];
    tokio::time::timeout(WAIT, tokio::io::AsyncReadExt::read_to_end(&mut s, &mut b)).await.unwrap().unwrap();
    (r, b)
}

#[tokio::test]
async fn any_version_comes_back_byte_for_byte() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let texts: Vec<Vec<u8>> = (1..=10).map(|i| format!("\u{feff}# {i}\r\n\r\nword {i}\nno end {}", "é".repeat(i * 9000)).into_bytes()).collect();
    let (f, _) = p.a.hand(WORK, "a.md", &texts[0]).await;
    let mut s = p.watch(&f, 2).await;
    assert_eq!(line(&mut s).await["n"], 1);
    for (i, t) in texts.iter().enumerate().skip(1) {
        std::fs::write(&f, t).unwrap();
        assert_eq!(news(&mut s).await["n"], i + 1);
    }
    let log = p.ask(json!({"op":"doc_log","term":WORK,"path":f})).await;
    let rows = log["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[0]["n"], &rows[9]["n"]), (10, &json!(10), &json!(1)), "{log}");
    let mut keys: Vec<&String> = rows[0].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["at", "by", "bytes", "how", "n", "rev"]);
    for (row, t) in rows.iter().rev().zip(&texts) {
        let (r, b) = get(&p, WORK, &f, row["rev"].as_str().unwrap()).await;
        assert_eq!(r, json!({"ok":true,"size":t.len(),"rev":rapp_docs::rev(t)}));
        assert!(b == *t);
    }
    // What it is now.
    let (r, b) = get(&p, WORK, &f, "").await;
    assert!(r["rev"] == rows[0]["rev"] && b == texts[9]);
    // Back to the third, and forth again.
    let restore = |mid: &str, i: usize| json!({"op":"doc_restore","term":WORK,"path":f,"mid":mid,"rev":rapp_docs::rev(&texts[i])});
    for (mid, i, n) in [("m-1", 2, 11), ("m-2", 9, 12)] {
        let r = p.ask(restore(mid, i)).await;
        assert_eq!(r, json!({"ok":true,"n":n,"rev":rapp_docs::rev(&texts[i])}));
        assert!(std::fs::read(&f).unwrap() == texts[i]);
        assert_eq!(p.ask(restore(mid, i)).await, r, "asked again");
    }
    let log = p.a.ipc(json!({"cmd":"doc_log","path":f})).await;
    let rows = log["rows"].as_array().unwrap();
    assert_eq!((rows.len(), &rows[0]["how"], &rows[1]["how"], &rows[2]["how"]), (12, &json!("restore"), &json!("restore"), &json!("external")));
    assert!(rows[0]["by"].is_string());
    // The wrong one of two was chosen: that is taken back the same way.
    let theirs = b"# One\n\ntheirs\n";
    std::fs::write(&f, theirs).unwrap();
    let c = p.ask(put(&f, "m-3", "One", "first", "mine")).await;
    let pick = json!({"op":"doc_pick","term":WORK,"path":f,"mid":"m-4","id":c["conflict"],"take":"mine"});
    assert_eq!(p.ask(pick).await["ok"], true);
    assert!(std::fs::read(&f).unwrap() != theirs);
    let back = json!({"op":"doc_restore","term":WORK,"path":f,"mid":"m-5","rev":rapp_docs::rev(theirs)});
    assert_eq!(p.ask(back).await["ok"], true);
    assert!(std::fs::read(&f).unwrap() == theirs);
}

#[tokio::test]
async fn a_version_that_is_gone() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let none = json!({"ok":false,"error":"no version"});
    for rev in [rapp_docs::rev(b"never"), "../../service.json".into(), "x".into()] {
        assert_eq!(get(&p, WORK, &f, &rev).await, (none.clone(), vec![]), "{rev}");
        let op = json!({"op":"doc_restore","term":WORK,"path":f,"mid":"m-1","rev":rev});
        assert_eq!(p.ask(op.clone()).await, none);
        assert_eq!(p.a.ipc(local(&op)).await, none);
    }
    assert_eq!(std::fs::read_to_string(&f).unwrap(), MD);
}

#[tokio::test]
async fn an_open_document_outlives_its_terminal() {
    const TERM: &str = "term:pty:00000000000000aa";
    let mut p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let rows = |rows: Value| std::fs::write(p.a.home.join("term.json"), json!({"allow":true,"fake_rows":rows}).to_string()).unwrap();
    rows(json!(["00000000000000aa"]));
    let (f, _) = p.a.hand(TERM, "a.md", MD.as_bytes()).await;
    let (g, _) = p.a.hand(TERM, "b.md", MD.as_bytes()).await;
    let r = p.a.ipc(json!({"cmd":"doc_open","path":f,"term":TERM})).await;
    assert_eq!(r["ok"], true, "{r}");
    let (mut new, mut old, mut other) = (p.watch_in(TERM, &f, 2).await, p.watch_in(TERM, &f, 0).await, p.watch_in(TERM, &g, 2).await);
    assert_eq!(line(&mut new).await["more"]["open"], true);
    assert_eq!(line(&mut old).await["ok"], true);
    assert_eq!(line(&mut other).await["more"]["open"], false);
    rows(json!([]));
    assert_eq!(news(&mut old).await, json!({"ok":true,"state":"ended"}));
    assert_eq!(news(&mut other).await, json!({"ok":true,"state":"ended"}));
    std::fs::write(&f, "# One\n\nnew\n").unwrap();
    assert_eq!(news(&mut new).await["n"], 2);
    // And one who comes only now.
    assert_eq!(line(&mut p.watch_in(TERM, &f, 2).await).await["n"], 2);
    assert_eq!(line(&mut p.watch_in(TERM, &f, 0).await).await["error"], "no session");
    assert_eq!(line(&mut p.watch_in(TERM, &g, 2).await).await["error"], "no session");
    assert_eq!(get(&p, TERM, &f, "").await.1, b"# One\n\nnew\n");
    let mut op = put(&f, "m-1", "One", "new", "from the phone");
    op["term"] = json!(TERM);
    assert_eq!(p.ask(op.clone()).await["ok"], true);
    assert_eq!(news(&mut new).await["n"], 3);
    let list = p.ask(json!({"op":"doc_list"})).await;
    let d = &list["docs"][0];
    assert_eq!((list["docs"].as_array().unwrap().len(), &d["path"], &d["term"], &d["n"]), (1, &json!(f), &json!(TERM), &json!(3)), "{list}");
    assert!(d["title"].is_string() && d["at"].is_u64() && d["rev"] == rapp_docs::rev(&std::fs::read(&f).unwrap()), "{list}");
    // It is kept open through an update.
    drop((new, old, other));
    p.a.restart(|_| {}).await;
    assert_eq!(p.a.ipc(json!({"cmd":"doc_list"})).await["docs"][0]["path"], json!(f));
    let mut new = p.watch_in(TERM, &f, 2).await;
    assert_eq!(line(&mut new).await["n"], 3);
    assert_eq!(p.a.ipc(json!({"cmd":"doc_close","path":f})).await["ok"], true);
    assert_eq!(news(&mut new).await["more"]["open"], false);
    assert_eq!(news(&mut new).await, json!({"ok":true,"state":"ended"}));
    assert_eq!(p.ask(op).await["error"], "no session");
    assert_eq!(p.ask(json!({"op":"doc_list"})).await, json!({"ok":true,"docs":[]}));
}

/// A program cannot hand over by this what it cannot hand over otherwise.
#[tokio::test]
async fn what_may_not_be_kept_open() {
    let p = Pair::start().await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let secret = p.a.home.join("service.json");
    assert_eq!(p.a.ipc(json!({"cmd":"doc_open","path":secret,"term":WORK})).await, json!({"ok":false,"error":"denied"}));
    std::fs::write(p.a.files.join("big.md"), vec![b'x'; 2 * 1024 * 1024 + 1]).unwrap();
    std::fs::write(p.a.files.join("p.md"), [0u8, 0xff]).unwrap();
    for (name, why) in [("nope.md", "no file"), ("big.md", "too big"), ("p.md", "not text")] {
        let r = p.a.ipc(json!({"cmd":"doc_open","path":p.a.files.join(name),"term":WORK})).await;
        assert_eq!(r["error"], why, "{name}");
    }
    assert_eq!(p.a.ipc(json!({"cmd":"doc_list"})).await["docs"], json!([]));
    // Only a program on this computer may.
    let r = p.ask(json!({"op":"doc_open","term":WORK,"path":f})).await;
    assert_eq!(r["ok"], false, "{r}");
    p.set(json!({"on":false})).await;
    assert_eq!(p.a.ipc(json!({"cmd":"doc_open","path":f,"term":WORK})).await["error"], "component_off");
}

/// `rapp doc <args>` in the folder of the documents, inside session `term`.
async fn cli(p: &Pair, term: &str, args: &[&str], input: &str) -> (i32, String, String) {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut stdin = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut stdin, input.as_bytes()).unwrap();
    std::io::Seek::rewind(&mut stdin).unwrap();
    let mut c = tokio::process::Command::new(bin);
    c.arg("doc").args(args).current_dir(&p.a.files).env("RAPP_LOCAL", &p.a.home).env("RAPP_TERM", term).stdin(stdin);
    let o = tokio::time::timeout(WAIT, c.output()).await.expect("the program ends in time").unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

#[tokio::test]
async fn a_command_and_a_phone_go_the_same_way() {
    const TERM: &str = "term:pty:00000000000000aa";
    let p = Pair::start().await;
    let rows = json!({"allow":true,"fake_rows":[{"key":"00000000000000aa","fg":"claude","name":"work on it"}]});
    std::fs::write(p.a.home.join("term.json"), rows.to_string()).unwrap();
    let (f, _) = p.a.hand(TERM, "a.md", MD.as_bytes()).await;
    let first = r#"{"old":"first","new":"by the command"}"#;
    let (code, _, err) = cli(&p, TERM, &["edit", "a.md"], first).await;
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("允许在我的设备上批注和修改"), "{err}");
    p.set(json!({"config":{"write":true}})).await;
    let (code, out, err) = cli(&p, TERM, &["edit", "a.md"], first).await;
    assert_eq!((code, out.as_str(), err.as_str()), (0, "改好了，现在是第 2 版\n", ""));
    let mut op = put(&f, "m-1", "One", "second", "by the phone");
    op["term"] = json!(TERM);
    assert_eq!(p.ask(op).await["ok"], true);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# One\n\nby the command\n\nby the phone\n");
    let rows = p.a.ipc(json!({"cmd":"doc_log","path":f})).await["rows"].clone();
    assert_eq!((&rows[1]["how"], &rows[1]["by"], &rows[0]["how"]), (&json!("cli"), &json!("claude"), &json!("app")), "{rows}");
    let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<Vec<_>>();
    assert_eq!((keys(&rows[0]), rows.as_array().unwrap().len()), (keys(&rows[1]), 3));
    // What a person changed, and only that, and once.
    let (_, out, _) = cli(&p, TERM, &["diff", "a.md"], "").await;
    assert!(out.contains("- second\n+ by the phone") && !out.contains("command"), "{out}");
    assert_eq!(cli(&p, TERM, &["diff", "a.md"], "").await.1, "上次看过以后，没有人改过\n");
    // In the way of each other, and back.
    let (code, out, err) = cli(&p, TERM, &["edit", "a.md"], r#"{"old":"second","new":"x"}"#).await;
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    let (code, out, err) = cli(&p, TERM, &["restore", "a.md", "1"], "").await;
    assert_eq!((code, out.as_str(), std::fs::read_to_string(&f).unwrap().as_str()), (0, "退回到第 1 版了，现在是第 4 版\n", MD), "{err}");
    let (_, out, _) = cli(&p, TERM, &["log", "a.md"], "").await;
    assert!(out.lines().count() == 5 && out.contains("claude（退回）") && out.contains("在电脑上改的"), "{out}");
    // Open for the phone.
    assert_eq!(cli(&p, TERM, &["open", "a.md"], "").await.0, 0);
    let (_, out, _) = cli(&p, TERM, &["ls"], "").await;
    assert!(out.contains("a.md") && out.contains("work on it"), "{out}");
    assert_eq!(cli(&p, TERM, &["close", "a.md"], "").await.0, 0);
    assert_eq!(cli(&p, TERM, &["ls"], "").await.1, "没有登记文档\n");
}

/// A note of a phone, read and answered by the commands.
#[tokio::test]
async fn a_note_is_answered_by_a_command() {
    let p = Pair::start().await;
    p.set(json!({"config":{"write":true}})).await;
    let (f, _) = p.a.hand(WORK, "a.md", MD.as_bytes()).await;
    let act = json!({"do":"add","kind":"question","quote":"first","heading":"One","before":"\n\n","after":"\n\nsecond","text":"why?"});
    let r = p.ask(json!({"op":"doc_note","term":WORK,"path":f,"mid":"m-1","act":act})).await;
    assert_eq!(r["ok"], true, "{r}");
    let end = std::time::Instant::now() + WAIT;
    let out = loop {
        let (_, out, err) = cli(&p, WORK, &["notes", "a.md"], "").await;
        if out.contains("批注：why?") && !out.contains("还没写进文件") {
            break out;
        }
        assert!(std::time::Instant::now() < end, "{out}{err}");
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    };
    assert!(out.contains("> first\n") && !out.contains("原文已经变了"), "{out}");
    let at = out.split("--at ").nth(1).unwrap().split('（').next().unwrap().to_string();
    let (code, _, err) = cli(&p, WORK, &["reply", "a.md", "1", "--at", &at, "--by", "claude/1"], "Because.\n").await;
    assert_eq!(code, 0, "{err}");
    let r = p.ask(json!({"op":"doc_notes","term":WORK,"path":f})).await;
    assert_eq!((&r["items"][0]["answer"]["text"], &r["items"][0]["answer"]["by"]), (&json!("Because."), &json!("claude/1")), "{r}");
    let (code, _, err) = cli(&p, WORK, &["reply", "a.md", "1", "--at", &at], "again").await;
    assert_eq!(code, 1, "it is another list by now: {err}");
    let r = p.a.ipc(json!({"cmd":"doc_note","path":f,"mid":"c-1","by":"human:x","act":{"do":"reply","key":r["items"][0]["key"],"text":"x"}})).await;
    assert_eq!(r["error"], "bad_args");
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
