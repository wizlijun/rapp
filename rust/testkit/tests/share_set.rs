//! Port sharing 1.5: another device lists and sets this device's share table over `rapp/2`.

mod common;
use common::sharing::*;
use common::*;

use rapp_net::quic::ALPN_PEER;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::io::AsyncReadExt;

const WARN: &str = "分享这个端口，等于把这台机器能到的网络也交出去";

fn fp_hex(b: u8) -> String {
    rapp_wire::Fp([b; 32]).to_string()
}

fn saved(home: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(home.join("shares.json")).unwrap()).unwrap()
}

fn saved_port(home: &Path, port: u16) -> Value {
    saved(home).as_array().unwrap().iter().find(|s| s["port"] == port).cloned().unwrap_or(Value::Null)
}

/// `ask`, keeping only the reply.
async fn say(a: &TestService, key: &rapp_wire::Key, b: &Visitor, request: Value) -> Value {
    ask(a, key, b, request).await.0
}

#[tokio::test]
async fn shares_is_the_whole_table_and_known_is_paired_json() {
    let (p, q) = (5001u16, 5002u16);
    let b = visitor();
    let x = fp_hex(7);
    let (a, key) = sharing(json!([{"port": p, "allow": [x]}, {"port": q}])).await;
    let r = say(&a, &key, &b, json!({"op":"shares"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let shares = r["shares"].as_array().unwrap();
    assert_eq!(shares.len(), 2, "{r}");
    assert_eq!(shares[0], json!({"port": p, "note": "", "allow": [{"fp": x, "name": ""}], "listening": false, "proto": "http", "proto_auto": true}));
    assert_eq!(shares[1]["port"], q);
    assert_eq!(shares[1]["allow"], json!([]));
    assert!(r["known"].as_array().unwrap().contains(&json!({"fp": b.id.fp.to_string(), "name": "test-b"})), "{r}");
    let r = say(&a, &key, &b, json!({"op":"list_shares"})).await;
    assert_eq!(r, json!({"ok":true,"lease":true,"shares":[{"port": q, "proto": "http"}]}));
}

#[tokio::test]
async fn shares_says_what_is_listening() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let r = say(&a, &key, &visitor(), json!({"op":"shares"})).await;
    assert_eq!(r["shares"][0]["listening"], true, "{r}");
}

#[tokio::test]
async fn a_remote_share_is_saved_and_says_who() {
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    let r = say(&a, &key, &b, json!({"op":"share","ports":[5001],"note":"jupyter"})).await;
    assert_eq!(r, json!({"ok":true,"shared":[{"port":5001,"proto":"http","proto_auto":true}]}));
    assert_eq!(saved_port(a.home.path(), 5001), json!({"port":5001,"note":"jupyter"}));
    let short = b.id.fp.short();
    let l = wait_log(a.home.path(), "share", |v| v["port"] == 5001).await;
    assert_eq!((&l["by"], &l["name"]), (&json!(short), &json!("test-b")), "{l}");
    let r = say(&a, &key, &b, json!({"op":"share","ports":[22]})).await;
    assert_eq!(r["shared"][0]["warn"], WARN, "{r}");
}

#[tokio::test]
async fn sharing_again_without_allow_keeps_it() {
    let x = fp_hex(7);
    let (a, key) = sharing(json!([{"port": 5001, "allow": [x]}])).await;
    let b = visitor();
    let r = say(&a, &key, &b, json!({"op":"share","ports":[5001],"note":"n"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_port(a.home.path(), 5001), json!({"port":5001,"note":"n","allow":[x]}));
    let r = say(&a, &key, &b, json!({"op":"share","ports":[5001],"allow":[]})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_port(a.home.path(), 5001), json!({"port":5001,"note":"n"}));
}

#[tokio::test]
async fn a_remote_share_leaves_raw_alone() {
    let (a, key) = sharing(json!([{"port": 5001, "raw": true}])).await;
    let b = visitor();
    say(&a, &key, &b, json!({"op":"share","ports":[5001],"note":"n"})).await;
    assert_eq!(saved_port(a.home.path(), 5001), json!({"port":5001,"note":"n","raw":true}));
    say(&a, &key, &b, json!({"op":"share","ports":[5001],"raw":false})).await;
    assert_eq!(saved_port(a.home.path(), 5001)["raw"], true);
}

#[tokio::test]
async fn a_remote_unshare_cuts_the_forward() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (b, c) = (visitor(), visitor());
    let (r, mut s, _conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
    let r = say(&a, &key, &b, json!({"op":"unshare","port":port})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    let mut buf = [0u8; 8];
    let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf)).await.expect("ends within 2 s");
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
    let (r, _, _conn2) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":false,"error":"not shared"}));
    let l = wait_log(a.home.path(), "unshare", |v| v["port"] == port).await;
    assert_eq!(l["by"], b.id.fp.short(), "{l}");
    let r = say(&a, &key, &b, json!({"op":"unshare","port":port})).await;
    assert_eq!(r, json!({"ok":true,"was":false}));
}

#[tokio::test]
async fn narrowing_allow_cuts_the_one_left_out() {
    let (port, _echo) = echo().await;
    let (a, key) = sharing_ports(&[port]).await;
    let (b, c) = (visitor(), visitor());
    let (r, mut s, _conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
    let r = say(&a, &key, &b, json!({"op":"share","ports":[port],"allow":[b.id.fp.to_string()]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut buf = [0u8; 8];
    let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf)).await.expect("ends within 2 s");
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
    let (r, _, _conn2) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));
}

#[tokio::test]
async fn the_password_connection_cannot_set() {
    let (a, _key) = sharing(json!([{"port": 5001}])).await;
    let before = std::fs::read(a.home.path().join("shares.json")).unwrap();
    let ep = b_endpoint();
    let conn = dial(&ep, a_addr(&a.svc), ALPN_PEER).await;
    let r = req(&conn, json!({"op":"auth","password":PASSWORD,"name":"old-b"})).await;
    assert_eq!(r["ok"], true, "{r}");
    let nope = json!({"ok":false,"error":"not supported"});
    assert_eq!(req(&conn, json!({"op":"shares"})).await, nope);
    assert_eq!(req(&conn, json!({"op":"share","ports":[5002]})).await, nope);
    assert_eq!(req(&conn, json!({"op":"unshare","port":5001})).await, nope);
    assert_eq!(std::fs::read(a.home.path().join("shares.json")).unwrap(), before);
    for op in ["shares", "share", "unshare"] {
        let l = wait_log(a.home.path(), "share_refused", |v| v["op"] == op).await;
        assert_eq!(l["reason"], "not supported", "{l}");
    }
}

#[tokio::test]
async fn the_65th_port_is_limit_and_nothing_changes() {
    let table: Vec<Value> = (6001..6065).map(|p| json!({"port": p})).collect();
    let (a, key) = sharing(Value::Array(table)).await;
    let b = visitor();
    let file = a.home.path().join("shares.json");
    let before = std::fs::read(&file).unwrap();
    let r = say(&a, &key, &b, json!({"op":"share","ports":[7000]})).await;
    assert_eq!(r, json!({"ok":false,"error":"limit"}));
    let l = wait_log(a.home.path(), "share_refused", |v| v["reason"] == "limit").await;
    assert_eq!((&l["op"], &l["by"]), (&json!("share"), &json!(b.id.fp.short())), "{l}");
    assert_eq!(std::fs::read(&file).unwrap(), before);
    let r = say(&a, &key, &b, json!({"op":"share","ports":[6001,7000],"note":"x"})).await;
    assert_eq!(r, json!({"ok":false,"error":"limit"}));
    assert_eq!(std::fs::read(&file).unwrap(), before);
    assert_eq!(saved_port(a.home.path(), 6001), json!({"port":6001}));
}

#[tokio::test]
async fn bad_values() {
    let (a, key) = start_sharing(|_| {}).await;
    let b = visitor();
    let bad_port = json!({"ok":false,"error":"bad port"});
    for ports in [json!([0]), json!([70000]), json!(["x"]), json!([]), Value::Null] {
        let r = say(&a, &key, &b, json!({"op":"share","ports":ports})).await;
        assert_eq!(r, bad_port, "ports {ports}");
    }
    assert_eq!(say(&a, &key, &b, json!({"op":"share"})).await, bad_port);
    assert_eq!(say(&a, &key, &b, json!({"op":"unshare","port":0})).await, bad_port);
    assert_eq!(say(&a, &key, &b, json!({"op":"unshare"})).await, bad_port);
    let bad_allow = json!({"ok":false,"error":"bad allow"});
    // A name, a short prefix, a non-hex string of 64 characters, a number, a string.
    for allow in [json!(["mini"]), json!(["abababab"]), json!(["z".repeat(64)]), json!([7]), json!("x")] {
        let r = say(&a, &key, &b, json!({"op":"share","ports":[5001],"allow":allow})).await;
        assert_eq!(r, bad_allow, "allow {allow}");
        // The same A still answers on a new stream.
        assert_eq!(say(&a, &key, &b, json!({"op":"ping"})).await["ok"], true);
    }
    assert!(!a.home.path().join("shares.json").exists());
    let r = say(&a, &key, &b, json!({"op":"share","ports":[5001],"allow":[fp_hex(9)]})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_port(a.home.path(), 5001)["allow"], json!([fp_hex(9)]));
}

/// Services A and B that trust each other (the same key); B's `hosts.json` has A's LAN address.
async fn a_and_b() -> (TestService, TestService, String) {
    let (a, b, me, _) = a_and_b_key().await;
    (a, b, me)
}

/// `a_and_b`, and the key they trust each other with.
async fn a_and_b_key() -> (TestService, TestService, String, rapp_wire::Key) {
    let (a, key) = start_sharing(|_| {}).await;
    let (b, _) = start_sharing_ports(|_| {}, (29400, 10)).await;
    let r = ipc_once(&b.svc, b.home.path(), json!({"cmd":"set_relay","relay":"","key":key.to_string()})).await;
    assert_eq!(r["ok"], true, "{r}");
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();
    login(&a, b.home.path()).await;
    let me = ipc_once(&b.svc, b.home.path(), json!({"cmd":"status"})).await["fp"].as_str().unwrap().to_string();
    (a, b, me, key)
}

async fn b_ipc(b: &TestService, cmd: Value) -> Value {
    ipc_once(&b.svc, b.home.path(), cmd).await
}

#[tokio::test]
async fn b_lists_and_sets_a_through_its_own_ipc() {
    let (a, b, me) = a_and_b().await;
    let p = 5101u16;
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[p],"note":"n"})).await;
    assert_eq!(r, json!({"ok":true,"shared":[{"port":p,"proto":"http","proto_auto":true}]}));
    assert_eq!(saved_port(a.home.path(), p)["port"], p);

    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!((r["id"].as_str(), r["me"].as_str()), (Some(a.id.as_str()), Some(me.as_str())), "{r}");
    let row = &r["shares"][0];
    let here = format!("http://localhost:{}", row["local"]);
    assert!(row["local"].is_u64() && row.get("url").is_none(), "{r}");
    assert_eq!((&row["addr"], &row["web"], &row["mine"], &row["note"]), (&json!(here), &json!(true), &json!(true), &json!("n")), "{r}");
    assert_eq!(r["known"][0], json!({"fp": me, "name": "本机"}), "{r}");

    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[22]})).await;
    assert_eq!(r["shared"][0]["warn"], WARN, "{r}");
    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    let ssh = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == 22).unwrap();
    assert_eq!((&ssh["addr"], &ssh["web"]), (&json!(format!("ssh -p {} localhost", ssh["local"])), &json!(false)), "{r}");

    let x = fp_hex(9);
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[p],"allow":[x]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    let row = r["shares"].as_array().unwrap().iter().find(|s| s["port"] == p).unwrap();
    assert_eq!(row["mine"], false, "{r}");
    assert_eq!(row["allow"], json!([{"fp": x, "name": &x[..8]}]), "{r}");

    let r = b_ipc(&b, json!({"cmd":"unshare","to":a.id,"port":p})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
}

