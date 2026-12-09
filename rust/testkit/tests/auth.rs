//! `rapp auth` (auth spec): the vault's side and the receiving side over the IPC and `rapp/2`, with a fake vault.

mod common;
use common::sharing::*;
use common::*;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// The pass: must be in no log and no output.
const PASS: &str = "aoc_test_not_a_real_pass";
const CA: &str = "-----BEGIN CERTIFICATE-----\nVAULTCA\n-----END CERTIFICATE-----\n";
const WEEK: u64 = 7 * 86_400;

fn env_of(ports: &[u16]) -> String {
    let mut env = "SSL_CERT_FILE={dir}/roots-plus.pem\n".to_string();
    for (i, p) in ports.iter().enumerate() {
        env.push_str(&format!("PROXY_{i}=http://x:{PASS}@{{vault:{p}}}\n"));
    }
    env
}

static NEXT: AtomicU16 = AtomicU16::new(29_400);
thread_local! {
    /// The share numbers of this test's devices: a test runs on a thread of its own.
    static FIRST: u16 = NEXT.fetch_add(10, Ordering::SeqCst);
}

/// A device named `name`. It leaves its share numbers to the other devices of the test, which run on the same machine.
async fn device(name: &str, key: &rapp_wire::Key) -> TestService {
    device_with(name, key, |_| {}).await
}

/// `device`, with `more` run on its home before it starts.
async fn device_with(name: &str, key: &rapp_wire::Key, more: impl FnOnce(&Path)) -> TestService {
    let first = FIRST.with(|f| *f);
    let cfg = json!({"id": null, "name": name, "password": PASSWORD, "port": 0, "ipc_port": 0, "key": key.to_string()});
    let prepare = |h: &Path| {
        rapp_net::config::write_json(&h.join("service.json"), &cfg).unwrap();
        more(h)
    };
    start_sharing_opts(prepare, (first, 10), false, Some(key.to_string().parse().unwrap())).await.0
}

/// `b` has `a` on its list, and has logged in there with the password.
#[cfg(unix)]
async fn knows(b: &TestService, a: &TestService) {
    lists(b.home.path(), &[(a, "jia")]);
    login(a, b.home.path()).await;
}

fn lists(home: &Path, others: &[(&TestService, &str)]) {
    let hosts: Vec<Value> = others.iter().map(|(o, name)| json!({"id": o.id, "name": name, "lan": [a_addr(&o.svc).to_string()]})).collect();
    std::fs::write(home.join("hosts.json"), json!(hosts).to_string()).unwrap();
}

async fn ipc(s: &TestService, cmd: Value) -> Value {
    ipc_once(&s.svc, s.home.path(), cmd).await
}

async fn give(a: &TestService, to: &str, ports: &[u16]) -> Value {
    ipc(a, json!({"cmd":"auth_give","to":to,"env":env_of(ports),"ca":CA,"secs":WEEK})).await
}

async fn get(b: &TestService, from: &TestService) -> Value {
    ipc(b, json!({"cmd":"auth_get","from":from.id})).await
}

fn out(a: &TestService) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(a.home.path().join("auth/out")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    v
}

fn meta(dir: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(dir.join("pack.json")).unwrap()).unwrap()
}

/// The pack in `dir` ran out a second ago.
fn run_out(dir: &Path) {
    let mut m = meta(dir);
    m["until"] = json!(now() - 1);
    std::fs::write(dir.join("pack.json"), m.to_string()).unwrap();
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

async fn allow(a: &TestService, port: u16) -> Option<usize> {
    let r = ipc(a, json!({"cmd":"shares"})).await;
    r["shares"].as_array().unwrap().iter().find(|s| s["port"] == port).map(|s| s["allow"].as_array().unwrap().len())
}

/// What `a` wrote down of passes: (what, device).
async fn log(a: &TestService) -> Vec<(String, String)> {
    let r = ipc(a, json!({"cmd":"auth_log"})).await;
    let text = |v: &Value| v.as_str().unwrap().to_string();
    r["log"].as_array().unwrap().iter().map(|l| (text(&l["what"]), text(&l["device"]))).collect()
}

#[cfg(unix)]
/// Whether the echo behind `addr` (`host:port`) answers.
async fn answers(addr: &str) -> bool {
    let port: u16 = addr.rsplit(':').next().unwrap().parse().unwrap();
    let Ok(mut s) = tokio::net::TcpStream::connect(("127.0.0.1", port)).await else { return false };
    let mut b = [0u8; 2];
    s.write_all(b"hi").await.is_ok() && matches!(tokio::time::timeout(WAIT, s.read_exact(&mut b)).await, Ok(Ok(_))) && &b == b"hi"
}

/// Every file under `dir` that has `text` in it, the packs themselves left out.
fn holding(dir: &Path, text: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for e in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
        if e.is_dir() {
            found.extend(holding(&e, text));
        } else if e.file_name().unwrap() != "env" && String::from_utf8_lossy(&std::fs::read(&e).unwrap_or_default()).contains(text) {
            found.push(e);
        }
    }
    found
}

#[cfg(unix)]
fn mode(p: &Path) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(p).unwrap().permissions()) & 0o777
}

// ---- the vault's side ----

