#![cfg(unix)]
//! Files a terminal session hands over (session-resources spec): `res_add` and `res_ls` on one device, with a live
//! `rapp-term` session, another device that lists and gets them, `rapp res` against both, and the hub of an app with no
//! service.

mod common;

use common::devices::{fake_device_with, Served};
use common::live_term::{bins_real, Win};
use common::sharing::visitor;
use common::*;
use rapp_conn::dial::Outbound;
use rapp_conn::Pipe;
use rapp_net::line::{err, ok, read_json, write_json};
use rapp_net::res_addr;
use rapp_wire::{Identity, Key};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A service with a data root and the real `rapp-term`, terminals allowed, and a scratch dir for the test's files.
struct Rig {
    svc: rapp_service::Service,
    root: PathBuf,
    /// `<root>/local`.
    home: PathBuf,
    id: String,
    files: PathBuf,
    _dirs: [tempfile::TempDir; 3],
}

impl Rig {
    async fn start() -> Rig {
        Rig::start_on(bins_real()).await
    }

    /// With the programs in `bins` (`bins()`: the fake `rapp-term`, whose one session is `term:pty:work`).
    async fn start_on(bins: tempfile::TempDir) -> Rig {
        Rig::start_with(bins, json!({})).await
    }

    /// With `more` in its `service.json`: `key`, to trust and be trusted by the devices holding it, and `relay`.
    async fn start_with(bins: tempfile::TempDir, more: Value) -> Rig {
        let (data, scratch) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = data.path().to_path_buf();
        let home = rapp_net::config::local(&root);
        let mut cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0});
        cfg.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        rapp_net::config::write_json(&home.join("service.json"), &cfg).unwrap();
        std::fs::write(home.join("term.json"), r#"{"allow":true}"#).unwrap();
        let svc = Rig::serve(&root, bins.path()).await;
        let id = ipc_once(&svc, &home, json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
        let files = std::fs::canonicalize(scratch.path()).unwrap();
        Rig { svc, root, home, id, files, _dirs: [data, bins, scratch] }
    }

    async fn serve(root: &Path, bins: &Path) -> rapp_service::Service {
        let home = rapp_net::config::local(root);
        rapp_service::Service::start(rapp_service::Opts {
            home: home.clone(),
            bin_dir: Some(bins.to_path_buf()),
            gui: None,
            lock_grace: Duration::from_secs(1),
            worker_idle: Duration::from_secs(60),
            log_dir: home.join("logs"),
            runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
            update: None,
            data_root: Some(root.to_path_buf()),
            advertise_lan: Some(vec![]),
            forward_sum_every: Duration::from_secs(600),
            forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
            channels: true,
            pacing: true,
            map_ports: TEST_PORTS,
            own_ports: true,
            load: Some(fake_load()),
            ai_usage: None,
            host: None,
            resident: None,
            prelogin: false,
        })
        .await
        .unwrap()
    }

    /// Stops the service, does `between`, and starts it again on the same data, as an update does. The sessions live on.
    async fn restart(&mut self, between: impl FnOnce(&Rig)) {
        self.svc.stop();
        between(self);
        self.svc = Rig::serve(&self.root, self._dirs[1].path()).await;
    }

    /// The file its lists are kept in, as text; empty when there is none.
    fn kept(&self) -> String {
        std::fs::read_to_string(self.home.join("res-lists.json")).unwrap_or_default()
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home, cmd).await
    }

    /// A new session named `name`, and its id once it is listed (one that is not in `old`).
    async fn term(&self, name: &str, old: &[&str]) -> (Win, String) {
        let win = Win::start(&self.home.join("term"), &self.files, name);
        (win, self.term_id(name, old).await)
    }

    async fn term_id(&self, name: &str, old: &[&str]) -> String {
        let end = Instant::now() + WAIT;
        loop {
            let r = self.ipc(json!({"cmd":"term_watch"})).await;
            let mut rows = r["terms"].as_array().into_iter().flatten();
            if let Some(t) = rows.find(|t| t["name"] == name && !old.contains(&t["id"].as_str().unwrap())) {
                return t["id"].as_str().unwrap().to_string();
            }
            assert!(Instant::now() < end, "no session {name}: {r}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Knows `a` as `mini` from now on, at `lan`, and has logged in to it.
    async fn knows(&self, a: &Rig, key: &Key, lan: &[String]) {
        devices::knows(&self.home, &a.svc, &a.id, key, lan).await;
    }

    /// Its `hosts.json` has the one device `id`, named `mini`, at `lan`.
    fn lists(&self, id: &str, lan: &[String]) {
        devices::lists(&self.home, id, lan);
    }

    fn file(&self, name: &str, text: &str) -> String {
        let p = self.files.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    }

    /// Every line of the trace so far.
    fn trace(&self) -> Vec<Value> {
        trace_of(&self.root, &self.id)
    }

    /// No name of a handed-over file is in the running log.
    fn log_has_no(&self, word: &str) {
        let log = std::fs::read_to_string(self.home.join("logs/service.log")).unwrap_or_default();
        assert!(!log.contains(word), "{log}");
    }
}

/// Every line of the trace of device `id` in the data root `root`.
fn trace_of(root: &Path, id: &str) -> Vec<Value> {
    let Ok(days) = std::fs::read_dir(root.join("devices").join(id).join("res-log")) else { return vec![] };
    let text: String = days.map(|d| std::fs::read_to_string(d.unwrap().path()).unwrap()).collect();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
}

/// The next line of `ipc` (a watch) in which session `t` is listed, skipping those that are not yet as `want` says.
async fn watched(ipc: &mut common::Ipc, t: &str, want: Option<u64>) -> Value {
    let end = Instant::now() + WAIT;
    loop {
        let v = ipc.next().await;
        let row = v["terms"].as_array().into_iter().flatten().find(|r| r["id"] == t).cloned();
        if let Some(r) = row.filter(|r| r["files"].as_u64() == want) {
            return r;
        }
        assert!(Instant::now() < end && !v.is_null(), "no row of {t} with files {want:?}: {v}");
    }
}

#[tokio::test]
async fn a_watch_tells_the_files_a_session_handed_over() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    let mut ipc = common::Ipc::open(&a.svc, &a.home).await;
    ipc.send(json!({"cmd":"term_watch"})).await;
    // None handed over: no field.
    let r = watched(&mut ipc, &t, None).await;
    assert!(r.get("files").is_none(), "{r}");
    let f = a.file("x.md", "hi");
    let put = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!(put["ok"], true, "{put}");
    // The worker said nothing new: the count alone makes the line.
    assert_eq!(watched(&mut ipc, &t, Some(1)).await["files"], 1);
}

#[tokio::test]
async fn a_file_in_the_data_root_is_own_and_not_counted() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let (_win, t) = a.term("res", &[]).await;
    let own = a.root.join("own.md");
    std::fs::write(&own, "x").unwrap();
    let f = a.file("x.md", "hi");
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[own.to_str().unwrap(), f]})).await;
    assert_eq!(r["ok"], true, "{r}");
    let mut p = Phone::of(&a, &key).await;
    // On this device, and on a phone.
    for l in [a.ipc(json!({"cmd":"res_ls","term":t})).await, p.call(json!({"cmd":"res_ls","id":a.id,"term":t})).await] {
        let own_of = |name: &str| l["items"].as_array().unwrap().iter().find(|i| i["path"].as_str().unwrap().ends_with(name)).unwrap().get("own").cloned();
        assert_eq!((own_of("own.md"), own_of("x.md")), (Some(json!(true)), None), "{l}");
    }
    let mut ipc = common::Ipc::open(&a.svc, &a.home).await;
    ipc.send(json!({"cmd":"term_watch"})).await;
    assert_eq!(watched(&mut ipc, &t, Some(1)).await["files"], 1);
}

#[tokio::test]
async fn add_then_ls_on_this_device() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    let f = a.file("报告 1.md", "hello");
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!((&r["ok"], &r["skipped"]), (&json!(true), &json!([])), "{r}");
    assert_eq!(r["added"][0]["path"], f.as_str(), "{r}");
    let addr = r["added"][0]["addr"].as_str().unwrap();
    assert_eq!(res_addr::parse(addr), Some((a.id.clone(), t.clone(), f.clone())));

    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!((&l["ok"], &l["device"], &l["term"]), (&json!(true), &json!(a.id), &json!(t)), "{l}");
    let items = l["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{l}");
    let i = &items[0];
    assert_eq!((&i["addr"], &i["path"], &i["how"], &i["by"]), (&json!(addr), &json!(f), &json!("said"), &json!(t)), "{i}");
    assert_eq!((&i["exists"], &i["size"]), (&json!(true), &json!(5)), "{i}");
    assert!(i["at"].as_u64().unwrap() > 1_700_000_000_000, "{i}");

    let lines = a.trace();
    assert_eq!(lines.len(), 1, "{lines:?}");
    let want = json!({"ts":i["at"],"op":"add","dir":"local","peer":null,"term":t,"path":f,"bytes":5,"how":"said","ui":false,"result":"ok"});
    assert_eq!(lines[0], want);
    let dir = a.root.join("devices").join(&a.id).join("res-log");
    assert_eq!(mode(&dir), 0o700);
    assert_eq!(mode(&std::fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path()), 0o600);

    // Again: still told its address, listed once.
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!(r["added"][0]["addr"], addr, "{r}");
    // The file goes: it stays listed, as gone.
    std::fs::remove_file(&f).unwrap();
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(l["items"].as_array().unwrap().len(), 1, "{l}");
    assert_eq!((&l["items"][0]["exists"], &l["items"][0]["size"]), (&json!(false), &Value::Null), "{l}");
    a.log_has_no("报告");
}

#[tokio::test]
async fn add_skips_what_cannot_be_read() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    // A folder is handed over as one (`local::add`); an app bundle is not.
    std::fs::create_dir(a.files.join("Foo.app")).unwrap();
    let paths = [a.files.join("none.md"), a.files.join("Foo.app"), a.home.join("x")].map(|p| p.to_str().unwrap().to_string());
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":paths})).await;
    assert_eq!((&r["ok"], &r["added"]), (&json!(true), &json!([])), "{r}");
    let want: Vec<Value> = paths.iter().zip(["no file", "not a file", "denied"]).map(|(p, w)| json!({"path": p, "why": w})).collect();
    assert_eq!(r["skipped"], json!(want));
    let results: Vec<Value> = a.trace().iter().map(|l| l["result"].clone()).collect();
    assert_eq!(results, ["no file", "not a file", "denied"]);
    assert_eq!(a.ipc(json!({"cmd":"res_ls","term":t})).await["items"], json!([]));
}

