//! The `pins` builtin: the pinned texts every app shares (`api/pins.md`).

mod common;

use std::time::Duration;

use common::{get, put, recv, request, start, watch};
use rapp_center::{serve, Config};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const ID: &str = "20261202-101530-%E9%83%A8%E7%BD%B2"; // 20261202-101530-部署
const RAW: &str = "20261202-101530-部署";

fn item(at: u64, text: &str) -> String {
    json!({"at": at, "text": text}).to_string()
}

async fn del(addr: std::net::SocketAddr, path: &str) -> (u16, Value) {
    request(addr, "DELETE", path, "").await
}

#[tokio::test]
async fn routes_list_pins_v1() {
    let addr = start(Config::default()).await;
    let routes = get(addr, "/v1/routes").await.1;
    assert!(routes["routes"].as_array().unwrap().contains(&json!({"name":"pins","kind":"builtin","v":1})), "{routes}");
}

#[tokio::test]
async fn put_get_and_a_later_at_wins() {
    let addr = start(Config::default()).await;
    let (c, all) = get(addr, "/pins/v1/all").await;
    assert_eq!(c, 200);
    let store = all["store"].clone();
    assert_eq!(all, json!({"store": store, "items": {}, "gone": {}}));
    assert_eq!(get(addr, &format!("/pins/v1/item/{ID}")).await, (404, json!({"error":"not found"})));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(5, "一\n二")).await, (204, None));
    assert_eq!(get(addr, &format!("/pins/v1/item/{ID}")).await, (200, json!({"at":5,"text":"一\n二"})));
    assert_eq!(get(addr, "/pins/v1/all").await.1, json!({"store": store, "items": {RAW: {"at":5}}, "gone": {}}));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(5, "x")).await, (409, Some(json!({"at":5}))));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(4, "x")).await, (409, Some(json!({"at":5}))));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(6, "新")).await, (204, None));
    assert_eq!(get(addr, &format!("/pins/v1/item/{ID}")).await.1, json!({"at":6,"text":"新"}));
}

#[tokio::test]
async fn a_removal_holds_off_older_changes() {
    let addr = start(Config::default()).await;
    let p = format!("/pins/v1/item/{ID}");
    assert_eq!(put(addr, &p, &item(5, "x")).await.0, 204);
    assert_eq!(del(addr, &format!("{p}?at=5")).await, (409, json!({"at":5})));
    assert_eq!(del(addr, &format!("{p}?at=7")).await, (204, Value::Null));
    assert_eq!(get(addr, &p).await.0, 404);
    assert_eq!(get(addr, "/pins/v1/all").await.1["gone"], json!({RAW: 7}));
    assert_eq!(put(addr, &p, &item(6, "old")).await, (409, Some(json!({"gone":7}))));
    assert_eq!(del(addr, &format!("{p}?at=7")).await, (409, json!({"gone":7})));
    // A removal of what is not here is still recorded: another device may have it.
    assert_eq!(del(addr, "/pins/v1/item/other?at=3").await, (204, Value::Null));
    assert_eq!(put(addr, "/pins/v1/item/other", &item(2, "x")).await, (409, Some(json!({"gone":3}))));
    // A later change brings it back; `gone` stays.
    assert_eq!(put(addr, &p, &item(8, "back")).await, (204, None));
    let all = get(addr, "/pins/v1/all").await.1;
    assert_eq!((all["items"].clone(), all["gone"].clone()), (json!({RAW: {"at":8}}), json!({RAW: 7, "other": 3})));
}

#[tokio::test]
async fn bad_requests() {
    let addr = start(Config::default()).await;
    let bad = (400, Some(json!({"error":"bad request"})));
    for id in ["a%2Fb", ".x", "%2Ex", "a%5Cb", "%ZZ", "%FF", &"x".repeat(201)] {
        assert_eq!(put(addr, &format!("/pins/v1/item/{id}"), &item(1, "t")).await, bad, "{id}");
    }
    for body in ["", "not json", "[]", r#"{"at":1}"#, r#"{"text":"t"}"#, r#"{"at":-1,"text":"t"}"#, r#"{"at":1,"text":5}"#] {
        assert_eq!(put(addr, "/pins/v1/item/a", body).await, bad, "{body}");
    }
    for q in ["", "?at=", "?at=x", "?at=-2", "?when=3"] {
        assert_eq!(del(addr, &format!("/pins/v1/item/a{q}")).await, (400, json!({"error":"bad request"})), "{q}");
    }
    assert_eq!(put(addr, "/pins/v1/item/a", &item(1, &"x".repeat(2 * 1024 * 1024))).await, (413, Some(json!({"error":"too large"}))));
    assert_eq!(put(addr, "/pins/v1/item/a", &item(1, &"x".repeat(2 * 1024 * 1024 - 100))).await, (204, None));
    let na = (405, json!({"error":"method not allowed"}));
    assert_eq!(request(addr, "POST", "/pins/v1/item/a", "").await, na);
    assert_eq!(request(addr, "PUT", "/pins/v1/all", "").await, na);
    for p in ["/pins/v1/", "/pins/v1/item", "/pins/v1/item/a/b", "/pins/v1/items/a"] {
        assert_eq!(get(addr, p).await, (404, json!({"error":"not found"})), "{p}");
    }
}

#[tokio::test]
async fn watch_pushes_without_text() {
    let addr = start(Config::default()).await;
    let mut w = watch(addr).await;
    assert_eq!(recv(&mut w).await, json!({"what":"hello"}));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(5, "secret")).await.0, 204);
    assert_eq!(recv(&mut w).await, json!({"what":"pins.item","id":RAW,"at":5}));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(4, "x")).await.0, 409);
    assert_eq!(del(addr, &format!("/pins/v1/item/{ID}?at=9")).await.0, 204);
    assert_eq!(recv(&mut w).await, json!({"what":"pins.gone","id":RAW,"at":9}));
}

fn data_cfg(d: &tempfile::TempDir) -> Config {
    Config { data: Some(d.path().join("data")), ..Config::default() }
}

#[tokio::test]
async fn pins_and_store_survive_restart_and_memory_mode_differs() {
    let d = tempfile::tempdir().unwrap();
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let task = tokio::spawn(serve(data_cfg(&d), l));
    assert_eq!(put(addr, &format!("/pins/v1/item/{ID}"), &item(5, "正文")).await.0, 204);
    assert_eq!(del(addr, "/pins/v1/item/x?at=3").await.0, 204);
    let all = get(addr, "/pins/v1/all").await.1;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    task.abort();
    let _ = task.await;
    let file = d.path().join("data/pins.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let addr = start(data_cfg(&d)).await;
    assert_eq!(get(addr, "/pins/v1/all").await.1, all);
    assert_eq!(get(addr, &format!("/pins/v1/item/{ID}")).await.1, json!({"at":5,"text":"正文"}));
    assert_eq!(get(addr, "/v1/health").await.1["size"]["pins"], std::fs::metadata(&file).unwrap().len());
    let (a, b) = (start(Config::default()).await, start(Config::default()).await);
    assert_ne!(get(a, "/pins/v1/all").await.1["store"], get(b, "/pins/v1/all").await.1["store"]);
}
