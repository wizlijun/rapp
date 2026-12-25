//! Live documents, step 3, on the computer (spec 2026-12-24-rapp-live-doc-step3-design): a command hands over the whole
//! document, here and on another computer; a part held on a phone is waited for; what a program wrote over is put back by
//! itself; and the computer's side of making another computer the main one. Real services, the real `rapp doc`, real files.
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

const DOC: &str = "# Plan\n\n## Steps\n\nFirst the cache. Then the database.\n\nWe look at it twice. Then we go.\n\n## End\n\nAll of them.\n";
const LONG: Duration = Duration::from_secs(40);

async fn set_docs(r: &Rig, more: Value) {
    let list = r.ipc(json!({"cmd":"components"})).await;
    let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
    let mut cmd = json!({"cmd":"set_component","id":"docs","rev":it["rev"]});
    cmd.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let r = r.ipc(cmd).await;
    assert_eq!(r["ok"], true, "{r}");
}

async fn on(r: &Rig) {
    set_docs(r, json!({"on":true,"config":{"write":true}})).await;
}

/// `rapp doc <args>` as an agent runs it in the session of the fake terminal, with `input` on stdin.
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

/// The `rev` of the last line of what `get` wrote to stderr: `rev <rev> n <n>`.
fn rev_of(err: &str) -> (String, u64) {
    let last = err.trim_end().lines().last().unwrap_or_default();
    let w: Vec<&str> = last.split(' ').collect();
    assert!(w.len() == 4 && w[0] == "rev" && w[2] == "n", "{err}");
    (w[1].to_string(), w[3].parse().unwrap())
}

async fn rows(r: &Rig, f: &Path) -> Vec<Value> {
    r.ipc(json!({"cmd":"doc_log","path":f,"v":3})).await["rows"].as_array().cloned().unwrap_or_default()
}

