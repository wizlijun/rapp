use super::*;

use std::fs;
use std::sync::Arc;

use State::{Down, Up};

const DEV: &str = "250068177";
/// A `now` later than every time the tests use.
const NOW: u64 = 1_000_000;

fn quiet() -> Log {
    Log::new(|_| {})
}

fn sid(name: &str) -> String {
    format!("svc:{DEV}:{name}")
}

fn svc(name: &str, does: &str) -> Map<String, Value> {
    let v = json!({"device": DEV, "name": name, "title": "语音转文字", "does": does,
                   "runs_in": {"term": name}, "check": {"port": 8790}});
    v.as_object().unwrap().clone()
}

fn log_of(w: &Who, id: Option<&str>, since: Option<u64>) -> Value {
    serde_json::from_str(&w.log(id, since)).unwrap()
}

fn opened(dir: &std::path::Path) -> Who {
    let mut w = Who::new();
    w.open(dir.to_path_buf(), &quiet());
    w
}

#[test]
fn who_reload_keeps_table() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("who");
    let mut w = opened(&dir);
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    w.put(&sid("asr"), svc("asr", "二"), Some(1), 20).unwrap();
    w.put(&sid("ocr"), svc("ocr", "认字"), None, 30).unwrap();
    w.delete(&sid("ocr"), Some(1), 40).unwrap();
    w.seen(vec![(sid("asr"), Up, 50)], NOW).unwrap();
    let r = opened(&dir);
    assert_eq!(r.all(), w.all());
    assert_eq!(r.all()["seq"], 5);
    assert_eq!(r.log(None, None), w.log(None, None));
    // seq and versions go on; a deleted id starts again past its delete.
    let mut r = r;
    assert_eq!(r.put(&sid("ocr"), svc("ocr", "认字"), Some(0), 60).unwrap(), 3);
    assert_eq!(r.put(&sid("asr"), svc("asr", "三"), Some(2), 70).unwrap(), 3);
    assert_eq!(r.all()["seq"], 7);
    assert_eq!(fs::read_to_string(dir.join("log.ndjson")).unwrap().lines().count(), 7);
}

#[test]
fn who_reload_skips_cut_last_line() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("who");
    let mut w = opened(&dir);
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    w.put(&format!("host:{DEV}"), json!({"device": DEV, "duties": []}).as_object().unwrap().clone(), None, 20).unwrap();
    let before = w.all();
    // Bad lines in the middle, and a line cut off by a crash at the end.
    let mut f = fs::OpenOptions::new().append(true).open(dir.join("log.ndjson")).unwrap();
    use std::io::Write;
    write!(f, "not json\n{{\"seq\":3,\"id\":\"host:x\",\"v\":1,\"at\":1,\"by\":\"x\",\"rec\":{{}}}}\n{{\"seq\":4,\"id\":\"{}\",\"v\":2,\"at\":30,\"by\":\"{DEV}\",\"rec\":{{\"dev", sid("asr")).unwrap();
    drop(f);
    let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = lines.clone();
    let mut r = Who::new();
    r.open(dir.clone(), &Log::new(move |v| sink.lock().unwrap().push(v.clone())));
    let mut want = before.clone();
    // Every seq read was given once: the next one is past it.
    want["seq"] = json!(3);
    assert_eq!(r.all(), want);
    let logged = lines.lock().unwrap().clone();
    assert!(logged.iter().any(|l| l["event"] == "load_skipped" && l["block"] == "who" && l["lines"] == 3), "{logged:?}");
    // Nothing of the records in the log lines.
    assert!(!format!("{logged:?}").contains("语音"), "{logged:?}");
    // The next write starts a line of its own, and the next start reads it.
    assert_eq!(r.put(&sid("asr"), svc("asr", "二"), Some(1), 40).unwrap(), 2);
    let again = opened(&dir);
    assert_eq!(again.all(), r.all());
    assert_eq!(again.all()["entries"][sid("asr")]["rec"]["does"], "二");
    assert_eq!(again.all()["seq"], 4);
}

