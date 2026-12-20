//! The registry against fake components: switching, settings, crashes, a stuck component and the backoff.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What the fake components run against: how many runs are alive, how many were started, how many `off` calls.
#[derive(Default)]
struct Env {
    live: AtomicUsize,
    starts: Mutex<Vec<tokio::time::Instant>>,
    offs: AtomicUsize,
    /// What each run was given: its settings, and whether the saved ones were bad.
    given: Mutex<Vec<(Value, bool)>>,
}

/// Counts itself alive while it exists (a run cut off drops it too).
struct Alive(Arc<Env>);
impl Alive {
    fn new(env: &Arc<Env>) -> Alive {
        env.live.fetch_add(1, Ordering::SeqCst);
        Alive(env.clone())
    }
}
impl Drop for Alive {
    fn drop(&mut self) {
        self.0.live.fetch_sub(1, Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Says running, waits to be stopped.
    Good,
    /// Panics at once, every run.
    Panics,
    /// Says running, never looks at the stop.
    Stuck,
}

struct Fake {
    spec: &'static Spec,
    kind: Kind,
    supported: bool,
}

static OFF_BY_DEFAULT: Spec = Spec {
    id: "fake",
    name: "假组件",
    desc: "测试用",
    default_on: false,
    run_as: RunAs::Service,
    config_version: 1,
};
static ON_BY_DEFAULT: Spec = Spec {
    id: "steady",
    name: "默认开",
    desc: "测试用",
    default_on: true,
    run_as: RunAs::Service,
    config_version: 0,
};

impl Component<Env> for Fake {
    fn spec(&self) -> &'static Spec {
        self.spec
    }
    fn supported(&self) -> bool {
        self.supported
    }
    fn check(&self, config: &Value) -> Result<(), String> {
        if self.spec.config_version == 0 {
            return if config.is_null() { Ok(()) } else { Err("none".into()) };
        }
        match config {
            Value::Null => Ok(()),
            Value::Object(m) if m.contains_key("gone") => Err("not there now".into()),
            Value::Object(m) if m.get("n").is_some_and(Value::is_u64) => Ok(()),
            _ => Err("n must be a number".into()),
        }
    }
    fn check_saved(&self, config: &Value) -> Result<(), String> {
        if config.get("gone").is_some() {
            return Ok(());
        }
        self.check(config)
    }
    fn run(&self, env: Arc<Env>, ctx: Ctx) -> Run {
        let kind = self.kind;
        Box::pin(async move {
            env.starts.lock().unwrap().push(tokio::time::Instant::now());
            env.given.lock().unwrap().push((ctx.config.clone(), ctx.bad_config()));
            let _alive = Alive::new(&env);
            match kind {
                Kind::Panics => panic!("boom"),
                Kind::Good => {
                    ctx.running();
                    ctx.detail(json!({"shown": 1}));
                    ctx.stopped().await;
                }
                Kind::Stuck => {
                    ctx.running();
                    std::future::pending::<()>().await;
                }
            }
            Ok(())
        })
    }
    fn off(&self, env: &Env) {
        env.offs.fetch_add(1, Ordering::SeqCst);
    }
}

fn timing() -> Timing {
    Timing {
        grace: Duration::from_millis(200),
        backoff: [Duration::from_secs(10), Duration::from_secs(60), Duration::from_secs(300)],
        steady: Duration::from_secs(300),
    }
}

fn registry(home: &Path, kind: Kind) -> (Components<Env>, Arc<Env>) {
    let list: Vec<Arc<dyn Component<Env>>> = vec![
        Arc::new(Fake { spec: &ON_BY_DEFAULT, kind: Kind::Good, supported: true }),
        Arc::new(Fake { spec: &OFF_BY_DEFAULT, kind, supported: true }),
    ];
    (Components::new(home, list, Log::none(), timing()), Arc::new(Env::default()))
}

fn item(c: &Components<Env>, id: &str) -> Value {
    c.list_json().as_array().unwrap().iter().find(|v| v["id"] == id).cloned().unwrap()
}

async fn until(what: &str, f: impl Fn() -> bool) {
    for _ in 0..200 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("never: {what}");
}

#[tokio::test]
async fn defaults_start_and_the_rest_stay_off() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    c.start_all(&env);
    until("steady running", || item(&c, "steady")["status"] == "running").await;
    let fake = item(&c, "fake");
    assert_eq!(fake["status"], "off");
    assert_eq!(fake["on"], false);
    assert_eq!(fake["default"], false);
    assert_eq!(env.live.load(Ordering::SeqCst), 1);
    assert!(c.is_on("steady") && !c.is_on("fake") && !c.is_on("nothing"));
}

