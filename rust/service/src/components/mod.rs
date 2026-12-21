//! Service components (components spec 2026-12-01): abilities that keep sampling, summing up and serving data on this
//! device, each switched on or off per device and set up on its own (`components.json`). They are compiled in. The
//! registry starts the ones that are on, catches one that crashes and starts it again after a backoff, and stops one
//! that is switched off (3 s to finish, then it is cut off). One component going wrong never takes the service, or
//! another component, down with it: it only shows as `error`.

pub mod file;
pub mod serve;

use file::File;
use rapp_net::log::{Log, Lvl};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// The error a component's own request gets while the component is off (§8.1): not `unknown op`, so a GUI tells
/// 「未开启」 from 「版本太旧」.
pub const OFF: &str = "component_off";
/// The reason of a component running on its defaults because its saved settings are bad.
pub const BAD_CONFIG: &str = "设置有错，先按默认的跑";
/// [`BAD_CONFIG`]'s code.
pub const BAD_CONFIG_CODE: &str = "comp_bad_config";

/// Words the app says in its own language (i18n spec §2.3): `code` is an English word that never changes with the
/// language, `args` (an object, maybe empty) fills in its blanks. The service's Chinese stays next to it, for an app
/// that does not know the code and for the CLI.
#[derive(Debug, Clone, PartialEq)]
pub struct Coded {
    pub code: String,
    pub args: Value,
}

impl Coded {
    pub fn new(code: impl Into<String>, args: Value) -> Coded {
        let args = if args.is_object() { args } else { json!({}) };
        Coded { code: code.into(), args }
    }

    /// `{"code":…,"args":{…}}`.
    pub fn json(&self) -> Value {
        json!({"code": self.code, "args": self.args})
    }

    /// A list of them as sent: `[{"code":…,"args":{…}},…]`.
    pub fn list(all: &[Coded]) -> Value {
        Value::Array(all.iter().map(Coded::json).collect())
    }
}

/// What a component says about itself: `say` is for everybody; `fix` is the technical way out, for who wants it.
/// `say_codes` / `fix_codes` say the same in the app's language, one part each (a reason can be two joined with 「；」);
/// empty when the words have no code yet, and the app shows `say` / `fix` as they are.
#[derive(Debug, Clone, Default)]
pub struct Why {
    pub say: String,
    pub fix: Option<String>,
    pub say_codes: Vec<Coded>,
    pub fix_codes: Vec<Coded>,
}

/// Two whys are the same when they say the same words: the codes only say them again in another language.
impl PartialEq for Why {
    fn eq(&self, o: &Why) -> bool {
        self.say == o.say && self.fix == o.fix
    }
}

impl Why {
    pub fn with_fix(say: impl Into<String>, fix: impl Into<String>) -> Why {
        Why { say: say.into(), fix: Some(fix.into()), ..Why::default() }
    }

    /// `say` with its code: `Why::coded("host_no_rules", json!({}), NO_RULES_SAY)`.
    pub fn coded(code: &str, args: Value, say: impl Into<String>) -> Why {
        Why { say: say.into(), say_codes: vec![Coded::new(code, args)], ..Why::default() }
    }

    /// This why with a way out, coded too.
    pub fn fixed(mut self, code: &str, args: Value, fix: impl Into<String>) -> Why {
        self.fix = Some(fix.into());
        self.fix_codes = vec![Coded::new(code, args)];
        self
    }

    /// `self` then `then`, as one reason: the words joined with 「；」, the codes one after the other. A part without a
    /// code leaves the joined one without codes (the app cannot say half of it).
    pub fn and(self, then: Why) -> Why {
        // Both parts have words: both must be coded. Only one has: its codes.
        let join = |a: Vec<Coded>, b: Vec<Coded>, both: bool| match both && (a.is_empty() || b.is_empty()) {
            true => vec![],
            false => a.into_iter().chain(b).collect(),
        };
        let say_codes = join(self.say_codes, then.say_codes, true);
        let fix_codes = join(self.fix_codes, then.fix_codes, self.fix.is_some() && then.fix.is_some());
        let fix = match (self.fix, then.fix) {
            (Some(a), Some(b)) => Some(format!("{a}；{b}")),
            (a, b) => a.or(b),
        };
        Why { say: format!("{}；{}", self.say, then.say), fix, say_codes, fix_codes }
    }

