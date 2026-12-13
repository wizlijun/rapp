//! The pusher, the puller and the IPC replies of `gather`, against a real center service on 127.0.0.1 (or a fake
//! one where an old service is needed).

use super::store::{Store, PENDING, REFUSED};
use super::*;
use crate::outbox::send::fake::Fake;
use crate::outbox::DialErr;
use rapp_net::log::Log;
use serde_json::{json, Map, Value};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

/// A card as the command sends it: no `id`, no `by.device`.
fn card(title: &str) -> Value {
    json!({"v": 1, "at": 1797150000, "scope": "rapp", "layer": "project", "kind": "item", "title": title})
}

fn cx() -> Ctx<'static> {
    Ctx { device: "250068177", session: None, ref_session: None, who: Who::Person, name: "mac" }
}

fn ids(recs: &[Value]) -> Vec<String> {
    recs.iter().map(|r| r["id"].as_str().unwrap().to_string()).collect()
}

/// Reaches whatever address is set, or nothing.
#[derive(Clone, Default)]
struct To(Arc<Mutex<Option<SocketAddr>>>);

impl To {
    fn at(addr: SocketAddr) -> To {
        To(Arc::new(Mutex::new(Some(addr))))
    }
}

impl Dial for To {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let addr = *self.0.lock().unwrap();
        let Some(addr) = addr else { return Err(DialErr::Down("refused")) };
        match TcpStream::connect(addr).await {
            Ok(tcp) => Ok(Box::new(tcp)),
            Err(_) => Err(DialErr::Down("refused")),
        }
    }
}

/// Reaches a fake service.
struct ToFake(Arc<Fake>);

impl Dial for ToFake {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        Ok(self.0.pipe())
    }
}

/// Reaches the fake while there is one, then the address: an old center service upgraded in place.
#[derive(Clone)]
struct Swap {
    old: Arc<Mutex<Option<Arc<Fake>>>>,
    /// How many times the fake was dialled.
    old_dials: Arc<std::sync::atomic::AtomicUsize>,
    to: To,
}

impl Dial for Swap {
    async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
        let old = self.old.lock().unwrap().clone();
        match old {
            Some(f) => {
                self.old_dials.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                Ok(f.pipe())
            }
            None => self.to.dial().await,
        }
    }
}

/// A center service in memory, on a port of its own; aborting the handle stops it.
async fn center() -> (SocketAddr, tokio::task::JoinHandle<anyhow::Result<()>>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let quiet = rapp_center::Log::new(|_| {});
    (addr, tokio::spawn(rapp_center::serve_with_log(rapp_center::Config::default(), l, quiet)))
}

async fn conn(addr: SocketAddr) -> Conn {
    connect(To::at(addr).dial().await.unwrap()).await.unwrap()
}

/// Everything the center service has, flat, by `seq`.
async fn all_at(addr: SocketAddr) -> Vec<Value> {
    let (status, body) = conn(addr).await.get("/gather/v1/since?limit=5000", 64 << 20).await.unwrap();
    assert_eq!(status, 200);
    let v: Value = serde_json::from_slice(&body).unwrap();
    v["records"].as_array().unwrap().clone()
}

/// What `gather_add` held, ready to send: the records of `recs` with `cx()` filled in.
fn added(g: &Gather, recs: &[Value], has_dest: bool) -> Value {
    let r = g.add(recs, &cx(), 1797150000, has_dest);
    assert_eq!(r["ok"], true, "{r}");
    r
}