#[tokio::test]
async fn the_file_turns_a_default_off() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(file::NAME), r#"{"version":1,"components":{"steady":{"on":false}}}"#).unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    c.start_all(&env);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(env.live.load(Ordering::SeqCst), 0);
    assert_eq!(item(&c, "steady")["status"], "off");
}

#[tokio::test]
async fn switching_on_and_off_starts_and_ends_the_task() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    let r = c.set(&env, "fake", Some(true), None, None, json!({"by":"local"})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["component"]["on"], true);
    until("running", || item(&c, "fake")["status"] == "running").await;
    until("its detail", || item(&c, "fake")["detail"] == json!({"shown": 1})).await;
    assert_eq!(env.live.load(Ordering::SeqCst), 1);
    let r = c.set(&env, "fake", Some(false), None, None, json!({})).await;
    assert_eq!(r["component"]["status"], "off");
    assert!(r["component"].get("detail").is_none(), "none while off");
    assert_eq!(env.live.load(Ordering::SeqCst), 0, "the run ended");
    assert_eq!(env.offs.load(Ordering::SeqCst), 1, "what it kept was dropped");
    let saved: Value = serde_json::from_str(&std::fs::read_to_string(d.path().join(file::NAME)).unwrap()).unwrap();
    assert_eq!(saved["components"]["fake"]["on"], false);
}

#[tokio::test]
async fn quick_switching_lands_on_the_last_and_never_runs_two() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    let c = Arc::new(c);
    let most = Arc::new(AtomicUsize::new(0));
    let watcher = {
        let (env, most) = (env.clone(), most.clone());
        tokio::spawn(async move {
            loop {
                most.fetch_max(env.live.load(Ordering::SeqCst), Ordering::SeqCst);
                tokio::task::yield_now().await;
            }
        })
    };
    let asks: Vec<_> = (0..20)
        .map(|i| {
            let (c, env) = (c.clone(), env.clone());
            tokio::spawn(async move { c.set(&env, "fake", Some(i % 2 == 0), None, None, json!({})).await })
        })
        .collect();
    for a in asks {
        assert_eq!(a.await.unwrap()["ok"], true);
    }
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    until("running", || item(&c, "fake")["status"] == "running").await;
    c.set(&env, "fake", Some(false), None, None, json!({})).await;
    watcher.abort();
    assert_eq!(env.live.load(Ordering::SeqCst), 0);
    assert!(most.load(Ordering::SeqCst) <= 1, "two runs at once");
    assert_eq!(item(&c, "fake")["status"], "off");
}

#[tokio::test]
async fn settings_need_the_rev_they_were_read_at() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    let r = c.set(&env, "fake", None, Some(json!({"n":1})), Some(0), json!({})).await;
    assert_eq!(r["component"]["rev"], 1, "{r}");
    assert_eq!(r["component"]["config"], json!({"n":1}));
    let r = c.set(&env, "fake", None, Some(json!({"n":2})), Some(0), json!({})).await;
    assert_eq!(r["ok"], false);
    assert_eq!(r["error"], "stale");
    assert_eq!(r["component"]["config"], json!({"n":1}), "the newest is sent back");
    let r = c.set(&env, "fake", None, Some(json!({"n":2})), None, json!({})).await;
    assert_eq!(r["error"], "stale", "no rev is stale too");
    let r = c.set(&env, "fake", None, Some(json!({"n":"x"})), Some(1), json!({})).await;
    assert!(r["error"].as_str().unwrap().starts_with("bad config"), "{r}");
    assert_eq!(item(&c, "fake")["rev"], 1);
    // A switch alone is not checked against the rev.
    let r = c.set(&env, "fake", Some(true), None, Some(99), json!({})).await;
    assert_eq!(r["ok"], true);
}

