//! The `inputs` builtin: every device's input history (`api/inputs.md`).

mod common;

use std::time::Duration;

use common::{get, post, recv, request, start, watch};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

fn is_store(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 16 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
}

fn rec(id: &str, ts: &str) -> Value {
    json!({"id": id, "ts": ts, "from": {"id": "123456789"}, "text": format!("说 {id}")})
}

fn add(recs: &[Value]) -> String {
    json!({ "records": recs }).to_string()
}

fn seqs(v: &Value) -> Vec<u64> {
    v["records"].as_array().unwrap().iter().map(|r| r["seq"].as_u64().unwrap()).collect()
}

#[tokio::test]
async fn routes_list_inputs_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"inputs","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn add_then_since_and_the_same_id_takes_a_new_seq() {
    let addr = start(Config::default()).await;
    let (c, first) = get(addr, "/inputs/v1/since").await;
    assert_eq!(c, 200);
    assert!(is_store(&first["store"]), "{first}");
    assert_eq!((first["seq"].clone(), first["more"].clone(), first["records"].clone()), (json!(0), json!(false), json!([])));
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("a", "2026-12-01T10:00:00+08:00"), rec("b", "2026-12-01T10:01:00+08:00")])).await, (200, json!({"seq":2})));
    let mut again = rec("a", "2026-12-01T10:00:00+08:00");
    again["text"] = json!("改过");
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[again.clone()])).await, (200, json!({"seq":3})));
    let all = get(addr, "/inputs/v1/since?seq=0").await.1;
    assert_eq!(all["store"], first["store"]);
    assert_eq!(all["records"], json!([{"seq":2,"rec":rec("b", "2026-12-01T10:01:00+08:00")},{"seq":3,"rec":again}]));
    assert_eq!((all["seq"].as_u64(), all["more"].as_bool()), (Some(3), Some(false)));
    // Nothing new: the highest seq.
    assert_eq!(get(addr, "/inputs/v1/since?seq=3").await.1["seq"], 3);
    // An empty add is fine and gives the highest seq.
    assert_eq!(post(addr, "/inputs/v1/add", r#"{"records":[]}"#).await, (200, json!({"seq":3})));
}

#[tokio::test]
async fn since_pages_and_the_limit_is_capped() {
    let addr = start(Config::default()).await;
    let recs: Vec<Value> = (0..2000).map(|i| rec(&format!("r{i}"), "2026-12-01")).collect();
    for _ in 0..3 {
        // The same ids again each time: 2000 records that count, seqs 4001 to 6000.
        assert_eq!(post(addr, "/inputs/v1/add", &add(&recs)).await.0, 200);
    }
    let more: Vec<Value> = (2000..3100).map(|i| rec(&format!("r{i}"), "2026-12-01")).collect();
    assert_eq!(post(addr, "/inputs/v1/add", &add(&more)).await, (200, json!({"seq":7100})));
    let p = get(addr, "/inputs/v1/since?seq=0&limit=2").await.1;
    assert_eq!((seqs(&p), p["seq"].as_u64(), p["more"].as_bool()), (vec![4001, 4002], Some(4002), Some(true)));
    let p = get(addr, "/inputs/v1/since?seq=4002").await.1;
    assert_eq!((seqs(&p).len(), p["seq"].as_u64(), p["more"].as_bool()), (1000, Some(5002), Some(true)));
    let p = get(addr, "/inputs/v1/since?limit=99999").await.1;
    assert_eq!((seqs(&p).len(), p["seq"].as_u64(), p["more"].as_bool()), (3100, Some(7100), Some(false)));
    let p = get(addr, "/inputs/v1/since?seq=1&limit=5000").await.1;
    assert_eq!(seqs(&p).len(), 3100);
}

#[tokio::test]
async fn bad_requests() {
    let addr = start(Config::default()).await;
    let bad = (400, json!({"error":"bad request"}));
    for body in ["", "not json", "[]", "{}", r#"{"records":{}}"#, r#"{"records":[1]}"#, r#"{"records":[{"ts":"2026-12"}]}"#,
        r#"{"records":[{"id":5}]}"#, r#"{"records":[{"id":""}]}"#, r#"{"records":[{"id":"a"},{"no":"id"}]}"#] {
        assert_eq!(post(addr, "/inputs/v1/add", body).await, bad, "{body}");
    }
    // A refused batch takes nothing.
    assert_eq!(get(addr, "/inputs/v1/since").await.1["records"], json!([]));
    for q in ["seq=x", "seq=-1", "limit=0", "limit=", "seq=1.5"] {
        assert_eq!(get(addr, &format!("/inputs/v1/since?{q}")).await, bad, "{q}");
    }
    for body in ["", "{}", r#"{"before":"2026-13"}"#, r#"{"before":"2026-1"}"#, r#"{"before":202612}"#, r#"{"before":"../x"}"#] {
        assert_eq!(post(addr, "/inputs/v1/drop", body).await, bad, "{body}");
    }
    let too_large = (413, json!({"error":"too large"}));
    let many: Vec<Value> = (0..2001).map(|i| json!({"id": i.to_string()})).collect();
    assert_eq!(post(addr, "/inputs/v1/add", &add(&many)).await, too_large);
    let big = add(&[json!({"id": "a", "text": "x".repeat(4 * 1024 * 1024)})]);
    assert_eq!(post(addr, "/inputs/v1/add", &big).await, too_large);
    // Just under 4 MiB is taken.
    let fits = add(&[json!({"id": "a", "text": "x".repeat(4 * 1024 * 1024 - 100)})]);
    assert_eq!(post(addr, "/inputs/v1/add", &fits).await.0, 200);
    let na = (405, json!({"error":"method not allowed"}));
    assert_eq!(get(addr, "/inputs/v1/add").await, na);
    assert_eq!(post(addr, "/inputs/v1/since", "").await, na);
    assert_eq!(get(addr, "/inputs/v1/drop").await, na);
    assert_eq!(request(addr, "DELETE", "/inputs/v1/months", "").await, na);
    for p in ["/inputs/v1/", "/inputs/v1/all", "/inputs/v1/since/x", "/inputs/v2/since"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
}

#[tokio::test]
async fn drop_takes_months_before_and_months_lists_them() {
    let addr = start(Config::default()).await;
    let recs = [rec("a", "2026-10-03T01:00:00Z"), rec("b", "2026-11-03T01:00:00Z"), rec("c", "2026-12-03T01:00:00Z"), json!({"id":"d","ts":"昨天"})];
    assert_eq!(post(addr, "/inputs/v1/add", &add(&recs)).await.0, 200);
    let months = get(addr, "/inputs/v1/months").await.1;
    let names: Vec<&str> = months["months"].as_array().unwrap().iter().map(|m| m["month"].as_str().unwrap()).collect();
    // `d` has no month in its `ts`: it goes by when it was received (now, 2026-12 or later).
    assert_eq!(&names[..3], ["2026-10", "2026-11", "2026-12"], "{months}");
    let count: u64 = months["months"].as_array().unwrap().iter().map(|m| m["count"].as_u64().unwrap()).sum();
    assert_eq!(count, 4);
    assert!(months["months"].as_array().unwrap().iter().all(|m| m["bytes"].as_u64() > Some(0)), "{months}");
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(post(addr, "/inputs/v1/drop", r#"{"before":"2026-12"}"#).await, (200, json!({"dropped":2})));
    assert_eq!(recv(&mut w).await, json!({"what":"inputs.dropped","before":"2026-12"}));
    let left: Vec<String> = get(addr, "/inputs/v1/since").await.1["records"].as_array().unwrap().iter().map(|r| r["rec"]["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(left, ["c", "d"]);
    assert_eq!(post(addr, "/inputs/v1/drop", r#"{"before":"2026-12"}"#).await, (200, json!({"dropped":0})));
    assert_eq!(recv(&mut w).await["what"], "inputs.dropped");
    // Seqs go on past what was dropped.
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("e", "2026-12-04")])).await, (200, json!({"seq":5})));
    assert_eq!(recv(&mut w).await, json!({"what":"inputs.added","seq":5}));
}

#[tokio::test]
async fn watch_pushes_added_without_content() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("a", "2026-12-01"), rec("b", "2026-12-01")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"inputs.added","seq":2}));
    // A refused add and an empty one push nothing.
    assert_eq!(post(addr, "/inputs/v1/add", "{}").await.0, 400);
    assert_eq!(post(addr, "/inputs/v1/add", r#"{"records":[]}"#).await.0, 200);
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("c", "2026-12-01")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"inputs.added","seq":3}));
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn records_and_store_survive_restart_with_data_dir() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    let store = get(addr, "/inputs/v1/since").await.1["store"].clone();
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("a", "2026-11-30T23:00:00+08:00"), rec("b", "2026-12-01")])).await.0, 200);
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("a", "2026-12-02")])).await.0, 200);
    let before = get(addr, "/inputs/v1/since").await.1;
    let months = get(addr, "/inputs/v1/months").await.1;
    let size = get(addr, "/v1/health").await.1["size"]["inputs"].as_u64().unwrap();
    task.abort();
    let _ = task.await;
    let dir = d.path().join("data/inputs");
    // Written at once, no save to wait for: an append per month.
    assert_eq!(std::fs::read_to_string(dir.join("2026-11.ndjson")).unwrap().lines().count(), 1);
    assert_eq!(std::fs::read_to_string(dir.join("2026-12.ndjson")).unwrap().lines().count(), 2);
    let meta: Value = serde_json::from_slice(&std::fs::read(dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta["store"], store);
    let on_disk: u64 = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
    assert_eq!(size, on_disk);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&dir), mode(&dir.join("2026-12.ndjson")), mode(&dir.join("meta.json"))), (0o700, 0o600, 0o600));
    }
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/inputs/v1/since").await.1, before);
    assert_eq!(get(addr, "/inputs/v1/months").await.1, months);
    assert_eq!(post(addr, "/inputs/v1/add", &add(&[rec("c", "2026-12-03")])).await, (200, json!({"seq":4})));
}

