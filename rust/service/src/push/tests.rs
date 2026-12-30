use super::*;
use rapp_wire::Fp;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

fn peer(fp: u8) -> Peer {
    Peer { addr: "10.0.0.2:1".into(), name: None, id: None, path: "lan", fp: Some(Fp([fp; 32])), guest: false }
}

fn on(ticket: &str, key: &str) -> Op {
    Op::PushReg { on: true, ticket: Some(ticket.into()), key: Some(key.into()), quiet: None, tz: Some(480), muted: vec![] }
}

const OFF: Op = Op::PushReg { on: false, ticket: None, key: None, quiet: None, tz: None, muted: vec![] };

#[test]
fn a_registration_is_checked() {
    let key = rapp_push::new_key();
    let r = reg_of(&on("tk_1-A", &key), "f", None, 9).unwrap().unwrap();
    assert_eq!((r.ticket.as_str(), r.tz, r.at), ("tk_1-A", 480, 9));
    assert_eq!(reg_of(&OFF, "f", None, 9), Ok(None));
    assert_eq!(reg_of(&on("has space", &key), "f", None, 9), Err("bad ticket"));
    assert_eq!(reg_of(&on(&"t".repeat(TICKET_MAX + 1), &key), "f", None, 9), Err("bad ticket"));
    assert_eq!(reg_of(&on("t", "short"), "f", None, 9), Err("bad key"));
    let q = Op::PushReg { on: true, ticket: Some("t".into()), key: Some(key.clone()), quiet: Some((1440, 0)), tz: None, muted: vec![] };
    assert_eq!(reg_of(&q, "f", None, 9), Err("bad quiet"));
    let tz = Op::PushReg { on: true, ticket: Some("t".into()), key: Some(key.clone()), quiet: None, tz: Some(15 * 60), muted: vec![] };
    assert_eq!(reg_of(&tz, "f", None, 9), Err("bad tz"));
    // Registered again: the same collapse id, so the new push still takes the old one's place.
    let again = reg_of(&on("t2", &key), "f", Some(&r), 10).unwrap().unwrap();
    assert_eq!(again.c, r.c);
}

#[tokio::test]
async fn a_phone_registers_and_takes_itself_off_and_nothing_of_it_is_logged() {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let state = &d.svc.state;
    let key = rapp_push::new_key();
    let ticket = "SECRET-ticket_value";
    assert_eq!(request(state, &peer(1), &on(ticket, &key))["ok"], true);
    assert_eq!(request(state, &peer(2), &on("other", &key))["ok"], true);
    let file = Regs::load(&d.dir.path().join("local").join(FILE));
    assert_eq!(file.phones.len(), 2);
    assert_eq!(file.get(&Fp([1; 32]).to_string()).unwrap().ticket, ticket);
    assert_eq!(request(state, &peer(1), &OFF)["ok"], true);
    assert_eq!(regs(state).phones.len(), 1);
    assert!(regs(state).get(&Fp([1; 32]).to_string()).is_none());
    assert_eq!(request(state, &peer(1), &on("bad ticket", &key))["error"], "bad ticket");
    let no_fp = Peer { fp: None, ..peer(1) };
    assert_eq!(request(state, &no_fp, &on(ticket, &key))["error"], "no fingerprint");
    tokio::time::sleep(Duration::from_millis(300)).await;
    for e in std::fs::read_dir(d.dir.path().join("logs")).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        assert!(!text.contains(ticket) && !text.contains(&key), "{}", e.path().display());
    }
}

#[test]
fn the_gateway_gets_the_ticket_the_count_the_sealed_card_and_the_collapse_id_only() {
    let key = rapp_push::new_key();
    let reg = reg_of(&on("tk", &key), "f", None, 1).unwrap().unwrap();
    let first = rapp_push::Need { term: "t-9".into(), seq: 3 };
    let due = Due { fp: "f".into(), n: 2, first: first.clone(), needs: vec![first] };
    let b = body(&reg, &due, "123456789").unwrap();
    let mut keys: Vec<&str> = b.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["c", "n", "r", "ticket"]);
    assert_eq!((&b["ticket"], &b["n"], &b["c"]), (&json!("tk"), &json!(2), &json!(reg.c)));
    let r = b["r"].as_str().unwrap();
    assert!(!r.contains("t-9") && !r.contains("123456789"));
    let opened = rapp_push::open(&rapp_push::key_of(&key).unwrap(), r).unwrap();
    assert_eq!((opened.device.as_str(), opened.term.as_str(), opened.seq), ("123456789", "t-9", 3));
}

#[test]
fn sec_body_has_only_count_and_kind() {
    let key = rapp_push::new_key();
    let reg = reg_of(&on("tk", &key), "f", None, 1).unwrap().unwrap();
    let b = sec_body(&reg, 2);
    let mut keys: Vec<&str> = b.as_object().unwrap().keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["c", "k", "n", "ticket"]);
    assert_eq!((&b["ticket"], &b["n"], &b["k"]), (&json!("tk"), &json!(2), &json!("sec")));
    assert_eq!(b["c"], json!(format!("{}-sec", reg.c)));
    // At most what the gateway takes.
    assert_eq!(sec_body(&reg, 500)["n"], json!(99));
}

