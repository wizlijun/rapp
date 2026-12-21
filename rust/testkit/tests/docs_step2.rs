//! Live documents, step 2, once its parts are together (spec 2026-12-21-rapp-live-doc-step2-design §15): the queue of a
//! phone's app, a real service, the real `rapp doc`, and the files in a vault of note.md.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use rapp_wire::Key;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const DOC: &str = "# Plan\n\n## Steps\n\nFirst the cache, then the database.\n\nWe look at it twice.\n\nThen all of them.\n";
const LONG: Duration = Duration::from_secs(40);

/// A service with a document in a vault, and a phone that knows it through a gate.
struct Desk {
    a: Rig,
    f: PathBuf,
    addr: String,
    gate: LanGate,
    p: Phone,
}

impl Desk {
    async fn start(config: Value, text: &str) -> Desk {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        std::fs::create_dir(a.files.join(".notemd")).unwrap();
        std::fs::write(a.files.join(".notemd/vault-id"), "x").unwrap();
        let (f, addr) = a.hand(WORK, "plan.md", text.as_bytes()).await;
        let gate = LanGate::start().await;
        gate.forward_to(a_addr(&a.svc));
        gate.open();
        let mut p = Phone::start(&key, &a.id, &gate.addr());
        let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
        assert_eq!(r["event"], "logged_in", "{r}");
        let d = Desk { a, f, addr, gate, p };
        d.set(config).await;
        d
    }

    async fn on() -> Desk {
        Desk::start(json!({"on":true,"config":{"write":true}}), DOC).await
    }

