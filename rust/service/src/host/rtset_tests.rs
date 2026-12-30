//! Themes and recruits against a real center service on 127.0.0.1.

use super::*;
use crate::host::center_test::{center, Cut, To};
use std::path::Path;
use std::sync::atomic::AtomicUsize;

const OWNER: &str = "591813612";
const HOST: &str = "785642303";
const CARD: &str = "hf-abcd2345";

fn place(t: &Path, me: &str) -> Place {
    Place { home: t.join(me), me: me.into(), host_dir: None }
}

fn at(h: i64) -> Now {
    Now { utc: "2026-12-31T00:00:00Z".parse::<chrono::DateTime<chrono::Utc>>().unwrap() + chrono::Duration::hours(h), offset: chrono::FixedOffset::east_opt(9 * 3600).unwrap() }
}

/// A made-up WebP that says it is `w` × `h`, `len` bytes long.
fn webp(w: u32, h: u32, alpha: bool, fill: u8, len: usize) -> Value {
    let mut b = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    b.extend_from_slice(&[if alpha { 0x10 } else { 0 }, 0, 0, 0]);
    b.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    b.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    b.resize(len.max(30), fill);
    json!(data_encoding::BASE64.encode(&b))
}

fn config() -> Value {
    json!({"size": [3072, 1728], "rim": [[0, 0.7], [1, 0.7]], "span": [0.1, 0.9], "head": [0.5, 0.2],
        "one": {"height": 0.5, "top": 0.2, "spacing": 0.2}, "two": {"height": 0.5, "top": 0.2, "spacing": 0.1, "back": 0.7, "haze": [168, 198, 228, 0.1]}})
}

fn theme(op: &str, name: &str, fill: u8, len: usize) -> Value {
    json!({"kind": "theme", "op": op, "name": name, "config": config(),
        "files": {"table-bg.webp": webp(3072, 1728, false, fill, len), "table-fg.webp": webp(3072, 1728, true, fill + 1, len)}})
}

fn with(mut v: Value, k: &str, x: Value) -> Value {
    v[k] = x;
    v
}

fn on(op: &str, id: &Value) -> Value {
    json!({"kind": "theme", "op": op, "id": id})
}

async fn doc_of(d: &To, name: &str) -> Value {
    get_with(&mut open(d).await.unwrap(), name).await.unwrap().1
}

fn pieces(id: &Value, item: &Value) -> Vec<String> {
    let scope = &id.as_str().unwrap()[3..];
    let of = |f: &Value| (0..f["parts"].as_u64().unwrap()).map(|k| format!("hfb-{scope}-{}-{k}", &f["sha256"].as_str().unwrap()[..16])).collect::<Vec<_>>();
    item["files"].as_object().unwrap().values().flat_map(of).collect()
}

#[tokio::test]
async fn a_host_only_puts_candidates_in() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let (host, owner) = (place(t.path(), HOST), place(t.path(), OWNER));
    let r = run(Some(&d), &host, &theme("submit", "夜里", 1, 300 * 1024), false, &at(0)).await;
    assert_eq!((r["ok"].clone(), r["status"].clone(), r["use"].clone()), (json!(true), json!("candidate"), Value::Null), "{r}");
    let id = r["id"].clone();
    for op in ["save", "keep", "use", "rm"] {
        assert_eq!(run(Some(&d), &host, &with(theme(op, "x", 1, 40), "id", id.clone()), false, &at(0)).await["error"], crate::ipc::OWNER_REFUSED, "{op}");
    }
    assert!(crate::ipc::OWNER_ONLY.contains(&"rt_set_own") && !crate::ipc::OWNER_ONLY.contains(&"rt_set"));
    assert_eq!(run(Some(&d), &owner, &on("use", &id), true, &at(1)).await["error"], "candidate");
    assert_eq!(run(Some(&d), &owner, &on("keep", &json!("夜里")), true, &at(1)).await["ok"], true);
    assert_eq!(run(Some(&d), &owner, &on("use", &id), true, &at(1)).await["use"], id);
    // Every device reads it; what it says it has goes without its bytes.
    let r = run(Some(&d), &host, &json!({"kind": "theme", "op": "get"}), false, &at(2)).await;
    assert_eq!((r["id"].clone(), r["name"].clone(), r["config"].clone()), (id, json!("夜里"), config()));
    assert_eq!(r["files"]["table-bg.webp"]["data"], webp(3072, 1728, false, 1, 300 * 1024));
    let have = json!([r["files"]["table-bg.webp"]["sha256"]]);
    let r = run(Some(&d), &host, &json!({"kind": "theme", "op": "get", "have": have}), false, &at(2)).await;
    assert!(r["files"]["table-bg.webp"]["data"].is_null() && r["files"]["table-fg.webp"]["data"].is_string());
    for bad in [json!({"kind": "cat", "op": "ls"}), json!({"kind": "theme", "op": "fly"}), json!({"kind": "theme", "op": "use"}), with(theme("submit", " ", 1, 40), "name", json!(" "))] {
        assert_eq!(run(Some(&d), &owner, &bad, true, &at(2)).await["error"], "usage", "{bad}");
    }
}

