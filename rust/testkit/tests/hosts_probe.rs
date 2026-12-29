//! hosts-probe spec §8: B asks again and again (`hosts`, and `chat ls` every 2 s as the round table did); one device in
//! its `hosts.json` is an ID the relay does not know. The relay is asked about it twice (the second once
//! `pipe_guard::FAIL_FOR` has passed), then left alone for the hour, by every request; `hosts` says so; the device the
//! relay knows answers every time.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::time::Duration;

/// No device has this ID at the relay.
const GONE: &str = "500000001";
/// `pipe_guard::FAIL_FOR`, and a little more.
const PAST_FAIL_FOR: Duration = Duration::from_millis(15_500);

async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

fn row<'a>(r: &'a Value, id: &str) -> &'a Value {
    r["hosts"].as_array().and_then(|h| h.iter().find(|h| h["id"] == id)).unwrap_or_else(|| panic!("{id} in {r}"))
}

/// A sharing `port` and B that knows A and `GONE` by ID alone, both on `rig` with no LAN address: B reaches A, and
/// asks about `GONE`, only through the relay.
async fn a_b_and_gone(rig: &RelayRig, port: u16, b_ports: (u16, u16)) -> (TestService, TestService) {
    let a = a_on_relay(rig, Some(vec![])).await;
    let b = a_on_relay_ports(rig, Some(vec![]), b_ports).await;
    login(&a, b.home.path()).await;
    let r = ipc(&a, json!({"cmd":"share","ports":[port]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let hosts = json!([{"id": a.id, "name": "a"}, {"id": GONE, "name": "taoshao"}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    (a, b)
}

#[tokio::test]
async fn hosts_asks_the_relay_about_an_id_it_does_not_know_twice_and_says_so() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let (a, b) = a_b_and_gone(&rig, port, (29450, 10)).await;

    // A burst: the relay is asked once, the rest are answered from that.
    for i in 0..6 {
        // `fresh`: nothing `hosts` keeps stands in for an ask.
        let r = ipc(&b, json!({"cmd":"hosts","fresh":true})).await;
        assert_eq!(row(&r, &a.id)["shares"][0]["port"], port, "{i}: {r}");
        assert_eq!(row(&r, GONE)["error"], "unknown id", "{i}: {r}");
        assert_eq!(row(&r, GONE)["held_min"], Value::Null, "the first is not yet a hold: {i}: {r}");
    }
    assert_eq!(relay_connects(&rig, "unknown id"), 1);
    // Past it, the second; from then on an hour.
    tokio::time::sleep(PAST_FAIL_FOR).await;
    for i in 0..6 {
        let r = ipc(&b, json!({"cmd":"hosts","fresh":true})).await;
        assert_eq!(row(&r, &a.id)["shares"][0]["port"], port, "{i}: {r}");
        assert_eq!((&row(&r, GONE)["error"], &row(&r, GONE)["held_min"]), (&json!("unknown id"), &json!(60)), "{i}: {r}");
    }
    assert_eq!(relay_connects(&rig, "unknown id"), 2, "asked about GONE twice");
    let l = wait_log(b.home.path(), "relay_hold", |v| v["id"] == GONE).await;
    assert_eq!(l["mins"], 60, "{l}");

    // Every other request to it leaves the relay alone too (`rapp doctor --net` here), and A still answers.
    tokio::time::sleep(PAST_FAIL_FOR).await;
    let r = ipc(&b, json!({"cmd":"hosts_ping"})).await;
    assert_eq!((&row(&r, GONE)["ok"], &row(&r, &a.id)["ok"]), (&json!(false), &json!(true)), "{r}");
    assert_eq!(relay_connects(&rig, "unknown id"), 2);

    // Without `fresh`, what was asked within the minute is given: the same rows, nothing asked.
    let before = (relay_connects(&rig, "ok"), rig.streams());
    let r = ipc(&b, json!({"cmd":"hosts"})).await;
    assert_eq!(row(&r, &a.id)["shares"][0]["port"], port, "{r}");
    assert_eq!(row(&r, GONE)["error"], "unknown id", "{r}");
    assert_eq!((relay_connects(&rig, "ok"), rig.streams()), before);
    assert_eq!(relay_connects(&rig, "unknown id"), 2);
}

/// The round table's poll (东家 12-29): `chat ls` every 2 s asks each device for its terminals. Over 40 s, the relay is
/// asked about `GONE` twice; A answers all along.
#[tokio::test]
async fn chat_ls_every_two_seconds_asks_the_relay_about_an_id_it_does_not_know_twice() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    let (a, b) = a_b_and_gone(&rig, port, (29460, 10)).await;
    for i in 0..20 {
        let r = ipc(&b, json!({"cmd":"chat_ls"})).await;
        assert_eq!(r["ok"], true, "{i}: {r}");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    assert_eq!(relay_connects(&rig, "unknown id"), 2, "asked about GONE twice in 40 s");
    let r = ipc(&b, json!({"cmd":"hosts_ping"})).await;
    assert_eq!((&row(&r, GONE)["ok"], &row(&r, &a.id)["ok"]), (&json!(false), &json!(true)), "{r}");
    assert_eq!(relay_connects(&rig, "unknown id"), 2);
}
