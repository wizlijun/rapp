//! This device's own name: the one running copy every user of it reads, IPC `set_name`, and
//! keeping it in the center service (device-name spec §6.1, §6.3).
//!
//! The name in `service.json` is the truth; `Name` is the copy the outbox and the data
//! directory's commits read, `Outbound` keeps one for the hellos. While a center service is
//! chosen (`sink::Sinks::dest`, the outbox's way), this device writes its name there: when the
//! service is reached (a new one, and each time the outbox connects again), every `EVERY`, and
//! right after `set_name`. A center without `devices` answers 404: skipped, without a word.

#[cfg(feature = "full")]
use crate::outbox::{backoff, Dial, DialErr, StateDial};
use crate::state::State;
use rapp_net::line::{err, ok};
use rapp_net::log::{Log, Lvl};
use rapp_net::name::clean_device_name;
use serde_json::{json, Value};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

/// How often the name is written again while nothing else calls for it: often enough that a
/// device in use never expires in the center (90 days), rarely enough to cost nothing.
pub const EVERY: Duration = Duration::from_secs(24 * 3600);
/// A dial, a health check and the PUT, all of them, within this.
const WAIT: Duration = Duration::from_secs(30);

/// The running name, shared: every clone sees a `set`.
#[derive(Clone, Debug, Default)]
pub struct Name(Arc<Mutex<String>>);

impl Name {
    pub fn get(&self) -> String {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn set(&self, name: &str) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = name.to_string();
    }
}

impl From<&str> for Name {
    fn from(s: &str) -> Name {
        Name(Arc::new(Mutex::new(s.to_string())))
    }
}

/// On `State`: the running name, where `device.json` goes, and the wake of the writer.
pub struct OwnName {
    pub name: Name,
    /// The data directory's root; None: no `device.json` (the testkit, prelogin).
    data_root: Option<PathBuf>,
    /// Woken by `set_name`: write the name to the center now.
    wake: Notify,
}

impl OwnName {
    pub fn new(name: &str, data_root: Option<PathBuf>) -> OwnName {
        OwnName { name: Name::from(name), data_root, wake: Notify::new() }
    }

    /// The data directory's root; None: there is none (the testkit, prelogin).
    pub fn data_root(&self) -> Option<&Path> {
        self.data_root.as_deref()
    }
}

/// IPC `set_name`: the same rule as the center's (`clean_device_name`); a name that does not
/// pass is `bad name` and nothing changes. Saves `service.json`, then every running copy takes
/// it, `devices/<id>/device.json` is rewritten and the center told. The log has the id only.
pub fn set(state: &State, cmd: &Value) -> Value {
    let Some(name) = cmd["name"].as_str().and_then(clean_device_name) else { return err("bad name") };
    let id = {
        let mut cfg = state.cfg.lock().unwrap();
        if cfg.name != name {
            let old = std::mem::replace(&mut cfg.name, name.clone());
            if let Err(e) = cfg.save(&state.home) {
                cfg.name = old;
                return err(&format!("save config: {e:#}"));
            }
        }
        // Under the same lock, so two renames at once leave every copy with the same name.
        state.own_name.name.set(&name);
        state.outbound.set_name(&name);
        cfg.id.clone()
    };
    if let (Some(root), Some(id)) = (&state.own_name.data_root, id.as_deref()) {
        if let Err(e) = crate::data::write_device_json(root, id, &name) {
            state.log.event(Lvl::Warn, "data_error", json!({"step": "device.json", "err": format!("{e:#}")}));
        }
    }
    state.own_name.wake.notify_one();
    // The outbox's run for the chosen service starts again, so what it sends from now on carries the new name.
    #[cfg(feature = "full")]
    state.outbox.renamed();
    state.log.event(Lvl::Info, "name_set", json!({"id": id}));
    state.notify();
    ok(json!({}))
}

/// Milliseconds since the Unix epoch: the `at` of a PUT.
fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// `PUT /devices/v1/name/<id>` `{"name","at"}` on a fresh connection to the service `dial`
/// reaches: the status of any 2xx or 4xx (404: a center without `devices`); a failure to reach
/// it, a service that is not the center, a 5xx or a timeout is an `Err`.
#[cfg(feature = "full")]
pub async fn put<D: Dial>(dial: &D, id: &str, name: &str, at: u64) -> Result<u16, &'static str> {
    let go = async {
        let io = dial.dial().await.map_err(|e| match e {
            DialErr::Gone => "gone",
            DialErr::Down(why) => why,
        })?;
        let mut conn = crate::outbox::send::connect(io).await?;
        conn.put_json(&format!("/devices/v1/name/{id}"), &json!({"name": name, "at": at})).await
    };
    tokio::time::timeout(WAIT, go).await.unwrap_or(Err("timeout"))
}

