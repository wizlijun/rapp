//! Checking, reporting and the Host entry, against a real center service on 127.0.0.1, with this device's terminals and
//! processes made up.

use super::*;
use crate::outbox::DialErr;
use rapp_who::svc_id;
use std::net::SocketAddr;
use std::sync::Mutex;
use tokio::net::{TcpListener, TcpStream};

const D: &str = "250068177";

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

/// This device as the tests make it up: rapp-term's `named` answers by name (none: no terminal of the name), and the
/// process table.
#[derive(Default)]
struct Fake {
    named: HashMap<String, Value>,
    procs: Option<Vec<Proc>>,
    asked: Mutex<Vec<String>>,
}

impl Look for Fake {
    async fn named(&self, name: &str) -> Value {
        self.asked.lock().unwrap().push(name.to_string());
        self.named.get(name).cloned().unwrap_or_else(|| json!({"ok": true, "busy": false, "terms": []}))
    }

    async fn procs(&self) -> Option<Vec<Proc>> {
        self.procs.clone()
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

async fn put(addr: SocketAddr, id: &str, base: Option<u64>, rec: Value) -> u16 {
    let path = match base {
        Some(b) => format!("/who/v1/entry/{id}?base={b}"),
        None => format!("/who/v1/entry/{id}"),
    };
    conn(addr).await.put_json(&path, &rec).await.unwrap()
}

async fn all_at(addr: SocketAddr) -> Value {
    get_all(&mut conn(addr).await).await.unwrap()
}

/// The history of `id`, the newest first.
async fn log_of(addr: SocketAddr, id: &str) -> Vec<Value> {
    let (status, body) = conn(addr).await.get(&format!("/who/v1/log?id={id}"), 1 << 20).await.unwrap();
    assert_eq!(status, 200);
    serde_json::from_slice::<Value>(&body).unwrap()["items"].as_array().unwrap().clone()
}

fn svc(name: &str, title: &str, check: Value) -> Value {
    json!({"device": D, "name": name, "title": title, "does": "把语音转成文字", "runs_in": {"term": name}, "check": check})
}

fn duty(id: &str) -> Value {
    json!({"id": id, "text": format!("{id} 的事归我"), "approved": "2026-12-14"})
}

fn me() -> Me {
    Me { device: D.into(), device_name: "办公室的 Mac".into(), host_name: "host-1".into() }
}

/// A port nobody listens on.
fn closed_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// Milliseconds a little in the past, `i` seconds on: reports in order, none later than the center service's clock.
fn at(i: u64) -> u64 {
    crate::state::unix_now() * 1000 - 60_000 + i * 1000
}

fn row<'a>(out: &'a CheckOut, id: &str) -> &'a CheckRow {
    out.rows.iter().find(|r| r.id == id).unwrap_or_else(|| panic!("no row {id}: {out:?}"))
}

/// A Host directory whose CORE.md has `scope` (none: no section).
fn host_dir(scope: Option<&str>) -> tempfile::TempDir {
    let t = tempfile::tempdir().unwrap();
    let mut core = "# 核心\n\n## 规矩\n\n先问东家。\n".to_string();
    if let Some(s) = scope {
        core = format!("# 核心\n\n## 范围\n\n{s}\n\n## 规矩\n\n先问东家。\n");
    }
    std::fs::write(t.path().join("CORE.md"), core).unwrap();
    t
}

#[tokio::test]
async fn port_up_and_down() {
    let (addr, server) = center().await;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let id = svc_id(D, "asr");
    assert_eq!(put(addr, &id, None, svc("asr", "语音转文字", json!({"port": port}))).await, 200);
    // Another device's service is not this one's to check.
    assert_eq!(put(addr, &svc_id("250068178", "db"), None, json!({"device": "250068178", "name": "db", "title": "库", "does": "存", "runs_in": {"other": "x"}, "check": {"port": closed_port()}})).await, 200);
    let fake = Fake::default();

    let out = check_with(Some(&To::at(addr)), &fake, D, None, at(0)).await;
    assert_eq!(out.rows.len(), 1, "{out:?}");
    assert_eq!(row(&out, &id).up, Some(true));
    assert_eq!(row(&out, &id).title, "语音转文字");
    assert!(out.reported && out.why.is_none());
    assert!(out.flipped_down.is_empty(), "a first report that is up is no flip down");
    assert_eq!(all_at(addr).await["seen"][&id]["state"], "up");

    drop(l);
    let out = check_with(Some(&To::at(addr)), &fake, D, None, at(1)).await;
    assert_eq!(row(&out, &id).up, Some(false));
    assert!(out.reported);
    assert_eq!(out.flipped_down, ["语音转文字"]);
    assert_eq!(all_at(addr).await["seen"][&id]["state"], "down");
    assert_eq!(out_json(&out)["rows"][0], json!({"id": id, "title": "语音转文字", "up": false, "note": format!("端口 {port} 连不上")}));
    server.abort();
}

