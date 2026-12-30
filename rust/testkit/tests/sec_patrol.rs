//! The security check, phase 2, end to end (spec 2026-12-28-rapp-security-patrol-design §10, plan 2026-12-30 Task 14):
//! a check that is on runs by itself every round (`RAPP_SEC_TICK` seconds here), says a new device on the relay is 高
//! within a round, and tells the center service only how many there are; of two computers that are on, one sums up,
//! and the other takes over when it stops; a wrong password on one computer shows on the one that sums up; turning it
//! on is the owner's.
//!
//! Not here: an old relay (`bad request` to `audit_digest`) needs a relay of before phase 1, which the testkit does not
//! have; `sec::tests::old_relay_says_not_upgraded` and `sec::engine::tests::old_relay_still_runs` cover it.

mod common;

use common::*;
use rapp_conn::relay::RelayConn;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;

/// A round, in seconds: the lease runs out after three.
const TICK: &str = "1";
/// How long a finding may take: a round, or, when the relay said `limit` (twice a minute per device), the next minute.
const FIND_WAIT: Duration = Duration::from_secs(75);
const HIGH: &str = "高";

/// One test at a time: the services of a test run in this process, and a run of the check is one at a time in it.
async fn one() -> tokio::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    std::env::set_var("RAPP_SEC_TICK", TICK);
    ONE.get_or_init(|| tokio::sync::Mutex::new(())).lock().await
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

/// `home/service.json` names the device `name`.
fn rename(home: &Path, name: &str) {
    let path = home.join("service.json");
    let mut cfg: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    cfg["name"] = json!(name);
    rapp_net::config::write_json(&path, &cfg).unwrap();
}

/// A computer on `rig` named `name`, serving the center service on `center` (kept on disk) when given, once it is
/// connected there.
async fn computer(rig: &RelayRig, name: &str, center: Option<u16>) -> TestService {
    let s = service_on_relay_with(&rig.addr, &rig.key, Some(vec!["127.0.0.1:1".into()]), |o| {
        rename(&o.home, name);
        if let Some(port) = center {
            let v = json!({"state": {"on": true, "port": port, "store": "disk"}});
            std::fs::write(o.home.join("services.json"), v.to_string()).unwrap();
        }
    })
    .await;
    let mut i = Ipc::open(&s.svc, s.home.path()).await;
    wait_status(&mut i, |v| v["relay"] == "connected").await;
    s
}

/// `a`'s `hosts.json` lists `others` by their names, and `a` has logged in to each of them.
async fn knows(a: &TestService, others: &[(&TestService, &str)]) {
    let hosts: Vec<Value> = others.iter().map(|(o, name)| json!({"id": o.id, "name": name, "lan": [a_addr(&o.svc).to_string()]})).collect();
    std::fs::write(a.home.path().join("hosts.json"), Value::Array(hosts).to_string()).unwrap();
    for (o, _) in others {
        login(o, a.home.path()).await;
    }
}