#[tokio::test]
async fn to_this_device_is_local() {
    let (a, _) = start_sharing(|_| {}).await;
    let p = 5102u16;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","to":a.id,"ports":[p]})).await;
    assert_eq!(r["shared"], json!([{"port": p, "proto": "http", "proto_auto": true, "addr": ""}]), "{r}");
    let log = log_events(a.home.path());
    for l in log.iter().filter(|l| l["ev"] == "share") {
        assert_eq!(l["by"], "local", "{l}");
    }
}

#[tokio::test]
async fn an_offline_device_is_offline_within_the_wait() {
    let (_, b, _) = a_and_b().await;
    let began = std::time::Instant::now();
    let r = b_ipc(&b, json!({"cmd":"shares","to":"999999999"})).await;
    assert_eq!(r, json!({"ok":false,"error":"offline"}));
    assert!(began.elapsed() < Duration::from_secs(7), "{:?}", began.elapsed());
}

/// `rapp-cli`, built next to the other programs of this test run (bounded, like forward.rs).
fn cli_bin() -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_BIN_EXE_fake-rapp-host")).parent().unwrap().to_path_buf();
    let mut build = std::process::Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    build.args(["build", "-p", "rapp-cli", "--quiet"]);
    if dir.file_name().is_some_and(|n| n == "release") {
        build.arg("--release");
    }
    assert!(build.status().expect("cargo starts").success(), "cargo build -p rapp-cli failed");
    dir.join("rapp-cli")
}