    /// Puts `reason` / `fix` and their codes (`reason_codes` / `fix_codes`) into `v`.
    pub fn put(&self, v: &mut Value) {
        v["reason"] = json!(self.say);
        if !self.say_codes.is_empty() {
            v["reason_codes"] = Coded::list(&self.say_codes);
        }
        if let Some(f) = &self.fix {
            v["fix"] = json!(f);
            if !self.fix_codes.is_empty() {
                v["fix_codes"] = Coded::list(&self.fix_codes);
            }
        }
    }
}

impl From<String> for Why {
    fn from(say: String) -> Why {
        Why { say, ..Why::default() }
    }
}

impl From<&str> for Why {
    fn from(say: &str) -> Why {
        Why { say: say.into(), ..Why::default() }
    }
}

/// `{"ok":false,"error":"component_off","component":id}`.
pub fn off_reply(id: &str) -> Value {
    json!({"ok": false, "error": OFF, "component": id})
}

/// What a component's `run` is.
pub type Run = Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>>;

/// Who a component must run as (§7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunAs {
    /// The service itself will do.
    Service,
    /// It reads the logged-in user's files: run in the user's session when the service runs as the system.
    User,
}

/// What a component declares (§5).
pub struct Spec {
    /// Stable, in English: `load`, `ai_usage`.
    pub id: &'static str,
    /// Shown: 「系统资源」.
    pub name: &'static str,
    /// One sentence, beside its switch.
    pub desc: &'static str,
    /// On when `components.json` says nothing. Only a component that was there before components is on by default.
    pub default_on: bool,
    pub run_as: RunAs,
    /// The version of its settings; 0: it has none.
    pub config_version: u32,
}

/// One component. `E` is what it runs against: the service's `State` (a test's own type in the registry's tests).
pub trait Component<E>: Send + Sync + 'static {
    fn spec(&self) -> &'static Spec;
    /// Whether it can run on this device; false: `unsupported`, and it cannot be switched on.
    fn supported(&self) -> bool {
        true
    }
    /// Checks settings given whole; Err says why. By default it takes none.
    fn check(&self, config: &Value) -> Result<(), String> {
        if config.is_null() {
            Ok(())
        } else {
            Err("this component has no settings".into())
        }
    }
    /// Checks settings read back from the file: `check`, unless what it refuses can come right again by itself.
    fn check_saved(&self, config: &Value) -> Result<(), String> {
        self.check(config)
    }
    /// What becomes of settings saved at version `from`, older than its spec's, of a component that is `on` or not.
    /// Asked once at service start, before anything runs; `config` is Null when none were saved.
    fn upgrade(&self, _from: u32, _config: &Value, _on: bool) -> Upgrade {
        Upgrade::Keep
    }
    /// Runs until `ctx.stopped()`, then returns Ok within the grace. Ending any other way, or panicking, is a crash.
    fn run(&self, env: Arc<E>, ctx: Ctx) -> Run;
    /// Once it was switched off and has ended: drops what it keeps in memory (not what it keeps on disk).
    fn off(&self, _env: &E) {}
}

/// What `Component::upgrade` makes of settings saved by an older version.
#[derive(Clone, Debug, PartialEq)]
pub enum Upgrade {
    /// Good as they are: nothing is written.
    Keep,
    /// These instead, saved at once with the next `rev`.
    Replace(Value),
    /// They cannot be upgraded: left as they are, and checked as saved settings ever are. Says why, without them.
    Fail(String),
}