/// Polls `s` with `cmd` until `done` holds, for at most `within`.
async fn wait_for(s: &TestService, cmd: Value, within: Duration, what: &str, done: impl Fn(&Value) -> bool) -> Value {
    let deadline = tokio::time::Instant::now() + within;
    loop {
        let r = ipc(s, cmd.clone()).await;
        if done(&r) {
            return r;
        }
        assert!(tokio::time::Instant::now() < deadline, "{what}: {r}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Until `s`'s outbox goes to the center service `dest` (`{"local": port}` or `{"id", "port"}`).
async fn wait_center(s: &TestService, dest: Value) {
    wait_for(s, json!({"cmd": "state"}), Duration::from_secs(20), "the center service", |r| r["outbox"]["dest"] == dest).await;
}

/// The finding of `sec_ls` on `s` that `pick` takes, once there is one.
async fn wait_finding(s: &TestService, pick: impl Fn(&Value) -> bool) -> Value {
    let r = wait_for(s, json!({"cmd": "sec_ls"}), FIND_WAIT, "no such finding", |r| {
        r["findings"].as_array().is_some_and(|a| a.iter().any(&pick))
    })
    .await;
    r["findings"].as_array().unwrap().iter().find(|f| pick(f)).unwrap().clone()
}

/// A device that enrolls on `rig` with the family's key, unknown to all, and asks for `to` once (a device enrolls with
/// its first request): its connection, and its fingerprint.
async fn stranger(rig: &RelayRig, to: &str) -> (RelayConn, String) {
    let id = rapp_wire::Identity::generate().unwrap();
    let conn = RelayConn::dial(&b_endpoint(), &rig.addr, &rig.key, &id).await.unwrap();
    let _ = conn.connect_to(to).await;
    (conn, id.fp.to_string())
}

/// `GET path` on `127.0.0.1:port` by hand: the JSON body, or None when nothing answers.
async fn http_get(port: u16, path: &str) -> Option<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let get = async {
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.ok()?;
        let req = format!("GET {path} HTTP/1.1\r\nHost: rapp-state\r\nConnection: close\r\n\r\n");
        tcp.write_all(req.as_bytes()).await.ok()?;
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.ok()?;
        let (_, body) = text.split_once("\r\n\r\n")?;
        serde_json::from_str::<Value>(body.trim()).ok()
    };
    tokio::time::timeout(Duration::from_secs(5), get).await.ok().flatten()
}

/// The whole of the center service's `/v1/queue` on `port`, page by page.
async fn queue_of(port: u16) -> Vec<Value> {
    let mut all: Vec<Value> = vec![];
    loop {
        let path = match all.last() {
            None => "/v1/queue?limit=200".to_string(),
            Some(last) => format!("/v1/queue?limit=200&before={}", last["eid"].as_str().unwrap()),
        };
        let Some(page) = http_get(port, &path).await else { return all };
        all.extend(page["events"].as_array().cloned().unwrap_or_default());
        if page["more"] != true {
            return all;
        }
    }
}

/// The check's emits of findings (not its morning line, `sec-daily`, which comes once a day past 08:30).
fn is_sec_emit(e: &Value) -> bool {
    e["t"] == "emit" && e["src"] == "sec" && e["key"] != "sec-daily"
}

/// The security check's emits in the queue on `port`, once `done` holds of them.
async fn wait_emits(port: u16, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let q: Vec<Value> = queue_of(port).await.into_iter().filter(is_sec_emit).collect();
        if done(&q) {
            return q;
        }
        assert!(tokio::time::Instant::now() < deadline, "the emits: {q:?}");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Whether `s` holds what looks like an IPv4 address, or its first parts (`27.38.x.x`): digits, a dot, digits, a dot.
fn has_ip(s: &str) -> bool {
    let b = s.as_bytes();
    let digits = |from: usize| -> Option<usize> {
        let end = (from..b.len()).find(|&j| !b[j].is_ascii_digit()).unwrap_or(b.len());
        (end > from && end - from <= 3).then_some(end)
    };
    let dot = |at: usize| (b.get(at) == Some(&b'.')).then_some(at + 1);
    (0..b.len()).any(|i| (i == 0 || !b[i - 1].is_ascii_digit()) && digits(i).and_then(dot).and_then(digits).and_then(dot).is_some())
}

/// Every string in `v` that looks like an address.
fn ips_in(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) if has_ip(s) => out.push(s.clone()),
        Value::Array(a) => a.iter().for_each(|x| ips_in(x, out)),
        Value::Object(m) => m.values().for_each(|x| ips_in(x, out)),
        _ => {}
    }
}

/// What a finding names of its device: its ID, fingerprint (and first 8), name and addresses.
fn secrets_of(f: &Value) -> Vec<String> {
    let mut out: Vec<String> = ["id", "fp", "fp8", "name"].iter().filter_map(|k| f["subject"][k].as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect();
    ips_in(f, &mut out);
    out
}

/// The text of every file under `dir`.
fn texts_under(dir: &Path) -> Vec<(std::path::PathBuf, String)> {
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(dir) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(texts_under(&p));
        } else if let Ok(b) = std::fs::read(&p) {
            out.push((p, String::from_utf8_lossy(&b).into_owned()));
        }
    }
    out
}