#[tokio::test]
async fn the_cli_still_prints_the_same() {
    let x = fp_hex(9);
    let entry = json!([{"fp": x, "name": "mini", "since": "2026-11-15T00:00:00Z"}]);
    let (a, _) = start_sharing(|home| std::fs::write(home.join("paired.json"), entry.to_string()).unwrap()).await;
    let p = 5103u16;
    let r = ipc_once(&a.svc, a.home.path(), json!({"cmd":"share","ports":[p],"allow":["mini"]})).await;
    assert_eq!(r["ok"], true, "{r}");

    let local = tempfile::tempdir().unwrap();
    let token = std::fs::read_to_string(a.home.path().join("ipc.token")).unwrap();
    std::fs::write(local.path().join("ipc.token"), token.trim()).unwrap();
    std::fs::write(local.path().join("service.json"), json!({"ipc_port": a.svc.ipc_port}).to_string()).unwrap();
    let run = |args: &'static [&'static str]| {
        let (bin, dir) = (cli_bin(), local.path().to_path_buf());
        async move {
            let child = tokio::process::Command::new(bin)
                .args(args)
                .env("RAPP_LOCAL", dir)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            tokio::time::timeout(Duration::from_secs(20), child.wait_with_output()).await.expect("the program ends in time").unwrap()
        }
    };
    let out = run(&["share"]).await;
    let want = format!(
        "这台设备：{id}   中继：没有配置\n端口  地址        状态          只给\n{p}  没有空的号  没有服务在听  mini\n",
        id = a.id
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), want, "{}", String::from_utf8_lossy(&out.stderr));
}

