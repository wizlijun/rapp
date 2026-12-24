//! `rapp metric` on the local IPC (roundtable spec §10, §11): the owner's pushed metrics kept in `metrics.json`, the
//! picks and their defaults, and this device's own `LD`/`TK` listed beside them. No center service here.

mod common;

use common::*;
use serde_json::{json, Value};

async fn call(a: &TestService, cmd: Value) -> Value {
    ipc_once(&a.svc, a.home.path(), cmd).await
}

#[tokio::test]
async fn metrics_are_pushed_listed_picked_and_removed() {
    let a = service().await;
    let r = call(&a, json!({"cmd":"metric_put","name":"sleep","abbr":"SL","value":62,"note":"睡了 6 小时"})).await;
    assert_eq!((&r["ok"], &r["center"], &r["metric"]["who"], &r["metric"]["ttl"]), (&json!(true), &json!("no_center"), &json!("me"), &json!(6 * 3600)), "{r}");
    // Refused before anything is kept.
    for (bad, why) in [
        (json!({"cmd":"metric_put","name":"x","abbr":"SLP","value":1}), "bad abbr"),
        (json!({"cmd":"metric_put","name":"x","abbr":"SL","value":101}), "bad value"),
        (json!({"cmd":"metric_put","name":"load","abbr":"LD","value":1}), "builtin"),
        (json!({"cmd":"metric_put","who":"nobody-like-this","name":"x","abbr":"SL","value":1}), "unknown name"),
    ] {
        assert_eq!(call(&a, bad).await, json!({"ok":false,"error":why}));
    }
    let kept: Value = rapp_net::config::read_json(&a.home.path().join("metrics.json")).unwrap().unwrap();
    assert_eq!(kept["items"].as_array().unwrap().len(), 1, "{kept}");

    // A device by its name is kept under its id.
    let r = call(&a, json!({"cmd":"metric_put","who":"TEST-A","name":"focus","abbr":"FO","value":40,"level":"warn"})).await;
    assert_eq!(r["metric"]["who"], json!(a.id), "{r}");

    let r = call(&a, json!({"cmd":"metric_ls"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mine: Vec<&Value> = r["metrics"].as_array().unwrap().iter().filter(|m| m["who"] == "me").collect();
    assert_eq!(mine.len(), 1, "{r}");
    assert_eq!((&mine[0]["abbr"], &mine[0]["value"], &mine[0]["from"]), (&json!("SL"), &json!(62.0), &json!("put")));
    assert!(mine[0].get("stale").is_none());
    assert_eq!(r["pick"]["me"], json!(["sleep"]), "the first pushed, without a pick: {r}");
    assert_eq!(r["pick"][&a.id], json!(["load", "quota"]), "a Host's default: {r}");
    assert_eq!(r["names"][&a.id], "test-a", "{r}");
    // Whatever this device's own two are, they are rApp's own and LD comes before TK.
    let own: Vec<&Value> = r["metrics"].as_array().unwrap().iter().filter(|m| m["who"] == json!(a.id) && m["from"] == "builtin").collect();
    assert!(own.iter().all(|m| m["abbr"] == "LD" || m["abbr"] == "TK"), "{r}");

    let r = call(&a, json!({"cmd":"metric_ls","who":"me"})).await;
    assert!(r["metrics"].as_array().unwrap().iter().all(|m| m["who"] == "me"), "{r}");
    assert_eq!(r["pick"].as_object().unwrap().keys().collect::<Vec<_>>(), ["me"], "{r}");

    let r = call(&a, json!({"cmd":"metric_pick","who":"test-a","names":["quota","focus"]})).await;
    assert_eq!((&r["ok"], &r["who"]), (&json!(true), &json!(a.id)), "{r}");
    assert_eq!(call(&a, json!({"cmd":"metric_pick","names":["a","a"]})).await, json!({"ok":false,"error":"bad names"}));
    let r = call(&a, json!({"cmd":"metric_ls","who":a.id})).await;
    assert_eq!(r["pick"][&a.id], json!(["quota", "focus"]), "{r}");

    assert_eq!(call(&a, json!({"cmd":"metric_rm","name":"nope"})).await, json!({"ok":false,"error":"not found"}));
    assert_eq!(call(&a, json!({"cmd":"metric_rm","name":"quota","who":"test-a"})).await, json!({"ok":false,"error":"builtin"}));
    let r = call(&a, json!({"cmd":"metric_rm","name":"sleep"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = call(&a, json!({"cmd":"metric_ls","who":"me"})).await;
    assert_eq!((r["metrics"].as_array().unwrap().len(), &r["pick"]["me"]), (0, &json!([])), "{r}");
}