#[tokio::test]
async fn a_pack_is_for_the_device_it_was_given_to() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let (b, c) = (visitor(), visitor());
    for v in [&b, &c] {
        ask(&a, &key, v, json!({"op":"ping"})).await;
    }
    let fp = b.id.fp.to_string();
    let r = give(&a, &fp, &[port]).await;
    assert_eq!((&r["ok"], &r["name"], &r["self"]), (&json!(true), &json!("test-b"), &json!(false)), "{r}");
    let local = r["ports"][0]["local"].as_u64().expect("a share number");
    assert_eq!(allow(&a, port).await, Some(1));
    assert!(ipc(&a, json!({"cmd":"auth_ls"})).await["given"][0].get("fetched").is_none());

    let (got, ..) = ask(&a, &key, &b, json!({"op":"auth_get"})).await;
    let until = got["until"].as_u64().unwrap();
    assert!((now() + WEEK - 60..=now() + WEEK).contains(&until), "{until}");
    assert_eq!(got, json!({"ok":true,"env":env_of(&[port]),"ca":CA,"until":until,"ports":[{"port":port,"local":local}]}));
    let row = ipc(&a, json!({"cmd":"auth_ls"})).await["given"][0].clone();
    assert!(row["fetched"].as_u64().is_some_and(|t| t + 60 > now()), "{row}");

    // Another device that is logged in as well: neither the pack nor the port.
    let (no, ..) = ask(&a, &key, &c, json!({"op":"auth_get"})).await;
    assert_eq!(no, json!({"ok":false,"error":"no pass"}));
    assert_eq!(forward(&a, &key, &c, port).await.0["error"], "not allowed");
    assert_eq!(log(&a).await.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["give", "fetch", "refuse"]);

    #[cfg(unix)]
    {
        let dir = out(&a).remove(0);
        assert_eq!([&a.home.path().join("auth"), &a.home.path().join("auth/out"), &dir].map(|d| mode(d)), [0o700; 3]);
        for f in ["env", "ca.pem", "pack.json"] {
            assert_eq!(mode(&dir.join(f)), 0o600, "{f}");
        }
        assert_eq!(mode(&a.home.path().join("auth/log.jsonl")), 0o600);
    }
    assert_eq!(holding(a.home.path(), PASS), Vec::<PathBuf>::new());
}

#[tokio::test]
async fn a_device_that_never_gave_the_password_gets_nothing() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let b = visitor();
    for to in [b.id.fp.to_string(), "test-b".into(), "123456789".into(), "".into()] {
        assert_eq!(give(&a, &to, &[port]).await, json!({"ok":false,"error":format!("unknown device: {to}"),"known":[]}));
    }
    assert!(!a.home.path().join("auth/out").exists());
    assert_eq!(allow(&a, port).await, None);
    let conn = dial2(a_addr(&a.svc), &b.id).await;
    let mut pipe = hello_and_send_guest(&conn, &b.id, &a.id, &key, json!({"op":"auth_get"})).await.unwrap();
    let r = rapp_net::line::read_json(&mut pipe).await.unwrap();
    assert_eq!(r, json!({"ok":false,"error":"password required"}));
}

#[tokio::test]
async fn what_is_wrong_is_said_and_nothing_is_done() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let ((port, _vault), (everyone, _e)) = (echo().await, echo().await);
    let (b, c) = (visitor(), visitor());
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    let fp = b.id.fp.to_string();
    // Nothing listens on port 1.
    let dead = 1;
    ipc(&a, json!({"cmd":"share","ports":[everyone]})).await;
    let cmd = |more: Value| {
        let mut c = json!({"cmd":"auth_give","to":fp,"env":env_of(&[port]),"ca":CA,"secs":WEEK});
        c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        c
    };
    let big = format!("{}BIG={}\n", env_of(&[port]), "x".repeat(33 * 1024));
    // Short enough as it is, too long once every quote is escaped for the reply's one line.
    let quotes = format!("{}Q={}\n", env_of(&[port]), "\"".repeat(31 * 1024));
    for (more, error) in [
        (json!({"env": format!("A={PASS}{{vault:1}}\n{PASS}")}), "bad env: 2: 没有等号".to_string()),
        (json!({"ca": null}), "no ca".into()),
        (json!({"ca": "-----BEGIN PRIVATE KEY-----"}), "bad ca".into()),
        (json!({"ca": "nothing"}), "bad ca".into()),
        (json!({"env": big}), "too big".into()),
        (json!({"env": quotes}), "too big".into()),
        (json!({"secs": 59}), "bad time".into()),
        (json!({"secs": 90 * 86_400 + 1}), "bad time".into()),
        (json!({"env": env_of(&[port, dead])}), format!("not listening: {dead}")),
        (json!({"env": env_of(&[port, everyone])}), format!("open share: {everyone}")),
    ] {
        assert_eq!(ipc(&a, cmd(more)).await, json!({"ok":false,"error":error}));
    }
    // Two devices of one name.
    ask(&a, &key, &c, json!({"op":"ping"})).await;
    assert_eq!(give(&a, "test-b", &[port]).await["error"], "ambiguous device: test-b");
    assert!(out(&a).is_empty(), "{:?}", out(&a));
    assert_eq!((allow(&a, port).await, allow(&a, everyone).await), (None, Some(0)));
}

/// The way to the vault is not encrypted: a port other computers reach is not one to hand out passes for.
#[tokio::test]
async fn a_vault_the_network_reaches_is_refused() {
    if rapp_net::addr::local_ipv4s().is_empty() {
        return;
    }
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo_on(tokio::net::TcpListener::bind("0.0.0.0:0").await.unwrap());
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    assert_eq!(give(&a, &b.id.fp.to_string(), &[port]).await["error"], format!("exposed: {port}"));
    assert_eq!(allow(&a, port).await, None);
}