#[test]
fn fill_adds_device_id_session_who_name() {
    let rec = card("做完了").as_object().unwrap().clone();
    let cx = Ctx { device: "250068177", session: Some("term:pty:a"), ref_session: None, who: Who::Host, name: "boss" };
    let got = fill(rec, &cx, 5);
    assert_eq!(got["by"], json!({"device": "250068177", "who": "host", "name": "boss"}));
    assert_eq!(got["ref"], json!({"session": "250068177/term:pty:a"}));
    let id = got["id"].as_str().unwrap();
    let (head, hex) = id.rsplit_once('-').unwrap();
    assert_eq!(head, "250068177-1797150000");
    assert!(hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()), "{id}");
    assert!(rapp_gather::check(&got).is_ok());
    // What the record has is kept.
    let mine = json!({"id": "x1", "at": 1, "scope": "free", "layer": "personal", "kind": "note", "title": "t",
        "by": {"device": "111111111", "who": "program", "name": "bot"}, "ref": {"session": "111111111/term:pty:z", "url": "https://x"}});
    let got = fill(mine.as_object().unwrap().clone(), &cx, 5);
    assert_eq!(Value::Object(got), mine);
    // Without `at`, the `id` takes now; a link gets no `ref`; no session, no `ref`.
    let link = json!({"scope": "rapp", "layer": "project", "link": {"from": "a", "to": "b", "rel": "depends"}});
    let got = fill(link.as_object().unwrap().clone(), &cx, 5);
    assert!(got["id"].as_str().unwrap().starts_with("250068177-5-"));
    assert!(got.get("ref").is_none());
    let got = fill(card("t").as_object().unwrap().clone(), &Ctx { session: None, ..cx }, 5);
    assert!(got.get("ref").is_none());
}

#[test]
fn ref_session_forms() {
    let none = |_: &str| None;
    assert_eq!(ref_session("term:pty:7", "250068177", none), Ok("250068177/term:pty:7".into()));
    let mac_b = |d: &str| (d == "mac-b").then(|| "462920235".to_string());
    assert_eq!(ref_session("mac-b/term:pty:7", "250068177", mac_b), Ok("462920235/term:pty:7".into()));
    assert_eq!(ref_session("nope/term:pty:7", "250068177", mac_b), Err("不认识设备 nope".into()));
    assert_eq!(ref_session("mac-b/", "250068177", mac_b), Err("--session 要写成 <设备>/<终端>".into()));
    assert_eq!(ref_session("/term:pty:7", "250068177", mac_b), Err("--session 要写成 <设备>/<终端>".into()));
}

/// A key typed in lower case is the stored one, in capitals, so the card finds its terminal; an old hex key stays as it is.
#[test]
fn ref_session_stores_the_key_as_the_terminal_list_does() {
    let none = |_: &str| None;
    assert_eq!(ref_session("term:pty:1796734500t0a", "250068177", none), Ok("250068177/term:pty:1796734500T0A".into()));
    let mac_b = |d: &str| (d == "mac-b").then(|| "462920235".to_string());
    assert_eq!(ref_session("mac-b/term:pty:1796734500t0a", "250068177", mac_b), Ok("462920235/term:pty:1796734500T0A".into()));
    assert_eq!(ref_session("term:pty:0123456789abcdef", "250068177", none), Ok("250068177/term:pty:0123456789abcdef".into()));
}

/// Ids made here never repeat one another, nor one held before: the center service keeps one record per `id`, so a repeat
/// would silently replace a card. 20000 of the same second over 24 random bits would all but surely repeat by chance.
#[test]
fn new_ids_never_repeat() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let recs: Vec<Value> = (0..10_000).map(|i| card(&i.to_string())).collect();
    let mut all: Vec<Value> = Vec::new();
    for _ in 0..2 {
        all.extend(added(&g, &recs, true)["ids"].as_array().unwrap().iter().cloned());
    }
    let distinct: std::collections::HashSet<&str> = all.iter().map(|id| id.as_str().unwrap()).collect();
    assert_eq!((all.len(), distinct.len()), (20_000, 20_000));
}

#[test]
fn fill_uses_given_session_over_own_terminal() {
    let cx = Ctx { device: "250068177", session: Some("term:pty:a"), ref_session: Some("462920235/term:pty:7"), who: Who::Host, name: "boss" };
    let got = fill(card("t").as_object().unwrap().clone(), &cx, 5);
    assert_eq!(got["ref"], json!({"session": "462920235/term:pty:7"}));
    assert_eq!(got["by"], json!({"device": "250068177", "who": "host", "name": "boss"}));
    // Given without a terminal of its own, it is still the one.
    let got = fill(card("t").as_object().unwrap().clone(), &Ctx { session: None, ..cx }, 5);
    assert_eq!(got["ref"], json!({"session": "462920235/term:pty:7"}));
    // A record's own `ref.session` is kept; a link gets no `ref`.
    let mine = json!({"v": 1, "at": 1, "scope": "rapp", "layer": "project", "kind": "item", "title": "t", "ref": {"session": "111111111/term:pty:z"}});
    let got = fill(mine.as_object().unwrap().clone(), &cx, 5);
    assert_eq!(got["ref"], json!({"session": "111111111/term:pty:z"}));
    let link = json!({"scope": "rapp", "layer": "project", "link": {"from": "a", "to": "b", "rel": "depends"}});
    assert!(fill(link.as_object().unwrap().clone(), &cx, 5).get("ref").is_none());
}