#[tokio::test]
async fn ended_session_has_no_list() {
    let a = Rig::start().await;
    let (win, t) = a.term("res", &[]).await;
    let f = a.file("a.md", "x");
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!(r["added"].as_array().unwrap().len(), 1, "{r}");
    drop(win);
    let end = Instant::now() + WAIT;
    let gone = loop {
        let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
        if l["ok"] != true || Instant::now() > end {
            break l;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(gone, json!({"ok":false,"error":"no session"}));
    assert_eq!(a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await, json!({"ok":false,"error":"no session"}));
    let (_win, t2) = a.term("res", &[&t]).await;
    let l = a.ipc(json!({"cmd":"res_ls","term":t2})).await;
    assert_eq!((&l["ok"], &l["items"]), (&json!(true), &json!([])), "{l}");
}

#[tokio::test]
async fn an_unanswered_question_is_not_an_ended_session() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    let f = a.file("a.md", "x");
    a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    std::fs::write(a.home.join("term.json"), r#"{"allow":false}"#).unwrap();
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(l, json!({"ok":false,"error":"terminal sessions are off"}));
    std::fs::write(a.home.join("term.json"), r#"{"allow":true}"#).unwrap();
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(l["items"].as_array().map(Vec::len), Some(1), "{l}");
}

#[tokio::test]
async fn a_session_left_out_of_an_answer_is_asked_for_again_and_keeps_its_list() {
    let bins = bins();
    let miss = bins.path().join("miss-lists");
    let a = Rig::start_on(bins).await;
    // The grace is for ids with a key only, and the fake's own session has a name there.
    std::fs::write(a.home.join("term.json"), r#"{"allow":true,"fake_rows":["00000000000000aa"]}"#).unwrap();
    let (t, f) = ("term:pty:00000000000000aa", a.file("a.md", "x"));
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!(r["added"].as_array().map(Vec::len), Some(1), "{r}");
    // Left out once: asked again, and there it is.
    std::fs::write(&miss, "1").unwrap();
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(l["items"].as_array().map(Vec::len), Some(1), "{l}");
    // Left out twice: no session now, but the list is still there when it answers again.
    std::fs::write(&miss, "2").unwrap();
    assert_eq!(a.ipc(json!({"cmd":"res_ls","term":t})).await, json!({"ok":false,"error":"no session"}));
    assert_eq!(std::fs::read_to_string(&miss).unwrap(), "0", "asked twice, no more");
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(l["items"].as_array().map(Vec::len), Some(1), "{l}");
}

#[tokio::test]
async fn more_files_than_a_list_holds_are_refused() {
    let a = Rig::start_on(bins()).await;
    let paths = vec![a.file("a.md", "x"); 501];
    let r = a.ipc(json!({"cmd":"res_add","term":"term:pty:work","paths":paths})).await;
    assert_eq!(r, json!({"ok":false,"error":"too many"}));
    assert!(a.trace().is_empty());
    let r = a.ipc(json!({"cmd":"res_add","term":"term:pty:work","paths":paths[1..]})).await;
    assert_eq!(r["added"].as_array().map(Vec::len), Some(500));
}

#[tokio::test]
async fn a_trace_that_cannot_be_written_fails_nothing() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    std::fs::write(a.root.join("devices").join(&a.id).join("res-log"), "a file").unwrap();
    let f = a.file("报告.md", "x");
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    assert_eq!(r["added"].as_array().map(Vec::len), Some(1), "{r}");
    assert_eq!(wait_log(&a.home, "res_log_failed", |_| true).await["lvl"], "warn");
    a.log_has_no("报告");
}

#[tokio::test]
async fn without_a_data_root_it_is_not_supported() {
    let a = service().await;
    for cmd in [json!({"cmd":"res_add","term":"term:pty:a","paths":["/x"]}), json!({"cmd":"res_ls","term":"term:pty:a"})] {
        assert_eq!(ipc_once(&a.svc, a.home.path(), cmd).await, json!({"ok":false,"error":"not supported"}));
    }
    // A put or get names this device, not the other one.
    for cmd in [json!({"cmd":"res_put","to":"123456789/term:pty:a","file":"/x"}), json!({"cmd":"res_get","addr":"rapp://123456789/term:pty:a/x"})] {
        assert_eq!(ipc_once(&a.svc, a.home.path(), cmd).await, json!({"ok":false,"error":"no data here"}));
    }
}

/// The deny list is about places in the home directory. Run in a process of its own: the variable is the whole process's.
#[tokio::test]
async fn without_a_home_nothing_is_read_or_handed_over() {
    for home in [None, Some(""), Some("a/b")] {
        let mut c = tokio::process::Command::new(std::env::current_exe().unwrap());
        c.args(["--exact", "in_a_process_without_a_home", "--ignored"]).env_remove("HOME").env_remove("USERPROFILE");
        if let Some(h) = home {
            c.env("HOME", h);
        }
        let o = c.output().await.unwrap();
        let said = String::from_utf8_lossy(&o.stdout);
        assert!(o.status.success() && said.contains("1 passed"), "{home:?}: {said}{}", String::from_utf8_lossy(&o.stderr));
    }
}

#[tokio::test]
#[ignore = "run by without_a_home_nothing_is_read_or_handed_over"]
async fn in_a_process_without_a_home() {
    let (a, c) = pair().await;
    let f = a.file("a.md", "x");
    assert_eq!(a.ipc(json!({"cmd":"res_add","term":WORK,"paths":[f]})).await, err("not supported"));
    assert!(a.listed(WORK).await.is_empty());
    let addr = res_addr::format(&a.id, WORK, &f);
    assert_eq!(c.get(&addr).await, err("not supported"), "the other device's lack");
    assert_eq!(a.get(&addr).await, err("no data here"));
    assert_eq!(c.put(&to_work(), Path::new(&f)).await, err("no data here"));
}

// ---- the lists and a restart ----

#[tokio::test]
async fn a_list_outlives_the_service() {
    let key = Key::new_local();
    let mut a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (_win, t) = a.term("res", &[]).await;
    let (f, addr) = a.hand(&t, "报告.md", b"hello").await;
    let before = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert_eq!(mode(&a.home.join("res-lists.json")), 0o600);
    a.restart(|_| ()).await;
    assert_eq!(a.ipc(json!({"cmd":"res_ls","term":t})).await, before);
    c.lists(&a.id, &[a_addr(&a.svc).to_string()]);
    assert_eq!(c.get(&addr).await["fresh"], true);
    assert_eq!(std::fs::read(c.copy(&a.id, &f)).unwrap(), b"hello");
    a.log_has_no("报告");
}

/// A session of the fake `rapp-term` with a key, which is never given to another.
const KEYED: &str = "term:pty:00000000000000aa";

#[tokio::test]
async fn only_the_list_of_an_id_never_given_twice_is_kept() {
    let (mut a, c) = pair().await;
    std::fs::write(a.home.join("term.json"), r#"{"allow":true,"fake_rows":["00000000000000aa"]}"#).unwrap();
    a.hand(WORK, "named.md", b"x").await;
    assert_eq!(a.kept(), "", "nothing to keep");
    // Handed over by a program, and sent by another device.
    let (f, _) = a.hand(KEYED, "keyed.md", b"x").await;
    let sent = c.put(&format!("mini/{KEYED}"), Path::new(&c.file("sent.md", "x"))).await;
    let want = [f.to_str().unwrap(), sent["path"].as_str().unwrap_or_else(|| panic!("{sent}"))];
    a.hand(WORK, "named-2.md", b"x").await;
    assert!(a.kept().contains("keyed.md") && !a.kept().contains("named") && !a.kept().contains(WORK), "{}", a.kept());
    a.restart(|_| ()).await;
    assert_eq!(a.listed(KEYED).await, want);
    assert!(a.listed(WORK).await.is_empty());
}

#[tokio::test]
async fn what_the_file_of_the_lists_says_is_checked_like_the_rest() {
    let (mut a, _c) = pair().await;
    std::fs::write(a.home.join("term.json"), r#"{"allow":true,"fake_rows":["00000000000000aa"]}"#).unwrap();
    let (f, _) = a.hand(KEYED, "a.md", b"x").await;
    let secret = std::fs::canonicalize(&a.home).unwrap().join("secret");
    std::fs::write(&secret, "k").unwrap();
    a.restart(|a| std::fs::write(a.home.join("res-lists.json"), a.kept().replace(f.to_str().unwrap(), secret.to_str().unwrap())).unwrap()).await;
    assert_eq!(a.listed(KEYED).await, [secret.to_str().unwrap()]);
    assert_eq!(a.get(&res_addr::format(&a.id, KEYED, secret.to_str().unwrap())).await, err("denied"));
    // One that cannot be read is no list, and says nothing of what is in it.
    a.restart(|a| std::fs::write(a.home.join("res-lists.json"), r#"{"lists":{"term:pty:00000000000000aa":"/secret"}}"#).unwrap()).await;
    assert!(a.listed(KEYED).await.is_empty());
    assert_eq!(wait_log(&a.home, "res_lists_unreadable", |_| true).await["lvl"], "warn");
    a.log_has_no("secret");
    a.hand(KEYED, "b.md", b"x").await;
    assert!(a.kept().contains("b.md"), "{}", a.kept());
}

// ---- another device ----

#[tokio::test]
async fn another_device_sees_the_list() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let (_win, t) = a.term("res", &[]).await;
    let f = a.file("报告 1.md", "hello");
    a.ipc(json!({"cmd":"res_add","term":t,"paths":[f]})).await;
    let local = a.ipc(json!({"cmd":"res_ls","term":t})).await;

    let b = visitor();
    let conn = dial2(a_addr(&a.svc), &b.id).await;
    let r = req2(&conn, &b.id, &a.id, Some(&key), json!({"op":"res_list","term":t})).await.unwrap();
    assert_eq!(r["items"][0]["path"], f.as_str(), "{r}");
    assert_eq!(r, local);
    assert_eq!(r["looked"], true, "{r}");
    assert_eq!(r.get("opens"), with_opens(json!({})).get("opens"), "{r}");
    // An app asks again and again, so only a refusal is in the access record: who asked and why not, not for which.
    let (none, conn) = ("term:pty:none", dial2(a_addr(&a.svc), &b.id).await);
    assert_eq!(req2(&conn, &b.id, &a.id, Some(&key), json!({"op":"res_list","term":none})).await.unwrap(), err("no session"));
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_list").await;
    assert_eq!((&l["result"], &l["name"]), (&json!("no session"), &json!("test-b")), "{l}");
    a.log_has_no(&t);
    a.log_has_no(none);
    a.log_has_no("报告");
    assert_eq!(a.trace().len(), 1, "looking leaves no trace line");

    // Through the other device's own service and program.
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    for device in ["mini", "MINI", a.id.as_str()] {
        let r = b.ipc(json!({"cmd":"res_ls","device":device,"term":t})).await;
        assert_eq!((&r["device"], &r["name"]), (&json!(a.id), &json!("mini")), "{r}");
        assert_eq!((&r["ok"], &r["term"], &r["items"], &r["looked"]), (&json!(true), &json!(t), &local["items"], &json!(true)), "{r}");
    }
    let r = rapp(&b, None, &["ls", &format!("mini/{t}")]).await;
    assert_eq!((r.code, r.out.lines().count()), (0, 2), "{}{}", r.out, r.err);
    assert!(r.out.trim_end().ends_with(local["items"][0]["addr"].as_str().unwrap()), "{}", r.out);
    let r = rapp(&b, None, &["ls", &format!("mini/{t}"), "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!(v, json!({"ok":true,"device":a.id,"name":"mini","term":t,"items":local["items"]}));

    // Its refusals come back too; a device nobody knows is not asked.
    let r = b.ipc(json!({"cmd":"res_ls","device":"mini","term":"term:pty:none"})).await;
    assert_eq!(r, json!({"ok":false,"error":"no session","device":a.id,"name":"mini"}));
    let r = b.ipc(json!({"cmd":"res_ls","device":"nobody","term":t})).await;
    assert_eq!(r, json!({"ok":false,"error":"unknown name"}));
    // An id need not be in the list, as for a get or put.
    let r = b.ipc(json!({"cmd":"res_ls","device":"234567891","term":t})).await;
    assert_eq!(r, json!({"ok":false,"error":"offline","device":"234567891","name":"234567891"}));
    // A name that means this device is answered here.
    let r = a.ipc(json!({"cmd":"res_ls","device":"test-a","term":t})).await;
    assert_eq!((&r["device"], &r["name"], &r["items"]), (&json!(a.id), &json!("test-a"), &local["items"]), "{r}");
}

#[tokio::test]
async fn list_is_refused_like_terminals() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let b = visitor();
    let t = "term:pty:work";
    let ops = [
        json!({"op":"res_list","term":t}),
        json!({"op":"res_get","term":t,"path":"/etc/hosts"}),
        json!({"op":"res_put","term":t,"name":"a.png","size":1}),
        json!({"op":"res_open","term":t,"path":"/etc/hosts"}),
    ];
    // One that has not logged in.
    for op in &ops {
        let conn = dial2(a_addr(&a.svc), &b.id).await;
        let mut s = hello_and_send_guest(&conn, &b.id, &a.id, &key, op.clone()).await.unwrap();
        assert_eq!(read_json(&mut s).await.unwrap(), err("password required"), "{op}");
    }
    for (config, why) in [(r#"{"allow":false}"#, "terminal sessions are off"), ("{", "term.json is invalid")] {
        std::fs::write(a.home.join("term.json"), config).unwrap();
        for op in [&[json!({"op":"list_terms"})][..], &ops[..]].concat() {
            let conn = dial2(a_addr(&a.svc), &b.id).await;
            assert_eq!(req2(&conn, &b.id, &a.id, Some(&key), op.clone()).await.unwrap(), err(why), "{op}");
        }
    }
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_get").await;
    assert_eq!(l["result"], "terminal sessions are off", "{l}");
    a.log_has_no("/etc/hosts");
    a.log_has_no("a.png");
}

/// A device `123456789` on 127.0.0.1 that lets everyone with `key` in, answers `ping`, and everything else with `reply`.
fn fake_device(key: &Key, reply: Value) -> (String, quinn::Endpoint) {
    fake_device_with(key, move |_, mut s, _| {
        let reply = reply.clone();
        Box::pin(async move {
            let _ = write_json(&mut s, &reply).await;
            let _ = s.shutdown().await;
        })
    })
}

#[tokio::test]
async fn old_device_says_so() {
    let key = Key::new_local();
    let (addr, _ep) = fake_device(&key, err("unknown op"));
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.lists("123456789", &[addr]);
    let r = b.ipc(json!({"cmd":"res_ls","device":"mini","term":"term:pty:a"})).await;
    assert_eq!(r, json!({"ok":false,"error":"unknown op","device":"123456789","name":"mini"}));
    let r = rapp(&b, None, &["ls", "mini/term:pty:a"]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim()), (5, "", "mini 的版本太旧，不支持资源"));
}

#[tokio::test]
async fn old_device_has_no_res_dir() {
    let key = Key::new_local();
    let (addr, _ep) = fake_device(&key, err("unknown op"));
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.lists("123456789", &[addr]);
    let r = b.ipc(json!({"cmd":"res_dir","addr":res_addr::format("123456789", "term:pty:a", "/d")})).await;
    assert_eq!(r, err("unknown op"));
}

#[tokio::test]
async fn what_another_device_answers_is_not_taken_at_its_word() {
    let key = Key::new_local();
    let item = json!({"addr":"rapp://999999999/x/y","path":"/tmp/\u{1b}[31m a.md","how":"\u{1b}[2J","by":7,"at":"x","size":3,"exists":true,"more":1});
    let (addr, _ep) = fake_device(&key, json!({"ok":true,"device":"999999999","name":"本机","term":"other","items":[item, {"addr":"rapp://1/2/3"}, 5]}));
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.lists("123456789", &[addr]);
    let want = res_addr::format("123456789", "term:pty:a", "/tmp/\u{1b}[31m a.md");
    let r = b.ipc(json!({"cmd":"res_ls","device":"mini","term":"term:pty:a"})).await;
    let items = json!([{"addr":want,"path":"/tmp/\u{1b}[31m a.md","how":"\u{1b}[2J","by":null,"at":null,"size":3,"exists":true}]);
    assert_eq!(r, json!({"ok":true,"device":"123456789","name":"mini","term":"term:pty:a","items":items}));
    let r = rapp(&b, None, &["ls", "mini/term:pty:a"]).await;
    assert!(r.code == 0 && r.out.trim_end().ends_with(&want) && !r.out.contains('\u{1b}'), "{:?}", r.out);
}

/// 500 files with long names: more than a stream in a channel through the relay may have on its way at once (1 MiB), and
/// far more than an ordinary reply may be. Over the LAN, and through the relay.
#[tokio::test]
async fn a_full_list_of_long_paths_reaches_another_device() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    let long = "长".repeat(80);
    std::fs::create_dir(a.files.join(&long)).unwrap();
    let paths: Vec<String> = (0..500).map(|i| a.file(&format!("{long}/{long}{i}.md"), "x")).collect();
    let t = "term:pty:work";
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":paths})).await;
    assert_eq!(r["added"].as_array().map(Vec::len), Some(500), "{}", r["error"]);
    // Second, no address is known: the relay is the only way.
    for lan in [vec![a_addr(&a.svc).to_string()], vec![]] {
        let b = Rig::start_with(bins(), on.clone()).await;
        b.knows(&a, &rig.key, &lan).await;
        let r = b.ipc(json!({"cmd":"res_ls","device":"mini","term":t})).await;
        assert!(r.to_string().len() > rapp_conn::mux::WINDOW as usize, "{lan:?}: {}", r["error"]);
        let got: Vec<&str> = r["items"].as_array().unwrap().iter().map(|i| i["path"].as_str().unwrap()).collect();
        assert!(got == paths, "{} of them", got.len());
        // Only a refusal is in the access record.
        assert_eq!(b.ipc(json!({"cmd":"res_ls","device":"mini","term":"term:pty:none"})).await["error"], "no session");
    }
    wait_log(&a.home, "request", |v| v["op"] == "res_list" && v["path"] == "relay").await;
    let ways: Vec<Value> = log_events(&a.home).iter().filter(|v| v["op"] == "res_list").map(|v| v["path"].clone()).collect();
    assert_eq!(ways, ["lan", "relay"]);
}

// ---- files on the screen ----

impl Rig {
    /// A new session in the scratch dir with `rows` on its screen, its id, and its list once that has `n` items.
    async fn shows(&self, rows: &[&str], n: usize) -> (Win, String, Vec<Value>) {
        self.showing(rows, n, false).await
    }

    /// `shows`, with the folders on the list too.
    async fn shows_dirs(&self, rows: &[&str], n: usize) -> (Win, String, Vec<Value>) {
        self.showing(rows, n, true).await
    }

    async fn showing(&self, rows: &[&str], n: usize, dirs: bool) -> (Win, String, Vec<Value>) {
        let script = r#"cd "$0" && printf '%s\n' "$@"; exec cat"#;
        let cmd = [&["/bin/sh", "-c", script, self.files.to_str().unwrap()], rows].concat();
        let win = Win::run(&self.home.join("term"), &self.files, "screen", &cmd);
        let t = self.term_id("screen", &[]).await;
        let end = Instant::now() + WAIT;
        loop {
            let l = self.ipc(json!({"cmd":"res_ls","term":t,"dirs":dirs})).await;
            let items = l["items"].as_array().cloned().unwrap_or_default();
            if items.len() >= n {
                return (win, t, items);
            }
            assert!(Instant::now() < end, "{l}: {}", win.output());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// `docs/<name>` in the scratch dir.
    fn doc(&self, name: &str) -> String {
        std::fs::create_dir_all(self.files.join("docs")).unwrap();
        self.file(&format!("docs/{name}"), "hello")
    }

    /// A person's tap on `addr`.
    async fn tap(&self, addr: &Value) -> Value {
        self.ipc(json!({"cmd":"res_get","addr":addr,"ui":true})).await
    }
}

#[tokio::test]
async fn a_path_on_the_screen_is_listed() {
    let a = Rig::start().await;
    let f = a.doc("a.md");
    let (_win, t, items) = a.shows(&["docs/a.md"], 1).await;
    let want = json!([{"addr":res_addr::format(&a.id, &t, &f),"path":f,"how":"screen","by":t,"at":items[0]["at"],"size":5,"exists":true,"seen":["docs/a.md"]}]);
    assert_eq!(json!(items), want);
    assert!(items[0]["at"].as_u64().unwrap() > 1_700_000_000_000, "{items:?}");
    // Looking is no change and leaves no trace, however often.
    assert_eq!(a.ipc(json!({"cmd":"res_ls","term":t})).await["items"], want);
    assert_eq!((a.kept().as_str(), a.trace().len()), ("", 0));
    a.log_has_no("a.md");
}

#[tokio::test]
async fn a_screen_item_needs_a_person() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (one, two, said) = (a.doc("one.md"), a.doc("two.md"), a.file("said.md", "x"));
    let (_win, t, items) = a.shows(&["docs/one.md", "docs/two.md"], 2).await;
    // The other device has the same list.
    let l = c.ipc(json!({"cmd":"res_ls","device":"mini","term":t})).await;
    assert_eq!(l["items"], json!(items), "{l}");
    let addr = |f: &str| json!(res_addr::format(&a.id, &t, f));

    let first = addr(&one);
    assert_eq!(c.get(first.as_str().unwrap()).await, err("needs a person"));
    assert!(!a.trace().iter().any(|l| l["op"] == "ok"));
    let r = c.tap(&first).await;
    assert_eq!((&r["ok"], &r["fresh"]), (&json!(true), &json!(true)), "{r}");
    assert_eq!(std::fs::read(c.copy(&a.id, Path::new(&one))).unwrap(), b"hello");
    assert_eq!(c.get(first.as_str().unwrap()).await["ok"], true);
    assert_eq!(c.tap(&first).await["ok"], true);
    let mut line = a.traced("ok", 1).await.remove(0);
    assert!(line["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(line, json!({"ts":null,"op":"ok","dir":"out","peer":c.id,"term":t,"path":one,"bytes":0,"how":"screen","ui":true,"result":"ok"}));
    assert!(a.kept().contains("one.md") && !a.kept().contains("two.md"), "{}", a.kept());

    // On the device itself.
    let second = addr(&two);
    assert_eq!(a.get(second.as_str().unwrap()).await, err("needs a person"));
    assert_eq!(a.tap(&second).await["path"], two.as_str());
    assert_eq!(a.get(second.as_str().unwrap()).await["ok"], true);
    let mut line = a.traced("ok", 2).await.remove(1);
    line["ts"] = Value::Null;
    assert_eq!(line, json!({"ts":null,"op":"ok","dir":"local","peer":null,"term":t,"path":two,"bytes":0,"how":"screen","ui":true,"result":"ok"}));

    // What was handed over needs no tap, so one on it is none.
    a.ipc(json!({"cmd":"res_add","term":t,"paths":[said]})).await;
    assert_eq!((&c.tap(&addr(&said)).await["ok"], &a.tap(&addr(&said)).await["ok"]), (&json!(true), &json!(true)));
    a.traced("ok", 2).await;
    c.traced("ok", 0).await;
    a.log_has_no("one.md");
}

/// A folder written on the screen: another device that knows folders lists what is right in it, and a person there can
/// get a file of it, which then joins the list. Nothing deeper, and nothing hidden.
#[tokio::test]
async fn a_folder_on_the_screen_opens_one_level() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (doc, docs) = (a.doc("a.md"), a.files.join("docs"));
    a.file("docs/.env", "secret");
    std::fs::create_dir(docs.join("sub")).unwrap();
    let (_win, t, _) = a.shows_dirs(&["docs/"], 1).await;
    let addr = |p: &Path| res_addr::format(&a.id, &t, p.to_str().unwrap());

    // Only one that asks for folders is told of them.
    let l = c.ipc(json!({"cmd":"res_ls","device":"mini","term":t,"dirs":true})).await;
    let item = &l["items"][0];
    assert_eq!((&item["path"], &item["dir"], &item["seen"], &item["size"]), (&json!(docs), &json!(true), &json!(["docs/"]), &Value::Null), "{l}");
    assert_eq!(c.ipc(json!({"cmd":"res_ls","device":"mini","term":t})).await["items"], json!([]));

    let r = c.ipc(json!({"cmd":"res_dir","addr":addr(&docs)})).await;
    let names: Vec<&str> = r["items"].as_array().unwrap_or_else(|| panic!("{r}")).iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["sub", "a.md"], "{r}");
    assert_eq!((&r["path"], &r["more"], r["items"][0].get("enter")), (&json!(docs), &json!(0), None), "{r}");
    let file = addr(Path::new(&doc));
    assert_eq!((&r["items"][1]["addr"], &r["items"][1]["size"]), (&json!(file), &json!(5)), "{r}");

    // A file of it needs a person, and is on the list from then on.
    assert_eq!(c.get(&file).await, err("not handed over"));
    let got = c.tap(&json!(file)).await;
    assert_eq!(got["ok"], true, "{got}");
    assert_eq!(std::fs::read(c.copy(&a.id, Path::new(&doc))).unwrap(), b"hello");
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    assert!(l["items"].as_array().unwrap().iter().any(|i| i["path"] == doc.as_str() && i["how"] == "screen"), "{l}");
    let kept: Value = serde_json::from_str(&a.kept()).unwrap();
    let kept_ok = kept["lists"][&t].as_array().into_iter().flatten().any(|g| g["path"] == doc.as_str() && g["how"] == "screen" && g["ok"] == true);
    assert!(kept_ok, "{kept}");
    assert_eq!(c.get(&file).await["ok"], true);

    // What is hidden, and what lies deeper, is not.
    assert_eq!(c.tap(&json!(addr(&docs.join(".env")))).await, err("not handed over"));
    assert_eq!(c.ipc(json!({"cmd":"res_dir","addr":addr(&docs.join("sub"))})).await, err("not handed over"));
    let lists = a.traced("dir", 2).await;
    let lists: Vec<(&Value, &Value, &Value)> = lists.iter().map(|l| (&l["path"], &l["peer"], &l["result"])).collect();
    assert_eq!(lists, [(&json!(docs), &json!(c.id), &json!("ok")), (&json!(docs.join("sub")), &json!(c.id), &json!("not handed over"))]);
    let taps = a.traced("ok", 2).await;
    let taps: Vec<(&Value, &Value)> = taps.iter().map(|l| (&l["path"], &l["how"])).collect();
    assert_eq!(taps, [(&json!(docs), &json!("screen")), (&json!(doc), &json!("screen"))]);
    a.log_has_no("a.md");
}

/// The deny list is about places in the home directory: run in a process of its own, with a home of its own.
#[tokio::test]
async fn what_is_not_there_or_denied_is_not_listed() {
    let home = tempfile::tempdir().unwrap();
    // Built here, where cargo has its own home.
    common::live_term::real_term();
    let mut c = tokio::process::Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "in_a_process_with_its_own_home", "--ignored"]).env("HOME", home.path()).env("RAPP_TEST_HOME", home.path());
    let o = c.output().await.unwrap();
    let said = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&o.stderr));
}

#[tokio::test]
#[ignore = "run by what_is_not_there_or_denied_is_not_listed"]
async fn in_a_process_with_its_own_home() {
    // Never in the home of whoever runs the tests.
    let home = std::env::var_os("RAPP_TEST_HOME").filter(|h| std::env::var_os("HOME").as_ref() == Some(h)).expect("a home for the test");
    let home = std::fs::canonicalize(home).unwrap();
    std::fs::create_dir(home.join(".ssh")).unwrap();
    for f in [".ssh/id.md", "ok.md"] {
        std::fs::write(home.join(f), "k").unwrap();
    }
    let a = Rig::start().await;
    let f = a.doc("a.md");
    std::fs::create_dir(a.files.join("docs/dir.d")).unwrap();
    std::fs::write(a.home.join("secret.md"), "k").unwrap();
    std::os::unix::fs::symlink(home.join(".ssh"), a.files.join("link")).unwrap();
    let secret = a.home.join("secret.md");
    let rows = ["docs/none.md", "docs/dir.d", "./docs", "~/.ssh/id.md", "~/.ssh/none.md", "link/id.md", secret.to_str().unwrap(), "~/ok.md", "docs/a.md"];
    let (_win, _, items) = a.shows(&rows, 2).await;
    let got: Vec<_> = items.iter().map(|i| (i["path"].as_str().unwrap(), &i["seen"])).collect();
    assert_eq!(got, [(home.join("ok.md").to_str().unwrap(), &json!(["~/ok.md"])), (f.as_str(), &json!(["docs/a.md"]))]);

    // Nor does a document bring it there.
    std::fs::write(home.join("ok.md"), "![](.ssh/id.md) ![](ok.png)").unwrap();
    std::fs::write(home.join("ok.png"), "x").unwrap();
    let t = items[0]["by"].as_str().unwrap();
    assert_eq!(a.tap(&items[0]["addr"]).await["ok"], true);
    let mut listed = a.listed(t).await;
    listed.sort();
    let mut want = [home.join("ok.md"), home.join("ok.png"), f.into()].map(|p| p.to_str().unwrap().to_string());
    want.sort();
    assert_eq!(listed, want);
}

#[tokio::test]
async fn a_said_file_on_the_screen_has_seen() {
    let a = Rig::start().await;
    let (f, off) = (a.doc("a.md"), a.doc("b.md"));
    let (_win, t, _) = a.shows(&["docs/a.md", "see ./docs/a.md:12."], 1).await;
    a.ipc(json!({"cmd":"res_add","term":t,"paths":[f, off]})).await;
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    let item = |f: &str| l["items"].as_array().unwrap().iter().find(|i| i["path"] == f).unwrap_or_else(|| panic!("{l}"));
    assert_eq!(l["items"].as_array().unwrap().len(), 2, "{l}");
    // The lowest on the screen first.
    assert_eq!((&item(&f)["how"], &item(&f)["seen"]), (&json!("said"), &json!(["./docs/a.md", "docs/a.md"])), "{l}");
    assert!(item(&off).get("seen").is_none(), "{l}");
}

// ---- get ----

/// The session of the fake `rapp-term`.
const WORK: &str = "term:pty:work";

#[tokio::test]
async fn a_link_into_a_denied_place_is_not_handed_over() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    // `<data dir>/local/` stands for `~/.ssh`, which no test may touch.
    std::fs::write(a.home.join("secret"), "k").unwrap();
    let link = a.files.join("link.md");
    std::os::unix::fs::symlink(a.home.join("secret"), &link).unwrap();
    let r = a.ipc(json!({"cmd":"res_add","term":t,"paths":[link]})).await;
    assert_eq!((&r["ok"], &r["added"], &r["skipped"][0]["why"]), (&json!(true), &json!([]), &json!("denied")), "{r}");
    assert_eq!(a.ipc(json!({"cmd":"res_ls","term":t})).await["items"], json!([]));
    assert_eq!(a.trace()[0]["result"], "denied");
    a.log_has_no("secret");
}

/// A, and C, which knows it as `mini` on the LAN; both with the fake `rapp-term`.
async fn pair() -> (Rig, Rig) {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    (a, c)
}

fn noise(n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    rand::RngCore::fill_bytes(&mut rand::rng(), &mut b);
    b
}

fn mtime(p: &Path) -> SystemTime {
    std::fs::metadata(p).unwrap().modified().unwrap()
}

fn mtime_ms(p: &Path) -> u128 {
    mtime(p).duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis()
}

fn set_mtime(p: &Path, t: SystemTime) {
    std::fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
}

/// `<p>.rapp-part`.
fn part(p: &Path) -> PathBuf {
    PathBuf::from(format!("{}.rapp-part", p.display()))
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

/// Until `done`, within `WAIT`.
async fn until(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + WAIT;
    while !done() {
        assert!(Instant::now() < end, "{what}");
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

impl Rig {
    /// A file of its scratch dir with `bytes`, handed over by `term`: its path and address.
    async fn hand(&self, term: &str, name: &str, bytes: &[u8]) -> (PathBuf, String) {
        let p = self.files.join(name);
        std::fs::write(&p, bytes).unwrap();
        let r = self.ipc(json!({"cmd":"res_add","term":term,"paths":[p]})).await;
        (p, r["added"][0]["addr"].as_str().unwrap_or_else(|| panic!("{r}")).to_string())
    }

    async fn get(&self, addr: &str) -> Value {
        self.ipc(json!({"cmd":"res_get","addr":addr})).await
    }

    /// `get` of a file so big that how long it takes is up to the machine: waited for while `copy` grows, and given
    /// up on only once it has stood still for `still`.
    async fn get_while_it_grows(&self, addr: &str, copy: &Path, still: Duration) -> Value {
        let mut ipc = Ipc::open(&self.svc, &self.home).await;
        ipc.send(json!({"cmd":"res_get","addr":addr})).await;
        let got = || (size(&part(copy)), size(copy));
        let (mut had, mut since) = (got(), Instant::now());
        loop {
            match ipc.next_within(Duration::from_millis(100)).await {
                Some(r) if r.get("event").is_none() => return r,
                Some(_) => continue,
                None => {}
            }
            if got() != had {
                (had, since) = (got(), Instant::now());
            }
            assert!(since.elapsed() < still, "no reply for {addr}, and the copy stood still at {had:?}");
        }
    }

    /// Where it keeps what it got from `path` of device `id`.
    fn copy(&self, id: &str, path: &Path) -> PathBuf {
        self.root.join("files/from").join(id).join(path.strip_prefix("/").unwrap())
    }

    /// The `get` lines of its trace, once there are `n` of them.
    async fn gets(&self, n: usize) -> Vec<Value> {
        self.traced("get", n).await
    }

    /// The same for `op`.
    async fn traced(&self, op: &str, n: usize) -> Vec<Value> {
        let lines = || self.trace().into_iter().filter(|l| l["op"] == op).collect::<Vec<Value>>();
        until(&format!("{n} lines: {:?}", lines()), || lines().len() >= n).await;
        // One more would be on its way by now.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let l = lines();
        assert_eq!(l.len(), n, "{l:?}");
        l
    }
}

#[tokio::test]
async fn get_copies_the_bytes() {
    let (a, c) = pair().await;
    let bytes = noise(1 << 20);
    let (f, addr) = a.hand(WORK, "报告 1.bin", &bytes).await;
    set_mtime(&f, SystemTime::now() - Duration::from_secs(5000));
    let copy = c.copy(&a.id, &f);
    let r = c.get(&addr).await;
    assert_eq!(r, json!({"ok":true,"path":copy,"bytes":1 << 20,"fresh":true}));
    assert!(std::fs::read(&copy).unwrap() == bytes);
    assert_eq!(mtime_ms(&copy), mtime_ms(&f));
    assert!(!part(&copy).exists());
    assert_eq!(mode(&c.root.join("files/from")), 0o700);

    let mut line = json!({"op":"get","dir":"out","peer":c.id,"term":WORK,"path":f,"bytes":1 << 20,"how":"said","ui":false,"result":"ok"});
    let mut got = a.gets(1).await.remove(0);
    assert!(got["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
    line["ts"] = Value::Null;
    assert_eq!(got, line);
    (line["dir"], line["peer"], line["how"]) = (json!("in"), json!(a.id), Value::Null);
    got = c.gets(1).await.remove(0);
    got["ts"] = Value::Null;
    assert_eq!(got, line);
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_get").await;
    assert!(l["result"] == "ok" && !l.to_string().contains(WORK), "{l}");
    for x in [&a, &c] {
        x.log_has_no("报告");
    }
}

#[tokio::test]
async fn get_twice_moves_nothing() {
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a.bin", &noise(300_000)).await;
    assert_eq!(c.get(&addr).await["fresh"], true);
    let r = c.get(&addr).await;
    assert_eq!(r, json!({"ok":true,"path":c.copy(&a.id, &f),"bytes":300_000,"fresh":false}));
    assert_eq!(a.gets(1).await[0]["dir"], "out");
    let mine: Vec<Value> = c.gets(2).await.iter().map(|l| l["bytes"].clone()).collect();
    assert_eq!(mine, [300_000, 0]);
}

#[tokio::test]
async fn get_takes_the_newer_file() {
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a.bin", &noise(300_000)).await;
    let copy = c.copy(&a.id, &f);
    c.get(&addr).await;
    // Longer, shorter, empty, and of the same size.
    for (i, n) in [400_000, 1000, 0, 2000, 2000].into_iter().enumerate() {
        let bytes = noise(n);
        std::fs::write(&f, &bytes).unwrap();
        set_mtime(&f, SystemTime::now() + Duration::from_secs(60 * (i as u64 + 1)));
        let r = c.get(&addr).await;
        assert_eq!((&r["fresh"], &r["bytes"]), (&json!(true), &json!(n)), "{r}");
        assert!(std::fs::read(&copy).unwrap() == bytes, "{n}");
        assert_eq!(std::fs::read_dir(copy.parent().unwrap()).unwrap().count(), 1, "only the file");
    }
}

#[tokio::test]
async fn get_what_was_not_handed_over() {
    let (a, c) = pair().await;
    let f = a.file("secret.md", "x");
    let addr = res_addr::format(&a.id, WORK, &f);
    assert_eq!(c.get(&addr).await, err("not handed over"));
    assert!(!c.root.join("files/from").exists());
    for (l, dir) in [(a.gets(1).await, "out"), (c.gets(1).await, "in")] {
        assert_eq!((&l[0]["dir"], &l[0]["result"], &l[0]["bytes"]), (&json!(dir), &json!("not handed over"), &json!(0)), "{l:?}");
    }
    a.log_has_no("secret");
    c.log_has_no("secret");
    // A refusal that says nothing about the file is no reason to give out an old copy.
    let (f, addr) = a.hand(WORK, "b.md", b"old").await;
    c.get(&addr).await;
    std::fs::write(a.home.join("term.json"), r#"{"allow":false}"#).unwrap();
    assert_eq!(c.get(&addr).await, err("terminal sessions are off"));
    assert_eq!(std::fs::read(c.copy(&a.id, &f)).unwrap(), b"old");
}

#[tokio::test]
async fn get_resumes_from_the_part() {
    let (a, c) = pair().await;
    let bytes = noise(1 << 20);
    let (f, addr) = a.hand(WORK, "a.bin", &bytes).await;
    let copy = c.copy(&a.id, &f);
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(part(&copy), &bytes[..4096]).unwrap();
    set_mtime(&part(&copy), mtime(&f));
    let r = c.get(&addr).await;
    assert_eq!((&r["fresh"], &r["bytes"]), (&json!(true), &json!(1 << 20)), "{r}");
    assert!(std::fs::read(&copy).unwrap() == bytes);
    assert!(!part(&copy).exists());
    assert_eq!(a.gets(1).await[0]["bytes"], (1 << 20) - 4096);
    assert_eq!(c.gets(1).await[0]["bytes"], (1 << 20) - 4096);
}

#[tokio::test]
async fn get_asks_first_when_much_must_come() {
    let (a, c) = pair().await;
    let bytes = noise(300_000);
    let (f, addr) = a.hand(WORK, "a.bin", &bytes).await;
    let copy = c.copy(&a.id, &f);
    let get = |over: u64| c.ipc(json!({"cmd":"res_get","addr":addr,"ui":true,"ask_over":over}));
    let big = json!({"ok":false,"error":"big","size":300_000});
    assert_eq!(get(299_999).await, big);
    assert!(!c.root.join("files/from").exists(), "nothing came");
    // What a part has need not come.
    std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
    std::fs::write(part(&copy), &bytes[..100_000]).unwrap();
    set_mtime(&part(&copy), mtime(&f));
    assert_eq!(get(199_999).await, big);
    assert_eq!(size(&part(&copy)), 100_000);
    // Nobody got anything, so neither side says so.
    a.gets(0).await;
    c.gets(0).await;
    let here = |fresh: bool| json!({"ok":true,"path":copy,"bytes":300_000,"fresh":fresh});
    assert_eq!(get(200_000).await, here(true));
    assert!(std::fs::read(&copy).unwrap() == bytes);
    assert_eq!((&a.gets(1).await[0]["bytes"], &c.gets(1).await[0]["bytes"]), (&json!(200_000), &json!(200_000)));
    // Nothing must come for a copy that is still the same; all of it for an older one.
    assert_eq!(get(0).await, here(false));
    set_mtime(&f, SystemTime::now() + Duration::from_secs(60));
    assert_eq!(get(299_999).await, big);
    assert!(std::fs::read(&copy).unwrap() == bytes);
    // Without a limit it just comes.
    assert_eq!(c.get(&addr).await, here(true));
    // On the device itself nothing comes, and one that cannot be asked has no size to tell.
    assert_eq!(a.ipc(json!({"cmd":"res_get","addr":addr,"ui":true,"ask_over":0})).await["path"], json!(f));
    a.svc.stop();
    assert_eq!(get(0).await["stale"], true);
}

#[tokio::test]
async fn get_does_not_resume_another_version() {
    let (a, c) = pair().await;
    for n in [300_000, 200_000, 4000] {
        // The part is the first 5000 bytes of an older file of 200 000. The new one: larger, the same size, shorter than the part.
        let old = noise(200_000);
        let (f, addr) = a.hand(WORK, &format!("{n}.bin"), &old).await;
        let copy = c.copy(&a.id, &f);
        std::fs::create_dir_all(copy.parent().unwrap()).unwrap();
        std::fs::write(part(&copy), &old[..5000]).unwrap();
        set_mtime(&part(&copy), mtime(&f));
        let new = noise(n);
        std::fs::write(&f, &new).unwrap();
        set_mtime(&f, SystemTime::now() + Duration::from_secs(60));
        let r = c.get(&addr).await;
        assert_eq!((&r["ok"], &r["bytes"]), (&json!(true), &json!(n)), "{r}");
        assert!(std::fs::read(&copy).unwrap() == new, "{n}");
        assert!(!part(&copy).exists());
    }
}

#[tokio::test]
async fn get_after_the_session_ended() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (win, t) = a.term("res", &[]).await;
    let (f, addr) = a.hand(&t, "a.md", b"hello").await;
    let (_, never) = a.hand(&t, "b.md", b"x").await;
    let began = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert_eq!(c.get(&addr).await["fresh"], true);
    drop(win);
    let end = Instant::now() + WAIT;
    let mut r = loop {
        let r = c.get(&addr).await;
        if r["stale"] == true || Instant::now() > end {
            break r;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let copy = c.copy(&a.id, &f);
    let at = r["at"].take().as_u64().unwrap();
    assert!(at + 2000 > began && at < began + 60_000, "{at} {began}");
    assert_eq!(r, json!({"ok":true,"path":copy,"stale":true,"why":"no session","at":null}));
    assert_eq!(std::fs::read(&copy).unwrap(), b"hello");
    assert_eq!(c.get(&never).await, err("no session"));
}

#[tokio::test]
async fn get_gives_the_old_copy_when_there_is_no_other() {
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a.md", b"hello").await;
    let (g, never) = a.hand(WORK, "b.md", b"x").await;
    set_mtime(&f, SystemTime::now() - Duration::from_secs(5000));
    c.get(&addr).await;
    let copy = c.copy(&a.id, &f);
    std::fs::remove_file(&f).unwrap();
    std::fs::remove_file(&g).unwrap();
    let r = c.get(&addr).await;
    assert_eq!((&r["path"], &r["stale"], &r["why"]), (&json!(copy), &json!(true), &json!("gone")), "{r}");
    assert!(r["at"].as_u64().unwrap() as u128 > mtime_ms(&copy) + 4_000_000, "when it was fetched, not the file's time: {r}");
    assert_eq!(c.get(&never).await, err("gone"));
    assert_eq!(c.gets(3).await[1]["result"], "gone");
    a.svc.stop();
    let r = c.get(&addr).await;
    assert_eq!((&r["path"], &r["stale"], &r["why"]), (&json!(copy), &json!(true), &json!("offline")), "{r}");
    assert_eq!(c.get(&never).await, err("offline"));
    assert_eq!(std::fs::read(&copy).unwrap(), b"hello");
}

#[tokio::test]
async fn get_of_this_device_is_the_file_itself() {
    let a = Rig::start_on(bins()).await;
    let (f, addr) = a.hand(WORK, "a.md", b"hello").await;
    assert_eq!(a.get(&addr).await, json!({"ok":true,"path":f,"bytes":5,"fresh":false}));
    assert_eq!(a.get(&res_addr::format(&a.id, WORK, &a.file("b.md", "x"))).await, err("not handed over"));
    assert!(!a.root.join("files/from").exists());
    let l = a.gets(2).await;
    assert_eq!((&l[0]["dir"], &l[0]["peer"], &l[0]["result"]), (&json!("local"), &Value::Null, &json!("ok")), "{l:?}");
    assert_eq!(l[1]["result"], "not handed over");
}

/// What kept the other device from being asked may be this one's: to the person it is one thing.
#[tokio::test]
async fn get_without_a_way_to_the_other_device() {
    let rig = RelayRig::start().await;
    // No packet can go to port 0, and the error has the address in it.
    let on = json!({"relay": "127.0.0.1:0", "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), json!({"key": rig.key.to_string()})).await;
    let c = Rig::start_with(bins(), on).await;
    c.knows(&a, &rig.key, &[a_addr(&a.svc).to_string()]).await;
    let (f, addr) = a.hand(WORK, "a.md", b"hello").await;
    let (_, never) = a.hand(WORK, "b.md", b"x").await;
    c.get(&addr).await;
    let copy = c.copy(&a.id, &f);
    a.svc.stop();
    let r = c.get(&addr).await;
    assert_eq!((&r["path"], &r["stale"], &r["why"]), (&json!(copy), &json!(true), &json!("offline")), "{r}");
    assert_eq!(c.get(&never).await, err("offline"));
    assert_eq!(c.put(&to_work(), Path::new(&c.file("c.md", "x"))).await, err("offline"));
    // A key the relay does not take is another matter, and the person's to mend.
    let wrong = Key { relay: rig.key.relay, root: Key::new_local().root };
    c.ipc(json!({"cmd":"set_relay","relay":rig.addr,"key":wrong.to_string()})).await;
    assert_eq!(c.get(&addr).await, err("bad key"));
}

/// Writes over the start of `p`, whose size stays.
fn write_over(p: &Path, bytes: &[u8]) {
    std::io::Write::write_all(&mut std::fs::File::options().write(true).open(p).unwrap(), bytes).unwrap();
}

#[tokio::test]
async fn a_file_written_over_while_it_is_got_has_changed() {
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a.bin", &noise(32 << 20)).await;
    let (copy, new) = (c.copy(&a.id, &f), noise(1 << 20));
    let (r, ()) = tokio::join!(c.get(&addr), async {
        until("some of it", || size(&part(&copy)) > 0).await;
        write_over(&f, &new);
    });
    assert_eq!(r, err("changed"));
    assert!(!copy.exists() && !part(&copy).exists());
    for l in [a.gets(1).await, c.gets(1).await] {
        assert!(l[0]["result"] == "changed" && l[0]["bytes"].as_u64().unwrap() < 32 << 20, "{l:?}");
    }
    assert_eq!(c.get(&addr).await["fresh"], true);
    assert!(std::fs::read(&copy).unwrap() == std::fs::read(&f).unwrap());
}

/// The address of `/d/a.bin` on the fake device, and where `c` keeps it.
fn fake_file(c: &Rig) -> (String, PathBuf) {
    (res_addr::format("123456789", WORK, "/d/a.bin"), c.copy("123456789", Path::new("/d/a.bin")))
}

#[tokio::test]
async fn get_while_the_file_shrinks() {
    let key = Key::new_local();
    let (at, _ep) = fake_device_with(&key, |_, mut s, _| {
        Box::pin(async move {
            let _ = write_json(&mut s, &ok(json!({"size":500_000,"mtime":1_700_000_000_000u64}))).await;
            let _ = s.write_all(&[7; 300_000]).await;
            let _ = s.shutdown().await;
        })
    });
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    let (addr, copy) = fake_file(&c);
    assert_eq!(c.get(&addr).await, err("changed"));
    assert!(!copy.exists() && !part(&copy).exists());
    let l = c.gets(1).await;
    assert_eq!((&l[0]["bytes"], &l[0]["result"]), (&json!(300_000), &json!("changed")), "{l:?}");
}

#[tokio::test]
async fn two_gets_of_one_file() {
    let (a, c) = pair().await;
    let bytes = noise(32 << 20);
    let (f, addr) = a.hand(WORK, "a.bin", &bytes).await;
    let (x, y) = tokio::join!(c.get(&addr), c.get(&addr));
    let (won, lost) = if x["ok"] == true { (x, y) } else { (y, x) };
    assert_eq!((&won["fresh"], lost), (&json!(true), err("busy")), "{won}");
    assert!(std::fs::read(c.copy(&a.id, &f)).unwrap() == bytes);
    assert_eq!(c.get(&addr).await["fresh"], false, "free again");
}

#[tokio::test]
async fn a_connection_that_breaks_keeps_the_part() {
    let key = Key::new_local();
    let (bytes, half) = (Arc::new(noise(500_000)), 300_000);
    let (asked, cut) = (Arc::new(Mutex::new(Vec::new())), Arc::new(tokio::sync::Notify::new()));
    let (at, _ep) = fake_device_with(&key, {
        let (bytes, asked, cut) = (bytes.clone(), asked.clone(), cut.clone());
        move |op, mut s, conn| {
            let (bytes, asked, cut) = (bytes.clone(), asked.clone(), cut.clone());
            Box::pin(async move {
                let from = op["offset"].as_u64().unwrap_or(0) as usize;
                asked.lock().unwrap().push(from);
                let _ = write_json(&mut s, &ok(json!({"size":bytes.len(),"mtime":1_700_000_000_123u64}))).await;
                if from == 0 {
                    let _ = s.write_all(&bytes[..half]).await;
                    cut.notified().await;
                    return conn.close(0u32.into(), b"gone");
                }
                let _ = s.write_all(&bytes[from..]).await;
                let _ = s.shutdown().await;
            })
        }
    });
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    let (addr, copy) = fake_file(&c);
    let (r, ()) = tokio::join!(c.get(&addr), async {
        until("half of it", || size(&part(&copy)) == half as u64).await;
        cut.notify_one();
    });
    assert_eq!(r, err("broken off"));
    assert!(!copy.exists());
    assert_eq!((size(&part(&copy)), mtime_ms(&part(&copy))), (half as u64, 1_700_000_000_123));
    assert_eq!(c.get(&addr).await["fresh"], true);
    assert!(std::fs::read(&copy).unwrap() == *bytes && !part(&copy).exists());
    // First for a whole file, then, the header being the part's, for the rest only.
    assert_eq!(*asked.lock().unwrap(), [0, half]);
}

#[tokio::test]
async fn a_get_ends_with_the_program_that_asked() {
    let key = Key::new_local();
    let (bytes, half) = (Arc::new(noise(500_000)), 300_000);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (at, _ep) = fake_device_with(&key, {
        let (bytes, asked) = (bytes.clone(), asked.clone());
        move |op, mut s, _| {
            let (bytes, asked) = (bytes.clone(), asked.clone());
            Box::pin(async move {
                let from = op["offset"].as_u64().unwrap_or(0) as usize;
                let nth = {
                    let mut a = asked.lock().unwrap();
                    a.push(from);
                    a.len()
                };
                // Says nothing the first time, and stands still in the middle the second.
                if nth > 1 {
                    let _ = write_json(&mut s, &ok(json!({"size":bytes.len(),"mtime":1_700_000_000_123u64}))).await;
                    let _ = s.write_all(&bytes[from..if nth == 2 { half } else { bytes.len() }]).await;
                }
                if nth > 2 {
                    let _ = s.shutdown().await;
                }
                let _ = s.read(&mut [0; 1]).await;
            })
        }
    });
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    let (addr, copy) = fake_file(&c);
    for nth in 1..=2 {
        let mut program = Ipc::open(&c.svc, &c.home).await;
        program.send(json!({"cmd":"res_get","addr":addr})).await;
        until("asked", || asked.lock().unwrap().len() == nth).await;
        until("half of it", || nth == 1 || size(&part(&copy)) == half as u64).await;
        assert_eq!(c.get(&addr).await, err("busy"));
        let left = Instant::now();
        drop(program);
        let l = c.gets(2 * nth).await;
        assert_eq!(l.last().unwrap()["result"], "broken off", "{l:?}");
        assert!(left.elapsed() < Duration::from_secs(5), "long before it counts as standing still");
    }
    assert!(!copy.exists());
    assert_eq!((size(&part(&copy)), mtime_ms(&part(&copy))), (half as u64, 1_700_000_000_123));
    assert_eq!(c.get(&addr).await["fresh"], true);
    assert!(std::fs::read(&copy).unwrap() == *bytes && !part(&copy).exists());
    assert_eq!(*asked.lock().unwrap(), [0, 0, half]);
}

#[cfg(unix)]
#[tokio::test]
async fn a_file_that_may_not_be_read_is_not_gone() {
    use std::os::unix::fs::PermissionsExt;
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a.md", b"one").await;
    assert_eq!(c.get(&addr).await["fresh"], true);
    std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o0)).unwrap();
    if std::fs::File::open(&f).is_ok() {
        return; // root reads anything
    }
    assert_eq!(c.get(&addr).await, err("cannot read"), "nor is the old copy given for it");
    assert_eq!(a.get(&addr).await, err("cannot read"));
}

#[tokio::test]
async fn get_through_the_relay_goes_on_after_a_break() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    let connected = |s: &Value| s["relay"] == "connected";
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let c = Rig::start_with(bins(), on).await;
    c.knows(&a, &rig.key, &[]).await;
    let bytes = noise(32 << 20);
    let (f, addr) = a.hand(WORK, "a.bin", &bytes).await;
    let copy = c.copy(&a.id, &f);
    // In the middle the giver loses its connection to the relay, and makes a new one.
    // 32 MB: still on its way when the link goes, however fast the machine. How long it takes is up to the machine.
    let (r, ()) = tokio::join!(c.get_while_it_grows(&addr, &copy, WAIT), async {
        until("some of it", || size(&part(&copy)) > 2 << 20).await;
        a.ipc(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    });
    assert_eq!(r, err("broken off"));
    let had = size(&part(&copy));
    assert!(!copy.exists() && had > 2 << 20 && had < 32 << 20, "{had}");
    assert_eq!(mtime_ms(&part(&copy)), mtime_ms(&f));
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let r = c.get_while_it_grows(&addr, &copy, WAIT).await;
    assert_eq!(r["fresh"], true, "{r}");
    assert!(std::fs::read(&copy).unwrap() == bytes && !part(&copy).exists());
    let l = c.gets(2).await;
    assert_eq!((&l[0]["result"], &l[1]["bytes"]), (&json!("broken off"), &json!((32 << 20) - had)), "{l:?}");
    let l = a.gets(2).await;
    assert_eq!((&l[0]["result"], &l[1]["bytes"]), (&json!("broken off"), &json!((32 << 20) - had)), "{l:?}");

    // The giver itself goes away.
    let (f, addr) = a.hand(WORK, "b.bin", &bytes).await;
    let copy = c.copy(&a.id, &f);
    // Its close may be lost among the bytes still coming (a loaded machine drops some on its loopback); then the relay
    // learns only when the connection has been idle for long enough.
    let (r, ()) = tokio::join!(c.get_while_it_grows(&addr, &copy, rapp_wire::tls::IDLE + WAIT), async {
        until("some of it", || size(&part(&copy)) > 0).await;
        a.svc.stop();
    });
    assert_eq!(r, err("broken off"));
    assert!(!copy.exists() && part(&copy).exists());
}

/// A giver whose service stops says so to the relay as it goes: the next ask for its file is refused at once, not
/// after the relay's idle timeout. With nothing on its way the close is not lost (cf. the transfer cut short above).
#[tokio::test]
async fn a_giver_that_stops_is_gone_through_the_relay_at_once() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    let c = Rig::start_with(bins(), on).await;
    c.knows(&a, &rig.key, &[]).await;
    let (_, addr) = a.hand(WORK, "a.md", b"one").await;
    assert_eq!(c.get(&addr).await["fresh"], true);
    a.svc.stop();
    let asked = Instant::now();
    let r = c.get(&addr).await;
    assert_eq!((&r["stale"], &r["why"]), (&json!(true), &json!("offline")), "the copy it has, said to be old: {r}");
    assert!(asked.elapsed() < WAIT, "{:?}", asked.elapsed());
}

/// In a channel the giver can be done while the last bytes still wait for the window: they must not go with its stream.
#[tokio::test]
async fn the_end_of_a_file_waits_for_a_slow_reader() {
    use rapp_conn::dial::{Target, Via};
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    let c = Rig::start_with(bins(), on).await;
    c.knows(&a, &rig.key, &[]).await;
    let bytes = noise(rapp_conn::mux::WINDOW as usize + 30_000);
    let (f, _) = a.hand(WORK, "a.bin", &bytes).await;
    let out = Outbound::new(b_endpoint(), Arc::new(Identity::load_or_create(&c.home, "device").unwrap()), "c".into());
    let op = rapp_net::msg::Op::ResGet { term: WORK.into(), path: f.to_str().unwrap().into(), offset: 0, ui: true };
    let mut sent = out.request(&Via { relay: Some(&rig.addr), key: &rig.key }, &Target { id: &a.id, lan: &[], known: None }, &op).await.unwrap();
    assert_eq!((sent.path, &sent.reply["size"]), ("relay", &json!(bytes.len())), "{}", sent.reply);
    let l = a.gets(1).await;
    assert_eq!((&l[0]["bytes"], &l[0]["result"], &l[0]["ui"]), (&json!(bytes.len()), &json!("ok"), &json!(true)), "the giver is done: {l:?}");
    let mut got = Vec::new();
    tokio::time::timeout(WAIT, sent.pipe.read_to_end(&mut got)).await.unwrap().unwrap();
    assert!(got == bytes, "{}", got.len());
}

#[tokio::test]
async fn get_takes_nothing_at_its_word() {
    let key = Key::new_local();
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (addr, copy) = fake_file(&c);
    let heads = [
        json!({"ok":true}),
        json!({"ok":true,"size":1}),
        json!({"ok":true,"mtime":1}),
        json!({"ok":true,"size":"1","mtime":1}),
        json!({"ok":true,"size":-1,"mtime":1}),
        json!({"ok":true,"size":0,"mtime":1.5}),
        json!({"ok":true,"size":0,"mtime":u64::MAX}),
        json!({"ok":false}),
        json!([1]),
    ];
    let next = Arc::new(Mutex::new(heads.clone().into_iter()));
    let (at, _ep) = fake_device_with(&key, move |_, mut s, _| {
        let next = next.clone();
        Box::pin(async move {
            let head = next.lock().unwrap().next().expect("each is asked for once");
            let _ = write_json(&mut s, &head).await;
            let _ = s.shutdown().await;
        })
    });
    c.lists("123456789", &[at]);
    for head in heads {
        assert_eq!(c.get(&addr).await, err("bad reply"), "{head}");
        assert!(!copy.parent().unwrap().exists(), "{head}");
    }
    let n = c.trace().len();
    for bad in ["", "x", "rapp://mini/t/a", "rapp://../t/a", "rapp://023456789/t/a", "rapp://123456789/t/a/../../../../x", "rapp://123456789/t/a/./b", "rapp://123456789/t/a%00b", "rapp://123456789/t//"] {
        assert_eq!(c.get(bad).await, err("bad address"), "{bad}");
    }
    assert_eq!(c.trace().len(), n, "nothing was asked for");
    // A name another device may well have, but that stands for something else here.
    assert_eq!(c.get("rapp://123456789/t/d/a.rapp-part").await, err("bad name"));
    assert_eq!(c.trace().pop().unwrap()["result"], "bad name");
    let n = n + 1;
    assert_eq!(c.ipc(json!({"cmd":"res_get"})).await, err("bad address"));
    assert_eq!(c.trace().len(), n, "nothing was asked for");
}

// ---- put ----

/// Every file below `dir`, by name, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut l: Vec<String> = std::fs::read_dir(dir).map_or(vec![], |d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect());
    l.sort();
    l
}

impl Rig {
    async fn put(&self, to: &str, file: &Path) -> Value {
        self.ipc(json!({"cmd":"res_put","to":to,"file":file})).await
    }

    /// Where it keeps what device `from` sends it today.
    fn inbox(&self, from: &str) -> PathBuf {
        let from = std::fs::canonicalize(&self.root).unwrap().join("files/from").join(from);
        let date = |args: &[&str]| std::process::Command::new("date").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8(o.stdout).unwrap().trim().to_string());
        let today = date(&["+%Y%m%d"]).unwrap();
        // Not put to yet: the day it will be, when the clock does not pass midnight on the way.
        let Ok(dirs) = std::fs::read_dir(&from) else { return from.join(today) };
        let days: Vec<String> = dirs.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(days.len(), 1, "one day directory: {days:?}");
        let yesterday = date(&["-v-1d", "+%Y%m%d"]).or_else(|| date(&["-d", "yesterday", "+%Y%m%d"])).unwrap();
        assert!(days[0] == today || days[0] == yesterday, "{days:?}");
        from.join(&days[0])
    }

    /// The paths on the list of `term`.
    async fn listed(&self, term: &str) -> Vec<String> {
        let l = self.ipc(json!({"cmd":"res_ls","term":term})).await;
        l["items"].as_array().unwrap_or_else(|| panic!("{l}")).iter().map(|i| i["path"].as_str().unwrap().to_string()).collect()
    }

    /// `res_put` to `a` by hand, as the device `id` (empty: none given): the stream behind the reply, the reply, and what
    /// closes the connection when dropped.
    async fn put_by_hand(&self, a: &Rig, id: &str, op: Value) -> (Pipe, Value, Outbound) {
        use rapp_conn::dial::{Target, Via};
        let key: Key = self.ipc(json!({"cmd":"show_key"})).await["key"].as_str().unwrap().parse().unwrap();
        let out = Outbound::new(b_endpoint(), Arc::new(Identity::load_or_create(&self.home, "device").unwrap()), "c".into()).with_id(id.into());
        let lan = [a_addr(&a.svc).to_string()];
        let mut op = op;
        (op["op"], op["term"]) = (json!("res_put"), json!(WORK));
        let op = serde_json::from_value(op).unwrap();
        let sent = out.request(&Via { relay: None, key: &key }, &Target { id: &a.id, lan: &lan, known: None }, &op).await.unwrap();
        (sent.pipe, sent.reply, out)
    }
}

/// `mini/<WORK>`.
fn to_work() -> String {
    format!("mini/{WORK}")
}

#[tokio::test]
async fn put_lands_in_the_inbox() {
    let (a, c) = pair().await;
    let (bytes, f) = (noise(1 << 20), c.files.join("报告 1.bin"));
    std::fs::write(&f, &bytes).unwrap();
    set_mtime(&f, SystemTime::now() - Duration::from_secs(5000));
    let landed = a.inbox(&c.id).join("报告_1.bin");
    let addr = res_addr::format(&a.id, WORK, landed.to_str().unwrap());
    assert_eq!(c.put(&to_work(), &f).await, json!({"ok":true,"path":landed,"addr":addr}));
    assert!(std::fs::read(&landed).unwrap() == bytes);
    assert_eq!(mtime_ms(&landed), mtime_ms(&f));
    assert_eq!(names(landed.parent().unwrap()), ["报告_1.bin"]);
    assert_eq!(mode(&a.root.join("files/from")), 0o700);
    let l = a.ipc(json!({"cmd":"res_ls","term":WORK})).await;
    let i = &l["items"][0];
    assert_eq!((&i["addr"], &i["path"], &i["how"], &i["by"], &i["size"]), (&json!(addr), &json!(landed), &json!("put"), &json!(c.id), &json!(1 << 20)), "{l}");

    let mut line = json!({"ts":null,"op":"put","dir":"in","peer":c.id,"term":WORK,"path":landed,"bytes":1 << 20,"how":"put","ui":false,"result":"ok"});
    let mut got = a.traced("put", 1).await.remove(0);
    assert!(got["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(got, line);
    (line["dir"], line["peer"], line["path"], line["how"]) = (json!("out"), json!(a.id), json!(f), Value::Null);
    got = c.traced("put", 1).await.remove(0);
    got["ts"] = Value::Null;
    assert_eq!(got, line);
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_put").await;
    assert!(l["result"] == "ok" && !l.to_string().contains(WORK), "{l}");
    for x in [&a, &c] {
        x.log_has_no("报告");
    }
    // What was sent can be got, and an empty file be sent, to a device by its id.
    assert_eq!(c.get(&addr).await["bytes"], 1 << 20);
    let r = c.put(&format!("{}/{WORK}", a.id), Path::new(&c.file("empty", ""))).await;
    assert_eq!((&r["ok"], size(&a.inbox(&c.id).join("empty"))), (&json!(true), 0), "{r}");
}

#[tokio::test]
async fn put_never_overwrites() {
    let (a, c) = pair().await;
    let dir = a.inbox(&c.id);
    for (text, name) in [("one", "a.md"), ("two!", "a-2.md"), ("two!", "a-3.md")] {
        let f = c.file("a.md", text);
        assert_eq!(c.put(&to_work(), Path::new(&f)).await["path"], json!(dir.join(name)));
    }
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap();
    assert_eq!((read("a.md"), read("a-2.md"), read("a-3.md")), ("one".into(), "two!".into(), "two!".into()));
    assert_eq!(names(&dir), ["a-2.md", "a-3.md", "a.md"]);
    assert_eq!(a.listed(WORK).await.len(), 3);
}

#[tokio::test]
async fn files_of_one_name_sent_at_once_are_all_kept() {
    let (a, c) = pair().await;
    let all: Vec<(PathBuf, Vec<u8>)> = (0..6)
        .map(|i| {
            let (dir, bytes) = (c.files.join(i.to_string()), noise(1000 + i));
            std::fs::create_dir(&dir).unwrap();
            std::fs::write(dir.join("a.bin"), &bytes).unwrap();
            (dir.join("a.bin"), bytes)
        })
        .collect();
    let to = to_work();
    let p = |i: usize| c.put(&to, &all[i].0);
    let r = tokio::join!(p(0), p(1), p(2), p(3), p(4), p(5));
    for (r, (_, bytes)) in [r.0, r.1, r.2, r.3, r.4, r.5].iter().zip(&all) {
        assert!(std::fs::read(r["path"].as_str().unwrap_or_else(|| panic!("{r}"))).unwrap() == *bytes, "{r}");
    }
    assert_eq!(names(&a.inbox(&c.id)), ["a-2.bin", "a-3.bin", "a-4.bin", "a-5.bin", "a-6.bin", "a.bin"]);
}

#[tokio::test]
async fn put_with_a_path_for_a_name() {
    let (a, c) = pair().await;
    let (mut s, r, _out) = c.put_by_hand(&a, &c.id, json!({"name":"../../../x","size":5})).await;
    assert_eq!(r, ok(json!({"have":0})));
    let began = SystemTime::now();
    s.write_all(b"hello").await.unwrap();
    let landed = a.inbox(&c.id).join("x");
    assert_eq!(read_json(&mut s).await.unwrap(), ok(json!({"path":landed,"addr":res_addr::format(&a.id, WORK, landed.to_str().unwrap())})));
    assert_eq!(std::fs::read(&landed).unwrap(), b"hello");
    assert!(mtime_ms(&landed) + 5000 > began.duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis(), "without a time it has its own");
    assert_eq!(names(&a.root.join("files/from")), [c.id.as_str()]);
    // Who does not say which device it is has no place; nor has a time that is none.
    assert_eq!(c.put_by_hand(&a, "", json!({"name":"x","size":5})).await.1, err("no device id"));
    assert_eq!(c.put_by_hand(&a, &c.id, json!({"name":"x","size":5,"mtime":u64::MAX})).await.1, err("bad request"));
    assert_eq!(names(&a.inbox(&c.id)), ["x"]);
}

#[tokio::test]
async fn put_resumes() {
    let (a, c) = pair().await;
    let (bytes, half, f) = (noise(500_000), 300_000, c.files.join("a.bin"));
    std::fs::write(&f, &bytes).unwrap();
    let (dir, ms) = (a.inbox(&c.id), mtime_ms(&f) as u64);
    let op = json!({"name":"a.bin","size":500_000,"mtime":ms});
    let (mut s, r, _out) = c.put_by_hand(&a, &c.id, op.clone()).await;
    assert_eq!(r["have"], 0, "{r}");
    s.write_all(&bytes[..half]).await.unwrap();
    s.shutdown().await.unwrap();
    let l = a.traced("put", 1).await;
    assert_eq!((&l[0]["bytes"], &l[0]["result"]), (&json!(half), &json!("broken off")), "{l:?}");
    let part = format!("a.bin.500000.{ms}.rapp-part");
    assert_eq!(names(&dir), [part.as_str()]);
    assert!(a.listed(WORK).await.is_empty());
    // It says how much it has, whatever offset it is told.
    let mut other = op.clone();
    other["offset"] = json!(7);
    let (s, r, out) = c.put_by_hand(&a, &c.id, other).await;
    assert_eq!(r, ok(json!({"have":half})));
    drop((s, out));
    a.traced("put", 2).await;

    let r = c.put(&to_work(), &f).await;
    assert_eq!(r["path"], json!(dir.join("a.bin")), "{r}");
    assert!(std::fs::read(dir.join("a.bin")).unwrap() == bytes);
    assert_eq!(names(&dir), ["a.bin"]);
    assert_eq!(a.listed(WORK).await, [dir.join("a.bin").to_str().unwrap()]);
    for x in [&a.traced("put", 3).await[2], &c.traced("put", 1).await[0]] {
        assert_eq!(x["bytes"], 500_000 - half, "{x}");
    }
}

#[tokio::test]
async fn put_goes_on_only_with_what_is_surely_the_same() {
    let (a, c) = pair().await;
    let dir = a.inbox(&c.id);
    std::fs::create_dir_all(&dir).unwrap();
    let at = |ms: u64| SystemTime::UNIX_EPOCH + Duration::from_millis(ms);
    let t = 1_700_000_000_123u64;
    // (the part's name, its length, its time, the request's time, have)
    for (part, len, stamp, mtime, have) in [
        (format!("a.9.{t}"), 4, t, t, 4),
        (format!("a.9.{t}"), 9, t, t, 9),
        (format!("a.9.{t}"), 10, t, t, 0),
        (format!("a.9.{t}"), 4, t + 1, t, 0),
        (format!("a.9.{t}"), 4, t, t + 1, 0),
        ("a.9".into(), 4, 0, 0, 4),
        ("a.9".into(), 4, t, 0, 0),
    ] {
        let p = dir.join(format!("{part}.rapp-part"));
        std::fs::write(&p, vec![b'x'; len]).unwrap();
        set_mtime(&p, at(stamp));
        let (mut s, r, _out) = c.put_by_hand(&a, &c.id, json!({"name":"a","size":9,"mtime":mtime})).await;
        assert_eq!(r, ok(json!({"have":have})), "{part} {len} {stamp} {mtime}");
        s.write_all(&vec![b'y'; 9 - have]).await.unwrap();
        let r = read_json(&mut s).await.unwrap();
        let want = "x".repeat(have) + &"y".repeat(9 - have);
        assert_eq!(std::fs::read_to_string(r["path"].as_str().unwrap_or_else(|| panic!("{r}"))).unwrap(), want);
        let _ = std::fs::remove_file(&p);
    }
}

#[tokio::test]
async fn a_file_written_over_while_it_is_put_has_changed() {
    let (a, c) = pair().await;
    let (f, dir, new, to) = (c.files.join("a.bin"), a.inbox(&c.id), noise(1 << 20), to_work());
    std::fs::write(&f, noise(32 << 20)).unwrap();
    let part = format!("a.bin.{}.{}.rapp-part", 32 << 20, mtime_ms(&f));
    let (r, ()) = tokio::join!(c.put(&to, &f), async {
        until("some of it", || size(&dir.join(&part)) > 0).await;
        write_over(&f, &new);
    });
    assert_eq!(r, err("changed"));
    assert_eq!((&c.traced("put", 1).await[0]["result"], &a.traced("put", 1).await[0]["result"]), (&json!("changed"), &json!("broken off")));
    assert_eq!(names(&dir), [part.as_str()], "no file");
    assert!(a.listed(WORK).await.is_empty());
    assert_eq!(c.put(&to, &f).await["path"], json!(dir.join("a.bin")));
    assert!(std::fs::read(dir.join("a.bin")).unwrap() == std::fs::read(&f).unwrap());
}

#[tokio::test]
async fn put_to_an_ended_session() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (win, t) = a.term("res", &[]).await;
    drop(win);
    let end = Instant::now() + WAIT;
    while a.ipc(json!({"cmd":"res_ls","term":t})).await["ok"] == true {
        assert!(Instant::now() < end);
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let f = c.file("secret.md", "x");
    assert_eq!(c.put(&format!("mini/{t}"), Path::new(&f)).await, err("no session"));
    assert!(!a.root.join("files/from").exists());
    assert_eq!((&a.traced("put", 1).await[0]["result"], &c.traced("put", 1).await[0]["result"]), (&json!("no session"), &json!("no session")));
    a.log_has_no("secret");
    c.log_has_no("secret");
}

#[tokio::test]
async fn two_puts_of_one_file() {
    let (a, c) = pair().await;
    let (f, to) = (c.files.join("a.bin"), to_work());
    let bytes = noise(32 << 20);
    std::fs::write(&f, &bytes).unwrap();
    let (x, y) = tokio::join!(c.put(&to, &f), c.put(&to, &f));
    let (won, lost) = if x["ok"] == true { (x, y) } else { (y, x) };
    assert_eq!(lost, err("busy"), "{won}");
    assert!(std::fs::read(won["path"].as_str().unwrap()).unwrap() == bytes);
    assert_eq!(names(&a.inbox(&c.id)), ["a.bin"]);
    assert_eq!(c.put(&to, &f).await["ok"], true, "free again");
}

#[tokio::test]
async fn what_may_not_or_cannot_be_put() {
    let (a, c) = pair().await;
    let f = c.file("a.md", "x");
    let link = c.files.join("link");
    std::fs::write(c.home.join("x"), "x").unwrap();
    std::os::unix::fs::symlink(c.home.join("x"), &link).unwrap();
    for (file, why) in [(c.files.join("none"), "no file"), (c.files.clone(), "not a file"), (c.home.join("x"), "denied"), (link, "denied"), ("a.md".into(), "no file")] {
        assert_eq!(c.put(&to_work(), &file).await, err(why), "{}", file.display());
    }
    assert_eq!(c.traced("put", 5).await[0]["result"], "no file");
    assert!(a.trace().is_empty(), "the other device was not asked");
    for (to, why) in [("test-a/t", "this device"), (&format!("{}/t", c.id), "this device"), ("nobody/t", "unknown name"), ("mini", "bad target"), ("/t", "bad target"), ("mini/", "bad target")] {
        assert_eq!(c.put(to, Path::new(&f)).await, err(why), "{to}");
    }
    assert_eq!(c.put("234567891/t", Path::new(&f)).await, err("offline"), "an id need not be in the list");
    std::fs::write(a.home.join("term.json"), r#"{"allow":false}"#).unwrap();
    assert_eq!(c.put(&to_work(), Path::new(&f)).await, err("terminal sessions are off"));
    assert!(!a.root.join("files/from").exists());
}

/// `c`, and a fake device `mini` that answers `res_put` with `head`, reads `take` bytes, then does what `then` says.
async fn with_fake_taker(head: Value, take: usize, then: impl Fn(Pipe, quinn::Connection) -> Served + Send + Sync + 'static) -> (Rig, quinn::Endpoint) {
    let key = Key::new_local();
    let then = Arc::new(then);
    let (at, ep) = fake_device_with(&key, move |_, mut s, conn| {
        let (head, then) = (head.clone(), then.clone());
        Box::pin(async move {
            let _ = write_json(&mut s, &head).await;
            let _ = s.read_exact(&mut vec![0; take]).await;
            then(s, conn).await
        })
    });
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    (c, ep)
}

/// The other device says so while most of the file is still to come, and reads no more of it.
#[tokio::test]
async fn a_refusal_in_the_middle_is_heard_while_sending() {
    for stays in [true, false] {
        let (c, _ep) = with_fake_taker(ok(json!({"have":0})), 1000, move |mut s, _| {
            Box::pin(async move {
                let _ = write_json(&mut s, &err("no space")).await;
                if stays {
                    std::future::pending::<()>().await;
                }
            })
        })
        .await;
        let f = c.files.join("a.bin");
        std::fs::write(&f, noise(16 << 20)).unwrap();
        let began = Instant::now();
        assert_eq!(c.put(&to_work(), &f).await, err("no space"), "{stays}");
        assert!(began.elapsed() < Duration::from_secs(20));
        let l = c.traced("put", 1).await;
        assert!(l[0]["result"] == "no space" && l[0]["bytes"].as_u64().unwrap() < 16 << 20, "{l:?}");
    }
}

#[tokio::test]
async fn put_takes_nothing_at_its_word() {
    for (head, last, want) in [
        (json!({"ok":true}), None, err("bad reply")),
        (json!({"ok":true,"have":"1"}), None, err("bad reply")),
        (json!({"ok":true,"have":6}), None, err("bad reply")),
        (json!({"ok":false}), None, err("bad reply")),
        (err("unknown op"), None, err("unknown op")),
        (ok(json!({"have":0})), Some(json!({"ok":true})), err("bad reply")),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":7})), err("bad reply")),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":"a/b"})), err("bad reply")),
        // It is pasted into a terminal.
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":"/d/a\nb"})), err("bad reply")),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":"/d/\u{1b}[201~a"})), err("bad reply")),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":"/d/\u{9b}a"})), err("bad reply")),
        (ok(json!({"have":0})), Some(err("cannot write")), err("cannot write")),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":"/d/a b","addr":"rapp://999999999/x/y","more":1})), ok(json!({"path":"/d/a b","addr":"rapp://123456789/term:pty:work/d/a%20b"}))),
        (ok(json!({"have":0})), Some(json!({"ok":true,"path":r"D:\d\a"})), ok(json!({"path":r"D:\d\a","addr":"rapp://123456789/term:pty:work/D:/d/a"}))),
    ] {
        let said = last.clone();
        let (c, _ep) = with_fake_taker(head.clone(), if last.is_some() { 5 } else { 0 }, move |mut s, _| {
            let said = said.clone();
            Box::pin(async move {
                if let Some(v) = said {
                    let _ = write_json(&mut s, &v).await;
                }
                let _ = s.shutdown().await;
            })
        })
        .await;
        let f = c.file("a.md", "hello");
        assert_eq!(c.put(&to_work(), Path::new(&f)).await, want, "{head} {last:?}");
    }
}

#[tokio::test]
async fn a_put_whose_connection_is_lost_is_broken_off() {
    let (c, _ep) = with_fake_taker(ok(json!({"have":0})), 1000, |s, conn| {
        Box::pin(async move {
            let _open = s;
            conn.close(0u32.into(), b"gone")
        })
    })
    .await;
    let f = c.files.join("a.bin");
    std::fs::write(&f, noise(32 << 20)).unwrap();
    assert_eq!(c.put(&to_work(), &f).await, err("broken off"));
}

#[tokio::test]
async fn a_put_ends_with_the_program_that_asked() {
    let (c, _ep) = with_fake_taker(ok(json!({"have":0})), 1000, |s, _| {
        Box::pin(async move {
            let _open = s;
            std::future::pending().await
        })
    })
    .await;
    let f = c.files.join("a.bin");
    // Stands still while sending, and while waiting for the last word.
    for (i, n) in [32 << 20, 1000].into_iter().enumerate() {
        std::fs::write(&f, noise(n)).unwrap();
        let mut program = Ipc::open(&c.svc, &c.home).await;
        program.send(json!({"cmd":"res_put","to":to_work(),"file":f})).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(c.traced("put", i).await.len(), i, "still at it");
        let left = Instant::now();
        drop(program);
        // In the second all of it went, so it may have landed.
        assert_eq!(c.traced("put", i + 1).await[i]["result"], ["broken off", "no answer"][i]);
        assert!(left.elapsed() < Duration::from_secs(5));
    }
}

#[tokio::test]
async fn put_through_the_relay_goes_on_after_a_break() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    let connected = |s: &Value| s["relay"] == "connected";
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let c = Rig::start_with(bins(), on).await;
    c.knows(&a, &rig.key, &[]).await;
    let (bytes, f, dir, to) = (noise(32 << 20), c.files.join("a.bin"), a.inbox(&c.id), to_work());
    std::fs::write(&f, &bytes).unwrap();
    let part = dir.join(format!("a.bin.{}.{}.rapp-part", 32 << 20, mtime_ms(&f)));
    let (r, ()) = tokio::join!(c.put(&to, &f), async {
        until("some of it", || size(&part) > 2 << 20).await;
        a.ipc(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    });
    assert_eq!(r, err("broken off"));
    assert_eq!(a.traced("put", 1).await[0]["result"], "broken off");
    let had = size(&part);
    assert!(had > 2 << 20 && had < 32 << 20 && names(&dir).len() == 1, "{had}");
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let r = c.put(&to, &f).await;
    assert_eq!(r["path"], json!(dir.join("a.bin")), "{r}");
    assert!(std::fs::read(dir.join("a.bin")).unwrap() == bytes);
    assert_eq!(a.traced("put", 2).await[1]["bytes"], (32 << 20) - had);
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_put").await;
    assert_eq!(l["path"], "relay", "{l}");
}

/// Reads what is left of 3 MiB behind the first in about a second, then says the file is there.
fn slow_taker(mut s: Pipe, _: quinn::Connection) -> Served {
    Box::pin(async move {
        for _ in 0..32 {
            s.read_exact(&mut vec![0; 2 << 15]).await.unwrap();
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        write_json(&mut s, &ok(json!({"path":"/d/a.bin"}))).await.unwrap();
        let _ = s.shutdown().await;
    })
}

#[tokio::test]
async fn put_tells_how_far_it_is() {
    let (c, _ep) = with_fake_taker(ok(json!({"have":1 << 20})), 0, slow_taker).await;
    let f = c.files.join("a.bin");
    std::fs::write(&f, noise(3 << 20)).unwrap();
    let mut program = Ipc::open(&c.svc, &c.home).await;
    let (began, mut told) = (Instant::now(), vec![]);
    program.send(json!({"cmd":"res_put","to":to_work(),"file":f,"progress":true})).await;
    let last = loop {
        let v = program.next().await;
        if v.get("ok").is_some() {
            break v;
        }
        told.push(v["sent"].as_u64().unwrap_or_else(|| panic!("{v}")));
        assert_eq!(v, json!({"sent":v["sent"],"size":3 << 20}));
    };
    let done = ok(json!({"path":"/d/a.bin","addr":"rapp://123456789/term:pty:work/d/a.bin"}));
    assert_eq!(last, done);
    assert!(told.len() > 1 && told.len() as u128 <= 1 + began.elapsed().as_millis() / 250, "{told:?}");
    assert!(told[0] >= 1 << 20 && told.is_sorted() && told.iter().all(|n| *n <= 3 << 20), "what was there counts: {told:?}");
    assert_eq!(c.traced("put", 1).await[0]["bytes"], 2 << 20);
    // Who does not ask for it gets the reply alone.
    program.send(json!({"cmd":"res_put","to":to_work(),"file":f})).await;
    assert_eq!(program.next().await, done);
    program.send(json!({"cmd":"res_put","to":to_work(),"file":c.files,"progress":true})).await;
    assert_eq!(program.next().await, err("not a file"));
}

#[tokio::test]
async fn a_person_is_in_the_trace_of_the_sender_only() {
    let (a, c) = pair().await;
    let f = c.file("a.md", "x");
    for (i, ui) in [true, false].into_iter().enumerate() {
        assert_eq!(c.ipc(json!({"cmd":"res_put","to":to_work(),"file":f,"ui":ui})).await["ok"], true);
        assert_eq!((&c.traced("put", i + 1).await[i]["ui"], &a.traced("put", i + 1).await[i]["ui"]), (&json!(ui), &json!(false)));
    }
}

impl Rig {
    async fn put_again(&self, to: &str, file: &Path) -> Value {
        self.ipc(json!({"cmd":"res_put","to":to,"file":file,"again":true})).await
    }
}

#[tokio::test]
async fn a_put_without_an_answer_is_not_made_twice() {
    let (a, c) = pair().await;
    let (bytes, f, dir) = (noise(300_000), c.files.join("a b.bin"), a.inbox(&c.id));
    std::fs::write(&f, &bytes).unwrap();
    // All of it goes, and nobody is there for the last word.
    let (mut s, r, out) = c.put_by_hand(&a, &c.id, json!({"name":"a b.bin","size":300_000,"mtime":mtime_ms(&f) as u64})).await;
    assert_eq!(r["have"], 0, "{r}");
    s.write_all(&bytes).await.unwrap();
    s.shutdown().await.unwrap();
    let landed = dir.join("a_b.bin");
    let there = ok(json!({"path":landed,"addr":res_addr::format(&a.id, WORK, landed.to_str().unwrap())}));
    // At once: it may still be on its way to its place.
    assert_eq!(c.put_again(&to_work(), &f).await, there);
    drop((s, out));
    assert_eq!(names(&dir), ["a_b.bin"]);
    assert!(std::fs::read(&landed).unwrap() == bytes);
    assert_eq!(a.listed(WORK).await, [landed.to_str().unwrap()]);
    let l = a.traced("put", 2).await;
    let mut sums: Vec<(&Value, &Value, &Value)> = l.iter().map(|l| (&l["bytes"], &l["result"], &l["path"])).collect();
    sums.sort_by_key(|s| s.0.as_u64());
    assert_eq!(sums, [(&json!(0), &json!("ok"), &json!(landed)), (&json!(300_000), &json!("ok"), &json!(landed))]);
    assert_eq!(c.traced("put", 1).await[0]["bytes"], 0);
    // Who does not say so wants another; that one is found under its number.
    assert_eq!(c.put(&to_work(), &f).await["path"], json!(dir.join("a_b-2.bin")));
    std::fs::remove_file(&landed).unwrap();
    assert_eq!(c.put_again(&to_work(), &f).await["path"], json!(dir.join("a_b-2.bin")));
    assert_eq!(names(&dir), ["a_b-2.bin"]);
    // An empty one has no bytes to send either way.
    let f = c.file("empty", "");
    for _ in 0..2 {
        assert_eq!(c.put_again(&to_work(), Path::new(&f)).await["path"], json!(dir.join("empty")));
    }
}

#[tokio::test]
async fn only_the_very_same_put_is_not_made_again() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let (_one, t) = a.term("one", &[]).await;
    let (_two, other) = a.term("two", &[&t]).await;
    let (dir, f, to) = (a.inbox(&c.id), c.files.join("a.bin"), format!("mini/{t}"));
    std::fs::write(&f, noise(5000)).unwrap();
    // Never taken.
    assert_eq!(c.put_again(&to, &f).await["path"], json!(dir.join("a.bin")));
    assert_eq!(a.traced("put", 1).await[0]["bytes"], 5000);
    assert_eq!(c.put_again(&to, &f).await["path"], json!(dir.join("a.bin")));
    // Into another session.
    assert_eq!(c.put_again(&format!("mini/{other}"), &f).await["path"], json!(dir.join("a-2.bin")));
    assert_eq!(a.listed(&other).await, [dir.join("a-2.bin").to_str().unwrap()]);
    // From another device, whose file is the same to the ms.
    let mut p = Phone::of(&a, &key).await;
    let (same, _) = p.picked("a.bin", &std::fs::read(&f).unwrap());
    set_mtime(&same, mtime(&f));
    let cmd = json!({"cmd":"res_put","id":a.id,"term":t,"file":same,"tag":"t","again":true});
    for (i, bytes) in [5000, 0].into_iter().enumerate() {
        assert_eq!(p.call(cmd.clone()).await["path"], json!(a.inbox(PHONE).join("a.bin")));
        assert_eq!(p.trace()[i]["bytes"], bytes);
    }
    // Another version, another name, and one that is no longer as it came.
    set_mtime(&f, mtime(&f) + Duration::from_secs(1));
    assert_eq!(c.put_again(&to, &f).await["path"], json!(dir.join("a-3.bin")));
    let b = c.files.join("b.bin");
    std::fs::rename(&f, &b).unwrap();
    assert_eq!(c.put_again(&to, &b).await["path"], json!(dir.join("b.bin")));
    std::fs::write(dir.join("b.bin"), noise(5000)).unwrap();
    assert_eq!(c.put_again(&to, &b).await["path"], json!(dir.join("b-2.bin")));
}

// ---- the program ----

struct Run {
    code: i32,
    out: String,
    err: String,
}

/// `rapp res <args>` in the scratch dir, inside session `term` (None: in no rapp terminal).
async fn rapp(a: &Rig, term: Option<&str>, args: &[&str]) -> Run {
    rapp_at(a, &a.home, term, args, b"").await
}

/// The same with `input` on its stdin, and the service looked for in `local`.
async fn rapp_at(a: &Rig, local: &Path, term: Option<&str>, args: &[&str], input: &[u8]) -> Run {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut stdin = tempfile::tempfile().unwrap();
    std::io::Write::write_all(&mut stdin, input).unwrap();
    std::io::Seek::rewind(&mut stdin).unwrap();
    let mut c = tokio::process::Command::new(bin);
    c.arg("res").args(args).current_dir(&a.files).env("RAPP_LOCAL", local).env_remove("RAPP_TERM").stdin(stdin);
    if let Some(t) = term {
        c.env("RAPP_TERM", t);
    }
    let o = tokio::time::timeout(WAIT, c.output()).await.expect("the program ends in time").unwrap();
    Run { code: o.status.code().unwrap_or(-1), out: String::from_utf8(o.stdout).unwrap(), err: String::from_utf8(o.stderr).unwrap() }
}

#[tokio::test]
async fn cli_add_prints_one_address_per_line() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    a.file("a.md", "x");
    let r = rapp(&a, Some(&t), &["add", "a.md"]).await;
    assert_eq!((r.code, r.err.as_str(), r.out.lines().count()), (0, "", 1), "{}", r.out);
    let path = a.files.join("a.md").to_str().unwrap().to_string();
    assert_eq!(res_addr::parse(r.out.trim_end()), Some((a.id.clone(), t.clone(), path)), "{}", r.out);
    assert!(r.out.starts_with("rapp://"));

    let r = rapp(&a, None, &["add", "a.md"]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim()), (2, "", "只能在 rApp 的终端里用"));
}