/// Where a component stands (§5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Off,
    /// Just started, no data yet.
    Starting,
    Running,
    /// Running, but some of its data cannot be read (`reason` says what).
    Degraded,
    /// Stopped (`reason` says why); started again after a backoff.
    Error,
    Unsupported,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Off => "off",
            Status::Starting => "starting",
            Status::Running => "running",
            Status::Degraded => "degraded",
            Status::Error => "error",
            Status::Unsupported => "unsupported",
        }
    }
}

/// The registry's waits; `Timing::default()` is the spec's.
#[derive(Clone, Debug)]
pub struct Timing {
    /// How long a component switched off has to end by itself before it is cut off.
    pub grace: Duration,
    /// The waits before starting a crashed component again: the first, the second, and every one after.
    pub backoff: [Duration; 3],
    /// A run this long counts as having worked: the next crash starts the backoff over.
    pub steady: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            grace: Duration::from_secs(3),
            backoff: [Duration::from_secs(10), Duration::from_secs(60), Duration::from_secs(300)],
            steady: Duration::from_secs(300),
        }
    }
}

/// What a running component is given.
#[derive(Clone)]
pub struct Ctx {
    id: &'static str,
    gen: u64,
    reg: Arc<Reg>,
    stop: watch::Receiver<bool>,
    /// Its settings: Null when it has none saved, or when the saved ones were bad.
    pub config: Value,
    bad_config: bool,
}

impl Ctx {
    /// Resolves once the component is to stop.
    pub async fn stopped(&self) {
        let mut stop = self.stop.clone();
        let _ = stop.wait_for(|s| *s).await;
    }

    /// Whether the component is to stop.
    pub fn is_stopped(&self) -> bool {
        *self.stop.borrow()
    }

    /// Whether the saved settings were bad: `config` is then Null. A component that must not run on its defaults
    /// instead asks this first.
    pub fn bad_config(&self) -> bool {
        self.bad_config
    }

    /// It has data: `running` (`degraded` with `BAD_CONFIG` when it runs on its defaults).
    pub fn running(&self) {
        if self.bad_config {
            self.reg.set_status(self.id, Some(self.gen), Status::Degraded, Some(Why::coded(BAD_CONFIG_CODE, json!({}), BAD_CONFIG)));
        } else {
            self.reg.set_status(self.id, Some(self.gen), Status::Running, None);
        }
    }

    /// Some of its data cannot be read: `why` is shown.
    pub fn degraded(&self, why: impl Into<Why>) {
        self.reg.set_status(self.id, Some(self.gen), Status::Degraded, Some(why.into()));
    }

    /// What it shows beside its status (the `components` item's `detail`, an object), while it runs; Null: nothing.
    pub fn detail(&self, v: Value) {
        self.reg.set_detail(self.id, Some(self.gen), v);
    }
}

struct Slot {
    status: Status,
    reason: Option<Why>,
    /// `Ctx::detail`: Null when there is none, and while it is off.
    detail: Value,
    /// Bumped at each start and stop: a status from a run that was already stopped is dropped.
    gen: u64,
    run: Option<Running>,
}

struct Running {
    stop: watch::Sender<bool>,
    /// The supervisor (`supervise`); the component's own task is cut off with it.
    task: JoinHandle<()>,
}

/// The part of the registry the supervisors share.
pub struct Reg {
    file: Mutex<File>,
    slots: Mutex<BTreeMap<&'static str, Slot>>,
    /// Bumped whenever a component is switched, set up or changes status.
    changed: watch::Sender<u64>,
    log: Log,
    timing: Timing,
}

impl Reg {
    /// `gen`: only if the slot is still at that run (None: whatever it is at).
    fn set_status(&self, id: &str, gen: Option<u64>, status: Status, reason: Option<Why>) {
        let mut slots = self.slots.lock().unwrap();
        let Some(s) = slots.get_mut(id) else { return };
        if gen.is_some_and(|g| g != s.gen) || (s.status == status && s.reason == reason) {
            return;
        }
        s.status = status;
        s.reason = reason;
        drop(slots);
        self.bump();
    }