/// `gather_add` with `for_session`: a device it does not know holds nothing; one it knows (by name) is the session's.
#[tokio::test]
async fn unknown_session_device_holds_nothing() {
    use crate::term_cmd::tests::{dev, OTHER};
    let d = dev(|_| Some(json!({"terms": []}))).await;
    let r = add_ipc(&d.svc.state, &json!({"cmd": "gather_add", "records": [card("a")], "for_session": "nope/term:pty:7"})).await;
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["error"].as_str().unwrap().contains("不认识设备"), "{r}");
    let gather = d.dir.path().join("local").join("gather");
    assert!(Store::open(gather.clone()).pending().is_empty());
    let r = add_ipc(&d.svc.state, &json!({"cmd": "gather_add", "records": [card("b")], "for_session": "Mac-B/term:pty:7"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let held = Store::open(gather).pending();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0]["ref"], json!({"session": format!("{OTHER}/term:pty:7")}));
}

#[test]
fn who_default() {
    let rows = vec![
        json!({"id": "term:pty:boss", "name": "boss", "host_agent": true}),
        json!({"id": "term:pty:crew", "name": "crew", "by": {"dev": "250068177", "term": "term:pty:boss", "name": "boss"}}),
        json!({"id": "term:pty:me", "name": "me", "by": {"dev": "250068177", "term": "term:pty:me2", "name": "me2"}}),
        json!({"id": "term:pty:me2", "name": "me2"}),
    ];
    assert_eq!(who(None, &rows, Some("term:pty:boss")), Who::Host);
    assert_eq!(who(None, &rows, Some("term:pty:crew")), Who::Host);
    assert_eq!(who(None, &rows, Some("term:pty:me")), Who::Person);
    assert_eq!(who(None, &rows, Some("term:pty:gone")), Who::Person);
    assert_eq!(who(None, &rows, None), Who::Person);
    assert_eq!(who(Some(Who::Program), &rows, Some("term:pty:boss")), Who::Program);
    assert_eq!(who(Some(Who::Host), &[], None), Who::Host);
}

#[test]
fn add_holds_before_reply() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let r = added(&g, &[card("a"), card("b")], false);
    assert_eq!((&r["sink"], &r["why"]), (&json!(false), &json!("no_center")), "{r}");
    let held = Store::open(d.path().join("gather")).pending();
    let held: Vec<Value> = held.into_iter().map(Value::Object).collect();
    assert_eq!(json!(ids(&held)), r["ids"]);
    assert_eq!(held[0]["by"], json!({"device": "250068177", "who": "person", "name": "mac"}));
    // With a center service known, it is queued.
    let r = added(&g, &[card("c")], true);
    assert_eq!((&r["sink"], &r["why"]), (&json!(true), &json!("queued")), "{r}");
}

#[test]
fn bad_record_is_refused_and_not_held() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let r = g.add(&[card("好"), card(&"字".repeat(81))], &cx(), 1, true);
    assert_eq!(r, json!({"ok": false, "error": "第 2 条：title 超过 80 个字"}));
    let r = g.add(&[json!("x")], &cx(), 1, true);
    assert_eq!(r["ok"], false);
    assert!(Store::open(d.path().join("gather")).pending().is_empty());
    assert!(!d.path().join("gather").join(PENDING).exists() || std::fs::read(d.path().join("gather").join(PENDING)).unwrap().is_empty());
}