/// Kept for good: records months old are still there after a restart, nothing drops them.
#[tokio::test]
async fn old_records_are_never_dropped_by_themselves() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("data/inputs");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("2019-01.ndjson"), "{\"seq\":1,\"rec\":{\"id\":\"old\",\"ts\":\"2019-01-01\"}}\n").unwrap();
    let addr = start(data_cfg(&d)).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let all = get(addr, "/inputs/v1/since").await.1;
    assert_eq!(all["records"], json!([{"seq":1,"rec":{"id":"old","ts":"2019-01-01"}}]));
    assert!(dir.join("2019-01.ndjson").exists());
}

#[tokio::test]
async fn memory_mode_store_changes_per_start() {
    let (a, b) = (start(Config::default()).await, start(Config::default()).await);
    let (sa, sb) = (get(a, "/inputs/v1/since").await.1["store"].clone(), get(b, "/inputs/v1/since").await.1["store"].clone());
    assert!(is_store(&sa) && is_store(&sb));
    assert_ne!(sa, sb);
    assert_eq!(post(a, "/inputs/v1/add", &add(&[rec("a", "2026-12-01")])).await.0, 200);
    let size = get(a, "/v1/health").await.1["size"]["inputs"].as_u64().unwrap();
    let line = format!("{{\"seq\":1,\"rec\":{}}}\n", rec("a", "2026-12-01"));
    assert_eq!(size, line.len() as u64);
    assert_eq!(get(b, "/v1/health").await.1["size"]["inputs"], 0);
}
