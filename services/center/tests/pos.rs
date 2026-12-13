//! The `pos` builtin: the location log of every device (`api/pos.md`).

mod common;

use common::{get, post, recv, request, start, unix_now, watch};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

fn rec(device: &str, at: u64, ts: &str) -> Value {
    json!({
        "id": format!("{device}-{at}"), "ts": ts, "at": at, "device": device, "os": "ios",
        "place": {"country": "中国", "province": "湖北省", "city": "武汉市", "poi": "光谷软件园"},
        "addr": "中国-湖北省-武汉市 光谷软件园", "lat": 30.50762, "lon": 114.41956, "acc": 65
    })
}

fn add(recs: &[Value]) -> String {
    json!({ "records": recs }).to_string()
}

fn ids(v: &Value) -> Vec<String> {
    v["records"].as_array().unwrap().iter().map(|r| r["rec"]["id"].as_str().unwrap().to_string()).collect()
}

fn seqs(v: &Value) -> Vec<u64> {
    v["records"].as_array().unwrap().iter().map(|r| r["seq"].as_u64().unwrap()).collect()
}

fn is_store(v: &Value) -> bool {
    v.as_str().is_some_and(|s| s.len() == 16 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')))
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

const A: &str = "537063009";
const B: &str = "123456789";

#[tokio::test]
async fn routes_list_pos_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"pos","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn add_then_since() {
    let addr = start(Config::default()).await;
    let (c, first) = get(addr, "/pos/v1/since").await;
    assert_eq!(c, 200);
    assert!(is_store(&first["store"]), "{first}");
    assert_eq!((first["seq"].clone(), first["more"].clone(), first["records"].clone()), (json!(0), json!(false), json!([])));
    let (r1, r2) = (rec(A, 1_765_675_812_000, "2026-12-14T09:30:12+08:00"), rec(B, 1_765_675_900_000, "2026-12-14T09:31:40+08:00"));
    let before = unix_now();
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1.clone(), r2.clone()])).await, (200, json!({"seq":2,"added":2})));
    let all = get(addr, "/pos/v1/since?seq=0").await.1;
    assert_eq!(all["store"], first["store"]);
    assert_eq!((all["seq"].as_u64(), all["more"].as_bool()), (Some(2), Some(false)));
    assert_eq!(seqs(&all), [1, 2]);
    for (r, want) in all["records"].as_array().unwrap().iter().zip([&r1, &r2]) {
        assert_eq!(&r["rec"], want);
        let got = r["got"].as_u64().unwrap();
        assert!(got >= before && got <= unix_now(), "{r}");
        assert_eq!(r.as_object().unwrap().len(), 3, "{r}");
    }
    // Nothing new: the highest seq.
    assert_eq!(get(addr, "/pos/v1/since?seq=2").await.1["seq"], 2);
    assert_eq!(get(addr, "/pos/v1/since?seq=2").await.1["records"], json!([]));
    // An empty add is fine.
    assert_eq!(post(addr, "/pos/v1/add", r#"{"records":[]}"#).await, (200, json!({"seq":2,"added":0})));
    // A record without a place (only coordinates) is taken as it is.
    let bare = json!({"id": format!("{A}-1"), "ts": "2026-12-14T10:00:00+08:00", "device": A, "lat": 1, "lon": -2.5});
    assert_eq!(post(addr, "/pos/v1/add", &add(std::slice::from_ref(&bare))).await, (200, json!({"seq":3,"added":1})));
    assert_eq!(get(addr, "/pos/v1/since?seq=2").await.1["records"][0]["rec"], bare);
}

#[tokio::test]
async fn since_pages_and_the_limit_is_capped() {
    let addr = start(Config::default()).await;
    for b in 0..12 {
        let recs: Vec<Value> = (0..500).map(|i| rec(A, b * 1000 + i, "2026-12-14T09:30:12+08:00")).collect();
        assert_eq!(post(addr, "/pos/v1/add", &add(&recs)).await.0, 200);
    }
    let p = get(addr, "/pos/v1/since?seq=0&limit=2").await.1;
    assert_eq!((seqs(&p), p["seq"].as_u64(), p["more"].as_bool()), (vec![1, 2], Some(2), Some(true)));
    let p = get(addr, "/pos/v1/since?seq=2").await.1;
    assert_eq!((seqs(&p).len(), p["seq"].as_u64(), p["more"].as_bool()), (1000, Some(1002), Some(true)));
    let p = get(addr, "/pos/v1/since?limit=99999").await.1;
    assert_eq!((seqs(&p).len(), p["seq"].as_u64(), p["more"].as_bool()), (5000, Some(5000), Some(true)));
    let p = get(addr, "/pos/v1/since?seq=5000&limit=5000").await.1;
    assert_eq!((seqs(&p).len(), p["seq"].as_u64(), p["more"].as_bool()), (1000, Some(6000), Some(false)));
}

#[tokio::test]
async fn same_id_is_skipped() {
    let addr = start(Config::default()).await;
    let r1 = rec(A, 1, "2026-12-14T09:30:12+08:00");
    let r2 = rec(A, 2, "2026-12-14T09:40:12+08:00");
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1.clone(), r2.clone()])).await, (200, json!({"seq":2,"added":2})));
    let before = get(addr, "/pos/v1/since?seq=0").await.1;
    let mut changed = r1.clone();
    changed["addr"] = json!("别处");
    assert_eq!(post(addr, "/pos/v1/add", &add(&[changed, r2.clone()])).await, (200, json!({"seq":2,"added":0})));
    assert_eq!(get(addr, "/pos/v1/since?seq=0").await.1, before);
    // Twice in one batch: the first counts. Known and new together: only the new one is added.
    let r3 = rec(A, 3, "2026-12-14T09:50:12+08:00");
    let mut r3b = r3.clone();
    r3b["acc"] = json!(1);
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1, r3.clone(), r3b])).await, (200, json!({"seq":3,"added":1})));
    let all = get(addr, "/pos/v1/since?seq=2").await.1;
    assert_eq!(all["records"].as_array().unwrap().len(), 1);
    assert_eq!(all["records"][0]["rec"], r3);
}