/// The same for a vault that only IPv6 reaches from outside.
#[tokio::test]
async fn a_vault_the_network_reaches_over_ipv6_is_refused() {
    let (port, _vault) = echo().await;
    let Some(addr) = rapp_net::addr::outside_addrs(port).into_iter().find(|a| a.is_ipv6()) else { return };
    let _outside = echo_on(tokio::net::TcpListener::bind(addr).await.unwrap());
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    assert_eq!(give(&a, &b.id.fp.to_string(), &[port]).await["error"], format!("exposed: {port}"));
    assert_eq!(allow(&a, port).await, None);
}

/// Opened to every device by hand, a port stays open when the pack runs out: the list says so, and so does taking it back.
#[tokio::test]
async fn a_port_open_to_everyone_is_said() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    give(&a, "test-b", &[port]).await;
    let row = || async { ipc(&a, json!({"cmd":"auth_ls"})).await["given"][0].clone() };
    assert!(row().await["ports"][0].get("open").is_none());
    ipc(&a, json!({"cmd":"share","ports":[port],"allow":[]})).await;
    assert_eq!(row().await["ports"][0]["open"], true);
    run_out(&out(&a).remove(0));
    let r = row().await;
    assert_eq!((&r["expired"], &r["ports"][0]["open"]), (&json!(true), &json!(true)), "{r}");
    let r = ipc(&a, json!({"cmd":"auth_take","to":"test-b"})).await;
    assert_eq!((&r["ok"], &r["open"]), (&json!(true), &json!([port])), "{r}");
    assert_eq!(allow(&a, port).await, Some(0));
}

/// Whose it was cannot be read any more; it is listed by its directory and can be cleared away by that.
#[tokio::test]
async fn a_pack_with_a_broken_record_is_listed() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let (b, c) = (visitor(), visitor());
    for v in [&b, &c] {
        ask(&a, &key, v, json!({"op":"ping"})).await;
        assert_eq!(give(&a, &v.id.fp.to_string(), &[port]).await["ok"], true);
    }
    assert_eq!(ipc(&a, json!({"cmd":"auth_ls"})).await["broken"], json!([]));
    let dirs = out(&a);
    let name = |d: &Path| d.file_name().unwrap().to_str().unwrap().to_string();
    std::fs::write(dirs[0].join("pack.json"), "{").unwrap();
    std::fs::remove_file(dirs[1].join("pack.json")).unwrap();
    std::fs::write(a.home.path().join("auth/out/.DS_Store"), "not a pack").unwrap();
    let r = ipc(&a, json!({"cmd":"auth_ls"})).await;
    assert_eq!((&r["given"], &r["broken"]), (&json!([]), &json!([name(&dirs[0]), name(&dirs[1])])), "{r}");
    let r = ipc(&a, json!({"cmd":"auth_take","to":name(&dirs[0])})).await;
    assert_eq!((&r["ok"], &r["broken"], &r["left"]), (&json!(true), &json!(true), &json!(1)), "{r}");
    assert!(!dirs[0].exists() && dirs[1].exists());
    for to in ["..", "", ".DS_Store"] {
        assert_eq!(ipc(&a, json!({"cmd":"auth_take","to":to})).await["error"], format!("not given: {to}"));
    }
}

#[tokio::test]
async fn taken_back_it_is_gone_for_that_device_alone() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let (b, c) = (visitor(), visitor());
    for v in [&b, &c] {
        ask(&a, &key, v, json!({"op":"ping"})).await;
        assert_eq!(give(&a, &v.id.fp.to_string(), &[port]).await["ok"], true);
    }
    assert_eq!(allow(&a, port).await, Some(2));
    let (_, mut bs, _bc) = forward(&a, &key, &b, port).await;
    let (_, mut cs, _cc) = forward(&a, &key, &c, port).await;
    let r = ipc(&a, json!({"cmd":"auth_take","to":b.id.fp.short()})).await;
    assert_eq!((&r["ok"], &r["left"], &r["open"]), (&json!(true), &json!(1), &json!([])), "{r}");
    // What it had running ends; the other device's goes on.
    let mut buf = [0u8; 2];
    let n = tokio::time::timeout(Duration::from_secs(5), bs.read(&mut buf)).await.expect("ends");
    assert!(matches!(n, Ok(0) | Err(_)), "{n:?}");
    cs.write_all(b"hi").await.unwrap();
    tokio::time::timeout(WAIT, cs.read_exact(&mut buf)).await.unwrap().unwrap();
    assert_eq!(ask(&a, &key, &b, json!({"op":"auth_get"})).await.0["error"], "no pass");
    assert_eq!(forward(&a, &key, &b, port).await.0["error"], "not allowed");
    assert_eq!(ask(&a, &key, &c, json!({"op":"auth_get"})).await.0["ok"], true);
    // The last one: the port is not shared at all, rather than with everyone.
    let r = ipc(&a, json!({"cmd":"auth_take","to":c.id.fp.to_string()})).await;
    assert_eq!(r["left"], 0, "{r}");
    assert_eq!(allow(&a, port).await, None);
    assert!(out(&a).is_empty());
    assert_eq!(ipc(&a, json!({"cmd":"auth_take","to":"nobody"})).await, json!({"ok":false,"error":"not given: nobody"}));
}