#[tokio::test]
async fn cli_add_takes_the_references_and_tells_what_it_skipped() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    a.file("1.png", "png");
    a.file("b.md", "![](1.png)");
    let r = rapp(&a, Some(&t), &["add", "b.md", "none.md"]).await;
    assert_eq!((r.code, r.err.as_str()), (1, "none.md：没有这个文件\n"));
    let names: Vec<&str> = r.out.lines().map(|l| l.rsplit('/').next().unwrap()).collect();
    assert_eq!(names, ["b.md", "1.png"]);

    std::fs::create_dir(a.files.join("Foo.app")).unwrap();
    let r = rapp(&a, Some(&t), &["add", "Foo.app", "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, r.err.as_str()), (1, ""));
    assert_eq!((&v["added"], &v["skipped"]), (&json!([]), &json!([{"path": a.files.join("Foo.app"), "why": "not a file"}])), "{v}");
    assert_eq!((&v["ok"], &v["error"], &v["message"]), (&json!(false), &json!("skipped"), &json!("有 1 个文件没有交出去")), "{v}");
    // A folder is handed over as one (not the rig's own: a temp folder's name starts with `.`).
    std::fs::create_dir(a.files.join("out")).unwrap();
    let r = rapp(&a, Some(&t), &["add", "out", "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, &v["added"][0]["path"], &v["added"][0]["dir"]), (0, &json!(a.files.join("out")), &json!(true)), "{v}");
    // A hidden one is not, as a bundle is not.
    std::fs::create_dir(a.files.join(".git")).unwrap();
    let r = rapp(&a, Some(&t), &["add", ".git", "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((&v["added"], &v["skipped"]), (&json!([]), &json!([{"path": a.files.join(".git"), "why": "not a file"}])), "{v}");
}

#[tokio::test]
async fn cli_add_keeps_the_named_files_when_the_references_do_not_fit() {
    let a = Rig::start_on(bins()).await;
    let t = "term:pty:work";
    let docs = ["a.md", "b.md", "c.md"];
    for d in docs {
        let mut text = String::new();
        for i in 0..200 {
            a.file(&format!("{d}.{i}.png"), "x");
            text += &format!("![]({d}.{i}.png)\n");
        }
        a.file(d, &text);
    }
    let r = rapp(&a, Some(t), &[&["add"][..], &docs[..]].concat()).await;
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let printed: Vec<&str> = r.out.lines().collect();
    assert!(printed.len() == 500 && printed.iter().zip(docs).all(|(p, d)| p.ends_with(&format!("/{d}"))), "{:?}", &printed[..3]);
    // Every address printed is on the list, and the named files are the newest there.
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    let listed: Vec<&str> = l["items"].as_array().unwrap().iter().map(|i| i["addr"].as_str().unwrap()).collect();
    assert_eq!(listed.len(), 500);
    assert!(printed.iter().all(|p| listed.contains(p)));
    assert_eq!(listed[497..], printed[..3]);

    let many: Vec<String> = (0..501).map(|i| format!("f{i}")).collect();
    let args: Vec<&str> = ["add"].into_iter().chain(many.iter().map(String::as_str)).collect();
    let r = rapp(&a, Some(t), &args).await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim()), (2, "", "一次最多交出 500 个文件"));
}

#[tokio::test]
async fn cli_ls_lists_this_session_or_the_one_named() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    let r = rapp(&a, Some(&t), &["ls"]).await;
    assert_eq!((r.code, r.out.as_str()), (0, "这个会话还没有交出文件\n"), "{}", r.err);
    a.file("a.md", "x");
    a.file("b.md", "xy");
    let added = rapp(&a, Some(&t), &["add", "a.md", "b.md"]).await;
    let addrs: Vec<&str> = added.out.lines().collect();
    for target in [t.clone(), format!("{}/{t}", a.id), format!("test-a/{t}")] {
        let r = rapp(&a, None, &["ls", &target]).await;
        let rows: Vec<&str> = r.out.lines().collect();
        assert_eq!((r.code, rows.len()), (0, 3), "{target}: {}{}", r.out, r.err);
        assert!(rows[1].ends_with(addrs[0]) && rows[2].ends_with(addrs[1]), "{}", r.out);
    }
    let r = rapp(&a, None, &["ls", &t, "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((&v["ok"], &v["term"], v["items"].as_array().unwrap().len()), (&json!(true), &json!(t), 2), "{v}");
    let r = rapp(&a, None, &["ls", "term:pty:0000000000000000"]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim()), (1, "", "没有这个会话，或者它已经结束"));
    let r = rapp(&a, None, &["ls"]).await;
    assert_eq!((r.code, r.out.as_str()), (2, ""), "{}", r.err);
}

/// What a person types, here or for another device; what is stored and printed has the key as it was given.
#[tokio::test]
async fn cli_takes_a_key_in_either_case() {
    let (a, c) = pair().await;
    std::fs::write(a.home.join("term.json"), r#"{"allow":true,"fake_rows":["1796734500T0A"]}"#).unwrap();
    let (t, low) = ("term:pty:1796734500T0A", "term:pty:1796734500t0a");
    let (f, addr) = a.hand(t, "a.md", b"hello").await;
    c.file("b.md", "x");
    let r = rapp(&c, None, &["put", "b.md", "--to", &format!("mini/{low}"), "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    let sent = a.inbox(&c.id).join("b.md");
    assert_eq!((r.code, &v["sent"][0]["addr"]), (0, &json!(res_addr::format(&a.id, t, sent.to_str().unwrap()))), "{v}");
    for (at, target) in [(&a, low.to_string()), (&a, format!("{}/{low}", a.id)), (&c, format!("mini/{low}"))] {
        let r = rapp(at, None, &["ls", &target, "--json"]).await;
        let v: Value = serde_json::from_str(&r.out).unwrap();
        assert_eq!((r.code, &v["term"], v["items"].as_array().map(Vec::len)), (0, &json!(t), Some(2)), "{target}: {v}");
    }
    let r = rapp(&c, None, &["get", &addr.replace(t, low)]).await;
    assert_eq!((r.code, r.out, r.err.as_str()), (0, format!("{}\n", c.copy(&a.id, &f).display()), ""));
}

#[tokio::test]
async fn cli_put_prints_one_path_per_file() {
    let (a, c) = pair().await;
    let (x, y) = (c.file("a b.md", "x"), c.file("b.md", "yy"));
    let (dir, to) = (a.inbox(&c.id), to_work());
    let r = rapp(&c, None, &["put", "a b.md", "none.md", "b.md", "--to", &to]).await;
    assert_eq!((r.code, r.out, r.err.as_str()), (1, format!("{0}/a_b.md\n{0}/b.md\n", dir.display()), "none.md：没有这个文件\n"));
    let r = rapp(&c, None, &["put", "--to", &to, "--json", "a b.md", "b.md"]).await;
    let sent = |f: &str, n: &str| json!({"file":f,"path":dir.join(n),"addr":res_addr::format(&a.id, WORK, dir.join(n).to_str().unwrap())});
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, r.err.as_str(), v), (0, "", json!({"ok":true,"sent":[sent(&x, "a_b-2.md"), sent(&y, "b-2.md")],"failed":[]})));
    let r = rapp(&c, None, &["put", ".", "b.md", "--json", "--to", &to]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    let want = json!({"ok":false,"error":"not_sent","message":"有 1 个文件没有送到","page":null,"sent":[sent(&y, "b-3.md")],"failed":[{"file":c.files,"why":"not a file"}]});
    assert_eq!((r.code, r.err.as_str(), v), (1, "", want));

    for to in [WORK.to_string(), format!("{}/{WORK}", c.id)] {
        let r = rapp(&c, None, &["put", "b.md", "--to", &to]).await;
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", "b.md：这个会话就在本机，直接用文件的路径就行\n"), "{to}");
    }
    let r = rapp(&c, None, &["put", "b.md"]).await;
    assert_eq!((r.code, r.out.as_str()), (2, ""), "{}", r.err);
}

/// The path comes from the other device; an old one says that it is.
#[tokio::test]
async fn cli_put_to_a_device_that_says_odd_things() {
    let (c, _ep) = with_fake_taker(ok(json!({"have":0})), 1, |mut s, _| {
        Box::pin(async move {
            let _ = write_json(&mut s, &ok(json!({"path":"/d/\u{1b}[31ma\nb"}))).await;
            let _ = s.shutdown().await;
        })
    })
    .await;
    c.file("a.md", "x");
    let r = rapp(&c, None, &["put", "a.md", "--to", &to_work()]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", "a.md：mini 的回答看不懂\n"));
    let (c, _ep) = with_fake_taker(err("unknown op"), 0, |_, _| Box::pin(async {})).await;
    c.file("a.md", "x");
    let r = rapp(&c, None, &["put", "a.md", "--to", &to_work()]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", "a.md：mini 的版本太旧，不支持资源\n"));
}

#[tokio::test]
async fn cli_get_prints_the_path_alone() {
    let (a, c) = pair().await;
    let (f, addr) = a.hand(WORK, "a b.md", b"hello").await;
    let (_, never) = a.hand(WORK, "b.md", b"x").await;
    let copy = c.copy(&a.id, &f);
    let r = rapp(&c, None, &["get", &addr]).await;
    assert_eq!((r.code, r.out, r.err.as_str()), (0, format!("{}\n", copy.display()), ""));
    let r = rapp(&c, None, &["get", &addr, "--json"]).await;
    assert_eq!(serde_json::from_str::<Value>(&r.out).unwrap(), json!({"ok":true,"path":copy,"bytes":5,"fresh":false}));
    let r = rapp(&c, None, &["get", &res_addr::format(&a.id, WORK, "/etc/hosts")]).await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim()), (1, "", "这个文件没有交出来"));

    a.svc.stop();
    let r = rapp(&c, None, &["get", &addr]).await;
    assert_eq!((r.code, r.out), (0, format!("{}\n", copy.display())));
    assert!(r.err.starts_with("连不上对方，这是 20") && r.err.ends_with(" 取的\n"), "{}", r.err);
    let r = rapp(&c, None, &["get", &addr, "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, r.err.as_str(), &v["path"], &v["stale"], &v["why"]), (0, "", &json!(copy), &json!(true), &json!("offline")));
    assert!(v["at"].is_u64(), "{v}");
    let r = rapp(&c, None, &["get", &never]).await;
    assert_eq!((r.code, r.out.as_str(), r.err), (4, "", format!("连不上 {}\n", a.id)));
}

// ---- what a document refers to ----

impl Rig {
    /// `docs/a.md` with `text`, and `files` with their own path in them, all relative to the scratch dir: the document's path.
    fn doc_with(&self, text: &str, files: &[&str]) -> PathBuf {
        for f in files {
            std::fs::create_dir_all(self.files.join(f).parent().unwrap()).unwrap();
            self.file(f, f);
        }
        self.doc("a.md");
        self.file("docs/a.md", text).into()
    }

    /// A person opens `addr`, to look at it with what it refers to.
    async fn view(&self, addr: &Value) -> Value {
        self.ipc(json!({"cmd":"res_get","addr":addr,"ui":true,"refs":true})).await
    }
}

/// Where the companion of `doc` with the end `end` is.
fn beside(a: &Rig, doc: &Path, end: &str) -> PathBuf {
    a.root.join("files/cards").join(format!("{}{end}", doc.strip_prefix("/").unwrap().display()))
}

#[tokio::test]
async fn cli_card_and_toc_lie_in_the_data_root() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    // In a directory of its own: the session's program makes a file in the other, when it gets to it.
    let doc = PathBuf::from(a.doc("a b.md"));
    let root = std::fs::canonicalize(&a.root).unwrap();
    for (verb, end) in [("card", ".card.md"), ("toc", ".toc.md")] {
        let at = beside(&a, &doc, end);
        let listed = root.join(at.strip_prefix(&a.root).unwrap());
        // The second one takes the place of the first.
        for text in ["结论", "新的结论\n"] {
            let r = rapp_at(&a, &a.home, Some(&t), &[verb, "docs/a b.md"], text.as_bytes()).await;
            assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
            assert_eq!(res_addr::parse(r.out.trim_end()), Some((a.id.clone(), t.clone(), listed.to_str().unwrap().into())), "{}", r.out);
            assert_eq!(std::fs::read_to_string(&at).unwrap(), text);
        }
        let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
        let item = |p: &Path| l["items"].as_array().unwrap().iter().find(|i| i["path"] == json!(p)).unwrap_or_else(|| panic!("{l}"));
        assert_eq!((&item(&listed)["own"], &item(&listed)["how"]), (&json!(true), &json!("said")), "{l}");
        assert!(item(&doc).get("own").is_none(), "{l}");
    }
    // Through a link it is that of the file itself.
    std::os::unix::fs::symlink(&doc, a.files.join("docs/link.md")).unwrap();
    let r = rapp_at(&a, &a.home, Some(&t), &["card", "docs/link.md", "--json"], b"x").await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    let at = root.join(beside(&a, &doc, ".card.md").strip_prefix(&a.root).unwrap());
    assert_eq!(v, json!({"ok": true, "path": at, "addr": res_addr::format(&a.id, &t, at.to_str().unwrap()), "file": doc}));

    // Nothing beside the document, and nothing half-written beside the companions.
    assert_eq!(names(doc.parent().unwrap()), ["a b.md", "link.md"]);
    assert_eq!(names(at.parent().unwrap()), ["a b.md.card.md", "a b.md.toc.md"]);
    assert_eq!(mode(&a.root.join("files/cards")), 0o700);
    // Only the document is told about.
    let mut ipc = common::Ipc::open(&a.svc, &a.home).await;
    ipc.send(json!({"cmd":"term_watch"})).await;
    assert_eq!(watched(&mut ipc, &t, Some(1)).await["files"], 1);
    a.log_has_no("a b.md");
}

#[tokio::test]
async fn cli_card_that_is_refused_writes_nothing() {
    let a = Rig::start().await;
    let (_win, t) = a.term("res", &[]).await;
    a.file("a.md", "x");
    // `<data dir>/local/` stands for `~/.ssh`, which no test may touch.
    std::fs::write(a.home.join("secret.md"), "k").unwrap();
    std::os::unix::fs::symlink(a.home.join("secret.md"), a.files.join("link.md")).unwrap();
    let (card, toc) = (vec![b'x'; (64 << 10) + 1], vec![b'x'; (1 << 20) + 1]);
    let rows: [(&str, &str, &[u8], i32, &str); 10] = [
        ("card", "a.md", b"", 2, "没有内容，卡片要从标准输入传进来"),
        ("card", "a.md", b" \n", 2, "没有内容，卡片要从标准输入传进来"),
        ("toc", "a.md", b"", 2, "没有内容，大纲要从标准输入传进来"),
        ("card", "a.md", &card, 2, "卡片太大，最多 64 KB"),
        ("toc", "a.md", &toc, 2, "大纲太大，最多 1 MB"),
        ("card", "a.md", b"\xff\xfe", 2, "内容不是 UTF-8 的文字"),
        ("card", ".", b"x", 1, ".：不是文件"),
        ("card", "none.md", b"x", 1, "none.md：没有这个文件"),
        ("card", "link.md", b"x", 1, "link.md：这个位置的文件不能交出去"),
        ("toc", "link.md", b"x", 1, "link.md：这个位置的文件不能交出去"),
    ];
    for (verb, name, input, code, line) in rows {
        let r = rapp_at(&a, &a.home, Some(&t), &[verb, name], input).await;
        assert_eq!((r.code, r.out.as_str(), r.err.trim_end()), (code, "", line));
    }
    let r = rapp_at(&a, &a.home, None, &["card", "a.md"], b"x").await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim_end()), (2, "", "只能在 rApp 的终端里用"));
    let r = rapp_at(&a, &a.home, Some("term:pty:none"), &["card", "a.md"], b"x").await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim_end()), (1, "", "没有这个会话，或者它已经结束"));
    assert!(!a.root.join("files/cards").exists());
    assert!(a.listed(&t).await.is_empty());
}

#[tokio::test]
async fn cli_card_does_not_wait_for_a_person_to_type() {
    let a = Rig::start_on(bins()).await;
    a.file("a.md", "x");
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    // In a terminal where nobody types; what the program says there, until it ends.
    let py = "import os,pty,sys
pid,tty=pty.fork()
if pid==0: os.execv(sys.argv[1],sys.argv[1:])
try:
  while True:
    said=os.read(tty,4096)
    if not said: break
    os.write(1,said)
except OSError: pass";
    let mut c = tokio::process::Command::new("/usr/bin/python3");
    c.args(["-c", py]).arg(bin).args(["res", "card", "a.md"]).current_dir(&a.files);
    c.env("RAPP_LOCAL", &a.home).env("RAPP_TERM", WORK).kill_on_drop(true);
    let o = tokio::time::timeout(WAIT, c.output()).await.expect("it does not wait").unwrap();
    assert_eq!(String::from_utf8(o.stdout).unwrap().trim_end(), "没有内容，卡片要从标准输入传进来");
}

#[tokio::test]
async fn cli_card_of_many_words_is_written_and_told() {
    let a = Rig::start_on(bins()).await;
    let doc = PathBuf::from(a.file("a.md", "x"));
    let most = "字 ".repeat(100) + "\n";
    for (verb, text, told) in [("card", most.clone(), ""), ("card", most.clone() + "多", "卡片有 101 字，最好不超过 100 字\n"), ("toc", most + "多", "")] {
        let r = rapp_at(&a, &a.home, Some(WORK), &[verb, "a.md"], text.as_bytes()).await;
        assert_eq!((r.code, r.err.as_str(), r.out.lines().count()), (0, told, 1), "{}", r.out);
        assert_eq!(std::fs::read_to_string(beside(&a, &doc, &format!(".{verb}.md"))).unwrap(), text);
    }
}

/// After the data directory was copied to another place, and before the service is started there.
#[tokio::test]
async fn cli_card_says_so_when_the_service_has_another_data_root() {
    let a = Rig::start_on(bins()).await;
    a.file("a.md", "x");
    let other = tempfile::tempdir().unwrap();
    let local = rapp_net::config::local(other.path());
    std::fs::create_dir(&local).unwrap();
    std::fs::copy(a.home.join("ipc.token"), local.join("ipc.token")).unwrap();
    std::os::unix::fs::symlink(a.home.join("ipc.sock"), local.join("ipc.sock")).unwrap();
    let r = rapp_at(&a, &local, Some(WORK), &["card", "a.md"], b"x").await;
    assert_eq!((r.code, r.out.as_str(), r.err.trim_end()), (1, "", "本机的 rApp 服务还在用原来的数据目录，重开 rApp 再试"));
}

#[tokio::test]
async fn cli_card_says_so_when_it_lies_outside_the_data_root() {
    let a = Rig::start_on(bins()).await;
    a.file("a.md", "x");
    let out = tempfile::tempdir().unwrap();
    let _ = std::fs::remove_dir_all(a.root.join("files"));
    std::os::unix::fs::symlink(out.path(), a.root.join("files")).unwrap();
    for (verb, word) in [("card", "卡片"), ("toc", "大纲")] {
        let r = rapp_at(&a, &a.home, Some(WORK), &[verb, "a.md"], b"x").await;
        let line = format!("数据目录里的 files 链接到了别处，rApp 里不会显示{word}");
        assert_eq!((r.code, r.out.as_str(), r.err.trim_end()), (1, "", line.as_str()));
    }
}

/// Every file under `dir`, relative to it.
fn tree(dir: &Path) -> Vec<String> {
    let mut all = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().map(|e| e.unwrap()) {
        let name = e.file_name().into_string().unwrap();
        if e.file_type().unwrap().is_dir() {
            all.extend(tree(&e.path()).iter().map(|f| format!("{name}/{f}")));
        } else {
            all.push(name);
        }
    }
    all.sort();
    all
}

#[tokio::test]
async fn a_document_on_the_screen_comes_with_what_it_refers_to() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let text = "![](img/p.png) ![](../up.png) ![](out.png) ![](none.png) ![](/etc/hosts)";
    let doc = a.doc_with(text, &["docs/img/p.png", "docs/img/other.png", "up.png"]);
    std::os::unix::fs::symlink(a.files.join("up.png"), a.files.join("docs/out.png")).unwrap();
    let (_win, t, items) = a.shows(&["docs/a.md"], 1).await;
    assert_eq!(items.len(), 1, "{items:?}");

    let (copy, pic) = (c.copy(&a.id, &doc), a.files.join("docs/img/p.png"));
    assert_eq!(c.view(&items[0]["addr"]).await, json!({"ok":true,"path":copy,"bytes":text.len(),"fresh":true}));
    assert_eq!(tree(copy.parent().unwrap().parent().unwrap()), ["docs/a.md", "docs/img/p.png"]);
    assert_eq!(std::fs::read(copy.with_file_name("img/p.png")).unwrap(), b"docs/img/p.png");
    // What leads out of the directory is not on the list either, and nobody asked for it.
    let l = a.ipc(json!({"cmd":"res_ls","term":t})).await;
    let listed: Vec<_> = l["items"].as_array().unwrap().iter().map(|i| (i["path"].as_str().unwrap(), &i["how"], &i["by"])).collect();
    let (how, by) = (json!("screen"), json!(t));
    assert_eq!(listed, [(doc.to_str().unwrap(), &how, &by), (pic.to_str().unwrap(), &how, &by)]);
    for (x, dir) in [(&a, "out"), (&c, "in")] {
        let got: Vec<_> = x.gets(2).await.iter().map(|l| [&l["dir"], &l["path"], &l["bytes"], &l["ui"], &l["result"]].map(Value::clone)).collect();
        assert_eq!(got, [[json!(dir), json!(doc), json!(text.len()), json!(true), json!("ok")], [json!(dir), json!(pic), json!(14), json!(true), json!("ok")]]);
    }

    // Again: only the document is in the trace, as nothing came for the picture.
    assert_eq!(c.view(&items[0]["addr"]).await["fresh"], false);
    assert_eq!(c.gets(3).await[2]["path"], json!(doc));
    for x in [&a, &c] {
        x.log_has_no("p.png");
    }
}

#[tokio::test]
async fn what_a_document_refers_to_comes_only_for_a_person_who_wants_it() {
    let (a, c) = pair().await;
    let doc = a.doc_with("![](p.png)", &["docs/p.png"]);
    let r = a.ipc(json!({"cmd":"res_add","term":WORK,"paths":[a.files.join("docs/p.png"), doc]})).await;
    let addr = &r["added"][1]["addr"];
    let here = || tree(c.copy(&a.id, &doc).parent().unwrap());
    for cmd in [json!({"cmd":"res_get","addr":addr,"ui":true}), json!({"cmd":"res_get","addr":addr,"refs":true})] {
        assert_eq!(c.ipc(cmd).await["ok"], true);
        assert_eq!(here(), ["a.md"]);
    }
    // The document is the same as before: what it refers to still comes.
    assert_eq!(c.view(addr).await["fresh"], false);
    assert_eq!(here(), ["a.md", "p.png"]);
    // On the device itself it is there.
    assert_eq!(a.view(addr).await, json!({"ok":true,"path":doc,"bytes":10,"fresh":false}));
}

/// A program goes on writing at a document that a person has opened, or that it has handed over before.
#[tokio::test]
async fn what_a_document_refers_to_later_comes_too() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    let doc = a.doc_with("![](1.png)", &["docs/1.png"]);
    let (_win, t, items) = a.shows(&["docs/a.md"], 1).await;
    std::fs::create_dir(a.files.join("said")).unwrap();
    let (said, addr) = a.hand(&t, "said/b.md", b"nothing yet").await;
    for (doc, addr, first) in [(doc, items[0]["addr"].clone(), vec!["1.png", "a.md"]), (said, json!(addr), vec!["b.md"])] {
        let here = || tree(c.copy(&a.id, &doc).parent().unwrap());
        assert_eq!(c.view(&addr).await["fresh"], true);
        assert_eq!(here(), first);
        std::fs::write(doc.with_file_name("2.png"), "new").unwrap();
        std::fs::write(&doc, "![](1.png) and ![](2.png)").unwrap();
        assert_eq!(c.view(&addr).await["fresh"], true);
        assert_eq!(here(), [&first[..first.len() - 1], &["2.png"], &first[first.len() - 1..]].concat());
    }
    // One tap on the document, and one on each picture that came with it.
    let tapped: Vec<Value> = a.traced("ok", 4).await.iter().map(|l| l["path"].clone()).collect();
    assert_eq!(tapped, ["docs/a.md", "docs/1.png", "docs/2.png", "said/2.png"].map(|f| json!(a.files.join(f))));
}

