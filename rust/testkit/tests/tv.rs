//! `rapp tv` end to end (rapp-tv spec 2026-12-30): the real `rapp` against a service whose center service runs in memory on
//! this device. What goes on the TV, `chat ls`'s `tv`, `now`, the audit record, and what must never happen: rapp sharing
//! a port (A3), an address's query anywhere but `now --json` (A4).

mod common;
use common::*;

use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

struct Rig {
    svc: rapp_service::Service,
    root: tempfile::TempDir,
    _bins: tempfile::TempDir,
    center: Option<u16>,
}

#[derive(Debug)]
struct Ran {
    code: i32,
    out: String,
    err: String,
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

impl Rig {
    /// A service with a data root; with a center service of its own (`center`) or none.
    async fn start(center: bool) -> Rig {
        let (root, bins) = (tempfile::tempdir().unwrap(), bins());
        let home = rapp_net::config::local(root.path());
        let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
        rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
        let port = center.then(free_port);
        if let Some(p) = port {
            std::fs::write(home.join("services.json"), json!({"center": {"on": false, "port": p, "store": "memory"}}).to_string()).unwrap();
        }
        let svc = rapp_service::Service::start(rapp_service::Opts {
            home: home.clone(),
            bin_dir: Some(bins.path().to_path_buf()),
            gui: None,
            lock_grace: Duration::from_secs(1),
            worker_idle: Duration::from_secs(60),
            log_dir: home.join("logs"),
            runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
            update: None,
            data_root: Some(root.path().to_path_buf()),
            advertise_lan: Some(vec![]),
            forward_sum_every: Duration::from_secs(600),
            forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
            channels: true,
            pacing: true,
            map_ports: (0, 0),
            own_ports: true,
            load: Some(fake_load()),
            ai_usage: None,
            host: None,
            resident: None,
            prelogin: false,
            applock: None,
        })
        .await
        .unwrap();
        let rig = Rig { svc, root, _bins: bins, center: port };
        if center {
            assert_eq!(rig.ipc(json!({"cmd": "state", "on": true})).await["ok"], true);
            let end = tokio::time::Instant::now() + Duration::from_secs(20);
            loop {
                let r = rig.ipc(json!({"cmd": "tv_ls"})).await;
                if r["ok"] == true {
                    break;
                }
                assert!(tokio::time::Instant::now() < end, "the center never answered: {r}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        rig
    }

    fn home(&self) -> PathBuf {
        rapp_net::config::local(self.root.path())
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home(), cmd).await
    }

    /// As a program that has only `ipc.token` (a Host, what it started): never the owner.
    async fn ipc_not_owner(&self, cmd: Value) -> Value {
        let token = std::fs::read_to_string(self.home().join("ipc.token")).unwrap();
        Ipc::open_as(&self.svc, token.trim(), None).await.call(cmd).await
    }

    /// `rapp <args>`, in no rApp terminal.
    async fn rapp(&self, args: &[&str]) -> Ran {
        let mut c = tokio::process::Command::new(cli_bin());
        c.args(args).env("RAPP_LOCAL", self.home()).env_remove("RAPP_TERM").current_dir(self.root.path());
        c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
        let o = tokio::time::timeout(Duration::from_secs(90), c.output()).await.expect("it ends").unwrap();
        let text = |b| String::from_utf8(b).unwrap();
        Ran { code: o.status.code().unwrap_or(-1), out: text(o.stdout), err: text(o.stderr) }
    }

    async fn ok(&self, args: &[&str]) -> String {
        let r = self.rapp(args).await;
        assert_eq!(r.code, 0, "{args:?}: {r:?}");
        r.out.trim_end().to_string()
    }

    async fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(args).await).unwrap()
    }

    /// The document as the center service keeps it.
    async fn doc(&self) -> Value {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", self.center.unwrap())).await.unwrap();
        tcp.write_all(b"GET /prefs/v1/tv HTTP/1.1\r\nHost: rapp-state\r\nConnection: close\r\n\r\n").await.unwrap();
        let mut text = String::new();
        tcp.read_to_string(&mut text).await.unwrap();
        let body = text.split_once("\r\n\r\n").unwrap().1.trim();
        serde_json::from_str::<Value>(body).map(|v| v["data"].clone()).unwrap_or(Value::Null)
    }

