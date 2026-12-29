//! rapp-hub (spec §4) driven over its stdin/stdout JSON lines against a real
//! service with fake workers.

mod common;

use common::*;
use serde_json::{json, Value};
use std::time::Duration;

/// What a service with the fake `rapp-term` says it can do.
fn caps(graphical: bool) -> Value {
    let mut c = json!({"graphical":graphical,"terminal":true,"ports":true});
    if cfg!(any(unix, windows)) {
        c["reply"] = json!(true);
    }
    // Picture sessions take `clip_set`.
    if graphical {
        c["clip_set"] = json!(true);
    }
    // Sessions' handed-over files go with terminals.
    c["res"] = json!(true);
    // So does `rapp term` from another device.
    c["term_cmd"] = json!(true);
    // Installed apps: graphical macOS and Windows hosts (Linux requires host permissions `platform: linux` + `applications: true`).
    if graphical && cfg!(any(target_os = "macos", windows)) {
        c["installed"] = json!(true);
        // The remote menu's "Paste" takes the controller's text: macOS and Windows picture sessions.
        c["clip_menu"] = json!(true);
    }
    c
}

fn apps() -> Value {
    json!([{"app":"com.example.echo","name":"Echo"},{"app":"com.apple.Safari","name":"Safari"}])
}

/// `id@ip` for A: the only way to add a host.
fn at(a: &TestService) -> String {
    format!("{}@{}", a.id, a_addr(&a.svc))
}

/// Adds A's host to a fresh hub; returns the hub.
async fn hub_with_host(a: &TestService, home: &std::path::Path) -> Hub {
    let mut hub = Hub::start(home, a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    hub
}

/// open → opened (bytes pass both ways, the fake client checks the echo) → close → closed.
async fn open_and_close(hub: &mut Hub, id: &str, path: &str) {
    let r = hub.call(json!({"cmd":"open","id":id,"app":"com.example.echo","req":"o"})).await;
    assert_eq!(r["event"], "opened", "{r}");
    assert_eq!(
        (&r["id"], &r["app"], &r["path"], &r["req"]),
        (&json!(id), &json!("com.example.echo"), &json!(path), &json!("o"))
    );
    let sid = r["sid"].clone();
    // Give the fake client time to finish its ping/echo before closing its stdin.
    tokio::time::sleep(Duration::from_millis(300)).await;
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"echo ok"}));
}

#[tokio::test]
async fn add_host_hosts_apps_open_close_remove() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;

    let saved: Value = serde_json::from_slice(&std::fs::read(home.path().join("hosts.json")).unwrap()).unwrap();
    assert_eq!(saved[0]["id"], a.id.as_str());
    assert_eq!(saved[0]["password"], PASSWORD);
    assert!(saved[0]["lan"].as_array().unwrap().iter().any(|l| l == &json!(a_addr(&a.svc).to_string())));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(home.path().join("hosts.json")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    #[cfg(windows)]
    assert_eq!(rapp_net::private::acl(&home.path().join("hosts.json")).unwrap(), rapp_net::private::private_acl().unwrap());

    let r = hub.call(json!({"cmd":"hosts"})).await;
    let h = &r["hosts"][0];
    assert_eq!(
        (r["hosts"].as_array().unwrap().len(), &h["id"], &h["name"]),
        (1, &json!(a.id), &json!("test-a")),
        "{r}"
    );
    // A's LAN address reaches the GUI for 屏幕共享; the password never does.
    assert!(!h["lan"].as_array().unwrap().is_empty(), "{r}");
    assert!(h.get("password").is_none(), "{r}");
    let r = hub.call(json!({"cmd":"apps","id":a.id,"req":"x"})).await;
    let perms = json!({"screen_recording":true,"accessibility":true});
    // What A is: a dev box may be Omarchy, so any of the four a service reports.
    let os = r["os"].as_str().unwrap_or_default().to_owned();
    assert!(["macos", "windows", "linux", "omarchy"].contains(&os.as_str()), "{r}");
    assert_eq!(r, json!({"event":"apps","id":a.id,"path":"lan","apps":apps(),"permissions":perms,"capabilities":caps(true),"os":os,"req":"x","version":env!("CARGO_PKG_VERSION")}));
    // The hub keeps it, for A's mark while A is offline.
    let r = hub.call(json!({"cmd":"hosts"})).await;
    assert_eq!(r["hosts"][0]["os"], json!(os), "{r}");
    // The apps installed on A, running or not (plan 2026-12-04-rapp-installed-apps).
    let r = hub.call(json!({"cmd":"installed","id":a.id,"req":"i"})).await;
    let installed = json!([{"app":"com.example.notes","name":"Notes","uses":3,"last":100},{"app":"com.example.echo","name":"Echo"}]);
    assert_eq!(r, json!({"event":"installed","id":a.id,"apps":installed,"req":"i"}));

    open_and_close(&mut hub, &a.id, "lan").await;
    // A's side of the session ends too.
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let st = ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await;
        if st["sessions"] == json!([]) {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "A session never ended: {st}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    let r = hub.call(json!({"cmd":"close","sid":999,"req":2})).await;
    assert_eq!(r, json!({"event":"error","req":2,"error":"unknown sid"}));
    assert_eq!(hosts_rest(hub.call(json!({"cmd":"remove_host","id":a.id})).await), json!({"event":"hosts","hosts":[],"version":env!("CARGO_PKG_VERSION")}));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r, json!({"event":"error","error":"unknown host"}));
    assert_eq!(hub.finish().await, Vec::<Value>::new());
}

/// 「重连」: `apps` with `fresh` goes over a new link, and a session on the old one lives on.
#[tokio::test]
async fn fresh_apps_connects_anew_and_leaves_sessions_alone() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let open = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo"})).await;
    assert_eq!((&open["event"], &open["path"]), (&json!("opened"), &json!("lan")), "{open}");
    hub.take_paths();
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r["event"], "apps", "{r}");
    assert!(hub.take_paths().is_empty(), "a plain one keeps the link");
    let r = hub.call(json!({"cmd":"apps","id":a.id,"fresh":true})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("apps"), &json!("lan")), "{r}");
    // Each link cached is announced: this is a second one.
    hub.wait_path(&a.id, "lan").await;
    // Give the fake client time to finish its ping/echo before closing its stdin.
    tokio::time::sleep(Duration::from_millis(300)).await;
    hub.send(json!({"cmd":"close","sid":open["sid"]})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":open["sid"],"reason":"echo ok"}));
    hub.finish().await;
}

#[tokio::test]
async fn side_connection_gets_its_own_open_and_listener_closes_with_session() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    open_and_close(&mut hub, &a.id, "lan").await;
    let port: u16 = std::fs::read_to_string(a.bins.path().join("client.port")).unwrap().trim().parse().unwrap();
    assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err(), "listener should be closed with the session");
    assert_eq!(hub.finish().await, Vec::<Value>::new());
}

