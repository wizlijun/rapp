//! The `rules` builtin: the state rules every app shares, every version kept (`api/rules.md`).

mod common;

use common::{get, put, recv, request, start, watch};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const A: &str = "200000000";
const B: &str = "300000000";

fn version(at: u64, device: &str, text: &str) -> String {
    json!({"at": at, "device": device, "text": text}).to_string()
}

async fn put_v(addr: std::net::SocketAddr, name: &str, at: u64, device: &str, text: &str) -> (u16, Option<Value>) {
    put(addr, &format!("/rules/v1/pack/{name}"), &version(at, device, text)).await
}

async fn del(addr: std::net::SocketAddr, path: &str) -> (u16, Value) {
    request(addr, "DELETE", path, "").await
}

#[tokio::test]
async fn routes_list_rules_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"rules","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn every_put_is_a_version_and_the_highest_at_is_current() {
    let addr = start(Config::default()).await;
    let (c, all) = get(addr, "/rules/v1/all").await;
    assert_eq!(c, 200);
    let store = all["store"].clone();
    assert_eq!(all, json!({"store": store, "packs": {}, "gone": {}}));
    assert_eq!(put_v(addr, "claude", 10, A, "v10").await, (200, Some(json!({"current":10}))));
    // An older version that comes later only goes into the history.
    assert_eq!(put_v(addr, "claude", 5, B, "v5").await, (200, Some(json!({"current":10}))));
    // The same at: the larger device wins.
    assert_eq!(put_v(addr, "claude", 10, "100000000", "small").await, (200, Some(json!({"current":10}))));
    assert_eq!(get(addr, "/rules/v1/all").await.1["packs"]["claude"], json!({"at":10,"device":A,"text":"v10"}));
    assert_eq!(put_v(addr, "claude", 10, B, "big").await, (200, Some(json!({"current":10}))));
    assert_eq!(get(addr, "/rules/v1/all").await.1["packs"]["claude"], json!({"at":10,"device":B,"text":"big"}));
    // The same at and device again replaces that version.
    assert_eq!(put_v(addr, "claude", 10, B, "bigger").await.0, 200);
    let h = get(addr, "/rules/v1/pack/claude/history").await;
    assert_eq!(
        h,
        (200, json!({"versions":[
            {"at":10,"device":B,"size":6,"deleted":false},
            {"at":10,"device":A,"size":3,"deleted":false},
            {"at":10,"device":"100000000","size":5,"deleted":false},
            {"at":5,"device":B,"size":2,"deleted":false}]}))
    );
    assert_eq!(get(addr, &format!("/rules/v1/pack/claude/v/5?device={B}")).await, (200, json!({"at":5,"device":B,"text":"v5"})));
    assert_eq!(get(addr, &format!("/rules/v1/pack/claude/v/6?device={B}")).await.0, 404);
    assert_eq!(get(addr, "/rules/v1/pack/claude/v/5?device=1").await.0, 404);
}

#[tokio::test]
async fn a_removal_is_a_version_too() {
    let addr = start(Config::default()).await;
    assert_eq!(put_v(addr, "p", 10, A, "x").await.0, 200);
    // An older removal does not remove it.
    assert_eq!(del(addr, &format!("/rules/v1/pack/p?at=9&device={A}")).await, (200, json!({"current":10})));
    assert_eq!(get(addr, "/rules/v1/all").await.1["packs"]["p"]["at"], 10);
    assert_eq!(del(addr, &format!("/rules/v1/pack/p?at=11&device={B}")).await, (200, json!({"current":11})));
    let all = get(addr, "/rules/v1/all").await.1;
    assert_eq!((all["packs"].clone(), all["gone"].clone()), (json!({}), json!({"p":{"at":11,"device":B}})));
    assert_eq!(get(addr, &format!("/rules/v1/pack/p/v/11?device={B}")).await.1, json!({"at":11,"device":B,"deleted":true}));
    assert_eq!(get(addr, "/rules/v1/pack/p/history").await.1["versions"][0], json!({"at":11,"device":B,"size":0,"deleted":true}));
    // Restoring is a new version, later still.
    assert_eq!(put_v(addr, "p", 12, A, "x").await, (200, Some(json!({"current":12}))));
    assert_eq!(get(addr, "/rules/v1/all").await.1["gone"], json!({}));
    assert_eq!(get(addr, "/rules/v1/pack/p/history").await.1["versions"].as_array().unwrap().len(), 4);
}

#[tokio::test]
async fn history_cleanup_never_deletes_the_current_version() {
    let addr = start(Config::default()).await;
    for at in [1, 2, 3] {
        assert_eq!(put_v(addr, "p", at, A, "x").await.0, 200);
    }
    // 3 is current: versions 1 and 2 go, 3 stays even when `before` is past it.
    assert_eq!(del(addr, "/rules/v1/pack/p/history?before=3").await, (200, json!({"dropped":2})));
    assert_eq!(del(addr, "/rules/v1/pack/p/history?before=999").await, (200, json!({"dropped":0})));
    assert_eq!(get(addr, "/rules/v1/pack/p/history").await.1, json!({"versions":[{"at":3,"device":A,"size":1,"deleted":false}]}));
    assert_eq!(get(addr, "/rules/v1/all").await.1["packs"]["p"]["at"], 3);
    assert_eq!(del(addr, "/rules/v1/pack/none/history?before=3").await.0, 404);
    assert_eq!(del(addr, "/rules/v1/pack/p/history").await.0, 400);
}