// ---- end to end: three devices, over the LAN and the relay, across a restart (Task 4) ----

/// Writes `data`, finishes writing, and reads the stream to its end.
async fn echo_via(pipe: &mut rapp_conn::Pipe, data: &[u8]) -> Vec<u8> {
    use tokio::io::AsyncWriteExt;
    pipe.write_all(data).await.unwrap();
    pipe.shutdown().await.unwrap();
    read_all(pipe, WAIT).await
}

/// Waits until `s`'s forward ends (the other side closed it).
async fn ends_within_2s(s: &mut rapp_conn::Pipe) {
    let mut buf = [0u8; 8];
    let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf)).await.expect("ends within 2 s");
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
}

#[tokio::test]
async fn set_from_b_forward_from_c() {
    let (port, _echo) = echo().await;
    let (a, b, _, key) = a_and_b_key().await;
    let c = visitor();
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[port]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let (r, mut s, _conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
    assert_eq!(echo_via(&mut s, b"hello").await, b"hello");
}

#[tokio::test]
async fn set_through_the_relay() {
    let rig = RelayRig::start().await;
    let (port, _echo) = echo().await;
    // Neither registers a LAN address and B has no hosts.json: B can only reach A through the relay.
    let a = a_on_relay_ports(&rig, Some(vec![]), (0, 0)).await;
    let b = a_on_relay(&rig, Some(vec![])).await;
    login(&a, b.home.path()).await;
    assert!(!b.home.path().join("hosts.json").exists());
    let before = rig.streams();
    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    assert_eq!((&r["ok"], &r["shares"]), (&json!(true), &json!([])), "{r}");
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[port],"note":"relayed"})).await;
    assert_eq!(r, json!({"ok":true,"shared":[{"port":port,"proto":"tcp","proto_auto":true}]}));
    assert_eq!(saved_port(a.home.path(), port), json!({"port":port,"note":"relayed","proto":"tcp"}));
    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    assert_eq!((&r["shares"][0]["port"], &r["shares"][0]["note"]), (&json!(port), &json!("relayed")), "{r}");
    // The relay records a stream when it ends, and B's requests share one channel: close it first.
    b.svc.stop();
    let deadline = tokio::time::Instant::now() + WAIT;
    while rig.streams() <= before {
        assert!(tokio::time::Instant::now() < deadline, "nothing went through the relay");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn a_restart_keeps_what_was_set_remotely() {
    let (port, _echo) = echo().await;
    let (mut a, b, _, key) = a_and_b_key().await;
    let c = visitor();
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[port],"note":"n"})).await;
    assert_eq!(r["ok"], true, "{r}");

    a.svc.stop();
    a.svc = start_service(a.home.path(), a.bins.path(), Duration::from_secs(60)).await;
    // A's LAN port changed: B is told the new address.
    let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
    std::fs::write(b.home.path().join("hosts.json"), hosts.to_string()).unwrap();

    let r = b_ipc(&b, json!({"cmd":"shares","to":a.id})).await;
    assert_eq!(r["ok"], true, "{r}");
    let row = &r["shares"][0];
    assert_eq!((&row["port"], &row["note"], &row["listening"]), (&json!(port), &json!("n"), &json!(true)), "{r}");
    let (r, mut s, _conn) = forward(&a, &key, &c, port).await;
    assert_eq!(r, json!({"ok":true}));
    assert_eq!(echo_via(&mut s, b"again").await, b"again");
}