#[tokio::test]
async fn add_host_by_id_at_ip() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let at = format!("{}@{}", a.id, a_addr(&a.svc));

    let r = hub
        .call(json!({"cmd":"add_host","id":format!("987654321@{}", a_addr(&a.svc)),"password":PASSWORD,"req":1}))
        .await;
    assert_eq!(r["event"], "error", "a different ID at that address is refused: {r}");
    let r = hub.call(json!({"cmd":"add_host","id":at,"password":"wrong","req":2})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(!home.path().join("hosts.json").exists());

    let r = hub.call(json!({"cmd":"add_host","id":at,"password":PASSWORD,"req":3})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":3}));
    let saved: Value = serde_json::from_slice(&std::fs::read(home.path().join("hosts.json")).unwrap()).unwrap();
    assert_eq!(saved[0]["lan"], json!([a_addr(&a.svc).to_string()]));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    open_and_close(&mut hub, &a.id, "lan").await;
    hub.finish().await;
}

#[tokio::test]
async fn add_host_errors_are_reported_and_nothing_saved() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":"wrong","req":7})).await;
    assert_eq!(r, json!({"event":"error","req":7,"error":format!("{}: bad password", a_addr(&a.svc))}));
    assert_eq!(hosts_rest(hub.call(json!({"cmd":"hosts"})).await), json!({"event":"hosts","hosts":[],"version":env!("CARGO_PKG_VERSION")}));
    assert!(!home.path().join("hosts.json").exists());
    assert_eq!(hub.call(json!({"cmd":"nope","req":1})).await, json!({"event":"error","req":1,"error":"unknown cmd"}));
    hub.send(json!("garbage")).await;
    assert_eq!(hub.next().await["event"], "error");
    hub.finish().await;
}

#[tokio::test]
async fn stdin_eof_closes_open_sessions() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo"})).await;
    assert_eq!(r["event"], "opened", "{r}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rest = hub.finish().await;
    assert_eq!(rest, vec![json!({"event":"closed","sid":r["sid"],"reason":"echo ok"})]);
}

#[tokio::test]
async fn open_unknown_app_worker_failure_is_an_error() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    // An unlaunchable client wins resolution even when a real Linux client is
    // installed beside the test binaries or on PATH.
    let broken = tempfile::tempdir().unwrap();
    std::fs::write(broken.path().join(format!("rapp-client{}", std::env::consts::EXE_SUFFIX)), "invalid executable")
        .unwrap();
    let mut hub2 = Hub::start(home.path(), broken.path());
    let r = hub2.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":3})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert_eq!(r["req"], 3);
    hub2.finish().await;
    assert_eq!(hub.call(json!({"cmd":"apps","id":"000"})).await["error"], "unknown host");
    hub.finish().await;
}

#[tokio::test]
async fn hub_log_records_route_session_and_client_stderr_without_secrets() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo"})).await;
    assert_eq!(r["event"], "opened", "{r}");
    let sid = r["sid"].clone();
    tokio::time::sleep(Duration::from_millis(300)).await;
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await["event"], "closed");
    hub.finish().await;

    let log = |ev: &str| read_log(home.path(), "hub.log").into_iter().filter(|v| v["ev"] == ev).collect::<Vec<_>>();
    let start = &log("hub_start")[0];
    assert_eq!(start["lvl"], "info", "{start}");
    assert!(start["version"].is_string(), "{start}");
    let route = log("route");
    assert!(route.iter().any(|v| v["id"] == a.id.as_str() && v["path"] == "lan" && v["result"] == "ok"), "{route:?}");
    let opened = &log("opened")[0];
    assert_eq!(
        (&opened["sid"], &opened["id"], &opened["host_name"], &opened["app"], &opened["path"]),
        (&sid, &json!(a.id), &json!("test-a"), &json!("com.example.echo"), &json!("lan")),
        "{opened}"
    );
    let client = log("log");
    assert!(
        client.iter().any(|v| v["src"] == "client" && v["sid"] == sid && v["msg"] == "fake-rapp-client: connected"),
        "{client:?}"
    );
    let closed = &log("closed")[0];
    assert_eq!(
        (&closed["sid"], &closed["id"], &closed["app"], &closed["reason"]),
        (&sid, &json!(a.id), &json!("com.example.echo"), &json!("echo ok")),
        "{closed}"
    );
    assert!(closed["secs"].is_u64(), "{closed}");

    // B introduces itself by hostname: A's service log shows it (spec §2).
    let me = rapp_net::config::hostname();
    let started = wait_log(a.home.path(), "session_start", |v| v["app"] == "com.example.echo").await;
    assert_eq!(started["name"], me.as_str(), "{started}");

    let text = std::fs::read_to_string(home.path().join("logs").join("hub.log")).unwrap();
    assert!(!text.contains(PASSWORD), "password in hub.log:\n{text}");
}

/// Waits until `path` holds something: the fake client creates the file before it writes to it.
async fn wait_for_file(path: &std::path::Path) {
    for _ in 0..150 {
        if std::fs::read(path).is_ok_and(|b| !b.is_empty()) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("{} never appeared", path.display());
}

#[tokio::test]
async fn focus_reaches_the_client_and_unknown_sid_errors() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o"})).await;
    assert_eq!(r["event"], "opened", "{r}");
    let sid = r["sid"].clone();
    hub.send(json!({"cmd":"focus","sid":sid})).await;
    let f = a.bins.path().join("client.focus");
    wait_for_file(&f).await;
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "focus\n");
    let e = hub.call(json!({"cmd":"focus","sid":999,"req":"f"})).await;
    assert_eq!(e, json!({"event":"error","error":"unknown sid","req":"f"}));
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"echo ok"}));
}

#[tokio::test]
async fn second_open_of_the_same_app_reuses_the_session() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r1 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o1"})).await;
    assert_eq!(r1["event"], "opened", "{r1}");
    let r2 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o2"})).await;
    assert_eq!(
        (r2["event"].clone(), r2["sid"].clone(), r2["reused"].clone(), r2["req"].clone(), r2["path"].clone()),
        (json!("opened"), r1["sid"].clone(), json!(true), json!("o2"), r1["path"].clone())
    );
    wait_for_file(&a.bins.path().join("client.focus")).await;
    // A saw one open only.
    let starts = log_events(a.home.path())
        .into_iter()
        .filter(|v| v["ev"] == "session_start" && v["app"] == "com.example.echo" && v.get("side").is_none())
        .count();
    assert_eq!(starts, 1);
    let opened: Vec<Value> = read_log(home.path(), "hub.log").into_iter().filter(|v| v["ev"] == "opened").collect();
    assert_eq!(opened.len(), 2);
    assert_eq!(opened[1]["reused"], true);
    hub.send(json!({"cmd":"close","sid":r1["sid"]})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":r1["sid"],"reason":"echo ok"}));
}

#[tokio::test]
async fn embedded_opens_are_not_reused_by_the_hub() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (s1, _, t1) = embed_open(&mut hub, &a).await;
    let (s2, _, t2) = embed_open(&mut hub, &a).await;
    assert_ne!(s1, s2);
    // A standalone open does not reuse an embedded session either.
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o"})).await;
    assert_ne!(r["sid"], s1);
    assert_ne!(r["sid"], s2);
    assert!(r.get("reused").is_none(), "{r}");
    let text = std::fs::read_to_string(home.path().join("logs").join("hub.log")).unwrap();
    assert!(!text.contains(&t1) && !text.contains(&t2), "token in hub.log");
}

