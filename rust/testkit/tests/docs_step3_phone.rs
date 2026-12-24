//! Live documents, step 3, all the way (spec 2026-12-24-rapp-live-doc-step3-design, plan Task 15): the hub of an app and
//! its queue, as the app drives it, against real services and real files. A section changed and merged by sentences, and the
//! app told so; one sentence changed on both sides and the four ways to choose; two versions side by side with who changed
//! each part; what was put back by itself, and taken back again; a part held while a command waits; and another computer
//! made the main one while the first is stopped: what waited goes there, and once the first is back it is told, refuses
//! writes, and the person brings over what changed there and switches back.
#![cfg(unix)]

mod common;
use common::res_rig::*;
use common::*;

use rapp_wire::Key;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const DOC: &str = "# Plan\n\n## Steps\n\nFirst the cache. Then the database.\n\nWe look at it twice. Then we go.\n\n## End\n\nAll of them.\n";
const LONG: Duration = Duration::from_secs(40);

async fn on(r: &Rig) {
    let list = r.ipc(json!({"cmd":"components"})).await;
    let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
    let r = r.ipc(json!({"cmd":"set_component","id":"docs","rev":it["rev"],"on":true,"config":{"write":true}})).await;
    assert_eq!(r["ok"], true, "{r}");
}

fn rev(text: &str) -> String {
    rapp_docs::rev(text.as_bytes())
}

fn text(f: &Path) -> String {
    std::fs::read_to_string(f).unwrap()
}

async fn rows(r: &Rig, f: &Path) -> Vec<Value> {
    r.ipc(json!({"cmd":"doc_log","path":f,"v":3})).await["rows"].as_array().cloned().unwrap_or_default()
}

