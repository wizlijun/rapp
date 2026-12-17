//! The `who` builtin: the directory of what each Host takes on and which services run on its device
//! (`api/who.md`).

mod common;

use std::net::SocketAddr;
use std::time::Duration;

use common::{get, post, recv, request, start, watch};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const DEV: &str = "250068177";

fn sid(name: &str) -> String {
    format!("svc:{DEV}:{name}")
}

fn svc(name: &str) -> Value {
    json!({"device": DEV, "name": name, "title": "语音转文字", "does": "把录音转成文字",
           "runs_in": {"term": name}, "check": {"port": 8790}, "ports": [8790]})
}

fn host() -> Value {
    json!({"device": DEV, "device_name": "MacBook", "name": "森·太一", "duties": []})
}

async fn put_rec(addr: SocketAddr, id: &str, rec: &Value, base: Option<u64>) -> (u16, Value) {
    let q = base.map_or(String::new(), |b| format!("?base={b}"));
    request(addr, "PUT", &format!("/who/v1/entry/{id}{q}"), &rec.to_string()).await
}

async fn delete(addr: SocketAddr, id: &str, base: Option<u64>) -> (u16, Value) {
    let q = base.map_or(String::new(), |b| format!("?base={b}"));
    request(addr, "DELETE", &format!("/who/v1/entry/{id}{q}"), "").await
}

async fn seen(addr: SocketAddr, items: Value) -> (u16, Value) {
    post(addr, "/who/v1/seen", &json!({ "items": items }).to_string()).await
}

fn ms_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64
}

fn is_store(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 16 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
}

#[tokio::test]
async fn put_then_all() {
    let addr = start(Config::default()).await;
    let empty = get(addr, "/who/v1/all").await;
    assert_eq!(empty.0, 200);
    assert!(is_store(&empty.1["store"]), "{}", empty.1);
    assert_eq!((empty.1["seq"].clone(), empty.1["entries"].clone(), empty.1["seen"].clone()), (json!(0), json!({}), json!({})));
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    let before = ms_now();
    assert_eq!(put_rec(addr, &sid("asr"), &svc("asr"), None).await, (200, json!({"v":1})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.changed","id":sid("asr"),"v":1}));
    let all = get(addr, "/who/v1/all").await.1;
    assert_eq!(all["store"], empty.1["store"]);
    assert_eq!(all["seq"], 1);
    let e = &all["entries"][sid("asr")];
    assert_eq!((e["v"].clone(), e["rec"].clone()), (json!(1), svc("asr")));
    let at = e["at"].as_u64().unwrap();
    assert!(at >= before && at <= ms_now(), "{at}");
    let mut changed = svc("asr");
    changed["does"] = json!("把录音和视频转成文字");
    assert_eq!(put_rec(addr, &sid("asr"), &changed, None).await, (200, json!({"v":2})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.changed","id":sid("asr"),"v":2}));
    let all = get(addr, "/who/v1/all").await.1;
    assert_eq!((all["seq"].clone(), all["entries"][sid("asr")]["v"].clone()), (json!(2), json!(2)));
    assert_eq!(all["entries"][sid("asr")]["rec"], changed);
    // An id in a path may come URL-encoded.
    assert_eq!(put_rec(addr, &format!("host%3A{DEV}"), &host(), None).await, (200, json!({"v":1})));
    assert_eq!(get(addr, "/who/v1/all").await.1["entries"][format!("host:{DEV}")]["rec"], host());
}

#[tokio::test]
async fn put_with_stale_base_is_409() {
    let addr = start(Config::default()).await;
    // base=0: there should be none yet.
    assert_eq!(put_rec(addr, &sid("asr"), &svc("asr"), Some(0)).await, (200, json!({"v":1})));
    assert_eq!(put_rec(addr, &sid("asr"), &svc("asr"), Some(1)).await, (200, json!({"v":2})));
    let all = get(addr, "/who/v1/all").await.1;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    let mut other = svc("asr");
    other["title"] = json!("别的");
    for base in [1, 0, 3] {
        assert_eq!(put_rec(addr, &sid("asr"), &other, Some(base)).await, (409, json!({"v":2})), "{base}");
    }
    assert_eq!(get(addr, "/who/v1/all").await.1, all);
    // Nothing was pushed for the refused ones.
    assert_eq!(put_rec(addr, &sid("ocr"), &svc("ocr"), Some(0)).await, (200, json!({"v":1})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.changed","id":sid("ocr"),"v":1}));
    // A base for one that is not there: 409 with 0.
    assert_eq!(put_rec(addr, &sid("tts"), &svc("tts"), Some(1)).await, (409, json!({"v":0})));
}

#[tokio::test]
async fn delete_keeps_history() {
    let addr = start(Config::default()).await;
    assert_eq!(delete(addr, &sid("asr"), None).await, (404, json!({"error":"not found"})));
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"up","at":5}])).await.0, 200);
    assert_eq!(delete(addr, &sid("asr"), Some(1)).await, (409, json!({"v":2})));
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(delete(addr, &sid("asr"), Some(2)).await, (200, json!({"v":3})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.changed","id":sid("asr"),"v":3}));
    let all = get(addr, "/who/v1/all").await.1;
    assert_eq!((all["entries"].clone(), all["seen"].clone()), (json!({}), json!({})));
    let log = get(addr, &format!("/who/v1/log?id={}", sid("asr"))).await.1;
    let items = log["items"].as_array().unwrap();
    let versions: Vec<&Value> = items.iter().filter(|i| i.get("v").is_some()).collect();
    assert_eq!(versions.len(), 3, "{log}");
    assert_eq!(items[0]["rec"], Value::Null);
    assert_eq!((items[0]["v"].clone(), items[0]["by"].clone()), (json!(3), json!(DEV)));
    assert_eq!(delete(addr, &sid("asr"), None).await.0, 404);
    // Written again after a delete: base 0, and the version goes on from the delete's.
    assert_eq!(put_rec(addr, &sid("asr"), &svc("asr"), Some(0)).await, (200, json!({"v":4})));
    let log = get(addr, &format!("/who/v1/log?id={}", sid("asr"))).await.1;
    let vs: Vec<u64> = log["items"].as_array().unwrap().iter().filter_map(|i| i["v"].as_u64()).collect();
    assert_eq!(vs, [4, 3, 2, 1]);
    // The first report after it is a flip again.
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"up","at":6}])).await.1, json!({"flipped":[{"id":sid("asr"),"state":"up"}]}));
}