#[tokio::test]
async fn open_after_closed_gets_a_new_session() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r1 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o1"})).await;
    hub.send(json!({"cmd":"close","sid":r1["sid"]})).await;
    assert_eq!(hub.next().await["event"], "closed");
    let r2 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o2"})).await;
    assert_eq!(r2["event"], "opened", "{r2}");
    assert_ne!(r1["sid"], r2["sid"]);
    assert!(r2.get("reused").is_none(), "{r2}");
}

#[tokio::test]
async fn reconnect_open_is_never_reused() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let r1 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","req":"o1"})).await;
    let r2 = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","reconnect":true,"req":"o2"})).await;
    assert_ne!(r1["sid"], r2["sid"]);
    assert!(r2.get("reused").is_none(), "{r2}");
}

/// Plays the GUI side of an embedded session: token line, `ok`, then an echoed `word`.
async fn gui_connect(port: u64, token: &str, word: &str) -> tokio::net::TcpStream {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    tcp.write_all(format!("{token}\n").as_bytes()).await.unwrap();
    let mut line = String::new();
    let mut r = BufReader::new(&mut tcp);
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, "ok\n");
    line.clear();
    r.get_mut().write_all(format!("{word}\n").as_bytes()).await.unwrap();
    r.read_line(&mut line).await.unwrap();
    assert_eq!(line, format!("{word}\n"));
    tcp
}

async fn embed_open(hub: &mut Hub, a: &TestService) -> (Value, u64, String) {
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","embed":true,"req":"o"})).await;
    assert_eq!(r["event"], "opened", "{r}");
    let (port, token) = (r["port"].as_u64().unwrap(), r["token"].as_str().unwrap().to_string());
    (r["sid"].clone(), port, token)
}

#[tokio::test]
async fn embed_open_returns_port_and_token_and_spawns_no_client() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let tcp = gui_connect(port, &token, "ping").await;
    assert!(!a.bins.path().join("client.port").exists(), "no rapp-client was started");
    drop(tcp);
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"connection closed"}));
    hub.finish().await;
    let text = std::fs::read_to_string(home.path().join("logs").join("hub.log")).unwrap();
    assert!(!text.contains(&token), "token in hub.log:\n{text}");
    let opened = read_log(home.path(), "hub.log").into_iter().find(|v| v["ev"] == "opened").unwrap();
    assert_eq!(opened["sid"], sid, "{opened}");
}

#[tokio::test]
async fn embed_close_command_ends_with_quit() {
    use tokio::io::AsyncReadExt;
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let mut tcp = gui_connect(port, &token, "ping").await;
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"quit"}));
    let mut rest = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut rest)).await.expect("EOF in time").unwrap();
    hub.finish().await;
}

#[tokio::test]
async fn embed_side_connection_gets_its_own_open() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let _main = gui_connect(port, &token, "ping").await;
    let _side = gui_connect(port, &token, "side").await;
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"quit"}));
    hub.finish().await;
}

#[tokio::test]
async fn embed_without_connect_reports_gui_did_not_connect() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, _, _) = embed_open(&mut hub, &a).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"GUI did not connect"}));
    let closed = read_log(home.path(), "hub.log").into_iter().find(|v| v["ev"] == "closed").unwrap();
    assert_eq!(closed["reason"], "GUI did not connect", "{closed}");
    hub.finish().await;
}

#[tokio::test]
async fn note_logs_detach_and_attach() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let _tcp = gui_connect(port, &token, "ping").await;
    hub.send(json!({"cmd":"note","sid":sid,"what":"detach","windows":2})).await;
    hub.send(json!({"cmd":"note","sid":sid,"what":"attach","windows":2})).await;
    let e = hub.call(json!({"cmd":"note","sid":999,"what":"detach","windows":1,"req":"n"})).await;
    assert_eq!(e, json!({"event":"error","error":"unknown sid","req":"n"}));
    let e = hub.call(json!({"cmd":"note","sid":sid,"what":"x","windows":1,"req":"m"})).await;
    assert_eq!(e, json!({"event":"error","error":"bad note","req":"m"}));
    let e = hub.call(json!({"cmd":"note","sid":sid,"what":"attach"})).await;
    assert_eq!(e, json!({"event":"error","error":"bad note"}));
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await["event"], "closed");
    hub.finish().await;
    let log = |ev: &str| read_log(home.path(), "hub.log").into_iter().filter(|v| v["ev"] == ev).collect::<Vec<_>>();
    let (d, at) = (log("detach"), log("attach"));
    assert_eq!((d.len(), at.len()), (1, 1), "{d:?} {at:?}");
    assert_eq!((&d[0]["windows"], &d[0]["sid"]), (&json!(2), &sid), "{:?}", d[0]);
    assert_eq!(at[0]["sid"], sid);
}

#[tokio::test]
async fn embed_close_before_connect_ends_with_quit() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, _, _) = embed_open(&mut hub, &a).await;
    hub.send(json!({"cmd":"close","sid":sid})).await;
    let ev = tokio::time::timeout(Duration::from_secs(3), hub.next()).await.expect("closed well before ACCEPT_WAIT");
    assert_eq!(ev, json!({"event":"closed","sid":sid,"reason":"quit"}));
    hub.finish().await;
}

#[tokio::test]
async fn embed_wrong_token_closes_the_session() {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, _) = embed_open(&mut hub, &a).await;
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", port as u16)).await.unwrap();
    tcp.write_all(b"wrong-token\n").await.unwrap();
    // A rejects it ("bad token") and hangs up; like the real GUI, hang up once told.
    let mut line = String::new();
    tokio::io::BufReader::new(&mut tcp).read_line(&mut line).await.unwrap();
    assert_eq!(line, "bad token\n");
    drop(tcp);
    let ev = tokio::time::timeout(Duration::from_secs(5), hub.next()).await.expect("closed in time");
    assert_eq!(ev, json!({"event":"closed","sid":sid,"reason":"connection closed"}));
    hub.finish().await;
}

// ---- S3: close reason, reconnect flag, presence ----

#[tokio::test]
async fn embed_close_with_user_reason() {
    use tokio::io::AsyncReadExt;
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let mut tcp = gui_connect(port, &token, "ping").await;
    hub.send(json!({"cmd":"close","sid":sid,"reason":"user"})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"user"}));
    let mut rest = Vec::new();
    tokio::time::timeout(WAIT, tcp.read_to_end(&mut rest)).await.expect("EOF in time").unwrap();
    hub.finish().await;
    let closed = read_log(home.path(), "hub.log").into_iter().find(|v| v["ev"] == "closed").unwrap();
    assert_eq!(closed["reason"], "user", "{closed}");
}