/// Writes `me()` (id and name; None: no id, nothing to write) to the service `dial` reaches: at
/// once, then whenever `wake` fires and every `EVERY`. A failure is tried again after
/// `backoff`; it is logged once for a run of them. A refusal (a 4xx other than 404, e.g. a name
/// from an old `service.json` that does not pass the rule) is not tried again before `EVERY`;
/// it is a warning, once for a run of them. Never returns.
#[cfg(feature = "full")]
pub async fn keep<D, W>(dial: &D, me: impl Fn() -> Option<(String, String)>, wake: impl Fn() -> W, log: &Log)
where
    D: Dial,
    W: Future<Output = ()>,
{
    let mut fails = 0u32;
    let mut refused = false;
    loop {
        if let Some((id, name)) = me() {
            match put(dial, &id, &name, now_ms()).await {
                Ok(status) => {
                    fails = 0;
                    if (200..300).contains(&status) {
                        refused = false;
                        log.event(Lvl::Info, "own_name_put", json!({"id": id, "status": status}));
                    } else if status != 404 && !refused {
                        refused = true;
                        log.event(Lvl::Warn, "own_name_refused", json!({"id": id, "status": status}));
                    }
                }
                Err(why) => {
                    fails = fails.saturating_add(1);
                    if fails == 1 {
                        log.event(Lvl::Warn, "own_name_failed", json!({"id": id, "why": why}));
                    }
                }
            }
        }
        let next = if fails > 0 { backoff(fails) } else { EVERY };
        tokio::select! {
            () = tokio::time::sleep(next) => {}
            () = wake() => {}
        }
    }
}

