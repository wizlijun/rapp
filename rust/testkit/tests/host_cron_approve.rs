//! Approving a Host's scheduled command job (cron spec 2026-12-10 §10, §12 D3/D14; SF-261213-08): a computer's app
//! approves another device's job through its own hub, as a phone does; the local IPC and the `rapp` CLI the Host can use
//! approve nothing, on this device or another. A is the device with the Host and its job; B is the computer, with a
//! service and the app's hub on B's device key, which A trusts.

mod common;
use common::*;

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

const JOB: &str = "backup";

struct Rig {
    a: TestService,
    a_root: tempfile::TempDir,
    dir: PathBuf,
    b: TestService,
}

/// A service with the Host component, a data root of its own and its Host's directory at the default place.
async fn a_service() -> (TestService, tempfile::TempDir) {
    let (home, bins, root) = (tempfile::tempdir().unwrap(), bins(), tempfile::tempdir().unwrap());
    // A key, which B holds too: a device of the owner's.
    let key = rapp_wire::Key::new_local().to_string();
    let cfg = json!({"id": null, "name": "test-a", "password": PASSWORD, "port": 0, "ipc_port": 0, "key": key});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let svc = rapp_service::Service::start(rapp_service::Opts {
        home: home.path().to_path_buf(),
        bin_dir: Some(bins.path().to_path_buf()),
        gui: None,
        lock_grace: Duration::from_secs(1),
        worker_idle: Duration::from_secs(60),
        log_dir: home.path().join("logs"),
        runner: std::sync::Arc::new(rapp_update::fake::FakeRunner::new()),
        update: None,
        data_root: Some(root.path().to_path_buf()),
        advertise_lan: None,
        forward_sum_every: Duration::from_secs(600),
        forward_priority: rapp_conn::relay::FORWARD_PRIORITY,
        channels: true,
        pacing: true,
        map_ports: (0, 0),
        own_ports: true,
        load: Some(fake_load()),
        ai_usage: None,
        host: Some(rapp_service::HostOpts { checks: false, ..rapp_service::HostOpts::system() }),
        resident: None,
        prelogin: false,
        applock: None,
    })
    .await
    .unwrap();
    let id = ipc_once(&svc, home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap().to_string();
    (TestService { svc, home, bins, id }, root)
}

impl Rig {
    async fn start() -> Rig {
        let (a, a_root) = a_service().await;
        let dir = a_root.path().join("agent").join(&a.id);
        std::fs::create_dir_all(&dir).unwrap();
        // B holds A's key and has logged in there with its own device key, as a computer A lists does.
        let key = ipc_once(&a.svc, a.home.path(), json!({"cmd":"show_key"})).await["key"].as_str().unwrap().to_string();
        let (b_home, b_bins) = (tempfile::tempdir().unwrap(), bins());
        let cfg = json!({"id": null, "name": "test-b", "password": PASSWORD, "port": 0, "ipc_port": 0, "key": key});
        rapp_net::config::write_json(&b_home.path().join("service.json"), &cfg).unwrap();
        login(&a, b_home.path()).await;
        let hosts = json!([{"id": a.id, "name": "a", "lan": [a_addr(&a.svc).to_string()]}]);
        std::fs::write(b_home.path().join("hosts.json"), hosts.to_string()).unwrap();
        let b_svc = start_service(b_home.path(), b_bins.path(), Duration::from_secs(60)).await;
        let b_id = ipc_once(&b_svc, b_home.path(), json!({"cmd":"status"})).await["id"].as_str().unwrap_or_default().to_string();
        let r = Rig { a, a_root, dir, b: TestService { svc: b_svc, home: b_home, bins: b_bins, id: b_id } };
        // The Host adds a command job, as it does: through `rapp host cron add`.
        let out = r.cli(r.a.home.path(), &["add", "--id", JOB, "--name", "备份", "--every", "1h", "--command", "echo hi"]).await;
        assert!(out.status.success(), "{out:?}");
        r
    }

    /// `rapp host cron <args> --dir <A's Host dir>` as the Host runs it, on the device whose local directory is `local`.
    async fn cli(&self, local: &Path, args: &[&str]) -> std::process::Output {
        let mut c = tokio::process::Command::new(cli_bin());
        c.args(["host", "cron"]).args(args).arg("--dir").arg(&self.dir);
        c.env("RAPP_LOCAL", local).env_remove("RAPP_TERM").env_remove("RAPP_HOST_DIR");
        tokio::time::timeout(WAIT, c.output()).await.expect("in time").unwrap()
    }

    async fn a_ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.a.svc, self.a.home.path(), cmd).await
    }

    async fn b_ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.b.svc, self.b.home.path(), cmd).await
    }

    /// The job as A lists it.
    async fn job(&self) -> Value {
        let l = self.a_ipc(json!({"cmd":"host_cron","act":"list"})).await;
        l["jobs"].as_array().and_then(|j| j.iter().find(|j| j["id"] == JOB).cloned()).unwrap_or_else(|| panic!("no job: {l}"))
    }

    /// A's approval record of the job, as its service keeps it (`local/host-cron/<id>`).
    fn record(&self) -> Option<String> {
        std::fs::read_to_string(rapp_net::config::local(self.a_root.path()).join("host-cron").join(JOB)).ok()
    }

    fn edits(&self) -> Vec<Value> {
        let text = std::fs::read_to_string(self.dir.join("log/cron-edits.jsonl")).unwrap_or_default();
        text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn approvals(&self) -> Vec<Value> {
        self.edits().into_iter().filter(|e| e["act"] == "approve").collect()
    }

    /// Still waits for a person, and nothing anywhere says otherwise.
    async fn still_waits(&self, what: &str) {
        let j = self.job().await;
        assert_eq!(j["approval"], "pending", "{what}: {j}");
        assert_eq!(self.record(), None, "{what}");
        assert!(self.approvals().is_empty(), "{what}: {:?}", self.edits());
    }
}