/// A service on ::1 only (Node and Vite on `localhost`) is up too; skipped where this device has no IPv6 loopback.
#[tokio::test]
async fn port_up_on_ipv6_loopback_only() {
    let Ok(l) = std::net::TcpListener::bind("[::1]:0") else {
        eprintln!("no IPv6 loopback here: skipped");
        return;
    };
    let port = l.local_addr().unwrap().port();
    let started = std::time::Instant::now();
    assert!(port_answers(port).await, "::1 only");
    drop(l);
    assert!(!port_answers(port).await, "closed on both");
    assert!(started.elapsed() < PORT_WAIT * 2, "bounded: {:?}", started.elapsed());
    let v4 = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    assert!(port_answers(v4.local_addr().unwrap().port()).await, "127.0.0.1 only");
}

#[tokio::test]
async fn two_terms_same_name_not_reported() {
    let (addr, server) = center().await;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (asr, web) = (svc_id(D, "asr"), svc_id(D, "web"));
    put(addr, &asr, None, svc("asr", "语音转文字", json!({"term": "asr"}))).await;
    put(addr, &web, None, svc("web", "网页", json!({"port": l.local_addr().unwrap().port()}))).await;
    let mut fake = Fake::default();
    fake.named.insert("asr".into(), json!({"ok": true, "busy": false, "terms": [{"id": "term:pty:a"}, {"id": "term:pty:b"}]}));

    let out = check_with(Some(&To::at(addr)), &fake, D, None, at(0)).await;
    assert_eq!(row(&out, &asr).up, None);
    assert_eq!(row(&out, &asr).note, "有 2 个终端叫「asr」，认不准");
    assert_eq!(row(&out, &web).up, Some(true));
    assert!(out.reported);
    let seen = &all_at(addr).await["seen"];
    assert!(seen.get(&asr).is_none(), "{seen}");
    assert_eq!(seen[&web]["state"], "up");
    assert_eq!(out_json(&out)["rows"][0]["up"], Value::Null);
    server.abort();
}

#[tokio::test]
async fn offline_center_reports_nothing() {
    let fake = Fake::default();
    let out = check_with(Some(&To::default()), &fake, D, None, at(0)).await;
    assert_eq!(out, CheckOut { why: Some("offline"), ..Default::default() });
    let out = check_with::<To, _>(None, &fake, D, None, at(0)).await;
    assert_eq!(out.why, Some("no_center"));
    assert!(!out.reported);

    // Which services are this device's: the CLI's copy says, while the center service cannot be reached.
    let home = tempfile::tempdir().unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let id = svc_id(D, "asr");
    let all = json!({"entries": {&id: {"v": 1, "at": 1, "rec": svc("asr", "语音转文字", json!({"port": l.local_addr().unwrap().port()}))}}, "seen": {}});
    std::fs::write(home.path().join(CACHE), json!({"at": 1, "all": all}).to_string()).unwrap();
    let out = check_with(Some(&To::default()), &fake, D, Some(home.path()), at(0)).await;
    assert_eq!(row(&out, &id).up, Some(true));
    assert!(!out.reported && out.flipped_down.is_empty());
    assert_eq!(out_json(&out), json!({"ok": true, "rows": [{"id": id, "title": "语音转文字", "up": true, "note": format!("端口 {} 连得上", l.local_addr().unwrap().port())}], "reported": false, "why": "offline"}));
}

