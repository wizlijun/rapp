//! Live documents, step 3, under load (spec 2026-12-24-rapp-live-doc-step3-design §15.1, plan Task 16): five sides writing
//! one document at once with the network and the service coming and going; three sides at the same sentence; an agent on a
//! version five back; two computers' agents and a person for ten minutes, compressed; and a service killed while it writes
//! whole documents. Whatever was said to be in, is: in the file, a version, a copy of a conflict, or still on a phone.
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

const LONG: Duration = Duration::from_secs(40);
const PARTS: usize = 3;
const PARAS: usize = 4;

/// Three parts of four paragraphs, two sentences each: `PSP a w0. PSP b w0.`
fn doc0() -> String {
    let mut t = String::from("# Plan\n\n");
    for s in 0..PARTS {
        t.push_str(&format!("## Part {s}\n\n"));
        for p in 0..PARAS {
            t.push_str(&format!("P{s}{p} a w0. P{s}{p} b w0.\n\n"));
        }
    }
    t
}

/// The sentence `key` (`PSP a` or `PSP b`) as it is in `text`, with its full stop.
fn sentence(text: &str, key: &str) -> Option<String> {
    let at = text.find(&format!("{key} "))?;
    let end = text[at..].find('.')? + at + 1;
    Some(text[at..end].to_string())
}

/// `text` with the sentence `key` saying `word` instead.
fn said(text: &str, key: &str, word: &str) -> Option<String> {
    let old = sentence(text, key)?;
    Some(text.replacen(&old, &format!("{key} {word}."), 1))
}

/// The paragraph the sentence `key` is in.
fn para_of(text: &str, key: &str) -> Option<String> {
    let p = &key[..3];
    text.lines().find(|l| l.starts_with(&format!("{p} "))).map(String::from)
}

/// Part `s` from its heading up to the next one, without the empty lines at its end.
fn part_of(text: &str, s: usize) -> Option<String> {
    let at = text.find(&format!("## Part {s}\n"))?;
    let end = text[at + 1..].find("\n## ").map_or(text.len(), |e| e + at + 1);
    Some(text[at..end].trim_end().to_string())
}

/// Every word in the files under `dir`, but for the pieces of whole documents on their way in (`up`).
fn all_under(dir: &Path, into: &mut String) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() && e.file_name() == "up" => {}
            Ok(t) if t.is_dir() => all_under(&e.path(), into),
            _ => into.push_str(&String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default())),
        }
    }
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    /// A sentence of the document.
    fn key(&mut self) -> String {
        format!("P{}{} {}", self.roll(PARTS as u64), self.roll(PARAS as u64), if self.roll(2) == 0 { "a" } else { "b" })
    }
}

async fn on(r: &Rig) {
    let list = r.ipc(json!({"cmd":"components"})).await;
    let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
    let r = r.ipc(json!({"cmd":"set_component","id":"docs","rev":it["rev"],"on":true,"config":{"write":true}})).await;
    assert_eq!(r["ok"], true, "{r}");
}

/// A request of a program on `r`, with time for one that goes to another computer that cannot be reached (72 s there).
async fn ask(r: &Rig, cmd: Value) -> Value {
    let mut ipc = Ipc::open(&r.svc, &r.home).await;
    ipc.send(cmd).await;
    loop {
        let v = ipc.next_within(Duration::from_secs(100)).await.expect("an answer in time");
        if v.get("event").is_none() {
            return v;
        }
    }
}

fn rev(t: &str) -> String {
    rapp_docs::rev(t.as_bytes())
}

/// What a program here (`on` none) or on another computer asks by `rapp doc` 's requests: the document now.
async fn get(r: &Rig, f: &Path, on: Option<&str>) -> Option<(String, String)> {
    let mut cmd = json!({"cmd":"doc_get","path":f,"rev":""});
    if let Some(on) = on {
        cmd["on"] = json!(on);
    }
    let g = ask(r, cmd).await;
    if g["rev"].as_str().is_none() && std::env::var("RAPP_SAY").is_ok() {
        eprintln!("get {on:?}: {g}");
    }
    Some((g["rev"].as_str()?.to_string(), g["text"].as_str()?.to_string()))
}

