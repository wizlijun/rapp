use super::*;

fn rec(id: &str, ts: &str, text: &str) -> (String, String, String) {
    let r = json!({"id": id, "ts": ts, "text": text});
    let month = month_of(r.as_object().unwrap(), "2000-01");
    (id.to_string(), month, r.to_string())
}

fn since(i: &Inputs, after: u64, limit: u64) -> Value {
    serde_json::from_str(&i.since(after, limit)).unwrap()
}

fn seqs(v: &Value) -> Vec<u64> {
    v["records"].as_array().unwrap().iter().map(|r| r["seq"].as_u64().unwrap()).collect()
}

fn quiet() -> Log {
    Log::new(|_| {})
}

#[test]
fn months() {
    assert!(is_month("2026-12") && is_month("1999-01"));
    for no in ["2026-13", "2026-00", "2026-1", "26-12-01", "2026/12", "abcd-12", "2026-12-01"] {
        assert!(!is_month(no), "{no}");
    }
    assert_eq!(utc_month(0), "1970-01");
    assert_eq!(utc_month(1_764_633_600), "2025-12"); // 2025-12-02 00:00 UTC
    assert_eq!(utc_month(1_772_323_199), "2026-02"); // 2026-02-28 23:59:59 UTC
    assert_eq!(utc_month(1_772_323_200), "2026-03");
    let m = |v: Value| month_of(v.as_object().unwrap(), "2000-01");
    assert_eq!(m(json!({"ts": "2026-11-30T23:59:00+08:00"})), "2026-11");
    assert_eq!(m(json!({"ts": "1764633600"})), "2000-01");
    assert_eq!(m(json!({"ts": 5})), "2000-01");
    assert_eq!(m(json!({})), "2000-01");
    assert_eq!(m(json!({"ts": "2026-1"})), "2000-01");
}

#[test]
fn the_same_id_again_takes_a_new_seq_and_the_old_one_goes() {
    let mut i = Inputs::new();
    assert_eq!(i.add(vec![rec("a", "2026-11-01", "1"), rec("b", "2026-11-02", "2")]).unwrap(), 2);
    assert_eq!(i.add(vec![rec("a", "2026-12-01", "1b")]).unwrap(), 3);
    let all = since(&i, 0, 10);
    assert_eq!(seqs(&all), [2, 3]);
    assert_eq!(all["records"][1]["rec"]["text"], "1b");
    assert_eq!((all["seq"].as_u64(), all["more"].as_bool()), (Some(3), Some(false)));
    // Nothing after: the highest seq given.
    assert_eq!(since(&i, 3, 10)["seq"], 3);
    assert_eq!(since(&i, 3, 10)["records"], json!([]));
    assert_eq!(since(&i, 99, 10)["seq"], 3);
    // In memory a month whose records were all replaced is gone.
    assert_eq!(i.months()["months"].as_array().unwrap().iter().map(|m| m["month"].clone()).collect::<Vec<_>>(), [json!("2026-11"), json!("2026-12")]);
    assert_eq!(i.months()["months"][0]["count"], 1);
    // Twice in one batch: the later one counts.
    assert_eq!(i.add(vec![rec("c", "2026-12-01", "x"), rec("c", "2026-12-01", "y")]).unwrap(), 5);
    assert_eq!(seqs(&since(&i, 3, 10)), [5]);
    // An empty add gives the highest seq.
    assert_eq!(i.add(vec![]).unwrap(), 5);
}

#[test]
fn since_pages_with_more() {
    let mut i = Inputs::new();
    let recs: Vec<_> = (0..7).map(|n| rec(&format!("r{n}"), "2026-12-01", "t")).collect();
    i.add(recs).unwrap();
    let p1 = since(&i, 0, 3);
    assert_eq!((seqs(&p1), p1["seq"].as_u64(), p1["more"].as_bool()), (vec![1, 2, 3], Some(3), Some(true)));
    let p2 = since(&i, 3, 3);
    assert_eq!((seqs(&p2), p2["more"].as_bool()), (vec![4, 5, 6], Some(true)));
    let p3 = since(&i, 6, 3);
    assert_eq!((seqs(&p3), p3["seq"].as_u64(), p3["more"].as_bool()), (vec![7], Some(7), Some(false)));
}

#[test]
fn drop_takes_whole_months_before_and_nothing_else() {
    let mut i = Inputs::new();
    i.add(vec![rec("a", "2026-10-05", "1"), rec("b", "2026-11-05", "2"), rec("c", "2026-12-05", "3")]).unwrap();
    assert_eq!(i.drop_before("2026-11").unwrap(), 1);
    assert_eq!(seqs(&since(&i, 0, 10)), [2, 3]);
    assert_eq!(i.drop_before("2026-11").unwrap(), 0);
    assert_eq!(i.drop_before("2026-12").unwrap(), 1);
    assert_eq!(seqs(&since(&i, 0, 10)), [3]);
    // The next seq still goes up.
    assert_eq!(i.add(vec![rec("d", "2026-12-06", "4")]).unwrap(), 4);
}

