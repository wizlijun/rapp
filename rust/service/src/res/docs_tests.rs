//! rt-docs end to end in one service: what the Host's row of `term_ls` says it handed the owner, and that only the owner's tap
//! in rApp takes a file off it. A program that reads the file, `rapp res get`, the list itself and opening the Host's
//! chat do not.

use super::grants::{Grant, How};
use crate::term_cmd::far::tests::{all, log_in, meet};
use crate::term_cmd::tests::{dev_as, reply, Dev, ID, OTHER};
use serde_json::{json, Value};
use std::path::PathBuf;

const H: &str = "term:pty:1798438389T00";
const C: &str = "term:pty:1798438390T00";

/// A service whose Host is `H`, with `C` its crew, and a folder for files outside the data root.
async fn host() -> (Dev, tempfile::TempDir, PathBuf) {
    host_as(ID, "Mac-A").await
}

async fn host_as(id: &'static str, name: &str) -> (Dev, tempfile::TempDir, PathBuf) {
    let rows = json!([
        {"id": H, "name": "森·太一", "host_agent": true},
        {"id": C, "name": "小弟", "by": {"dev": id, "term": H, "name": "森·太一"}},
        {"id": "term:pty:1798438391T00", "name": "别人"},
    ]);
    let d = dev_as(id, name, move |req| match req["op"].as_str() {
        Some("list") => Some(json!({"terms": rows.clone()})),
        Some("told") => Some(json!({"ok": true, "busy": false, "terms": rows.clone()})),
        // The Host's timeline: as an older worker, at once (`chat ls` reads its end).
        Some("record") => Some(json!({"ok": false, "error": "unknown op"})),
        _ => None,
    })
    .await;
    let t = tempfile::tempdir().unwrap();
    let files = std::fs::canonicalize(t.path()).unwrap();
    (d, t, files)
}

/// `name` in `files`, handed over by `term` (`rapp res add`) at `at` ms.
fn said(d: &Dev, files: &std::path::Path, term: &str, name: &str, at: u64) -> String {
    let p = files.join(name);
    std::fs::write(&p, "# x").unwrap();
    d.svc.state.res.add(term, Grant { path: p.clone(), how: How::Said, by: term.into(), at, seen: None, ok: false, dir: false, opened: false });
    let id = d.svc.state.cfg.lock().unwrap().id.clone().unwrap();
    rapp_net::res_addr::format(&id, term, p.to_str().unwrap())
}

/// `cmd` at the IPC, as a program or the window asks it.
async fn ipc(d: &Dev, cmd: Value) -> Value {
    let mut c = d.client(&[cmd]).await;
    reply(&mut c).await
}

async fn docs(d: &Dev) -> Value {
    docs_of(d, json!({"cmd": "term_ls", "docs": true})).await
}

async fn docs_of(d: &Dev, cmd: Value) -> Value {
    let r = d.ask(cmd).await;
    assert_eq!(r["ok"], true, "{r}");
    r["terms"].as_array().unwrap().iter().find(|t| t["host_agent"] == true).unwrap()["docs"].clone()
}

fn names(docs: &Value) -> Vec<&str> {
    docs["items"].as_array().map(|i| i.iter().map(|x| x["name"].as_str().unwrap()).collect()).unwrap_or_default()
}

#[tokio::test]
async fn the_hosts_row_has_them_only_when_asked() {
    let (d, _t, files) = host().await;
    let a = said(&d, &files, H, "周报.md", 1_798_600_000_000);
    said(&d, &files, C, "小弟的.md", 1_798_600_100_000);
    let r = d.ask(json!({"cmd": "term_ls"})).await;
    assert!(r["terms"].as_array().unwrap().iter().all(|t| t.get("docs").is_none()), "{r}");
    let got = docs(&d).await;
    assert_eq!(got["unseen"], 2, "{got}");
    assert_eq!(names(&got), ["小弟的.md", "周报.md"]);
    assert_eq!(got["items"][1], json!({"addr": a, "path": files.join("周报.md").to_str().unwrap(), "name": "周报.md", "at": 1_798_600_000}));
}