#[tokio::test]
async fn offline_ten_then_all_arrive_once() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let to = To::default();
    let (tell, changes) = tokio::sync::watch::channel(0u64);
    let dest = || to.0.lock().unwrap().map(|_| to.clone());
    let log = Log::none();
    let drive = async {
        for i in 0..10 {
            let r = added(&g, &[card(&format!("离线 {i}"))], dest().is_some());
            assert_eq!(r["why"], "no_center");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(g.status(), Status::NoCenter);
        let (addr, _svc) = center().await;
        *to.0.lock().unwrap() = Some(addr);
        tell.send_modify(|n| *n += 1);
        let wait = async {
            while !g.with(|s| s.pending().is_empty()) {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(10), wait).await.expect("never sent");
        let all = all_at(addr).await;
        let mut got = ids(&all);
        got.sort();
        got.dedup();
        assert_eq!((all.len(), got.len()), (10, 10));
        assert_eq!(g.status(), Status::Ok);
        // Pulled once after the push: `ls` without the service still lists them.
        *to.0.lock().unwrap() = None;
        let r = g.ls::<To>(None, None).await;
        assert_eq!(r["records"].as_array().unwrap().len(), 10, "{r}");
        assert_eq!((&r["from"], &r["why"], &r["pending"]), (&json!("local"), &json!("no_center"), &json!([])));
    };
    tokio::select! {
        () = run(&g, changes, dest, &log) => panic!("run ended"),
        () = drive => {}
    }
}

#[tokio::test]
async fn resend_after_lost_reply_is_one_record() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let (addr, _svc) = center().await;
    added(&g, &[card("a"), card("b"), card("c")], true);
    // It reached the service, but the 200 was lost: still pending, so it goes again.
    let held: Vec<Value> = g.with(|s| s.pending()).into_iter().map(Value::Object).collect();
    let (status, _) = conn(addr).await.post_json("/gather/v1/add", &json!({"records": held})).await.unwrap();
    assert_eq!(status, 200);
    assert_eq!(round(&g, &To::at(addr), &Log::none()).await, Ok(Round::Done));
    let all = all_at(addr).await;
    assert_eq!(ids(&all), ids(&held));
    assert_eq!(all.last().unwrap()["seq"], 6, "the second sending replaced the first");
    assert!(g.with(|s| s.pending().is_empty()));
}

#[test]
fn batches_keep_to_the_limits() {
    let small: Vec<Map<String, Value>> = (0..2500).map(|i| fill(card(&i.to_string()).as_object().unwrap().clone(), &cx(), 1)).collect();
    assert_eq!(first_batch(&small), rapp_gather::MAX_RECORDS);
    assert_eq!(first_batch(&small[2000..]), 500);
    assert_eq!(first_batch(&[]), 0);
    let big: Vec<Map<String, Value>> = (0..2000)
        .map(|i| {
            let mut r = card(&i.to_string());
            r["fields"] = json!({"x-blob": "b".repeat(3000)});
            fill(r.as_object().unwrap().clone(), &cx(), 1)
        })
        .collect();
    let n = first_batch(&big);
    let body = |n: usize| json!({"records": &big[..n]}).to_string().len();
    assert!(n < 2000 && body(n) <= rapp_gather::MAX_ADD_BODY && body(n + 1) > rapp_gather::MAX_ADD_BODY, "{n}");
    // One record over the limit still goes alone (and the service refuses it).
    let mut huge = big[0].clone();
    huge.insert("fields".into(), json!({"x-blob": "b".repeat(rapp_gather::MAX_ADD_BODY)}));
    assert_eq!(first_batch(&[huge, big[1].clone()]), 1);
}

#[tokio::test]
async fn pending_goes_in_batches() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let (addr, _svc) = center().await;
    let recs: Vec<Value> = (0..2500).map(|i| card(&format!("第 {i} 件"))).collect();
    added(&g, &recs, true);
    assert_eq!(round(&g, &To::at(addr), &Log::none()).await, Ok(Round::Done));
    // The service takes at most 2000 at once: all 2500 there means more than one `add`.
    assert_eq!(all_at(addr).await.len(), 2500);
    assert!(g.with(|s| s.pending().is_empty()));
    assert!(!d.path().join("gather").join(REFUSED).exists());
}