#[test]
fn files_are_appended_and_read_back() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("inputs");
    let mut i = Inputs::new();
    i.open(dir.clone(), &quiet());
    let store = i.store.clone();
    i.add(vec![rec("a", "2026-11-05", "1"), rec("b", "2026-12-05", "2")]).unwrap();
    i.add(vec![rec("a", "2026-12-06", "1b")]).unwrap();
    let nov = fs::read_to_string(dir.join("2026-11.ndjson")).unwrap();
    assert_eq!(nov.lines().count(), 1);
    assert_eq!(fs::read_to_string(dir.join("2026-12.ndjson")).unwrap().lines().count(), 2);
    // A replaced record's old line stays in its file, and counts in the bytes.
    let months = i.months();
    assert_eq!(months["months"][0], json!({"month": "2026-11", "count": 0, "bytes": nov.len()}));
    let mut j = Inputs::new();
    j.open(dir.clone(), &quiet());
    assert_eq!(j.store, store);
    assert_eq!(since(&j, 0, 10), since(&i, 0, 10));
    assert_eq!(j.months(), months);
    assert_eq!(j.add(vec![rec("c", "2026-12-07", "3")]).unwrap(), 4);
}

#[test]
fn a_drop_keeps_the_highest_seq_across_a_restart() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("inputs");
    let mut i = Inputs::new();
    i.open(dir.clone(), &quiet());
    i.add(vec![rec("a", "2026-12-05", "1"), rec("b", "2026-10-05", "2")]).unwrap();
    assert_eq!(i.drop_before("2026-11").unwrap(), 1);
    assert!(!dir.join("2026-10.ndjson").exists());
    i.add(vec![rec("c", "2026-10-07", "3")]).unwrap();
    assert_eq!(i.drop_before("2026-11").unwrap(), 1);
    let mut j = Inputs::new();
    j.open(dir, &quiet());
    assert_eq!(seqs(&since(&j, 0, 10)), [1]);
    assert_eq!(j.add(vec![rec("d", "2026-12-07", "4")]).unwrap(), 4);
}

#[test]
fn bad_lines_are_skipped_and_a_cut_line_is_ended() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("inputs");
    fs::create_dir_all(&dir).unwrap();
    let good = r#"{"seq":4,"rec":{"id":"a","ts":"2026-12-01"}}"#;
    fs::write(dir.join("2026-12.ndjson"), format!("{good}\nnot json\n{{\"seq\":5,\"rec\":{{\"ts\":1}}}}\n{{\"seq\":6,\"rec\":{{\"id\":\"b\"")).unwrap();
    fs::write(dir.join("notes.txt"), "x").unwrap();
    let lines = std::sync::Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    let mut i = Inputs::new();
    i.open(dir.clone(), &Log::new(move |v| sink.lock().unwrap().push(v.clone())));
    assert_eq!(seqs(&since(&i, 0, 10)), [4]);
    let logged = lines.lock().unwrap().clone();
    assert!(logged.iter().any(|l| l["event"] == "load_skipped" && l["lines"] == 3), "{logged:?}");
    // The next seq is past every line read, and its line starts on its own.
    assert_eq!(i.add(vec![rec("c", "2026-12-02", "x")]).unwrap(), 6);
    let mut j = Inputs::new();
    j.open(dir, &quiet());
    assert_eq!(seqs(&since(&j, 0, 10)), [4, 6]);
}

#[test]
fn the_samples_are_what_the_service_gives() {
    let lines: Vec<Value> = include_str!("../../api/samples/inputs.ndjson")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let d = tempfile::tempdir().unwrap();
    let mut i = Inputs::new();
    i.open(d.path().join("inputs"), &quiet());
    i.store = lines[0]["store"].as_str().unwrap().to_string();
    // First an older version of the first record, in November; then the records of line 0.
    let mut first = lines[0]["records"][0]["rec"].clone();
    first["ts"] = json!("2026-11-30T23:59:00+08:00");
    first["text"] = json!("跑一下测");
    first.as_object_mut().unwrap().remove("project");
    let as_add = |r: &Value| (r["id"].as_str().unwrap().to_string(), month_of(r.as_object().unwrap(), "2000-01"), r.to_string());
    i.add(vec![as_add(&first)]).unwrap();
    let recs: Vec<_> = lines[0]["records"].as_array().unwrap().iter().map(|r| as_add(&r["rec"])).collect();
    let seq = i.add(recs).unwrap();
    assert_eq!(since(&i, 0, LIMIT_DEFAULT), lines[0]);
    assert_eq!(i.months(), lines[1]);
    assert_eq!(lines[2], json!({"what": "inputs.added", "seq": seq}));
    let before = lines[3]["before"].as_str().unwrap();
    assert_eq!(json!({"dropped": i.drop_before(before).unwrap()}), lines[4]);
}