#[tokio::test]
async fn new_settings_restart_a_running_component() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    until("running", || item(&c, "fake")["status"] == "running").await;
    c.set(&env, "fake", None, Some(json!({"n":5})), Some(0), json!({})).await;
    until("running again", || item(&c, "fake")["status"] == "running").await;
    assert_eq!(env.starts.lock().unwrap().len(), 2);
    assert_eq!(env.live.load(Ordering::SeqCst), 1);
    assert_eq!(env.offs.load(Ordering::SeqCst), 0, "a restart keeps what it has");
}

#[tokio::test]
async fn bad_saved_settings_run_on_the_defaults() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(file::NAME), r#"{"components":{"fake":{"on":true,"config":{"n":"x"}}}}"#).unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    c.start_all(&env);
    until("degraded", || item(&c, "fake")["status"] == "degraded").await;
    assert_eq!(item(&c, "fake")["reason"], BAD_CONFIG);
}

#[tokio::test]
async fn item_carries_codes() {
    let d = tempfile::tempdir().unwrap();
    let (c, _env) = registry(d.path(), Kind::Good);
    let why = Why::coded("a", json!({"n": 1}), "甲").fixed("a_fix", json!({}), "改");
    c.reg.set_status("fake", None, Status::Degraded, Some(why.and(Why::coded("b", json!({}), "乙"))));
    let it = item(&c, "fake");
    assert_eq!((&it["reason"], &it["fix"]), (&json!("甲；乙"), &json!("改")));
    assert_eq!(it["reason_codes"], json!([{"code": "a", "args": {"n": 1}}, {"code": "b", "args": {}}]));
    assert_eq!(it["fix_codes"], json!([{"code": "a_fix", "args": {}}]));
    // Half of it has no code: the app shows the words as they are.
    c.reg.set_status("fake", None, Status::Degraded, Some(Why::coded("a", json!({}), "甲").and("乙".into())));
    assert!(item(&c, "fake").get("reason_codes").is_none());
}

#[tokio::test]
async fn item_carries_fix() {
    let d = tempfile::tempdir().unwrap();
    let (c, _env) = registry(d.path(), Kind::Good);
    c.reg.set_status("fake", None, Status::Degraded, Some(Why::with_fix("s", "f")));
    let it = item(&c, "fake");
    assert_eq!((it["reason"].as_str(), it["fix"].as_str()), (Some("s"), Some("f")));
    c.reg.set_status("fake", None, Status::Degraded, Some("s".into()));
    assert!(item(&c, "fake").get("fix").is_none());
}

#[tokio::test]
async fn a_broken_file_runs_the_defaults() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(file::NAME), "{oops").unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    assert!(c.unreadable());
    c.start_all(&env);
    until("steady running", || item(&c, "steady")["status"] == "running").await;
    assert_eq!(std::fs::read_to_string(d.path().join(file::NAME)).unwrap(), "{oops", "left as it was");
    c.set(&env, "fake", Some(false), None, None, json!({})).await;
    assert!(!c.unreadable(), "a save writes it again");
}

#[tokio::test]
async fn unknown_and_unsupported_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let list: Vec<Arc<dyn Component<Env>>> = vec![Arc::new(Fake { spec: &OFF_BY_DEFAULT, kind: Kind::Good, supported: false })];
    let c = Components::new(d.path(), list, Log::none(), timing());
    let env = Arc::new(Env::default());
    assert_eq!(c.set(&env, "nope", Some(true), None, None, json!({})).await["error"], "unknown component");
    assert_eq!(c.set(&env, "fake", Some(true), None, None, json!({})).await["error"], "unsupported");
    let it = &c.list_json()[0];
    assert_eq!(it["status"], "unsupported");
    assert_eq!(it["supported"], false);
    assert_eq!(it["on"], false);
}

#[tokio::test(start_paused = true)]
async fn a_crash_is_an_error_and_restarts_on_the_backoff() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Panics);
    let t0 = tokio::time::Instant::now();
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    tokio::time::sleep(Duration::from_secs(10 + 60 + 300 + 300 + 1)).await;
    let starts: Vec<u64> = env.starts.lock().unwrap().iter().map(|t| (*t - t0).as_secs()).collect();
    assert_eq!(starts, [0, 10, 70, 370, 670]);
    let it = item(&c, "fake");
    assert_eq!(it["status"], "error");
    assert!(it["reason"].as_str().unwrap().contains("boom"), "{it}");
    assert_eq!(item(&c, "steady")["status"], "off", "the others are untouched");
    // Switching off during the wait ends it for good.
    c.set(&env, "fake", Some(false), None, None, json!({})).await;
    tokio::time::sleep(Duration::from_secs(1000)).await;
    assert_eq!(env.starts.lock().unwrap().len(), 5);
    assert_eq!(item(&c, "fake")["status"], "off");
}