#[tokio::test]
async fn apps_and_processes_by_the_table() {
    let (addr, server) = center().await;
    let ids: Vec<String> = ["app", "sshd", "nginx"].iter().map(|n| svc_id(D, n)).collect();
    let app = if cfg!(target_os = "macos") { "Foo Bar" } else { "foobar" };
    put(addr, &ids[0], None, svc("app", "应用", json!({"app": app}))).await;
    put(addr, &ids[1], None, svc("sshd", "登录", json!({"process": "sshd"}))).await;
    put(addr, &ids[2], None, svc("nginx", "网页", json!({"process": "nginx"}))).await;

    // No process table: not down, not reported.
    let out = check_with(Some(&To::at(addr)), &Fake::default(), D, None, at(0)).await;
    assert!(out.rows.iter().all(|r| r.up.is_none()), "{out:?}");
    assert!(all_at(addr).await["seen"].as_object().unwrap().is_empty());

    let comm = if cfg!(target_os = "macos") { "/Applications/Foo Bar.app/Contents/MacOS/Foo Bar" } else { "foobar" };
    let procs = vec![Proc { pid: 10, ppid: 1, comm: comm.into() }, Proc { pid: 11, ppid: 1, comm: "/usr/sbin/sshd".into() }];
    let fake = Fake { procs: Some(procs), ..Default::default() };
    let out = check_with(Some(&To::at(addr)), &fake, D, None, at(1)).await;
    assert_eq!([row(&out, &ids[0]).up, row(&out, &ids[1]).up, row(&out, &ids[2]).up], [Some(true), Some(true), Some(false)]);
    assert_eq!(all_at(addr).await["seen"][&ids[2]]["state"], "down");
    server.abort();
}

#[test]
fn what_rapp_term_says_of_a_name() {
    let one = json!({"ok": true, "busy": false, "terms": [{"id": "a"}]});
    assert_eq!(term_found(&one, "asr").0, Some(true));
    assert_eq!(term_found(&json!({"ok": true, "busy": false, "terms": []}), "asr").0, Some(false));
    // A holder that did not answer may have one more of the name, or the one.
    assert_eq!(term_found(&json!({"ok": true, "busy": true, "terms": []}), "asr").0, None);
    assert_eq!(term_found(&json!({"ok": true, "busy": true, "terms": [{"id": "a"}]}), "asr").0, None);
    assert_eq!(term_found(&json!({"error": "rapp-term is not running"}), "asr").0, None);
}