/// A fake device with `/d/a.md`, which refers to `p.png`. It does `then` when its list is asked for, or anything else.
fn with_document(key: &Key, then: impl Fn(Value, Pipe, quinn::Connection) -> Served + Send + Sync + 'static) -> (String, quinn::Endpoint) {
    fake_device_with(key, move |op, mut s, conn| {
        if op["path"] != "/d/a.md" {
            return then(op, s, conn);
        }
        Box::pin(async move {
            let _ = write_json(&mut s, &ok(json!({"size":10,"mtime":1_700_000_000_123u64}))).await;
            let _ = s.write_all(b"![](p.png)").await;
            let _ = s.shutdown().await;
        })
    })
}

#[tokio::test]
async fn a_device_that_goes_away_after_the_document_spoils_nothing() {
    let key = Key::new_local();
    let (at, ep) = with_document(&key, |_, _, conn| Box::pin(async move { conn.close(0u32.into(), b"gone") }));
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    let (addr, copy) = (json!(res_addr::format("123456789", WORK, "/d/a.md")), c.copy("123456789", Path::new("/d/a.md")));
    let want = json!({"ok":true,"path":copy,"bytes":10,"fresh":true});
    assert_eq!(c.view(&addr).await, want);
    assert_eq!(tree(copy.parent().unwrap()), ["a.md"]);
    assert_eq!(c.gets(1).await[0]["result"], "ok");
    // Nor does an old copy of a device that cannot be asked at all.
    ep.close(0u32.into(), b"gone");
    assert_eq!(c.view(&addr).await["stale"], true);
}