#[tokio::test]
async fn old_center_is_too_old() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    added(&g, &[card("a")], true);
    let old = Fake::new("rapp-state");
    let dial = ToFake(old.clone());
    assert_eq!(round(&g, &dial, &Log::none()).await, Ok(Round::TooOld));
    assert_eq!(g.status(), Status::TooOld);
    assert_eq!(g.with(|s| s.pending().len()), 1);
    assert!(old.got.lock().unwrap().is_empty(), "nothing was posted");
    let r = added(&g, &[card("b")], true);
    assert_eq!((&r["sink"], &r["why"]), (&json!(false), &json!("too_old")), "{r}");
    let r = g.ls(Some(&dial), None).await;
    assert_eq!((&r["from"], &r["why"]), (&json!("local"), &json!("too_old")), "{r}");
    assert_eq!(r["records"].as_array().unwrap().len(), 2);
    assert_eq!(r["pending"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn refused_batch_moves_aside() {
    let d = tempfile::tempdir().unwrap();
    let logs = tempfile::tempdir().unwrap();
    let log = Log::file(logs.path(), "service.log");
    let g = Gather::new(d.path().join("gather"));
    let (addr, _svc) = center().await;
    // An older command held a bad record: its batch of 2000 is refused, the 3 after it go.
    let mut bad = fill(card(&"字".repeat(81)).as_object().unwrap().clone(), &cx(), 1);
    bad.insert("title".into(), json!(format!("SECRET{}", "字".repeat(81))));
    let mut first = vec![bad];
    first.extend((1..2000).map(|i| fill(card(&i.to_string()).as_object().unwrap().clone(), &cx(), 1)));
    g.with(|s| s.hold(first)).unwrap();
    added(&g, &[card("x"), card("y"), card("z")], true);
    assert_eq!(round(&g, &To::at(addr), &log).await, Ok(Round::Done));
    let all = all_at(addr).await;
    assert_eq!(all.iter().map(|r| r["title"].as_str().unwrap()).collect::<Vec<_>>(), ["x", "y", "z"]);
    assert!(g.with(|s| s.pending().is_empty()));
    let refused = std::fs::read_to_string(d.path().join("gather").join(REFUSED)).unwrap();
    assert_eq!(refused.lines().count(), 2000);
    log.flush();
    let text = std::fs::read_to_string(logs.path().join("service.log")).unwrap();
    let lines: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).filter(|l: &Value| l["ev"] == "gather_refused").collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert_eq!((&lines[0]["n"], &lines[0]["status"]), (&json!(2000), &json!(400)));
    assert!(!text.contains("SECRET"), "{text}");
}

#[tokio::test]
async fn ls_pulls_then_falls_back() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let (addr, svc) = center().await;
    let theirs = json!({"id": "other-1", "at": 1, "scope": "rapp", "layer": "project", "kind": "item", "title": "别的设备",
        "by": {"device": "111111111", "who": "host"}});
    let (status, _) = conn(addr).await.post_json("/gather/v1/add", &json!({"records": [theirs]})).await.unwrap();
    assert_eq!(status, 200);
    let mine = added(&g, &[card("本机的"), json!({"at": 2, "scope": "free", "layer": "personal", "kind": "note", "title": "自由"})], true);
    let dial = To::at(addr);
    let r = g.ls(Some(&dial), Some("rapp")).await;
    assert_eq!((&r["ok"], &r["from"], r.get("why")), (&json!(true), &json!("center"), None), "{r}");
    let titles: Vec<&str> = r["records"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["别的设备", "本机的"]);
    assert_eq!(r["pending"], json!([mine["ids"][0]]), "not sent yet, and of this scope only");
    let synced = r["synced_at"].as_u64().expect("synced");
    svc.abort();
    let _ = svc.await;
    let r = g.ls(Some(&dial), Some("rapp")).await;
    assert_eq!((&r["from"], &r["why"], &r["synced_at"]), (&json!("local"), &json!("offline"), &json!(synced)), "{r}");
    assert_eq!(r["records"].as_array().unwrap().len(), 2);
}

