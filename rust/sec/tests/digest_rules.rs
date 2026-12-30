//! Spec 2026-12-28-rapp-security-patrol-design §4.1 and §4.2: the digest's rules of phase 2 (L3, L5, A5, A6).

use rapp_sec::digest::{Device, Digest, Tally, PAGE};
use rapp_sec::sample::{self, DUO_ID, IP};
use rapp_sec::{scan, time, Known};
use serde_json::{json, Value};

const T0: u64 = 1_798_438_200; // 2026-12-28T06:10:00Z
const DAY: u64 = 86_400;

fn known() -> Known {
    Known { names: sample::names(), ..Known::default() }
}

fn line(t: u64, ev: &str, fields: Value) -> Value {
    let mut v = fields;
    v["t"] = time::format(t).into();
    v["ev"] = ev.into();
    v
}

/// The digest of `lines` from `since` on, with the family's devices (the Duo, enrolled long ago).
fn digest(since: u64, lines: &[Value]) -> Digest {
    let mut t = Tally::default();
    for l in lines {
        t.add(l);
    }
    let mut d = t.digest(since, None, PAGE);
    d.devices = vec![Device { fp: sample::duo_fp(), id: Some(DUO_ID.into()), enrolled_at: Some("2026-11-01T00:00:00Z".into()), revoked: false, kind: None }];
    d
}

fn wrong_key(t: u64, fp: &str) -> Value {
    line(t, "enroll", json!({"fp": fp, "from": format!("{IP}:5000"), "result": "key changed"}))
}

fn revoked(t: u64, fp: &str) -> Value {
    line(t, "revoked", json!({"fp": fp, "from": format!("{IP}:5000")}))
}

#[test]
fn l3_three_wrong_keys_a_day_is_low() {
    let old = sample::fp('a');
    let three: Vec<Value> = (0..3).map(|i| wrong_key(T0 + i * 60, &old)).collect();
    let r = scan(&digest(T0 - 3600, &three), &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert!(f.rule.contains(&"L3".to_string()), "{:?}", f.rule);
    assert_eq!(f.level, "低");
    assert_eq!(f.count, 3);
    assert!(f.fix.as_deref().unwrap().contains("还拿着旧 key"), "{:?}", f.fix);
    assert_eq!(f.subject.fp8.as_deref(), Some(&old[..8]));
    let two: Vec<Value> = (0..2).map(|i| wrong_key(T0 + i * 60, &old)).collect();
    assert!(scan(&digest(T0 - 3600, &two), &known(), "x").findings.is_empty());
}

#[test]
fn l3_two_days_running_is_medium() {
    let old = sample::fp('a');
    let lines = [wrong_key(T0 - DAY, &old), wrong_key(T0, &old)];
    let r = scan(&digest(T0 - 2 * DAY, &lines), &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["L3".to_string()], "中"));
    assert_eq!(f.count, 2);
    // Two days apart is not running.
    let apart = [wrong_key(T0 - 2 * DAY, &old), wrong_key(T0, &old)];
    assert!(scan(&digest(T0 - 3 * DAY, &apart), &known(), "x").findings.is_empty());
}

#[test]
fn l5_revoked_back_once_is_medium_eleven_is_high() {
    let gone = sample::fp('b');
    let once = scan(&digest(T0 - 3600, &[revoked(T0, &gone)]), &known(), "x");
    assert_eq!(once.findings.len(), 1, "{:#?}", once.findings);
    let f = &once.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["L5".to_string()], "中"));
    assert!(f.fix.as_deref().unwrap().contains("它还开着"), "{:?}", f.fix);
    let ten: Vec<Value> = (0..10).map(|i| revoked(T0 + i * 60, &gone)).collect();
    assert_eq!(scan(&digest(T0 - 3600, &ten), &known(), "x").findings[0].level, "中", "ten is not more than ten");
    let eleven: Vec<Value> = (0..11).map(|i| revoked(T0 + i * 60, &gone)).collect();
    let f = &scan(&digest(T0 - 3600, &eleven), &known(), "x").findings[0];
    assert_eq!((f.level.as_str(), f.count), ("高", 11));
    // Another device came back, not this one: nothing of this one.
    let other = scan(&digest(T0 - 3600, &[revoked(T0, &sample::fp('c'))]), &known(), "x");
    assert!(other.findings.iter().all(|f| f.subject.fp8.as_deref() != Some(&gone[..8])));
    assert!(scan(&digest(T0 - 3600, &[]), &known(), "x").findings.is_empty());
}

#[test]
fn a5_moved_is_medium() {
    let x = sample::fp('d');
    let moved = line(T0, "device_moved", json!({"fp": x, "to": "b1b2b3b4", "from": format!("{IP}:5000"), "via": "quic"}));
    let r = scan(&digest(T0 - 3600, &[moved]), &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["A5".to_string()], "中"));
    assert!(f.fix.as_deref().unwrap().contains("另一家的 key"), "{:?}", f.fix);
    assert_eq!(f.from.as_ref().unwrap().ip, IP);
    // A device that registers and connects within its family as usual has not moved.
    let usual = [
        line(T0, "register", json!({"fp": x, "id": "777777777", "from": format!("{IP}:5000"), "result": "ok"})),
        line(T0 + 60, "connect", json!({"fp": x, "to": DUO_ID, "from": format!("{IP}:5000"), "result": "ok"})),
    ];
    let r = scan(&digest(T0 - 3600, &usual), &known(), "x");
    assert!(r.findings.iter().all(|f| !f.rule.contains(&"A5".to_string())), "{:#?}", r.findings);
}

#[test]
fn a6_id_taken_of_ours_is_medium() {
    let x = sample::fp('e');
    let taken = |id: &str| line(T0, "register", json!({"fp": x, "id": id, "from": format!("{IP}:5000"), "result": "id taken"}));
    let r = scan(&digest(T0 - 3600, &[taken(DUO_ID)]), &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert_eq!((f.rule.clone(), f.level.as_str()), (vec!["A6".to_string()], "中"));
    assert!(f.title.contains("iPhoneDuo"), "the ID's owner is named: {}", f.title);
    assert!(f.fix.as_deref().unwrap().contains("重新生成编号"), "{:?}", f.fix);
    // An ID that is not one of the family's: nothing.
    assert!(scan(&digest(T0 - 3600, &[taken("777777777")]), &known(), "x").findings.is_empty());
}

#[test]
fn new_rules_merge_into_one_per_device() {
    // A device that came back after it was revoked, with the old key: one finding, the worse rule leads.
    let x = sample::fp('a');
    let mut lines: Vec<Value> = (0..3).map(|i| wrong_key(T0 + i * 60, &x)).collect();
    lines.push(revoked(T0 + 300, &x));
    let r = scan(&digest(T0 - 3600, &lines), &known(), "x");
    assert_eq!(r.findings.len(), 1, "{:#?}", r.findings);
    let f = &r.findings[0];
    assert_eq!(f.rule, ["L3", "L5"]);
    assert_eq!(f.level, "中");
    assert!(f.fix.as_deref().unwrap().contains("它还开着"), "the title and fix follow L5: {:?}", f.fix);
}