// ---- the hub of an app with no service ----

/// A phone or tablet: the data root of an app, and the hub in it. Events are read by their `req`, so more may be asked at
/// once.
struct Phone {
    hub: Hub,
    root: PathBuf,
    reqs: u64,
    _dirs: [tempfile::TempDir; 2],
}

/// The id of a `Phone`.
const PHONE: &str = "345678912";

impl Phone {
    /// That holds `key` and knows the device `id` at `lan`.
    fn start(key: &Key, id: &str, lan: &str) -> Phone {
        Phone::start_with(key, id, lan, Hub::start_owning)
    }

    fn start_with(key: &Key, id: &str, lan: &str, hub: impl FnOnce(&Path, &Path) -> Hub) -> Phone {
        let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = data.path().to_path_buf();
        let home = Phone::home(&root, key, id, lan);
        Phone { hub: hub(&home, bins.path()), root, reqs: 0, _dirs: [data, bins] }
    }

    /// The private directory of the data root `root`, made for such a device.
    fn home(root: &Path, key: &Key, id: &str, lan: &str) -> PathBuf {
        let home = rapp_net::config::local(root);
        rapp_net::config::write_json(&home.join("service.json"), &json!({"id": PHONE, "key": key.to_string()})).unwrap();
        std::fs::write(home.join("hosts.json"), json!([{"id": id, "name": "mini", "lan": [lan]}]).to_string()).unwrap();
        home
    }

