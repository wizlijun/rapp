//! The `devices` builtin: each device's name by id (`api/devices.md`).

mod common;

use std::time::Duration;

use common::{get, post, put, recv, request, start, unix_now, watch};
use rapp_center::devices::{clean_name, Devices, NAME_KEEP};
use rapp_center::{serve, serve_with_log, Config, Log};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

const ID: &str = "123456789";

fn body(name: &str, at: u64) -> String {
    json!({"name": name, "at": at}).to_string()
}

#[test]
fn clean_name_follows_the_samples() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("../api/samples/device-names.json")).unwrap();
    assert!(cases.len() >= 8);
    for c in cases {
        let input = c["in"].as_str().unwrap();
        assert_eq!(clean_name(input).as_deref(), c["out"].as_str(), "{input:?}");
    }
}

#[tokio::test]
async fn routes_list_devices_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"devices","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn put_then_get_reads_it_and_stores_the_trimmed_name() {
    let addr = start(Config::default()).await;
    assert_eq!(get(addr, "/devices/v1/all").await, (200, json!({"devices":{}})));
    assert_eq!(put(addr, &format!("/devices/v1/name/{ID}"), &body("  书房 ", 5)).await, (204, None));
    assert_eq!(put(addr, "/devices/v1/name/987654321", &body("iPad", 6)).await, (204, None));
    assert_eq!(
        get(addr, "/devices/v1/all").await,
        (200, json!({"devices":{ID:{"name":"书房","at":5},"987654321":{"name":"iPad","at":6}}}))
    );
    // Taken whatever its `at`.
    assert_eq!(put(addr, &format!("/devices/v1/name/{ID}"), &body("客厅", 2)).await, (204, None));
    assert_eq!(get(addr, "/devices/v1/all").await.1["devices"][ID], json!({"name":"客厅","at":2}));
}

#[tokio::test]
async fn bad_id_or_body_is_400() {
    let addr = start(Config::default()).await;
    let bad = (400, Some(json!({"error":"bad request"})));
    for id in ["012345678", "12345678", "abcdefghi", "1234567890", "12345678a"] {
        assert_eq!(put(addr, &format!("/devices/v1/name/{id}"), &body("a", 1)).await, bad, "{id}");
    }
    let p = format!("/devices/v1/name/{ID}");
    for b in ["", "not json", "[]", r#"{"name":"a"}"#, r#"{"name":"a","at":-1}"#, r#"{"name":"a","at":1.5}"#,
        r#"{"name":"a","at":"1"}"#, r#"{"at":1}"#, r#"{"name":1,"at":1}"#, r#"{"name":"  ","at":1}"#,
        r#"{"name":"a\nb","at":1}"#, r#"{"name":"a\tb","at":1}"#] {
        assert_eq!(put(addr, &p, b).await, bad, "{b}");
    }
    assert_eq!(put(addr, &p, &body(&"汉".repeat(65), 1)).await, bad);
    assert_eq!(put(addr, "/devices/v1/name/", &body("a", 1)).await, bad);
    assert_eq!(put(addr, &p, &body(&"汉".repeat(64), 1)).await, (204, None));
    assert_eq!(get(addr, "/devices/v1/all").await.1["devices"].as_object().unwrap().len(), 1);
}

#[tokio::test]
async fn body_over_4096_bytes_is_413() {
    let addr = start(Config::default()).await;
    let p = format!("/devices/v1/name/{ID}");
    let with_pad = |n: usize| format!(r#"{{"name":"a","at":1,"x":"{}"}}"#, "x".repeat(n));
    let fits = with_pad(4096 - with_pad(0).len());
    assert_eq!(fits.len(), 4096);
    assert_eq!(put(addr, &p, &fits).await, (204, None));
    let over = with_pad(4097 - with_pad(0).len());
    assert_eq!(over.len(), 4097);
    assert_eq!(put(addr, &p, &over).await, (413, Some(json!({"error":"too large"}))));
}

#[tokio::test]
async fn wrong_method_is_405_other_path_404() {
    let addr = start(Config::default()).await;
    let na = (405, json!({"error":"method not allowed"}));
    let nf = (404, json!({"error":"not found"}));
    assert_eq!(get(addr, &format!("/devices/v1/name/{ID}")).await, na);
    assert_eq!(post(addr, &format!("/devices/v1/name/{ID}"), "").await, na);
    assert_eq!(request(addr, "DELETE", &format!("/devices/v1/name/{ID}"), "").await, na);
    assert_eq!(post(addr, "/devices/v1/all", "").await, na);
    assert_eq!(put(addr, "/devices/v1/all", "{}").await.0, 405);
    for p in ["/devices/v1/", "/devices/v1/nope", "/devices/v1/all/x", "/devices/v2/all", "/DEVICES/v1/all"] {
        assert_eq!(get(addr, p).await, nf, "{p}");
    }
}

#[tokio::test]
async fn watch_pushes_a_changed_name_only() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    let p = format!("/devices/v1/name/{ID}");
    assert_eq!(put(addr, &p, &body("书房", 2)).await.0, 204);
    assert_eq!(recv(&mut w).await, json!({"what":"devices.name","id":ID,"doc":{"name":"书房","at":2}}));
    // The same name (even trimmed, with a new `at`) pushes nothing; a refused put neither.
    assert_eq!(put(addr, &p, &body(" 书房 ", 3)).await.0, 204);
    assert_eq!(put(addr, &p, &body("", 4)).await.0, 400);
    assert_eq!(put(addr, &p, &body("客厅", 5)).await.0, 204);
    assert_eq!(recv(&mut w).await, json!({"what":"devices.name","id":ID,"doc":{"name":"客厅","at":5}}));
}