#[tokio::test]
async fn only_the_owners_tap_takes_one_off() {
    let (d, _t, files) = host().await;
    let a = said(&d, &files, H, "周报.md", 2_000);
    // The Host or a crew member reads it itself.
    assert_eq!(std::fs::read_to_string(files.join("周报.md")).unwrap(), "# x");
    // `rapp res get` (a program: no `ui`).
    let r = ipc(&d, json!({"cmd": "res_get", "addr": a})).await;
    assert_eq!(r["ok"], true, "{r}");
    // It is on the list that is shown.
    let r = super::local::list(&d.svc.state, H, true).await;
    assert_eq!(r["ok"], true, "{r}");
    // The owner opens the Host's chat.
    let r = ipc(&d, json!({"cmd": "chat_seen", "device": ID})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(docs(&d).await["unseen"], 1, "none of these is the owner opening it");
    // The owner taps it in rApp (the window's `res_get` is a person's: `ui`).
    let r = ipc(&d, json!({"cmd": "res_get", "addr": a, "ui": true})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(docs(&d).await, Value::Null, "nothing left: no key");
}

#[tokio::test]
async fn a_file_that_is_gone_is_not_on_the_desk() {
    let (d, _t, files) = host().await;
    said(&d, &files, H, "a.md", 1_000);
    said(&d, &files, H, "b.md", 2_000);
    std::fs::remove_file(files.join("b.md")).unwrap();
    let got = docs(&d).await;
    assert_eq!((&got["unseen"], names(&got)), (&json!(1), vec!["a.md"]));
}

/// Another device's Host: what its device says, asked with `docs`; its serve never sees the word.
#[tokio::test]
async fn they_come_from_the_hosts_device() {
    let (mut b, _t, files) = host_as(OTHER, "Mac-B").await;
    let (a, _ta, _) = host().await;
    meet(&a, &b);
    log_in(&a, &b);
    let addr = said(&b, &files, H, "周报.md", 3_000);
    let got = docs_of(&a, json!({"cmd": "term_ls", "device": OTHER, "docs": true})).await;
    assert_eq!((&got["unseen"], &got["items"][0]["addr"]), (&json!(1), &json!(addr)), "{got}");
    assert!(addr.starts_with(&format!("rapp://{OTHER}/")));
    let told: Vec<Value> = all(&mut b.asked).into_iter().filter(|r| r["op"] == "told").collect();
    assert!(!told.is_empty() && told.iter().all(|r| r.get("docs").is_none()), "{told:?}");
    assert_eq!(docs_of(&a, json!({"cmd": "term_ls", "device": OTHER})).await, Value::Null);
    // Opened on b (by the owner, on any device: b's list says so): gone from what a is told.
    b.svc.state.res.mark_opened(H, &files.join("周报.md"));
    assert_eq!(docs_of(&a, json!({"cmd": "term_ls", "device": OTHER, "docs": true})).await, Value::Null);
}

/// A window that shows whatever it is handed, and keeps what that was.
fn window(d: &Dev) -> tokio::sync::mpsc::UnboundedReceiver<Value> {
    let (tell, got) = tokio::sync::mpsc::unbounded_channel();
    let mut rx = d.svc.state.views.listen();
    let state = d.svc.state.clone();
    tokio::spawn(async move {
        while let Ok(ask) = rx.recv().await {
            let id = ask["id"].as_u64().unwrap();
            let _ = tell.send(ask);
            state.views.answer(id, json!({"ok": true, "shown": "reader"}));
        }
    });
    got
}

/// `rapp view <target>`, asked by a program that stays.
async fn view(d: &Dev, target: &str) -> Value {
    let (_program, conn) = tokio::io::duplex(64);
    let state = d.svc.state.clone();
    crate::ipc::attended(&mut tokio::io::BufReader::new(conn), |asker| async move { crate::view::ipc(&state, &json!({"target": target}), asker).await }).await
}

#[tokio::test]
async fn rapp_view_of_an_address_or_a_path_is_the_owner_opening_it() {
    let (d, _t, files) = host().await;
    let a = said(&d, &files, H, "周报.md", 1_000);
    said(&d, &files, C, "小弟的.md", 2_000);
    // No window: nothing shown, nothing opened.
    let r = view(&d, &a).await;
    assert_eq!(r["code"], "no_window", "{r}");
    assert_eq!(docs(&d).await["unseen"], 2);
    let mut shown = window(&d);
    let r = view(&d, &a).await;
    let path = files.join("周报.md").to_str().unwrap().to_string();
    assert_eq!((&r["ok"], &r["kind"], &r["path"], &r["addr"]), (&json!(true), &json!("file"), &json!(path), &json!(a)), "{r}");
    let ask = shown.recv().await.unwrap();
    assert_eq!((&ask["kind"], &ask["path"], &ask["addr"]), (&json!("file"), &json!(path), &json!(a)));
    assert_eq!(names(&docs(&d).await), ["小弟的.md"]);
    // By its path, as `rapp view` took files before.
    let r = view(&d, files.join("小弟的.md").to_str().unwrap()).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(docs(&d).await, Value::Null);
}

#[tokio::test]
async fn rapp_view_of_what_is_not_on_a_list_is_not_found() {
    let (d, _t, files) = host().await;
    let _shown = window(&d);
    std::fs::write(files.join("x.md"), "x").unwrap();
    let not_handed = rapp_net::res_addr::format(ID, H, files.join("x.md").to_str().unwrap());
    assert_eq!(view(&d, &not_handed).await["code"], "not_found");
    assert_eq!(view(&d, "rapp://nonsense").await["code"], "usage");
    assert_eq!(crate::view::not_got("offline")["code"], "offline");
    assert_eq!(crate::view::not_got("not trusted")["code"], "offline");
    assert_eq!(crate::view::not_got("denied")["code"], "denied");
    assert_eq!(crate::view::not_got("gone")["code"], "not_found");
    assert_eq!(crate::view::not_got("whatever")["code"], "failed");
}

/// The file of another device's Host comes here first, then shows; that device has it as opened.
#[tokio::test]
async fn rapp_view_of_another_devices_address_gets_it_first() {
    let (b, _t, files) = host_as(OTHER, "Mac-B").await;
    let (a, _ta, _) = host().await;
    meet(&a, &b);
    log_in(&a, &b);
    let addr = said(&b, &files, H, "周报.md", 3_000);
    let mut shown = window(&a);
    let r = view(&a, &addr).await;
    assert_eq!((&r["ok"], &r["addr"]), (&json!(true), &json!(addr)), "{r}");
    let copy = PathBuf::from(r["path"].as_str().unwrap());
    assert!(copy.starts_with(std::fs::canonicalize(a.dir.path()).unwrap().join("files")) || copy.starts_with(a.dir.path().join("files")), "{copy:?}");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "# x");
    assert_eq!(shown.recv().await.unwrap()["path"], r["path"]);
    assert_eq!(docs_of(&a, json!({"cmd": "term_ls", "device": OTHER, "docs": true})).await, Value::Null);
    assert!(b.svc.state.res.list(H)[0].opened);
}

/// `chat ls` has them on the Host's line as the Host's device said them; the report's sample is what this prints.
#[tokio::test]
async fn chat_ls_has_the_papers_on_the_hosts_line() {
    let (d, _t, files) = host().await;
    said(&d, &files, H, "周报.md", 1_798_600_000_000);
    said(&d, &files, C, "对比表.md", 1_798_600_300_000);
    let mut v = Value::Null;
    for _ in 0..50 {
        v = ipc(&d, json!({"cmd": "chat_ls"})).await;
        if v["hosts"][0]["docs"].is_object() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let host = v["hosts"].as_array().unwrap().iter().find(|h| h["device"] == ID).unwrap_or_else(|| panic!("{v}"));
    assert_eq!((&host["term"], &host["docs"]["unseen"]), (&json!(H), &json!(2)), "{v}");
    assert_eq!(names(&host["docs"]), ["对比表.md", "周报.md"]);
    eprintln!("SAMPLE {}", serde_json::to_string_pretty(host).unwrap());
}

/// What `docs` costs (rt-docs report): `term_ls` without and with it, with 0, 20 and 500 files handed over, and `chat ls`
/// with them. Run by hand: `cargo test -p rapp-service --lib -- docs_tests::measure --ignored --nocapture`.
#[tokio::test]
#[ignore]
async fn measure() {
    let (d, _t, files) = host().await;
    // Until the device it knows and never reaches is no longer waited for (chat-ls-fast): not what is measured.
    for _ in 0..300 {
        let t = std::time::Instant::now();
        ipc(&d, json!({"cmd": "chat_ls"})).await;
        if t.elapsed() < std::time::Duration::from_millis(50) {
            break;
        }
    }
    for (n, step) in [(0usize, 0usize), (20, 20), (500, 480)] {
        for i in 0..step {
            said(&d, &files, H, &format!("f{}-{i}.md", n), 1_000 + i as u64);
        }
        let row = |docs: bool| {
            let d = &d;
            async move {
                let cmd = if docs { json!({"cmd": "term_ls", "docs": true}) } else { json!({"cmd": "term_ls"}) };
                let mut ms = Vec::new();
                for _ in 0..50 {
                    let t = std::time::Instant::now();
                    let r = d.ask(cmd.clone()).await;
                    assert_eq!(r["ok"], true);
                    ms.push(t.elapsed().as_secs_f64() * 1000.0);
                }
                ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
                (ms[25], ms[47])
            }
        };
        let (plain, plain90) = row(false).await;
        let (with, with90) = row(true).await;
        let mut chat = Vec::new();
        for _ in 0..30 {
            let t = std::time::Instant::now();
            let r = ipc(&d, json!({"cmd": "chat_ls"})).await;
            assert_eq!(r["ok"], true, "{r}");
            chat.push(t.elapsed().as_secs_f64() * 1000.0);
            tokio::time::sleep(std::time::Duration::from_millis(40)).await;
        }
        chat.sort_by(|a, b| a.partial_cmp(b).unwrap());
        eprintln!("MEASURE files={n} term_ls median {plain:.2} ms (p95 {plain90:.2}), with docs {with:.2} ms (p95 {with90:.2}); chat_ls median {:.2} ms (p95 {:.2})", chat[15], chat[28]);
    }
}