    /// That has logged in to `a`.
    async fn of(a: &Rig, key: &Key) -> Phone {
        let mut p = Phone::start(key, &a.id, &a_addr(&a.svc).to_string());
        let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
        assert_eq!(r["event"], "logged_in", "{r}");
        p
    }

    async fn send(&mut self, mut cmd: Value) -> u64 {
        self.reqs += 1;
        cmd["req"] = json!(self.reqs);
        self.hub.send(cmd).await;
        self.reqs
    }

    /// The answer to `req`, without that. What came before it is dropped.
    async fn answer(&mut self, req: u64) -> Value {
        loop {
            let mut v = self.hub.next().await;
            if v["req"] == req {
                v.as_object_mut().unwrap().remove("req");
                return v;
            }
        }
    }

    async fn call(&mut self, cmd: Value) -> Value {
        let req = self.send(cmd).await;
        self.answer(req).await
    }

    async fn get(&mut self, id: &str, addr: &str) -> Value {
        self.call(json!({"cmd":"res_get","id":id,"addr":addr})).await
    }

    fn copy(&self, id: &str, path: &Path) -> PathBuf {
        self.root.join("files/from").join(id).join(path.strip_prefix("/").unwrap())
    }

    fn trace(&self) -> Vec<Value> {
        trace_of(&self.root, PHONE)
    }

    fn log_has_no(&self, word: &str) {
        let log = std::fs::read_to_string(self.root.join("local/logs/hub.log")).unwrap();
        assert!(!log.contains(word), "{log}");
    }
}

/// The error event of the hub.
fn failed(why: &str) -> Value {
    json!({"event":"error","error":why})
}

#[tokio::test]
async fn hub_lists_and_gets_a_file() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let shown = a.doc("屏幕.md");
    let (_win, t, _) = a.shows(&["docs/屏幕.md"], 1).await;
    let bytes = noise(1 << 20);
    let (f, addr) = a.hand(&t, "报告 1.bin", &bytes).await;
    set_mtime(&f, SystemTime::now() - Duration::from_secs(5000));
    let mut p = Phone::of(&a, &key).await;

    let items = a.ipc(json!({"cmd":"res_ls","term":t})).await["items"].clone();
    let l = p.call(json!({"cmd":"res_ls","id":a.id,"term":t})).await;
    assert_eq!(l, with_opens(json!({"event":"res_ls","id":a.id,"term":t,"items":items,"looked":true})));
    let on_screen = items.as_array().unwrap().iter().find(|i| i["how"] == "screen").unwrap_or_else(|| panic!("{items}"));
    assert_eq!((&on_screen["path"], &on_screen["seen"]), (&json!(shown), &json!(["docs/屏幕.md"])));

    let copy = p.copy(&a.id, &f);
    let r = p.call(json!({"cmd":"res_get","id":a.id,"addr":addr,"ask_over":(1 << 20) - 1})).await;
    assert_eq!(r, json!({"event":"res_get","id":a.id,"big":true,"size":1 << 20}));
    assert!(p.trace().is_empty() && !p.root.join("files").exists());
    let r = p.call(json!({"cmd":"res_get","id":a.id,"addr":addr,"ask_over":1 << 20})).await;
    assert_eq!(r, json!({"event":"res_get","id":a.id,"path":copy,"bytes":1 << 20,"fresh":true}));
    assert!(std::fs::read(&copy).unwrap() == bytes);
    assert_eq!(mtime_ms(&copy), mtime_ms(&f));
    assert!(!part(&copy).exists());
    assert_eq!(mode(&p.root.join("files/from")), 0o700);
    assert_eq!(p.get(&a.id, &addr).await, json!({"event":"res_get","id":a.id,"path":copy,"bytes":1 << 20,"fresh":false}));
    let mut lines = p.trace();
    assert!(lines[0]["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(lines[0], json!({"ts":null,"op":"get","dir":"in","peer":a.id,"term":t,"path":f,"bytes":1 << 20,"how":null,"ui":true,"result":"ok"}));
    assert_eq!((lines.len(), &lines[1]["bytes"], &lines[1]["result"]), (2, &json!(0), &json!("ok")), "{lines:?}");

    // What is only on the screen needs a person: here it is always one.
    let r = p.get(&a.id, on_screen["addr"].as_str().unwrap()).await;
    assert_eq!((&r["event"], &r["fresh"]), (&json!("res_get"), &json!(true)), "{r}");
    let tapped = a.traced("ok", 1).await.remove(0);
    assert_eq!((&tapped["peer"], &tapped["path"]), (&json!(PHONE), &json!(shown)), "{tapped}");

    // What the other device refuses.
    let secret = res_addr::format(&a.id, &t, &a.file("secret.md", "x"));
    assert_eq!(p.get(&a.id, &secret).await, failed("not handed over"));
    assert_eq!(p.call(json!({"cmd":"res_ls","id":a.id,"term":"term:pty:none"})).await, failed("no session"));
    for word in ["屏幕", "报告", "secret"] {
        p.log_has_no(word);
        a.log_has_no(word);
    }
}

#[tokio::test]
async fn hub_lists_a_folder() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let (doc, docs) = (a.doc("a.md"), a.files.join("docs"));
    let (_win, t, _) = a.shows_dirs(&["docs/"], 1).await;
    let mut p = Phone::of(&a, &key).await;
    let addr = |p: &Path| res_addr::format(&a.id, &t, p.to_str().unwrap());
    let r = p.call(json!({"cmd":"res_dir","id":a.id,"addr":addr(&docs)})).await;
    let item = json!({"name":"a.md","path":doc,"addr":addr(Path::new(&doc)),"size":5,"mtime":r["items"][0]["mtime"]});
    assert_eq!(r, json!({"event":"res_dir","id":a.id,"path":docs,"items":[item],"more":0}));
    // Here it is always a person who gets it.
    let r = p.get(&a.id, &addr(Path::new(&doc))).await;
    assert_eq!((&r["event"], &r["fresh"]), (&json!("res_get"), &json!(true)), "{r}");
    assert_eq!(p.call(json!({"cmd":"res_dir","id":a.id,"addr":addr(&a.files)})).await, failed("not handed over"));
    p.log_has_no("a.md");
}

#[tokio::test]
async fn hub_gets_the_old_copy_when_the_device_is_gone() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (f, addr) = a.hand(WORK, "a.md", b"hello").await;
    let (_, never) = a.hand(WORK, "b.md", b"x").await;
    let mut p = Phone::of(&a, &key).await;
    let began = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_millis() as u64;
    assert_eq!(p.get(&a.id, &addr).await["fresh"], true);
    a.svc.stop();
    let mut r = p.get(&a.id, &addr).await;
    let at = r["at"].take().as_u64().unwrap_or_else(|| panic!("{r}"));
    assert!(at + 2000 > began && at < began + 60_000, "{at} {began}");
    let copy = p.copy(&a.id, &f);
    assert_eq!(r, json!({"event":"res_get","id":a.id,"path":copy,"stale":true,"why":"offline","at":null}));
    assert_eq!(std::fs::read(&copy).unwrap(), b"hello");
    assert_eq!(p.get(&a.id, &never).await, failed("offline"));
    assert_eq!(p.call(json!({"cmd":"res_ls","id":a.id,"term":WORK})).await, failed("offline"));
    let results: Vec<Value> = p.trace().iter().map(|l| l["result"].clone()).collect();
    assert_eq!(results, ["ok", "offline", "offline"]);
}

/// The offsets a file was asked for.
type Asked = Arc<Mutex<Vec<usize>>>;

/// Where the fake device is that has one file of 500 000 bytes, and those. The first `still` times it stands still behind
/// the first `HALF`.
fn standing_still(key: &Key, still: usize) -> (String, quinn::Endpoint, Arc<Vec<u8>>, Asked) {
    let (bytes, asked) = (Arc::new(noise(500_000)), Arc::new(Mutex::new(Vec::new())));
    let (at, ep) = fake_device_with(key, {
        let (bytes, asked) = (bytes.clone(), asked.clone());
        move |op, mut s, _| {
            let (bytes, asked) = (bytes.clone(), asked.clone());
            Box::pin(async move {
                let from = op["offset"].as_u64().unwrap_or(0) as usize;
                let nth = {
                    let mut a = asked.lock().unwrap();
                    a.push(from);
                    a.len()
                };
                let _ = write_json(&mut s, &ok(json!({"size":bytes.len(),"mtime":1_700_000_000_123u64}))).await;
                let _ = s.write_all(&bytes[from..if nth <= still { HALF } else { bytes.len() }]).await;
                if nth > still {
                    let _ = s.shutdown().await;
                }
                let _ = s.read(&mut [0; 1]).await;
            })
        }
    });
    (at, ep, bytes, asked)
}

const HALF: usize = 300_000;