    async fn set(&self, more: Value) {
        let list = self.a.ipc(json!({"cmd":"components"})).await;
        let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
        let mut cmd = json!({"cmd":"set_component","id":"docs","rev":it["rev"]});
        cmd.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let r = self.a.ipc(cmd).await;
        assert_eq!(r["ok"], true, "{r}");
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.f).unwrap()
    }

    fn beside(&self) -> String {
        std::fs::read_to_string(self.f.with_file_name("plan.note.md")).unwrap_or_default()
    }

    /// The person changes something in the app, which says that it is saved.
    async fn change(&mut self, what: Value) -> String {
        let r = self.try_change(what).await;
        assert_eq!((&r["event"], &r["ok"]), (&json!("doc_do"), &json!(true)), "{r}");
        r["mid"].as_str().unwrap().to_string()
    }

    async fn try_change(&mut self, what: Value) -> Value {
        let base = rapp_docs::rev(self.text().as_bytes());
        self.p.call(json!({"cmd":"doc_do","id":self.a.id,"addr":self.addr,"base":base,"do":what})).await
    }

    async fn read(&mut self, what: &str) -> Value {
        self.p.call(json!({"cmd":"doc_read","id":self.a.id,"addr":self.addr,"what":what,"rev":""})).await
    }

    async fn left(&mut self) -> Vec<Value> {
        self.p.call(json!({"cmd":"doc_out"})).await["items"].as_array().unwrap().clone()
    }

    /// Until the phone has nothing more to send.
    async fn sent(&mut self) {
        let end = Instant::now() + LONG;
        loop {
            let items = self.left().await;
            if items.is_empty() {
                return;
            }
            assert!(Instant::now() < end, "{items:?}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// What the phone reads as `what` once it is as `is` says.
    async fn once(&mut self, what: &str, is: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + LONG;
        loop {
            let r = self.read(what).await;
            if is(&r) {
                return r;
            }
            assert!(Instant::now() < end, "{r}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// `rapp doc <args>` as an agent runs it in the session.
    async fn cli(&self, args: &[&str], input: &str) -> (i32, String, String) {
        let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
        let mut stdin = tempfile::tempfile().unwrap();
        std::io::Write::write_all(&mut stdin, input.as_bytes()).unwrap();
        std::io::Seek::rewind(&mut stdin).unwrap();
        let mut c = tokio::process::Command::new(bin);
        c.arg("doc").args(args).current_dir(&self.a.files).env("RAPP_LOCAL", &self.a.home).env("RAPP_TERM", WORK).stdin(stdin);
        let o = tokio::time::timeout(LONG, c.output()).await.expect("the program ends in time").unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
    }
}

fn edit(old: &str, new: &str) -> Value {
    json!({"kind":"edit","edit":{"heading":"Steps","old":old,"new":new,"before":"\n","after":"\n"}})
}

fn note(quote: &str, before: &str, after: &str, text: &str) -> Value {
    json!({"kind":"note","act":{"do":"add","kind":"question","quote":quote,"heading":"Steps","before":before,"after":after,"text":text}})
}

/// Everything a person can do to a document from a phone, one after the other on one document, with a note in it all the
/// while. `RAPP_KEEP_DOCS`: a folder for what the files were at each step, to be read by note.md's own parser.
#[tokio::test]
async fn the_whole_way() {
    let mut d = Desk::on().await;
    let keep = std::env::var_os("RAPP_KEEP_DOCS").map(PathBuf::from);
    let kept = |d: &Desk, step: &str| {
        if let Some(k) = &keep {
            std::fs::create_dir_all(k).unwrap();
            std::fs::write(k.join(format!("{step}.md")), d.text()).unwrap();
            std::fs::write(k.join(format!("{step}.note.md")), d.beside()).unwrap();
        }
    };
    // A note, read and answered by an agent.
    d.change(note("First the cache, then the database", "\n\n", ".\n", "smaller steps?")).await;
    d.once("notes", |r| r["items"][0]["state"] == "ok").await;
    let noted = DOC.replace("First the cache, then the database", "{==First the cache, then the database==}{>>smaller steps?<<}");
    assert_eq!(d.text(), noted);
    kept(&d, "1-note");
    let (_, out, err) = d.cli(&["notes", "plan.md"], "").await;
    assert!(out.contains("批注：smaller steps?"), "{out}{err}");
    let at = out.split("--at ").nth(1).unwrap().split('（').next().unwrap().to_string();
    let (code, _, err) = d.cli(&["reply", "plan.md", "1", "--at", &at, "--by", "claude/1"], "Yes: three.\n").await;
    assert_eq!(code, 0, "{err}");
    let r = d.once("notes", |r| r["items"][0]["answer"]["text"] == "Yes: three.").await;
    assert_eq!((&r["items"][0]["answer"]["by"], &r["items"][0]["status"]), (&json!("claude/1"), &json!("answered")), "{r}");
    kept(&d, "2-answer");
    // The paragraph it is on, written anew: the note stays on its words.
    d.change(edit("First the cache, then the database.", "Slowly: First the cache, then the database. And wait.")).await;
    d.sent().await;
    let text = noted.replace("{==First", "Slowly: {==First").replace("<<}.", "<<}. And wait.");
    assert_eq!(d.text(), text);
    kept(&d, "3-edit");
    // Off the network: two paragraphs and a note wait here, while the agent goes on there.
    d.gate.close();
    d.change(edit("We look at it twice.", "We look at it three times.")).await;
    d.change(note("all of them", "Then ", ".\n", "which?")).await;
    let (code, _, err) = d.cli(&["edit", "plan.md"], r#"{"old":"Then all of them.","new":"In the end all of them, and the rest."}"#).await;
    assert_eq!(code, 0, "{err}");
    assert_eq!(d.left().await.len(), 2);
    d.gate.open();
    d.sent().await;
    d.once("notes", |r| r["items"].as_array().is_some_and(|i| i.len() == 2 && i.iter().all(|i| i["state"] == "ok"))).await;
    let text = text
        .replace("it twice", "it three times")
        .replace("Then all of them.", "In the end {==all of them==}{>>which?<<}, and the rest.");
    assert_eq!(d.text(), text);
    kept(&d, "4-offline");
    // Both change the same one, and the person takes theirs and the other.
    d.gate.close();
    d.change(edit("We look at it three times.", "We never look.")).await;
    let (code, _, err) = d.cli(&["edit", "plan.md"], r#"{"old":"We look at it three times.","new":"We always look."}"#).await;
    assert_eq!(code, 0, "{err}");
    d.gate.open();
    let r = d.once("asks", |r| r["conflicts"].as_array().is_some_and(|c| c.len() == 1)).await;
    let c = &r["conflicts"][0];
    assert_eq!((&c["mine"], &c["now"]), (&json!("We never look."), &json!("We always look.")), "{c}");
    let id = c["id"].clone();
    d.change(json!({"kind":"pick","conflict":id,"take":"both"})).await;
    d.sent().await;
    let text = text.replace("We look at it three times.", "We always look.\n\nWe never look.");
    assert_eq!(d.text(), text);
    kept(&d, "5-both");
    // A program writes what it had read long ago, and the person has their words back.
    let mid = d.change(edit("We never look.", "We look now and then.")).await;
    d.sent().await;
    std::fs::write(&d.f, &text).unwrap();
    d.a.ipc(json!({"cmd":"doc_open","path":d.f,"term":WORK})).await;
    d.once("asks", |r| r["covered"][0]["mid"] == json!(mid)).await;
    d.change(json!({"kind":"redo","of":mid})).await;
    d.sent().await;
    let text = text.replace("We never look.", "We look now and then.");
    assert_eq!(d.text(), text);
    kept(&d, "6-back");
    // The first version, seen and gone back to; and forward again.
    let r = d.read("log").await;
    let (last, first) = (r["rows"][0]["rev"].clone(), r["rows"].as_array().unwrap().last().unwrap()["rev"].clone());
    assert_eq!(first, json!(rapp_docs::rev(DOC.as_bytes())));
    let r = d.p.call(json!({"cmd":"doc_read","id":d.a.id,"addr":d.addr,"what":"version","rev":first})).await;
    assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap()).unwrap(), DOC);
    d.change(json!({"kind":"restore","rev":last})).await;
    d.sent().await;
    assert_eq!(d.text(), text, "that is how it is");
    d.change(json!({"kind":"restore","rev":first})).await;
    d.sent().await;
    // The notes go back on their words once it is quiet; both are still there.
    let end = Instant::now() + LONG;
    let marked = noted.replace("all of them", "{==all of them==}{>>which?<<}");
    while d.text() != marked {
        assert!(Instant::now() < end, "{}", d.text());
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let r = d.once("notes", |r| r["items"].as_array().is_some_and(|i| i.iter().all(|i| i["state"] == "ok"))).await;
    assert_eq!(r["items"].as_array().unwrap().len(), 2, "{r}");
    assert_eq!(r["items"][0]["answer"]["text"], "Yes: three.", "{r}");
    kept(&d, "7-first");
    d.a.log_has_no("smaller steps");
    d.a.log_has_no("plan.md");
}

/// With writing off, and with the component off: whatever a phone, its queue, a program or a command asks, not a byte of the
/// document or of the file with its notes changes; and what the person wrote stays on the phone.
#[tokio::test]
async fn off_means_not_one_byte() {
    for config in [json!({"on":true,"config":{"write":false}}), json!({"on":false})] {
        let mut d = Desk::start(json!({"on":true,"config":{"write":true}}), DOC).await;
        d.change(note("First the cache, then the database", "\n\n", ".\n", "smaller steps?")).await;
        d.once("notes", |r| r["items"][0]["state"] == "ok").await;
        d.set(config.clone()).await;
        let look = |d: &Desk| {
            let mut all: Vec<_> = std::fs::read_dir(&d.a.files)
                .unwrap()
                .map(|e| e.unwrap())
                .filter(|e| e.file_type().unwrap().is_file())
                .map(|e| (e.file_name(), std::fs::read(e.path()).unwrap(), e.metadata().unwrap().modified().unwrap()))
                .collect();
            all.sort();
            all
        };
        let was = look(&d);
        assert_eq!(was.len(), 2);
        let first = json!(rapp_docs::rev(DOC.as_bytes()));
        let e = json!({"heading":"Steps","old":"We look at it twice.","new":"x","before":"","after":""});
        let act = json!({"do":"add","kind":"note","quote":"all of them","heading":"Steps","before":"","after":"","text":"n"});
        for (cmd, more) in [
            ("doc_put", json!({"mid":"m-1","base":"","edit":e})),
            ("doc_note", json!({"mid":"m-2","act":act})),
            ("doc_restore", json!({"mid":"m-3","rev":first})),
            ("doc_pick", json!({"mid":"m-4","id":"c_1","take":"mine"})),
            ("doc_skip", json!({"mid":"m-5","of":"m-1"})),
        ] {
            let mut v = json!({"cmd":cmd,"path":d.f});
            v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            let r = d.a.ipc(v).await;
            assert!(r["error"] == "write_off" || r["error"] == "component_off", "{cmd} {r}");
        }
        for (args, input) in [
            (vec!["edit", "plan.md"], r#"{"old":"We look at it twice.","new":"x"}"#),
            (vec!["restore", "plan.md", "1"], ""),
            (vec!["reply", "plan.md", "1", "--at", "00000000"], "x"),
            (vec!["done", "plan.md", "1", "--at", "00000000"], ""),
        ] {
            let (code, out, err) = d.cli(&args, input).await;
            assert_ne!(code, 0, "{args:?} {out}{err}");
        }
        let mids = [
            d.change(edit("We look at it twice.", "We look.")).await,
            d.change(json!({"kind":"note","act":act})).await,
            d.change(json!({"kind":"restore","rev":first})).await,
        ];
        // Longer than a note waits before it is written.
        tokio::time::sleep(Duration::from_secs(7)).await;
        assert!(look(&d) == was, "{config}");
        let left = d.left().await;
        assert_eq!(left.iter().map(|i| i["mid"].as_str().unwrap()).collect::<Vec<_>>(), mids);
        assert!(left.iter().all(|i| i["state"] == "waiting"), "{left:?}");
    }
}

/// A file that was set to be read only stays the very same, and the phone hears why.
#[tokio::test]
async fn read_only_is_left_alone() {
    let mut d = Desk::on().await;
    let was = std::fs::metadata(&d.f).unwrap().permissions();
    let mut no = was.clone();
    no.set_readonly(true);
    std::fs::set_permissions(&d.f, no).unwrap();
    let id = |f: &Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(f).unwrap());
    let ino = id(&d.f);
    d.change(edit("We look at it twice.", "We look.")).await;
    d.change(note("all of them", "Then ", ".\n", "which?")).await;
    let end = Instant::now() + LONG;
    loop {
        let left = d.left().await;
        if left.iter().filter(|i| i["state"] == "stuck" && i["why"] == "readonly").count() == 2 {
            break;
        }
        assert!(Instant::now() < end, "{left:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let (code, _, err) = d.cli(&["edit", "plan.md"], r#"{"old":"We look at it twice.","new":"x"}"#).await;
    assert!(code == 1 && err.contains("只读"), "{code} {err}");
    assert_eq!((d.text().as_str(), d.beside().as_str(), id(&d.f)), (DOC, "", ino));
    std::fs::set_permissions(&d.f, was).unwrap();
}

// ---- killed while it writes ----

/// Long enough that half of it would show.
fn long(word: &str) -> String {
    format!("# Plan\n\n{word}\n\n{}end\n", "a line that is there to make it long\n\n".repeat(6000))
}

/// Not a test of its own: the service that `killed` starts as another process, to be killed. It writes one version after
/// the other, and tells each that was taken in the file `said`.
#[tokio::test]
#[ignore = "started by killed_in_the_middle"]
async fn a_service_to_be_killed() {
    let Some(at) = std::env::var_os("RAPP_TEST_KILLED").map(PathBuf::from) else { return };
    let home = rapp_net::config::local(&at);
    let svc = Rig::serve(&at, &at.join("bins")).await;
    let list = ipc_once(&svc, &home, json!({"cmd":"components"})).await;
    let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
    if it["on"] != true {
        let r = ipc_once(&svc, &home, json!({"cmd":"set_component","id":"docs","rev":it["rev"],"on":true,"config":{"write":true}})).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let said = at.join("said");
    let mut n = std::fs::read_to_string(&said).unwrap_or_default().lines().count();
    loop {
        n += 1;
        let e = json!({"heading":"Plan","old":format!("w{}", n - 1),"new":format!("w{n}"),"before":"","after":""});
        let r = loop {
            let r = ipc_once(&svc, &home, json!({"cmd":"doc_put","path":at.join("doc/a.md"),"mid":format!("k-{n}"),"base":"","edit":e})).await;
            if r["error"] != "busy" && r["error"] != "not ready" {
                break r;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        assert_eq!(r["ok"], true, "{n}: {r}");
        let mut f = std::fs::File::options().create(true).append(true).open(&said).unwrap();
        std::io::Write::write_all(&mut f, b"x\n").unwrap();
    }
}

fn killed(times: usize) {
    let t = tempfile::tempdir().unwrap();
    let at = std::fs::canonicalize(t.path()).unwrap();
    let home = rapp_net::config::local(&at);
    rapp_net::config::write_json(&home.join("service.json"), &json!({"id":null,"name":"test-a","password":PASSWORD,"port":0,"ipc_port":0})).unwrap();
    let programs = bins();
    std::os::unix::fs::symlink(programs.path(), at.join("bins")).unwrap();
    std::fs::create_dir(at.join("doc")).unwrap();
    let f = at.join("doc/a.md");
    std::fs::write(&f, long("w0")).unwrap();
    let said = || std::fs::read_to_string(at.join("said")).unwrap_or_default().lines().count();
    let mut between = 0;
    for i in 0..times {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_service_to_be_killed", "--ignored", "--nocapture"])
            .env("RAPP_TEST_KILLED", &at)
            .stdout(Stdio::null())
            .stderr(Stdio::from(std::fs::File::create(at.join("stderr")).unwrap()))
            .spawn()
            .unwrap();
        let before = said();
        let end = Instant::now() + LONG;
        while said() == before {
            let over = child.try_wait().unwrap();
            assert!(over.is_none() && Instant::now() < end, "{i} {over:?}: {}", std::fs::read_to_string(at.join("stderr")).unwrap());
            std::thread::sleep(Duration::from_millis(5));
        }
        // Anywhere in the next few.
        std::thread::sleep(Duration::from_micros((i as u64 * 78_919) % 250_000));
        child.kill().unwrap();
        child.wait().unwrap();
        let (n, text) = (said(), std::fs::read_to_string(&f).unwrap());
        let is = [n, n + 1].into_iter().find(|n| text == long(&format!("w{n}")));
        assert!(is.is_some(), "after {i} kills and {n} answers the file is neither version: {} bytes", text.len());
        between += usize::from(is == Some(n + 1));
        let beside: Vec<_> = std::fs::read_dir(at.join("doc")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(beside, ["a.md"], "{i}");
    }
    println!("{times} kills, {} versions; {between} times one was in the file and not answered yet", said());
}

#[test]
fn killed_in_the_middle() {
    killed(20);
}

#[test]
#[ignore = "takes minutes"]
fn killed_two_hundred_times() {
    killed(200);
}

// ---- all at once ----

/// Everything that is in the files under `dir`.
fn all_under(dir: &Path, into: &mut String) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() => all_under(&e.path(), into),
            _ => into.push_str(&String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default())),
        }
    }
}

/// A phone, commands, and a program that writes the file itself, while the network and the service come and go: whatever
/// was said to be saved is on the phone, in the file, in a version or in a copy of a conflict.
async fn rounds(times: u64, seed: u64) {
    const PARAS: u64 = 10;
    let text: String = (0..PARAS).map(|i| format!("para {i} w0.\n\n")).collect();
    let mut d = Desk::start(json!({"on":true,"config":{"write":true}}), &format!("# Plan\n\n## Steps\n\n{text}")).await;
    let mut x = seed | 1;
    let mut dice = |n: u64| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x % n
    };
    let now = |d: &Desk, i: u64| d.text().lines().find(|l| l.starts_with(&format!("para {i} "))).unwrap_or("").to_string();
    // By its `mid`: one that waits may take in the next.
    let mut saved = BTreeMap::new();
    let (mut open, mut starts, mut refused) = (true, 0, 0);
    for n in 1..=times {
        let i = dice(PARAS);
        let (old, new) = (now(&d, i), format!("para {i} w{n}."));
        match dice(20) {
            _ if old.is_empty() => {}
            0..=7 => {
                let r = d.try_change(edit(&old, &new)).await;
                match r["mid"].as_str() {
                    Some(mid) => drop(saved.insert(mid.to_string(), new)),
                    None => refused += 1,
                }
            }
            8..=12 => {
                let mid = format!("cli-{n}");
                let e = json!({"heading":"Steps","old":old,"new":new,"before":"","after":""});
                let r = d.a.ipc(json!({"cmd":"doc_put","path":d.f,"mid":mid,"base":"","edit":e})).await;
                if r["ok"] == true {
                    saved.insert(mid, new);
                }
            }
            13..=16 => {
                let t = d.text();
                tokio::time::sleep(Duration::from_millis(dice(4))).await;
                std::fs::write(&d.f, t.replace(&old, &format!("para {i} by a program {n}."))).unwrap();
            }
            17 | 18 => {
                open = !open;
                if open { d.gate.open() } else { d.gate.close() }
            }
            _ if dice(4) == 0 => {
                starts += 1;
                d.a.restart(|_| ()).await;
                d.gate.forward_to(a_addr(&d.a.svc));
                // The gate keeps a sender's way there, so the phone's app starts again too.
                let Desk { a, f, addr, gate, p } = d;
                let Phone { hub, root, reqs, _dirs } = p;
                let home = hub.home.clone();
                drop(hub);
                let p = Phone { hub: Hub::start_owning(&home, _dirs[1].path()), root, reqs, _dirs };
                d = Desk { a, f, addr, gate, p };
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(dice(15))).await;
    }
    d.gate.open();
    let end = Instant::now() + 5 * LONG;
    while d.left().await.iter().any(|i| i["state"] == "waiting") {
        assert!(Instant::now() < end, "seed {seed}: {:?}", d.left().await);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    let left = serde_json::to_string(&d.left().await).unwrap();
    let mut all = String::new();
    all_under(&d.a.home.join("docs"), &mut all);
    all_under(&d.a.files, &mut all);
    let lost: Vec<_> = saved.iter().filter(|(_, w)| !all.contains(w.as_str()) && !left.contains(w.as_str())).collect();
    assert!(lost.is_empty(), "seed {seed}: {lost:?}");
    let text = d.text();
    assert!((0..PARAS).all(|i| text.contains(&format!("para {i} "))) && !rapp_docs::has_conflict_marks(&text), "seed {seed}: {text}");
    let versions = d.a.ipc(json!({"cmd":"doc_log","path":d.f})).await["rows"][0]["n"].clone();
    println!("seed {seed}: {times} rounds, {} saved, all found; {versions} versions, {starts} restarts, {refused} not taken by the phone", saved.len());
}

#[tokio::test]
async fn two_hundred_rounds() {
    rounds(200, 20261222).await;
}

#[tokio::test]
#[ignore = "takes many minutes"]
async fn ten_thousand_rounds() {
    rounds(10_000, 7).await;
}

// ---- a vault that is committed all the time ----

#[tokio::test]
async fn a_vault_that_commits_every_two_seconds() {
    let mut d = Desk::on().await;
    let git = |dir: &Path, args: &[&str]| {
        let mut c = Command::new("git");
        c.current_dir(dir).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
        let o = c.args(["-c", "user.name=t", "-c", "user.email=t@localhost"]).args(args).output().unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    git(&d.a.files, &["init", "-q"]);
    let (dir, stop) = (d.a.files.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let over = stop.clone();
    let commits = std::thread::spawn(move || {
        let mut n = 0;
        while !over.load(std::sync::atomic::Ordering::Relaxed) {
            git(&dir, &["add", "-A"]);
            git(&dir, &["commit", "-q", "-m", "auto"]);
            n += 1;
            std::thread::sleep(Duration::from_secs(2));
        }
        n
    });
    let (mut look, mut all) = ("We look at it twice.".to_string(), "Then all of them.".to_string());
    d.change(note("First the cache, then the database", "\n\n", ".\n", "smaller steps?")).await;
    for n in 0..30 {
        let new = format!("We look at it {n} times.");
        d.change(edit(&look, &new)).await;
        look = new;
        if n % 5 == 0 {
            let new = format!("Then all {n} of them.");
            let (code, _, err) = d.cli(&["edit", "plan.md"], &json!({"old":all,"new":new}).to_string()).await;
            assert_eq!(code, 0, "{err}");
            all = new;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }
    d.sent().await;
    d.once("notes", |r| r["items"][0]["state"] == "ok").await;
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let n = commits.join().unwrap();
    assert!(n >= 5, "{n}");
    let want = DOC
        .replace("First the cache, then the database", "{==First the cache, then the database==}{>>smaller steps?<<}")
        .replace("We look at it twice.", &look)
        .replace("Then all of them.", &all);
    assert_eq!(d.text(), want);
    let o = Command::new("git").current_dir(&d.a.files).args(["log", "--name-only", "--format="]).output().unwrap();
    let names: std::collections::BTreeSet<_> = String::from_utf8(o.stdout).unwrap().lines().filter(|l| !l.is_empty()).map(String::from).collect();
    assert_eq!(names.into_iter().collect::<Vec<_>>(), [".notemd/vault-id", "plan.md", "plan.note.md"]);
}