#[tokio::test]
async fn close_with_bad_reason_is_an_error() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (sid, port, token) = embed_open(&mut hub, &a).await;
    let _tcp = gui_connect(port, &token, "ping").await;
    let r = hub.call(json!({"cmd":"close","sid":sid,"reason":"nope"})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().contains("bad reason"), "{r}");
    hub.send(json!({"cmd":"close","sid":sid})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":sid,"reason":"quit"}));
    hub.finish().await;
}

#[tokio::test]
async fn reconnect_open_is_logged() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = hub_with_host(&a, home.path()).await;
    let (_sid, _, _) = embed_open(&mut hub, &a).await;
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo","embed":true,"reconnect":true})).await;
    assert_eq!(r["event"], "opened", "{r}");
    assert!(r.get("reconnect").is_none(), "{r}");
    hub.finish().await;
    let opened: Vec<Value> = read_log(home.path(), "hub.log").into_iter().filter(|v| v["ev"] == "opened").collect();
    assert_eq!(opened.len(), 2, "{opened:?}");
    assert!(opened[0].get("reconnect").is_none(), "{}", opened[0]);
    assert_eq!(opened[1]["reconnect"], true, "{}", opened[1]);
}

/// A presence hub with `a` added (presence events that race the reply are skipped).
async fn presence_hub(a: &TestService, home: &std::path::Path) -> Hub {
    let mut hub = Hub::start_with_presence(home, a.bins.path(), Duration::from_millis(200));
    hub.send(json!({"cmd":"add_host","id":at(a),"password":PASSWORD,"req":1})).await;
    loop {
        let r = hub.next().await;
        if r["event"] == "presence" {
            continue;
        }
        assert_eq!(r["event"], "host_added", "{r}");
        return hub;
    }
}

#[tokio::test]
async fn presence_reports_online_then_offline() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    next_presence(&mut hub, &a.id, true).await;
    a.svc.stop();
    next_presence(&mut hub, &a.id, false).await;
}

#[tokio::test]
async fn ping_is_answered_and_not_logged() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    next_presence(&mut hub, &a.id, true).await;
    next_presence(&mut hub, &a.id, true).await;
    let text = std::fs::read_to_string(a.home.path().join("logs").join("service.log")).expect("service.log exists");
    assert!(!text.is_empty(), "service.log is empty");
    assert!(!text.contains("\"ping\""), "ping in A's log:\n{text}");
    assert!(!text.contains("list_apps"), "list_apps in A's log:\n{text}");
    // hub.log: exactly one presence line (the first observation), however many ticks ran.
    let n = read_log(home.path(), "hub.log").iter().filter(|v| v["ev"] == "presence").count();
    assert_eq!(n, 1, "{:?}", read_log(home.path(), "hub.log"));
}

#[tokio::test]
async fn offline_probe_writes_one_line_per_change_not_per_tick() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = presence_hub(&a, home.path()).await;
    next_presence(&mut hub, &a.id, true).await;
    let before = read_log(home.path(), "hub.log").len();
    a.svc.stop();
    next_presence(&mut hub, &a.id, false).await;
    // Several more offline ticks.
    for _ in 0..3 {
        next_presence(&mut hub, &a.id, false).await;
    }
    let lines = read_log(home.path(), "hub.log");
    let new: Vec<&Value> = lines.iter().skip(before).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    assert_eq!((&new[0]["ev"], &new[0]["id"], &new[0]["online"]), (&json!("presence"), &json!(a.id), &json!(false)));
    for v in &lines {
        assert!(v["ev"] != "route" || v["result"] == "ok", "failed route line: {v}");
        assert!(!v.to_string().contains("reconnecting"), "{v}");
    }
}

#[tokio::test]
async fn stale_password_stops_probing_and_does_not_lock_the_user_out() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"test-a","password":"stale-pass","lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    next_presence(&mut hub, &a.id, false).await;
    // Enough ticks to show the probe stopped: A would log an auth_fail per tick otherwise.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":9})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":9}));
    next_presence(&mut hub, &a.id, true).await;
}

#[tokio::test]
async fn removing_a_host_during_a_probe_keeps_it_removed() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"old-name","password":PASSWORD,"lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    // The first probe starts immediately; remove while it is connecting.
    hub.send(json!({"cmd":"remove_host","id":a.id})).await;
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let saved: Value = serde_json::from_slice(&std::fs::read(home.path().join("hosts.json")).unwrap()).unwrap();
    assert_eq!(saved, json!([]));
    let r = hub.call(json!({"cmd":"hosts"})).await;
    assert_eq!(hosts_rest(r), json!({"event":"hosts","hosts":[],"version":env!("CARGO_PKG_VERSION")}));
}

#[tokio::test]
async fn no_presence_without_interval() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let hub = hub_with_host(&a, home.path()).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let rest = hub.finish().await;
    assert!(rest.iter().all(|e| e["event"] != "presence"), "{rest:?}");
}

#[tokio::test]
async fn lan_stale_password_probe_logs_one_auth_fail_on_a() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"test-a","password":"stale-pass","lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    next_presence(&mut hub, &a.id, false).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // Identical consecutive lines collapse into one plus a `repeat` count, so add the counts up.
    a.svc.stop();
    tokio::time::sleep(Duration::from_millis(300)).await;
    let log = read_log(a.home.path(), "service.log");
    let fails: u64 = log
        .iter()
        .map(|v| match v["ev"].as_str() {
            Some("auth_fail") => 1,
            Some("repeat") => v["repeat"].as_u64().unwrap_or(0),
            _ => 0,
        })
        .sum();
    assert_eq!(fails, 1, "{log:?}");
}

// ---- a host that goes away and comes back on the same address ----

/// An A whose service can be dropped (freeing its port) and started again on that port.
struct LanA {
    home: tempfile::TempDir,
    bins: tempfile::TempDir,
    id: String,
    addr: std::net::SocketAddr,
    svc: Option<rapp_service::Service>,
}

impl LanA {
    async fn start() -> LanA {
        let a = service().await;
        let addr = a_addr(&a.svc);
        LanA { home: a.home, bins: a.bins, id: a.id, addr, svc: Some(a.svc) }
    }

    fn stop(&mut self) {
        if let Some(svc) = self.svc.take() {
            svc.stop();
        }
    }