#[tokio::test]
async fn a_sec_push_goes_to_each_phone_out_of_its_quiet_hours_and_a_gone_one_is_forgotten() {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let state = &d.svc.state;
    let key = rapp_push::new_key();
    assert_eq!(request(state, &peer(1), &on("tk1", &key))["ok"], true);
    assert_eq!(request(state, &peer(2), &on("tk2", &key))["ok"], true);
    // The third sleeps all day (UTC+8, quiet from 00:00 to 23:59).
    let q = Op::PushReg { on: true, ticket: Some("tk3".into()), key: Some(key.clone()), quiet: Some((0, 1439)), tz: Some(480), muted: vec![] };
    assert_eq!(request(state, &peer(3), &q)["ok"], true);
    let world = Fake::new(12 * 3600);
    world.answers.lock().unwrap().extend([Sent::Ok, Sent::Gone]);
    send_sec_with(state, 3, &world).await;
    let sent = world.sent.lock().unwrap().clone();
    let tickets: Vec<&str> = sent.iter().map(|b| b["ticket"].as_str().unwrap()).collect();
    assert_eq!(tickets, ["tk1", "tk2"]);
    assert!(sent.iter().all(|b| b["k"] == "sec" && b["n"] == 3 && b.get("r").is_none()));
    assert!(regs(state).get(&Fp([2; 32]).to_string()).is_none(), "gone");
    assert_eq!(regs(state).phones.len(), 2);
    // Nothing to tell: nothing sent.
    send_sec_with(state, 0, &world).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 2);
}