    fn set_detail(&self, id: &str, gen: Option<u64>, v: Value) {
        let mut slots = self.slots.lock().unwrap();
        let Some(s) = slots.get_mut(id) else { return };
        if gen.is_some_and(|g| g != s.gen) || s.detail == v {
            return;
        }
        s.detail = v;
        drop(slots);
        self.bump();
    }

    fn bump(&self) {
        self.changed.send_modify(|n| *n += 1);
    }
}

/// The components of this service.
pub struct Components<E> {
    list: Vec<Arc<dyn Component<E>>>,
    reg: Arc<Reg>,
    /// One switch at a time, so a quick on-off-on lands in order.
    gate: tokio::sync::Mutex<()>,
}

impl<E: Send + Sync + 'static> Components<E> {
    /// Reads `<home>/components.json`; `list` is in the order the GUI shows them.
    pub fn new(home: &Path, list: Vec<Arc<dyn Component<E>>>, log: Log, timing: Timing) -> Self {
        let file = File::load(home);
        if let Some(why) = file.broken() {
            log.event(Lvl::Warn, "components_unreadable", json!({"err": why}));
        }
        Self::with(file, list, log, timing)
    }

    /// None at all, and no file read or written (the pre-login instance).
    pub fn none(log: Log) -> Self {
        Self::with(File::none(), vec![], log, Timing::default())
    }

    fn with(file: File, list: Vec<Arc<dyn Component<E>>>, log: Log, timing: Timing) -> Self {
        let slots = list
            .iter()
            .map(|c| {
                let status = if c.supported() { Status::Off } else { Status::Unsupported };
                (c.spec().id, Slot { status, reason: None, detail: Value::Null, gen: 0, run: None })
            })
            .collect();
        let reg = Reg { file: Mutex::new(file), slots: Mutex::new(slots), changed: watch::channel(0).0, log, timing };
        Components { list, reg: Arc::new(reg), gate: Default::default() }
    }

    /// Wakes whenever a component is switched, set up or changes status.
    pub fn changed(&self) -> watch::Receiver<u64> {
        self.reg.changed.subscribe()
    }

    /// `components.json` could not be read (shown under 「需要你」).
    pub fn unreadable(&self) -> bool {
        self.reg.file.lock().unwrap().broken().is_some()
    }

    fn find(&self, id: &str) -> Option<&Arc<dyn Component<E>>> {
        self.list.iter().find(|c| c.spec().id == id)
    }

    /// Whether `id` is one of this service's components.
    pub fn has(&self, id: &str) -> bool {
        self.find(id).is_some()
    }

    /// Whether `id` is switched on (and can run here). A component not in this service is never on.
    pub fn is_on(&self, id: &str) -> bool {
        self.find(id).is_some_and(|c| c.supported() && self.wanted(c.as_ref()))
    }

    /// The saved settings of `id`; Null when there are none.
    pub fn config(&self, id: &str) -> Value {
        self.reg.file.lock().unwrap().entry(id).config
    }

    fn wanted(&self, c: &dyn Component<E>) -> bool {
        self.reg.file.lock().unwrap().entry(c.spec().id).on.unwrap_or(c.spec().default_on)
    }

    /// Starts every component that is on (at service start).
    pub fn start_all(&self, env: &Arc<E>) {
        for c in &self.list {
            if c.supported() {
                self.upgrade(c.as_ref());
            }
        }
        for c in &self.list {
            if c.supported() && self.wanted(c.as_ref()) {
                self.spawn(c, env);
            }
        }
    }

    /// Upgrades `c`'s saved settings once when an older version saved them. An entry without a version is of 1, which
    /// every component with settings had before versions were written. Nothing is done with a file that cannot be read.
    fn upgrade(&self, c: &dyn Component<E>) {
        let spec = c.spec();
        if spec.config_version == 0 {
            return;
        }
        let mut file = self.reg.file.lock().unwrap();
        if file.broken().is_some() {
            return;
        }
        let entry = file.entry(spec.id);
        let from = entry.version.map_or(1, |v| u32::try_from(v).unwrap_or(u32::MAX));
        if from >= spec.config_version {
            return;
        }
        let to = spec.config_version;
        let why = match c.upgrade(from, &entry.config, entry.on.unwrap_or(spec.default_on)) {
            Upgrade::Keep => return,
            Upgrade::Replace(config) => {
                let next = file::Entry { config, rev: entry.rev + 1, version: Some(to.into()), ..entry };
                match file.save(spec.id, &next) {
                    Ok(()) => {
                        let fields = json!({"id": spec.id, "from": from, "to": to});
                        return self.reg.log.event(Lvl::Info, "component_upgraded", fields);
                    }
                    Err(e) => format!("{e:#}"),
                }
            }
            Upgrade::Fail(why) => why,
        };
        self.reg.log.event(Lvl::Warn, "component_upgrade_failed", json!({"id": spec.id, "from": from, "err": why}));
    }

    /// Starts `c` under a supervisor, with its saved settings (Null, its defaults, when they are bad).
    fn spawn(&self, c: &Arc<dyn Component<E>>, env: &Arc<E>) {
        let id = c.spec().id;
        let saved = self.reg.file.lock().unwrap().entry(id).config;
        let (config, bad_config) = match c.check_saved(&saved) {
            Ok(()) => (saved, false),
            Err(why) => {
                self.reg.log.event(Lvl::Warn, "component_bad_config", json!({"id": id, "err": why}));
                (Value::Null, true)
            }
        };
        let (stop_tx, stop) = watch::channel(false);
        let mut slots = self.reg.slots.lock().unwrap();
        let Some(slot) = slots.get_mut(id) else { return };
        slot.gen += 1;
        slot.status = Status::Starting;
        slot.reason = None;
        let ctx = Ctx { id, gen: slot.gen, reg: self.reg.clone(), stop, config, bad_config };
        let task = tokio::spawn(supervise(c.clone(), env.clone(), ctx));
        slot.run = Some(Running { stop: stop_tx, task });
        drop(slots);
        self.reg.log.event(Lvl::Info, "component_start", json!({"id": id}));
        self.reg.bump();
    }

    /// Stops `c` and waits for it (its grace at most); `clear`: it was switched off, so it drops what it holds.
    async fn halt(&self, c: &Arc<dyn Component<E>>, env: &Arc<E>, clear: bool) {
        let id = c.spec().id;
        let running = {
            let mut slots = self.reg.slots.lock().unwrap();
            let Some(slot) = slots.get_mut(id) else { return };
            slot.gen += 1;
            slot.run.take()
        };
        if let Some(r) = running {
            let _ = r.stop.send(true);
            let _ = r.task.await;
        }
        if clear {
            c.off(env);
        }
        self.reg.set_status(id, None, Status::Off, None);
        self.reg.set_detail(id, None, Value::Null);
        self.reg.log.event(Lvl::Info, "component_stop", json!({"id": id}));
    }

    /// The service is stopping: every component is cut off at once.
    pub fn stop_all(&self) {
        let mut slots = self.reg.slots.lock().unwrap();
        for slot in slots.values_mut() {
            slot.gen += 1;
            if let Some(r) = slot.run.take() {
                let _ = r.stop.send(true);
                r.task.abort();
            }
        }
    }

    /// The `components` reply's list (§8.1), in the order they are shown.
    pub fn list_json(&self) -> Value {
        Value::Array(self.list.iter().map(|c| self.item(c.as_ref())).collect())
    }

    fn item(&self, c: &dyn Component<E>) -> Value {
        let spec = c.spec();
        let entry = self.reg.file.lock().unwrap().entry(spec.id);
        let (status, reason, detail) = {
            let slots = self.reg.slots.lock().unwrap();
            slots.get(spec.id).map_or((Status::Off, None, Value::Null), |s| (s.status, s.reason.clone(), s.detail.clone()))
        };
        // The name and sentence by code (i18n spec §2.3): `comp_name_<id>` / `comp_desc_<id>` say exactly `name` / `desc`;
        // a component that changes its words changes these codes too.
        let mut v = json!({
            "id": spec.id, "name": spec.name, "desc": spec.desc,
            "name_code": format!("comp_name_{}", spec.id), "desc_code": format!("comp_desc_{}", spec.id),
            "on": c.supported() && entry.on.unwrap_or(spec.default_on), "default": spec.default_on,
            "status": status.as_str(), "supported": c.supported(),
            "config_version": spec.config_version, "rev": entry.rev,
        });
        if let Some(r) = reason {
            r.put(&mut v);
        }
        if !detail.is_null() && status != Status::Off {
            v["detail"] = detail;
        }
        if !entry.config.is_null() {
            v["config"] = entry.config;
        }
        v
    }

    /// `set_component` (§8.1): switches `id` and/or replaces its settings (`config` whole, read at `rev`), saves,
    /// and applies at once. `by`: who asked (an object, logged with `component_set`). The reply is
    /// `{"ok":true,"component":{..}}`, or `stale` with the newest item when `rev` is not the saved one.
    pub async fn set(&self, env: &Arc<E>, id: &str, on: Option<bool>, config: Option<Value>, rev: Option<u64>, by: Value) -> Value {
        let Some(c) = self.find(id).cloned() else { return rapp_net::line::err("unknown component") };
        if !c.supported() {
            return rapp_net::line::err("unsupported");
        }
        let _gate = self.gate.lock().await;
        let saved = {
            let mut file = self.reg.file.lock().unwrap();
            let cur = file.entry(id);
            let mut next = cur.clone();
            if let Some(cfg) = &config {
                if rev != Some(cur.rev) {
                    drop(file);
                    return json!({"ok": false, "error": "stale", "component": self.item(c.as_ref())});
                }
                if let Err(why) = c.check(cfg) {
                    return rapp_net::line::err(&format!("bad config: {why}"));
                }
                next.config = cfg.clone();
                next.rev = cur.rev + 1;
            }
            if let Some(on) = on {
                next.on = Some(on);
            }
            // Settings saved now are of this version, and so is none at all. Old ones that could not be upgraded stay old:
            // the next start tries again.
            if config.is_some() || cur.config.is_null() {
                next.version = (c.spec().config_version > 0).then(|| c.spec().config_version.into());
            }
            if next != cur || (on.is_some() && file.broken().is_some()) {
                if let Err(e) = file.save(id, &next) {
                    return rapp_net::line::err(&format!("{e:#}"));
                }
            }
            next
        };
        let want = saved.on.unwrap_or(c.spec().default_on);
        let running = self.reg.slots.lock().unwrap().get(id).is_some_and(|s| s.run.is_some());
        match (running, want) {
            (false, true) => self.spawn(&c, env),
            (true, false) => self.halt(&c, env, true).await,
            (true, true) if config.is_some() => {
                self.halt(&c, env, false).await;
                self.spawn(&c, env);
            }
            _ => {}
        }
        let mut fields = if by.is_object() { by } else { json!({}) };
        fields["id"] = json!(id);
        fields["on"] = json!(want);
        if config.is_some() {
            fields["rev"] = json!(saved.rev);
        }
        self.reg.log.event(Lvl::Info, "component_set", fields);
        self.reg.bump();
        json!({"ok": true, "component": self.item(c.as_ref())})
    }
}