fn findings_file(s: &TestService) -> String {
    std::fs::read_to_string(s.home.path().join("sec/findings.jsonl")).unwrap_or_default()
}

/// Spec §10 item 6: on, a new device on the relay is 高 within a round; the emit says how many, nothing of it.
#[tokio::test]
async fn new_device_is_high_within_a_tick_and_the_center_has_no_ip() {
    let _one = one().await;
    let rig = RelayRig::start().await;
    let p = free_port();
    let a = computer(&rig, "Brece M4", Some(p)).await;
    wait_center(&a, json!({"local": p})).await;
    let r = ipc(&a, json!({"cmd": "sec_on"})).await;
    assert_eq!((&r["ok"], &r["on"], &r["me"]), (&json!(true), &json!(true), &json!(true)), "{r}");
    let (_stranger, fp) = stranger(&rig, &a.id).await;
    let f = wait_finding(&a, |f| f["subject"]["fp"] == fp.as_str()).await;
    assert_eq!(f["level"], HIGH, "{f}");
    assert!(f["rule"].as_array().unwrap().iter().any(|r| r == "L4"), "{f}");
    assert_eq!(f["state"], "新", "{f}");
    let st = ipc(&a, json!({"cmd": "sec_status"})).await;
    assert_eq!(st["open"]["high"], 1, "{st}");
    assert!(st["last"]["digest"].is_string(), "the relay's part ran: {st}");
    // The center service has one emit of it: the count and the level, nothing that names the device.
    let emits = wait_emits(p, |q| !q.is_empty()).await;
    assert_eq!(emits.len(), 1, "{emits:?}");
    let e = &emits[0];
    assert_eq!((&e["level"], &e["text"]), (&json!("ask"), &json!("安全巡检：有 1 件要你看（高）")), "{e}");
    assert!(e["key"].as_str().is_some_and(|k| k.starts_with("sec-")), "{e}");
    let raw = e.to_string();
    assert!(!has_ip(&raw), "an address in {raw}");
    for s in secrets_of(&f) {
        assert!(!raw.contains(&s), "{s} in {raw}");
    }
    // More rounds bring nothing more (spec §10 item 5).
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(queue_of(p).await.into_iter().filter(is_sec_emit).count(), 1);
}