/// Another center service (another `store`) whose `seq` is lower than the cache's: pulled from 0, never mixed.
#[tokio::test]
async fn a_new_center_is_pulled_from_the_start() {
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let (a, _sa) = center().await;
    added(&g, &[card("a1"), card("a2"), card("a3")], true);
    assert_eq!(round(&g, &To::at(a), &Log::none()).await, Ok(Round::Done));
    assert_eq!(g.with(|s| s.cursor().1), 3);
    let (b, _sb) = center().await;
    let one = json!({"id": "b-1", "at": 1, "scope": "rapp", "layer": "project", "kind": "item", "title": "b1", "by": {"device": "111111111", "who": "host"}});
    conn(b).await.post_json("/gather/v1/add", &json!({"records": [one]})).await.unwrap();
    let r = g.ls(Some(&To::at(b)), None).await;
    let titles: Vec<&str> = r["records"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["b1"], "{r}");
    assert_eq!(g.with(|s| s.cursor().1), 1);
}


/// Waits until `f`; ten seconds and the test fails, saying `what`.
async fn until(what: &str, f: impl Fn() -> bool) {
    let wait = async {
        while !f() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), wait).await.expect(what);
}

/// Only 400 and 413 set a batch aside (plan P8); any other 4xx (a 404 from a route not there yet, a 429) is tried again
/// later, like a 5xx.
#[tokio::test]
async fn only_400_and_413_are_refused() {
    for (status, refused) in [(404, false), (429, false), (413, true), (400, true)] {
        let d = tempfile::tempdir().unwrap();
        let g = Gather::new(d.path().join("gather"));
        added(&g, &[card("a")], true);
        let f = Fake::new("rapp-state");
        {
            let mut r = f.rules.lock().unwrap();
            r.routes = json!({"routes": [{"name": "gather"}]});
            r.statuses.push_back(status);
        }
        let got = round(&g, &ToFake(f.clone()), &Log::none()).await;
        assert_eq!(f.got.lock().unwrap().len(), 1, "{status}: one add");
        let left = g.with(|s| s.pending().len());
        let aside = std::fs::read_to_string(d.path().join("gather").join(REFUSED)).unwrap_or_default();
        if refused {
            assert_eq!((got, left, aside.lines().count()), (Ok(Round::Done), 0, 1), "{status}");
        } else {
            assert_eq!((got, left, aside.lines().count()), (Err("status"), 1, 0), "{status}");
        }
    }
}

/// A center service found too old and then upgraded: `gather_ls` sees it at once, and what is held goes without
/// waiting out `OLD_AGAIN`.
#[tokio::test]
async fn an_upgraded_center_is_used_at_once() {
    use std::sync::atomic::Ordering;
    let d = tempfile::tempdir().unwrap();
    let g = Gather::new(d.path().join("gather"));
    let (addr, _svc) = center().await;
    let swap = Swap { old: Arc::new(Mutex::new(Some(Fake::new("rapp-state")))), old_dials: Default::default(), to: To::at(addr) };
    let (_tell, changes) = tokio::sync::watch::channel(0u64);
    let dest = || Some(swap.clone());
    let log = Log::none();
    let drive = async {
        until("never too old", || g.status() == Status::TooOld).await;
        let r = added(&g, &[card("升级前")], true);
        assert_eq!((&r["sink"], &r["why"]), (&json!(false), &json!("too_old")), "{r}");
        // The add woke the sender: it looks at the old one again (and finds it still old) before the upgrade.
        until("never looked again", || swap.old_dials.load(Ordering::SeqCst) >= 2).await;
        *swap.old.lock().unwrap() = None;
        let r = g.ls(Some(&swap), None).await;
        assert_eq!((&r["from"], r.get("why")), (&json!("center"), None), "{r}");
        assert_eq!(g.status(), Status::Ok);
        until("never sent", || g.with(|s| s.pending().is_empty())).await;
        let all = all_at(addr).await;
        assert_eq!(all.iter().map(|r| r["title"].as_str().unwrap()).collect::<Vec<_>>(), ["升级前"]);
    };
    tokio::select! {
        () = run(&g, changes, dest, &log) => panic!("run ended"),
        () = drive => {}
    }
}