/// Cuts the component's own task off when the supervisor ends, or is itself cut off.
struct AbortOnDrop(JoinHandle<anyhow::Result<()>>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs `c` until it is to stop; a crash (an error, a panic, or ending by itself) is `error` and starts it again
/// after the backoff.
async fn supervise<E: Send + Sync + 'static>(c: Arc<dyn Component<E>>, env: Arc<E>, ctx: Ctx) {
    let (id, reg) = (ctx.id, ctx.reg.clone());
    let mut stop = ctx.stop.clone();
    let mut fails = 0usize;
    loop {
        let started = Instant::now();
        let mut run = AbortOnDrop(tokio::spawn(c.run(env.clone(), ctx.clone())));
        let ended = tokio::select! {
            r = &mut run.0 => Some(r),
            _ = stop.wait_for(|s| *s) => None,
        };
        let Some(r) = ended else {
            if tokio::time::timeout(reg.timing.grace, &mut run.0).await.is_err() {
                reg.log.event(Lvl::Warn, "component_stuck", json!({"id": id}));
            }
            return; // `run` drops here: a stuck one is cut off
        };
        if *stop.borrow() {
            return;
        }
        let why = match r {
            Ok(Ok(())) => "stopped by itself".to_string(),
            Ok(Err(e)) => format!("{e:#}"),
            Err(e) if e.is_panic() => match e.into_panic().downcast::<String>() {
                Ok(s) => format!("crashed: {s}"),
                Err(p) => p.downcast::<&str>().map_or("crashed".into(), |s| format!("crashed: {s}")),
            },
            Err(e) => e.to_string(),
        };
        if started.elapsed() >= reg.timing.steady {
            fails = 0;
        }
        let wait = reg.timing.backoff[fails.min(2)];
        fails += 1;
        reg.log.event(Lvl::Warn, "component_error", json!({"id": id, "err": why, "retry_s": wait.as_secs()}));
        reg.set_status(id, Some(ctx.gen), Status::Error, Some(why.into()));
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = stop.wait_for(|s| *s) => return,
        }
        reg.set_status(id, Some(ctx.gen), Status::Starting, None);
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod says {
    use super::*;

    /// The first thing in `s` a reason must not have.
    fn jargon(s: &str) -> Option<&'static str> {
        [".json", ".md", ".toml", "rapp ", "`", "Bash(", "_", "请"].into_iter().find(|j| s.contains(j))
    }

    #[test]
    fn jargon_is_caught() {
        assert_eq!(jargon("先运行 rapp host init"), Some("rapp "));
    }

    #[test]
    fn says_have_no_jargon() {
        use crate::host::{check, component, plan};
        let mut all: Vec<String> = vec![BAD_CONFIG.into(), component::NO_RULES_SAY.into(), check::OSASCRIPT_SAY.into()];
        all.extend(
            [
                plan::NO_DIR, plan::NO_DESKTOP, plan::ASKING, plan::NOT_ON_SCREEN, plan::DIALOG, plan::DENIED, plan::UNCLEAR,
                plan::OTHER_PROGRAM, plan::SAME_NAME, plan::LINE_NOT_EMPTY, plan::OLD_TERMINAL, plan::STARTS_FAILED, plan::NO_STATUS,
                plan::UNSENT_INPUT, plan::TERM_OFF, component::PATROL_FAILED, component::PATROL_SLOW, component::BAD_CONFIG,
                crate::host::serve::SLOW,
            ]
            .map(String::from),
        );
        all.push(component::remind_text("Host"));
        let t = tempfile::tempdir().unwrap();
        let (home, dir) = (t.path().join("home"), t.path().join("host"));
        std::fs::create_dir_all(dir.join(".claude")).unwrap();
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        let argv = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut checks = vec![check::check(&argv(&["claude", "--dangerously-skip-permissions"]), &dir, &home)];
        std::fs::write(dir.join(".claude/settings.json"), r#"{"permissions":{"defaultMode":"bypassPermissions"}}"#).unwrap();
        checks.push(check::check(&argv(&["claude"]), &dir, &home));
        std::fs::remove_file(dir.join(".claude/settings.json")).unwrap();
        std::fs::write(home.join(".codex/config.toml"), "sandbox_mode = \"danger-full-access\"\n").unwrap();
        checks.push(check::check(&argv(&["codex"]), &dir, &home));
        checks.push(check::Check::Warn(check::osascript_warn()));
        for c in checks {
            match c {
                check::Check::AllowAll(w) | check::Check::Warn(w) => all.push(w.say),
                other => panic!("{other:?}"),
            }
        }
        all.push(component::reason(check::Check::Unknown("opencode".into()), None).unwrap().say);
        for s in &all {
            assert_eq!(jargon(s), None, "{s}");
        }
    }
}