/// The hub's answer to `v` (its `req`): other events (the `hosts` it saves on a first connect) are passed over.
async fn ask(hub: &mut Hub, v: Value) -> Value {
    let req = v["req"].clone();
    hub.send(v).await;
    loop {
        let e = tokio::time::timeout(WAIT, hub.next()).await.expect("an answer in time");
        if e["req"] == req {
            return e;
        }
    }
}

/// The local IPC, on this device and forwarded to another, and the `rapp` CLI the Host can use, approve nothing.
#[tokio::test]
async fn the_local_ipc_and_the_cli_approve_nothing_here_or_there() {
    let r = Rig::start().await;
    let job = r.job().await;
    assert_eq!(job["approval"], "pending", "{job}");
    let sig = job["sig"].as_str().expect("a command job has its sig").to_string();

    // A's own IPC, with exactly what a person would have seen.
    let here = r.a_ipc(json!({"cmd":"host_cron","act":"approve","job":JOB,"rev":sig})).await;
    assert_eq!((&here["ok"], &here["error"]), (&json!(false), &json!("approve in the app")), "{here}");
    r.still_waits("A's IPC").await;
    // B's IPC, forwarded to A: refused on B, before it goes.
    let there = r.b_ipc(json!({"cmd":"host_cron","device":r.a.id,"act":"approve","job":JOB,"rev":sig,"ui":"desktop"})).await;
    assert_eq!((&there["ok"], &there["error"]), (&json!(false), &json!("approve in the app")), "{there}");
    r.still_waits("B's IPC, forwarded").await;
    // Named by name too.
    let there = r.b_ipc(json!({"cmd":"host_cron","device":"a","act":"approve","job":JOB,"rev":sig})).await;
    assert_eq!(there["error"], "approve in the app", "{there}");
    r.still_waits("B's IPC, by name").await;
    let a_log = log_events(r.a.home.path());
    assert!(!a_log.iter().any(|v| v["ev"] == "host_cron" && v["act"] == "approve" && v["by"] != "local"), "nothing came from B: {a_log:?}");

    // The CLI: on A, and on B (whose IPC is the one it reaches there); no word of it approves.
    for local in [r.a.home.path(), r.b.home.path()] {
        for args in [vec!["approve", JOB], vec!["approve", JOB, "--rev", &sig], vec!["enable", JOB]] {
            let _ = r.cli(local, &args).await;
        }
        r.still_waits("rapp host cron").await;
    }
    let out = r.cli(r.a.home.path(), &["approve", JOB]).await;
    assert!(!out.status.success(), "{out:?}");
    // Writing the job again, whoever writes it, approves nothing either.
    let out = r.cli(r.a.home.path(), &["edit", JOB, "--name", "备份2"]).await;
    assert!(out.status.success(), "{out:?}");
    r.still_waits("an edit").await;
}

