//! `rapp tv now [--fetch]` (rapp-tv spec §7.2): what the TV shows now and where it plays from on this device. A web address
//! of a device's port is reached on this computer through the share table (`shares` with `to`, V1); a file handed over on
//! another device is got here, its preview first (resources spec §18, as the hub's `res_preview`), in the background: a
//! window that asks again later has it. Nothing is changed, nothing goes in the audit record (R7.7).

use super::tv;
use crate::state::State;
use rapp_conn::res::fetch::{fetch, Giver, Want};
use rapp_conn::res::preview::{fetch_preview, kind_of, NO_PREVIEW};
use rapp_conn::res::store;
use rapp_conn::Pipe;
use rapp_net::line::ok;
use rapp_net::msg::Op;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::watch;

/// How long `--fetch` waits for a file before it says `fetching` (R7.5); the getting goes on.
pub const FETCH_WAIT: Duration = Duration::from_secs(60);
/// The largest original got when there is no preview (R7.5).
pub const ORIGINAL_MAX: u64 = 300 << 20;

/// How a getting ended, or that it has not.
#[derive(Clone, Debug, PartialEq)]
pub enum Fetched {
    Got(PathBuf),
    Busy,
    Failed(&'static str),
}

/// What `play_of` asks of this device.
pub trait Here: Sync {
    fn own(&self) -> String;
    /// The share table of `device` as reached from here (`shares` with `to`): its rows, or the error.
    fn shares_of(&self, device: &str) -> impl Future<Output = Result<Vec<Value>, String>> + Send;
    fn exists(&self, path: &Path) -> bool;
    /// A copy here of the file `path` of `device`, or of its preview.
    fn copy_of(&self, device: &str, path: &str) -> Option<PathBuf>;
    /// Gets the file at `addr` (of `size` bytes), waiting up to `FETCH_WAIT`.
    fn fetch(&self, addr: &str, size: u64) -> impl Future<Output = Fetched> + Send;
}

/// Why another device's share table could not be had, as `why`.
fn far_why(e: &str) -> &'static str {
    match e {
        "offline" | "unsure" | "no reply" | "timeout" => "offline",
        e if e.starts_with("relay unreachable") => "offline",
        _ => "not shared",
    }
}

fn path_of(src: &Value) -> String {
    match src["path"].as_str().unwrap_or("/") {
        p if p.starts_with('/') => p.to_string(),
        p => format!("/{p}"),
    }
}

/// Where `src` plays here (R7.3–R7.5): `play` and, when it is none, `why`.
pub async fn play_of(src: &Value, fetch: bool, here: &impl Here) -> (Value, Value) {
    let none = |why: &str| (Value::Null, json!(why));
    match src["kind"].as_str() {
        Some("web") => {
            let as_ = src["as"].clone();
            if let Some(url) = src["url"].as_str() {
                return (json!({"as": as_, "url": url}), Value::Null);
            }
            let (Some(device), Some(port)) = (src["device"].as_str(), src["port"].as_u64()) else { return none("unsupported") };
            let proto = if src["proto"] == "https" { "https" } else { "http" };
            let at = |p: u64| (json!({"as": as_, "url": format!("{proto}://127.0.0.1:{p}{}", path_of(src))}), Value::Null);
            if device == here.own() {
                return at(port);
            }
            match here.shares_of(device).await {
                Err(e) => none(far_why(&e)),
                Ok(rows) => match rows.iter().find(|r| r["port"].as_u64() == Some(port) && r["mine"] != false).and_then(|r| r["local"].as_u64()) {
                    Some(local) => at(local),
                    None => none("not shared"),
                },
            }
        }
        Some(kind @ ("image" | "video")) => {
            let Some(addr) = src["addr"].as_str() else { return none("unsupported") };
            let Some((device, _, path)) = rapp_net::res_addr::parse(addr) else { return none("unsupported") };
            let file = |p: &Path| (json!({"as": kind, "file": p.to_string_lossy()}), Value::Null);
            if device == here.own() {
                let p = PathBuf::from(&path);
                return if here.exists(&p) { file(&p) } else { none("gone") };
            }
            if let Some(p) = here.copy_of(&device, &path) {
                return file(&p);
            }
            if !fetch {
                return none("not fetched");
            }
            match here.fetch(addr, src["size"].as_u64().unwrap_or(0)).await {
                Fetched::Got(p) => file(&p),
                Fetched::Busy => none("fetching"),
                Fetched::Failed(why) => none(why),
            }
        }
        _ => none("unsupported"),
    }
}