#[test]
fn ps_lines() {
    let out = "    1     0 /sbin/launchd\n  612     1 /Applications/Google Chrome.app/Contents/MacOS/Google Chrome\n  bad line\n 7 1 \n";
    let ps = procs::parse(out);
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[1], Proc { pid: 612, ppid: 1, comm: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome".into() });
    assert!(procs::has_process(&ps, "launchd") && !procs::has_process(&ps, "launch"));
    if cfg!(target_os = "macos") {
        assert!(app_runs(&ps, "Google Chrome") && app_runs(&ps, "Google Chrome.app") && !app_runs(&ps, "Chrome"));
    }
}

/// Linux cuts a name to 15 bytes: a name that long is taken whole from the executable or the command line, when
/// they agree with it, and then matches by its whole name.
#[test]
fn linux_long_names_taken_whole() {
    let cut = "rapp-long-servi".to_string();
    assert_eq!(cut.len(), 15);
    let whole = |exe: Option<&str>, argv0: Option<&str>| procs::whole_name(cut.clone(), exe.map(str::to_string), argv0.map(str::to_string));
    assert_eq!(whole(Some("/opt/x/rapp-long-service"), None), "/opt/x/rapp-long-service");
    assert_eq!(whole(Some("/opt/x/rapp-long-service (deleted)"), None), "/opt/x/rapp-long-service");
    // No executable to read (another user's process): the command line's first word.
    assert_eq!(whole(None, Some("/usr/local/bin/rapp-long-service")), "/usr/local/bin/rapp-long-service");
    // What does not start with the cut name is not taken: an interpreter, a renamed argv[0].
    assert_eq!(whole(Some("/usr/bin/python3.12"), Some("rapp: worker")), cut);
    assert_eq!(whole(None, None), cut);
    // A short name was not cut: left alone.
    assert_eq!(procs::whole_name("nginx".into(), Some("/usr/sbin/nginx".into()), None), "nginx");
    let ps = vec![Proc { pid: 9, ppid: 1, comm: whole(Some("/opt/x/rapp-long-service"), None) }];
    assert!(procs::has_process(&ps, "rapp-long-service") && !procs::has_process(&ps, "rapp-long-servi"));
}

#[test]
fn this_device_has_a_process_table() {
    if procs::SUPPORTED {
        let ps = procs::list().expect("ps");
        assert!(ps.iter().any(|p| p.pid == std::process::id()), "this test's own process is in it");
    } else {
        assert_eq!(procs::list(), None);
    }
}

#[tokio::test]
async fn sync_host_keeps_duties() {
    let (addr, server) = center().await;
    let id = host_id(D);
    let rec = json!({"device": D, "device_name": "办公室的 Mac", "name": "host-1", "scope": "个人电脑", "duties": [duty("asr"), duty("mail")], "note": "白天开"});
    assert_eq!(put(addr, &id, None, rec).await, 200);
    let dir = host_dir(Some("公司电脑：跑公司的项目"));

    assert_eq!(sync_host_with(&To::at(addr), dir.path(), &me()).await, Ok(true));
    let e = &all_at(addr).await["entries"][&id];
    assert_eq!(e["v"], 2);
    assert_eq!(e["rec"]["duties"], json!([duty("asr"), duty("mail")]));
    assert_eq!(e["rec"]["scope"], "公司电脑：跑公司的项目");
    assert_eq!(e["rec"]["note"], "白天开");

    // The same scope: nothing is written.
    assert_eq!(sync_host_with(&To::at(addr), dir.path(), &me()).await, Ok(false));
    assert_eq!(all_at(addr).await["entries"][&id]["v"], 2);

    // The section emptied: the copy goes, the rest stays.
    let empty = host_dir(None);
    assert_eq!(sync_host_with(&To::at(addr), empty.path(), &me()).await, Ok(true));
    let e = &all_at(addr).await["entries"][&id];
    assert!(e["rec"].get("scope").is_none(), "{e}");
    assert_eq!(e["rec"]["duties"], json!([duty("asr"), duty("mail")]));

    // No entry and no scope: none is made.
    let other = Me { device: "250068178".into(), ..me() };
    assert_eq!(sync_host_with(&To::at(addr), empty.path(), &other).await, Ok(false));
    assert!(all_at(addr).await["entries"].get(host_id("250068178")).is_none());
    // A scope and no entry: one is made, with no duties yet; the Host's name from its terminal.
    assert_eq!(sync_host_with(&To::at(addr), dir.path(), &other).await, Ok(true));
    let e = &all_at(addr).await["entries"][host_id("250068178")];
    assert_eq!(e["rec"], json!({"device": "250068178", "device_name": "办公室的 Mac", "name": "host-1", "scope": "公司电脑：跑公司的项目", "duties": []}));
    server.abort();
}

#[tokio::test]
async fn sync_host_retries_on_409() {
    let (addr, server) = center().await;
    let id = host_id(D);
    let rec = |duties: Value| json!({"device": D, "device_name": "办公室的 Mac", "name": "host-1", "duties": duties});
    put(addr, &id, None, rec(json!([duty("asr")]))).await;
    let stale = all_at(addr).await;
    // `rapp who duty add` meanwhile.
    assert_eq!(put(addr, &id, Some(1), rec(json!([duty("asr"), duty("mail")]))).await, 200);

    let mut c = open(&To::at(addr)).await.unwrap();
    assert_eq!(sync_on(&mut c, stale.clone(), &me(), "公司电脑", "host-1").await, Ok(true));
    let e = &all_at(addr).await["entries"][&id];
    assert_eq!(e["v"], 3);
    assert_eq!(e["rec"]["duties"], json!([duty("asr"), duty("mail")]), "the duty written meanwhile stays");
    assert_eq!(e["rec"]["scope"], "公司电脑");

    server.abort();
}

#[tokio::test]
async fn round_queues_wake_on_down() {
    let (addr, server) = center().await;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (asr, db) = (svc_id(D, "asr"), svc_id(D, "db"));
    put(addr, &asr, None, svc("asr", "语音转文字", json!({"port": l.local_addr().unwrap().port()}))).await;
    put(addr, &db, None, svc("db", "数据库", json!({"port": closed_port()}))).await;
    let dir = host_dir(None);
    let fake = Fake::default();
    let to = To::at(addr);

    // First reports: one up, one down. Neither wakes the Host.
    let out = round_with(Some(&to), &fake, dir.path(), &me(), at(0)).await;
    assert!(out.ran && out.reported && out.failed.is_none(), "{out:?}");
    assert_eq!(out.synced, Some(Ok(false)), "no Host entry and no scope: none is made");
    assert!(out.wakes.is_empty());
    assert!(patrol_round::wakes(dir.path()).is_empty());
    let db_log = log_of(addr, &db).await;
    assert_eq!(db_log.iter().filter(|i| i["seen"] == "down").count(), 1, "{db_log:?}");

    // Up, then down: the Host is woken.
    drop(l);
    let out = round_with(Some(&to), &fake, dir.path(), &me(), at(1)).await;
    assert_eq!(out.wakes, ["服务 语音转文字 停了"]);
    assert_eq!(patrol_round::wakes(dir.path()), ["服务 语音转文字 停了"]);

    // Down still: not said again.
    let out = round_with(Some(&to), &fake, dir.path(), &me(), at(2)).await;
    assert!(out.wakes.is_empty());
    assert_eq!(patrol_round::wakes(dir.path()).len(), 1);
    server.abort();
}

/// `rapp who check` by hand takes the flip the center service tells once: it wakes the Host itself, and the next round
/// does not again.
#[tokio::test]
async fn check_by_hand_queues_wake_on_down() {
    let (addr, server) = center().await;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let asr = svc_id(D, "asr");
    put(addr, &asr, None, svc("asr", "语音转文字", json!({"port": l.local_addr().unwrap().port()}))).await;
    let dir = host_dir(None);
    let (fake, to) = (Fake::default(), To::at(addr));

    let out = check_and_wake(Some(&to), &fake, D, None, Some(dir.path()), at(0)).await;
    assert_eq!(row(&out, &asr).up, Some(true));
    assert!(patrol_round::wakes(dir.path()).is_empty());

    drop(l);
    let out = check_and_wake(Some(&to), &fake, D, None, Some(dir.path()), at(1)).await;
    assert_eq!(out.flipped_down, ["语音转文字"]);
    assert_eq!(patrol_round::wakes(dir.path()), ["服务 语音转文字 停了"]);
    // The round after it: still down, no flip, nothing more.
    let round = round_with(Some(&to), &fake, dir.path(), &me(), at(2)).await;
    assert!(round.wakes.is_empty());
    assert_eq!(patrol_round::wakes(dir.path()).len(), 1);
    // Without a Host nothing is queued anywhere.
    let other = host_dir(None);
    let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let web = svc_id(D, "web");
    put(addr, &web, None, svc("web", "网页", json!({"port": l.local_addr().unwrap().port()}))).await;
    check_and_wake(Some(&to), &fake, D, None, None, at(3)).await;
    drop(l);
    let out = check_and_wake(Some(&to), &fake, D, None, None, at(4)).await;
    assert_eq!(out.flipped_down, ["网页"]);
    assert!(patrol_round::wakes(other.path()).is_empty());
    assert_eq!(patrol_round::wakes(dir.path()).len(), 1);
    server.abort();
}

#[tokio::test]
async fn round_does_nothing_with_nothing_of_this_device() {
    let (addr, server) = center().await;
    let dir = host_dir(None);
    let fake = Fake::default();
    let out = round_with(Some(&To::at(addr)), &fake, dir.path(), &me(), at(0)).await;
    assert!(!out.ran && out.synced.is_none() && out.failed.is_none(), "{out:?}");
    assert!(all_at(addr).await["entries"].as_object().unwrap().is_empty());
    assert!(fake.asked.lock().unwrap().is_empty());

    // Offline: nothing either, and why.
    let out = round_with(Some(&To::default()), &fake, dir.path(), &me(), at(0)).await;
    assert_eq!(out.failed, Some("offline"));
    let out = round_with::<To, _>(None, &fake, dir.path(), &me(), at(0)).await;
    assert_eq!(out.failed, Some("no_center"));

    // A scope alone is enough: the Host entry is made.
    let scoped = host_dir(Some("公司电脑"));
    let out = round_with(Some(&To::at(addr)), &fake, scoped.path(), &me(), at(1)).await;
    assert!(out.ran && out.reported);
    assert_eq!(out.synced, Some(Ok(true)));
    assert_eq!(all_at(addr).await["entries"][host_id(D)]["rec"]["scope"], "公司电脑");
    server.abort();
}