/// A new device password empties the list of devices; what was given is still found.
#[tokio::test]
async fn a_pack_is_taken_back_after_the_password_changed() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    assert_eq!(give(&a, "test-b", &[port]).await["ok"], true);
    let r = ipc(&a, json!({"cmd":"set_password","password":"another-pass-2"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(std::fs::read_to_string(a.home.path().join("paired.json")).unwrap(), "[]");
    // Opened to everyone by hand meanwhile: said, and left so.
    ipc(&a, json!({"cmd":"share","ports":[port],"allow":[]})).await;
    let r = ipc(&a, json!({"cmd":"auth_take","to":"test-b"})).await;
    assert_eq!((&r["ok"], &r["open"]), (&json!(true), &json!([port])), "{r}");
    assert_eq!(allow(&a, port).await, Some(0));
}

#[tokio::test]
async fn a_pack_runs_out() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    give(&a, "test-b", &[port]).await;
    let dir = out(&a).remove(0);
    run_out(&dir);
    assert_eq!(ask(&a, &key, &b, json!({"op":"auth_get"})).await.0["error"], "no pass");
    assert_eq!(allow(&a, port).await, None);
    assert!(!dir.join("env").exists() && !dir.join("ca.pem").exists());
    let r = ipc(&a, json!({"cmd":"auth_ls"})).await;
    assert_eq!((r["given"][0]["expired"].clone(), r["given"][0]["name"].clone()), (json!(true), json!("test-b")), "{r}");
    assert_eq!(log(&a).await.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["give", "expire", "refuse"]);
    // Given again it is a new one; then `ls` alone notices the end.
    assert_eq!(give(&a, "test-b", &[port]).await["ok"], true);
    assert_eq!(out(&a), vec![dir.clone()]);
    run_out(&dir);
    assert_eq!(ipc(&a, json!({"cmd":"auth_ls"})).await["given"][0]["expired"], true);
    assert_eq!(allow(&a, port).await, None);
    let r = ipc(&a, json!({"cmd":"auth_take","to":"test-b"})).await;
    assert_eq!((&r["ok"], &r["left"]), (&json!(true), &json!(0)), "{r}");
}

#[tokio::test]
async fn given_again_the_new_one_replaces_the_old() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let ((p, _v1), (q, _v2)) = (echo().await, echo().await);
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    give(&a, "test-b", &[p]).await;
    let keys = "mcp.plain.com\n";
    let r = ipc(&a, json!({"cmd":"auth_give","to":"test-b","env":format!("A={{vault:{q}}}"),"keys":keys,"secs":60})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!((allow(&a, p).await, allow(&a, q).await), (None, Some(1)));
    let (got, ..) = ask(&a, &key, &b, json!({"op":"auth_get"})).await;
    assert_eq!((&got["env"], &got["keys"]), (&json!(format!("A={{vault:{q}}}")), &json!(keys)), "{got}");
    assert!(got.get("ca").is_none(), "{got}");
    assert_eq!(out(&a).len(), 1);
    // Unshared by hand: the device is told, not sent to a dead port.
    ipc(&a, json!({"cmd":"unshare","port":q})).await;
    assert_eq!(ask(&a, &key, &b, json!({"op":"auth_get"})).await.0["error"], format!("not shared: {q}"));
}

// ---- the receiving side ----

#[cfg(unix)]
#[tokio::test]
async fn the_pack_is_fetched_and_the_vault_reached() {
    let key = rapp_wire::Key::new_local();
    let (a, b) = (device("jia", &key).await, device("yi", &key).await);
    knows(&b, &a).await;
    let (port, _vault) = echo().await;
    let local = give(&a, "yi", &[port]).await["ports"][0]["local"].as_u64().expect("a share number");
    let r = get(&b, &a).await;
    let dir = b.home.path().join("auth/in");
    assert_eq!(r, json!({"ok":true,"self":false,"dir":dir,"ports":[{"port":port,"addr":format!("localhost:{local}")}]}));
    assert!(answers(r["ports"][0]["addr"].as_str().unwrap()).await);
    let roots = std::fs::read_to_string(dir.join("roots-plus.pem")).unwrap();
    assert!(roots.ends_with(CA) && roots.len() > CA.len());
    use std::os::unix::fs::MetadataExt;
    assert_eq!(mode(&dir), 0o700);
    let files = ["env", "ca.pem", "roots-plus.pem", "pack.json"];
    let inodes = || files.map(|f| std::fs::metadata(dir.join(f)).unwrap().ino());
    assert_eq!(files.map(|f| mode(&dir.join(f))), [0o600; 4]);
    // A program that is running reads these files: fetched again, the same ones stay.
    let before = inodes();
    assert_eq!(get(&b, &a).await["ok"], true);
    assert_eq!(inodes()[..3], before[..3]);
    // Where it came from is remembered.
    assert_eq!(ipc(&b, json!({"cmd":"auth_get"})).await["ok"], true);
    let have = ipc(&b, json!({"cmd":"auth_ls"})).await["have"].clone();
    assert_eq!((&have["id"], &have["name"]), (&json!(a.id), &json!("jia")), "{have}");
    assert!(have["fetched"].is_u64() && have["until"].is_u64(), "{have}");

    assert_eq!(ipc(&a, json!({"cmd":"auth_take","to":"yi"})).await["ok"], true);
    assert_eq!(get(&b, &a).await, json!({"ok":false,"error":"no pass"}));
    assert!(!dir.exists());
    assert!(!answers(&format!("localhost:{local}")).await);
    assert_eq!(ipc(&b, json!({"cmd":"auth_ls"})).await["have"], Value::Null);
    for s in [&a, &b] {
        assert_eq!(holding(s.home.path(), PASS), Vec::<PathBuf>::new());
    }
}

#[tokio::test]
async fn without_a_pack_it_says_why() {
    let key = rapp_wire::Key::new_local();
    let (a, b) = (device("jia", &key).await, device("yi", &key).await);
    assert_eq!(ipc(&b, json!({"cmd":"auth_get"})).await["error"], "no vault");
    assert_eq!(ipc(&b, json!({"cmd":"auth_get","from":"nobody"})).await["error"], "unknown name");
    lists(b.home.path(), &[(&a, "jia")]);
    assert_eq!(get(&b, &a).await["error"], "password required");
    login(&a, b.home.path()).await;
    assert_eq!(ipc(&b, json!({"cmd":"auth_get","from":"jia"})).await["error"], "no pass");
}

/// The vault's own programs use a pack too, straight at the vault.
#[cfg(unix)]
#[tokio::test]
async fn the_vaults_own_pack() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let (port, _vault) = echo().await;
    let id = a.id.clone();
    assert_eq!(get(&a, &a).await["error"], "no pass");
    let r = give(&a, &id, &[port]).await;
    assert_eq!((&r["ok"], &r["self"]), (&json!(true), &json!(true)), "{r}");
    assert_eq!(allow(&a, port).await, None);
    let dir = a.home.path().join("auth/out").join(&id);
    let want = json!({"ok":true,"self":true,"dir":dir,"ports":[{"port":port,"addr":format!("127.0.0.1:{port}")}]});
    assert_eq!(get(&a, &a).await, want);
    assert_eq!(ipc(&a, json!({"cmd":"auth_get"})).await, want);
    assert!(std::fs::read_to_string(dir.join("roots-plus.pem")).unwrap().ends_with(CA));
    run_out(&dir);
    assert_eq!(get(&a, &a).await["error"], "no pass");
    assert_eq!(give(&a, "JIA", &[port]).await["self"], true);
    assert_eq!(ipc(&a, json!({"cmd":"auth_take","to":"jia"})).await["left"], 0);
}