/// Spec §10 item 7: after a round with a finding, nothing of it is anywhere in the center service (its queue, who,
/// the group chat and the round table are all its files).
#[tokio::test]
async fn findings_never_reach_who_group_or_round_table() {
    let _one = one().await;
    let rig = RelayRig::start().await;
    let p = free_port();
    let a = computer(&rig, "Brece M4", Some(p)).await;
    let b = computer(&rig, "PodcastMan", None).await;
    knows(&a, &[(&b, "PodcastMan")]).await;
    knows(&b, &[(&a, "Brece M4")]).await;
    wait_center(&a, json!({"local": p})).await;
    wait_center(&b, json!({"id": a.id, "port": p})).await;
    assert_eq!(ipc(&a, json!({"cmd": "sec_on"})).await["ok"], true);
    let (_stranger, fp) = stranger(&rig, &a.id).await;
    let f = wait_finding(&a, |f| f["subject"]["fp"] == fp.as_str() && f["level"] == HIGH).await;
    let secrets = secrets_of(&f);
    assert!(secrets.len() >= 3, "the finding names its device: {f}");
    // A run that asks every computer too, so B's part is in.
    let r = wait_for(&a, json!({"cmd": "sec_scan"}), Duration::from_secs(30), "sec_scan", |r| r["error"] != "busy").await;
    assert_eq!(r["ok"], true, "{r}");
    // Kept on disk: wait for the emit to be saved there.
    let dir = a.home.path().join("center");
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while !texts_under(&dir).iter().any(|(_, t)| t.contains("安全巡检：有")) {
        assert!(tokio::time::Instant::now() < deadline, "the emit was never saved: {:?}", texts_under(&dir));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let files = texts_under(&dir);
    for (path, text) in &files {
        for s in &secrets {
            assert!(!text.contains(s.as_str()), "{s} in {}", path.display());
        }
    }
    let mut seen = vec![json!(queue_of(p).await)];
    for path in ["/v1/state", "/who/v1/all", "/prefs/v1/sec"] {
        seen.push(http_get(p, path).await.unwrap_or(Value::Null));
    }
    for v in &seen {
        let text = v.to_string();
        for s in &secrets {
            assert!(!text.contains(s.as_str()), "{s} in {text}");
        }
    }
    // B never sums up, and keeps nothing of it.
    assert_eq!(findings_file(&b), "");
}

/// Spec §10 item 11: two computers on, one center service: one holds the lease and sums up, the other does not; when
/// the one that holds it stops, the other takes it within three rounds.
#[tokio::test]
async fn two_summarizers_one_writes_and_the_other_takes_over() {
    let _one = one().await;
    let rig = RelayRig::start().await;
    let p = free_port();
    let a = computer(&rig, "Brece M4", Some(p)).await;
    let b = computer(&rig, "PodcastMan", None).await;
    knows(&a, &[(&b, "PodcastMan")]).await;
    knows(&b, &[(&a, "Brece M4")]).await;
    wait_center(&a, json!({"local": p})).await;
    wait_center(&b, json!({"id": a.id, "port": p})).await;
    assert_eq!(ipc(&a, json!({"cmd": "sec_on"})).await["me"], true);
    // A holds it: B is told who does.
    let r = ipc(&b, json!({"cmd": "sec_on"})).await;
    assert_eq!((&r["ok"], &r["error"]), (&json!(false), &json!("held")), "{r}");
    assert_eq!(r["summarizer"], json!({"device": a.id, "name": "Brece M4"}), "{r}");
    // B takes it.
    let r = ipc(&b, json!({"cmd": "sec_on", "take": true})).await;
    assert_eq!((&r["ok"], &r["me"]), (&json!(true), &json!(true)), "{r}");
    let st = wait_for(&a, json!({"cmd": "sec_status"}), Duration::from_secs(10), "A sees B holds it", |r| {
        r["me"] == false && r["summarizer"]["device"] == b.id.as_str()
    })
    .await;
    assert_eq!(st["on"], true, "{st}");
    let (_stranger, fp) = stranger(&rig, &a.id).await;
    let f = wait_finding(&b, |f| f["subject"]["fp"] == fp.as_str() && f["level"] == HIGH).await;
    // Rounds go by: only B writes, and the center service is told once.
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert!(findings_file(&b).contains(f["id"].as_str().unwrap()));
    assert_eq!(findings_file(&a), "", "A does not sum up");
    let emits = wait_emits(p, |q| !q.is_empty()).await;
    assert_eq!(emits.len(), 1, "{emits:?}");
    let b_fp = ipc(&b, json!({"cmd": "status"})).await["fp"].as_str().unwrap().to_string();
    assert_eq!(emits[0]["fp"], b_fp.as_str(), "{emits:?}");
    // B stops: its lease runs out after three rounds, and A takes it.
    b.svc.stop();
    let took = std::time::Instant::now();
    wait_for(&a, json!({"cmd": "sec_status"}), Duration::from_secs(20), "A takes over", |r| r["me"] == true).await;
    assert!(took.elapsed() >= Duration::from_secs(1), "not before B's lease ran out: {:?}", took.elapsed());
    let doc = http_get(p, "/prefs/v1/sec").await.unwrap();
    assert_eq!(doc["data"]["lease"]["device"], a.id.as_str(), "{doc}");
}

/// Three wrong passwords on B, a computer that does not sum up: A, which does, has the L7 of it from B.
#[tokio::test]
async fn a_wrong_password_on_one_computer_shows_on_the_summarizer() {
    use common::sharing::start_sharing_opts;
    let _one = one().await;
    let key = rapp_wire::Key::new_local();
    let a = start_sharing_opts(|h| rename(h, "Brece M4"), (0, 0), true, Some(key.to_string().parse().unwrap())).await.0;
    let b = start_sharing_opts(|h| rename(h, "PodcastMan"), (0, 0), true, Some(key.to_string().parse().unwrap())).await.0;
    knows(&a, &[(&b, "PodcastMan")]).await;
    let x = rapp_wire::Identity::generate().unwrap();
    for _ in 0..3 {
        let conn = dial2(a_addr(&b.svc), &x).await;
        let r = hello_and_send_with(&conn, &x, &b.id, Some(&key), Some("not-the-password"), json!({"op": "ping"})).await;
        assert!(r.is_err(), "a wrong password is refused");
    }
    let r = ipc(&a, json!({"cmd": "sec_on"})).await;
    assert_eq!((&r["ok"], &r["me"]), (&json!(true), &json!(true)), "no center service: A sums up: {r}");
    let fp8: String = x.fp.to_string().chars().take(8).collect();
    let r = wait_for(&a, json!({"cmd": "sec_scan"}), Duration::from_secs(30), "sec_scan", |r| r["error"] != "busy").await;
    assert_eq!(r["ok"], true, "{r}");
    let found = r["report"]["findings"].as_array().unwrap();
    let f = found.iter().find(|f| f["subject"]["fp8"] == fp8.as_str()).unwrap_or_else(|| panic!("no finding of {fp8}: {r}"));
    assert!(f["rule"].as_array().unwrap().iter().any(|r| r == "L7"), "{f}");
    let sources: Vec<&str> = f["evidence"].as_array().unwrap().iter().filter_map(|e| e["source"].as_str()).collect();
    assert_eq!(sources, [b.id.as_str()], "B's, by its ID as the family's rules say: {f}");
    // And it is kept: the page lists it.
    let ls = ipc(&a, json!({"cmd": "sec_ls"})).await;
    assert!(ls["findings"].as_array().unwrap().iter().any(|g| g["id"] == f["id"]), "{ls}");
    assert_eq!(findings_file(&b), "", "B does not sum up");
}

/// Turning on learns what there is already (spec §4.3): another computer's 30 days of its ledger, asked of it then. A
/// computer A logged in to B before; once A turns the check on, its baseline has A's device from B's ledger, from the
/// address range it came from, before any round ran; and a run then says nothing new of it.
#[tokio::test]
async fn turning_on_learns_what_the_ledgers_have() {
    use common::sharing::start_sharing_opts;
    let _one = one().await;
    let key = rapp_wire::Key::new_local();
    let a = start_sharing_opts(|h| rename(h, "Brece M4"), (0, 0), true, Some(key.to_string().parse().unwrap())).await.0;
    let b = start_sharing_opts(|h| rename(h, "PodcastMan"), (0, 0), true, Some(key.to_string().parse().unwrap())).await.0;
    knows(&a, &[(&b, "PodcastMan")]).await;
    let a_fp8: String = ipc(&a, json!({"cmd": "status"})).await["fp"].as_str().unwrap().chars().take(8).collect();
    // B's ledger has A's login before anything is on.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    let b_sec = b.home.path().join("sec");
    while !texts_under(&b_sec).iter().any(|(_, t)| t.contains(&a_fp8)) {
        assert!(tokio::time::Instant::now() < deadline, "B's ledger never had A: {:?}", texts_under(&b_sec));
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let base_file = a.home.path().join("sec/baseline.json");
    assert!(!base_file.exists(), "nothing learnt before");
    let r = ipc(&a, json!({"cmd": "sec_on"})).await;
    assert_eq!((&r["ok"], &r["me"]), (&json!(true), &json!(true)), "{r}");
    // In the background: the baseline once it is written.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let base: Value = loop {
        if let Some(v) = std::fs::read(&base_file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            if v["devices"].get(&a_fp8).is_some() {
                break v;
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "never learnt: {:?}", std::fs::read_to_string(&base_file));
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    let seen = &base["devices"][&a_fp8];
    assert!(seen["ip2"].as_array().is_some_and(|a| a.iter().any(|r| r == "127.0.x.x")), "{base}");
    assert!(base["from"].as_u64().is_some_and(|f| f > 0), "{base}");
    // A run now: nothing of A's device.
    let r = wait_for(&a, json!({"cmd": "sec_scan"}), Duration::from_secs(30), "sec_scan", |r| r["error"] != "busy").await;
    assert_eq!(r["ok"], true, "{r}");
    let found = r["report"]["findings"].as_array().unwrap();
    assert!(!found.iter().any(|f| f["subject"]["fp8"] == a_fp8.as_str()), "{r}");
}

/// The security crew (phase 3): a program in no terminal of rApp's without the owner's token (what a crew could start
/// apart from its terminal) puts no crew on duty and takes none off; nor does it note. With the token the owner may.
#[tokio::test]
async fn a_crew_is_put_on_duty_by_the_host_or_the_owner_only() {
    let _one = one().await;
    let a = service().await;
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();
    let mut other = Ipc::open_with(&a.svc, token.trim()).await;
    for cmd in [json!({"cmd": "sec_crew", "term": "term:pty:0000000000000007"}), json!({"cmd": "sec_crew", "off": true})] {
        let r = other.call(cmd.clone()).await;
        assert_eq!(r["ok"], false, "{cmd}: {r}");
        assert!(["not_host", "busy"].contains(&r["error"].as_str().unwrap_or("")), "{cmd}: {r}");
    }
    // Whatever terminal it says it is.
    let r = other.call(json!({"cmd": "sec_crew", "term": "x", "caller": "term:pty:0000000000000001"})).await;
    assert!(["not_host", "busy"].contains(&r["error"].as_str().unwrap_or("")), "{r}");
    let r = other.call(json!({"cmd": "sec_note", "id": "0123456789ab", "text": "x", "caller": "term:pty:0000000000000007"})).await;
    assert!(["not_crew", "busy"].contains(&r["error"].as_str().unwrap_or("")), "{r}");
    assert!(!a.home.path().join("sec/crew.json").exists(), "nothing was put on duty");
    // The owner may: here it is told this computer does not sum up.
    let r = ipc(&a, json!({"cmd": "sec_crew", "term": "x"})).await;
    assert_eq!(r["error"], "not_summarizer", "{r}");
    assert_eq!(ipc(&a, json!({"cmd": "sec_crew", "off": true})).await["ok"], true);
}

/// What changes the check is the owner's: a program with only `ipc.token` (the Host) is told `owner only`.
#[tokio::test]
async fn sec_on_wants_the_owner() {
    let _one = one().await;
    let a = service().await;
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();
    let mut host = Ipc::open_with(&a.svc, token.trim()).await;
    for cmd in [
        json!({"cmd": "sec_on"}),
        json!({"cmd": "sec_on", "take": true}),
        json!({"cmd": "sec_off"}),
        json!({"cmd": "sec_ok", "id": "0123456789ab"}),
        json!({"cmd": "sec_quiet", "id": "0123456789ab"}),
        json!({"cmd": "sec_mine", "fp8": "90b4b70c"}),
        json!({"cmd": "sec_act", "device": a.id, "id": "0123456789ab", "act": "ok"}),
    ] {
        assert_eq!(host.call(cmd.clone()).await, json!({"ok": false, "error": "owner only"}), "{cmd}");
    }
    // Looking is not changing.
    let st = host.call(json!({"cmd": "sec_status"})).await;
    assert_eq!((&st["ok"], &st["on"]), (&json!(true), &json!(false)), "{st}");
    assert!(!a.home.path().join("sec/schedule.json").exists(), "nothing was turned on");
    // The app, with the owner's token, turns it on.
    let r = ipc(&a, json!({"cmd": "sec_on"})).await;
    assert_eq!((&r["ok"], &r["on"]), (&json!(true), &json!(true)), "{r}");
}

