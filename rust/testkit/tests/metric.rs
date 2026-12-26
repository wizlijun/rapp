//! `rapp metric` on the local IPC (roundtable spec §10, §11): the owner's pushed metrics kept in `metrics.json`, the
//! picks and their defaults, and this device's own `LD`/`TK` listed beside them; without a center service, and with one
//! (every device's two from its `metrics-now`, the 「有人在看」 signal in `metrics-watch`, rt-now).

mod common;

use common::sharing::*;
use common::*;
use serde_json::{json, Value};
use std::time::Duration;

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
    // No center service: the devices this one reaches were asked, as before.
    assert_eq!(r["snapshots"], "no_center", "{r}");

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

/// A port nothing listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// `method path` on `127.0.0.1:<port>` by hand, with `body`: the JSON answer, or None.
async fn http(port: u16, method: &str, path: &str, body: Option<&Value>) -> Option<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let go = async {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let b = body.map(|b| b.to_string()).unwrap_or_default();
        let req = format!("{method} {path} HTTP/1.1\r\nHost: rapp-state\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len());
        tcp.write_all(req.as_bytes()).await.ok()?;
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.ok()?;
        let (_, body) = text.split_once("\r\n\r\n")?;
        Some(serde_json::from_str::<Value>(body.trim()).unwrap_or(Value::Null))
    };
    tokio::time::timeout(Duration::from_secs(5), go).await.ok().flatten()
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

#[tokio::test]
async fn with_a_center_every_devices_two_come_from_it_and_looking_asks_for_them() {
    let p = free_port();
    let services = json!({"center": {"on": false, "port": p, "store": "memory"}});
    let (a, _) = start_sharing(|h| std::fs::write(h.join("services.json"), services.to_string()).unwrap()).await;
    let r = call(&a, json!({"cmd":"state","on":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    // Six other devices' two, as they wrote them (this one never reached any of them); one has stopped writing.
    let now = now_s();
    let mut by = serde_json::Map::new();
    for i in 1..=6 {
        let at = if i == 6 { now - 600 } else { now - 10 };
        let bars = json!([
            {"name":"load","abbr":"LD","value":10 * i,"level":"ok","at":at,"ttl":300,"from":"builtin"},
            {"name":"quota","abbr":"TK","value":5 * i,"level":"warn","at":at,"ttl":3600,"from":"builtin"}]);
        by.insert(format!("10000000{i}"), json!({"name": format!("dev{i}"), "at": at, "ttl": 180, "metrics": bars}));
    }
    let put = json!({"at": now * 1000, "base": 0, "data": {"v": 1, "by": by}});
    http(p, "PUT", "/prefs/v1/metrics-now", Some(&put)).await.expect("the center takes it");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    let r = loop {
        let r = call(&a, json!({"cmd":"metric_ls"})).await;
        if r["snapshots"] == "center" {
            break r;
        }
        assert!(tokio::time::Instant::now() < deadline, "never from the center: {r}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let names = r["names"].as_object().unwrap();
    assert_eq!(names.len(), 7, "this device and the six: {r}");
    assert_eq!(r["metrics"][0]["who"], json!(a.id), "its own first, as just worked out: {r}");
    assert_eq!(r["names"]["100000003"], "dev3");
    let of = |who: &str| r["metrics"].as_array().unwrap().iter().filter(|m| m["who"] == who).cloned().collect::<Vec<_>>();
    assert_eq!(of("100000003").iter().map(|m| m["value"].clone()).collect::<Vec<_>>(), [json!(30), json!(15)], "{r}");
    assert!(of("100000003").iter().all(|m| m.get("stale").is_none()), "{r}");
    assert!(of("100000006").iter().all(|m| m["stale"] == true), "stopped writing: grey: {r}");
    assert_eq!(r["pick"]["100000005"], json!(["load", "quota"]));
    // The owner's two, as rapp-vitals pushes them (`rapp metric put --who me … --ttl 1800`, then a pick): into the
    // center service, so every device and phone lists them.
    for (name, abbr, v) in [("hp", "HP", 70), ("attention", "AT", 40)] {
        let r = call(&a, json!({"cmd":"metric_put","who":"me","name":name,"abbr":abbr,"value":v,"ttl":1800})).await;
        assert_eq!((&r["ok"], &r["center"]), (&json!(true), &json!("ok")), "{r}");
    }
    assert_eq!(call(&a, json!({"cmd":"metric_pick","who":"me","names":["hp","attention"]})).await["center"], "ok");
    let kept = http(p, "GET", "/prefs/v1/metrics", None).await.unwrap();
    let items = kept["data"]["items"].as_array().unwrap();
    assert_eq!(items.iter().map(|m| (m["name"].clone(), m["ttl"].clone())).collect::<Vec<_>>(), [(json!("hp"), json!(1800)), (json!("attention"), json!(1800))], "{kept}");
    let r = call(&a, json!({"cmd":"metric_ls","who":"me"})).await;
    assert_eq!(r["pick"]["me"], json!(["hp", "attention"]), "{r}");
    assert_eq!(r["metrics"].as_array().unwrap().len(), 2, "{r}");
    // One device asked: only it.
    let r = call(&a, json!({"cmd":"metric_ls","who":"100000002"})).await;
    assert_eq!(r["names"].as_object().unwrap().keys().collect::<Vec<_>>(), ["100000002"], "{r}");

    // The round table opens here: the signal is on, everyone is asked, and this device writes its own at once.
    let r = call(&a, json!({"cmd":"metric_ls","watch":true})).await;
    assert_eq!(r["ok"], true, "{r}");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        let w = http(p, "GET", "/prefs/v1/metrics-watch", None).await.unwrap_or(Value::Null);
        let mine = &w["data"]["by"][&a.id];
        if mine["until"].as_u64().is_some_and(|u| u > now_s()) && mine["asked"].is_u64() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "no signal: {w}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    // Asked: its own two written at once, counting for 180 s, the six others left as they were.
    loop {
        let d = http(p, "GET", "/prefs/v1/metrics-now", None).await.unwrap_or(Value::Null);
        let mine = &d["data"]["by"][&a.id];
        if mine["ttl"] == 180 {
            assert_eq!(mine["name"], "test-a", "{d}");
            assert!(mine["metrics"].as_array().is_some_and(|m| !m.is_empty() && m.iter().all(|m| m["who"] == json!(a.id))), "{d}");
            assert_eq!(d["data"]["by"].as_object().unwrap().len(), 7, "{d}");
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "not written: {d}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