#[tokio::test]
async fn remote_unshare_and_narrowing_cut_c() {
    let ((p, _e1), (q, _e2)) = (echo().await, echo().await);
    let (a, b, me, key) = a_and_b_key().await;
    let c = visitor();
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[p,q]})).await;
    assert_eq!(r["ok"], true, "{r}");

    // Narrowing P to B alone cuts C's forward, and C is no longer allowed in.
    let (r, mut sp, _cp) = forward(&a, &key, &c, p).await;
    assert_eq!(r, json!({"ok":true}));
    let r = b_ipc(&b, json!({"cmd":"share","to":a.id,"ports":[p],"allow":[me]})).await;
    assert_eq!(r["ok"], true, "{r}");
    ends_within_2s(&mut sp).await;
    let (r, _, _c2) = forward(&a, &key, &c, p).await;
    assert_eq!(r, json!({"ok":false,"error":"not allowed"}));

    // Unsharing Q cuts C's forward, and Q is gone.
    let (r, mut sq, _cq) = forward(&a, &key, &c, q).await;
    assert_eq!(r, json!({"ok":true}));
    let r = b_ipc(&b, json!({"cmd":"unshare","to":a.id,"port":q})).await;
    assert_eq!(r, json!({"ok":true,"was":true}));
    ends_within_2s(&mut sq).await;
    let (r, _, _c3) = forward(&a, &key, &c, q).await;
    assert_eq!(r, json!({"ok":false,"error":"not shared"}));
}