/// Until the newest version of `f` is `text`.
async fn seen(r: &Rig, f: &Path, text: &str) {
    let end = Instant::now() + LONG;
    let want = json!(rev(text));
    while rows(r, f).await.first().map(|r| &r["rev"]) != Some(&want) {
        assert!(Instant::now() < end, "never seen: {:?}", rows(r, f).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Until `f` says `text`.
async fn until_text(f: &Path, text: &str) {
    let end = Instant::now() + LONG;
    while std::fs::read_to_string(f).ok().as_deref() != Some(text) {
        assert!(Instant::now() < end, "never: {:?}", std::fs::read_to_string(f));
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// `rapp doc <args>` as an agent runs it in the fake terminal, with `input` on stdin.
async fn cli(r: &Rig, args: &[&str], input: impl AsRef<[u8]>) -> (i32, String, String) {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut stdin = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut stdin, input.as_ref()).unwrap();
    std::io::Seek::rewind(&mut stdin).unwrap();
    let mut c = tokio::process::Command::new(bin);
    c.arg("doc").args(args).current_dir(&r.files).env("RAPP_LOCAL", &r.home).env("RAPP_TERM", WORK).stdin(stdin);
    let o = tokio::time::timeout(Duration::from_secs(90), c.output()).await.expect("the program ends in time").unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

/// A computer with writing on, a document a terminal handed over and that is kept open, and a phone logged in to it.
struct Desk {
    a: Rig,
    f: PathBuf,
    addr: String,
    p: Phone,
}

impl Desk {
    async fn start() -> Desk {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        on(&a).await;
        let (f, addr) = a.hand(WORK, "plan.md", DOC.as_bytes()).await;
        assert_eq!(a.ipc(json!({"cmd":"doc_open","path":f,"term":WORK})).await["ok"], true);
        seen(&a, &f, DOC).await;
        let p = Phone::of(&a, &key).await;
        Desk { a, f, addr, p }
    }

    /// The phone's app puts `what`, changed on `base`, into its queue.
    async fn change(&mut self, base: &str, what: Value) -> String {
        change(&mut self.p, &self.a.id, &self.addr, base, what).await
    }

    async fn read(&mut self, what: &str) -> Value {
        let (id, addr) = (self.a.id.clone(), self.addr.clone());
        self.p.call(json!({"cmd":"doc_read","id":id,"addr":addr,"what":what,"rev":""})).await
    }
}

async fn change(p: &mut Phone, id: &str, addr: &str, base: &str, what: Value) -> String {
    let base = if base.is_empty() { String::new() } else { rev(base) };
    let r = p.call(json!({"cmd":"doc_do","id":id,"addr":addr,"base":base,"do":what})).await;
    assert_eq!((&r["event"], &r["ok"]), (&json!("doc_do"), &json!(true)), "{r}");
    r["mid"].as_str().unwrap().to_string()
}

fn edit(heading: &str, old: &str, new: &str) -> Value {
    json!({"kind":"edit","edit":{"heading":heading,"old":old,"new":new,"before":"","after":""}})
}

async fn all_gone(p: &mut Phone) {
    let end = Instant::now() + LONG;
    loop {
        let r = p.call(json!({"cmd":"doc_out"})).await;
        if r["items"].as_array().unwrap().is_empty() {
            return;
        }
        assert!(Instant::now() < end, "{r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The next event that is so, within `LONG`.
async fn event(p: &mut Phone, is: impl Fn(&Value) -> bool) -> Value {
    let end = tokio::time::Instant::now() + LONG;
    let mut seen = vec![];
    loop {
        match tokio::time::timeout_at(end, p.hub.next()).await {
            Ok(v) if is(&v) => return v,
            Ok(v) => seen.push(v),
            Err(_) => panic!("never: {seen:?}"),
        }
    }
}

async fn watch(p: &mut Phone, tag: &str, id: &str, addr: &str) {
    p.hub.send(json!({"cmd":"doc_watch","tag":tag,"on":true,"id":id,"addr":addr,"fetch":true,"v":3})).await;
}

/// Until what the phone is asked to settle of the document is so.
async fn asks_until(d: &mut Desk, is: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + LONG;
    loop {
        let r = d.read("asks").await;
        if is(&r) {
            return r;
        }
        assert!(Instant::now() < end, "{r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// A section changed on the phone, made on the version before a program changed another sentence of it: both are in, the
/// app is told that it was put together, and the list of versions says who changed which part (spec §6.2, §6.4, §8).
#[tokio::test]
async fn a_section_is_merged_by_sentences_and_said_so() {
    let mut d = Desk::start().await;
    let (id, addr) = (d.a.id.clone(), d.addr.clone());
    watch(&mut d.p, "r1", &id, &addr).await;
    let m = event(&mut d.p, |v| v["event"] == "doc_more" && v["tag"] == "r1").await;
    assert_eq!(m["more"]["merge"], true, "a computer of step 3: {m}");
    // A program changes the first sentence.
    let theirs = DOC.replace("First the cache.", "First the cache, carefully.");
    std::fs::write(&d.f, &theirs).unwrap();
    seen(&d.a, &d.f, &theirs).await;
    // The person had the section before that, and changes two other sentences of it.
    let old = "## Steps\n\nFirst the cache. Then the database.\n\nWe look at it twice. Then we go.";
    let new = "## Steps\n\nFirst the cache. Then the database, at night.\n\nWe look at it once. Then we go.";
    d.change(DOC, edit("Steps", old, new)).await;
    let m = event(&mut d.p, |v| v["event"] == "doc_more" && v["out"]["merged"] == true).await;
    assert_eq!(m["out"]["waiting"], 0, "{m}");
    all_gone(&mut d.p).await;
    let both = theirs.replace("Then the database.", "Then the database, at night.").replace("twice", "once");
    assert_eq!(text(&d.f), both);
    // The versions, as the phone reads them: who, and what each changed.
    let log = d.read("log").await;
    let rows = log["rows"].as_array().unwrap_or_else(|| panic!("{log}"));
    assert_eq!((&rows[0]["how"], &rows[0]["rev"]), (&json!("app"), &json!(rev(&both))), "{log}");
    assert_eq!(rows[0]["parts"], json!([{"heading": "Steps", "do": "changed"}, {"heading": "Steps", "do": "changed"}]), "what it changed: {log}");
    assert_eq!((&rows[1]["how"], &rows[1]["parts"]), (&json!("external"), &json!([{"heading": "Steps", "do": "changed"}])), "{log}");
    // A command's version says its terminal.
    let (code, out, err) = cli(&d.a, &["put", "plan.md", "--base", &rev(&both), "--by", "codex"], both.replace("All of them.", "All of them, and more.")).await;
    assert_eq!(code, 0, "{out}{err}");
    let log = d.read("log").await;
    let row = &log["rows"][0];
    assert_eq!((&row["how"], &row["by"], &row["parts"]), (&json!("cli"), &json!("codex"), &json!([{"heading": "End", "do": "changed"}])), "{log}");
    assert!(row["term"].is_string(), "which terminal: {row}");
}

/// One sentence changed on both sides: the copy is of that sentence, with its paragraph, and each of the four ways to choose
/// does what it says; the document never has a mark of a conflict in it (spec §10).
#[tokio::test]
async fn one_sentence_both_ways_and_the_four_choices() {
    let mut d = Desk::start().await;
    let theirs = DOC.replace("Then the database.", "Then the two databases.");
    let para = "First the cache. Then the database.";
    let mine = "First the cache. Then the database, at night.";
    let mut now = DOC.to_string();
    for (take, after) in [
        ("mine", DOC.replace("Then the database.", "Then the database, at night.")),
        ("now", theirs.clone()),
        ("both", DOC.replace("Then the database.", "Then the two databases. Then the database, at night.")),
        ("file", theirs.clone()),
    ] {
        // Back to the start each time, as a program would write it.
        if text(&d.f) != DOC {
            std::fs::write(&d.f, DOC).unwrap();
            seen(&d.a, &d.f, DOC).await;
        }
        std::fs::write(&d.f, &theirs).unwrap();
        seen(&d.a, &d.f, &theirs).await;
        d.change(DOC, edit("Steps", para, mine)).await;
        all_gone(&mut d.p).await;
        assert_eq!(text(&d.f), theirs, "{take}: nothing of the clash is written");
        let asks = asks_until(&mut d, |r| r["conflicts"].as_array().is_some_and(|c| !c.is_empty())).await;
        let c = &asks["conflicts"][0];
        assert_eq!((&c["was"], &c["mine"], &c["now"]), (&json!("Then the database."), &json!("Then the database, at night."), &json!("Then the two databases.")), "{take}: {c}");
        assert_eq!(c["para"], json!({"was": para, "mine": mine, "now": "First the cache. Then the two databases."}), "{take}: {c}");
        let id = c["id"].clone();
        d.change("", json!({"kind":"pick","conflict":id,"take":take})).await;
        all_gone(&mut d.p).await;
        assert_eq!(text(&d.f), after, "{take}");
        assert!(!rapp_docs::has_conflict_marks(&text(&d.f)), "{take}");
        let asks = d.read("asks").await;
        assert_eq!(asks["conflicts"], json!([]), "{take}: {asks}");
        now = text(&d.f);
    }
    // "file": mine is a file beside it.
    let copies: Vec<PathBuf> = std::fs::read_dir(d.f.parent().unwrap()).unwrap().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains("冲突")).collect();
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert!(text(&copies[0]).contains("Then the database, at night."), "{}", text(&copies[0]));
    assert_eq!(now, theirs);
}

/// Two versions side by side, as the phone asks for them: what changed, and by whom: the phone, a command in a terminal,
/// a program that wrote the file (spec §9).
#[tokio::test]
async fn two_versions_side_by_side_with_who_changed_each_part() {
    let mut d = Desk::start().await;
    let one = DOC.replace("All of them.", "All of them, and more.");
    d.change(DOC, edit("End", "All of them.", "All of them, and more.")).await;
    all_gone(&mut d.p).await;
    seen(&d.a, &d.f, &one).await;
    let two = one.replace("We look at it twice.", "We look on Mondays.");
    let (code, out, err) = cli(&d.a, &["put", "plan.md", "--base", &rev(&one), "--by", "codex"], &two).await;
    assert_eq!(code, 0, "{out}{err}");
    let three = two.replace("First the cache.", "First the queue.");
    std::fs::write(&d.f, &three).unwrap();
    seen(&d.a, &d.f, &three).await;
    let (id, addr) = (d.a.id.clone(), d.addr.clone());
    let r = d.p.call(json!({"cmd":"doc_read","id":id,"addr":addr,"what":"compare","a":rev(DOC),"b":rev(&three)})).await;
    assert_eq!((&r["event"], &r["sum"]), (&json!("doc_read"), &json!({"changed": 3, "added": 0, "removed": 0})), "{r}");
    let parts = r["parts"].as_array().unwrap();
    let at = |t: &str| parts.iter().position(|p| p["do"] == "changed" && p["b"].as_str().is_some_and(|b| b.contains(t))).unwrap_or_else(|| panic!("{t}: {r}"));
    let (steps, end) = (at("First the queue."), at("All of them, and more."));
    // The paragraph changed twice: the last one says it.
    let first = parts[steps]["b"].as_str().unwrap();
    assert!(first.contains("First the queue.") && first.contains("Then the database."), "{r}");
    let who = |i: usize| r["who"].as_array().unwrap().iter().find(|w| w["part"] == i).cloned().unwrap_or_else(|| panic!("{i}: {r}"));
    assert_eq!(who(steps)["how"], "external", "{r}");
    assert_eq!(who(end)["how"], "app", "{r}");
    let mondays = parts.iter().position(|p| p["b"].as_str().is_some_and(|b| b.contains("Mondays"))).unwrap();
    assert_eq!((&parts[mondays]["do"], &who(mondays)["how"], &who(mondays)["by"]), (&json!("changed"), &json!("cli"), &json!("codex")), "{r}");
    assert!(who(mondays)["term"].is_string(), "{r}");
}

/// What a program wrote over is put back by itself once; the phone hears that it was, and "never mind" takes it back: what
/// the program wrote is there again, and nothing asks for it any more (spec §7).
#[tokio::test]
async fn put_back_by_itself_and_taken_back() {
    let mut d = Desk::start().await;
    let (id, addr) = (d.a.id.clone(), d.addr.clone());
    let mine = DOC.replace("All of them.", "All of them, and more.");
    let mid = d.change(DOC, edit("End", "All of them.", "All of them, and more.")).await;
    all_gone(&mut d.p).await;
    seen(&d.a, &d.f, &mine).await;
    // A program writes what it read before.
    std::fs::write(&d.f, DOC).unwrap();
    until_text(&d.f, &mine).await;
    let asks = asks_until(&mut d, |r| r["redone"].is_array()).await;
    watch(&mut d.p, "r1", &id, &addr).await;
    assert_eq!(asks["covered"], json!([]), "nothing to bring back: {asks}");
    let put = asks["redone"][0].clone();
    assert_eq!((&put["mid"], &put["of"], &put["old"], &put["new"]), (&json!(format!("redo-{mid}")), &json!(mid), &json!("All of them."), &json!("All of them, and more.")), "{asks}");
    let m = event(&mut d.p, |v| v["event"] == "doc_more" && v["tag"] == "r1" && v["more"]["redone"] == 1).await;
    assert_eq!(m["more"]["covered"], 0, "only what was not put back is told as overwritten: {m}");
    d.p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    // "Never mind", as the app does it: what wrote over it goes in again, and the put-back is let be.
    d.change("", edit("End", "All of them, and more.", "All of them.")).await;
    d.change("", json!({"kind":"skip","of":put["mid"]})).await;
    all_gone(&mut d.p).await;
    assert_eq!(text(&d.f), DOC);
    let asks = asks_until(&mut d, |r| r.get("redone").is_none()).await;
    assert_eq!(asks["covered"], json!([]), "{asks}");
    watch(&mut d.p, "r2", &id, &addr).await;
    let m = event(&mut d.p, |v| v["event"] == "doc_more" && v["tag"] == "r2").await;
    assert_eq!((&m["more"]["redone"], &m["more"]["covered"]), (&json!(0), &json!(0)), "{m}");
    // And it is not put back again.
    tokio::time::sleep(Duration::from_secs(7)).await;
    assert_eq!(text(&d.f), DOC);
}

/// A section the phone holds makes a command that changes it wait until the phone lets go (spec §6.3).
#[tokio::test]
async fn a_held_section_makes_the_command_wait() {
    let mut d = Desk::start().await;
    let (id, addr) = (d.a.id.clone(), d.addr.clone());
    watch(&mut d.p, "r1", &id, &addr).await;
    event(&mut d.p, |v| v["event"] == "doc_more" && v["more"]["merge"] == true).await;
    let part = json!({"heading":"End","old":"## End\n\nAll of them."});
    d.p.hub.send(json!({"cmd":"doc_hold","id":id,"addr":addr,"part":part})).await;
    event(&mut d.p, |v| v["event"] == "doc_more" && v["more"]["held"].as_array().is_some_and(|h| !h.is_empty())).await;
    let a = &d.a;
    let mine = DOC.replace("All of them.", "All of them, by the agent.");
    let base = rev(DOC);
    let args = ["put", "plan.md", "--base", &base];
    let put = cli(a, &args, &mine);
    tokio::pin!(put);
    assert!(tokio::time::timeout(Duration::from_secs(2), &mut put).await.is_err(), "it waits");
    assert_eq!(text(&d.f), DOC);
    d.p.hub.send(json!({"cmd":"doc_hold","id":id,"addr":addr,"part":part,"off":true})).await;
    let (code, out, err) = put.await;
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(text(&d.f), mine);
}

/// Two computers with the same vault, and a phone that knows both; the first one behind a gate.
struct Two {
    a: Rig,
    b: Rig,
    gate: LanGate,
    p: Phone,
    f: PathBuf,
    g: PathBuf,
    addr: String,
}

fn vault(r: &Rig, id: &str) {
    std::fs::create_dir_all(r.files.join(".notemd")).unwrap();
    std::fs::write(r.files.join(".notemd/vault-id"), id).unwrap();
}

impl Two {
    async fn start() -> Two {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        on(&a).await;
        on(&b).await;
        vault(&a, "v-two");
        vault(&b, "v-two");
        let (f, addr) = a.hand(WORK, "plan.md", DOC.as_bytes()).await;
        assert_eq!(a.ipc(json!({"cmd":"doc_open","path":f,"term":WORK})).await["ok"], true);
        seen(&a, &f, DOC).await;
        // The same one there, as it was synced before; a terminal there handed it over.
        let (g, _) = b.hand(WORK, "plan.md", DOC.as_bytes()).await;
        let gate = LanGate::start().await;
        gate.forward_to(a_addr(&a.svc));
        gate.open();
        let hosts = json!([{"id": a.id, "name": "mini", "lan": [gate.addr()]}, {"id": b.id, "name": "MacBook Air", "lan": [a_addr(&b.svc).to_string()]}]);
        let mut p = Phone::start_with(&key, &a.id, &gate.addr(), move |home, bins| {
            std::fs::write(home.join("hosts.json"), hosts.to_string()).unwrap();
            Hub::start_owning(home, bins)
        });
        for id in [&a.id, &b.id] {
            let r = p.call(json!({"cmd":"login_host","id":id,"password":PASSWORD})).await;
            assert_eq!(r["event"], "logged_in", "{r}");
        }
        Two { a, b, gate, p, f, g, addr }
    }
}

/// Another computer made the main one while the first is stopped (spec §11, §16 item 9): it is found with how much it
/// differs; what waited on the phone goes there; the first, once back, is told, refuses writes, what changed there meanwhile
/// is brought over, and the document is switched back.
#[tokio::test]
async fn another_computer_is_made_the_main_one_and_back() {
    let mut t = Two::start().await;
    let (a_id, b_id, addr) = (t.a.id.clone(), t.b.id.clone(), t.addr.clone());
    watch(&mut t.p, "r1", &a_id, &addr).await;
    let m = event(&mut t.p, |v| v["event"] == "doc_more" && v["tag"] == "r1").await;
    assert_eq!(m["more"]["home"], json!({"vault":"v-two","rel":"plan.md"}), "{m}");
    t.p.hub.send(json!({"cmd":"doc_watch","tag":"r1","on":false})).await;
    // The first one stops; the phone goes on writing.
    t.a.svc.stop();
    t.gate.close();
    change(&mut t.p, &a_id, &addr, DOC, edit("End", "All of them.", "All of them, and more.")).await;
    change(&mut t.p, &a_id, &addr, DOC, edit("Steps", "We look at it twice. Then we go.", "We look on Mondays. Then we go.")).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    // Which other one has it, and how it differs from what the phone has.
    let r = t.p.call(json!({"cmd":"doc_where","id":a_id,"addr":addr})).await;
    assert_eq!((&r["ok"], &r["unsent"]), (&json!(true), &json!(2)), "{r}");
    let there = r["there"].as_array().unwrap();
    assert_eq!(there.len(), 1, "{r}");
    assert_eq!((&there[0]["id"], &there[0]["path"]), (&json!(b_id), &json!(t.g)), "{r}");
    assert_eq!(there[0]["sum"], json!({"changed": 0, "added": 0, "removed": 0}), "the same text there: {r}");
    assert!(there[0]["parts"].is_array(), "{r}");
    let r = t.p.call(json!({"cmd":"doc_switch","from":{"id":a_id,"addr":addr},"to":{"id":b_id,"path":t.g}})).await;
    assert_eq!((&r["ok"], &r["id"]), (&json!(true), &json!(b_id)), "{r}");
    let new_addr = r["addr"].as_str().unwrap().to_string();
    // What waited goes there, each once.
    all_gone(&mut t.p).await;
    let there_now = DOC.replace("All of them.", "All of them, and more.").replace("We look at it twice.", "We look on Mondays.");
    assert_eq!(text(&t.g), there_now);
    assert_eq!(text(&t.f), DOC, "nothing on the one that was away");
    let from = rows(&t.b, &t.g).await;
    assert_eq!(from.iter().filter(|r| r["how"] == "app").count(), 2, "{from:?}");
    // Its own agent changed it there meanwhile.
    let mine_there = DOC.replace("First the cache.", "First the cache, and the queue.");
    std::fs::write(&t.f, &mine_there).unwrap();
    // The first one is back.
    t.a.svc = Rig::serve(&t.a.root, t.a._dirs[1].path()).await;
    t.gate.forward_to(a_addr(&t.a.svc));
    t.gate.open();
    t.p.hub.send(json!({"cmd":"net_changed"})).await;
    let moved = t.a.home.join("docs/moved.json");
    let end = Instant::now() + LONG;
    while !std::fs::read_to_string(&moved).is_ok_and(|s| s.contains(&b_id)) {
        assert!(Instant::now() < end, "never told");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // It refuses what is written to it now.
    let e = json!({"heading":"End","old":"All of them.","new":"x","before":"","after":""});
    let r = t.a.ipc(json!({"cmd":"doc_put","path":t.f,"mid":"m-late","base":"","edit":e})).await;
    assert_eq!((&r["error"], &r["to"]["device"]), (&json!("moved"), &json!(b_id)), "{r}");
    assert_eq!(text(&t.f), mine_there);
    // What changed there since: brought over, one part.
    let r = t.p.call(json!({"cmd":"doc_behind","id":b_id,"addr":new_addr})).await;
    assert_eq!((&r["ok"], &r["sum"]), (&json!(true), &json!({"changed": 1, "added": 0, "removed": 0})), "{r}");
    let part = r["parts"].as_array().unwrap().iter().find(|p| p["do"] == "changed").unwrap().clone();
    change(&mut t.p, &b_id, &new_addr, "", edit(part["heading"].as_str().unwrap(), part["a"].as_str().unwrap(), part["b"].as_str().unwrap())).await;
    all_gone(&mut t.p).await;
    let both = there_now.replace("First the cache.", "First the cache, and the queue.");
    assert_eq!(text(&t.g), both);
    // And back to the first one, while both can be asked: the one it leaves stops taking writes first.
    let r = t.p.call(json!({"cmd":"doc_switch","from":{"id":b_id,"addr":new_addr},"to":{"id":a_id,"path":""}})).await;
    assert_eq!((&r["ok"], &r["id"]), (&json!(true), &json!(a_id)), "{r}");
    let back_addr = r["addr"].as_str().unwrap().to_string();
    let r = t.b.ipc(json!({"cmd":"doc_put","path":t.g,"mid":"m-late-2","base":"","edit":e})).await;
    assert_eq!((&r["error"], &r["to"]["device"]), (&json!("moved"), &json!(a_id)), "{r}");
    assert!(!std::fs::read_to_string(&moved).unwrap_or_default().contains(&b_id), "kept here again");
    // What the phone writes now goes to the first one.
    change(&mut t.p, &a_id, &back_addr, "", edit("End", "All of them.", "All of them, back home.")).await;
    all_gone(&mut t.p).await;
    assert_eq!(text(&t.f), mine_there.replace("All of them.", "All of them, back home."));
    assert_eq!(text(&t.g), both, "nothing more there");
}