/// The answer of `now` for the document `doc` (§7.2).
pub async fn answer(doc: &Value, now_ms: u64, fetch: bool, here: &impl Here, names: &(dyn Fn(&str) -> Option<String> + Sync)) -> Value {
    let seq = doc["seq"].clone();
    let Some(n) = tv::current(doc, now_ms) else {
        return ok(json!({"seq": seq, "on": false, "channel": null, "title": null, "kind": null, "by": null, "at": null, "until": null, "play": null, "why": null}));
    };
    let device = n["by"]["device"].as_str().unwrap_or_default();
    let by = json!({"device": device, "name": names(device).unwrap_or_else(|| device.to_string()), "owner": n["by"]["owner"] == true});
    let (play, why) = play_of(&n["src"], fetch, here).await;
    ok(json!({"seq": seq, "on": true, "channel": n["channel"], "title": n["title"], "kind": n["src"]["kind"], "by": by,
        "at": n["at"], "until": n["until"], "play": play, "why": why}))
}

/// IPC `tv_now`: without a center service the meeting (R3.9); when it does not answer, what was read last.
pub async fn now(state: &Arc<State>, cmd: &Value) -> Value {
    let doc = match super::tv_ipc::read(state).await {
        Ok(d) => d,
        Err(_) => state.chat_board.tv.last().and_then(|g| g.1).unwrap_or_else(|| tv::doc_of(Value::Null)),
    };
    let names = super::tv_ipc::names(state).await;
    answer(&doc, rapp_net::audit::now_ms(), cmd["fetch"] == true, &OnState(state.clone()), &names).await
}

struct OnState(Arc<State>);

impl Here for OnState {
    fn own(&self) -> String {
        crate::sink::own_id(&self.0).unwrap_or_default()
    }

    async fn shares_of(&self, device: &str) -> Result<Vec<Value>, String> {
        let r = crate::share_cmds::shares(&self.0, &json!({"cmd": "shares", "to": device})).await;
        match r["ok"] == true {
            true => Ok(r["shares"].as_array().cloned().unwrap_or_default()),
            false => Err(r["error"].as_str().unwrap_or("failed").to_string()),
        }
    }

    fn exists(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn copy_of(&self, device: &str, path: &str) -> Option<PathBuf> {
        let data = self.0.own_name.data_root()?;
        let original = store::local_path(data, device, path).ok().filter(|p| p.is_file());
        let preview = || kind_of(path).and_then(|k| store::preview_path(data, device, path, k).ok()).filter(|p| p.is_file());
        original.or_else(preview)
    }

    async fn fetch(&self, addr: &str, size: u64) -> Fetched {
        let state = self.0.clone();
        let (addr2, wait) = (addr.to_string(), FETCH_WAIT);
        joined(addr, move || async move { get(&state, &addr2, size).await }, wait).await
    }
}

type Job = watch::Receiver<Option<Result<PathBuf, &'static str>>>;

/// The gettings under way (and just ended), by address: two windows asking for one file get it once.
static JOBS: LazyLock<Mutex<HashMap<String, Job>>> = LazyLock::new(Default::default);

/// The getting of `addr`, begun with `start` unless one is under way or has got it; waited for up to `wait`. One that
/// failed is begun again.
pub async fn joined<F>(addr: &str, start: impl FnOnce() -> F, wait: Duration) -> Fetched
where
    F: Future<Output = Result<PathBuf, &'static str>> + Send + 'static,
{
    let mut rx = {
        let mut jobs = JOBS.lock().unwrap_or_else(|e| e.into_inner());
        let reuse = jobs.get(addr).filter(|rx| !matches!(&*rx.borrow(), Some(Err(_)))).cloned();
        match reuse {
            Some(rx) => rx,
            None => {
                let (tx, rx) = watch::channel(None);
                let work = start();
                tokio::spawn(async move {
                    let r = work.await;
                    tx.send_replace(Some(r));
                });
                jobs.insert(addr.to_string(), rx.clone());
                rx
            }
        }
    };
    let done = tokio::time::timeout(wait, rx.wait_for(Option::is_some)).await;
    match done {
        Ok(Ok(r)) => match r.clone() {
            Some(Ok(p)) => Fetched::Got(p),
            Some(Err(why)) => Fetched::Failed(why),
            None => Fetched::Busy,
        },
        // The work was dropped (the runtime stopping).
        Ok(Err(_)) => Fetched::Failed("gone"),
        Err(_) => Fetched::Busy,
    }
}

/// The device of a file, for a getting nobody waits on: it is never unwanted.
struct Far {
    state: Arc<State>,
    device: String,
}

impl Giver for Far {
    async fn ask(&self, op: &Op) -> Result<(Pipe, Value), String> {
        crate::res::fetch::ask(&self.state, &self.device, op, &crate::ipc::Asker::never()).await
    }

    fn moves(&self) {
        self.state.activity.touch();
    }