/// Until the newest version of `f` is `text`.
async fn seen(r: &Rig, f: &Path, text: &str) {
    let end = Instant::now() + LONG;
    let want = json!(rapp_docs::rev(text.as_bytes()));
    while rows(r, f).await.first().map(|r| &r["rev"]) != Some(&want) {
        assert!(Instant::now() < end, "never seen: {:?}", rows(r, f).await);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn text(f: &Path) -> String {
    std::fs::read_to_string(f).unwrap()
}

/// A vault whose id is `id` in the scratch folder of `r`, and `plan.md` in it.
fn vault(r: &Rig, id: &str, body: &str) -> PathBuf {
    std::fs::create_dir_all(r.files.join(".notemd")).unwrap();
    std::fs::write(r.files.join(".notemd/vault-id"), id).unwrap();
    PathBuf::from(r.file("plan.md", body))
}

/// `rapp doc get`, `put` on this computer: merged, clashed, made on a version that is not kept, `--exact`, the same, with
/// writing off; and `diff --from`, `log` with who and where (spec §16 items 2, 3, 6, 7).
#[tokio::test]
async fn a_command_hands_over_the_whole_document() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let (code, out, err) = cli(&a, &["get", "plan.md"], "").await;
    assert_eq!((code, out.as_str()), (0, DOC), "{err}");
    let (base, n) = rev_of(&err);
    assert_eq!((base.as_str(), n), (rapp_docs::rev(DOC.as_bytes()).as_str(), 1));
    // Somebody changes another sentence of the same paragraph meanwhile.
    let theirs = DOC.replace("Then the database.", "Then the two databases.");
    std::fs::write(&f, &theirs).unwrap();
    seen(&a, &f, &theirs).await;
    let mine = DOC.replace("First the cache.", "First the cache, for a day.");
    let (code, out, err) = cli(&a, &["put", "plan.md", "--base", &base, "--by", "claude/1"], &mine).await;
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("和别人的改动合在一起了"), "{out}");
    let merged = theirs.replace("First the cache.", "First the cache, for a day.");
    assert_eq!(text(&f), merged);
    let row = rows(&a, &f).await[0].clone();
    assert_eq!((&row["how"], &row["by"]), (&json!("cli"), &json!("claude/1")), "{row}");
    assert_eq!(row["parts"], json!([{"heading": "Steps", "do": "changed"}]), "{row}");
    // Two agents at the same sentence: the later one hears of the other's words, and writes nothing.
    let (_, _, err) = cli(&a, &["get", "plan.md", "--plain"], "").await;
    let (now, _) = rev_of(&err);
    let first = merged.replace("We look at it twice.", "We look three times.");
    assert_eq!(cli(&a, &["put", "plan.md", "--base", &now], &first).await.0, 0);
    let second = merged.replace("We look at it twice.", "We never look.");
    let (code, out, err) = cli(&a, &["put", "plan.md", "--base", &now], &second).await;
    assert_eq!(code, 2, "{out}{err}");
    assert!(err.contains("现在：We look three times.") && err.contains("你的：We never look."), "{err}");
    assert_eq!(text(&f), first);
    let (code, out, _) = cli(&a, &["put", "plan.md", "--base", &now, "--json"], &second).await;
    let v: Value = serde_json::from_str(out.trim()).unwrap();
    assert_eq!((code, &v["error"], &v["clashes"][0]["now"]), (2, &json!("conflict"), &json!("We look three times.")), "{v}");
    // A version nobody kept, `--exact` on an old one, the same again.
    let (code, _, err) = cli(&a, &["put", "plan.md", "--base", &"0".repeat(64)], &first).await;
    assert!(code == 1 && err.contains("rapp doc get"), "{code} {err}");
    let (code, _, err) = cli(&a, &["put", "plan.md", "--base", &base, "--exact"], &mine).await;
    assert!(code == 1 && err.contains("--exact"), "{code} {err}");
    let (_, _, err) = cli(&a, &["get", "plan.md"], "").await;
    let (last, _) = rev_of(&err);
    let (code, out, _) = cli(&a, &["put", "plan.md", "--base", &last], &first).await;
    assert!(code == 0 && out.contains("没有要改的"), "{code} {out}");
    // Two versions compared, and the list with who changed what.
    let (code, out, err) = cli(&a, &["diff", "plan.md", "--from", "1"], "").await;
    assert!(code == 0 && out.contains("- First the cache.") && out.contains("+ First the cache, for a day."), "{out}{err}");
    let (code, out, _) = cli(&a, &["log", "plan.md"], "").await;
    assert!(code == 0 && out.contains("改了哪里") && out.contains("claude/1") && out.contains("「Steps」"), "{out}");
    // Writing off: not a byte, not even of the pieces.
    set_docs(&a, json!({"config":{"write":false}})).await;
    let was = std::fs::read(&f).unwrap();
    let (code, _, err) = cli(&a, &["put", "plan.md", "--base", &last], &first.replace("All of them.", "None.")).await;
    assert!(code != 0 && err.contains("只能看"), "{code} {err}");
    assert_eq!(std::fs::read(&f).unwrap(), was);
    let up = a.home.join("docs/up");
    assert!(std::fs::read_dir(&up).map_or(true, |d| d.count() == 0), "{up:?}");
}

/// Two computers that know each other: `b` knows `a` as `mini`. The key, for a device the test plays.
async fn two() -> (Rig, Rig, Key) {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    (a, b, key)
}