    /// Back on the same port, with the same saved id; retries while the old socket lets go.
    async fn restart(&mut self) {
        let path = self.home.path().join("service.json");
        let mut cfg: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        cfg["port"] = json!(self.addr.port());
        rapp_net::config::write_json(&path, &cfg).unwrap();
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let opts = rapp_service::Opts {
                home: self.home.path().to_path_buf(),
                bin_dir: Some(self.bins.path().to_path_buf()),
                gui: None,
                lock_grace: Duration::from_secs(1),
                worker_idle: Duration::from_secs(60),
                log_dir: self.home.path().join("logs"),
                runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
                update: None,
                data_root: None,
                advertise_lan: None,
                forward_sum_every: Duration::from_secs(600),
                forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
                channels: true,
                pacing: true,
                map_ports: TEST_PORTS,
        own_ports: true,
        load: Some(common::fake_load()),
        ai_usage: None,
        host: None,
        resident: None,
        prelogin: false,
        applock: None,
            };
            match rapp_service::Service::start(opts).await {
                Ok(s) => {
                    self.svc = Some(s);
                    return;
                }
                Err(e) => assert!(tokio::time::Instant::now() < deadline, "restart on {}: {e:#}", self.addr),
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[tokio::test]
async fn host_goes_offline_and_comes_back() {
    let mut a = LanA::start().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    hub.send(json!({"cmd":"add_host","id":format!("{}@{}", a.id, a.addr),"password":PASSWORD,"req":1})).await;
    next_presence(&mut hub, &a.id, true).await;

    a.stop();
    next_presence(&mut hub, &a.id, false).await;
    for _ in 0..3 {
        next_presence(&mut hub, &a.id, false).await; // still probing: not halted
    }
    a.restart().await;
    next_presence(&mut hub, &a.id, true).await;
    // Offline ticks wrote no failed route lines.
    for v in read_log(home.path(), "hub.log") {
        assert!(v["ev"] != "route" || v["result"] == "ok", "failed route line: {v}");
    }
    hub.finish().await;
}

/// A session waits for an offline host (`watch`): the hub asks every 5 s and says `presence online`
/// as soon as the host answers; nothing is said while it is still away.
#[tokio::test]
async fn a_watched_host_is_reported_when_it_is_back() {
    let mut a = LanA::start().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":format!("{}@{}", a.id, a.addr),"password":PASSWORD})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    a.stop();
    hub.send(json!({"cmd":"watch","id":a.id,"on":true})).await;
    // Two asks go by while it is away: no event.
    assert!(tokio::time::timeout(Duration::from_secs(11), hub.next()).await.is_err(), "an event while away");
    a.restart().await;
    let t = std::time::Instant::now();
    let r = tokio::time::timeout(Duration::from_secs(10), hub.next()).await.expect("presence within 10 s");
    assert_eq!(r, json!({"event":"presence","id":a.id,"online":true}));
    eprintln!("seen after {:?}", t.elapsed());
    hub.finish().await;
}

/// The presence round leaves a watched host to its watch, and takes it back when the watch stops.
#[tokio::test]
async fn presence_skips_a_watched_host() {
    let mut a = LanA::start().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    hub.send(json!({"cmd":"add_host","id":format!("{}@{}", a.id, a.addr),"password":PASSWORD,"req":1})).await;
    next_presence(&mut hub, &a.id, true).await;
    a.stop();
    next_presence(&mut hub, &a.id, false).await;
    hub.send(json!({"cmd":"watch","id":a.id,"on":true})).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    // Drain what the round said before the watch, then expect silence.
    while tokio::time::timeout(Duration::from_millis(300), hub.next()).await.is_ok() {}
    assert!(tokio::time::timeout(Duration::from_secs(2), hub.next()).await.is_err(), "the round asked a watched host");
    hub.send(json!({"cmd":"watch","id":a.id,"on":false})).await;
    next_presence(&mut hub, &a.id, false).await;
    hub.finish().await;
}

/// A relay-era `lan` list ends in `127.0.0.1:<port>`; on B that is B's own service, which accepts the
/// shared password. Its auth reply names another ID, so it is no answer for this host.
#[tokio::test]
async fn another_hosts_service_in_the_lan_list_is_not_this_host() {
    let mut a = LanA::start().await;
    let b = service().await; // another ID, the same password
    let home = tempfile::tempdir().unwrap();
    let saved =
        json!([{"id":a.id,"name":"test-a","password":PASSWORD,"lan":[a.addr.to_string(), a_addr(&b.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    a.stop();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(200));
    for _ in 0..4 {
        next_presence(&mut hub, &a.id, false).await; // offline each tick, never halted
    }
    a.restart().await;
    next_presence(&mut hub, &a.id, true).await;
    hub.finish().await;
    b.svc.stop();
    tokio::time::sleep(Duration::from_millis(300)).await;
    for v in read_log(b.home.path(), "service.log") {
        assert!(v["ev"] != "auth_fail", "B's own service was dialed with A's password: {v}");
    }
}

#[tokio::test]
async fn a_single_address_answering_with_another_id_does_not_connect() {
    let a = service().await;
    let b = service().await;
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"test-a","password":PASSWORD,"lan":[a_addr(&b.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"apps","id":a.id,"req":1})).await;
    assert_eq!(r["event"], "error", "{r}");
    assert!(r["error"].as_str().unwrap().starts_with("offline"), "{r}");
    hub.finish().await;
}

#[tokio::test]
async fn bare_id_is_refused_and_nothing_saved() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"error","error":"relay not set: add the host as id@ip","req":1}));
    assert!(!home.path().join("hosts.json").exists());
}

#[tokio::test]
async fn host_saved_by_an_old_version_still_connects_over_lan() {
    // hosts.json as a relay-era hub wrote it: ID, name, password and A's LAN addresses.
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    let saved = json!([{"id":a.id,"name":"test-a","password":PASSWORD,"lan":[a_addr(&a.svc).to_string()]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    hub.finish().await;
}

#[tokio::test]
async fn presence_reports_a_host_without_addresses_as_offline_quietly() {
    let home = tempfile::tempdir().unwrap();
    let bins = bins();
    let saved = json!([{"id":"123456789","name":"old","password":"pw","lan":[]}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), bins.path(), Duration::from_millis(200));
    // Several ticks: it is offline each time, never halted.
    for _ in 0..4 {
        next_presence(&mut hub, "123456789", false).await;
    }
    let lines = read_log(home.path(), "hub.log");
    let presence = lines.iter().filter(|v| v["ev"] == "presence").count();
    assert_eq!(presence, 1, "one line for the first observation, not one per tick: {lines:?}");
    for v in &lines {
        assert!(v["ev"] != "route" && v["lvl"] != "warn", "log spam: {v}");
    }
    hub.finish().await;
}

#[tokio::test]
async fn saved_host_without_addresses_says_so() {
    // hosts.json from before: a bare-ID host the relay never gave LAN addresses for.
    let home = tempfile::tempdir().unwrap();
    std::fs::write(home.path().join("hosts.json"), r#"[{"id":"123456789","name":"old","password":"pw","lan":[]}]"#)
        .unwrap();
    let bins = bins();
    let mut hub = Hub::start(home.path(), bins.path());
    let r = hub.call(json!({"cmd":"apps","id":"123456789","req":1})).await;
    assert_eq!(r, json!({"event":"error","error":"no address: add the host again as id@ip","req":1}));
}

#[tokio::test]
async fn set_home_reads_hosts_from_the_new_dir() {
    let a = service().await;
    let (home1, home2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    rapp_net::config::write_json(
        &home2.path().join("hosts.json"),
        &json!([{"id":"111111111","name":"n","password":"p","lan":[]}]),
    )
    .unwrap();
    let mut hub = Hub::start(home1.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"set_home","dir":home2.path(),"req":1})).await;
    assert_eq!(r, json!({"event":"home_set","req":1}));
    let r = hub.call(json!({"cmd":"hosts"})).await;
    assert_eq!(r["hosts"], json!([{"id":"111111111","name":"n"}]));
    assert!(!r.to_string().contains("\"p\""));
    hub.finish().await;
}

// ---- device key, rapp/2 to hosts, remembered host fingerprints (relay device plan 2a, Task 6) ----

fn hub_key(home: &std::path::Path, key: &rapp_wire::Key) {
    rapp_net::config::write_json(&home.join("service.json"), &json!({"key": key.to_string()})).unwrap();
}

async fn a_key(a: &TestService, key: &rapp_wire::Key) {
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    assert_eq!(ipc.call(json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await["ok"], true);
}

async fn a_fp(a: &TestService) -> String {
    ipc_once(&a.svc, a.home.path(), json!({"cmd":"status"})).await["fp"].as_str().unwrap().to_string()
}

fn old_host(a: &TestService) -> Value {
    json!([{"id":a.id,"name":"test-a","password":PASSWORD,"lan":[a_addr(&a.svc).to_string()]}])
}

#[tokio::test]
async fn same_key_host_is_added_over_rapp2() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    let saved = saved_hosts(home.path());
    assert_eq!((&saved[0]["fp"], &saved[0]["password"]), (&json!(a_fp(&a).await), &json!("")), "{saved}");
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    let h = hub.call(json!({"cmd":"hosts"})).await;
    assert_eq!(h["hosts"][0]["fp"], json!(a_fp(&a).await), "{h}");
    assert!(!h.to_string().contains(&key.to_string()));
    open_and_close(&mut hub, &a.id, "lan").await;
    hub.finish().await;
    let log = std::fs::read_to_string(home.path().join("logs/hub.log")).unwrap();
    assert!(!log.contains(&key.to_string()), "key in hub.log");
}

#[tokio::test]
async fn old_host_upgrades_to_rapp2() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &old_host(&a)).unwrap();
    // The stored password is dropped (a legacy one is not the device password): the device must
    // have logged in to be welcomed.
    login(&a, home.path()).await;
    let mut hub = Hub::start(home.path(), a.bins.path());
    let (fp, r) = hub.call_learning_fp(json!({"cmd":"apps","id":a.id}), &a.id).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    assert_eq!(fp, json!(a_fp(&a).await), "the app hears the first fingerprint");
    assert_eq!(saved_hosts(home.path())[0]["fp"], fp);
    wait_log(a.home.path(), "trust", |v| v["result"] == "known").await;
    hub.finish().await;
}

#[tokio::test]
async fn old_host_falls_back_to_password() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &rapp_wire::Key::new_local());
    rapp_net::config::write_json(&home.path().join("hosts.json"), &old_host(&a)).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    assert!(saved_hosts(home.path())[0].get("fp").is_none());
    hub.finish().await;
}

/// A whose `paired.json` already lists the hub's device in `hub_home`, so a hello is welcomed.
async fn service_pairing(hub_home: &std::path::Path) -> TestService {
    let (home, bins) = (tempfile::tempdir().unwrap(), bins());
    service_json(home.path());
    let b = rapp_wire::Identity::load_or_create(hub_home, "device").unwrap();
    let paired = json!([{"fp": b.fp.to_string(), "name": "b", "since": "2026-01-01T00:00:00Z"}]);
    std::fs::write(home.path().join("paired.json"), paired.to_string()).unwrap();
    let svc = start_service(home.path(), bins.path(), Duration::from_secs(60)).await;
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    TestService { svc, home, bins, id }
}

fn host_with_fp(a: &TestService, fp: &str) -> Value {
    json!([{"id":a.id,"name":"test-a","password":PASSWORD,"lan":[a_addr(&a.svc).to_string()],"fp":fp}])
}

#[tokio::test]
async fn known_host_never_falls_back() {
    let home = tempfile::tempdir().unwrap();
    let a = service_pairing(home.path()).await;
    rapp_net::config::write_json(&home.path().join("hosts.json"), &host_with_fp(&a, &"ab".repeat(32))).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r, json!({"event":"error","error":"host key mismatch"}));
    hub.finish().await;
    let log = log_events(a.home.path());
    assert!(!log.iter().any(|v| v["ev"] == "request" || v["ev"] == "auth_fail"), "{log:?}");
    assert_eq!(saved_hosts(home.path())[0]["fp"], json!("ab".repeat(32)));
}

