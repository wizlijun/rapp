#![cfg(unix)]
//! Files a terminal session hands over (session-resources spec): `res_add` and `res_ls` on one device, with a live
//! `rapp-term` session, and `rapp res` against them.

mod common;

use common::live_term::{bins_real, Win};
use common::*;
use rapp_net::res_addr;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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
        let (data, scratch) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = data.path().to_path_buf();
        let home = rapp_net::config::local(&root);
        service_json(&home);
        std::fs::write(home.join("term.json"), r#"{"allow":true}"#).unwrap();
        let svc = rapp_service::Service::start(rapp_service::Opts {
            home: home.clone(),
            bin_dir: Some(bins.path().to_path_buf()),
            gui: None,
            lock_grace: Duration::from_secs(1),
            worker_idle: Duration::from_secs(60),
            log_dir: home.join("logs"),
            runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
            update: None,
            data_root: Some(root.clone()),
            advertise_lan: None,
            forward_sum_every: Duration::from_secs(600),
            forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
            channels: true,
            pacing: true,
            map_ports: TEST_PORTS,
            own_ports: true,
            load: Some(fake_load()),
            ai_usage: None,
            resident: None,
            prelogin: false,
        })
        .await
        .unwrap();
        let id = ipc_once(&svc, &home, json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
        let files = std::fs::canonicalize(scratch.path()).unwrap();
        Rig { svc, root, home, id, files, _dirs: [data, bins, scratch] }
    }

    async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home, cmd).await
    }

    /// A new session named `name`, and its id once it is listed (one that is not in `old`).
    async fn term(&self, name: &str, old: &[&str]) -> (Win, String) {
        let win = Win::start(&self.home.join("term"), &self.files, name);
        let end = Instant::now() + WAIT;
        loop {
            let r = self.ipc(json!({"cmd":"term_watch"})).await;
            let mut rows = r["terms"].as_array().into_iter().flatten();
            if let Some(t) = rows.find(|t| t["name"] == name && !old.contains(&t["id"].as_str().unwrap())) {
                return (win, t["id"].as_str().unwrap().to_string());
            }
            assert!(Instant::now() < end, "no session {name}: {r}");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    fn file(&self, name: &str, text: &str) -> String {
        let p = self.files.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    }

    /// Every line of the trace so far.
    fn trace(&self) -> Vec<Value> {
        let dir = self.root.join("devices").join(&self.id).join("res-log");
        let Ok(days) = std::fs::read_dir(dir) else { return vec![] };
        let text: String = days.map(|d| std::fs::read_to_string(d.unwrap().path()).unwrap()).collect();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// No name of a handed-over file is in the running log.
    fn log_has_no(&self, word: &str) {
        let log = std::fs::read_to_string(self.home.join("logs/service.log")).unwrap_or_default();
        assert!(!log.contains(word), "{log}");
    }
}

fn mode(p: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).unwrap().permissions().mode() & 0o777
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
    let paths = [a.files.join("none.md"), a.files.clone(), a.home.join("x")].map(|p| p.to_str().unwrap().to_string());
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
    // The grace is for random keys only, and the fake's own session has a name there.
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
}

// ---- the program ----

struct Run {
    code: i32,
    out: String,
    err: String,
}

/// `rapp res <args>` in the scratch dir, inside session `term` (None: in no rapp terminal).
async fn rapp(a: &Rig, term: Option<&str>, args: &[&str]) -> Run {
    let bin = tokio::task::spawn_blocking(cli_bin).await.unwrap();
    let mut c = tokio::process::Command::new(bin);
    c.arg("res").args(args).current_dir(&a.files).env("RAPP_LOCAL", &a.home).env_remove("RAPP_TERM").stdin(std::process::Stdio::null());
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

    let r = rapp(&a, Some(&t), &["add", ".", "--json"]).await;
    let v: Value = serde_json::from_str(&r.out).unwrap();
    assert_eq!((r.code, r.err.as_str()), (1, ""));
    assert_eq!((&v["added"], &v["skipped"]), (&json!([]), &json!([{"path": a.files, "why": "not a file"}])), "{v}");
    assert_eq!((&v["ok"], &v["error"], &v["message"]), (&json!(false), &json!("skipped"), &json!("有 1 个文件没有交出去")), "{v}");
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