#[test]
fn seen_json_behind_the_log_is_caught_up() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("who");
    let mut w = opened(&dir);
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    w.put(&sid("ocr"), svc("ocr", "二"), None, 10).unwrap();
    w.seen(vec![(sid("asr"), Up, 100), (sid("ocr"), Up, 100)], NOW).unwrap();
    w.seen(vec![(sid("asr"), Up, 200), (sid("ocr"), Up, 200)], NOW).unwrap();
    disk::write(&dir, SEEN, &w.seen_json()).unwrap();
    // A flip after the last seen.json: only the log has it.
    assert_eq!(w.seen(vec![(sid("asr"), Down, 300), (sid("ocr"), Up, 300)], NOW).unwrap().flipped, [(sid("asr"), Down)]);
    let r = opened(&dir);
    // asr: the log's flip is newer; ocr: seen.json's time is newer than its last flip.
    assert_eq!(r.all()["seen"], json!({ sid("asr"): {"state":"down","at":300}, sid("ocr"): {"state":"up","at":200} }));
    // A seen.json that cannot be read is moved aside; the log still gives the flips.
    fs::write(dir.join(SEEN), "{not json").unwrap();
    let r = opened(&dir);
    assert!(dir.join("seen.json.bad").exists());
    assert_eq!(r.all()["seen"], json!({ sid("asr"): {"state":"down","at":300}, sid("ocr"): {"state":"up","at":100} }));
    // Ids no longer in the table are dropped from it.
    let mut w = r;
    w.delete(&sid("ocr"), None, 400).unwrap();
    fs::write(dir.join(SEEN), json!({ sid("ocr"): {"state":"up","at":500} }).to_string()).unwrap();
    assert_eq!(opened(&dir).all()["seen"], json!({ sid("asr"): {"state":"down","at":300} }));
}

#[test]
fn a_failed_append_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("who");
    let mut w = opened(&dir);
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    let before = w.all();
    // The log file made a directory: appends fail.
    fs::remove_file(dir.join(LOG)).unwrap();
    fs::create_dir(dir.join(LOG)).unwrap();
    assert!(matches!(w.put(&sid("asr"), svc("asr", "二"), None, 20), Err(Refused::Io(_))));
    assert!(matches!(w.delete(&sid("asr"), None, 20), Err(Refused::Io(_))));
    assert!(w.seen(vec![(sid("asr"), Up, 20)], NOW).is_err());
    let mut after = w.all();
    after["seq"] = before["seq"].clone();
    assert_eq!(after, before);
}

#[test]
fn the_samples_are_what_the_service_gives() {
    let lines: Vec<Value> = include_str!("../../api/samples/who.ndjson")
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let mut w = Who::new();
    w.store = lines[0]["store"].as_str().unwrap().to_string();
    // Line 1 is the whole log, newest first: made again from the oldest.
    let mut flipped = Vec::new();
    for item in lines[1]["items"].as_array().unwrap().iter().rev() {
        let (id, at) = (item["id"].as_str().unwrap(), item["at"].as_u64().unwrap());
        let v = match (&item["seen"], &item["rec"]) {
            (Value::String(s), _) => {
                flipped = w.seen(vec![(id.to_string(), State::parse(s).unwrap(), at)], at).unwrap().flipped;
                continue;
            }
            (_, Value::Null) => w.delete(id, None, at).unwrap(),
            (_, rec) => w.put(id, rec.as_object().unwrap().clone(), None, at).unwrap(),
        };
        assert_eq!(item["v"], v);
    }
    assert_eq!(w.all(), lines[0]);
    assert_eq!(log_of(&w, None, None), lines[1]);
    let (id, v) = lines[0]["entries"].as_object().unwrap().iter().find(|(i, _)| i.starts_with("svc:")).unwrap();
    assert_eq!(lines[2], json!({"what": "who.changed", "id": id, "v": v["v"]}));
    let ids: Vec<&String> = flipped.iter().map(|(i, _)| i).collect();
    assert_eq!(lines[3], json!({"what": "who.seen", "ids": ids}));
    let flipped: Vec<Value> = flipped.iter().map(|(i, s)| json!({"id": i, "state": s.as_str()})).collect();
    assert_eq!(lines[4], json!({ "flipped": flipped }));
    // Line 5: a write with a stale base.
    assert_eq!(lines[5], json!({"v": v["v"]}));
    assert!(matches!(w.put(id, svc("asr", "x"), Some(1), 1), Err(Refused::Conflict(n)) if json!(n) == v["v"]));
}