#[cfg(unix)]
#[tokio::test]
async fn a_vault_that_is_gone_is_given_up_on() {
    let key = rapp_wire::Key::new_local();
    let (a, b) = (device("jia", &key).await, device("yi", &key).await);
    knows(&b, &a).await;
    let (port, _vault) = echo().await;
    give(&a, "yi", &[port]).await;
    assert_eq!(get(&b, &a).await["ok"], true);
    a.svc.stop();
    let began = std::time::Instant::now();
    assert_eq!(get(&b, &a).await["error"], "offline");
    assert!(began.elapsed() < Duration::from_secs(13), "{:?}", began.elapsed());
    // It may only be asleep: what was fetched stays.
    assert!(b.home.path().join("auth/in/env").exists());
}

/// Which device has the vault is settled once: the center service, which every device with the relay's key can write, only
/// names the first, and only one this device's user has added.
#[cfg(unix)]
#[tokio::test]
async fn the_center_cannot_move_the_vault() {
    let key = rapp_wire::Key::new_local();
    let (a, b, x) = (device("jia", &key).await, device("yi", &key).await, device("x", &key).await);
    let (port, _vault) = echo().await;
    for v in [&a, &x] {
        login(v, b.home.path()).await;
        assert_eq!(give(v, "yi", &[port]).await["ok"], true);
    }
    let center = |id: &str| json!({"cmd":"auth_get","center":id});
    assert_eq!(ipc(&b, center(&a.id)).await["error"], format!("unconfirmed: {}", a.id));
    assert!(!b.home.path().join("auth/in").exists());
    lists(b.home.path(), &[(&a, "jia"), (&x, "x")]);
    assert_eq!(ipc(&b, center(&a.id)).await["ok"], true);
    let from = |b: &TestService| meta(&b.home.path().join("auth/in"))["id"].clone();
    assert_eq!(ipc(&b, center(&x.id)).await["ok"], true);
    assert_eq!(from(&b), json!(a.id));
    // By name it is the user's word.
    assert_eq!(get(&b, &x).await["ok"], true);
    assert_eq!((ipc(&b, center(&a.id)).await["ok"].clone(), from(&b)), (json!(true), json!(x.id)));
    // Another device under the same ID is not the same device.
    let pin = b.home.path().join("auth/from");
    std::fs::write(&pin, format!("{} {}", x.id, "ab".repeat(32))).unwrap();
    assert_eq!(ipc(&b, json!({"cmd":"auth_get"})).await["error"], "other device");
    assert_eq!(get(&b, &x).await["ok"], true);
    assert_eq!(ipc(&b, json!({"cmd":"auth_get"})).await["ok"], true);
    // The vault's own computer goes by its own pack.
    assert_eq!(give(&a, "jia", &[port]).await["self"], true);
    lists(a.home.path(), &[(&x, "x")]);
    assert_eq!(ipc(&a, center(&x.id)).await["self"], true);
}

/// A device that never gave one has no say about the pack another gave.
#[cfg(unix)]
#[tokio::test]
async fn no_from_another_device_leaves_the_pack() {
    let key = rapp_wire::Key::new_local();
    let (a, b, c) = (device("jia", &key).await, device("yi", &key).await, device("bing", &key).await);
    for v in [&a, &c] {
        login(v, b.home.path()).await;
    }
    lists(b.home.path(), &[(&a, "jia"), (&c, "bing")]);
    let (port, _vault) = echo().await;
    give(&a, "yi", &[port]).await;
    assert_eq!(get(&b, &a).await["ok"], true);
    assert_eq!(get(&b, &c).await["error"], "no pass");
    assert!(b.home.path().join("auth/in/env").exists());
}