/// `--on` another computer: the same document of the same vault there, `ls`, `get`, `put`, a clash, one that is not
/// kept open there, a device nobody knows, and one that never logged in (spec §5.4, §16 item 2).
#[tokio::test]
async fn on_another_computer() {
    let (a, b, _key) = two().await;
    on(&a).await;
    let f = vault(&a, "v-on", DOC);
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    // B has the same vault, somewhere else, and an older copy of it.
    let mine_there = vault(&b, "v-on", "# Plan\n");
    let (code, out, err) = cli(&b, &["ls", "--on", "mini"], "").await;
    assert!(code == 0 && out.contains(&*f.to_string_lossy()), "{out}{err}");
    let (code, out, err) = cli(&b, &["get", "plan.md", "--on", "mini"], "").await;
    assert_eq!((code, out.as_str()), (0, DOC), "{err}");
    let (base, n) = rev_of(&err);
    assert_eq!(n, 1);
    assert_eq!(text(&mine_there), "# Plan\n", "nothing is written here");
    let mine = DOC.replace("All of them.", "All of them, and more.");
    let (code, out, err) = cli(&b, &["put", "plan.md", "--on", "mini", "--base", &base, "--by", "codex"], &mine).await;
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(text(&f), mine);
    let row = rows(&a, &f).await[0].clone();
    assert_eq!((&row["how"], &row["by"]), (&json!("cli"), &json!("codex")), "{row}");
    assert!(row["from"].as_str().is_some_and(|s| !s.is_empty()), "who it came from: {row}");
    // A clash there.
    let theirs = mine.replace("We look at it twice.", "We look on Mondays.");
    std::fs::write(&f, &theirs).unwrap();
    seen(&a, &f, &theirs).await;
    let (code, _, err) = cli(&b, &["put", "plan.md", "--on", "mini", "--base", &base], &DOC.replace("We look at it twice.", "We look on Fridays.")).await;
    assert!(code == 2 && err.contains("We look on Mondays."), "{code} {err}");
    assert_eq!(text(&f), theirs);
    // Not kept open there, in the same vault: it may be read, as a phone compares it before a switch (§11.3), not written.
    let other = a.file("other.md", "# Other\n");
    let (code, out, err) = cli(&b, &["get", &other, "--on", "mini"], "").await;
    assert_eq!((code, out.as_str()), (0, "# Other\n"), "{err}");
    // Not in a vault or a repository it knows: not even read.
    let loose = tempfile::tempdir().unwrap();
    let loose_file = std::fs::canonicalize(loose.path()).unwrap().join("loose.md");
    std::fs::write(&loose_file, "# Loose\n").unwrap();
    let (code, _, err) = cli(&b, &["get", loose_file.to_str().unwrap(), "--on", "mini"], "").await;
    assert!(code == 1 && err.contains("rapp doc open"), "{code} {err}");
    let (code, _, err) = cli(&b, &["put", &other, "--on", "mini", "--base", &rapp_docs::rev(b"# Other\n")], "# Other, mine\n").await;
    assert!(code == 1 && err.contains("rapp doc open"), "{code} {err}");
    assert_eq!(text(Path::new(&other)), "# Other\n");
    let (code, _, err) = cli(&b, &["get", "plan.md", "--on", "nobody"], "").await;
    assert!(code == 4 && err.contains("nobody"), "{code} {err}");
    // A computer that never logged in there gets nothing.
    let c = Rig::start_with(bins(), json!({"key": Key::new_local().to_string()})).await;
    c.lists(&a.id, &[a_addr(&a.svc).to_string()]);
    let (code, out, err) = cli(&c, &["ls", "--on", "mini"], "").await;
    assert!(code != 0 && !out.contains("plan.md"), "{code} {out}{err}");
}