#[tokio::test]
async fn a_stuck_component_is_cut_off_after_the_grace() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Stuck);
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    until("running", || item(&c, "fake")["status"] == "running").await;
    let t = std::time::Instant::now();
    let r = c.set(&env, "fake", Some(false), None, None, json!({})).await;
    assert_eq!(r["component"]["status"], "off");
    assert!(t.elapsed() >= Duration::from_millis(200) && t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
    until("cut off", || env.live.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn status_changes_wake_watchers() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Good);
    let mut rx = c.changed();
    rx.mark_unchanged();
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    assert!(rx.has_changed().unwrap());
}

#[tokio::test]
async fn stop_all_cuts_everything_off() {
    let d = tempfile::tempdir().unwrap();
    let (c, env) = registry(d.path(), Kind::Stuck);
    c.start_all(&env);
    c.set(&env, "fake", Some(true), None, None, json!({})).await;
    until("two runs", || env.live.load(Ordering::SeqCst) == 2).await;
    c.stop_all();
    until("none", || env.live.load(Ordering::SeqCst) == 0).await;
}

#[tokio::test]
async fn saved_settings_are_checked_on_their_own_terms() {
    let gone = json!({"gone": true});
    for (saved, given) in [(gone.clone(), (gone.clone(), false)), (json!({"n": "x"}), (Value::Null, true))] {
        let d = tempfile::tempdir().unwrap();
        let file = json!({"version": 1, "components": {"fake": {"on": true, "rev": 1, "config": saved}}});
        std::fs::write(d.path().join(file::NAME), file.to_string()).unwrap();
        let (c, env) = registry(d.path(), Kind::Good);
        c.start_all(&env);
        until("the fake ran", || env.given.lock().unwrap().contains(&given)).await;
        // Saving it is another matter.
        let r = c.set(&env, "fake", None, Some(gone.clone()), Some(1), Value::Null).await;
        assert_eq!(r["error"], "bad config: not there now", "{r}");
    }
}


// ---- upgrading saved settings ----

static UPGRADES: Spec = Spec {
    id: "up",
    name: "升级的",
    desc: "测试用",
    default_on: false,
    run_as: RunAs::Service,
    config_version: 2,
};

/// Settings `{"new":n}`; version 1 had `{"old":n}`, and one that is on with none saved gets `{"new":0}`.
struct Upgrader {
    calls: Arc<AtomicUsize>,
}

impl Component<Env> for Upgrader {
    fn spec(&self) -> &'static Spec {
        &UPGRADES
    }
    fn check(&self, config: &Value) -> Result<(), String> {
        match config {
            Value::Null => Ok(()),
            Value::Object(m) if m.len() == 1 && m.get("new").is_some_and(Value::is_u64) => Ok(()),
            _ => Err("new must be a number".into()),
        }
    }
    fn upgrade(&self, from: u32, config: &Value, on: bool) -> Upgrade {
        self.calls.fetch_add(1, Ordering::SeqCst);
        assert_eq!(from, 1);
        match (&config["old"], config.is_null()) {
            (_, true) if on => Upgrade::Replace(json!({"new": 0})),
            (_, true) => Upgrade::Keep,
            (Value::Number(n), _) => Upgrade::Replace(json!({"new": n})),
            _ => Upgrade::Fail("old must be a number".into()),
        }
    }
    fn run(&self, env: Arc<Env>, ctx: Ctx) -> Run {
        Box::pin(async move {
            env.given.lock().unwrap().push((ctx.config.clone(), ctx.bad_config()));
            ctx.running();
            ctx.stopped().await;
            Ok(())
        })
    }
}

/// A registry of `Upgrader` over `home`, and how many times it was asked to upgrade.
fn upgrading(home: &Path) -> (Components<Env>, Arc<Env>, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let list: Vec<Arc<dyn Component<Env>>> = vec![Arc::new(Upgrader { calls: calls.clone() })];
    (Components::new(home, list, Log::none(), timing()), Arc::new(Env::default()), calls)
}

fn saved_file(home: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(home.join(file::NAME)).unwrap()).unwrap()
}