#[tokio::test]
async fn changed_host_key_relearned_with_key() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    let old = "ab".repeat(32);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &host_with_fp(&a, &old)).unwrap();
    login(&a, home.path()).await;
    let mut hub = Hub::start(home.path(), a.bins.path());
    let (heard, r) = hub.call_learning_fp(json!({"cmd":"apps","id":a.id}), &a.id).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    let fp = a_fp(&a).await;
    assert_eq!(heard, json!(fp), "the app hears the new fingerprint, not the old one");
    assert_eq!(saved_hosts(home.path())[0]["fp"], json!(fp));
    hub.finish().await;
    let ev = read_log(home.path(), "hub.log").into_iter().find(|v| v["ev"] == "host_key_changed").expect("logged");
    assert_eq!((&ev["id"], &ev["old"], &ev["new"]), (&json!(a.id), &json!(old), &json!(fp)), "{ev}");
}

#[tokio::test]
async fn bare_id_without_relay() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &rapp_wire::Key::new_local());
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r, json!({"event":"error","error":"relay not set: add the host as id@ip"}));
    assert!(!home.path().join("hosts.json").exists());
    hub.finish().await;
}

#[tokio::test]
async fn old_hub_reads_new_hosts_json() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD})).await;
    hub.finish().await;
    // The pre-change `Host` is `{id, name, password, #[serde(default)] lan}`: every one of those
    // must still be present with its old type; `fp` is the only addition.
    let h = &saved_hosts(home.path())[0];
    let strings = ["id", "name", "password"].iter().all(|k| h[k].is_string());
    assert!(strings && h["lan"].is_array() && h["password"] == "", "{h}");
}

#[tokio::test]
async fn same_identity_as_service() {
    // The hub and the service share one home: one device key.
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    hub_key(a.home.path(), &key);
    let mut hub = Hub::start(a.home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    // Its own key is welcome as it is: nothing is added to the paired list.
    let fp = a_fp(&a).await;
    wait_log(a.home.path(), "trust", |v| v["fp"] == fp.as_str() && v["result"] == "known").await;
    assert!(!a.home.path().join("paired.json").exists());
    hub.finish().await;
}

#[tokio::test]
async fn refusing_host_halts_quiet_probes() {
    // A knows no key and has not paired this hub: it refuses the hello, and the probe must not repeat it.
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &rapp_wire::Key::new_local());
    rapp_net::config::write_json(&home.path().join("hosts.json"), &host_with_fp(&a, &"ab".repeat(32))).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(100));
    next_presence(&mut hub, &a.id, false).await;
    wait_log(a.home.path(), "trust", |v| v["result"] == "refused").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let refused = log_events(a.home.path()).iter().filter(|v| v["ev"] == "trust" && v["result"] == "refused").count();
    assert_eq!(refused, 1, "probes kept knocking");
    hub.finish().await;
}