/// A command waits while a person changes that part on a phone, and goes on once they let go; a change of another part
/// does not wait (spec §6.3, §16 item 4).
#[tokio::test]
async fn a_part_held_on_a_phone_is_waited_for() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let hold = |off: bool| json!({"cmd":"doc_hold","path":f,"by":"iPhone 7","part":{"heading":"Steps","old":"We look at it twice. Then we go."},"off":off});
    assert_eq!(a.ipc(hold(false)).await["ok"], true);
    let base = rapp_docs::rev(DOC.as_bytes());
    // Another part: at once.
    let t = Instant::now();
    let other = DOC.replace("All of them.", "All.");
    let (code, _, err) = cli(&a, &["put", "plan.md", "--base", &base], &other).await;
    assert!(code == 0 && t.elapsed() < Duration::from_secs(3) && !err.contains("等了"), "{code} {err} {:?}", t.elapsed());
    // That part: until it is let go.
    let let_go = async {
        tokio::time::sleep(Duration::from_secs(3)).await;
        a.ipc(hold(true)).await
    };
    let t = Instant::now();
    let change = DOC.replace("We look at it twice.", "We look once.");
    let args = ["put", "plan.md", "--base", &base];
    let ((code, _, err), gone) = tokio::join!(cli(&a, &args, &change), let_go);
    assert_eq!(gone["ok"], true);
    assert!(code == 0 && t.elapsed() >= Duration::from_millis(2500) && err.contains("等了"), "{code} {err} {:?}", t.elapsed());
    assert_eq!(text(&f), other.replace("We look at it twice.", "We look once."));
}

/// Nothing, or what is not text, on stdin is not a document: not a byte is written.
#[tokio::test]
async fn what_is_handed_over_must_be_text() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let base = rapp_docs::rev(DOC.as_bytes());
    for input in [&b""[..], b"# Plan\n\xff\xfe\n"] {
        let (code, out, err) = cli(&a, &["put", "plan.md", "--base", &base], input).await;
        assert!(code != 0 && code != 2, "{code} {out}{err}");
        assert_eq!(text(&f), DOC);
    }
}

/// Held the whole 30 seconds: the command waits all of it, and then writes (spec §6.3).
#[tokio::test]
async fn held_all_along_the_command_still_writes() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let hold = json!({"cmd":"doc_hold","path":f,"by":"iPhone 7","part":{"heading":"End","old":"All of them."},"off":false});
    assert_eq!(a.ipc(hold).await["ok"], true);
    let change = DOC.replace("All of them.", "All.");
    let (code, out, err) = cli(&a, &["put", "plan.md", "--base", &rapp_docs::rev(DOC.as_bytes())], &change).await;
    assert!(code == 0 && err.contains("等了"), "{code} {out}{err}");
    assert_eq!(text(&f), change);
}

/// What another computer may ask for a command there: only to read and to put a document, never as a person (spec §5.4).
#[tokio::test]
async fn another_computer_asks_only_what_a_command_may() {
    let (a, b, key) = two().await;
    on(&a).await;
    let f = vault(&a, "v-by", DOC);
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let d = Device { a_addr: a_addr(&a.svc), a_id: a.id.clone(), key, me: Arc::new(Identity::generate().unwrap()) };
    let note = json!({"op":"doc_note","term":"","path":f,"mid":"n-1","act":{"do":"add","kind":"note","quote":"All of them.","heading":"End","before":"","after":"","text":"n"}});
    let put = json!({"op":"doc_put","term":"","path":f,"mid":"m-1","base":"","edit":{"heading":"End","old":"All of them.","new":"x","before":"","after":""}});
    for ask in [
        json!({"op":"doc_by","by":"human:me","ask":put}),
        json!({"op":"doc_by","by":"codex","ask":note}),
        json!({"op":"doc_by","by":"codex","ask":{"op":"doc_moved","term":"","path":f,"to":null}}),
    ] {
        let r = d.ask(ask.clone()).await;
        assert_eq!(r["error"], "bad_args", "{ask}: {r}");
    }
    assert_eq!(text(&f), DOC);
    // Through a command on B: what changes notes, picks, versions is not sent at all.
    for cmd in [
        json!({"cmd":"doc_note","path":f,"on":"mini","mid":"n-2","act":{"do":"add","kind":"note","quote":"All of them.","heading":"End","before":"","after":"","text":"n"}}),
        json!({"cmd":"doc_pick","path":f,"on":"mini","mid":"p-1","id":"c_1","take":"mine"}),
        json!({"cmd":"doc_restore","path":f,"on":"mini","mid":"r-1","rev":rapp_docs::rev(DOC.as_bytes())}),
        json!({"cmd":"doc_moved","path":f,"on":"mini","to":null}),
    ] {
        let r = b.ipc(cmd.clone()).await;
        assert_eq!(r["error"], "bad_args", "{cmd}: {r}");
    }
    assert!(!f.with_file_name("plan.note.md").exists());
}

