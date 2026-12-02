//! The samples in `api/samples/` are what a relay really answers: the CLI's and the activation page's
//! tests read the same files, so they must not drift (spec 2026-12-03 relay multi-user §8.5).

mod common;

use common::*;
use serde_json::Value;

/// `want` with "*" for any value that is there.
fn matches(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::String(s), g) if s == "*" => !g.is_null(),
        (Value::Object(w), Value::Object(g)) => w.len() == g.len() && w.iter().all(|(k, v)| g.get(k).is_some_and(|x| matches(v, x))),
        (Value::Array(w), Value::Array(g)) => w.len() == g.len() && w.iter().zip(g).all(|(a, b)| matches(a, b)),
        _ => want == got,
    }
}

fn lines(name: &str) -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("api/samples").join(name);
    std::fs::read_to_string(path).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[tokio::test]
async fn admin_samples_are_what_the_relay_answers() {
    let r = start_relay_without_key(|_| {}).await;
    for s in lines("admin.ndjson") {
        let got = admin(&r, s["req"].clone()).await;
        assert!(matches(&s["reply"], &got), "{}\n  want {}\n  got  {got}", s["note"], s["reply"]);
    }
}

#[tokio::test]
async fn activate_samples_are_what_the_relay_answers() {
    let r = start_relay_without_key(|_| {}).await;
    for s in lines("activate.ndjson") {
        if let Some(req) = s.get("admin") {
            assert_eq!(admin(&r, req.clone()).await["ok"], true);
            continue;
        }
        let line = format!("{}\n", s["req"]);
        let got = tcp_line(r.relay.tcp_addr.unwrap(), line.as_bytes()).await.expect("a reply");
        assert!(matches(&s["reply"], &got), "{}\n  want {}\n  got  {got}", s["note"], s["reply"]);
    }
}