/// The whole document `text` made on `base` , as `rapp doc put` hands it over: in a piece, then the put.
async fn put_whole(r: &Rig, f: &Path, on: Option<&str>, mid: &str, base: &str, text: &str) -> Value {
    let with = |mut v: Value| {
        v["path"] = json!(f);
        if let Some(on) = on {
            v["on"] = json!(on);
        }
        v
    };
    let end = Instant::now() + LONG;
    loop {
        let up = format!("u_{mid}");
        let u = ask(r, with(json!({"cmd":"doc_up","up":up,"at":0,"text":text}))).await;
        if u["ok"] != true {
            if u["error"] == "busy" || u["error"] == "not ready" || u["error"] == "offline" {
                assert!(Instant::now() < end, "{u}");
                tokio::time::sleep(Duration::from_millis(30)).await;
                continue;
            }
            return u;
        }
        let whole = json!({"up": up, "size": text.len(), "rev": rev(text)});
        let p = ask(r, with(json!({"cmd":"doc_put","mid":mid,"base":base,"whole":whole}))).await;
        match p["error"].as_str() {
            Some("busy" | "not ready") if Instant::now() < end => tokio::time::sleep(Duration::from_millis(30)).await,
            Some("bad_args") if p["why"] == "pieces" => {}
            _ => return p,
        }
    }
}

/// An agent changes the sentence `key` to `word` on `base` ; on a clash, or a version that is not kept, it gets the
/// document again and makes its change there, as it is told to. Whether it got in (None: it cannot know, as an answer did not
/// come back), how often it was told it clashed, and how often it was put together with others.
async fn agent(r: &Rig, f: &Path, on: Option<&str>, (base, text): (&str, &str), key: &str, word: &str, mid: &str) -> (Option<bool>, u32, u32) {
    let (mut base, mut text, mut clashes, mut merged, mut unsure) = (base.to_string(), text.to_string(), 0, 0, false);
    for again in 0..6 {
        let Some(mine) = said(&text, key, word) else { break };
        let a = put_whole(r, f, on, &format!("{mid}-{again}"), &base, &mine).await;
        if a["ok"] == true {
            merged += u32::from(a["merged"] == true);
            return (Some(true), clashes, merged);
        }
        assert!(matches!(a["error"].as_str(), Some("conflict" | "no base" | "stale" | "offline" | "not ready")), "{a}");
        clashes += u32::from(a["error"] == "conflict");
        unsure |= a["error"] == "offline" || a["error"] == "not ready";
        let Some(now) = get(r, f, on).await else { continue };
        (base, text) = now;
    }
    (if unsure { None } else { Some(false) }, clashes, merged)
}

/// A computer with the document, a second computer that knows it, and two phones; the phones and the second computer
/// reach it through gates.
struct Desk {
    a: Rig,
    b: Rig,
    f: PathBuf,
    addr: String,
    gate: LanGate,
    gate_b: LanGate,
    phones: Vec<Phone>,
}

impl Desk {
    async fn start(text: &str) -> Desk {
        let key = Key::new_local();
        let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
        on(&a).await;
        std::fs::create_dir(a.files.join(".notemd")).unwrap();
        std::fs::write(a.files.join(".notemd/vault-id"), "v-load").unwrap();
        let (f, addr) = a.hand(WORK, "plan.md", text.as_bytes()).await;
        assert_eq!(a.ipc(json!({"cmd":"doc_open","path":f,"term":WORK})).await["ok"], true);
        let (gate, gate_b) = (LanGate::start().await, LanGate::start().await);
        for g in [&gate, &gate_b] {
            g.forward_to(a_addr(&a.svc));
            g.open();
        }
        b.knows(&a, &key, &[gate_b.addr()]).await;
        let mut phones = vec![];
        for _ in 0..2 {
            let mut p = Phone::start(&key, &a.id, &gate.addr());
            let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
            assert_eq!(r["event"], "logged_in", "{r}");
            phones.push(p);
        }
        Desk { a, b, f, addr, gate, gate_b, phones }
    }

