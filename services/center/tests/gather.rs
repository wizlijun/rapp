//! The `gather` builtin: the project data service (`api/gather.md`).

mod common;

use common::{get, post, request, start, watch, recv};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const GOOD: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/records.ndjson");
const BAD: &str = include_str!("../../../docs/superpowers/specs/2026-12-13-rapp-project-canvas-schema/examples/bad-records.ndjson");

fn lines(s: &str) -> Vec<Value> {
    s.lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn add(recs: &[Value]) -> String {
    json!({ "records": recs }).to_string()
}

/// A card that passes the check, with its own `id`.
fn card(id: &str) -> Value {
    json!({"id": id, "at": 1797150000, "scope": "rapp", "layer": "project", "by": {"device": "250068177", "who": "host"}, "kind": "item", "title": format!("卡片 {id}")})
}

fn ids(v: &Value) -> Vec<String> {
    v["records"].as_array().unwrap().iter().map(|r| r["id"].as_str().unwrap().to_string()).collect()
}

/// A record as `since` gives it, without its `seq`.
fn without_seq(r: &Value) -> Value {
    let mut r = r.clone();
    r.as_object_mut().unwrap().remove("seq");
    r
}

#[tokio::test]
async fn routes_list_gather_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"gather","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn health_size_has_gather() {
    let addr = start(Config::default()).await;
    assert_eq!(get(addr, "/v1/health").await.1["size"]["gather"], 0);
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("a")])).await.0, 200);
    assert!(get(addr, "/v1/health").await.1["size"]["gather"].as_u64() > Some(0));
}

#[tokio::test]
async fn sample_records_all_taken() {
    let addr = start(Config::default()).await;
    let good = lines(GOOD);
    assert_eq!(good.len(), 9);
    assert_eq!(post(addr, "/gather/v1/add", &add(&good)).await, (200, json!({"seq": 9})));
    let (c, all) = get(addr, "/gather/v1/since").await;
    assert_eq!(c, 200);
    let recs = all["records"].as_array().unwrap();
    assert_eq!(recs.len(), 9, "{all}");
    let seqs: Vec<u64> = recs.iter().map(|r| r["seq"].as_u64().unwrap()).collect();
    assert_eq!(seqs, (1..=9).collect::<Vec<u64>>());
    // Flat: the record as it came, with the service's seq in it.
    assert_eq!(recs.iter().map(without_seq).collect::<Vec<_>>(), good);
    assert_eq!((all["seq"].as_u64(), all["more"].as_bool()), (Some(9), Some(false)));
    assert!(all["store"].as_str().is_some_and(|s| s.len() == 16), "{all}");
    let free = get(addr, "/gather/v1/since?scope=free").await.1;
    assert_eq!(ids(&free), ["250068177-1797100000-09"]);
    assert_eq!(get(addr, "/gather/v1/since?scope=rapp").await.1["records"].as_array().unwrap().len(), 8);
    // An empty scope is no scope.
    assert_eq!(get(addr, "/gather/v1/since?scope=").await.1["records"].as_array().unwrap().len(), 9);
    assert_eq!(get(addr, "/gather/v1/since?scope=nobody").await.1["records"], json!([]));
}