/// Asleep, a computer does not close its connections: it only stops answering.
#[cfg(unix)]
#[tokio::test]
async fn a_vault_that_stops_answering_is_given_up_on_after_ten_seconds() {
    let key = rapp_wire::Key::new_local();
    let (a, b) = (device("jia", &key).await, device("yi", &key).await);
    let gate = LanGate::start().await;
    gate.forward_to(a_addr(&a.svc));
    gate.open();
    std::fs::write(b.home.path().join("hosts.json"), json!([{"id": a.id, "name": "jia", "lan": [gate.addr()]}]).to_string()).unwrap();
    login(&a, b.home.path()).await;
    let (port, _vault) = echo().await;
    give(&a, "yi", &[port]).await;
    assert_eq!(get(&b, &a).await["ok"], true);
    gate.close();
    let began = std::time::Instant::now();
    let mut ipc = Ipc::open(&b.svc, b.home.path()).await;
    ipc.send(json!({"cmd":"auth_get"})).await;
    // `Ipc::next` gives up after 10 s itself.
    let r = match tokio::time::timeout(Duration::from_secs(9), ipc.next()).await {
        Ok(r) => r,
        Err(_) => ipc.next().await,
    };
    assert_eq!(r["error"], "offline");
    assert!(began.elapsed() < Duration::from_secs(14), "{:?}", began.elapsed());
}

/// A pack that cannot be written is no pack: nothing is left of it, and no port stays open for it.
#[cfg(unix)]
#[tokio::test]
async fn a_pack_that_cannot_be_written_leaves_nothing() {
    let key = rapp_wire::Key::new_local();
    let a = device("jia", &key).await;
    let ((p, _v1), (q, _v2)) = (echo().await, echo().await);
    let b = visitor();
    ask(&a, &key, &b, json!({"op":"ping"})).await;
    give(&a, "test-b", &[p]).await;
    let dir = out(&a).remove(0);
    // A directory where a file has to go.
    std::fs::remove_file(dir.join("ca.pem")).unwrap();
    std::fs::create_dir_all(dir.join("ca.pem/x")).unwrap();
    assert_eq!(give(&a, "test-b", &[q]).await["ok"], false);
    assert_eq!((allow(&a, p).await, allow(&a, q).await), (None, None));
    assert!(out(&a).is_empty());
    assert_eq!(give(&a, "test-b", &[q]).await["ok"], true);
}

// ---- the commands, end to end (spec §10) ----

/// `rapp auth run` is not there on Windows yet.
#[cfg(unix)]
mod commands {
    use super::*;

    struct Ran {
        code: Option<i32>,
        out: String,
        err: String,
    }

    /// `rapp auth args…` on the device `s`. Nothing it prints may hold the pass, unless the command it runs prints it.
    async fn rapp(s: &TestService, args: &[&str]) -> Ran {
        let home = s.home.path();
        std::fs::write(home.join("ports.json"), json!({"ipc_port": s.svc.ipc_port}).to_string()).unwrap();
        let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
        let run = tokio::process::Command::new(bin).arg("auth").args(args).env("RAPP_LOCAL", home).env("RAPP_HOME", home).stdin(std::process::Stdio::null()).output();
        let o = tokio::time::timeout(Duration::from_secs(40), run).await.expect("ends in time").unwrap();
        let r = Ran { code: o.status.code(), out: String::from_utf8(o.stdout).unwrap(), err: String::from_utf8(o.stderr).unwrap() };
        assert!(args[0] == "run" || !(r.out.contains(PASS) || r.err.contains(PASS)), "{}{}", r.out, r.err);
        r
    }

    /// The directory the Host of the vault's computer prepares.
    fn source(env: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        rapp_net::private::dir(d.path()).unwrap();
        for (name, text) in [("env", env), ("ca.pem", CA), ("keys", "mcp.plain.com\n"), ("notes.txt", "not a file of the pack")] {
            rapp_net::config::write_private(&d.path().join(name), text.as_bytes()).unwrap();
        }
        d
    }

    /// A device with a center service on it, whose port it shares as such.
    async fn center(key: &rapp_wire::Key) -> (TestService, u16, tempfile::TempDir) {
        let (l, dir) = (tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap(), tempfile::tempdir().unwrap());
        let port = l.local_addr().unwrap().port();
        let cfg = rapp_center::Config { port, data: Some(dir.path().join("data")), ..Default::default() };
        tokio::spawn(rapp_center::serve_with_log(cfg, l, rapp_center::Log::new(|_| {})));
        (device_with("zhong", key, |h| share_file(h, json!([{"port": port, "kind": "state"}]))).await, port, dir)
    }

    /// A device that uses the center service on `z`.
    async fn on_center(name: &str, key: &rapp_wire::Key, z: &TestService, port: u16) -> TestService {
        device_with(name, key, |h| {
            lists(h, &[(z, "zhong")]);
            std::fs::write(h.join("state-sinks.json"), json!([{"id": z.id, "port": port}]).to_string()).unwrap();
        })
        .await
    }