#[tokio::test]
async fn bad_batch_is_400_and_stores_nothing() {
    let addr = start(Config::default()).await;
    let bad = (400, json!({"error":"bad request"}));
    let good = rec(A, 1, "2026-12-14T09:30:12+08:00");
    let with = |k: &str, v: Value| {
        let mut r = good.clone();
        if v.is_null() {
            r.as_object_mut().unwrap().remove(k);
        } else {
            r[k] = v;
        }
        r
    };
    let cases = [
        with("lat", Value::Null),
        with("lon", Value::Null),
        with("lat", json!("30.5")),
        with("lon", json!(true)),
        with("device", json!("12345678")),
        with("device", json!("012345678")),
        with("device", json!("1234567890")),
        with("device", json!("12345678a")),
        with("device", json!(537063009)),
        with("device", Value::Null),
        with("id", json!("")),
        with("id", json!(5)),
        with("id", Value::Null),
        with("ts", json!(5)),
        with("ts", Value::Null),
        json!(1),
        json!("x"),
    ];
    for r in cases {
        // A bad record anywhere in the batch refuses all of it.
        assert_eq!(post(addr, "/pos/v1/add", &add(&[rec(B, 9, "2026-12-14"), r.clone()])).await, bad, "{r}");
    }
    for body in ["", "not json", "[]", "{}", r#"{"records":{}}"#, r#"{"records":5}"#] {
        assert_eq!(post(addr, "/pos/v1/add", body).await, bad, "{body}");
    }
    let many: Vec<Value> = (0..501).map(|i| rec(A, i, "2026-12-14")).collect();
    assert_eq!(post(addr, "/pos/v1/add", &add(&many)).await, bad);
    assert_eq!(get(addr, "/pos/v1/since?seq=0").await.1["records"], json!([]));
    assert_eq!(get(addr, "/pos/v1/since").await.1["seq"], 0);
    // 500 is taken.
    assert_eq!(post(addr, "/pos/v1/add", &add(&many[..500])).await, (200, json!({"seq":500,"added":500})));
    // A body over 2 MiB is 413, even with few records.
    let big = add(&[with("addr", json!("x".repeat(2 * 1024 * 1024)))]);
    assert_eq!(post(addr, "/pos/v1/add", &big).await, (413, json!({"error":"too large"})));
    for q in ["seq=x", "seq=-1", "limit=0", "limit=", "seq=1.5"] {
        assert_eq!(get(addr, &format!("/pos/v1/since?{q}")).await, bad, "{q}");
    }
    let na = (405, json!({"error":"method not allowed"}));
    assert_eq!(get(addr, "/pos/v1/add").await, na);
    assert_eq!(post(addr, "/pos/v1/since", "").await, na);
    assert_eq!(request(addr, "DELETE", "/pos/v1/months", "").await, na);
    for p in ["/pos/v1/", "/pos/v1/drop", "/pos/v1/since/x", "/pos/v2/since"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
}

#[tokio::test]
async fn watch_pushes_only_when_added() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    let r1 = rec(A, 1, "2026-12-14");
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1.clone(), rec(A, 2, "2026-12-14")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"pos.added","seq":2}));
    // Refused, empty, or all known: no push.
    assert_eq!(post(addr, "/pos/v1/add", "{}").await.0, 400);
    assert_eq!(post(addr, "/pos/v1/add", r#"{"records":[]}"#).await.0, 200);
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1])).await, (200, json!({"seq":2,"added":0})));
    assert_eq!(post(addr, "/pos/v1/add", &add(&[rec(B, 3, "2026-12-14")])).await.0, 200);
    assert_eq!(recv(&mut w).await, json!({"what":"pos.added","seq":3}));
}