/// What a person changed on a phone and a program wrote over comes back by itself, once; written over again, it is only
/// told; a version put back on purpose is not undone (spec §7, §16 item 5).
#[tokio::test]
async fn overwritten_comes_back_once() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (f, addr) = a.hand(WORK, "plan.md", DOC.as_bytes()).await;
    on(&a).await;
    a.ipc(json!({"cmd":"doc_open","path":f,"term":WORK})).await;
    seen(&a, &f, DOC).await;
    let mut p = Phone::of(&a, &key).await;
    let e = json!({"kind":"edit","edit":{"heading":"End","old":"All of them.","new":"All of them, slowly.","before":"","after":""}});
    let r = p.call(json!({"cmd":"doc_do","id":a.id,"addr":addr,"base":rapp_docs::rev(DOC.as_bytes()),"do":e})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mine = DOC.replace("All of them.", "All of them, slowly.");
    seen(&a, &f, &mine).await;
    // A program writes what it read before, with something of its own.
    let old = DOC.replace("# Plan", "# The plan");
    std::fs::write(&f, &old).unwrap();
    let back = old.replace("All of them.", "All of them, slowly.");
    let t = Instant::now();
    seen(&a, &f, &back).await;
    assert!(t.elapsed() >= Duration::from_secs(4), "after five quiet seconds: {:?}", t.elapsed());
    let row = rows(&a, &f).await[0].clone();
    assert_eq!((&row["how"], &row["by"]), (&json!("merge"), &json!("rApp")), "{row}");
    // The version is there a moment before the change it brought back is settled.
    let end = Instant::now() + WAIT;
    let asks = loop {
        let asks = a.ipc(json!({"cmd":"doc_asks","path":f})).await;
        if asks["redone"].is_array() || Instant::now() > end {
            break asks;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!((&asks["redone"][0]["of"], &asks["covered"]), (&json!(r["mid"]), &json!([])), "{asks}");
    // Again: told, not put back.
    std::fs::write(&f, &old).unwrap();
    seen(&a, &f, &old).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert_eq!(text(&f), old);
    let asks = a.ipc(json!({"cmd":"doc_asks","path":f})).await;
    assert_eq!(asks["covered"].as_array().map(Vec::len), Some(1), "{asks}");
}

/// A device that logged in, as the test plays it.
struct Device {
    a_addr: std::net::SocketAddr,
    a_id: String,
    key: Key,
    me: Arc<Identity>,
}

impl Device {
    async fn send(&self, op: Value) -> Pipe {
        let conn = dial2(self.a_addr, &self.me).await;
        hello_and_send(&conn, &self.me, &self.a_id, Some(&self.key), op).await.unwrap()
    }

    async fn ask(&self, op: Value) -> Value {
        line(&mut self.send(op).await).await
    }
}

async fn line(s: &mut Pipe) -> Value {
    tokio::time::timeout(WAIT, read_json_max(s, 1 << 20)).await.expect("a line in time").unwrap()
}

/// The computer's side of making another one the main one (spec §11, §16 item 9): the same document found there, taken
/// without a byte written, the old one told, and from then on refusing writes; `doc_watch` of step 3 tells it all, and of
/// step 2 the very same as before.
#[tokio::test]
async fn another_computer_becomes_the_main_one() {
    let (a, b, key) = two().await;
    on(&a).await;
    on(&b).await;
    let f = vault(&a, "v-main", DOC);
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    // B has it too; a terminal there handed it over.
    let older = DOC.replace("All of them.", "Some of them.");
    let g = vault(&b, "v-main", &older);
    b.ipc(json!({"cmd":"res_add","term":WORK,"paths":[g]})).await;
    let home = json!({"vault":"v-main","rel":"plan.md"});
    let there = b.ipc(json!({"cmd":"doc_find","home":home})).await;
    assert_eq!((&there["path"], &there["rev"]), (&json!(g), &json!(rapp_docs::rev(older.as_bytes()))), "{there}");
    let far = b.ipc(json!({"cmd":"doc_find","home":home,"on":"mini"})).await;
    assert_eq!(far["path"], json!(f), "{far}");
    assert_eq!(b.ipc(json!({"cmd":"doc_find","home":{"vault":"v-main","rel":"none.md"}})).await["error"], "not here");
    // B takes it: kept open, a version, not a byte written.
    let from = json!({"device":a.id,"name":"mini","path":f,"rev":rapp_docs::rev(DOC.as_bytes()),"n":1});
    let took = b.ipc(json!({"cmd":"doc_take","path":g,"from":from})).await;
    assert_eq!((&took["ok"], &took["n"]), (&json!(true), &json!(1)), "{took}");
    assert!(took["addr"].as_str().unwrap().starts_with(&format!("rapp://{}/", b.id)), "{took}");
    assert_eq!(text(&g), older);
    let list = b.ipc(json!({"cmd":"doc_list"})).await;
    assert!(list["docs"].as_array().unwrap().iter().any(|d| d["path"] == json!(g)), "{list}");
    // What may not be written may not be taken either.
    std::fs::create_dir_all(b.files.join("ssot")).unwrap();
    let raw = b.file("ssot/raw.md", "# raw\n");
    assert_eq!(b.ipc(json!({"cmd":"doc_take","path":raw,"from":from})).await["error"], "unwritable");
    // A is told, and refuses what is written to it from now on; what is written there directly is kept all the same.
    let to = json!({"device":b.id,"name":"MacBook Air","path":g,"at":1766000000000u64});
    assert_eq!(a.ipc(json!({"cmd":"doc_moved","path":f,"to":to})).await["ok"], true);
    let (code, _, err) = cli(&a, &["put", "plan.md", "--base", &rapp_docs::rev(DOC.as_bytes())], &DOC.replace("All", "Most")).await;
    assert!(code == 1 && err.contains("现在以 MacBook Air 为主") && err.contains("--on 'MacBook Air'"), "{code} {err}");
    let e = json!({"heading":"End","old":"All of them.","new":"x","before":"","after":""});
    let r = a.ipc(json!({"cmd":"doc_put","path":f,"mid":"m-1","base":"","edit":e})).await;
    assert_eq!((&r["error"], &r["to"]["device"]), (&json!("moved"), &json!(b.id)), "{r}");
    assert_eq!(text(&f), DOC);
    let direct = DOC.replace("# Plan", "# Plan, changed there");
    std::fs::write(&f, &direct).unwrap();
    seen(&a, &f, &direct).await;
    // What the phones hear.
    let d = Device { a_addr: a_addr(&a.svc), a_id: a.id.clone(), key, me: Arc::new(Identity::generate().unwrap()) };
    let watch = |v: u64| {
        let mut op = json!({"op":"doc_watch","term":"term:pty:none","path":f});
        if v > 0 {
            op["v"] = json!(v);
        }
        op
    };
    let first = line(&mut d.send(watch(3)).await).await;
    let more = &first["more"];
    assert_eq!((&more["home"], &more["moved"], &more["merge"], &more["held"]), (&home, &json!({"device":b.id,"name":"MacBook Air","at":1766000000000u64}), &json!(true), &json!([])), "{first}");
    let first = line(&mut d.send(watch(2)).await).await;
    let keys: Vec<&String> = first["more"].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["conflicts", "covered", "note_rev", "open", "why", "write"], "step 2 hears what it did: {first}");
    let first = line(&mut d.send(watch(0)).await).await;
    assert!(first.get("more").is_none(), "{first}");
    // A device's writes are refused too; and back to here.
    let put = json!({"op":"doc_put","term":"term:pty:none","path":f,"mid":"m-2","base":"","edit":e});
    assert_eq!(d.ask(put.clone()).await["error"], "moved");
    assert_eq!(a.ipc(json!({"cmd":"doc_moved","path":f,"to":null})).await["ok"], true);
    let e2 = json!({"heading":"End","old":"All of them.","new":"All of them, back.","before":"","after":""});
    let put = json!({"op":"doc_put","term":"term:pty:none","path":f,"mid":"m-3","base":"","edit":e2});
    assert_eq!(d.ask(put).await["ok"], true);
    assert_eq!(text(&f), direct.replace("All of them.", "All of them, back."));
}

/// Once it is kept on another computer: what it did before is answered as then, by its mid, so that a switch back knows
/// what got in (spec §11.5); a write that was waiting for a person while it was moved away is refused, not written
/// (review of the merge, items 1 and 2).
#[tokio::test]
async fn moved_away_answers_what_it_did_and_writes_nothing_more() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let e = json!({"heading":"End","old":"All of them.","new":"All of them, and more.","before":"","after":""});
    let put = |mid: &str| json!({"cmd":"doc_put","path":f,"mid":mid,"base":"","edit":e});
    let first = a.ipc(put("m-1")).await;
    assert_eq!(first["ok"], true, "{first}");
    let after = text(&f);
    // A command waits for a person who changes that part.
    let hold = |off: bool| json!({"cmd":"doc_hold","path":f,"by":"iPhone 7","part":{"heading":"Steps","old":"We look at it twice. Then we go."},"off":off});
    assert_eq!(a.ipc(hold(false)).await["ok"], true);
    let change = after.replace("We look at it twice.", "We look once.");
    let base = rapp_docs::rev(after.as_bytes());
    let args = ["put", "plan.md", "--base", &base];
    let to = json!({"device":"222222222","name":"MacBook Air","path":"/elsewhere/plan.md","at":1766000000000u64});
    let meanwhile = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let moved = a.ipc(json!({"cmd":"doc_moved","path":f,"to":to})).await;
        let again = a.ipc(put("m-1")).await;
        let new = a.ipc(put("m-2")).await;
        a.ipc(hold(true)).await;
        (moved, again, new)
    };
    let ((code, out, err), (moved, again, new)) = tokio::join!(cli(&a, &args, &change), meanwhile);
    assert_eq!(moved["ok"], true, "{moved}");
    assert_eq!(again, first, "asked again, it is answered as then");
    assert_eq!(new["error"], "moved", "{new}");
    // Refused once it was let go, after it waited (not as it came in).
    assert!(code != 0 && err.contains("MacBook Air") && err.contains("等了"), "the waiting command is refused: {code} {out}{err}");
    assert_eq!(text(&f), after);
}


/// --exact with a version that is not kept: told the file changed, as with any other (spec §5.1; review of the merge, item 9).
#[tokio::test]
async fn exact_with_an_unknown_version_is_stale() {
    let a = Rig::start_with(bins(), json!({})).await;
    on(&a).await;
    let f = PathBuf::from(a.file("plan.md", DOC));
    assert_eq!(cli(&a, &["open", "plan.md"], "").await.0, 0);
    seen(&a, &f, DOC).await;
    let (code, out, err) = cli(&a, &["put", "plan.md", "--base", "0123456789abcdef", "--exact"], &DOC.replace("All of them.", "All.")).await;
    assert!(code != 0 && err.contains("--exact"), "{code} {out}{err}");
    assert_eq!(text(&f), DOC);
}