    fn text(&self) -> String {
        std::fs::read_to_string(&self.f).unwrap()
    }

    /// Phone `i` changes `old` of part `heading` to `new`, made on what is in the file now; its mid, if the app took it.
    async fn change(&mut self, i: usize, heading: &str, old: &str, new: &str, base: &str) -> Option<String> {
        let what = json!({"kind":"edit","edit":{"heading":heading,"old":old,"new":new,"before":"","after":""}});
        let (id, addr) = (self.a.id.clone(), self.addr.clone());
        let r = self.phones[i].call(json!({"cmd":"doc_do","id":id,"addr":addr,"base":rev(base),"do":what})).await;
        r["mid"].as_str().map(String::from)
    }

    async fn left(&mut self) -> Vec<Value> {
        let mut all = vec![];
        for p in &mut self.phones {
            all.extend(p.call(json!({"cmd":"doc_out"})).await["items"].as_array().cloned().unwrap_or_default());
        }
        all
    }

    async fn restart(&mut self) {
        self.a.restart(|_| ()).await;
        self.gate.forward_to(a_addr(&self.a.svc));
        // The gate keeps a sender's way where it went first: the second computer is told of a new one.
        self.gate_b = LanGate::start().await;
        self.gate_b.forward_to(a_addr(&self.a.svc));
        self.gate_b.open();
        self.b.lists(&self.a.id, &[self.gate_b.addr()]);
        // The gate keeps a sender's way there, so the phones' apps start again too.
        for p in std::mem::take(&mut self.phones) {
            let Phone { hub, root, reqs, _dirs } = p;
            let home = hub.home.clone();
            drop(hub);
            self.phones.push(Phone { hub: Hub::start_owning(&home, _dirs[1].path()), root, reqs, _dirs });
        }
    }