#[tokio::test]
async fn two_kept_and_switched_send_nothing_again() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let owner = place(t.path(), OWNER);
    let a = run(Some(&d), &owner, &with(theme("save", "白天", 1, 300 * 1024), "use", json!(true)), true, &at(0)).await;
    let b = run(Some(&d), &owner, &theme("save", "夜里", 9, 300 * 1024), true, &at(1)).await;
    assert_eq!((b["status"].clone(), b["use"].clone()), (json!("kept"), a["id"].clone()), "{b}");
    // Less can go up now than one picture.
    let little = Cut { to: d.0.lock().unwrap().unwrap(), left: Arc::new(AtomicUsize::new(60 * 1024)) };
    for id in [&b["id"], &a["id"], &b["id"]] {
        assert_eq!(run(Some(&little), &owner, &on("use", id), true, &at(2)).await["use"], *id);
    }
    assert_eq!(run(Some(&d), &owner, &on("rm", &b["id"]), true, &at(3)).await["error"], "in_use");
    let item = doc_of(&d, &format!("rt-theme-{}", a["id"].as_str().unwrap())).await;
    let there = pieces(&a["id"], &item);
    assert_eq!(there.len(), 4);
    assert!(doc_of(&d, &there[0]).await.is_object());
    assert_eq!(run(Some(&d), &owner, &on("rm", &a["id"]), true, &at(3)).await["ok"], true);
    for p in &there {
        assert_eq!(doc_of(&d, p).await, Value::Null, "taken out with it");
    }
    let r = run(Some(&d), &owner, &json!({"kind": "theme", "op": "use", "default": true}), true, &at(4)).await;
    assert_eq!((r["ok"].clone(), r["use"].clone()), (json!(true), Value::Null), "back to what ships with the app");
    assert_eq!(run(Some(&d), &owner, &json!({"kind": "theme", "op": "get"}), true, &at(4)).await["id"], Value::Null);
}

#[tokio::test]
async fn one_part_changed_and_the_rest_from_base() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let owner = place(t.path(), OWNER);
    let a = run(Some(&d), &owner, &with(theme("save", "白天", 1, 200 * 1024), "use", json!(true)), true, &at(0)).await;
    let bg = webp(3072, 1728, false, 77, 5000);
    let cmd = json!({"kind": "theme", "op": "submit", "name": "换了底图", "base": "白天", "files": {"table-bg.webp": bg}});
    let host = place(t.path(), HOST);
    let b = run(Some(&d), &host, &cmd, false, &at(1)).await;
    assert_eq!(b["ok"], true, "{b}");
    let get = |id: Value| on("get", &id);
    let (old, new) = (run(Some(&d), &host, &get(a["id"].clone()), false, &at(2)).await, run(Some(&d), &host, &get(b["id"].clone()), false, &at(2)).await);
    assert_eq!((new["files"]["table-bg.webp"]["data"].clone(), new["files"]["table-fg.webp"].clone()), (bg, old["files"]["table-fg.webp"].clone()));
    assert_eq!((new["config"].clone(), old["files"]["table-bg.webp"]["data"].clone()), (config(), webp(3072, 1728, false, 1, 200 * 1024)));
    // A name in the configuration follows the new one.
    let mut named = theme("save", "晚上", 1, 200 * 1024);
    named["config"]["name"] = json!("晚上");
    assert_eq!(run(Some(&d), &owner, &named, true, &at(2)).await["ok"], true);
    let c = run(Some(&d), &host, &json!({"kind": "theme", "op": "submit", "name": "晚上二", "base": "晚上", "files": {}}), false, &at(2)).await;
    assert_eq!(run(Some(&d), &host, &get(c["id"].clone()), false, &at(2)).await["config"]["name"], "晚上二", "{c}");
    // The one it came from gone, it is still whole, read by a device that has kept nothing.
    run(Some(&d), &owner, &json!({"kind": "theme", "op": "use", "default": true}), true, &at(3)).await;
    assert_eq!(run(Some(&d), &owner, &on("rm", &a["id"]), true, &at(3)).await["ok"], true);
    let r = run(Some(&d), &place(t.path(), "100200300"), &get(b["id"].clone()), false, &at(4)).await;
    assert_eq!(r["files"], new["files"]);
    assert_eq!(run(Some(&d), &host, &with(cmd, "base", json!("没有")), false, &at(4)).await["error"], "unknown");
}