    fn audit(&self) -> String {
        let dir = rapp_net::audit::dir(self.root.path());
        std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect()
    }
}

#[tokio::test]
async fn switching_listing_and_back() {
    let r = Rig::start(true).await;
    let line = r.ok(&["tv", "show", "https://example.com/live?token=s3cret#top", "--title", "页"]).await;
    assert_eq!(line, "电视切到了：页（网页，example.com）。一直放到有人切走。");

    let ls = r.rapp(&["tv", "ls", "--json"]).await;
    assert!(ls.code == 0 && !ls.out.contains("s3cret") && !ls.out.contains('?'), "{ls:?}");
    let ls: Value = serde_json::from_str(&ls.out).unwrap();
    assert_eq!((&ls["tv"]["on"]["title"], &ls["tv"]["on"]["src"]["url"]), (&json!("页"), &json!("https://example.com/live")));
    assert!(r.ok(&["tv"]).await.starts_with("现在放的：页　"), "plain ls");

    let chat = r.ipc(json!({"cmd": "chat_ls"})).await;
    assert_eq!((&chat["tv"]["seq"], &chat["tv"]["on"]["seq"], &chat["tv"]["on"]["kind"]), (&json!(1), &json!(1), &json!("web")), "{chat}");
    assert!(!chat["tv"].to_string().contains("s3cret") && chat["tv"]["on"].get("src").is_none(), "{chat}");

    let now = r.json(&["tv", "now", "--json"]).await;
    assert_eq!((&now["on"], &now["play"]["url"], &now["why"]), (&json!(true), &json!("https://example.com/live?token=s3cret#top"), &Value::Null), "{now}");
    assert_eq!(r.ok(&["tv", "now"]).await, "页：https://example.com/live");

    // A later switch is not switched off by what was asked for an earlier one.
    assert_eq!(r.ok(&["tv", "meeting", "--if-seq", "9"]).await, "电视已经换了台，没有动。");
    assert_eq!(r.json(&["tv", "now", "--json"]).await["on"], true);
    assert_eq!(r.ok(&["tv", "meeting", "--if-seq", "1"]).await, "电视回到会议。");
    let now = r.json(&["tv", "now", "--json"]).await;
    assert_eq!((&now["on"], &now["seq"], &now["play"]), (&json!(false), &json!(2), &Value::Null));
    assert_eq!(r.ipc(json!({"cmd": "chat_ls"})).await["tv"]["on"], Value::Null);

    // A channel: registered, switched to, taken away while on.
    assert_eq!(r.ok(&["tv", "add", "门口", "https://a.example/door?k=x1"]).await, "登记了台：门口（网页，a.example）。用 rapp tv show 门口 切过去。");
    assert_eq!(r.ok(&["tv", "add", "门口", "https://b.example/door"]).await, "改了台：门口（网页，b.example）。");
    assert_eq!(r.ok(&["tv", "show", "门口"]).await, "电视切到了：门口（网页，b.example）。一直放到有人切走。");
    let chat = r.ipc(json!({"cmd": "chat_ls"})).await;
    assert_eq!((&chat["tv"]["on"]["channel"], &chat["tv"]["channels"][0]["name"]), (&json!("门口"), &json!("门口")), "{chat}");
    assert_eq!(r.ok(&["tv", "rm", "门口"]).await, "删掉了台：门口。电视回到会议。");
    let ls = r.json(&["tv", "ls", "--json"]).await;
    assert_eq!((&ls["tv"]["on"], &ls["tv"]["channels"], &ls["tv"]["seq"]), (&Value::Null, &json!([]), &json!(4)));

    // Each change in the audit record, with its title and never an address's query.
    let audit = r.audit();
    for d in ["\"decision\":\"show\"", "\"decision\":\"meeting\"", "\"decision\":\"add\"", "\"decision\":\"rm\""] {
        assert!(audit.contains(d), "{d}: {audit}");
    }
    assert!(audit.contains("\"via\":\"tv\"") && audit.contains("页"), "{audit}");
    assert!(!audit.contains("s3cret") && !audit.contains("k=x1") && !audit.contains("example"), "{audit}");
    let shown = r.ok(&["audit"]).await;
    assert!(shown.contains("电视") && shown.contains("切台"), "{shown}");
}

#[tokio::test]
async fn a_local_port_needs_a_share_first() {
    let r = Rig::start(true).await;
    let web = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = web.local_addr().unwrap().port();
    let url = format!("http://localhost:{port}/cam/index.m3u8?k=s3cret");
    let ran = r.rapp(&["tv", "show", &url]).await;
    assert_eq!((ran.code, ran.err.trim()), (1, format!("{port} 端口还没分享，别的设备看不到。先运行 rapp share {port} --note 电视，再放。").as_str()), "{ran:?}");
    // A3: nothing shared for it, nothing written.
    let shares = r.ipc(json!({"cmd": "shares"})).await;
    assert!(shares["shares"].as_array().unwrap().iter().all(|s| s["port"] != port), "{shares}");
    assert_eq!(r.doc().await["seq"].as_u64().unwrap_or(0), 0);

    assert_eq!(r.ipc(json!({"cmd": "share", "ports": [port], "proto": "http"})).await["ok"], true);
    let line = r.ok(&["tv", "show", &url, "--title", "鱼缸"]).await;
    assert_eq!(line, format!("电视切到了：鱼缸（网页，本机 {port} 端口）。一直放到有人切走。"));
    let now = r.json(&["tv", "now", "--json"]).await;
    assert_eq!((&now["kind"], &now["play"]), (&json!("web"), &json!({"as": "video", "url": format!("http://127.0.0.1:{port}/cam/index.m3u8?k=s3cret")})), "{now}");
    let doc = r.doc().await;
    assert_eq!((&doc["now"]["src"]["port"], &doc["now"]["src"]["path"]), (&json!(port), &json!("/cam/index.m3u8?k=s3cret")), "{doc}");
    assert!(!r.rapp(&["tv", "ls", "--json"]).await.out.contains("s3cret"));

    // Shared, but not as a web page.
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let p2 = other.local_addr().unwrap().port();
    assert_eq!(r.ipc(json!({"cmd": "share", "ports": [p2], "proto": "tcp"})).await["ok"], true);
    let ran = r.rapp(&["tv", "show", &format!("http://localhost:{p2}/")]).await;
    assert_eq!((ran.code, ran.err.trim()), (1, format!("{p2} 端口分享成了 tcp，电视要网页。先运行 rapp share {p2} --proto http，再放。").as_str()), "{ran:?}");
}

#[tokio::test]
async fn past_its_time_it_is_the_meeting_everywhere() {
    let r = Rig::start(true).await;
    r.ok(&["tv", "show", "https://example.com/a", "--for", "5"]).await;
    assert_eq!(r.json(&["tv", "now", "--json"]).await["on"], true);
    tokio::time::sleep(Duration::from_millis(5600)).await;
    assert_eq!(r.json(&["tv", "now", "--json"]).await["on"], false);
    assert_eq!(r.json(&["tv", "ls", "--json"]).await["tv"]["on"], Value::Null);
    let end = tokio::time::Instant::now() + Duration::from_secs(5);
    while !r.ipc(json!({"cmd": "chat_ls"})).await["tv"]["on"].is_null() {
        assert!(tokio::time::Instant::now() < end, "chat ls still shows it");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // Nobody wrote it back: the reading does.
    let doc = r.doc().await;
    assert_eq!((&doc["seq"], &doc["now"]["seq"]), (&json!(1), &json!(1)), "{doc}");
}

#[tokio::test]
async fn without_a_center_service() {
    let r = Rig::start(false).await;
    let ran = r.rapp(&["tv", "show", "https://example.com/"]).await;
    assert_eq!((ran.code, ran.err.trim()), (1, "没有中心服务，电视用不了。运行 rapp center 看一下。"), "{ran:?}");
    for args in [&["tv", "ls"][..], &["tv", "meeting"], &["tv", "rm", "a"], &["tv", "add", "a", "https://example.com/"]] {
        assert_eq!(r.rapp(args).await.code, 1, "{args:?}");
    }
    let now = r.json(&["tv", "now", "--json"]).await;
    assert_eq!((&now["on"], &now["play"]), (&json!(false), &Value::Null));
    assert!(r.ipc(json!({"cmd": "chat_ls"})).await.get("tv").is_none());
}

#[tokio::test]
async fn files_kinds_and_terminals() {
    let r = Rig::start(true).await;
    let dir = r.root.path();
    std::fs::write(dir.join("a.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    std::fs::write(dir.join("a.pdf"), b"%PDF").unwrap();
    let said = |ran: Ran| (ran.code, ran.err.trim().to_string());
    assert_eq!(said(r.rapp(&["tv", "show", "a.png"]).await), (1, "放文件要在 rApp 的终端里运行。网址不受这个限制。".into()));
    assert_eq!(said(r.rapp(&["tv", "show", "a.pdf"]).await), (1, "电视放不了这种文件。照片：png jpg jpeg webp bmp heic gif；视频：mp4 mov m4v。".into()));
    assert_eq!(said(r.rapp(&["tv", "show", "nope.png"]).await).1, "没有这个文件，也没有叫这个名字的台：nope.png");
    assert_eq!(said(r.rapp(&["tv", "show", "rtsp://cam/1"]).await).1, "电视放不了 rtsp:// 的地址。先在这台机器上把它转成网页能放的地址（http://localhost:端口/…），再放。");
    assert_eq!(said(r.rapp(&["tv", "show", "http://192.168.1.9/x"]).await).1, "电视放不了这个地址：不加密的地址只收本机的（http://localhost:端口/…）。别的机器上的画面，先在这台机器上转一道。");
    assert_eq!(r.rapp(&["tv", "show", "a.png", "--as", "image"]).await.code, 2);
    assert_eq!(r.rapp(&["tv", "show", "a", "--for", "4"]).await.code, 2);
    assert_eq!(r.doc().await["seq"].as_u64().unwrap_or(0), 0, "nothing was switched");
}

#[tokio::test]
async fn channel_names_and_the_limit() {
    let r = Rig::start(true).await;
    let ran = r.rapp(&["tv", "add", "会议", "https://example.com/"]).await;
    assert_eq!((ran.code, ran.err.trim()), (1, "台的名字不行：「会议」是电视本来的样子，不能当台名"), "{ran:?}");
    for i in 0..32 {
        let r = r.ipc(json!({"cmd": "tv_add", "name": format!("t{i}"), "src": {"kind": "web", "as": "page", "url": "https://example.com/"}})).await;
        assert_eq!(r["ok"], true, "{r}");
    }
    let ran = r.rapp(&["tv", "add", "t32", "https://example.com/"]).await;
    assert_eq!((ran.code, ran.err.trim()), (1, "台已经有 32 个了。先用 rapp tv rm 删掉不用的。"));
    assert_eq!(r.rapp(&["tv", "add", "t3", "https://example.com/x"]).await.code, 0, "the same name changes it");
    let ran = r.rapp(&["tv", "show", "t99"]).await;
    assert_eq!(ran.err.trim(), "没有这个文件，也没有叫这个名字的台：t99");
    assert_eq!(r.rapp(&["tv", "rm", "t99"]).await.err.trim(), "没有叫 t99 的台。运行 rapp tv ls 看有哪些。");
}

#[tokio::test]
async fn the_owners_switch() {
    let r = Rig::start(true).await;
    // This test's `rapp` reads the service's owner.token, as the round table's shell does.
    r.ok(&["tv", "show", "https://example.com/", "--owner"]).await;
    let ls = r.json(&["tv", "ls", "--json"]).await;
    assert_eq!(ls["tv"]["on"]["by"]["owner"], true, "{ls}");
    assert!(r.ok(&["tv", "ls"]).await.contains("　你 "));
    // Without the token (the Host, what it started): refused, nothing switched.
    let r2 = r.ipc_not_owner(json!({"cmd": "tv_show", "as_owner": true, "src": {"kind": "web", "as": "page", "url": "https://example.com/b"}, "title": "b"})).await;
    assert_eq!(r2, json!({"ok": false, "error": "owner only"}));
    let r3 = r.ipc_not_owner(json!({"cmd": "tv_meeting", "as_owner": true})).await;
    assert_eq!(r3["error"], "owner only");
    assert_eq!(r.doc().await["seq"], 1);
    // Not the owner's: anyone's, and it says so.
    r.ok(&["tv", "show", "https://example.com/c"]).await;
    assert_eq!(r.json(&["tv", "ls", "--json"]).await["tv"]["on"]["by"]["owner"], false);
}