#[tokio::test]
async fn bad_ids_and_sizes() {
    let addr = start(Config::default()).await;
    let bad = (400, json!({"error":"bad request"}));
    for id in ["svc:25006817:asr", "svc:250068177:ASR", "host:x", "who:250068177", "", "svc%3A250068177%3A-a", "%zz"] {
        assert_eq!(put_rec(addr, id, &svc("asr"), None).await, bad, "{id}");
    }
    let mut other_dev = svc("asr");
    other_dev["device"] = json!("111111111");
    assert_eq!(put_rec(addr, &sid("asr"), &other_dev, None).await, bad);
    assert_eq!(put_rec(addr, &sid("ocr"), &svc("asr"), None).await, bad);
    for body in ["not json", "[]", "\"x\""] {
        assert_eq!(request(addr, "PUT", &format!("/who/v1/entry/{}", sid("asr")), body).await, bad, "{body}");
    }
    for q in ["base=", "base=x", "base=-1"] {
        assert_eq!(request(addr, "PUT", &format!("/who/v1/entry/{}?{q}", sid("asr")), &svc("asr").to_string()).await, bad, "{q}");
        assert_eq!(request(addr, "DELETE", &format!("/who/v1/entry/{}?{q}", sid("asr")), "").await, bad, "{q}");
    }
    assert_eq!(delete(addr, "host:x", None).await, bad);
    // One entry at most 16 KiB.
    let mut big = svc("asr");
    big["how"] = json!("x".repeat(16 * 1024));
    assert_eq!(put_rec(addr, &sid("asr"), &big, None).await.0, 413);
    let mut fits = svc("asr");
    let pad = 16 * 1024 - fits.to_string().len() - r#","how":"""#.len();
    fits["how"] = json!("x".repeat(pad));
    assert_eq!(fits.to_string().len(), 16 * 1024);
    assert_eq!(put_rec(addr, &sid("asr"), &fits, None).await, (200, json!({"v":1})));
    assert_eq!(get(addr, "/who/v1/all").await.1["seq"], 1);
    // 2000 entries at most: one more new id is refused, a change to one there is taken.
    for i in 1..2000 {
        assert_eq!(put_rec(addr, &sid(&format!("s{i}")), &svc(&format!("s{i}")), None).await.0, 200, "{i}");
    }
    assert_eq!(put_rec(addr, &sid("one-more"), &svc("one-more"), None).await, (413, json!({"error":"too many entries"})));
    assert_eq!(put_rec(addr, &sid("s7"), &svc("s7"), None).await, (200, json!({"v":2})));
    assert_eq!(get(addr, "/who/v1/all").await.1["entries"].as_object().unwrap().len(), 2000);
    // After a delete there is room again.
    assert_eq!(delete(addr, &sid("s7"), None).await.0, 200);
    assert_eq!(put_rec(addr, &sid("one-more"), &svc("one-more"), None).await, (200, json!({"v":1})));
}