    async fn doc(port: u16) -> Value {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        s.write_all(b"GET /prefs/v1/auth HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut text = String::new();
        s.read_to_string(&mut text).await.unwrap();
        let body = &text[text.find('{').unwrap()..=text.rfind('}').unwrap()];
        serde_json::from_str::<Value>(body).unwrap()["data"].clone()
    }

    #[tokio::test]
    async fn a_command_runs_with_what_it_was_given_until_it_is_taken_back() {
        let key = rapp_wire::Key::new_local();
        let (z, center_port, _data) = center(&key).await;
        let a = on_center("jia", &key, &z, center_port).await;
        let b = on_center("yi", &key, &z, center_port).await;
        let c = on_center("bing", &key, &z, center_port).await;
        for d in [&b, &c] {
            lists(d.home.path(), &[(&z, "zhong"), (&a, "jia")]);
            login(&a, d.home.path()).await;
        }
        let (port, _vault) = echo().await;
        let env = format!("# 通行包\nHTTPS_PROXY=http://x:{PASS}@{{vault:{port}}}\nSSL_CERT_FILE={{dir}}/roots-plus.pem\n");
        let src = source(&env);
        let dir = src.path().to_str().unwrap();

        // 1: given, and the command sees it.
        let r = rapp(&a, &["give", "yi", dir]).await;
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{}", r.out);
        let number = ipc(&a, json!({"cmd":"auth_ls"})).await["given"][0]["ports"][0]["local"].as_u64().unwrap();
        assert!(r.out.contains("已给 yi，到 ") && r.out.contains(&format!("分享号 {number}")) && !r.out.contains("--from"), "{}", r.out);
        assert_eq!(doc(center_port).await, json!({"v":1,"vault":a.id}));
        assert!(rapp(&a, &["ls"]).await.out.contains("还没来取"));
        let r = rapp(&b, &["run", "--", "sh", "-c", "echo $HTTPS_PROXY; cat \"$SSL_CERT_FILE\" | tail -3; exit 7"]).await;
        assert_eq!((r.code, r.err.as_str()), (Some(7), ""));
        assert_eq!(r.out, format!("http://x:{PASS}@localhost:{number}\n{CA}"));
        assert!(!b.home.path().join("auth/in/notes.txt").exists());
        assert!(!rapp(&a, &["ls"]).await.out.contains("还没来取"));
        assert!(rapp(&b, &["ls"]).await.out.starts_with(&format!("通行包来自 jia（{}），取于 ", a.id)));
        for (cmd, code) in [("/nowhere/cmd", 127), (dir, 126)] {
            assert_eq!(rapp(&b, &["run", "--", cmd]).await.code, Some(code), "{cmd}");
        }

        // 2: another device has nothing, and the command does not run.
        let mark = c.home.path().join("ran");
        let touch = ["run", "--", "touch", mark.to_str().unwrap()];
        let r = rapp(&c, &touch).await;
        assert!(r.code == Some(125) && r.err.contains("这台没有通行包"), "{}", r.err);

        // 8: a file others may open.
        let open = b.home.path().join("auth/in/env");
        std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
        let r = rapp(&b, &touch).await;
        assert!(r.code == Some(125) && r.err.contains(&format!("chmod 600 '{}'", open.display())), "{}", r.err);
        std::fs::set_permissions(&open, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        assert_eq!(rapp(&b, &["run", "--", "true"]).await.code, Some(0));

        // There is one vault.
        let r = rapp(&c, &["give", "x", dir, "--json"]).await;
        let said: Value = serde_json::from_str(&r.out).unwrap();
        assert_eq!((r.code, &said["error"]), (Some(1), &json!("other_vault")));
        assert!(said["message"].as_str().unwrap().contains("--move"), "{said}");

        // 7: it runs out.
        assert_eq!(rapp(&a, &["give", "bing", dir, "--for", "1m"]).await.code, Some(0));
        assert_eq!(rapp(&c, &["run", "--", "true"]).await.code, Some(0));
        run_out(&out(&a).into_iter().find(|d| meta(d)["name"] == "bing").unwrap());
        let r = rapp(&c, &touch).await;
        assert!(r.err.contains("这台没有通行包"), "{}", r.err);
        assert!(rapp(&a, &["ls"]).await.out.contains("已到期，记得在金库里撤"));

        // 3: taken back.
        let r = rapp(&a, &["take", "yi"]).await;
        assert!(r.code == Some(0) && r.out.contains("要在金库里撤掉"), "{}{}", r.out, r.err);
        assert_eq!(doc(center_port).await["vault"], json!(a.id), "one is left");
        let r = rapp(&b, &touch).await;
        assert!(r.code == Some(125) && r.err.contains("这台没有通行包") && !r.err.contains("--from"), "{}", r.err);
        assert!(!b.home.path().join("auth/in").exists());
        assert!(!answers(&format!("localhost:{number}")).await);
        assert_eq!(rapp(&a, &["take", "bing"]).await.code, Some(0));
        assert_eq!(doc(center_port).await, json!({"v":1}));

        // The vault moves, also when the old one cannot take back any more: its devices are told, and go by their user's word.
        assert_eq!(rapp(&a, &["give", "yi", dir]).await.code, Some(0));
        assert_eq!(rapp(&b, &["run", "--", "true"]).await.code, Some(0));
        login(&c, b.home.path()).await;
        assert_eq!(rapp(&c, &["give", "yi", dir]).await.code, Some(1));
        assert_eq!(rapp(&c, &["give", "yi", dir, "--move"]).await.code, Some(0));
        assert_eq!(doc(center_port).await, json!({"v":1,"vault":c.id}));
        assert_eq!(rapp(&a, &["take", "yi"]).await.code, Some(0));
        assert_eq!(doc(center_port).await["vault"], json!(c.id), "not its own to clear");
        let r = rapp(&b, &touch).await;
        assert!(r.code == Some(125) && r.err.contains(&format!("rapp auth run --from {} -- ", c.id)), "{}", r.err);
        lists(b.home.path(), &[(&z, "zhong"), (&a, "jia"), (&c, "bing")]);
        assert_eq!(rapp(&b, &["run", "--from", "bing", "--", "true"]).await.code, Some(0));
        assert_eq!(rapp(&b, &["run", "--", "true"]).await.code, Some(0));
        assert!(!mark.exists());

        // 5 and 9: all of it is in the log, and the pass is nowhere but in the packs.
        let r = rapp(&a, &["ls", "--log"]).await;
        for what in ["给", "来取", "拒绝", "收回", "到期"] {
            assert!(r.out.contains(&format!("  {what}  ")), "{what}: {}", r.out);
        }
        for s in [&a, &b, &c, &z] {
            assert_eq!(holding(s.home.path(), PASS), Vec::<PathBuf>::new());
        }
    }

    /// 11, without a center service: what to do is said, and nothing is left behind.
    #[tokio::test]
    async fn what_the_commands_say_when_it_cannot_be() {
        let key = rapp_wire::Key::new_local();
        let (a, b) = (device("jia", &key).await, device("yi", &key).await);
        let (port, _vault) = echo().await;
        let src = source(&env_of(&[port]));
        let dir = src.path().to_str().unwrap();
        let r = rapp(&a, &["give", "yi", dir]).await;
        assert!(r.code == Some(4) && r.err.contains("不认识设备：yi") && r.err.contains("rapp connect") && r.err.contains("添加设备"), "{}", r.err);
        assert!(!a.home.path().join("auth/out").exists());
        assert_eq!(allow(&a, port).await, None);
        let r = rapp(&b, &["run", "--", "true"]).await;
        assert!(r.code == Some(125) && r.err.contains("--from") && r.err.contains("没有在用中心服务"), "{}", r.err);

        knows(&b, &a).await;
        let r = rapp(&a, &["give", "YI", dir]).await;
        assert!(r.err.contains("登录过的有：yi"), "{}", r.err);
        std::fs::set_permissions(src.path(), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let r = rapp(&a, &["give", "yi", dir]).await;
        assert!(r.code == Some(1) && r.err.contains(&format!("chmod 700 '{dir}'")), "{}", r.err);
        std::fs::set_permissions(src.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let r = rapp(&a, &["give", "yi", dir]).await;
        assert!(r.code == Some(0) && r.out.contains(&format!("rapp auth run --from {} -- <命令>", a.id)), "{}{}", r.out, r.err);
        assert_eq!(rapp(&b, &["run", "--from", "jia", "--", "true"]).await.code, Some(0));
        // From then on it is known.
        assert_eq!(rapp(&b, &["run", "--", "true"]).await.code, Some(0));

        // 4: the vault's computer is gone.
        a.svc.stop();
        let began = std::time::Instant::now();
        let mark = b.home.path().join("ran");
        let r = rapp(&b, &["run", "--", "touch", mark.to_str().unwrap()]).await;
        assert!(r.code == Some(125) && r.err.contains("金库那台连不上，可能睡了") && !mark.exists(), "{}", r.err);
        assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
    }

    /// Spec §10 item 10, with a real vault on this computer. Run by hand:
    /// `RAPP_PACK=<directory for give> RAPP_URL=<an address that answers with the request's headers> cargo test -p rapp-testkit
    /// --test auth -- --ignored --nocapture`. The pack's `env` names the vault's real port; `curl` sends a placeholder.
    #[tokio::test]
    #[ignore = "needs a real vault"]
    async fn with_a_real_vault() {
        let (pack, url) = (std::env::var("RAPP_PACK").unwrap(), std::env::var("RAPP_URL").unwrap());
        let key = rapp_wire::Key::new_local();
        let (a, b) = (device("jia", &key).await, device("yi", &key).await);
        knows(&b, &a).await;
        let r = rapp(&a, &["give", "yi", &pack]).await;
        assert_eq!(r.code, Some(0), "{}", r.err);
        let curl = ["--", "curl", "-sS", "-m", "20", "-H", "Authorization: Bearer placeholder", &url];
        let r = rapp(&b, &[&["run", "--from", "jia"][..], &curl].concat()).await;
        println!("{}{}", r.out, r.err);
        assert!(r.code == Some(0) && !r.out.contains("placeholder"), "the vault put the real key in");
        // The same on the vault's own computer, and an address outside, whose certificate the system's roots vouch for.
        assert_eq!(rapp(&a, &["give", "jia", &pack]).await.code, Some(0));
        assert!(!rapp(&a, &[&["run"][..], &curl].concat()).await.out.contains("placeholder"));
        let r = rapp(&b, &["run", "--", "curl", "-sS", "-m", "20", "-o", "/dev/null", "-w", "%{http_code}", "https://example.com"]).await;
        assert_eq!((r.out.as_str(), r.err.as_str()), ("200", ""));
        assert_eq!(rapp(&a, &["take", "yi"]).await.code, Some(0));
        assert_eq!(rapp(&b, &[&["run"][..], &curl].concat()).await.code, Some(125));
    }
}
