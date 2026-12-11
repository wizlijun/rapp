#![cfg(unix)]
//! 分享外链 between devices (spec 2026-12-11-rapp-share-link): this device's own file through IPC, a file another device's
//! session handed over, the hub of an app with no service, and a device too old for it. The Worker is a fake on 127.0.0.1.

mod common;

use common::res_rig::*;
use common::*;
use rapp_net::line::err;
use rapp_service::link_fake::FakeWorker;
use rapp_wire::Key;
use serde_json::{json, Value};

const KEY: &str = "sEcReT-kEy-123";

/// `cmd` with the settings of `w` for `days`.
fn linking(mut cmd: Value, w: &FakeWorker, days: u64) -> Value {
    let o = cmd.as_object_mut().unwrap();
    o.insert("base".into(), json!(w.base));
    o.insert("key".into(), json!(KEY));
    o.insert("days".into(), json!(days));
    cmd
}

/// The `link` lines of a trace.
fn links(trace: Vec<Value>) -> Vec<Value> {
    trace.into_iter().filter(|l| l["op"] == "link").collect()
}

fn paths(w: &FakeWorker) -> Vec<String> {
    w.seen().into_iter().map(|s| s.path).collect()
}

#[tokio::test]
async fn this_device_links_its_own_file() {
    let w = FakeWorker::start(KEY).await;
    let a = Rig::start_on(bins()).await;
    a.file("图.png", "png");
    let f = a.file("周报.md", "# 周报\n\n![](图.png)\n");
    let r = a.ipc(linking(json!({"cmd":"res_link","path":f}), &w, 30)).await;
    assert!(r["ok"] == true && r["url"].as_str().unwrap().starts_with(&w.base), "{r}");
    assert!(r["updated"] == false && r["expires_at"].is_u64(), "{r}");
    assert_eq!(paths(&w), ["/upload", "/publish"]);
    // `<data>/local/` is denied as `~/.ssh` is.
    let ssh = a.home.join(".ssh/x.md");
    std::fs::create_dir_all(ssh.parent().unwrap()).unwrap();
    std::fs::write(&ssh, "# x").unwrap();
    assert_eq!(a.ipc(linking(json!({"cmd":"res_link","path":ssh}), &w, 30)).await, err("denied"));
    assert_eq!(a.ipc(linking(json!({"cmd":"res_link","path":f}), &w, 5)).await, err("bad settings"));
    assert_eq!(a.ipc(json!({"cmd":"res_link","path":f})).await, err("bad settings"));
    assert_eq!(paths(&w).len(), 2, "nothing more was sent");
    let lines = links(a.trace());
    let seen: Vec<Value> = lines.iter().map(|l| json!([l["dir"], l["peer"], l["term"], l["path"], l["bytes"], l["ui"], l["result"]])).collect();
    assert_eq!(seen, [json!(["local", null, "", f, 0, true, "ok"]), json!(["local", null, "", ssh, 0, true, "denied"])]);
    assert!(!format!("{lines:?}").contains(&w.base), "no address in the trace");
    a.log_has_no(KEY);
    let records = std::fs::read_to_string(a.root.join("local/share-links.json")).unwrap();
    assert!(!records.contains(KEY));
}