/// A computer's app approves A's job through its own hub (B's device key), with what the person saw: A records it as
/// approved, from B, from a computer's app. One whose command changed since is refused, and it still waits.
#[tokio::test]
async fn a_computer_approves_another_devices_job_through_its_own_hub() {
    let r = Rig::start().await;
    let sig = r.job().await["sig"].as_str().unwrap().to_string();
    let mut hub = Hub::start(r.b.home.path(), r.b.bins.path());

    // Not what is there now: refused, and it still waits.
    let no = ask(&mut hub, json!({"cmd":"host_cron","id":r.a.id,"act":"approve","job":JOB,"rev":"not-what-was-seen","ui":"desktop","req":1})).await;
    assert!(no.to_string().contains("这条任务的命令刚改过，再看一眼"), "{no}");
    r.still_waits("another rev").await;
    // The Host changes the command after the person saw it: the old sig is refused.
    let out = r.cli(r.a.home.path(), &["edit", JOB, "--command", "echo other"]).await;
    assert!(out.status.success(), "{out:?}");
    let no = ask(&mut hub, json!({"cmd":"host_cron","id":r.a.id,"act":"approve","job":JOB,"rev":sig,"ui":"desktop","req":2})).await;
    assert!(no.to_string().contains("这条任务的命令刚改过，再看一眼"), "{no}");
    r.still_waits("a changed command").await;

    // What is there now, as the person sees it on the page: approved.
    let sig = r.job().await["sig"].as_str().unwrap().to_string();
    let yes = ask(&mut hub, json!({"cmd":"host_cron","id":r.a.id,"act":"approve","job":JOB,"rev":sig,"ui":"desktop","req":3})).await;
    assert_eq!((&yes["event"], &yes["id"], &yes["error"]), (&json!("host_cron"), &json!(r.a.id), &Value::Null), "{yes}");
    assert_eq!(r.job().await["approval"], "ok");
    assert_eq!(r.record().as_deref(), Some(sig.as_str()));
    let rec = r.approvals();
    assert_eq!(rec.len(), 1, "{rec:?}");
    let from = &rec[0]["from"];
    assert_eq!((&rec[0]["by"], &rec[0]["jobId"]), (&json!("owner"), &json!(JOB)), "{rec:?}");
    // Who: B's id and the name its hub gives as they say, and its key's fingerprint, which A checked.
    assert_eq!((&from["via"], &from["id"], &from["ui"]), (&json!("device"), &json!(r.b.id), &json!("desktop")), "{rec:?}");
    assert!(from["device"].as_str().is_some_and(|d| !d.is_empty()), "{rec:?}");
    let b_fp = r.b_ipc(json!({"cmd":"status"})).await["fp"].as_str().unwrap_or_default().to_string();
    let fp = from["fp"].as_str().unwrap_or_default();
    assert!(!fp.is_empty() && b_fp.starts_with(fp), "{fp} of {b_fp}");
    hub.finish().await;
}

/// A hub on a key of its own (a new data directory) that holds the shared key but never logged in with the device
/// password is not let in: its approval goes nowhere. (With the password it would be a device of the owner's: see the
/// SF-261213-08 report, the IPC's `connect`.)
#[tokio::test]
async fn a_new_key_that_never_logged_in_approves_nothing() {
    let r = Rig::start().await;
    let sig = r.job().await["sig"].as_str().unwrap().to_string();
    let key = ipc_once(&r.a.svc, r.a.home.path(), json!({"cmd":"show_key"})).await["key"].as_str().unwrap().to_string();
    let home = tempfile::tempdir().unwrap();
    let cfg = json!({"id": null, "name": "fake", "password": "x", "port": 0, "ipc_port": 0, "key": key});
    rapp_net::config::write_json(&home.path().join("service.json"), &cfg).unwrap();
    let hosts = json!([{"id": r.a.id, "name": "a", "lan": [a_addr(&r.a.svc).to_string()]}]);
    std::fs::write(home.path().join("hosts.json"), hosts.to_string()).unwrap();
    let mut hub = Hub::start(home.path(), r.b.bins.path());
    let no = ask(&mut hub, json!({"cmd":"host_cron","id":r.a.id,"act":"approve","job":JOB,"rev":sig,"ui":"phone","req":1})).await;
    assert_ne!(no["event"], "host_cron", "{no}");
    r.still_waits("a key A does not know").await;
    hub.finish().await;
}

/// Where a request says it came from is told only as one of three words: anything else is left out.
#[tokio::test]
async fn an_unknown_ui_is_not_recorded() {
    let r = Rig::start().await;
    let sig = r.job().await["sig"].as_str().unwrap().to_string();
    let mut hub = Hub::start(r.b.home.path(), r.b.bins.path());
    let yes = ask(&mut hub, json!({"cmd":"host_cron","id":r.a.id,"act":"approve","job":JOB,"rev":sig,"ui":"phone\n伪造","req":1})).await;
    assert_eq!(yes["event"], "host_cron", "{yes}");
    let rec = r.approvals();
    assert_eq!(rec.len(), 1, "{rec:?}");
    assert_eq!((&rec[0]["from"]["via"], &rec[0]["from"]["ui"]), (&json!("device"), &Value::Null), "{rec:?}");
    hub.finish().await;
}