#[tokio::test]
async fn each_bad_sample_refuses_the_batch() {
    let addr = start(Config::default()).await;
    let bad = lines(BAD);
    assert!(!bad.is_empty());
    for b in &bad {
        let why = rapp_gather::check(b.as_object().unwrap()).unwrap_err().why;
        let (c, v) = post(addr, "/gather/v1/add", &add(&[card("ok"), b.clone()])).await;
        assert_eq!(c, 400, "{b}");
        let id = b["id"].as_str().unwrap();
        assert_eq!(v["error"], format!("第 2 条（id {id}）：{why}"), "{b}");
    }
    assert_eq!(get(addr, "/gather/v1/since").await.1["records"], json!([]));
    // Not an object, or no records array: refused the same way.
    for body in ["", "not json", "[]", "{}", r#"{"records":{}}"#] {
        assert_eq!(post(addr, "/gather/v1/add", body).await, (400, json!({"error":"bad request"})), "{body}");
    }
    let (c, v) = post(addr, "/gather/v1/add", &add(&[card("ok"), json!(1)])).await;
    assert_eq!((c, v["error"].as_str().is_some_and(|e| e.starts_with("第 2 条"))), (400, true), "{v}");
    // No string id: the place only.
    let why = rapp_gather::check(json!({"at": 1}).as_object().unwrap()).unwrap_err().why;
    assert_eq!(post(addr, "/gather/v1/add", &add(&[json!({"at": 1})])).await, (400, json!({"error": format!("第 1 条：{why}")})));
    assert_eq!(get(addr, "/gather/v1/since").await.1["records"], json!([]));
}

#[tokio::test]
async fn same_id_replaces() {
    let addr = start(Config::default()).await;
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("a"), card("b")])).await, (200, json!({"seq": 2})));
    let mut again = card("a");
    again["title"] = json!("改过");
    assert_eq!(post(addr, "/gather/v1/add", &add(&[again.clone()])).await, (200, json!({"seq": 3})));
    let all = get(addr, "/gather/v1/since").await.1;
    assert_eq!(ids(&all), ["b", "a"]);
    assert_eq!(all["records"][1]["seq"], 3);
    assert_eq!(without_seq(&all["records"][1]), again);
}

#[tokio::test]
async fn client_seq_is_dropped() {
    let addr = start(Config::default()).await;
    let mut r = card("a");
    r["seq"] = json!(999);
    assert_eq!(post(addr, "/gather/v1/add", &add(&[r])).await, (200, json!({"seq": 1})));
    let all = get(addr, "/gather/v1/since").await.1;
    assert_eq!(all["records"], json!([{"seq": 1, "id": "a", "at": 1797150000, "scope": "rapp", "layer": "project",
        "by": {"device": "250068177", "who": "host"}, "kind": "item", "title": "卡片 a"}]));
}

#[tokio::test]
async fn month_is_utc_month_of_at() {
    let addr = start(Config::default()).await;
    let mut early = card("b");
    // 2026-12-01T00:50:00+08:00: December where it was written, November in UTC.
    early["at"] = json!(1796057400u64);
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("a"), early])).await.0, 200);
    let months = get(addr, "/gather/v1/months").await.1;
    let names: Vec<&str> = months["months"].as_array().unwrap().iter().map(|m| m["month"].as_str().unwrap()).collect();
    assert_eq!(names, ["2026-11", "2026-12"], "{months}");
}

#[tokio::test]
async fn limits() {
    let addr = start(Config::default()).await;
    let many: Vec<Value> = (0..2001).map(|i| card(&format!("r{i}"))).collect();
    assert_eq!(post(addr, "/gather/v1/add", &add(&many)).await, (413, json!({"error":"too large"})));
    for q in ["limit=0", "limit=", "seq=x", "seq=-1"] {
        assert_eq!(get(addr, &format!("/gather/v1/since?{q}")).await, (400, json!({"error":"bad request"})), "{q}");
    }
    for k in 0..3 {
        let batch: Vec<Value> = (0..2000).map(|i| card(&format!("r{k}-{i}"))).collect();
        assert_eq!(post(addr, "/gather/v1/add", &add(&batch)).await.0, 200);
    }
    let p = get(addr, "/gather/v1/since?limit=9999").await.1;
    assert_eq!((p["records"].as_array().unwrap().len(), p["seq"].as_u64(), p["more"].as_bool()), (5000, Some(5000), Some(true)));
    let p = get(addr, "/gather/v1/since").await.1;
    assert_eq!((p["records"].as_array().unwrap().len(), p["seq"].as_u64(), p["more"].as_bool()), (1000, Some(1000), Some(true)));
    let p = get(addr, "/gather/v1/since?seq=5998&limit=2").await.1;
    assert_eq!((ids(&p), p["seq"].as_u64(), p["more"].as_bool()), (vec!["r2-1998".to_string(), "r2-1999".to_string()], Some(6000), Some(false)));
}

