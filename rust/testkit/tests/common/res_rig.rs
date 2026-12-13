//! The rigs of the session-files tests (`res.rs`, `res_link.rs`): a service with a data root and terminals, the hub of an
//! app with no service, and a device that answers everything with one reply.

use super::devices::fake_device_with;
use super::live_term::{bins_real, Win};
use super::*;
use rapp_net::line::write_json;
use rapp_wire::Key;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// A service with a data root and the real `rapp-term`, terminals allowed, and a scratch dir for the test's files.
pub struct Rig {
    pub svc: rapp_service::Service,
    pub root: PathBuf,
    /// `<root>/local`.
    pub home: PathBuf,
    pub id: String,
    pub files: PathBuf,
    pub _dirs: [tempfile::TempDir; 3],
}

impl Rig {
    pub async fn start() -> Rig {
        Rig::start_on(bins_real()).await
    }

    /// With the programs in `bins` (`bins()`: the fake `rapp-term`, whose one session is `term:pty:work`).
    pub async fn start_on(bins: tempfile::TempDir) -> Rig {
        Rig::start_with(bins, json!({})).await
    }

    /// With `more` in its `service.json`: `key`, to trust and be trusted by the devices holding it, and `relay`.
    pub async fn start_with(bins: tempfile::TempDir, more: Value) -> Rig {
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

    pub async fn serve(root: &Path, bins: &Path) -> rapp_service::Service {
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
            applock: None,
        })
        .await
        .unwrap()
    }

    /// Stops the service, does `between`, and starts it again on the same data, as an update does. The sessions live on.
    pub async fn restart(&mut self, between: impl FnOnce(&Rig)) {
        self.svc.stop();
        between(self);
        self.svc = Rig::serve(&self.root, self._dirs[1].path()).await;
    }

    /// The file its lists are kept in, as text; empty when there is none.
    pub fn kept(&self) -> String {
        std::fs::read_to_string(self.home.join("res-lists.json")).unwrap_or_default()
    }

    pub async fn ipc(&self, cmd: Value) -> Value {
        ipc_once(&self.svc, &self.home, cmd).await
    }

    /// A new session named `name`, and its id once it is listed (one that is not in `old`).
    pub async fn term(&self, name: &str, old: &[&str]) -> (Win, String) {
        let win = Win::start(&self.home.join("term"), &self.files, name);
        (win, self.term_id(name, old).await)
    }

    pub async fn term_id(&self, name: &str, old: &[&str]) -> String {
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
    pub async fn knows(&self, a: &Rig, key: &Key, lan: &[String]) {
        devices::knows(&self.home, &a.svc, &a.id, key, lan).await;
    }

    /// Its `hosts.json` has the one device `id`, named `mini`, at `lan`.
    pub fn lists(&self, id: &str, lan: &[String]) {
        devices::lists(&self.home, id, lan);
    }

    pub fn file(&self, name: &str, text: &str) -> String {
        let p = self.files.join(name);
        std::fs::write(&p, text).unwrap();
        p.to_str().unwrap().to_string()
    }

    /// Every line of the trace so far.
    pub fn trace(&self) -> Vec<Value> {
        trace_of(&self.root, &self.id)
    }

    /// No name of a handed-over file is in the running log.
    pub fn log_has_no(&self, word: &str) {
        let log = std::fs::read_to_string(self.home.join("logs/service.log")).unwrap_or_default();
        assert!(!log.contains(word), "{log}");
    }
}

impl Rig {
    /// A file of its scratch dir with `bytes`, handed over by `term`: its path and address.
    pub async fn hand(&self, term: &str, name: &str, bytes: &[u8]) -> (PathBuf, String) {
        let p = self.files.join(name);
        std::fs::write(&p, bytes).unwrap();
        let r = self.ipc(json!({"cmd":"res_add","term":term,"paths":[p]})).await;
        (p, r["added"][0]["addr"].as_str().unwrap_or_else(|| panic!("{r}")).to_string())
    }
}