#[tokio::test]
async fn not_as_the_spec_has_it_leaves_nothing() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let host = place(t.path(), HOST);
    let mut odd = theme("submit", "x", 1, 40);
    odd["files"]["table-top.webp"] = webp(10, 10, true, 1, 40);
    odd["config"]["screen"] = json!([0.9, 0, 0.3, 0.2]);
    let r = run(Some(&d), &host, &odd, false, &at(0)).await;
    assert_eq!((r["error"].clone(), r["problems"].as_array().unwrap().len()), (json!("check"), 2), "{r}");
    let r = run(Some(&d), &host, &theme("submit", "x", 1, 1600 * 1024), false, &at(0)).await;
    assert_eq!((r["error"].clone(), r["max"].clone()), (json!("too_big"), json!(3 << 20)));
    assert_eq!(doc_of(&d, "rt-theme").await, Value::Null);
    let cut = Cut { to: d.0.lock().unwrap().unwrap(), left: Arc::new(AtomicUsize::new(300 * 1024)) };
    let cmd = theme("submit", "x", 1, 400 * 1024);
    assert_eq!(run(Some(&cut), &host, &cmd, false, &at(0)).await["ok"], false);
    assert_eq!(doc_of(&d, "rt-theme").await, Value::Null, "broken off: in no list");
    assert_eq!(run(Some(&d), &host, &cmd, false, &at(0)).await["ok"], true);
    assert_eq!(run(None::<&To>, &host, &cmd, false, &at(0)).await["error"], "no_center");
}

#[tokio::test]
async fn now_is_what_every_device_shows() {
    let t = tempfile::tempdir().unwrap();
    let (d, _h) = center().await;
    let (owner, host) = (place(t.path(), OWNER), place(t.path(), HOST));
    let r = run(Some(&d), &owner, &json!({"op": "now"}), false, &at(0)).await;
    assert_eq!(r, json!({"ok": true, "theme": null, "recruit": null, "hosts": [], "center": true}), "nothing put in yet");
    let card = |dev: &str, st: &str| json!({"v": 1, "id": CARD, "device": dev, "status": st, "names": [{"name": "托尼 A"}]});
    let seed = |c: Value| json!({"v": 1, "cards": {CARD: c}});
    let mut c = open(&d).await.unwrap();
    let doc = seed(card(HOST, "sealed"));
    try_edit_with(&mut c, "host-face", 1, &|_| Ok::<_, ()>(doc.clone())).await.unwrap().unwrap();
    let states = ["idle", "work", "report", "wait"];
    let files: serde_json::Map<String, Value> = states.iter().map(|s| (format!("{s}.webp"), webp(1536, 2048, true, 5, 900))).collect();
    let names: serde_json::Map<String, Value> = states.iter().map(|s| (s.to_string(), json!(format!("{s}.webp")))).collect();
    let manifest = json!({"v": 1, "kind": "stills", "name": "新人", "color": "#8a8f98", "states": names, "framing": {"x": 0.5, "y": 0.1, "scale": 1}, "source": {"rights": "测试用"}});
    let r = crate::host::wear::run(Some(&d), &host, &json!({"op": "add", "manifest": manifest, "files": files, "wear": true}), false, &at(0)).await;
    assert_eq!(r["ok"], true, "{r}");
    let of = r["outfit"].clone();
    let r = run(Some(&d), &owner, &json!({"kind": "recruit", "op": "save", "name": "新人", "config": manifest, "files": files, "use": true}), true, &at(0)).await;
    assert_eq!(r["ok"], true, "{r}");
    let th = run(Some(&d), &owner, &with(theme("save", "白天", 1, 900), "use", json!(true)), true, &at(0)).await;
    let now = run(Some(&d), &owner, &json!({"op": "now"}), false, &at(1)).await;
    assert_eq!((now["theme"]["id"].clone(), now["theme"]["config"].clone(), now["recruit"]["id"].clone()), (th["id"].clone(), config(), r["id"].clone()));
    assert_eq!((now["hosts"][0]["device"].clone(), now["hosts"][0]["outfit"].clone(), now["hosts"][0]["name"].clone()), (json!(HOST), of, json!("托尼 A")));
    assert!(now["hosts"][0]["files"]["idle.webp"]["sha256"].is_string() && now["hosts"][0]["files"]["idle.webp"]["data"].is_null());
    // Not reached: the same, from what was kept.
    let off = run(None::<&To>, &owner, &json!({"op": "now"}), false, &at(2)).await;
    assert_eq!(off, with(now, "center", json!(false)));
    let get = run(None::<&To>, &owner, &json!({"kind": "theme", "op": "get"}), false, &at(2)).await;
    assert_eq!((get["ok"].clone(), get["center"].clone()), (json!(true), json!(false)), "{get}");
    // An item the list names that is not there: named, without its files.
    let name = format!("rt-theme-{}", th["id"].as_str().unwrap());
    try_edit_with(&mut c, &name, 9, &|_| Ok::<_, ()>(Value::Null)).await.unwrap().unwrap();
    let now = run(Some(&d), &owner, &json!({"op": "now"}), false, &at(3)).await;
    assert_eq!((now["theme"]["id"].clone(), now["theme"]["files"].clone()), (th["id"].clone(), Value::Null));
}