#[tokio::test]
async fn watch_says_gather_added() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("a"), card("b")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"gather.added","seq":2}));
    // A refused add and an empty one push nothing.
    assert_eq!(post(addr, "/gather/v1/add", &add(&[json!({"id":"x"})])).await.0, 400);
    assert_eq!(post(addr, "/gather/v1/add", r#"{"records":[]}"#).await, (200, json!({"seq": 2})));
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("c")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"gather.added","seq":3}));
    assert_eq!(post(addr, "/gather/v1/drop", r#"{"before":"2026-12"}"#).await, (200, json!({"dropped": 0})));
    assert_eq!(recv(&mut w).await, json!({"what":"gather.dropped","before":"2026-12"}));
}

#[tokio::test]
async fn drop_takes_months_before() {
    let addr = start(Config::default()).await;
    let mut old = card("old");
    old["at"] = json!(1796057400u64);
    assert_eq!(post(addr, "/gather/v1/add", &add(&[old, card("new")])).await.0, 200);
    for body in ["", "{}", r#"{"before":"2026-13"}"#, r#"{"before":202612}"#] {
        assert_eq!(post(addr, "/gather/v1/drop", body).await, (400, json!({"error":"bad request"})), "{body}");
    }
    assert_eq!(post(addr, "/gather/v1/drop", r#"{"before":"2026-12"}"#).await, (200, json!({"dropped": 1})));
    assert_eq!(ids(&get(addr, "/gather/v1/since").await.1), ["new"]);
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn kept_across_restart() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("a"), card("b"), card("c")])).await, (200, json!({"seq": 3})));
    let before = get(addr, "/gather/v1/since").await.1;
    let rapp_before = get(addr, "/gather/v1/since?scope=rapp").await.1;
    task.abort();
    let _ = task.await;
    let dir = d.path().join("data/gather");
    assert_eq!(std::fs::read_to_string(dir.join("2026-12.ndjson")).unwrap().lines().count(), 3);
    let addr = start(data_cfg(&d)).await;
    let after = get(addr, "/gather/v1/since").await.1;
    assert_eq!(after, before);
    assert_eq!(ids(&after).len(), 3);
    // The scope tag comes back from the files too.
    assert_eq!(get(addr, "/gather/v1/since?scope=rapp").await.1, rapp_before);
    assert_eq!(post(addr, "/gather/v1/add", &add(&[card("d")])).await, (200, json!({"seq": 4})));
}

#[tokio::test]
async fn methods_and_paths() {
    let addr = start(Config::default()).await;
    let na = (405, json!({"error":"method not allowed"}));
    assert_eq!(get(addr, "/gather/v1/add").await, na);
    assert_eq!(get(addr, "/gather/v1/drop").await, na);
    assert_eq!(post(addr, "/gather/v1/since", "").await, na);
    assert_eq!(request(addr, "DELETE", "/gather/v1/months", "").await, na);
    for p in ["/gather/v1/", "/gather/v1/all", "/gather/v1/since/x", "/gather/v2/since", "/gather"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
}

/// Lengths are characters: an 80-character Chinese title is taken through the service.
#[tokio::test]
async fn chinese_title_of_80_is_taken() {
    let addr = start(Config::default()).await;
    let mut r = card("a");
    r["title"] = json!("字".repeat(80));
    assert_eq!(post(addr, "/gather/v1/add", &add(&[r.clone()])).await.0, 200);
    r["title"] = json!("字".repeat(81));
    assert_eq!(post(addr, "/gather/v1/add", &add(&[r])).await.0, 400);
}