/// Every line of the trace of device `id` in the data root `root`.
pub fn trace_of(root: &Path, id: &str) -> Vec<Value> {
    let Ok(days) = std::fs::read_dir(root.join("devices").join(id).join("res-log")) else { return vec![] };
    let text: String = days.map(|d| std::fs::read_to_string(d.unwrap().path()).unwrap()).collect();
    text.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

/// A device `123456789` on 127.0.0.1 that lets everyone with `key` in, answers `ping`, and everything else with `reply`.
pub fn fake_device(key: &Key, reply: Value) -> (String, quinn::Endpoint) {
    fake_device_with(key, move |_, mut s, _| {
        let reply = reply.clone();
        Box::pin(async move {
            let _ = write_json(&mut s, &reply).await;
            let _ = s.shutdown().await;
        })
    })
}

/// The session of the fake `rapp-term`.
pub const WORK: &str = "term:pty:work";

/// A, and C, which knows it as `mini` on the LAN; both with the fake `rapp-term`.
pub async fn pair() -> (Rig, Rig) {
    let key = Key::new_local();
    let a = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    let c = Rig::start_with(bins(), json!({"key": key.to_string()})).await;
    c.knows(&a, &key, &[a_addr(&a.svc).to_string()]).await;
    (a, c)
}

/// A phone or tablet: the data root of an app, and the hub in it. Events are read by their `req`, so more may be asked at
/// once.
pub struct Phone {
    pub hub: Hub,
    pub root: PathBuf,
    pub reqs: u64,
    pub _dirs: [tempfile::TempDir; 2],
}

/// The id of a `Phone`.
pub const PHONE: &str = "345678912";

impl Phone {
    /// That holds `key` and knows the device `id` at `lan`.
    pub fn start(key: &Key, id: &str, lan: &str) -> Phone {
        Phone::start_with(key, id, lan, Hub::start_owning)
    }

    pub fn start_with(key: &Key, id: &str, lan: &str, hub: impl FnOnce(&Path, &Path) -> Hub) -> Phone {
        let (data, bins) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let root = data.path().to_path_buf();
        let home = Phone::home(&root, key, id, lan);
        Phone { hub: hub(&home, bins.path()), root, reqs: 0, _dirs: [data, bins] }
    }

    /// The private directory of the data root `root`, made for such a device.
    pub fn home(root: &Path, key: &Key, id: &str, lan: &str) -> PathBuf {
        let home = rapp_net::config::local(root);
        rapp_net::config::write_json(&home.join("service.json"), &json!({"id": PHONE, "key": key.to_string()})).unwrap();
        std::fs::write(home.join("hosts.json"), json!([{"id": id, "name": "mini", "lan": [lan]}]).to_string()).unwrap();
        home
    }

    /// That has logged in to `a`.
    pub async fn of(a: &Rig, key: &Key) -> Phone {
        let mut p = Phone::start(key, &a.id, &a_addr(&a.svc).to_string());
        let r = p.call(json!({"cmd":"login_host","id":a.id,"password":PASSWORD})).await;
        assert_eq!(r["event"], "logged_in", "{r}");
        p
    }

    pub async fn send(&mut self, mut cmd: Value) -> u64 {
        self.reqs += 1;
        cmd["req"] = json!(self.reqs);
        self.hub.send(cmd).await;
        self.reqs
    }

    /// The answer to `req`, without that. What came before it is dropped.
    pub async fn answer(&mut self, req: u64) -> Value {
        loop {
            let mut v = self.hub.next().await;
            if v["req"] == req {
                v.as_object_mut().unwrap().remove("req");
                return v;
            }
        }
    }

    pub async fn call(&mut self, cmd: Value) -> Value {
        let req = self.send(cmd).await;
        self.answer(req).await
    }

    pub async fn get(&mut self, id: &str, addr: &str) -> Value {
        self.call(json!({"cmd":"res_get","id":id,"addr":addr})).await
    }

    pub fn copy(&self, id: &str, path: &Path) -> PathBuf {
        self.root.join("files/from").join(id).join(path.strip_prefix("/").unwrap())
    }

    pub fn trace(&self) -> Vec<Value> {
        trace_of(&self.root, PHONE)
    }

    pub fn log_has_no(&self, word: &str) {
        let log = std::fs::read_to_string(self.root.join("local/logs/hub.log")).unwrap();
        assert!(!log.contains(word), "{log}");
    }
}

/// The error event of the hub.
pub fn failed(why: &str) -> Value {
    json!({"event":"error","error":why})
}