#[tokio::test]
async fn seen_flips_only_once() {
    let addr = start(Config::default()).await;
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    put_rec(addr, &sid("ocr"), &svc("ocr"), None).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    let up = |at: u64| json!([{"id":sid("asr"),"state":"up","at":at}]);
    // The first report is a flip too.
    assert_eq!(seen(addr, up(100)).await, (200, json!({"flipped":[{"id":sid("asr"),"state":"up"}]})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.seen","ids":[sid("asr")]}));
    assert_eq!(seen(addr, up(200)).await, (200, json!({"flipped":[]})));
    assert_eq!(get(addr, "/who/v1/all").await.1["seen"], json!({ sid("asr"): {"state":"up","at":200} }));
    // An id not in the directory is left alone; one older than what is there too.
    let mixed = json!([{"id":sid("nope"),"state":"up","at":300},{"id":"host:x","state":"down","at":300},
                       {"id":sid("asr"),"state":"down","at":150},{"id":sid("ocr"),"state":"down","at":300}]);
    assert_eq!(seen(addr, mixed).await, (200, json!({"flipped":[{"id":sid("ocr"),"state":"down"}]})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.seen","ids":[sid("ocr")]}));
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"down","at":400}])).await, (200, json!({"flipped":[{"id":sid("asr"),"state":"down"}]})));
    assert_eq!(recv(&mut w).await, json!({"what":"who.seen","ids":[sid("asr")]}));
    let all = get(addr, "/who/v1/all").await.1;
    assert_eq!(all["seen"], json!({ sid("asr"): {"state":"down","at":400}, sid("ocr"): {"state":"down","at":300} }));
    // Reports change no version.
    assert_eq!(all["entries"][sid("asr")]["v"], 1);
    let log = get(addr, &format!("/who/v1/log?id={}", sid("asr"))).await.1;
    let flips: Vec<(Value, Value)> =
        log["items"].as_array().unwrap().iter().filter(|i| i.get("seen").is_some()).map(|i| (i["seen"].clone(), i["at"].clone())).collect();
    assert_eq!(flips, [(json!("down"), json!(400)), (json!("up"), json!(100))]);
    assert_eq!(log["items"][0], json!({"seq": all["seq"], "id": sid("asr"), "seen": "down", "at": 400}));
    // Bad reports.
    for body in ["{}", r#"{"items":{}}"#, r#"{"items":[1]}"#, r#"{"items":[{"id":"x","state":"up"}]}"#,
                 r#"{"items":[{"id":"x","state":"maybe","at":1}]}"#, r#"{"items":[{"state":"up","at":1}]}"#] {
        assert_eq!(post(addr, "/who/v1/seen", body).await, (400, json!({"error":"bad request"})), "{body}");
    }
    assert_eq!(seen(addr, json!([])).await, (200, json!({"flipped":[]})));
}

#[tokio::test]
async fn log_newest_first_and_capped() {
    let addr = start(Config::default()).await;
    for i in 0..600 {
        let mut r = svc(if i % 2 == 0 { "asr" } else { "ocr" });
        r["note"] = json!(i);
        assert_eq!(put_rec(addr, &r["name"].as_str().map(sid).unwrap(), &r, None).await.0, 200);
    }
    let log = get(addr, "/who/v1/log").await.1;
    let items = log["items"].as_array().unwrap();
    assert_eq!(items.len(), 500);
    let seqs: Vec<u64> = items.iter().map(|i| i["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, (101..=600).rev().collect::<Vec<_>>());
    assert_eq!(items[0], json!({"seq":600,"id":sid("ocr"),"v":300,"at":items[0]["at"],"by":DEV,"rec":{
        "device":DEV,"name":"ocr","title":"语音转文字","does":"把录音转成文字","runs_in":{"term":"ocr"},"check":{"port":8790},"ports":[8790],"note":599}}));
    let one = get(addr, &format!("/who/v1/log?id={}", sid("asr"))).await.1;
    let one = one["items"].as_array().unwrap();
    assert_eq!(one.len(), 300);
    assert!(one.iter().all(|i| i["id"] == sid("asr")));
    assert_eq!(one[0]["v"], 300);
    // since: by at (the block's own test gives the times); one later than all gives none.
    let none = get(addr, &format!("/who/v1/log?since={}&id={}", ms_now() + 60_000, sid("asr"))).await;
    assert_eq!(none, (200, json!({"items":[]})));
    for q in ["since=x", "id=host:x", "id=%zz"] {
        assert_eq!(get(addr, &format!("/who/v1/log?{q}")).await, (400, json!({"error":"bad request"})), "{q}");
    }
}

#[tokio::test]
async fn routes_and_health_list_who() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"who","kind":"builtin","v":1})), "{routes}");
    assert_eq!(get(addr, "/v1/health").await.1["size"]["who"], 0);
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    let size = get(addr, "/v1/health").await.1["size"]["who"].as_u64().unwrap();
    let log = get(addr, "/who/v1/log").await.1;
    assert_eq!(size, log["items"][0].to_string().len() as u64 + 1);
}