#[tokio::test]
async fn hub_stops_a_get() {
    let key = Key::new_local();
    let (at, _ep, bytes, asked) = standing_still(&key, 1);
    let mut p = Phone::start(&key, "123456789", &at);
    let (addr, copy) = (res_addr::format("123456789", WORK, "/d/a.bin"), p.copy("123456789", Path::new("/d/a.bin")));
    let first = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr})).await;
    until("half of it", || size(&part(&copy)) == HALF as u64).await;
    // Meanwhile the hub does what else it is asked; another address is another get.
    assert_eq!(p.get("123456789", &addr).await, failed("busy"));
    assert_eq!(p.call(json!({"cmd":"res_stop","addr":"rapp://123456789/t/b"})).await, json!({"event":"res_stop"}));
    assert_eq!(p.call(json!({"cmd":"hosts"})).await["event"], "hosts");
    let left = Instant::now();
    p.send(json!({"cmd":"res_stop","addr":addr})).await;
    // Its own answer may come before or behind.
    assert_eq!(p.answer(first).await, failed("broken off"));
    assert!(left.elapsed() < Duration::from_secs(5), "long before it counts as standing still");
    assert!(!copy.exists());
    assert_eq!((size(&part(&copy)), mtime_ms(&part(&copy))), (HALF as u64, 1_700_000_000_123));
    let l = p.trace().pop().unwrap();
    assert_eq!((&l["bytes"], &l["result"]), (&json!(HALF), &json!("broken off")), "{l}");
    assert_eq!(p.get("123456789", &addr).await["fresh"], true);
    assert!(std::fs::read(&copy).unwrap() == *bytes && !part(&copy).exists());
    assert_eq!(*asked.lock().unwrap(), [0, HALF]);
}

#[tokio::test]
async fn hub_gets_a_document_with_what_it_refers_to() {
    let key = Key::new_local();
    let a = Rig::start_with(bins_real(), json!({"key": key.to_string()})).await;
    let doc = a.doc_with("![](img/p.png) ![](../up.png)", &["docs/img/p.png", "up.png"]);
    let (_win, _, items) = a.shows(&["docs/a.md"], 1).await;
    let mut p = Phone::of(&a, &key).await;
    let copy = p.copy(&a.id, &doc);
    let got = |fresh: bool| json!({"event":"res_get","id":a.id,"path":copy,"bytes":29,"fresh":fresh});
    let here = || tree(copy.parent().unwrap().parent().unwrap());
    assert_eq!(p.get(&a.id, items[0]["addr"].as_str().unwrap()).await, got(true));
    assert_eq!(here(), ["docs/a.md"]);
    assert_eq!(p.call(json!({"cmd":"res_get","id":a.id,"addr":items[0]["addr"],"refs":true})).await, got(false));
    assert_eq!(here(), ["docs/a.md", "docs/img/p.png"]);
    let l = p.trace().pop().unwrap();
    assert_eq!((&l["path"], &l["bytes"], &l["ui"], &l["result"]), (&json!(a.files.join("docs/img/p.png")), &json!(14), &json!(true), &json!("ok")));
    p.log_has_no("p.png");
}

#[tokio::test]
async fn a_stop_ends_what_comes_with_a_document() {
    let key = Key::new_local();
    let (at, _ep) = with_document(&key, |op, mut s, _| {
        Box::pin(async move {
            if op["op"] == "res_list" {
                let _ = write_json(&mut s, &ok(json!({"items":[{"path":"/d/p.png"}]}))).await;
                return drop(s.shutdown().await);
            }
            let _ = write_json(&mut s, &ok(json!({"size":10,"mtime":1_700_000_000_123u64}))).await;
            if op["offset"].as_u64().unwrap_or(0) == 0 {
                let _ = s.write_all(b"half").await;
            }
            let _ = s.read(&mut [0; 1]).await;
        })
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let (addr, copy) = (res_addr::format("123456789", WORK, "/d/a.md"), p.copy("123456789", Path::new("/d/a.md")));
    let get = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr,"refs":true})).await;
    let pic = part(&copy.with_file_name("p.png"));
    until("half of the picture", || size(&pic) == 4).await;
    let left = Instant::now();
    p.send(json!({"cmd":"res_stop","addr":addr})).await;
    assert_eq!(p.answer(get).await, json!({"event":"res_get","id":"123456789","path":copy,"bytes":10,"fresh":true}));
    assert!(left.elapsed() < Duration::from_secs(5), "long before its time is over");
    assert_eq!(mtime_ms(&pic), 1_700_000_000_123, "the next one goes on from there");
    let l: Vec<_> = p.trace().iter().map(|l| (l["bytes"].clone(), l["result"].clone())).collect();
    assert_eq!(l, [(json!(10), json!("ok")), (json!(4), json!("broken off"))]);
}

#[tokio::test]
async fn hub_gets_through_the_relay_and_goes_on_after_a_break() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on).await;
    let connected = |s: &Value| s["relay"] == "connected";
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let mut p = Phone::start_with(&rig.key, &a.id, "", |home, bins| {
        hub_relay(home, &rig.addr, &rig.key);
        std::fs::write(home.join("hosts.json"), json!([{"id": a.id, "name": "mini", "lan": []}]).to_string()).unwrap();
        Hub::start(home, bins)
    });
    let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "logged_in", "{r}");
    let bytes = noise(32 << 20);
    let (f, addr) = a.hand(WORK, "a.bin", &bytes).await;
    let copy = p.copy(&a.id, &f);
    let get = p.send(json!({"cmd":"res_get","id":a.id,"addr":addr})).await;
    until("some of it", || size(&part(&copy)) > 2 << 20).await;
    a.ipc(json!({"cmd":"set_relay","relay":rig.addr,"key":rig.key.to_string()})).await;
    // Not `changed`, which would throw away what is there.
    assert_eq!(p.answer(get).await, failed("broken off"));
    let had = size(&part(&copy));
    assert!(!copy.exists() && had > 2 << 20 && had < 32 << 20, "{had}");
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, connected).await;
    let r = p.get(&a.id, &addr).await;
    assert_eq!(r["fresh"], true, "{r}");
    assert!(std::fs::read(&copy).unwrap() == bytes && !part(&copy).exists());
    assert_eq!(a.gets(2).await[1]["bytes"], (32 << 20) - had);
}

/// Commands run side by side: a stop must find the get of the line before it all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_right_behind_its_get_reaches_it() {
    let key = Key::new_local();
    let (at, _ep, ..) = standing_still(&key, usize::MAX);
    let mut p = Phone::start(&key, "123456789", &at);
    for i in 0..100 {
        let addr = res_addr::format("123456789", WORK, &format!("/d/{i}"));
        let get = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr})).await;
        p.send(json!({"cmd":"res_stop","addr":addr})).await;
        assert_eq!(p.answer(get).await, failed("broken off"), "{i}");
    }
}

#[tokio::test]
async fn a_get_ends_when_the_app_goes_to_the_background() {
    let key = Key::new_local();
    let (at, _ep, bytes, _) = standing_still(&key, 1);
    let mut p = Phone::start_with(&key, "123456789", &at, |home, bins| Hub::start_quiet_with_presence(home, bins, Duration::from_secs(600)));
    let (addr, copy) = (res_addr::format("123456789", WORK, "/d/a.bin"), p.copy("123456789", Path::new("/d/a.bin")));
    let get = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr})).await;
    until("half of it", || size(&part(&copy)) == HALF as u64).await;
    p.hub.send(json!({"cmd":"presence","paused":true})).await;
    assert_eq!(p.answer(get).await, failed("broken off"));
    assert_eq!((copy.exists(), size(&part(&copy))), (false, HALF as u64));
    assert_eq!(p.get("123456789", &addr).await, failed("offline"), "nothing goes out from there");
    p.hub.send(json!({"cmd":"presence","paused":false})).await;
    assert_eq!(p.get("123456789", &addr).await["fresh"], true);
    assert!(std::fs::read(&copy).unwrap() == *bytes);
}

/// The app asks for the list by itself, while the user works in a session on the same connection.
#[tokio::test]
async fn a_late_list_leaves_the_session_alone() {
    let key = Key::new_local();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let (at, _ep) = fake_device_with(&key, {
        let asked = asked.clone();
        move |op, mut s, conn| {
            asked.lock().unwrap().push((op["op"].as_str().unwrap().to_string(), conn.stable_id()));
            Box::pin(async move {
                if op["op"] == "open" {
                    write_json(&mut s, &ok(json!({"token":"t"}))).await.unwrap();
                    let (mut r, mut w) = tokio::io::split(s);
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                } else if op["term"] == "closes" {
                    // No answer on this stream; the connection is fine.
                    let _ = s.shutdown().await;
                } else {
                    let _s = s;
                    std::future::pending::<()>().await
                }
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"open","id":"123456789","app":"a","embed":true})).await;
    let mut session = tokio::net::TcpStream::connect(("127.0.0.1", r["port"].as_u64().unwrap() as u16)).await.unwrap();
    let addr = |t: &str| res_addr::format("123456789", t, "/d/a.bin");
    // One given up, two that get no answer, and two whose answer is late.
    let given_up = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr("stopped")})).await;
    until("asked", || asked.lock().unwrap().len() == 2).await;
    p.send(json!({"cmd":"res_stop","addr":addr("stopped")})).await;
    assert_eq!(p.answer(given_up).await, failed("broken off"));
    assert_eq!(p.call(json!({"cmd":"res_ls","id":"123456789","term":"closes"})).await, failed("offline"));
    assert_eq!(p.get("123456789", &addr("closes")).await, failed("offline"));
    p.send(json!({"cmd":"res_ls","id":"123456789","term":WORK})).await;
    p.send(json!({"cmd":"res_get","id":"123456789","addr":addr(WORK)})).await;
    // Read as they come: which is first is not said. The hub gives a reply 20 s.
    let (mut late, end) = (0, Instant::now() + Duration::from_secs(40));
    while late < 2 {
        assert!(Instant::now() < end, "{late} answers");
        let mut echo = [0; 4];
        session.write_all(b"ping").await.unwrap();
        session.read_exact(&mut echo).await.expect("the session goes on");
        assert_eq!(&echo, b"ping");
        if let Ok(v) = tokio::time::timeout(Duration::from_millis(500), p.hub.next()).await {
            assert_eq!((&v["event"], &v["error"]), (&json!("error"), &json!("offline")), "{v}");
            late += 1;
        }
    }
    session.write_all(b"ping").await.unwrap();
    session.read_exact(&mut [0; 4]).await.expect("the session goes on");
    // The link is still the one in use, and nothing was asked for twice.
    assert_eq!(p.call(json!({"cmd":"open","id":"123456789","app":"b","embed":true})).await["event"], "opened");
    let mut asked = asked.lock().unwrap().clone();
    assert!(asked.iter().all(|a| a.1 == asked[0].1), "{asked:?}");
    asked.sort();
    let ops: Vec<&str> = asked.iter().map(|a| a.0.as_str()).collect();
    assert_eq!(ops, ["open", "open", "res_get", "res_get", "res_get", "res_list", "res_list"]);
}

#[tokio::test]
async fn a_list_is_asked_for_again_when_the_connection_is_lost() {
    let key = Key::new_local();
    let asked = Arc::new(Mutex::new(0));
    let (at, _ep) = fake_device_with(&key, {
        let asked = asked.clone();
        move |_, mut s, conn| {
            *asked.lock().unwrap() += 1;
            let nth = *asked.lock().unwrap();
            Box::pin(async move {
                if nth == 2 {
                    return conn.close(0u32.into(), b"gone");
                }
                let _ = write_json(&mut s, &ok(json!({"items":[]}))).await;
                let _ = s.shutdown().await;
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    for _ in 0..2 {
        let r = p.call(json!({"cmd":"res_ls","id":"123456789","term":"t"})).await;
        assert_eq!(r, json!({"event":"res_ls","id":"123456789","term":"t","items":[]}));
    }
    assert_eq!(*asked.lock().unwrap(), 3);
}

#[tokio::test]
async fn an_address_of_another_device_is_refused() {
    let key = Key::new_local();
    let (at, _ep, _, asked) = standing_still(&key, 0);
    let mut p = Phone::start(&key, "123456789", &at);
    for bad in ["", "x", "rapp://234567891/t/a", "rapp://mini/t/a", "rapp://123456789/t/a/../../b", "rapp://123456789/t//"] {
        assert_eq!(p.get("123456789", bad).await, failed("bad address"), "{bad}");
    }
    assert_eq!(p.call(json!({"cmd":"res_get","id":"123456789"})).await, failed("bad address"));
    assert_eq!(p.get("234567891", "rapp://234567891/t/a").await, failed("unknown host"));
    assert!(p.trace().is_empty() && !p.root.join("files").exists() && asked.lock().unwrap().is_empty());
    assert_eq!(p.get("123456789", "rapp://123456789/t/d/a.rapp-part").await, failed("bad name"));
    assert_eq!(p.trace()[0]["result"], "bad name");
}

#[tokio::test]
async fn an_old_device_is_unsupported() {
    let key = Key::new_local();
    let (at, _ep) = fake_device(&key, err("unknown op"));
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"res_ls","id":"123456789","term":WORK})).await;
    assert_eq!(r, json!({"event":"res_ls","id":"123456789","term":WORK,"unsupported":true}));
    assert_eq!(p.call(json!({"cmd":"res_dir","id":"123456789","addr":"rapp://123456789/t/d"})).await, failed("unknown op"));
    // One from before `seen` only says less, and no device is taken at its word.
    let (at, _ep) = fake_device(&key, json!({"ok":true,"items":[{"addr":"rapp://1/2/3","path":"/a","how":"said","by":"t","at":1,"size":2,"exists":true,"more":1}, 5]}));
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"res_ls","id":"123456789","term":"t"})).await;
    let item = json!({"addr":"rapp://123456789/t/a","path":"/a","how":"said","by":"t","at":1,"size":2,"exists":true});
    assert_eq!(r, json!({"event":"res_ls","id":"123456789","term":"t","items":[item]}));
}

// ---- opening a file on its device ----

/// `list`, and that files can be opened on the device it is of, where they can.
fn with_opens(mut list: Value) -> Value {
    if cfg!(target_os = "macos") {
        list["opens"] = json!(true);
    }
    list
}

impl Rig {
    /// What its (fake) `rapp-host` was to open so far.
    fn opened(&self) -> Vec<String> {
        std::fs::read_to_string(self._dirs[1].path().join("open.log")).unwrap_or_default().lines().map(String::from).collect()
    }
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_file_is_opened_on_its_device() {
    let rig = RelayRig::start().await;
    let on = json!({"relay": rig.addr, "key": rig.key.to_string()});
    let a = Rig::start_with(bins(), on.clone()).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    let (f, addr) = a.hand(WORK, "报告 1.pdf", b"hello").await;
    let notes = ok(json!({"app":"com.example.notes","name":"Notes"}));
    // Second, no address is known: the relay is the only way.
    for lan in [vec![a_addr(&a.svc).to_string()], vec![]] {
        let b = Rig::start_with(bins(), on.clone()).await;
        b.knows(&a, &rig.key, &lan).await;
        assert_eq!(b.ipc(json!({"cmd":"res_ls","device":"mini","term":WORK})).await["opens"], true);
        assert_eq!(b.ipc(json!({"cmd":"res_open","addr":addr})).await, notes);
        assert!(!b.root.join("files").exists() && b.opened().is_empty(), "nothing comes");
        let l = a.traced("open", if lan.is_empty() { 2 } else { 1 }).await.pop().unwrap();
        assert_eq!((&l["dir"], &l["peer"], &l["path"], &l["result"]), (&json!("out"), &json!(b.id), &json!(f), &json!("ok")), "{l}");
    }
    let ways: Vec<Value> = log_events(&a.home).iter().filter(|v| v["op"] == "res_open").map(|v| json!([v["path"], v["result"]])).collect();
    assert_eq!(ways, [json!(["lan", "ok"]), json!(["relay", "ok"])]);
    // On this very device.
    assert_eq!(a.ipc(json!({"cmd":"res_open","addr":addr})).await, notes);
    let l = a.traced("open", 3).await.pop().unwrap();
    assert_eq!((&l["dir"], &l["peer"]), (&json!("local"), &Value::Null), "{l}");
    assert_eq!(a.opened(), [f.to_str().unwrap(); 3]);
    a.log_has_no("报告");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn hub_opens_a_file_on_its_device() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (f, addr) = a.hand(WORK, "报告 1.pdf", b"hello").await;
    let (_, run) = a.hand(WORK, "a.command", b"x").await;
    let mut p = Phone::of(&a, &key).await;
    assert_eq!(p.call(json!({"cmd":"res_open","id":a.id,"addr":addr})).await, json!({"event":"res_open","id":a.id,"app":"com.example.notes","name":"Notes"}));
    assert_eq!(p.call(json!({"cmd":"res_open","id":a.id,"addr":run})).await, failed("runnable"));
    assert_eq!(a.opened(), [f.to_str().unwrap()]);
    let secret = res_addr::format(&a.id, WORK, &a.file("secret.md", "x"));
    assert_eq!(p.call(json!({"cmd":"res_open","id":a.id,"addr":secret})).await, failed("not handed over"));
    std::fs::write(a._dirs[1].path().join("open-no-app"), "").unwrap();
    assert_eq!(p.call(json!({"cmd":"res_open","id":a.id,"addr":addr})).await, failed("no app"));
    assert!(!p.root.join("files").exists());
    for word in ["报告", "secret"] {
        p.log_has_no(word);
        a.log_has_no(word);
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
#[tokio::test]
async fn no_file_is_opened_on_another_system() {
    let a = Rig::start_on(bins()).await;
    let (_, addr) = a.hand(WORK, "a.pdf", b"hello").await;
    assert_eq!(a.ipc(json!({"cmd":"res_open","addr":addr})).await, err("not supported"));
    assert!(a.opened().is_empty());
}

#[tokio::test]
async fn an_old_device_opens_nothing() {
    let key = Key::new_local();
    let (at, _ep) = fake_device(&key, err("unknown op"));
    let b = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    b.lists("123456789", std::slice::from_ref(&at));
    let mut p = Phone::start(&key, "123456789", &at);
    let addr = "rapp://123456789/t/a";
    assert_eq!(b.ipc(json!({"cmd":"res_open","addr":addr})).await, err("unknown op"));
    assert_eq!(p.call(json!({"cmd":"res_open","id":"123456789","addr":addr})).await, failed("unknown op"));
    for bad in ["", "x", "rapp://mini/t/a"] {
        assert_eq!(b.ipc(json!({"cmd":"res_open","addr":bad})).await, err("bad address"), "{bad}");
        assert_eq!(p.call(json!({"cmd":"res_open","id":"123456789","addr":bad})).await, failed("bad address"), "{bad}");
    }
    // Of another device than the one it is sent to.
    assert_eq!(p.call(json!({"cmd":"res_open","id":"123456789","addr":"rapp://234567891/t/a"})).await, failed("bad address"));
}

/// 500 files with long names are more than an ordinary reply may be.
#[tokio::test]
async fn a_full_list_reaches_the_hub() {
    let key = Key::new_local();
    let items: Vec<Value> = (0..500).map(|i| json!({"path": format!("/{}{i}", "长".repeat(300)), "exists": true})).collect();
    let (at, _ep) = fake_device(&key, ok(json!({"items": items})));
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"res_ls","id":"123456789","term":WORK})).await;
    assert_eq!(r["items"].as_array().map(Vec::len), Some(500), "{}", r["error"]);
}

#[tokio::test]
async fn the_hub_keeps_files_where_its_home_is_now() {
    let key = Key::new_local();
    let (at, _ep, bytes, _) = standing_still(&key, 0);
    let mut p = Phone::start(&key, "123456789", &at);
    let next = tempfile::tempdir().unwrap();
    let home = Phone::home(next.path(), &key, "123456789", &at);
    // No id yet: then there is no place for the trace.
    rapp_net::config::write_json(&home.join("service.json"), &json!({"key": key.to_string()})).unwrap();
    assert_eq!(p.call(json!({"cmd":"set_home","dir":home})).await["event"], "home_set");
    let r = p.get("123456789", "rapp://123456789/t/d/a.bin").await;
    let copy = next.path().join("files/from/123456789/d/a.bin");
    assert_eq!((&r["path"], std::fs::read(&copy).unwrap() == *bytes), (&json!(copy), true), "{r}");
    assert!(!next.path().join("devices").exists() && !p.root.join("files").exists());
}

// ---- put by the hub ----

impl Phone {
    /// A file the app picked, as the hub is told it, and as the trace has it.
    fn picked(&self, name: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
        let f = self._dirs[1].path().join(name);
        std::fs::write(&f, bytes).unwrap();
        (f.clone(), std::fs::canonicalize(f).unwrap())
    }

    async fn send_put(&mut self, id: &str, term: &str, file: &Path, tag: &str) -> u64 {
        self.send(json!({"cmd":"res_put","id":id,"term":term,"file":file,"tag":tag})).await
    }

    /// The answer, and the `sent` of every `res_put_progress` of `tag` before it.
    async fn put(&mut self, id: &str, term: &str, file: &Path, tag: &str) -> (Value, Vec<u64>) {
        let (req, mut told) = (self.send_put(id, term, file, tag).await, vec![]);
        loop {
            let mut v = self.hub.next().await;
            if v["req"] == req {
                v.as_object_mut().unwrap().remove("req");
                return (v, told);
            }
            if v["event"] == "res_put_progress" {
                assert_eq!(v, json!({"event":"res_put_progress","tag":tag,"sent":v["sent"],"size":size(file)}), "and no req");
                told.push(v["sent"].as_u64().unwrap());
            }
        }
    }
}

#[tokio::test]
async fn hub_puts_a_file() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let mut p = Phone::of(&a, &key).await;
    let bytes = noise(1 << 20);
    let (f, canon) = p.picked("照片 1.jpg", &bytes);
    let (r, told) = p.put(&a.id, WORK, &f, "t1").await;
    let landed = a.inbox(PHONE).join("照片_1.jpg");
    let addr = res_addr::format(&a.id, WORK, landed.to_str().unwrap());
    assert_eq!(r, json!({"event":"res_put","id":a.id,"tag":"t1","path":landed,"addr":addr}));
    assert!(!told.is_empty() && told.is_sorted() && told.iter().all(|n| *n <= 1 << 20), "{told:?}");
    assert!(std::fs::read(&landed).unwrap() == bytes);
    assert_eq!(a.listed(WORK).await, [landed.to_str().unwrap()]);
    let mut lines = p.trace();
    assert!(lines[0]["ts"].take().as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(lines, [json!({"ts":null,"op":"put","dir":"out","peer":a.id,"term":WORK,"path":canon,"bytes":1 << 20,"how":null,"ui":true,"result":"ok"})]);
    let there = a.traced("put", 1).await.remove(0);
    assert_eq!((&there["peer"], &there["ui"]), (&json!(PHONE), &json!(false)), "{there}");
    assert_eq!(p.put(&a.id, "term:pty:none", &f, "t1").await, (failed("no session"), vec![]));
    a.svc.stop();
    assert_eq!(p.put(&a.id, WORK, &f, "t1").await, (failed("offline"), vec![]));
    p.log_has_no("照片");
    a.log_has_no("照片");
}