    /// Until no phone has anything waiting; what is left is what could not be sent.
    async fn settled(&mut self, what: &str) -> String {
        self.gate.open();
        self.gate_b.open();
        let end = Instant::now() + 5 * LONG;
        while self.left().await.iter().any(|i| i["state"] == "waiting") {
            assert!(Instant::now() < end, "{what}: {:?}", self.left().await);
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        serde_json::to_string(&self.left().await).unwrap()
    }

    /// Every word kept anywhere: the files, the versions and copies, and what is still on the phones.
    async fn kept(&mut self, what: &str) -> String {
        let mut all = self.settled(what).await;
        all_under(&self.a.home.join("docs"), &mut all);
        all_under(&self.a.files, &mut all);
        all
    }
}

/// Spec §15.1 item 1: a program that writes the file, an agent here with a whole document on a version 0–5 back, an
/// agent on the second computer, a phone changing paragraphs and one changing parts; the phones' network and the service
/// come and go. Every word said to be in is somewhere; an agent that was told it clashed wrote nothing.
async fn writers(times: u64, seed: u64) {
    let mut d = Desk::start(&doc0()).await;
    let mut dice = Dice(seed | 1);
    let mut saved: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut given_up = vec![];
    let (mut seen, mut open) = (vec![(rev(&doc0()), doc0())], true);
    let (mut starts, mut clashes, mut merged, mut refused, mut cuts, mut unknown) = (0, 0, 0, 0, 0u32, 0);
    for n in 1..=times {
        let key = dice.key();
        let text = d.text();
        match dice.roll(20) {
            0..=3 => {
                let word = format!("kp{n}z");
                if let (Some(old), Some(new)) = (para_of(&text, &key), said(&text, &key, &word).and_then(|t| para_of(&t, &key))) {
                    let heading = format!("Part {}", &key[1..2]);
                    match d.change(0, &heading, &old, &new, &text).await {
                        Some(_) => { saved.insert(word, "phone, a paragraph"); },
                        None => refused += 1,
                    }
                }
            }
            4 | 5 => {
                let word = format!("ks{n}z");
                let s: usize = key[1..2].parse().unwrap();
                if let (Some(old), Some(new)) = (part_of(&text, s), said(&text, &key, &word).and_then(|t| part_of(&t, s))) {
                    match d.change(1, &format!("Part {s}"), &old, &new, &text).await {
                        Some(mid) => {
                            if std::env::var("RAPP_SAY").is_ok() {
                                eprintln!("round {n}: {word} as {mid}");
                            }
                            saved.insert(word, "phone, a part");
                        }
                        None => refused += 1,
                    }
                }
            }
            6..=9 => {
                if let Some(now) = get(&d.a, &d.f, None).await {
                    seen.push(now);
                }
                let back = (dice.roll(6) as usize).min(seen.len() - 1);
                let (base, was) = seen[seen.len() - 1 - back].clone();
                let word = format!("ka{n}z");
                let (got, c, m) = agent(&d.a, &d.f, None, (&base, &was), &key, &word, &format!("a-{n}")).await;
                (clashes, merged) = (clashes + c, merged + m);
                match got {
                    Some(true) => {
                        saved.insert(word, "agent here");
                    }
                    Some(false) => given_up.push(word),
                    None => unknown += 1,
                }
            }
            10 | 11 => {
                let word = format!("kb{n}z");
                let there = get(&d.b, &d.f, Some("mini")).await;
                if there.is_none() && std::env::var("RAPP_SAY").is_ok() {
                    eprintln!("round {n}: not there after {starts} restarts");
                }
                if let Some((base, was)) = there {
                    // Now and then the way between the two computers breaks while it goes on, for a moment.
                    let (cut, after) = (dice.roll(4) == 0, Duration::from_millis(dice.roll(200)));
                    let gate_b = &d.gate_b;
                    let breaks = async {
                        if cut {
                            tokio::time::sleep(after).await;
                            gate_b.close();
                            tokio::time::sleep(Duration::from_millis(300)).await;
                            gate_b.open();
                        }
                    };
                    let (b, f, mid) = (&d.b, &d.f, format!("b-{n}"));
                    let ((got, c, m), ()) = tokio::join!(agent(b, f, Some("mini"), (&base, &was), &key, &word, &mid), breaks);
                    cuts += u32::from(cut);
                    (clashes, merged) = (clashes + c, merged + m);
                    match got {
                        Some(true) => {
                            saved.insert(word, "agent there");
                        }
                        Some(false) => given_up.push(word),
                        None => unknown += 1,
                    }
                }
            }
            12 | 13 => {
                tokio::time::sleep(Duration::from_millis(dice.roll(4))).await;
                if let Some(t) = said(&d.text(), &key, &format!("by a program {n}")) {
                    std::fs::write(&d.f, t).unwrap();
                }
            }
            14 => {
                open = !open;
                if open { d.gate.open() } else { d.gate.close() }
            }
            _ if dice.roll(4) == 0 => {
                starts += 1;
                d.restart().await;
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_millis(dice.roll(15))).await;
    }
    let all = d.kept(&format!("seed {seed}")).await;
    let lost: Vec<_> = saved.iter().filter(|(w, _)| !all.contains(w.as_str())).collect();
    if let (false, Ok(to)) = (lost.is_empty(), std::env::var("RAPP_DUMP")) {
        let _ = std::process::Command::new("cp").args(["-R", &d.a.home.to_string_lossy(), &to]).status();
        let _ = std::fs::write(format!("{to}/all.txt"), &all);
        let _ = std::fs::write(format!("{to}/file.md"), d.text());
    }
    assert!(lost.is_empty(), "seed {seed}: lost {lost:?}");
    // An agent that never got in wrote nothing of it.
    let mut written = String::new();
    all_under(&d.a.home.join("docs"), &mut written);
    written.push_str(&d.text());
    let wrong: Vec<_> = given_up.iter().filter(|w| written.contains(w.as_str())).collect();
    assert!(wrong.is_empty(), "seed {seed}: written though refused: {wrong:?}");
    let text = d.text();
    assert!((0..PARTS).all(|s| text.contains(&format!("## Part {s}\n"))) && !rapp_docs::has_conflict_marks(&text), "seed {seed}: {text}");
    let versions = d.a.ipc(json!({"cmd":"doc_log","path":d.f})).await["rows"][0]["n"].clone();
    let kinds = |k: &str| saved.values().filter(|v| **v == k).count();
    println!(
        "seed {seed}: {times} rounds; {} saved, all found (phone paragraphs {}, phone parts {}, agent here {}, agent there {}); \
         {} agents gave up, none written, {unknown} never heard back; {clashes} clashes told, {merged} merged; {versions} versions, {starts} restarts, {cuts} breaks between the computers, {refused} not taken by a phone",
        saved.len(), kinds("phone, a paragraph"), kinds("phone, a part"), kinds("agent here"), kinds("agent there"), given_up.len()
    );
    // The second computer was reached; only a break or a restart leaves an agent without an answer.
    assert!(kinds("agent there") > 0, "seed {seed}: the agent there never got in");
    assert!(unknown <= cuts as usize + starts as usize, "seed {seed}: {unknown} never heard back");
}

#[tokio::test]
async fn several_writers_a_while() {
    writers(150, 20261224).await;
}

#[tokio::test]
#[ignore = "takes many minutes"]
async fn several_writers() {
    let times = std::env::var("RAPP_ROUNDS").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000);
    writers(times, 11).await;
}

/// Spec §15.1 item 2: a program, a person and an agent at the same sentence, again and again. The file never breaks nor has
/// a mark of a conflict; the person's words are in a copy of the conflict; the agent is told and writes nothing.
async fn same_sentence(times: u64) {
    let mut d = Desk::start(&doc0()).await;
    let (mut copies, mut first) = (0, 0);
    for n in 1..=times {
        let key = format!("P{}{} a", n % PARTS as u64, n % PARAS as u64);
        let (base, was) = get(&d.a, &d.f, None).await.expect("the document");
        let para = para_of(&was, &key).unwrap();
        // The program first; then the person, and the agent, both on what was there before.
        std::fs::write(&d.f, said(&was, &key, &format!("by a program {n}")).unwrap()).unwrap();
        let mine = said(&was, &key, &format!("kh{n}z")).and_then(|t| para_of(&t, &key)).unwrap();
        let heading = format!("Part {}", n % PARTS as u64);
        d.change(0, &heading, &para, &mine, &was).await.expect("taken");
        let a = put_whole(&d.a, &d.f, None, &format!("g-{n}"), &base, &said(&was, &key, &format!("kg{n}z")).unwrap()).await;
        assert_eq!(a["error"], "conflict", "round {n}: {a}");
        d.settled(&format!("round {n}")).await;
        let text = d.text();
        assert!(text.contains(&format!("by a program {n}.")), "round {n}: {text}");
        assert!(!text.contains(&format!("kg{n}z")) && !text.contains(&format!("kh{n}z")), "round {n}: {text}");
        assert!(!rapp_docs::has_conflict_marks(&text) && (0..PARTS).all(|s| text.contains(&format!("## Part {s}\n"))), "round {n}: {text}");
        let asks = d.a.ipc(json!({"cmd":"doc_asks","path":d.f})).await;
        let c = asks["conflicts"].as_array().unwrap().iter().find(|c| c["mine"].as_str().is_some_and(|m| m.contains(&format!("kh{n}z")))).cloned();
        let Some(c) = c else { panic!("round {n}: the person's words are in no copy: {asks}") };
        copies += 1;
        first += usize::from(c["para"].is_object());
        // The person keeps what is there.
        let r = d.a.ipc(json!({"cmd":"doc_pick","path":d.f,"mid":format!("pick-{n}"),"id":c["id"],"take":"now"})).await;
        assert_eq!(r["ok"], true, "round {n}: {r}");
    }
    let all = d.kept("the end").await;
    let lost: Vec<u64> = (1..=times).filter(|n| !all.contains(&format!("kh{n}z"))).collect();
    assert!(lost.is_empty(), "{lost:?}");
    println!("{times} rounds at one sentence: {copies} copies of the person's words ({first} of one sentence), the agent told every time, the file whole");
}

#[tokio::test]
async fn same_sentence_a_while() {
    same_sentence(20).await;
}

#[tokio::test]
#[ignore = "takes minutes"]
async fn same_sentence_a_thousand_times() {
    same_sentence(1000).await;
}

/// Spec §15.1 item 3: an agent hands back what it got five versions ago, and what the person changed since is all there.
#[tokio::test]
async fn five_back() {
    let mut d = Desk::start(&doc0()).await;
    let mut dice = Dice(5);
    for round in 0..30u64 {
        let (base, was) = get(&d.a, &d.f, None).await.unwrap();
        let mine_key = format!("P{}{} b", round % PARTS as u64, round % PARAS as u64);
        let (mut words, mut used) = (vec![], vec![]);
        for k in 0..5 {
            // Anywhere but the agent's sentence, the same paragraph too; each sentence once, so that the person's own word
            // stays.
            let key = loop {
                let key = dice.key();
                if key != mine_key && !used.contains(&key) {
                    break key;
                }
            };
            used.push(key.clone());
            let text = d.text();
            let word = format!("kf{round}x{k}z");
            let (old, new) = (para_of(&text, &key).unwrap(), said(&text, &key, &word).and_then(|t| para_of(&t, &key)).unwrap());
            d.change(0, &format!("Part {}", &key[1..2]), &old, &new, &text).await.unwrap();
            d.settled("phone").await;
            words.push(word);
        }
        let mine = said(&was, &mine_key, &format!("kq{round}z")).unwrap();
        let a = put_whole(&d.a, &d.f, None, &format!("f-{round}"), &base, &mine).await;
        assert_eq!((&a["ok"], &a["merged"]), (&json!(true), &json!(true)), "round {round}: {a}");
        let text = d.text();
        let lost: Vec<&String> = words.iter().filter(|w| !text.contains(w.as_str())).collect();
        assert!(lost.is_empty() && text.contains(&format!("kq{round}z")), "round {round}: lost {lost:?}: {text}");
    }
}

/// `rapp doc <args>` as an agent runs it, on `r`.
async fn cli(r: &Rig, args: &[&str], input: &str) -> (i32, String, String) {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut stdin = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut stdin, input.as_bytes()).unwrap();
    std::io::Seek::rewind(&mut stdin).unwrap();
    let mut c = tokio::process::Command::new(bin);
    c.arg("doc").args(args).current_dir(&r.files).env("RAPP_LOCAL", &r.home).env("RAPP_TERM", WORK).stdin(stdin);
    let o = tokio::time::timeout(Duration::from_secs(120), c.output()).await.expect("in time").unwrap();
    (o.status.code().unwrap_or(-1), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

/// One agent's work with the real `rapp doc get` and `put` (on `on`, if any), on its own part `s`, every so
/// often until `until` : the words it wrote last in each sentence, and how many of its puts were put together with others.
async fn agent_at(r: &Rig, f: &Path, on: Option<&str>, s: usize, every: Duration, until: Instant, tag: &str) -> (BTreeMap<String, String>, u32, u32) {
    let (mut last, mut n, mut merged) = (BTreeMap::new(), 0, 0);
    let path = f.to_str().unwrap();
    while Instant::now() < until {
        n += 1;
        let key = format!("P{s}{} {}", n % PARAS as u32, if n % 2 == 0 { "a" } else { "b" });
        let mut args = vec!["get", path];
        args.extend(on.map(|o| ["--on", o]).into_iter().flatten());
        let (code, text, err) = cli(r, &args, "").await;
        assert_eq!(code, 0, "{tag}: {err}");
        let base = err.trim_end().lines().last().unwrap().split(' ').nth(1).unwrap().to_string();
        let word = format!("k{tag}{n}z");
        let mine = said(&text, &key, &word).unwrap();
        let mut args = vec!["put", path, "--base", &base, "--by", tag];
        args.extend(on.map(|o| ["--on", o]).into_iter().flatten());
        let (code, out, err) = cli(r, &args, &mine).await;
        assert_eq!(code, 0, "{tag} {n}: {out}{err}");
        merged += u32::from(out.contains("和别人的改动合在一起了"));
        last.insert(key, word);
        tokio::time::sleep(every).await;
    }
    (last, n, merged)
}

/// Spec §15.1 item 4: an agent on each of two computers and a person on a phone, each at their own part, for ten minutes
/// at a pace ten times as fast. Not one change goes missing, and nothing clashes.
#[tokio::test]
#[ignore = "takes minutes"]
async fn ten_minutes() {
    let d = Desk::start(&doc0()).await;
    let Desk { a, b, f, addr, gate: _g, gate_b: _gb, mut phones } = d;
    let mut p = phones.remove(0);
    let until = Instant::now() + Duration::from_secs(60);
    let person = async {
        let (mut last, mut n) = (BTreeMap::new(), 0u32);
        while Instant::now() < until {
            n += 1;
            let key = format!("P2{} {}", n % PARAS as u32, if n % 3 == 0 { "a" } else { "b" });
            let text = std::fs::read_to_string(&f).unwrap();
            let word = format!("kperson{n}z");
            let (old, new) = (para_of(&text, &key).unwrap(), said(&text, &key, &word).and_then(|t| para_of(&t, &key)).unwrap());
            let what = json!({"kind":"edit","edit":{"heading":"Part 2","old":old,"new":new,"before":"","after":""}});
            let r = p.call(json!({"cmd":"doc_do","id":a.id,"addr":addr,"base":rev(&text),"do":what})).await;
            assert_eq!(r["ok"], true, "{r}");
            last.insert(key, word);
            // Until it is in: a person sees what they wrote before they go on.
            let end = Instant::now() + LONG;
            while !p.call(json!({"cmd":"doc_out"})).await["items"].as_array().unwrap().is_empty() {
                assert!(Instant::now() < end);
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        (last, n)
    };
    let here = agent_at(&a, &f, None, 0, Duration::from_millis(500), until, "here");
    let there = agent_at(&b, &f, Some("mini"), 1, Duration::from_millis(700), until, "there");
    let ((mine, n), (h, hn, hm), (t, tn, tm)) = tokio::join!(person, here, there);
    let text = std::fs::read_to_string(&f).unwrap();
    for (who, last) in [("person", &mine), ("agent here", &h), ("agent there", &t)] {
        for (key, word) in last {
            assert_eq!(sentence(&text, key).as_deref(), Some(format!("{key} {word}.").as_str()), "{who}: {text}");
        }
    }
    let asks = a.ipc(json!({"cmd":"doc_asks","path":f})).await;
    assert_eq!(asks["conflicts"], json!([]), "{asks}");
    println!("60 s: the person changed {n} times, the agent here {hn} ({hm} put together with others), the agent there {tn} ({tm}); all in, nothing clashed");
}

// ---- killed while it writes whole documents ----

fn long(word: &str) -> String {
    format!("# Plan\n\n{word}\n\n{}end\n", "a line that is there to make it long\n\n".repeat(6000))
}

/// Not a test of its own: the service that `killed` starts as another process, to be killed. It writes one version after
/// the other, every other one a whole document in pieces, and tells each that was taken in the file `said`.
#[tokio::test]
#[ignore = "started by killed_in_the_middle_of_whole_ones"]
async fn a_service_to_be_killed_with_whole_ones() {
    let Some(at) = std::env::var_os("RAPP_TEST_KILLED").map(PathBuf::from) else { return };
    let home = rapp_net::config::local(&at);
    let svc = Rig::serve(&at, &at.join("bins")).await;
    let ask = |cmd: Value| {
        let (svc, home) = (&svc, &home);
        async move {
            loop {
                let r = ipc_once(svc, home, cmd.clone()).await;
                if r["error"] != "busy" && r["error"] != "not ready" {
                    return r;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    };
    let list = ask(json!({"cmd":"components"})).await;
    let it = list["components"].as_array().unwrap().iter().find(|c| c["id"] == "docs").unwrap().clone();
    if it["on"] != true {
        let r = ask(json!({"cmd":"set_component","id":"docs","rev":it["rev"],"on":true,"config":{"write":true}})).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let (said, f) = (at.join("said"), at.join("doc/a.md"));
    let mut n = std::fs::read_to_string(&said).unwrap_or_default().lines().count();
    loop {
        n += 1;
        let r = if n % 2 == 0 {
            let now = ask(json!({"cmd":"doc_get","path":f,"rev":""})).await;
            let (base, text) = (now["rev"].as_str().unwrap().to_string(), now["text"].as_str().unwrap().to_string());
            let mine = text.replacen(&format!("\nw{}\n", n - 1), &format!("\nw{n}\n"), 1);
            let up = format!("u_k{n}");
            let mut at_byte = 0;
            let bytes = mine.as_bytes();
            while at_byte < bytes.len() {
                let mut end = (at_byte + 40_000).min(bytes.len());
                while !mine.is_char_boundary(end) {
                    end -= 1;
                }
                let u = ask(json!({"cmd":"doc_up","path":f,"up":up,"at":at_byte,"text":&mine[at_byte..end]})).await;
                assert_eq!(u["ok"], true, "{n}: {u}");
                at_byte = end;
            }
            let whole = json!({"up": up, "size": mine.len(), "rev": rapp_docs::rev(bytes)});
            ask(json!({"cmd":"doc_put","path":f,"mid":format!("k-{n}"),"base":base,"whole":whole})).await
        } else {
            let e = json!({"heading":"Plan","old":format!("w{}", n - 1),"new":format!("w{n}"),"before":"","after":""});
            ask(json!({"cmd":"doc_put","path":f,"mid":format!("k-{n}"),"base":"","edit":e})).await
        };
        assert_eq!(r["ok"], true, "{n}: {r}");
        let mut out = std::fs::File::options().create(true).append(true).open(&said).unwrap();
        std::io::Write::write_all(&mut out, b"x\n").unwrap();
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
    let (mut between, mut whole) = (0, 0);
    for i in 0..times {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "a_service_to_be_killed_with_whole_ones", "--ignored", "--nocapture"])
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
        whole += usize::from(is.is_some_and(|n| n % 2 == 0));
        let beside: Vec<_> = std::fs::read_dir(at.join("doc")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(beside, ["a.md"], "{i}");
    }
    println!("{times} kills, {} versions, every other one whole; {between} times one was in the file and not answered yet; {whole} times the file was a whole one", said());
}

#[test]
fn killed_in_the_middle_of_whole_ones() {
    killed(10);
}

#[test]
#[ignore = "takes minutes"]
fn killed_two_hundred_times_with_whole_ones() {
    killed(200);
}