#[tokio::test]
async fn methods_and_paths() {
    let addr = start(Config::default()).await;
    let not_allowed = (405, json!({"error":"method not allowed"}));
    assert_eq!(post(addr, "/who/v1/all", "").await, not_allowed);
    assert_eq!(post(addr, "/who/v1/log", "").await, not_allowed);
    assert_eq!(get(addr, "/who/v1/seen").await, not_allowed);
    assert_eq!(get(addr, &format!("/who/v1/entry/{}", sid("asr"))).await, not_allowed);
    for p in ["/who/v1/nope", "/who/v1/entry", &format!("/who/v1/entry/{}/x", sid("asr")), "/who/v2/all"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn the_directory_survives_restart_with_data_dir() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    put_rec(addr, &format!("host:{DEV}"), &host(), None).await;
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    put_rec(addr, &sid("ocr"), &svc("ocr"), None).await;
    delete(addr, &sid("ocr"), None).await;
    seen(addr, json!([{"id":sid("asr"),"state":"up","at":100}])).await;
    // Not a flip: only seen.json has its time, written about a second later.
    seen(addr, json!([{"id":sid("asr"),"state":"up","at":200}])).await;
    let dir = d.path().join("data/who");
    let want = json!({ sid("asr"): {"state":"up","at":200} });
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::fs::read(dir.join("seen.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).as_ref() != Some(&want) {
        assert!(std::time::Instant::now() < deadline, "seen.json not written");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let all = get(addr, "/who/v1/all").await.1;
    let log = get(addr, "/who/v1/log").await.1;
    let size = get(addr, "/v1/health").await.1["size"]["who"].as_u64().unwrap();
    task.abort();
    let _ = task.await;
    let lines = std::fs::read_to_string(dir.join("log.ndjson")).unwrap();
    assert_eq!(lines.lines().count(), 5);
    let on_disk: u64 = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
    assert_eq!(size, on_disk);
    let seen_file: Value = serde_json::from_slice(&std::fs::read(dir.join("seen.json")).unwrap()).unwrap();
    assert_eq!(seen_file, want);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("log.ndjson")), mode(&dir.join("seen.json"))), (0o700, 0o600, 0o600));
    }
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/who/v1/all").await.1, all);
    assert_eq!(get(addr, "/who/v1/log").await.1, log);
    // Versions and seq go on.
    assert_eq!(put_rec(addr, &sid("ocr"), &svc("ocr"), Some(0)).await, (200, json!({"v":3})));
    assert_eq!(get(addr, "/who/v1/all").await.1["seq"], 6);
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"up","at":300}])).await.1, json!({"flipped":[]}));
}

#[tokio::test]
async fn a_log_that_cannot_be_read_takes_no_writes() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("data/who");
    std::fs::create_dir_all(dir.join("log.ndjson")).unwrap();
    let addr = start(data_cfg(&d)).await;
    let failed = json!({"error":"save failed"});
    assert_eq!(put_rec(addr, &sid("asr"), &svc("asr"), None).await, (500, failed.clone()));
    assert_eq!(delete(addr, &sid("asr"), None).await, (500, failed.clone()));
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"up","at":1}])).await, (500, failed));
    let all = get(addr, "/who/v1/all").await;
    assert_eq!((all.0, all.1["entries"].clone(), all.1["seq"].clone()), (200, json!({}), json!(0)));
}

#[tokio::test]
async fn a_report_ahead_of_the_clock_does_not_hold_off_the_next() {
    let addr = start(Config::default()).await;
    put_rec(addr, &sid("asr"), &svc("asr"), None).await;
    let day = 24 * 3600 * 1000;
    let before = ms_now();
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"up","at":ms_now() + day}])).await.1["flipped"].as_array().unwrap().len(), 1);
    let at = get(addr, "/who/v1/all").await.1["seen"][sid("asr")]["at"].as_u64().unwrap();
    assert!(at >= before && at <= ms_now(), "{at}");
    assert_eq!(seen(addr, json!([{"id":sid("asr"),"state":"down","at":ms_now()}])).await.1, json!({"flipped":[{"id":sid("asr"),"state":"down"}]}));
}