fn write_file(home: &Path, up: Value) {
    std::fs::write(home.join(file::NAME), json!({"version": 1, "components": {"up": up}}).to_string()).unwrap();
}

#[tokio::test]
async fn an_old_entry_is_upgraded_once_at_start() {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), json!({"on": true, "rev": 3, "config": {"old": 1}}));
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    until("running", || item(&c, "up")["status"] == "running").await;
    assert_eq!(saved_file(d.path())["components"]["up"], json!({"on": true, "rev": 4, "config": {"new": 1}, "config_version": 2}));
    assert_eq!(env.given.lock().unwrap()[0], (json!({"new": 1}), false));
    c.stop_all();
    let (c, env, again) = upgrading(d.path());
    c.start_all(&env);
    until("running", || item(&c, "up")["status"] == "running").await;
    assert_eq!((calls.load(Ordering::SeqCst), again.load(Ordering::SeqCst)), (1, 0));
}

#[tokio::test]
async fn an_upgrade_bumps_rev() {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), json!({"rev": 3, "config": {"old": 1}}));
    let (c, env, _) = upgrading(d.path());
    c.start_all(&env);
    let r = c.set(&env, "up", None, Some(json!({"new": 9})), Some(3), json!({})).await;
    assert_eq!((&r["error"], &r["component"]["config"]), (&json!("stale"), &json!({"new": 1})), "{r}");
}

#[tokio::test]
async fn a_failed_upgrade_leaves_the_file_and_shows_bad_config() {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), json!({"on": true, "config": {"old": "x"}}));
    let before = std::fs::read(d.path().join(file::NAME)).unwrap();
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    until("given", || !env.given.lock().unwrap().is_empty()).await;
    assert_eq!(std::fs::read(d.path().join(file::NAME)).unwrap(), before);
    assert_eq!((calls.load(Ordering::SeqCst), env.given.lock().unwrap()[0].1), (1, true));
}

#[tokio::test]
async fn keep_writes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    assert!(!d.path().join(file::NAME).exists());
    write_file(d.path(), json!({"on": false}));
    let before = std::fs::read(d.path().join(file::NAME)).unwrap();
    let (c2, env2, calls2) = upgrading(d.path());
    c2.start_all(&env2);
    assert_eq!(std::fs::read(d.path().join(file::NAME)).unwrap(), before);
    assert_eq!((calls.load(Ordering::SeqCst), calls2.load(Ordering::SeqCst)), (1, 1));
    drop((c, c2));
}

#[tokio::test]
async fn switching_on_stamps_the_version() {
    let d = tempfile::tempdir().unwrap();
    let (c, env, _) = upgrading(d.path());
    c.start_all(&env);
    c.set(&env, "up", Some(true), None, None, json!({})).await;
    assert_eq!(saved_file(d.path())["components"]["up"]["config_version"], 2);
    until("given", || !env.given.lock().unwrap().is_empty()).await;
    assert_eq!(env.given.lock().unwrap()[0], (Value::Null, false), "switched on, it is not taken for one never upgraded");
    c.stop_all();
    // Started again: it is not one of version 1 that is on with none saved.
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    until("given", || !env.given.lock().unwrap().is_empty()).await;
    assert_eq!((calls.load(Ordering::SeqCst), &env.given.lock().unwrap()[0].0), (0, &Value::Null));
    let r = c.set(&env, "up", None, Some(json!({"new": 2})), Some(0), json!({})).await;
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(saved_file(d.path())["components"]["up"]["config_version"], 2);
}

#[tokio::test]
async fn a_switch_leaves_settings_that_could_not_be_upgraded_old() {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), json!({"on": false, "config": {"old": "x"}}));
    let (c, env, _) = upgrading(d.path());
    c.start_all(&env);
    c.set(&env, "up", Some(true), None, None, json!({})).await;
    assert_eq!(saved_file(d.path())["components"]["up"], json!({"on": true, "config": {"old": "x"}}));
    c.stop_all();
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    assert_eq!(calls.load(Ordering::SeqCst), 1, "tried again");
}

#[tokio::test]
async fn a_broken_file_is_not_upgraded() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join(file::NAME), "{").unwrap();
    let (c, env, calls) = upgrading(d.path());
    c.start_all(&env);
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    assert_eq!(std::fs::read_to_string(d.path().join(file::NAME)).unwrap(), "{");
}