// ---- reaching a host by bare ID through the relay (relay device plan 2a, Task 7) ----

#[tokio::test]
async fn bare_id_over_relay() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    let saved = saved_hosts(home.path());
    assert_eq!(saved, json!([{"id":a.id,"name":"test-a","password":"","lan":["127.0.0.1:1"],"fp":a_fp(&a).await}]));
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("relay"), &apps()), "{r}");
    // Open: bytes pass both ways (the fake client checks the echo), and A sees the relay path.
    let r = hub.call(json!({"cmd":"open","id":a.id,"app":"com.example.echo"})).await;
    assert_eq!((&r["event"], &r["path"]), (&json!("opened"), &json!("relay")), "{r}");
    let mut ipc = Ipc::open(&a.svc, a.home.path()).await;
    let st = wait_status(&mut ipc, |s| s["sessions"][0]["path"] == "relay").await;
    assert_eq!(st["sessions"][0]["path"], "relay");
    tokio::time::sleep(Duration::from_millis(300)).await;
    hub.send(json!({"cmd":"close","sid":r["sid"]})).await;
    assert_eq!(hub.next().await, json!({"event":"closed","sid":r["sid"],"reason":"echo ok"}));
    hub.finish().await;
}

#[tokio::test]
async fn bare_id_prefers_lan() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, None).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "host_added", "{r}");
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    open_and_close(&mut hub, &a.id, "lan").await;
    hub.finish().await;
    assert_eq!(rig.streams(), 0, "the relay carried a stream");
}

#[tokio::test]
async fn relay_errors_pass_through() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":"987654321","password":PASSWORD})).await;
    assert_eq!(r, json!({"event":"error","error":"unknown id"}));
    assert!(!home.path().join("hosts.json").exists());
    assert_eq!(hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await["event"], "host_added");
    a.svc.stop();
    // The relay learns A is gone a moment after.
    let deadline = tokio::time::Instant::now() + WAIT;
    loop {
        let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
        if r == json!({"event":"error","error":"offline"}) {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "{r}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    hub.finish().await;

    let b = rapp_wire::Key { relay: rig.key.relay, root: [9u8; 16] };
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &b);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r, json!({"event":"error","error":"bad key"}));
    hub.finish().await;

    let b = rapp_wire::Key { relay: Some([7u8; 16]), root: rig.key.root };
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &b);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r, json!({"event":"error","error":"relay identity mismatch"}));
    hub.finish().await;
}

#[tokio::test]
async fn presence_over_relay_uses_connect() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    assert_eq!(hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await["event"], "host_added");
    hub.finish().await;
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(100));
    next_presence(&mut hub, &a.id, true).await;
    // Let the relay settle its counts, then watch several probe ticks.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = rig.streams();
    for _ in 0..4 {
        next_presence(&mut hub, &a.id, true).await;
    }
    assert_eq!(rig.streams(), before, "a probe opened a relay stream");
    a.svc.stop();
    next_presence(&mut hub, &a.id, false).await;
    hub.finish().await;
}

#[tokio::test]
async fn secrets_not_logged() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    assert_eq!(hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await["event"], "host_added");
    assert_eq!(hub.call(json!({"cmd":"apps","id":a.id})).await["path"], "relay");
    open_and_close(&mut hub, &a.id, "relay").await;
    hub.finish().await;
    let wrong = rapp_wire::Key { relay: rig.key.relay, root: [9u8; 16] };
    let other = tempfile::tempdir().unwrap();
    hub_relay(other.path(), &rig.addr, &wrong);
    let mut hub = Hub::start(other.path(), a.bins.path());
    hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await;
    hub.finish().await;

    let mut secrets = vec![];
    for k in [&rig.key, &wrong] {
        secrets.push(k.to_string());
        secrets.push(k.trust().iter().map(|b| format!("{b:02x}")).collect::<String>());
    }
    let mut dirs = vec![home.path().join("logs"), a.home.path().join("logs"), rig.data.path().to_path_buf()];
    let mut seen = 0;
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if let Ok(text) = std::fs::read_to_string(&p) {
                seen += 1;
                for s in &secrets {
                    // The relay's registry keeps the join hash, never the key; logs keep neither.
                    assert!(!text.contains(s.as_str()), "secret in {}", p.display());
                }
            }
        }
    }
    assert!(seen >= 4, "searched too few files: {seen}");
}

#[tokio::test]
async fn changed_relay_settings_redial() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    assert_eq!(hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD})).await["event"], "host_added");
    assert_eq!(hub.call(json!({"cmd":"apps","id":a.id})).await["path"], "relay");
    // A new key (here with another relay half) in service.json takes effect on the next request, without a restart.
    hub_relay(home.path(), &rig.addr, &rapp_wire::Key { relay: Some([7u8; 16]), root: rig.key.root });
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!(r, json!({"event":"error","error":"relay identity mismatch"}));
    hub_relay(home.path(), &rig.addr, &rig.key);
    assert_eq!(hub.call(json!({"cmd":"apps","id":a.id})).await["path"], "relay");
    hub.finish().await;
}

#[tokio::test]
async fn dead_relay_does_not_delay_lan() {
    // The relay address answers nothing (its dial would wait out the 10 s timeout); A is on its LAN.
    let a = service().await;
    let mut key = rapp_wire::Key::new_local();
    key.relay = Some([7u8; 16]);
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    assert_eq!(hub.call(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD})).await["event"], "host_added");
    hub.finish().await;
    let hole = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    hub_relay(home.path(), &hole.local_addr().unwrap().to_string(), &key);
    let mut hub = Hub::start(home.path(), a.bins.path());
    let start = std::time::Instant::now();
    let r = hub.call(json!({"cmd":"apps","id":a.id})).await;
    assert_eq!((&r["path"], &r["apps"]), (&json!("lan"), &apps()), "{r}");
    assert!(start.elapsed() < Duration::from_secs(2), "LAN waited for the relay: {:?}", start.elapsed());
    hub.finish().await;
}

// ---- final review fixes (relay device plan 2a) ----