#[tokio::test]
async fn restart_keeps_seq_and_ids() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    let store = get(addr, "/pos/v1/since").await.1["store"].clone();
    let (r1, r2) = (rec(A, 1, "2026-11-30T23:00:00+08:00"), rec(B, 2, "2026-12-01T08:00:00+08:00"));
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1.clone(), r2.clone()])).await, (200, json!({"seq":2,"added":2})));
    let before = get(addr, "/pos/v1/since").await.1;
    let months = get(addr, "/pos/v1/months").await.1;
    let size = get(addr, "/v1/health").await.1["size"]["pos"].as_u64().unwrap();
    task.abort();
    let _ = task.await;
    let dir = d.path().join("data/pos");
    // Written at once: one line per record, appended to its month.
    let nov = std::fs::read_to_string(dir.join("2026-11.ndjson")).unwrap();
    let line: Value = serde_json::from_str(nov.lines().next().unwrap()).unwrap();
    assert_eq!((line["seq"].as_u64(), &line["rec"], line["got"].is_u64()), (Some(1), &r1, true));
    assert_eq!(line.as_object().unwrap().len(), 3);
    assert_eq!(std::fs::read_to_string(dir.join("2026-12.ndjson")).unwrap().lines().count(), 1);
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
    assert_eq!(get(addr, "/pos/v1/since").await.1, before);
    assert_eq!(get(addr, "/pos/v1/months").await.1, months);
    assert_eq!(post(addr, "/pos/v1/add", &add(&[r1, r2])).await, (200, json!({"seq":2,"added":0})));
    assert_eq!(post(addr, "/pos/v1/add", &add(&[rec(A, 3, "2026-12-02")])).await, (200, json!({"seq":3,"added":1})));
    assert_eq!(get(addr, "/pos/v1/since").await.1["store"], store);
}

#[tokio::test]
async fn a_bad_line_is_skipped() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("data/pos");
    std::fs::create_dir_all(&dir).unwrap();
    let good = format!("{{\"seq\":4,\"got\":1765675812,\"rec\":{}}}", rec(A, 1, "2026-12-14"));
    let no_id = r#"{"seq":5,"got":1,"rec":{"ts":"2026-12-14"}}"#;
    // The last line was cut off by a crash.
    std::fs::write(dir.join("2026-12.ndjson"), format!("{good}\nnot json\n{no_id}\n{{\"seq\":6,\"got\":1,\"rec\":{{\"id\":\"x\"")).unwrap();
    std::fs::write(dir.join("notes.txt"), "x").unwrap();
    let addr = start(data_cfg(&d)).await;
    let all = get(addr, "/pos/v1/since").await.1;
    assert_eq!((seqs(&all), ids(&all)), (vec![4], vec![format!("{A}-1")]));
    // The next seq is past every seq read (5, in the line without an id; the cut line has none
    // that can be read), and its line starts on its own.
    assert_eq!(post(addr, "/pos/v1/add", &add(&[rec(A, 1, "2026-12-14"), rec(A, 2, "2026-12-14")])).await, (200, json!({"seq":6,"added":1})));
    let text = std::fs::read_to_string(dir.join("2026-12.ndjson")).unwrap();
    let last: Value = serde_json::from_str(text.lines().last().unwrap()).unwrap();
    assert_eq!(last["seq"], 6);
}

#[tokio::test]
async fn months_by_ts() {
    let addr = start(Config::default()).await;
    let recs = [rec(A, 1, "2026-11-30T23:00:00+08:00"), rec(A, 2, "2026-12-01T00:10:00+08:00"), rec(A, 3, "2026-12-01T00:20:00+08:00"), rec(B, 4, "昨天")];
    assert_eq!(post(addr, "/pos/v1/add", &add(&recs)).await.0, 200);
    let months = get(addr, "/pos/v1/months").await.1;
    let list = months["months"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|m| m["month"].as_str().unwrap()).collect();
    // `昨天` has no month in its `ts`: it goes by when it was received (now, 2026-12 or later).
    assert_eq!(&names[..2], ["2026-11", "2026-12"], "{months}");
    assert_eq!((list[0]["count"].as_u64(), list[1]["count"].as_u64()), (Some(1), Some(if names.len() == 2 { 3 } else { 2 })));
    let count: u64 = list.iter().map(|m| m["count"].as_u64().unwrap()).sum();
    assert_eq!(count, 4);
    assert!(list.iter().all(|m| m["bytes"].as_u64() > Some(0)), "{months}");
}

#[tokio::test]
async fn health_size_has_pos() {
    let (a, b) = (start(Config::default()).await, start(Config::default()).await);
    assert_eq!(get(a, "/v1/health").await.1["size"]["pos"], 0);
    assert_eq!(post(a, "/pos/v1/add", &add(&[rec(A, 1, "2026-12-14")])).await.0, 200);
    let size = get(a, "/v1/health").await.1["size"]["pos"].as_u64().unwrap();
    let months = get(a, "/pos/v1/months").await.1;
    assert_eq!(Some(size), months["months"][0]["bytes"].as_u64());
    assert!(size > rec(A, 1, "2026-12-14").to_string().len() as u64, "{size}");
    // In memory the store is new on every start.
    assert_ne!(get(a, "/pos/v1/since").await.1["store"], get(b, "/pos/v1/since").await.1["store"]);
    assert_eq!(get(b, "/v1/health").await.1["size"]["pos"], 0);
}