#[tokio::test]
async fn hub_puts_only_a_regular_file() {
    let key = Key::new_local();
    let asked = Arc::new(Mutex::new(0));
    let (at, _ep) = fake_device_with(&key, {
        let asked = asked.clone();
        move |_, _, _| {
            *asked.lock().unwrap() += 1;
            Box::pin(async {})
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let (f, _) = p.picked("a.jpg", b"x");
    let (dir, link, own) = (f.parent().unwrap().to_path_buf(), f.with_file_name("link"), p.root.join("local/service.json"));
    std::os::unix::fs::symlink(&own, &link).unwrap();
    let table = [(dir.join("none"), "no file"), (dir, "not a file"), ("a.jpg".into(), "no file"), (own, "denied"), (link, "denied"), (p.root.join("local/../local/hosts.json"), "denied")];
    for (i, (file, why)) in table.into_iter().enumerate() {
        assert_eq!(p.put("123456789", WORK, &file, "t").await, (failed(why), vec![]), "{}", file.display());
        let l = p.trace();
        assert_eq!((l.len(), &l[i]["result"], &l[i]["bytes"]), (i + 1, &json!(why), &json!(0)));
    }
    assert_eq!(p.put("234567891", WORK, &f, "t").await.0, failed("unknown host"));
    for k in ["id", "term", "file", "tag"] {
        let mut cmd = json!({"cmd":"res_put","id":"123456789","term":WORK,"file":f,"tag":"t"});
        cmd.as_object_mut().unwrap().remove(k);
        assert_eq!(p.call(cmd).await, failed(&format!("missing {k}")));
    }
    assert_eq!(*asked.lock().unwrap(), 0, "the other device was not asked");
}

/// On a computer every file that leaves passes the check of the service.
#[tokio::test]
async fn a_hub_beside_a_service_puts_nothing() {
    let key = Key::new_local();
    let mut p = Phone::start_with(&key, "123456789", "127.0.0.1:9", Hub::start);
    let (f, _) = p.picked("a.jpg", b"x");
    assert_eq!(p.put("123456789", WORK, &f, "t").await, (failed("service owns access"), vec![]));
    assert!(p.trace().is_empty());
}

#[tokio::test]
async fn hub_stops_a_put_and_goes_on_from_the_part() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let mut p = Phone::of(&a, &key).await;
    let bytes = noise(32 << 20);
    let (f, _) = p.picked("a.bin", &bytes);
    let dir = a.inbox(PHONE);
    let part = dir.join(format!("a.bin.{}.{}.rapp-part", 32 << 20, mtime_ms(&f)));
    let put = p.send_put(&a.id, WORK, &f, "t1").await;
    until("some of it", || size(&part) > 2 << 20).await;
    p.send(json!({"cmd":"res_stop","tag":"t1"})).await;
    assert_eq!(p.answer(put).await, failed("broken off"));
    assert_eq!(p.trace()[0]["result"], "broken off");
    assert_eq!(a.traced("put", 1).await[0]["result"], "broken off");
    let had = size(&part);
    assert!(had > 2 << 20 && had < 32 << 20 && names(&dir).len() == 1 && a.listed(WORK).await.is_empty(), "{had}");
    let (r, told) = p.put(&a.id, WORK, &f, "t2").await;
    assert_eq!(r["path"], json!(dir.join("a.bin")), "{r}");
    assert!(told[0] >= had, "{told:?} {had}");
    assert!(std::fs::read(dir.join("a.bin")).unwrap() == bytes);
    assert_eq!(names(&dir), ["a.bin"]);
    assert_eq!((&a.traced("put", 2).await[1]["bytes"], &p.trace()[1]["bytes"]), (&json!((32 << 20) - had), &json!((32 << 20) - had)));
}

/// Where the fake device is, and the `have` that each `res_put` was told. It takes `HALF` of the first `still` files and then stands still; of a file
/// after that it has `HALF`, takes the rest and says so.
fn taking_half(key: &Key, still: usize) -> (String, quinn::Endpoint, Asked) {
    let asked = Asked::default();
    let (at, ep) = fake_device_with(key, {
        let asked = asked.clone();
        move |op, mut s, _| {
            let have = {
                let mut a = asked.lock().unwrap();
                let have = if a.len() < still { 0 } else { HALF };
                a.push(have);
                have
            };
            Box::pin(async move {
                let _ = write_json(&mut s, &ok(json!({"have":have}))).await;
                if have == 0 {
                    let _ = s.read_exact(&mut vec![0; HALF]).await;
                    return std::future::pending().await;
                }
                let left = op["size"].as_u64().unwrap() as usize - HALF;
                if s.read_exact(&mut vec![0; left]).await.is_ok() {
                    let _ = write_json(&mut s, &ok(json!({"path":"/d/a.bin"}))).await;
                    let _ = s.shutdown().await;
                }
            })
        }
    });
    (at, ep, asked)
}

#[tokio::test]
async fn a_put_ends_when_the_app_goes_to_the_background() {
    let key = Key::new_local();
    let (at, _ep, asked) = taking_half(&key, 1);
    let mut p = Phone::start_with(&key, "123456789", &at, Hub::start_quiet_owning);
    // More than is on its way at a time.
    let (f, _) = p.picked("a.bin", &noise(32 << 20));
    let put = p.send_put("123456789", WORK, &f, "t").await;
    until("asked", || asked.lock().unwrap().len() == 1).await;
    p.hub.send(json!({"cmd":"presence","paused":true})).await;
    assert_eq!(p.answer(put).await, failed("broken off"));
    assert_eq!(p.put("123456789", WORK, &f, "t").await.0, failed("offline"), "nothing goes out from there");
    p.hub.send(json!({"cmd":"presence","paused":false})).await;
    let (r, told) = p.put("123456789", WORK, &f, "t").await;
    assert_eq!((&r["path"], told[0] >= HALF as u64), (&json!("/d/a.bin"), true), "{r}");
    assert_eq!(*asked.lock().unwrap(), [0, HALF]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_right_behind_its_put_reaches_it() {
    let key = Key::new_local();
    let (at, _ep, _) = taking_half(&key, usize::MAX);
    let mut p = Phone::start(&key, "123456789", &at);
    // More than is on its way at a time: one that all went ends as `no answer`.
    let (f, _) = p.picked("a.bin", &noise(32 << 20));
    for i in 0..100 {
        let tag = i.to_string();
        let put = p.send_put("123456789", WORK, &f, &tag).await;
        p.send(json!({"cmd":"res_stop","tag":tag})).await;
        assert_eq!(p.answer(put).await, failed("broken off"), "{i}");
    }
}

#[tokio::test]
async fn hub_puts_through_the_relay() {
    let rig = RelayRig::start().await;
    let a = Rig::start_with(bins(), json!({"relay": rig.addr, "key": rig.key.to_string()})).await;
    wait_status(&mut Ipc::open(&a.svc, &a.home).await, |s| s["relay"] == "connected").await;
    let mut p = Phone::start_with(&rig.key, &a.id, "", |home, bins| {
        rapp_net::config::write_json(&home.join("service.json"), &json!({"id": PHONE, "relay": rig.addr, "key": rig.key.to_string()})).unwrap();
        std::fs::write(home.join("hosts.json"), json!([{"id": a.id, "name": "mini", "lan": []}]).to_string()).unwrap();
        Hub::start_owning(home, bins)
    });
    let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
    assert_eq!(r["event"], "logged_in", "{r}");
    let bytes = noise(4 << 20);
    let (f, _) = p.picked("a.bin", &bytes);
    let (r, _) = p.put(&a.id, WORK, &f, "t").await;
    assert!(std::fs::read(r["path"].as_str().unwrap_or_else(|| panic!("{r}"))).unwrap() == bytes);
    let l = wait_log(&a.home, "request", |v| v["op"] == "res_put").await;
    assert_eq!(l["path"], "relay", "{l}");
}

#[tokio::test]
async fn an_old_device_takes_no_file() {
    let key = Key::new_local();
    let (at, _ep) = fake_device(&key, err("unknown op"));
    let mut p = Phone::start(&key, "123456789", &at);
    let (f, _) = p.picked("a.bin", b"x");
    assert_eq!(p.put("123456789", WORK, &f, "t").await, (failed("unknown op"), vec![]));
}

/// The session is on the same connection as the files sent.
#[tokio::test]
async fn a_put_that_fails_leaves_the_session_alone() {
    let key = Key::new_local();
    let conns = Arc::new(Mutex::new(Vec::new()));
    let (at, _ep) = fake_device_with(&key, {
        let conns = conns.clone();
        move |op, mut s, conn| {
            conns.lock().unwrap().push(conn.stable_id());
            Box::pin(async move {
                if op["op"] == "open" {
                    write_json(&mut s, &ok(json!({"token":"t"}))).await.unwrap();
                    let (mut r, mut w) = tokio::io::split(s);
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                    return;
                }
                match op["term"].as_str().unwrap() {
                    // No answer on this stream; the connection is fine.
                    "closes" => {}
                    "breaks" => {
                        let _ = write_json(&mut s, &ok(json!({"have":0}))).await;
                    }
                    _ => {
                        let _ = write_json(&mut s, &ok(json!({"have":0}))).await;
                        std::future::pending::<()>().await
                    }
                }
                let _ = s.shutdown().await;
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let r = p.call(json!({"cmd":"open","id":"123456789","app":"a","embed":true})).await;
    let mut session = tokio::net::TcpStream::connect(("127.0.0.1", r["port"].as_u64().unwrap() as u16)).await.unwrap();
    let (f, _) = p.picked("a.bin", &noise(32 << 20));
    for (term, why) in [("closes", "offline"), ("breaks", "broken off"), ("stands", "broken off")] {
        let put = p.send_put("123456789", term, &f, "t").await;
        if term == "stands" {
            until("asked", || conns.lock().unwrap().len() == 4).await;
            p.send(json!({"cmd":"res_stop","tag":"t"})).await;
        }
        assert_eq!(p.answer(put).await, failed(why), "{term}");
        session.write_all(b"ping").await.unwrap();
        session.read_exact(&mut [0; 4]).await.expect("the session goes on");
    }
    assert_eq!(p.call(json!({"cmd":"open","id":"123456789","app":"b","embed":true})).await["event"], "opened");
    let conns = conns.lock().unwrap().clone();
    assert!(conns.len() == 5 && conns.iter().all(|c| *c == conns[0]), "{conns:?}");
}

// ---- how far a get is, and previews ----

/// The lines of `program` up to the reply to the command it sent: the progress lines, and the reply.
async fn told(program: &mut Ipc) -> (Vec<Value>, Value) {
    let mut lines = Vec::new();
    loop {
        let v = program.next().await;
        if v.get("got").is_none() {
            return (lines, v);
        }
        lines.push(v);
    }
}

#[tokio::test]
async fn a_get_tells_how_far_it_is() {
    let (a, c) = pair().await;
    let (_, addr) = a.hand(WORK, "a.bin", &noise(3 << 20)).await;
    let mut program = Ipc::open(&c.svc, &c.home).await;
    program.send(json!({"cmd":"res_get","addr":addr,"progress":true})).await;
    let (lines, r) = told(&mut program).await;
    assert_eq!((&r["ok"], &r["bytes"]), (&json!(true), &json!(3 << 20)), "{r}");
    assert!(!lines.is_empty());
    let mut last = 0;
    for l in &lines {
        assert_eq!((l.as_object().unwrap().len(), &l["size"]), (2, &json!(3_145_728)), "{l}");
        let got = l["got"].as_u64().unwrap();
        assert!(last <= got && got <= 3 << 20, "{lines:?}");
        last = got;
    }
    // Without `progress`, the reply alone.
    let (g, addr) = a.hand(WORK, "b.bin", &noise(3 << 20)).await;
    let mut program = Ipc::open(&c.svc, &c.home).await;
    program.send(json!({"cmd":"res_get","addr":addr})).await;
    assert_eq!(program.next().await["path"], json!(c.copy(&a.id, &g)));
}

/// A fake device with `/d/a.md` (10 bytes), which refers to `p.png` (12 bytes). Both come in two parts, the picture's a
/// while apart: long enough for a line about it to go out.
fn with_slow_picture(key: &Key) -> (String, quinn::Endpoint) {
    fake_device_with(key, |op, mut s, _| {
        Box::pin(async move {
            if op["op"] == "res_list" {
                let _ = write_json(&mut s, &ok(json!({"items":[{"path":"/d/p.png"}]}))).await;
                return drop(s.shutdown().await);
            }
            let (first, then, wait) = if op["path"] == "/d/a.md" { ("![](p", ".png)", 100) } else { ("half", "and more", 600) };
            let _ = write_json(&mut s, &ok(json!({"size":first.len() + then.len(),"mtime":1_700_000_000_123u64}))).await;
            let _ = s.write_all(first.as_bytes()).await;
            tokio::time::sleep(Duration::from_millis(wait)).await;
            let _ = s.write_all(then.as_bytes()).await;
            let _ = s.shutdown().await;
        })
    })
}

#[tokio::test]
async fn a_get_tells_how_far_the_document_is_not_what_it_refers_to() {
    let key = Key::new_local();
    let (at, _ep) = with_slow_picture(&key);
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.lists("123456789", &[at]);
    let (addr, copy) = (res_addr::format("123456789", WORK, "/d/a.md"), c.copy("123456789", Path::new("/d/a.md")));
    let mut program = Ipc::open(&c.svc, &c.home).await;
    program.send(json!({"cmd":"res_get","addr":addr,"ui":true,"refs":true,"progress":true})).await;
    let (lines, r) = told(&mut program).await;
    assert_eq!(r, json!({"ok":true,"path":copy,"bytes":10,"fresh":true}));
    assert!(!lines.is_empty() && lines.iter().all(|l| l["size"] == 10), "{lines:?}");
    assert_eq!(size(&copy.with_file_name("p.png")), 12);
}

impl Phone {
    /// What came before the answer to `req`, and that answer without `req`.
    async fn with_before(&mut self, req: u64) -> (Vec<Value>, Value) {
        let mut before = Vec::new();
        loop {
            let mut v = self.hub.next().await;
            if v["req"] == req {
                v.as_object_mut().unwrap().remove("req");
                return (before, v);
            }
            before.push(v);
        }
    }
}

#[tokio::test]
async fn hub_tells_how_far_the_document_is_not_what_it_refers_to() {
    let key = Key::new_local();
    let (at, _ep) = with_slow_picture(&key);
    let mut p = Phone::start(&key, "123456789", &at);
    let (addr, copy) = (res_addr::format("123456789", WORK, "/d/a.md"), p.copy("123456789", Path::new("/d/a.md")));
    let req = p.send(json!({"cmd":"res_get","id":"123456789","addr":addr,"refs":true})).await;
    let (before, r) = p.with_before(req).await;
    assert_eq!(r, json!({"event":"res_get","id":"123456789","path":copy,"bytes":10,"fresh":true}));
    let told: Vec<&Value> = before.iter().filter(|e| e["event"] == "res_get_progress").collect();
    assert!(!told.is_empty(), "{before:?}");
    for e in told {
        let got = e["got"].as_u64().unwrap();
        assert!(got <= 10 && *e == json!({"event":"res_get_progress","addr":addr,"got":got,"size":10}), "{before:?}");
    }
    assert_eq!(size(&copy.with_file_name("p.png")), 12);
}

#[tokio::test]
async fn hub_gets_a_preview() {
    let key = Key::new_local();
    let asked = Arc::new(Mutex::new(Vec::<Value>::new()));
    let (at, _ep) = fake_device_with(&key, {
        let asked = asked.clone();
        move |op, mut s, _| {
            let nth = {
                let mut a = asked.lock().unwrap();
                a.push(op.clone());
                a.iter().filter(|o| **o == op).count()
            };
            Box::pin(async move {
                let head = match (op["op"].as_str().unwrap_or_default(), op["path"].as_str().unwrap_or_default()) {
                    ("res_get", _) => ok(json!({"size":5,"mtime":1_700_000_000_123u64})),
                    // The same twice: told once.
                    ("res_preview", "/d/p.png") if nth <= 2 => ok(json!({"making":true,"pct":40,"ahead":1})),
                    ("res_preview", "/d/p.png") => ok(json!({"size":4,"mtime":1_700_000_000_123u64,"orig":5,"w":0,"h":10})),
                    ("res_preview", "/d/s.png") => ok(json!({"making":true,"pct":0,"ahead":3})),
                    _ => err("unknown op"),
                };
                let _ = write_json(&mut s, &head).await;
                if op["op"] == "res_get" {
                    let _ = s.write_all(b"hello").await;
                } else if head.get("size").is_some() {
                    let _ = s.write_all(b"jp").await;
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    let _ = s.write_all(b"eg").await;
                }
                let _ = s.shutdown().await;
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let addr = |path: &str| res_addr::format("123456789", WORK, path);
    let preview = |path: &str| json!({"cmd":"res_preview","id":"123456789","addr":addr(path)});
    let req = p.send(preview("/d/p.png")).await;
    let (before, r) = p.with_before(req).await;
    let pic = p.root.join("files/previews/123456789/d/p.png.jpg");
    // Sides of 0 are not known.
    assert_eq!(r, json!({"event":"res_preview","id":"123456789","path":pic,"bytes":4,"fresh":true,"kind":"image","orig":5,"h":10}));
    assert_eq!(std::fs::read(&pic).unwrap(), b"jpeg");
    let made: Vec<&Value> = before.iter().filter(|e| e["event"] == "res_preview_progress").collect();
    assert_eq!(made, [&json!({"event":"res_preview_progress","addr":addr("/d/p.png"),"pct":40,"ahead":1})]);
    let got: Vec<&Value> = before.iter().filter(|e| e["event"] == "res_get_progress").collect();
    assert!(!got.is_empty() && got.iter().all(|e| e["addr"] == addr("/d/p.png") && e["size"] == 4), "{before:?}");
    // There was no copy of the original to look at.
    assert!(asked.lock().unwrap().iter().all(|o| o["op"] == "res_preview"));

    // With the original here as it is there, that is the answer: no preview is asked for, and there is no line.
    assert_eq!(p.get("123456789", &addr("/d/o.png")).await["fresh"], true);
    let original = json!({"event":"res_preview","id":"123456789","original":true});
    assert_eq!(p.call(preview("/d/o.png")).await, original);
    let of = |path: &str| asked.lock().unwrap().iter().filter(|o| o["path"] == path).map(|o| o["op"].clone()).collect::<Vec<_>>();
    assert_eq!(of("/d/o.png"), ["res_get", "res_get"]);
    // A device that does not know previews, and a file that has none.
    assert_eq!(p.call(preview("/d/q.png")).await, original);
    assert_eq!(p.call(preview("/d/a.txt")).await, original);
    assert_eq!(of("/d/a.txt"), Vec::<Value>::new());

    // A preview is stopped by its address.
    let req = p.send(preview("/d/s.png")).await;
    until("asked", || !of("/d/s.png").is_empty()).await;
    let left = Instant::now();
    p.send(json!({"cmd":"res_stop","addr":addr("/d/s.png")})).await;
    assert_eq!(p.answer(req).await, failed("broken off"));
    assert!(left.elapsed() < Duration::from_secs(5));

    let lines: Vec<_> = p.trace().iter().map(|l| [&l["op"], &l["path"], &l["bytes"], &l["ui"], &l["result"]].map(Value::clone)).collect();
    assert_eq!(
        lines,
        [
            [json!("preview"), json!("/d/p.png"), json!(4), json!(true), json!("ok")],
            [json!("get"), json!("/d/o.png"), json!(5), json!(true), json!("ok")],
            [json!("preview"), json!("/d/s.png"), json!(0), json!(true), json!("broken off")],
        ]
    );
}


#[tokio::test]
async fn hub_shows_the_copy_from_before_of_a_picture_the_device_cannot_be_asked_about() {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let (f, addr) = a.hand(WORK, "a.png", b"hello").await;
    let (g, deleted) = a.hand(WORK, "c.png", b"world").await;
    let (_, never) = a.hand(WORK, "b.png", b"x").await;
    let mut p = Phone::of(&a, &key).await;
    assert_eq!(p.get(&a.id, &addr).await["fresh"], true);
    assert_eq!(p.get(&a.id, &deleted).await["fresh"], true);
    let preview = |addr: &str| json!({"cmd":"res_preview","id":a.id,"addr":addr});
    let original = json!({"event":"res_preview","id":a.id,"original":true});

    // The file is gone there: the copy here is shown, as the copy from before.
    std::fs::remove_file(&g).unwrap();
    assert_eq!(p.call(preview(&deleted)).await, original);
    let r = p.get(&a.id, &deleted).await;
    assert_eq!((&r["path"], &r["stale"], &r["why"]), (&json!(p.copy(&a.id, &g)), &json!(true), &json!("gone")), "{r}");

    // The device is offline.
    a.svc.stop();
    assert_eq!(p.call(preview(&addr)).await, original);
    let r = p.get(&a.id, &addr).await;
    assert_eq!((&r["path"], &r["stale"], &r["why"]), (&json!(p.copy(&a.id, &f)), &json!(true), &json!("offline")), "{r}");
    // Without a copy here, that is what is said.
    assert_eq!(p.call(preview(&never)).await, failed("offline"));
    let lines: Vec<_> = p.trace().iter().map(|l| [&l["op"], &l["result"]].map(Value::clone)).collect();
    assert_eq!(lines, [["get", "ok"], ["get", "ok"], ["get", "gone"], ["get", "offline"], ["preview", "offline"]].map(|l| l.map(|s| json!(s))));
}

#[tokio::test]
async fn hub_shows_the_copy_from_before_when_the_preview_cannot_be_got() {
    let key = Key::new_local();
    let gets = Arc::new(Mutex::new(0));
    let (at, _ep) = fake_device_with(&key, {
        let gets = gets.clone();
        move |op, mut s, _| {
            let nth = {
                let mut n = gets.lock().unwrap();
                *n += usize::from(op["op"] == "res_get");
                *n
            };
            Box::pin(async move {
                // Another version after the first get; its preview is gone by the time it is asked for.
                let head = match (op["op"].as_str().unwrap_or_default(), nth) {
                    ("res_get", 1) => ok(json!({"size":5,"mtime":1_700_000_000_123u64})),
                    ("res_get", _) => ok(json!({"size":6,"mtime":1_700_000_000_456u64})),
                    _ => err("gone"),
                };
                let _ = write_json(&mut s, &head).await;
                if nth == 1 && op["op"] == "res_get" {
                    let _ = s.write_all(b"hello").await;
                }
                let _ = s.shutdown().await;
            })
        }
    });
    let mut p = Phone::start(&key, "123456789", &at);
    let addr = |path: &str| res_addr::format("123456789", WORK, path);
    let preview = |path: &str| json!({"cmd":"res_preview","id":"123456789","addr":addr(path)});
    assert_eq!(p.get("123456789", &addr("/d/o.png")).await["fresh"], true);
    assert_eq!(p.call(preview("/d/o.png")).await, json!({"event":"res_preview","id":"123456789","original":true}));
    assert_eq!(p.call(preview("/d/n.png")).await, failed("gone"));
}