    async fn unwanted(&self) {
        std::future::pending().await
    }
}

/// What a getting's error is as `why`.
fn got_why(e: &str) -> &'static str {
    match e {
        "offline" | "unsure" | "no reply" => "offline",
        e if e.starts_with("relay unreachable") => "offline",
        _ => "gone",
    }
}

/// Gets the file at `addr`: its preview, else the original when it is at most `ORIGINAL_MAX`.
async fn get(state: &Arc<State>, addr: &str, size: u64) -> Result<PathBuf, &'static str> {
    let data = state.own_name.data_root().ok_or("gone")?.to_path_buf();
    let (device, term, path) = rapp_net::res_addr::parse(addr).ok_or("gone")?;
    let term = rapp_term::key::stored_id(&term);
    let far = Far { state: state.clone(), device: device.clone() };
    let mut moved = 0;
    let want = Want { term: &term, path: &path, ui: false, ask_over: None, preview: false };
    if kind_of(&path).is_some() {
        let r = fetch_preview(&data, &device, &far, &Want { preview: true, ..want }, |_, _| {}, &mut moved).await;
        if r["ok"] == true && r["original"] != true {
            return r["path"].as_str().map(PathBuf::from).ok_or("gone");
        }
        if r["ok"] != true && r["error"] != NO_PREVIEW {
            return Err(got_why(r["error"].as_str().unwrap_or("")));
        }
    }
    if size > ORIGINAL_MAX {
        return Err("too big");
    }
    let dest = store::local_path(&data, &device, &path).map_err(|_| "gone")?;
    let r = fetch(&data, &dest, &far, &want, &mut moved).await;
    match r["ok"] == true {
        true => Ok(r["path"].as_str().map(PathBuf::from).unwrap_or(dest)),
        false => Err(got_why(r["error"].as_str().unwrap_or(""))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[derive(Default)]
    struct Fake {
        shares: HashMap<String, Result<Vec<Value>, String>>,
        files: Vec<PathBuf>,
        copies: HashMap<(String, String), PathBuf>,
        fetched: Option<Fetched>,
        asked: AtomicU32,
    }

    impl Here for Fake {
        fn own(&self) -> String {
            "111111111".into()
        }

        async fn shares_of(&self, device: &str) -> Result<Vec<Value>, String> {
            self.shares.get(device).cloned().unwrap_or_else(|| Err("unknown name".into()))
        }

        fn exists(&self, path: &Path) -> bool {
            self.files.iter().any(|f| f == path)
        }

        fn copy_of(&self, device: &str, path: &str) -> Option<PathBuf> {
            self.copies.get(&(device.to_string(), path.to_string())).cloned()
        }

        async fn fetch(&self, _: &str, _: u64) -> Fetched {
            self.asked.fetch_add(1, Ordering::Relaxed);
            self.fetched.clone().expect("not asked to fetch")
        }
    }

    fn port_src(device: &str, port: u16, path: &str) -> Value {
        json!({"kind": "web", "as": "video", "device": device, "port": port, "proto": "http", "path": path})
    }

    fn file_src(device: &str, path: &str) -> Value {
        json!({"kind": "image", "addr": rapp_net::res_addr::format(device, "term:pty:1796734500T0A", path), "name": "a.png", "size": 5})
    }

    #[tokio::test]
    async fn a_local_port() {
        let (play, why) = play_of(&port_src("111111111", 8080, "/cam/i.m3u8?k=s"), false, &Fake::default()).await;
        assert_eq!((play, why), (json!({"as": "video", "url": "http://127.0.0.1:8080/cam/i.m3u8?k=s"}), Value::Null));
    }

    #[tokio::test]
    async fn another_devices_port() {
        let mut f = Fake::default();
        f.shares.insert("222222222".into(), Ok(vec![json!({"port": 8080, "local": 28123, "mine": true}), json!({"port": 9000, "local": 28124, "mine": false})]));
        f.shares.insert("333333333".into(), Err("offline".into()));
        let (play, _) = play_of(&port_src("222222222", 8080, "/cam?k=1"), false, &f).await;
        assert_eq!(play["url"], "http://127.0.0.1:28123/cam?k=1");
        assert_eq!(play_of(&port_src("222222222", 7000, "/"), false, &f).await, (Value::Null, json!("not shared")));
        assert_eq!(play_of(&port_src("222222222", 9000, "/"), false, &f).await, (Value::Null, json!("not shared")), "not for this device");
        assert_eq!(play_of(&port_src("333333333", 8080, "/"), false, &f).await, (Value::Null, json!("offline")));
        assert_eq!(play_of(&port_src("444444444", 8080, "/"), false, &f).await, (Value::Null, json!("not shared")));
    }

    #[tokio::test]
    async fn https_as_it_is() {
        let src = json!({"kind": "web", "as": "page", "url": "https://a.b/live?token=x"});
        assert_eq!(play_of(&src, false, &Fake::default()).await, (json!({"as": "page", "url": "https://a.b/live?token=x"}), Value::Null));
    }

    #[tokio::test]
    async fn a_local_file_here_or_gone() {
        let f = Fake { files: vec![PathBuf::from("/w/a.png")], ..Default::default() };
        assert_eq!(play_of(&file_src("111111111", "/w/a.png"), false, &f).await, (json!({"as": "image", "file": "/w/a.png"}), Value::Null));
        assert_eq!(play_of(&file_src("111111111", "/w/b.png"), true, &f).await, (Value::Null, json!("gone")));
    }

    #[tokio::test]
    async fn another_devices_file() {
        let mut f = Fake::default();
        f.copies.insert(("222222222".into(), "/w/a.png".into()), PathBuf::from("/data/files/from/222222222/w/a.png"));
        let (play, _) = play_of(&file_src("222222222", "/w/a.png"), false, &f).await;
        assert_eq!(play["file"], "/data/files/from/222222222/w/a.png", "a copy here: no asking");
        assert_eq!(play_of(&file_src("222222222", "/w/b.png"), false, &f).await, (Value::Null, json!("not fetched")));
        assert_eq!(f.asked.load(Ordering::Relaxed), 0);
        for (got, want) in [
            (Fetched::Got(PathBuf::from("/p/b.png.jpg")), (json!({"as": "image", "file": "/p/b.png.jpg"}), Value::Null)),
            (Fetched::Busy, (Value::Null, json!("fetching"))),
            (Fetched::Failed("too big"), (Value::Null, json!("too big"))),
            (Fetched::Failed("offline"), (Value::Null, json!("offline"))),
        ] {
            let f = Fake { fetched: Some(got), ..Default::default() };
            assert_eq!(play_of(&file_src("222222222", "/w/b.png"), true, &f).await, want);
        }
    }

    #[tokio::test]
    async fn unknown_kind_is_unsupported() {
        assert_eq!(play_of(&json!({"kind": "window", "id": 3}), true, &Fake::default()).await, (Value::Null, json!("unsupported")));
    }

    #[tokio::test]
    async fn meeting_has_no_play() {
        let r = answer(&tv::doc_of(json!({"seq": 4})), 0, true, &Fake::default(), &|_| None).await;
        assert_eq!(r, json!({"ok": true, "seq": 4, "on": false, "channel": null, "title": null, "kind": null, "by": null, "at": null, "until": null, "play": null, "why": null}));
    }

    #[tokio::test]
    async fn the_answer_has_the_spec_shape() {
        let entry = json!({"channel": "鱼缸", "title": "鱼缸", "src": port_src("111111111", 53211, "/cam"), "by": {"device": "111111111", "term": null, "owner": false}, "at": 5, "until": null});
        let doc = tv::show(tv::doc_of(Value::Null), entry);
        let r = answer(&doc, 6, false, &Fake::default(), &|_| Some("小庇".into())).await;
        assert_eq!(
            r,
            json!({"ok": true, "seq": 1, "on": true, "channel": "鱼缸", "title": "鱼缸", "kind": "web",
                "by": {"device": "111111111", "name": "小庇", "owner": false}, "at": 5, "until": null,
                "play": {"as": "video", "url": "http://127.0.0.1:53211/cam"}, "why": null})
        );
    }

    #[tokio::test]
    async fn one_fetch_per_address() {
        let n = Arc::new(AtomicU32::new(0));
        let (gate_tx, gate) = watch::channel(false);
        let start = |n: Arc<AtomicU32>, mut gate: watch::Receiver<bool>| {
            move || async move {
                n.fetch_add(1, Ordering::Relaxed);
                let _ = gate.wait_for(|g| *g).await;
                Ok(PathBuf::from("/p/x"))
            }
        };
        let a = joined("rapp://1/t/one", start(n.clone(), gate.clone()), Duration::from_millis(50)).await;
        let b = joined("rapp://1/t/one", start(n.clone(), gate.clone()), Duration::from_millis(50)).await;
        assert_eq!((a, b), (Fetched::Busy, Fetched::Busy));
        gate_tx.send_replace(true);
        let c = joined("rapp://1/t/one", start(n.clone(), gate.clone()), Duration::from_secs(5)).await;
        assert_eq!(c, Fetched::Got(PathBuf::from("/p/x")));
        assert_eq!(n.load(Ordering::Relaxed), 1, "got once");
        // One that failed is begun again.
        let fail = || async { Err("offline") };
        assert_eq!(joined("rapp://1/t/two", fail, Duration::from_secs(5)).await, Fetched::Failed("offline"));
        let again = || async { Ok(PathBuf::from("/p/two")) };
        assert_eq!(joined("rapp://1/t/two", again, Duration::from_secs(5)).await, Fetched::Got(PathBuf::from("/p/two")));
    }
}
