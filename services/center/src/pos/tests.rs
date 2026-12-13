use super::*;
use serde_json::json;

fn entry(id: &str, ts: &str, got: u64) -> Entry {
    let r = json!({"id": id, "ts": ts, "device": "111111111", "lat": 1.5, "lon": 2});
    Entry { id: id.into(), month: month_of(r.as_object().unwrap(), "2000-01"), tag: None, got: Some(got), rec: r.to_string() }
}

fn since(l: &Ledger, after: u64) -> Value {
    serde_json::from_str(&l.since(after, 1000, None, false)).unwrap()
}

#[test]
fn what_add_takes() {
    let ok = json!({"id": "a", "ts": "2026-12-14", "device": "537063009", "lat": 30.5, "lon": -1});
    assert!(valid(ok.as_object().unwrap()));
    for (k, v) in [("id", json!("")), ("ts", json!(1)), ("device", json!("012345678")), ("device", json!("53706300")), ("lat", json!("1")), ("lon", Value::Null)] {
        let mut r = ok.clone();
        r[k] = v;
        assert!(!valid(r.as_object().unwrap()), "{r}");
    }
}

#[test]
fn known_ids_are_skipped_and_take_no_seq() {
    let mut l = Ledger::keeping_first("pos");
    assert_eq!(l.add(vec![entry("a", "2026-12-01", 7), entry("b", "2026-12-01", 7)]).unwrap(), 2);
    // `a` again, and `c` twice in one batch: only the first `c` is taken.
    assert_eq!(l.add(vec![entry("a", "2026-12-02", 8), entry("c", "2026-11-02", 8), entry("c", "2026-12-03", 8)]).unwrap(), 3);
    let all = since(&l, 0);
    assert_eq!(all["records"][0]["rec"]["ts"], "2026-12-01");
    assert_eq!(all["records"][2], json!({"seq": 3, "got": 8, "rec": {"id": "c", "ts": "2026-11-02", "device": "111111111", "lat": 1.5, "lon": 2}}));
    assert_eq!(l.add(vec![]).unwrap(), 3);
    assert_eq!(l.months()["months"].as_array().unwrap().iter().map(|m| m["count"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn the_samples_are_what_the_service_gives() {
    let lines: Vec<Value> = include_str!("../../api/samples/pos.ndjson")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let d = tempfile::tempdir().unwrap();
    let mut l = Ledger::keeping_first("pos");
    l.open(d.path().join("pos"), &Log::new(|_| {}), |_| None);
    l.store = lines[0]["store"].as_str().unwrap().to_string();
    let recs: Vec<Entry> = lines[0]["records"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let rec = r["rec"].as_object().unwrap();
            let id = id_of(rec).unwrap().to_string();
            Entry { id, month: month_of(rec, "2000-01"), tag: None, got: r["got"].as_u64(), rec: r["rec"].to_string() }
        })
        .collect();
    let before = l.last();
    let seq = l.add(recs).unwrap();
    assert_eq!(since(&l, 0), lines[0]);
    assert_eq!(l.months(), lines[1]);
    assert_eq!(json!({"seq": seq, "added": seq - before}), lines[2]);
    assert_eq!(lines[3], json!({"what": "pos.added", "seq": seq}));
    // Read back from its files, it is the same (its store is the one in its `meta.json`).
    let mut m = Ledger::keeping_first("pos");
    m.open(d.path().join("pos"), &Log::new(|_| {}), |_| None);
    let mut back = since(&m, 0);
    back["store"] = lines[0]["store"].clone();
    assert_eq!((back, m.months()), (lines[0].clone(), lines[1].clone()));
}