#[tokio::test]
async fn another_device_links_a_handed_over_file() {
    let w = FakeWorker::start(KEY).await;
    let (a, c) = pair().await;
    let (f, _) = a.hand(WORK, "a.md", b"# a\n").await;
    let r = c.ipc(linking(json!({"cmd":"res_link","device":a.id,"term":WORK,"path":f}), &w, 30)).await;
    assert!(r["ok"] == true && r["updated"] == false, "{r}");
    let url = r["url"].as_str().unwrap();
    assert!(url.starts_with(&w.base), "{r}");
    // Without a session: the one whose list has it.
    let again = c.ipc(linking(json!({"cmd":"res_link","device":a.id,"path":f}), &w, 30)).await;
    assert!(again["ok"] == true && again["url"] == url && again["updated"] == true, "{again}");
    let other = a.file("b.md", "# b");
    for cmd in [json!({"cmd":"res_link","device":a.id,"path":other}), json!({"cmd":"res_link","device":a.id,"term":WORK,"path":other})] {
        assert_eq!(c.ipc(linking(cmd, &w, 30)).await, err("not handed over"));
    }
    assert_eq!(c.ipc(linking(json!({"cmd":"res_link","device":a.id,"path":f}), &w, 1)).await, err("bad settings"));
    let lines = links(a.trace());
    let seen: Vec<Value> = lines.iter().map(|l| json!([l["dir"], l["peer"], l["term"], l["result"]])).collect();
    let want = |term: &str, result: &str| json!(["out", c.id, term, result]);
    assert_eq!(seen, [want(WORK, "ok"), want(WORK, "ok"), want("", "not handed over"), want(WORK, "not handed over")]);
    assert_eq!(lines[0]["path"], json!(f));
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_link" && v["result"] == "not handed over").await;
    assert_eq!(l["op"], "res_link", "{l}");
    a.log_has_no(KEY);
    c.log_has_no(KEY);
    assert!(links(c.trace()).is_empty(), "the trace is the device's that has the file");
}

#[tokio::test]
async fn the_phone_asks_through_its_hub() {
    let key = Key::new_local();
    let w = FakeWorker::start(KEY).await;
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (f, _) = a.hand(WORK, "a.md", b"# a\n").await;
    let (pdf, _) = a.hand(WORK, "a.pdf", b"%PDF").await;
    let (big, _) = a.hand(WORK, "big.html", b"").await;
    std::fs::File::options().write(true).open(&big).unwrap().set_len(26 << 20).unwrap();
    let mut p = Phone::of(&a, &key).await;
    let r = p.call(linking(json!({"cmd":"res_link","id":a.id,"term":WORK,"path":f}), &w, 0)).await;
    let url = r["url"].as_str().unwrap_or_else(|| panic!("{r}")).to_string();
    assert!(url.starts_with(&w.base), "{r}");
    assert_eq!(r, json!({"event":"res_link","id":a.id,"url":url,"expires_at":null,"updated":false}));
    let r = p.call(linking(json!({"cmd":"res_link","id":a.id,"path":f}), &w, 0)).await;
    assert_eq!((&r["event"], &r["url"], &r["updated"]), (&json!("res_link"), &json!(url), &json!(true)), "{r}");
    assert_eq!(p.call(linking(json!({"cmd":"res_link","id":a.id,"term":WORK,"path":pdf}), &w, 0)).await, failed("unsupported kind"));
    let r = p.call(linking(json!({"cmd":"res_link","id":a.id,"term":WORK,"path":big}), &w, 0)).await;
    assert_eq!(r, json!({"event":"error","error":"too big","name":"big.html"}));
    assert_eq!(p.call(linking(json!({"cmd":"res_link","id":a.id,"path":f}), &w, 3)).await, failed("bad settings"));
    p.log_has_no(KEY);
    a.log_has_no(KEY);
}

#[tokio::test]
async fn an_old_device_links_nothing() {
    let key = Key::new_local();
    let w = FakeWorker::start(KEY).await;
    let (addr, _ep) = fake_device(&key, err("unknown op"));
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.lists("123456789", std::slice::from_ref(&addr));
    let r = b.ipc(linking(json!({"cmd":"res_link","device":"123456789","term":WORK,"path":"/a.md"}), &w, 30)).await;
    assert_eq!(r, err("unknown op"));
    let mut p = Phone::start(&key, "123456789", &addr);
    let r = p.call(linking(json!({"cmd":"res_link","id":"123456789","term":WORK,"path":"/a.md"}), &w, 30)).await;
    assert_eq!(r, failed("unknown op"));
    assert!(w.seen().is_empty());
    b.log_has_no(KEY);
    p.log_has_no(KEY);
}