/// The relay counts every `unknown id` against the device that asked and locks it out after five.
/// Offline hosts that only ever had LAN addresses (0.5.5 hosts) must not cost a lookup on each
/// probe, and one the relay does not know costs one, not one per probe.
#[tokio::test]
async fn offline_lan_hosts_do_not_lock_the_hub_out_of_the_relay() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    // Port 0 fails at once: the hosts are offline without each probe waiting out LAN_WAIT.
    let mut saved: Vec<Value> = (1..=5)
        .map(|i| json!({"id": format!("10000000{i}"), "name": "old", "password": "pw", "lan": ["127.0.0.1:0"]}))
        .collect();
    saved.push(json!({"id": "100000009", "name": "gone", "password": "", "lan": []}));
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(100));
    for _ in 0..4 {
        next_presence(&mut hub, "100000009", false).await;
    }
    hub.send(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":1})).await;
    assert_eq!(reply(&mut hub).await, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    next_presence(&mut hub, "100000001", false).await; // still probed
    assert_eq!(relay_connects(&rig, "unknown id"), 1, "lookups the relay counted as failures");
    // The user acting on the host the relay did not know asks again. The relay says `unknown id`; the hub keeps that
    // word first and says what it means (security patrol spec §7.3), and as the relay never knew this ID in this run it
    // does not say the ID is gone: the app shows 「连不上：对方可能关机了，也可能这个 ID 已经不在了」.
    hub.send(json!({"cmd":"apps","id":"100000009","req":2})).await;
    assert_eq!(reply(&mut hub).await, json!({"event":"error","error":UNKNOWN_ID,"req":2}));
    hub.finish().await;
    assert_eq!(relay_connects(&rig, "unknown id"), 2);
}

/// A host with LAN addresses that the relay does not know reads `unknown id`, not offline (security patrol spec
/// §7.3): the relay counts each such answer against this device, so the app and hub.log must see it as what it is.
/// Earlier it read `offline: no LAN address answered`, which hid a device that kept asking about a gone ID.
#[tokio::test]
async fn offline_lan_host_unknown_to_the_relay_reads_unknown_id() {
    let rig = RelayRig::start().await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &rig.addr, &rig.key);
    let saved = json!([{"id":"100000001","name":"n","password":"","lan":["127.0.0.1:0"],"fp":"ab".repeat(32)}]);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &saved).unwrap();
    let bins = bins();
    let mut hub = Hub::start(home.path(), bins.path());
    let r = hub.call(json!({"cmd":"apps","id":"100000001"})).await;
    // Not `ID_GONE`: the relay never knew this ID in this run, so the hub cannot tell off from gone.
    assert_eq!(r, json!({"event":"error","error":UNKNOWN_ID}));
    hub.finish().await;
}

/// A host that refuses this device's hello but takes its password (it has no key, B has one) is
/// reached over `rapp/1`; presence keeps following it.
#[tokio::test]
async fn refused_hello_with_password_fallback_keeps_presence() {
    let a = service().await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &rapp_wire::Key::new_local());
    rapp_net::config::write_json(&home.path().join("hosts.json"), &old_host(&a)).unwrap();
    let mut hub = Hub::start_with_presence(home.path(), a.bins.path(), Duration::from_millis(100));
    next_presence(&mut hub, &a.id, true).await;
    next_presence(&mut hub, &a.id, true).await;
    a.svc.stop();
    next_presence(&mut hub, &a.id, false).await;
    hub.finish().await;
}

/// `set_home` moves everything read from the home: the device identity and the relay and key.
#[tokio::test]
async fn set_home_switches_identity_and_relay_settings() {
    let rig = RelayRig::start().await;
    let a = a_on_relay(&rig, Some(vec!["127.0.0.1:1".into()])).await;
    let (home1, home2) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    hub_key(home1.path(), &rapp_wire::Key::new_local());
    hub_relay(home2.path(), &rig.addr, &rig.key);
    let new_id = rapp_wire::Identity::load_or_create(home2.path(), "device").unwrap();
    let mut hub = Hub::start(home1.path(), a.bins.path());
    let old_id = rapp_wire::Identity::load_or_create(home1.path(), "device").unwrap();
    assert_ne!(old_id.fp, new_id.fp);
    assert_eq!(
        hub.call(json!({"cmd":"set_home","dir":home2.path(),"req":1})).await,
        json!({"event":"home_set","req":1})
    );
    let r = hub.call(json!({"cmd":"add_host","id":a.id,"password":PASSWORD,"req":2})).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":2}));
    hub.finish().await;
    let paired: Value = serde_json::from_slice(&std::fs::read(a.home.path().join("paired.json")).unwrap()).unwrap();
    let fps: Vec<&Value> = paired.as_array().unwrap().iter().map(|p| &p["fp"]).collect();
    assert_eq!(fps, [&json!(new_id.fp.to_string())], "A paired the device of the new home only");
    assert_eq!(saved_hosts(home2.path())[0]["id"], json!(a.id));
}

/// Adding a host again by `id@ip` after its device key changed logs the change, hex only.
#[tokio::test]
async fn re_adding_a_host_with_a_new_key_logs_host_key_changed() {
    let a = service().await;
    let key = rapp_wire::Key::new_local();
    a_key(&a, &key).await;
    let home = tempfile::tempdir().unwrap();
    hub_key(home.path(), &key);
    let old = "ab".repeat(32);
    rapp_net::config::write_json(&home.path().join("hosts.json"), &host_with_fp(&a, &old)).unwrap();
    let mut hub = Hub::start(home.path(), a.bins.path());
    let (heard, r) = hub.call_learning_fp(json!({"cmd":"add_host","id":at(&a),"password":PASSWORD,"req":1}), &a.id).await;
    assert_eq!(r, json!({"event":"host_added","id":a.id,"name":"test-a","req":1}));
    let fp = a_fp(&a).await;
    assert_eq!(heard, json!(fp));
    assert_eq!(saved_hosts(home.path())[0]["fp"], json!(fp));
    hub.finish().await;
    let ev = read_log(home.path(), "hub.log").into_iter().find(|v| v["ev"] == "host_key_changed").expect("logged");
    assert_eq!((&ev["id"], &ev["old"], &ev["new"]), (&json!(a.id), &json!(old), &json!(fp)), "{ev}");
    let log = std::fs::read_to_string(home.path().join("logs/hub.log")).unwrap();
    assert!(!log.contains(&key.to_string()), "key in hub.log");
}

/// A relay that takes the connection but never answers a request: lookups must time out.
async fn silent_relay() -> (quinn::Endpoint, rapp_wire::Key, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let id = rapp_wire::Identity::load_or_create(dir.path(), "relay").unwrap();
    let cfg = rapp_wire::tls::server_config(&id, rapp_wire::tls::ALPN_RELAY, 16).unwrap();
    let ep = quinn::Endpoint::server(cfg, "127.0.0.1:0".parse().unwrap()).unwrap();
    let accept = ep.clone();
    tokio::spawn(async move {
        while let Some(incoming) = accept.accept().await {
            tokio::spawn(async move {
                let Ok(conn) = incoming.await else { return };
                let mut held = vec![];
                while let Ok(s) = conn.accept_bi().await {
                    held.push(s); // read nothing, answer nothing
                }
            });
        }
    });
    (ep, rapp_wire::Key::new_for_relay(&id.fp), dir)
}

#[tokio::test]
async fn silent_relay_does_not_hang_add_by_id() {
    let (ep, key, _dir) = silent_relay().await;
    let home = tempfile::tempdir().unwrap();
    hub_relay(home.path(), &ep.local_addr().unwrap().to_string(), &key);
    let bins = bins();
    let mut hub = Hub::start(home.path(), bins.path());
    let start = std::time::Instant::now();
    let r = hub.call(json!({"cmd":"add_host","id":"100000001","password":PASSWORD})).await;
    assert_eq!(r, json!({"event":"error","error":"relay unreachable: timed out"}));
    assert!(start.elapsed() < Duration::from_secs(8), "{:?}", start.elapsed());
    hub.finish().await;
}