#[test]
fn gateway_answers() {
    assert_eq!(sent_of(200, r#"{"ok":true}"#), Sent::Ok);
    assert_eq!(sent_of(200, r#"{"gone":true}"#), Sent::Gone);
    assert_eq!(sent_of(503, r#"{"error":"push_not_set_up"}"#), Sent::Failed("push_not_set_up".into()));
    assert_eq!(sent_of(429, r#"{"error":"busy"}"#), Sent::Failed("busy".into()));
    assert_eq!(sent_of(502, "<html>"), Sent::Failed("http 502".into()));
    // Whatever else comes back is not written to the log as it is.
    assert_eq!(sent_of(400, r#"{"error":"a b c"}"#), Sent::Failed("http 400".into()));
}

struct Fake {
    now: AtomicU64,
    sent: Mutex<Vec<Value>>,
    calls: AtomicUsize,
    /// What the gateway answers, in turn; then Ok.
    answers: Mutex<VecDeque<Sent>>,
}

impl Fake {
    fn new(now: u64) -> Fake {
        Fake { now: AtomicU64::new(now), sent: Mutex::new(vec![]), calls: AtomicUsize::new(0), answers: Mutex::new(VecDeque::new()) }
    }
}

impl World for Fake {
    fn now(&self) -> u64 {
        self.now.load(Ordering::SeqCst)
    }
    async fn busy(&self) -> bool {
        false
    }
    async fn send(&self, body: Value) -> Sent {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.sent.lock().unwrap().push(body);
        self.answers.lock().unwrap().pop_front().unwrap_or(Sent::Ok)
    }
}

fn blocked() -> Value {
    json!({"terms": [{"id": "t-1", "dead": false, "ps": {"state": "blocked", "seq": 1, "since": 1}}]})
}

#[tokio::test]
async fn with_no_phone_registered_the_gateway_is_never_reached() {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let world = Fake::new(100);
    let (tx, rx) = mpsc::channel(4);
    tx.send(blocked()).await.unwrap();
    world.now.store(1000, Ordering::SeqCst);
    // No registration: it stops at its first look.
    tokio::time::timeout(Duration::from_secs(10), drive(&d.svc.state, rx, &world)).await.unwrap();
    assert_eq!(world.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test(start_paused = true)]
async fn a_need_that_waits_is_pushed_once_and_a_gone_phone_is_forgotten() {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let state = d.svc.state.clone();
    let key = rapp_push::new_key();
    assert_eq!(request(&state, &peer(1), &on("tk", &key))["ok"], true);
    let world = Arc::new(Fake::new(100));
    let (tx, rx) = mpsc::channel(4);
    let run = {
        let (state, world) = (state.clone(), world.clone());
        tokio::spawn(async move { drive(&state, rx, &*world).await })
    };
    tx.send(blocked()).await.unwrap();
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 0, "not before 30 s");
    world.now.store(100 + rapp_push::DELAY, Ordering::SeqCst);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 1);
    assert_eq!(world.sent.lock().unwrap()[0]["n"], 1);
    world.now.store(1000, Ordering::SeqCst);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 1, "once");
    // A new question, and the gateway says the phone is gone.
    world.answers.lock().unwrap().push_back(Sent::Gone);
    tx.send(json!({"terms": [{"id": "t-1", "dead": false, "ps": {"state": "blocked", "seq": 2}}]})).await.unwrap();
    tokio::time::sleep(TICK).await;
    world.now.store(1000 + rapp_push::DELAY, Ordering::SeqCst);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 2);
    assert!(regs(&state).phones.is_empty());
    // With no phone left the loop ends.
    tokio::time::timeout(Duration::from_secs(60), run).await.unwrap().unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_phone_that_watches_gets_no_push() {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let state = d.svc.state.clone();
    assert_eq!(request(&state, &peer(1), &on("tk", &rapp_push::new_key()))["ok"], true);
    let watch = watching(&state, &peer(1));
    let world = Arc::new(Fake::new(100));
    let (tx, rx) = mpsc::channel(4);
    let _run = {
        let (state, world) = (state.clone(), world.clone());
        tokio::spawn(async move { drive(&state, rx, &*world).await })
    };
    tx.send(blocked()).await.unwrap();
    tokio::time::sleep(TICK).await;
    world.now.store(500, Ordering::SeqCst);
    tokio::time::sleep(TICK * 2).await;
    drop(watch);
    world.now.store(900, Ordering::SeqCst);
    tokio::time::sleep(TICK * 2).await;
    assert_eq!(world.calls.load(Ordering::SeqCst), 0);
}

/// A registered phone, a need since 100, and the loop running on `world`.
async fn failing(world: &Arc<Fake>) -> (crate::term_cmd::tests::Dev, mpsc::Sender<Value>, tokio::task::JoinHandle<()>) {
    let d = crate::term_cmd::tests::dev(|_| None).await;
    let state = d.svc.state.clone();
    assert_eq!(request(&state, &peer(1), &on("tk", &rapp_push::new_key()))["ok"], true);
    let (tx, rx) = mpsc::channel(4);
    let run = {
        let world = world.clone();
        tokio::spawn(async move { drive(&state, rx, &*world).await })
    };
    tx.send(blocked()).await.unwrap();
    tokio::time::sleep(TICK).await;
    (d, tx, run)
}

fn calls_at(world: &Fake, now: u64) -> impl std::future::Future<Output = usize> + '_ {
    world.now.store(now, Ordering::SeqCst);
    async move {
        tokio::time::sleep(TICK * 2).await;
        world.calls.load(Ordering::SeqCst)
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_push_is_tried_again_after_1_5_and_15_minutes_then_given_up() {
    let world = Arc::new(Fake::new(100));
    world.answers.lock().unwrap().extend((0..4).map(|_| Sent::Failed("http 502".into())));
    let (_d, _tx, _run) = failing(&world).await;
    let t0 = 100 + rapp_push::DELAY;
    assert_eq!(calls_at(&world, t0).await, 1);
    assert_eq!(calls_at(&world, t0 + 59).await, 1);
    assert_eq!(calls_at(&world, t0 + 60).await, 2, "1 minute");
    assert_eq!(calls_at(&world, t0 + 60 + 299).await, 2);
    assert_eq!(calls_at(&world, t0 + 60 + 300).await, 3, "5 minutes");
    assert_eq!(calls_at(&world, t0 + 360 + 899).await, 3);
    assert_eq!(calls_at(&world, t0 + 360 + 900).await, 4, "15 minutes");
    // The third retry failed too: given up.
    assert_eq!(calls_at(&world, t0 + 100_000).await, 4);
    assert!(world.sent.lock().unwrap().iter().all(|b| b["n"] == 1));
}

#[tokio::test(start_paused = true)]
async fn a_retry_that_goes_through_is_the_last() {
    let world = Arc::new(Fake::new(100));
    world.answers.lock().unwrap().push_back(Sent::Failed("curl 6".into()));
    let (_d, _tx, _run) = failing(&world).await;
    let t0 = 100 + rapp_push::DELAY;
    assert_eq!(calls_at(&world, t0).await, 1);
    assert_eq!(calls_at(&world, t0 + 60).await, 2);
    assert_eq!(calls_at(&world, t0 + 10_000).await, 2, "sent: never again");
}

#[tokio::test(start_paused = true)]
async fn no_retry_once_it_was_answered() {
    let world = Arc::new(Fake::new(100));
    world.answers.lock().unwrap().push_back(Sent::Failed("http 503".into()));
    let (_d, tx, _run) = failing(&world).await;
    let t0 = 100 + rapp_push::DELAY;
    assert_eq!(calls_at(&world, t0).await, 1);
    tx.send(json!({"terms": [{"id": "t-1", "dead": false, "ps": {"state": "idle", "seq": 1}}]})).await.unwrap();
    // The answer is taken before the retry is due (a list and a due retry in the same tick may still push once more).
    assert_eq!(calls_at(&world, t0 + 1).await, 1);
    assert_eq!(calls_at(&world, t0 + 60).await, 1);
    assert_eq!(calls_at(&world, t0 + 10_000).await, 1);
}