#[test]
fn a_report_from_the_future_is_brought_back_to_now() {
    let mut w = Who::new();
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    let now = 1_800_000_000_000;
    let day = 24 * 3600 * 1000;
    // A clock a day ahead: taken as now, so the next report from a right clock still counts.
    let r = w.seen(vec![(sid("asr"), Up, now + day)], now).unwrap();
    assert_eq!(r, Reported { flipped: vec![(sid("asr"), Up)], taken: 1 });
    assert_eq!(w.all()["seen"][sid("asr")], json!({"state":"up","at":now}));
    let r = w.seen(vec![(sid("asr"), Down, now)], now).unwrap();
    assert_eq!(r.flipped, [(sid("asr"), Down)]);
    assert_eq!(log_of(&w, Some(&sid("asr")), None)["items"][1], json!({"seq":2,"id":sid("asr"),"seen":"up","at":now}));
    // An older one is still left alone.
    assert_eq!(w.seen(vec![(sid("asr"), Up, now - 1)], now + 5).unwrap(), Reported::default());
}

#[test]
fn only_services_have_reports() {
    let mut w = Who::new();
    let host = format!("host:{DEV}");
    w.put(&host, json!({"device": DEV, "duties": []}).as_object().unwrap().clone(), None, 10).unwrap();
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    let r = w.seen(vec![(host, Up, 20), (sid("nope"), Up, 20), (sid("asr"), Down, 20)], NOW).unwrap();
    assert_eq!(r, Reported { flipped: vec![(sid("asr"), Down)], taken: 1 });
    assert_eq!(w.all()["seen"], json!({ sid("asr"): {"state":"down","at":20} }));
}

#[test]
fn a_log_that_cannot_be_read_refuses_writes() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("who");
    let mut w = opened(&dir);
    w.put(&sid("asr"), svc("asr", "一"), None, 10).unwrap();
    // The log made something that cannot be read as a file.
    fs::remove_file(dir.join(LOG)).unwrap();
    fs::create_dir(dir.join(LOG)).unwrap();
    let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = lines.clone();
    let mut r = Who::new();
    r.open(dir.clone(), &Log::new(move |v| sink.lock().unwrap().push(v.clone())));
    let logged = lines.lock().unwrap().clone();
    assert!(logged.iter().any(|l| l["event"] == "load_failed" && l["file"] == LOG), "{logged:?}");
    // Reads are empty; writes are refused, not started over from version 1.
    assert_eq!((r.all()["entries"].clone(), r.all()["seq"].clone()), (json!({}), json!(0)));
    assert_eq!(r.log(None, None), r#"{"items":[]}"#);
    assert!(matches!(r.put(&sid("asr"), svc("asr", "二"), None, 20), Err(Refused::Io(_))));
    assert!(matches!(r.put(&sid("ocr"), svc("ocr", "二"), Some(0), 20), Err(Refused::Io(_))));
    assert!(matches!(r.delete(&sid("asr"), None, 20), Err(Refused::Io(_))));
    assert!(r.seen(vec![(sid("asr"), Up, 20)], NOW).is_err());
    assert_eq!(r.all()["seq"], 0);
}

#[test]
fn log_since_is_by_at() {
    let mut w = Who::new();
    for i in 0..10u64 {
        w.put(&sid("asr"), svc("asr", &i.to_string()), None, 100 + i * 10).unwrap();
    }
    w.seen(vec![(sid("asr"), Up, 135)], 1000).unwrap();
    let ats = |v: Value| -> Vec<u64> { v["items"].as_array().unwrap().iter().map(|i| i["at"].as_u64().unwrap()).collect() };
    // Newest first by seq; `since` keeps the lines whose at is later, a flip's own time included.
    assert_eq!(ats(log_of(&w, None, Some(160))), [190, 180, 170]);
    assert_eq!(ats(log_of(&w, None, Some(130))), [135, 190, 180, 170, 160, 150, 140]);
    assert_eq!(ats(log_of(&w, Some(&sid("asr")), Some(190))), Vec::<u64>::new());
    assert_eq!(ats(log_of(&w, Some(&sid("ocr")), None)), Vec::<u64>::new());
    assert_eq!(log_of(&w, None, Some(0))["items"].as_array().unwrap().len(), 11);
}