/// Keeps this device's name in the chosen center service for as long as the service runs:
/// `keep` for each chosen one, started again when another is chosen; nothing while none is.
#[cfg(feature = "full")]
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut changes = state.sinks.subscribe();
        loop {
            changes.borrow_and_update();
            let own = crate::sink::own_id(&state);
            let Some(dest) = state.sinks.dest(own.as_deref()) else {
                if changes.changed().await.is_err() {
                    return;
                }
                continue;
            };
            let dial = StateDial { state: state.clone(), dest: dest.clone() };
            let me = || {
                let cfg = state.cfg.lock().unwrap();
                cfg.id.clone().map(|id| (id, cfg.name.clone()))
            };
            let wake = || async {
                tokio::select! {
                    () = state.own_name.wake.notified() => {}
                    () = state.outbox.connected.notified() => {}
                }
            };
            let moved = async {
                loop {
                    if changes.changed().await.is_err() {
                        return false;
                    }
                    if state.sinks.dest(crate::sink::own_id(&state).as_deref()).as_ref() != Some(&dest) {
                        return true;
                    }
                }
            };
            tokio::select! {
                () = keep(&dial, me, wake, &state.log) => {}
                moved = moved => if !moved { return },
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::send::fake::Fake;
    use std::collections::VecDeque;

    /// Dials the fake service, after failing as `script` says.
    struct FakeDial {
        fake: Arc<Fake>,
        script: Mutex<VecDeque<DialErr>>,
    }

    impl FakeDial {
        fn new(fake: &Arc<Fake>, script: impl IntoIterator<Item = DialErr>) -> FakeDial {
            FakeDial { fake: fake.clone(), script: Mutex::new(script.into_iter().collect()) }
        }
    }

    impl Dial for FakeDial {
        async fn dial(&self) -> Result<rapp_conn::Pipe, DialErr> {
            match self.script.lock().unwrap().pop_front() {
                Some(e) => Err(e),
                None => Ok(self.fake.pipe()),
            }
        }
    }

    fn log_text(dir: &std::path::Path, log: &Log) -> String {
        log.flush();
        std::fs::read_to_string(dir.join("service.log")).unwrap_or_default()
    }

    #[tokio::test]
    async fn the_name_goes_under_its_id_and_an_old_center_is_no_error() {
        let fake = Fake::new("rapp-state");
        let dial = FakeDial::new(&fake, []);
        assert_eq!(put(&dial, "123456789", "书房", 1_700_000_000_000).await, Ok(204));
        fake.rules.lock().unwrap().put_status = 404;
        assert_eq!(put(&dial, "123456789", "书房", 1).await, Ok(404));
        let puts = fake.puts.lock().unwrap().clone();
        assert_eq!(puts.len(), 2);
        assert_eq!(puts[0].path, "/devices/v1/name/123456789");
        assert_eq!(puts[0].body, json!({"name": "书房", "at": 1_700_000_000_000u64}));
        assert_eq!(puts[0].content_type, "application/json");
        let other = Fake::new("other");
        assert!(put(&FakeDial::new(&other, []), "123456789", "书房", 1).await.is_err(), "not a center service");
        assert!(other.puts.lock().unwrap().is_empty());
    }

    #[tokio::test(start_paused = true)]
    async fn it_puts_at_once_on_a_wake_and_every_day() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::file(dir.path(), "service.log");
        let fake = Fake::new("rapp-state");
        let dial = FakeDial::new(&fake, []);
        let name = Name::from("书房");
        let wake = Notify::new();
        let me = || Some(("123456789".to_string(), name.get()));
        let drive = async {
            fake.until_puts(1).await;
            name.set("客厅");
            wake.notify_one();
            fake.until_puts(2).await;
            let t = tokio::time::Instant::now();
            fake.until_puts(3).await;
            assert!(t.elapsed() >= EVERY, "{:?}", t.elapsed());
        };
        tokio::select! {
            () = keep(&dial, me, || wake.notified(), &log) => unreachable!("it keeps going"),
            () = drive => {}
        }
        let names: Vec<Value> = fake.puts.lock().unwrap().iter().map(|p| p.body["name"].clone()).collect();
        assert_eq!(names, [json!("书房"), json!("客厅"), json!("客厅")]);
        let text = log_text(dir.path(), &log);
        assert!(text.contains("own_name_put"), "{text}");
        assert!(text.contains("\"id\":\"123456789\"") && text.contains("\"status\":204"), "{text}");
        assert!(!text.contains("书房") && !text.contains("客厅"), "{text}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_failure_is_tried_again_and_a_404_is_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::file(dir.path(), "service.log");
        let fake = Fake::new("rapp-state");
        fake.rules.lock().unwrap().put_status = 404;
        let dial = FakeDial::new(&fake, [DialErr::Down("offline"), DialErr::Down("offline")]);
        let wake = Notify::new();
        let me = || Some(("123456789".to_string(), "书房".to_string()));
        tokio::select! {
            () = keep(&dial, me, || wake.notified(), &log) => unreachable!("it keeps going"),
            () = tokio::time::sleep(Duration::from_secs(3600)) => {}
        }
        assert_eq!(fake.puts.lock().unwrap().len(), 1, "tried again until it got through, then not again");
        let text = log_text(dir.path(), &log);
        assert_eq!(text.matches("own_name_failed").count(), 1, "once for a run of failures: {text}");
        assert!(!text.contains("own_name_put"), "an old center is quiet: {text}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_refused_name_is_a_warning_once_for_a_run_of_them() {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::file(dir.path(), "service.log");
        let fake = Fake::new("rapp-state");
        fake.rules.lock().unwrap().put_status = 400;
        let dial = FakeDial::new(&fake, []);
        let wake = Notify::new();
        let me = || Some(("123456789".to_string(), "书房".to_string()));
        let drive = async {
            fake.until_puts(1).await;
            wake.notify_one();
            fake.until_puts(2).await;
            fake.until_puts(3).await; // the next day: refused again, still the same run
        };
        tokio::select! {
            () = keep(&dial, me, || wake.notified(), &log) => unreachable!("it keeps going"),
            () = drive => {}
        }
        let text = log_text(dir.path(), &log);
        let lines: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        let refused: Vec<&Value> = lines.iter().filter(|v| v["ev"] == "own_name_refused").collect();
        assert_eq!(refused.len(), 1, "once for a run of them: {text}");
        assert_eq!(refused[0]["lvl"], "warn", "{text}");
        assert_eq!(refused[0]["id"], "123456789", "{text}");
        assert_eq!(refused[0]["status"], 400, "{text}");
        assert!(!text.contains("own_name_put"), "a refusal is not an info line: {text}");
        assert!(!text.contains("书房"), "{text}");
    }

    #[tokio::test(start_paused = true)]
    async fn without_an_id_nothing_is_sent() {
        let fake = Fake::new("rapp-state");
        let dial = FakeDial::new(&fake, []);
        let (wake, log) = (Notify::new(), Log::none());
        tokio::select! {
            () = keep(&dial, || None, || wake.notified(), &log) => unreachable!("it keeps going"),
            () = tokio::time::sleep(Duration::from_secs(3 * 86_400)) => {}
        }
        assert!(fake.puts.lock().unwrap().is_empty());
    }

    #[test]
    fn a_name_handle_is_shared() {
        let a = Name::from("书房");
        let b = a.clone();
        b.set("客厅");
        assert_eq!(a.get(), "客厅");
    }
}