#[test]
fn names_older_than_90_days_by_receive_time_are_dropped() {
    let day = 86_400;
    assert_eq!(NAME_KEEP, 90 * day);
    let t0 = 1_000 * day;
    let mut d = Devices::new();
    // `at` is the app's: only when the service received it counts.
    assert!(d.put("111111111", "old".into(), u64::MAX, t0));
    d.put("222222222", "edge".into(), 0, t0 + 10 * day);
    d.put("333333333", "new".into(), 0, t0 + 80 * day);
    assert!(!d.expire(t0 + 90 * day));
    assert!(d.expire(t0 + 90 * day + 1));
    assert!(d.get("111111111").is_none() && d.get("222222222").is_some());
    assert!(d.expire(t0 + 100 * day + 1));
    assert!(d.get("222222222").is_none() && d.get("333333333").is_some());
    // A write renews it, and an unchanged name is not "changed".
    assert!(!d.put("333333333", "new".into(), 1, t0 + 150 * day));
    assert!(!d.expire(t0 + 200 * day));
    assert!(d.expire(t0 + 300 * day));
    assert_eq!(d.all(), json!({"devices":{}}));
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn names_survive_restart_and_expired_ones_do_not_come_back() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("data/devices.json");
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    assert_eq!(put(addr, &format!("/devices/v1/name/{ID}"), &body("书房", 5)).await.0, 204);
    let mut file = Value::Null;
    for _ in 0..100 {
        if let Some(v) = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            if v["devices"][ID]["at"] == 5 {
                file = v;
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    task.abort();
    let _ = task.await;
    assert_eq!(file["devices"][ID]["name"], "书房", "{file:?}");
    assert!(file["devices"][ID]["put_at"].as_u64().unwrap().abs_diff(unix_now()) < 60);
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/devices/v1/all").await.1, json!({"devices":{ID:{"name":"书房","at":5}}}));
    // An old file: the expired one is gone at load.
    let old = json!({"devices":{ID:{"name":"旧","at":1,"put_at":1},"987654321":{"name":"新","at":2,"put_at":unix_now()}}});
    std::fs::write(&path, old.to_string()).unwrap();
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/devices/v1/all").await.1, json!({"devices":{"987654321":{"name":"新","at":2}}}));
}

#[tokio::test]
async fn a_bad_devices_file_is_moved_aside_and_only_that_block_is_lost() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("data");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("devices.json"), "{not json").unwrap();
    std::fs::write(dir.join("prefs.json"), r#"{"store":"0123456789abcdef","docs":{"keys":{"at":5,"data":["a"]}},"usage":{}}"#).unwrap();
    let lines: Arc<Mutex<Vec<Value>>> = Arc::default();
    let sink = lines.clone();
    let log = Log::new(move |v| sink.lock().unwrap().push(v.clone()));
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(serve_with_log(data_cfg(&d), l, log));
    assert_eq!(get(addr, "/devices/v1/all").await, (200, json!({"devices":{}})));
    assert_eq!(get(addr, "/prefs/v1/keys").await.1, json!({"at":5,"data":["a"]}));
    assert_eq!(std::fs::read(dir.join("devices.json.bad")).unwrap(), b"{not json");
    let failed: Vec<Value> = lines.lock().unwrap().iter().filter(|v| v["event"] == "load_failed").cloned().collect();
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0]["kind"], "parse");
    // The log carries the id, never the name.
    assert_eq!(put(addr, &format!("/devices/v1/name/{ID}"), &body("秘密的名字", 1)).await.0, 204);
    let all = lines.lock().unwrap().iter().map(|v| v.to_string()).collect::<String>();
    assert!(!all.contains("秘密的名字"), "{all}");
}