#[tokio::test]
async fn bad_requests() {
    let addr = start(Config::default()).await;
    let bad = (400, Some(json!({"error":"bad request"})));
    let long = "x".repeat(121);
    for name in ["a%2Fb", ".x", "a%5Cb", "%FF", long.as_str(), "%E8%A7%84".repeat(41).as_str()] {
        assert_eq!(put(addr, &format!("/rules/v1/pack/{name}"), &version(1, A, "t")).await, bad, "{name}");
    }
    for body in ["", "[]", r#"{"at":1,"device":"1"}"#, r#"{"at":1,"text":"t"}"#, r#"{"device":"1","text":"t"}"#,
        r#"{"at":1,"device":"a/b","text":"t"}"#, r#"{"at":1,"device":".a","text":"t"}"#, r#"{"at":1,"device":"","text":"t"}"#,
        r#"{"at":1,"device":"1","text":1}"#] {
        assert_eq!(put(addr, "/rules/v1/pack/p", body).await, bad, "{body}");
    }
    let bad = (400, json!({"error":"bad request"}));
    for q in ["", "?at=1", "?device=1", "?at=x&device=1", "?at=1&device=a%2Fb"] {
        assert_eq!(del(addr, &format!("/rules/v1/pack/p{q}")).await, bad, "{q}");
    }
    assert_eq!(get(addr, "/rules/v1/pack/p/v/x?device=1").await, bad);
    assert_eq!(get(addr, "/rules/v1/pack/p/v/1").await, bad);
    assert_eq!(get(addr, "/rules/v1/pack/none/history").await, (404, json!({"error":"not found"})));
    let na = (405, json!({"error":"method not allowed"}));
    assert_eq!(get(addr, "/rules/v1/pack/p").await, na);
    assert_eq!(request(addr, "POST", "/rules/v1/all", "").await, na);
    assert_eq!(put(addr, "/rules/v1/pack/p/history", "").await.0, 405);
    assert_eq!(del(addr, "/rules/v1/pack/p/v/1?device=1").await, na);
    for p in ["/rules/v1/", "/rules/v1/pack", "/rules/v1/pack/p/x", "/rules/v1/pack/p/v", "/rules/v1/pack/p/v/1/x"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
    assert_eq!(put(addr, "/rules/v1/pack/p", &version(1, A, &"x".repeat(2 * 1024 * 1024))).await.0, 413);
}

#[tokio::test]
async fn watch_pushes_only_when_the_current_version_changes() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(put_v(addr, "规则", 10, A, "x").await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"rules.pack","name":"规则"}));
    assert_eq!(put_v(addr, "%E8%A7%84%E5%88%99", 5, A, "old").await.0, 200);
    assert_eq!(put_v(addr, "p", 1, A, "x").await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"rules.pack","name":"p"}));
    assert_eq!(del(addr, &format!("/rules/v1/pack/p?at=2&device={A}")).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"rules.pack","name":"p"}));
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn versions_are_files_and_survive_restart() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    assert_eq!(put_v(addr, "claude.json", 10, A, "v10").await.0, 200);
    assert_eq!(put_v(addr, "claude.json", 5, B, "v5").await.0, 200);
    assert_eq!(put_v(addr, "claude.json", 3, B, "v3").await.0, 200);
    assert_eq!(del(addr, &format!("/rules/v1/pack/gone?at=4&device={A}")).await.0, 200);
    assert_eq!(del(addr, "/rules/v1/pack/claude.json/history?before=4").await, (200, json!({"dropped":1})));
    let all = get(addr, "/rules/v1/all").await.1;
    let history = get(addr, "/rules/v1/pack/claude.json/history").await.1;
    let size = get(addr, "/v1/health").await.1["size"]["rules"].as_u64().unwrap();
    task.abort();
    let _ = task.await;
    let dir = d.path().join("data/rules");
    let pack = dir.join("636c617564652e6a736f6e"); // "claude.json" in hex
    let mut files: Vec<String> = std::fs::read_dir(&pack).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    files.sort();
    assert_eq!(files, [format!("10-{A}.json"), format!("5-{B}.json")]);
    let v: Value = serde_json::from_slice(&std::fs::read(pack.join(format!("10-{A}.json"))).unwrap()).unwrap();
    assert_eq!(v, json!({"at":10,"device":A,"text":"v10"}));
    let total: u64 = walk(&dir);
    assert_eq!(size, total);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&pack), mode(&pack.join(format!("10-{A}.json")))), (0o700, 0o700, 0o600));
    }
    // A stray file is skipped, not fatal.
    std::fs::write(pack.join("junk.json"), "{").unwrap();
    std::fs::write(pack.join(format!("11-{A}.json")), json!({"at":12,"device":A,"text":"lies"}).to_string()).unwrap();
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/rules/v1/all").await.1, all);
    assert_eq!(get(addr, "/rules/v1/pack/claude.json/history").await.1, history);
}

fn walk(p: &std::path::Path) -> u64 {
    let m = std::fs::metadata(p).unwrap();
    if !m.is_dir() {
        return m.len();
    }
    std::fs::read_dir(p).unwrap().map(|e| walk(&e.unwrap().path())).sum()
}

#[tokio::test]
async fn memory_mode_store_changes_per_start() {
    let (a, b) = (start(Config::default()).await, start(Config::default()).await);
    let (sa, sb) = (get(a, "/rules/v1/all").await.1["store"].clone(), get(b, "/rules/v1/all").await.1["store"].clone());
    assert_ne!(sa, sb);
    assert_eq!(put_v(a, "p", 1, A, "x").await.0, 200);
    let one = json!({"at":1,"device":A,"text":"x"}).to_string().len() as u64;
    assert_eq!(get(a, "/v1/health").await.1["size"]["rules"], one);
    assert_eq!(get(b, "/rules/v1/all").await.1["packs"], json!({}));
}
