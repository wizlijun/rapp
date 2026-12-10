//! AI 用量 (AI usage spec 2026-12-01): a component that reads what the AI CLIs on this machine write (Claude Code,
//! Codex, agy), keeps the device's tasks, working time, tokens and cost, and the quota each subscription has left.
//! Off by default. Runs as the user: it reads the user's own files (§7 of the components spec).

pub mod adapters;
pub mod config;
pub mod link;
pub mod price;
pub mod quota;
pub mod serve;
pub mod store;
pub mod time;

use crate::components::{Component, Ctx, Run, RunAs, Spec};
use crate::host;
use crate::state::State;
use adapters::{Batch, Provider, Reading, Seen};
use quota::{Level, Trend, Window};
use rapp_term::by::{owns, Caller};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::{Crew, Store};
use tokio::sync::{watch, Notify};

pub const ID: &str = "ai_usage";

pub static SPEC: Spec = Spec {
    id: ID,
    name: "AI 用量",
    desc: "这台机器上 AI 订阅的余量、token、工时和成本",
    default_on: false,
    run_as: RunAs::User,
    config_version: config::VERSION as u32,
};

/// How the component finds the user's files (`AiUsageOpts::system()` in the real service; the testkit sets a home).
#[derive(Clone, Debug)]
pub struct AiUsageOpts {
    /// The user's home directory; None: this user's, or the console user's when the service runs as the system.
    pub home: Option<PathBuf>,
    /// How often the files are looked at.
    pub poll: Duration,
    /// The command a linked status bar runs; None: `rapp-cli statusline` beside this program.
    pub relay: Option<String>,
}

impl AiUsageOpts {
    pub fn system() -> Self {
        AiUsageOpts { home: None, poll: Duration::from_secs(5), relay: None }
    }
}

/// What the running component shares with the requests.
pub struct Shared {
    pub opts: AiUsageOpts,
    /// The last snapshot (`ai_usage`'s reply without `ok`); Null before the first.
    pub snapshot: Mutex<Value>,
    /// Bumped whenever the snapshot changes, and at least every `HEARTBEAT_SECS` while it does not.
    pub tick: watch::Sender<u64>,
    /// The `at` of the snapshot the last tick was for.
    beat: std::sync::atomic::AtomicI64,
    /// Bumped after each pass over the files.
    pub passes: watch::Sender<u64>,
    /// Wakes the loop for a pass now.
    pub wake: Notify,
    /// The records, while the component runs.
    pub store: Mutex<Option<Store>>,
    /// The settings it runs with, for the requests that need them.
    pub cfg: Mutex<Option<config::Config>>,
    /// Asked by `ai_usage_clear`: drop the records and read the logs again.
    pub clear: std::sync::atomic::AtomicBool,
    /// Task id → the rapp terminal it is running in now.
    pub live: Mutex<BTreeMap<String, String>>,
}

impl Shared {
    pub fn new(opts: AiUsageOpts) -> Shared {
        Shared {
            opts,
            snapshot: Mutex::new(Value::Null),
            tick: watch::channel(0).0,
            beat: Default::default(),
            passes: watch::channel(0).0,
            wake: Notify::new(),
            store: Mutex::new(None),
            cfg: Mutex::new(None),
            clear: Default::default(),
            live: Default::default(),
        }
    }
}

/// The user whose files are read: their home, and who owns new files written there (when the service is not them).
pub fn user_home(state: &State, opts: &AiUsageOpts) -> Result<(PathBuf, link::Owner), &'static str> {
    resolve_user_home(opts.home.as_deref(), state.prelogin, state.resident)
}

fn resolve_user_home(
    opts_home: Option<&Path>,
    prelogin: bool,
    resident: Option<crate::supervise::Resident>,
) -> Result<(PathBuf, link::Owner), &'static str> {
    if let Some(h) = opts_home {
        return Ok((h.to_path_buf(), None));
    }
    if prelogin {
        return Err("等用户登录");
    }
    // On Windows, non-prelogin system mode (`--resident system`) still runs `rapp-service.exe` inside the logged-in
    // user's session (launched by rapp-svc's elevate module), so `USERPROFILE` / `HOME` is already that user's own home.
    #[cfg(not(windows))]
    if resident == Some(crate::supervise::Resident::System) {
        return system_user();
    }
    #[cfg(windows)]
    let _ = resident;
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(|h| (PathBuf::from(h), None)).ok_or("找不到用户目录")
}

/// The user at the screen, from the owner of `/dev/console` (macOS system mode).
#[cfg(target_os = "macos")]
fn system_user() -> Result<(PathBuf, link::Owner), &'static str> {
    use std::os::unix::fs::MetadataExt;
    let uid = std::fs::metadata("/dev/console").map(|m| m.uid()).map_err(|_| "等用户登录")?;
    if uid == 0 {
        return Err("等用户登录");
    }
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: getpwuid_r writes into `pw` and `buf`, both live for the call; `out` points at `pw` or is null.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    if rc != 0 || out.is_null() || pw.pw_dir.is_null() {
        return Err("找不到登录用户的目录");
    }
    // SAFETY: pw_dir is a NUL-terminated string inside `buf`.
    let dir = unsafe { std::ffi::CStr::from_ptr(pw.pw_dir) }.to_string_lossy().into_owned();
    Ok((PathBuf::from(dir), Some((uid, pw.pw_gid))))
}

#[cfg(all(not(target_os = "macos"), not(windows)))]
fn system_user() -> Result<(PathBuf, link::Owner), &'static str> {
    Err("服务以系统身份运行时，这台设备暂时读不到用户的 AI 用量")
}

/// The command a linked status bar runs: `rapp-cli statusline` beside this program (`--agy` for agy).
pub fn relay_command(opts: &AiUsageOpts, p: Provider) -> String {
    let base = opts.relay.clone().unwrap_or_else(|| {
        let exe = if cfg!(windows) { "rapp-cli.exe" } else { "rapp-cli" };
        match std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(exe))).filter(|p| p.is_file()) {
            Some(p) if cfg!(windows) => format!("\"{}\" statusline", p.display()),
            Some(p) => format!("'{}' statusline", p.display().to_string().replace('\'', "'\\''")),
            None => "rapp statusline".to_string(),
        }
    });
    if p == Provider::Agy {
        format!("{base} --agy")
    } else {
        base
    }
}

/// Where the component keeps its records (`<home>/components/ai_usage`).
pub fn dir(state: &State) -> PathBuf {
    state.home.join("components").join(ID)
}

pub struct AiUsageComponent;

impl Component<State> for AiUsageComponent {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    fn check(&self, config: &Value) -> Result<(), String> {
        config::check(config)
    }

    fn run(&self, state: Arc<State>, ctx: Ctx) -> Run {
        Box::pin(async move {
            let Some(shared) = state.ai_usage.clone() else { anyhow::bail!("no AI usage here") };
            tokio::select! {
                r = run(state.clone(), shared, ctx.clone()) => r,
                _ = ctx.stopped() => Ok(()),
            }
        })
    }

    fn off(&self, state: &State) {
        if let Some(s) = &state.ai_usage {
            *s.snapshot.lock().unwrap() = Value::Null;
            *s.store.lock().unwrap() = None;
            *s.cfg.lock().unwrap() = None;
        }
    }
}

/// What the scanner keeps between passes (`offsets.json`).
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Scan {
    #[serde(default)]
    files: BTreeMap<String, Seen>,
    #[serde(default)]
    agy_dbs: BTreeMap<String, i64>,
    /// Codex's newest quota reading: `{at, windows: [[kind, used, resets_at]], plan}`.
    #[serde(default)]
    codex: Value,
    /// Whether the first pass over everything is done.
    #[serde(default)]
    backfilled: bool,
}

impl Scan {
    fn load(dir: &Path) -> Scan {
        std::fs::read(dir.join("offsets.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn save(&self, dir: &Path) {
        if let Ok(b) = serde_json::to_vec(self) {
            let _ = rapp_net::config::write_private(&dir.join("offsets.json"), &b);
        }
    }

    /// One pass over the files of the providers in `on`. Returns what it brought and whether some file has more.
    fn pass(&mut self, home: &Path, on: &[Provider]) -> (Batch, bool) {
        let mut out = Batch::default();
        let mut more = false;
        type Scanner = fn(&Path, &mut Seen, &mut Batch);
        fn take(files: Vec<PathBuf>, f: Scanner, seen_all: &mut BTreeMap<String, Seen>, out: &mut Batch, more: &mut bool) {
            for path in files {
                let Ok(meta) = std::fs::metadata(&path) else { continue };
                let mt = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
                let seen = seen_all.entry(path.to_string_lossy().into_owned()).or_default();
                if seen.off == meta.len() && seen.mtime == mt && seen.off > 0 {
                    continue;
                }
                f(&path, seen, out);
                *more |= std::fs::metadata(&path).is_ok_and(|m| m.len() > seen.off + 1);
            }
        }
        for p in on {
            let data = config::data_dir(*p, home);
            match p {
                Provider::Claude => take(adapters::claude_files(&data), adapters::claude_scan, &mut self.files, &mut out, &mut more),
                Provider::Codex => take(adapters::codex_files(&data), adapters::codex_scan, &mut self.files, &mut out, &mut more),
                Provider::Agy => {
                    let key = data.join("history.jsonl").to_string_lossy().into_owned();
                    adapters::agy_history(&data, self.files.entry(key).or_default(), &mut out);
                    adapters::agy_conversations(&data, &mut self.agy_dbs, &mut out);
                }
            }
        }
        // Files that are gone are forgotten (their tasks stay in the records).
        self.files.retain(|k, _| Path::new(k).exists());
        if let Some(r) = &out.reading {
            self.take_reading(r);
        }
        (out, more)
    }

    /// Codex's quota reading `r`, unless the one kept is newer (a later pass can bring an older file's last lines).
    fn take_reading(&mut self, r: &Reading) {
        if self.codex["at"].as_i64().is_none_or(|at| at <= r.at) {
            self.codex = reading_json(r);
        }
    }
}

fn reading_json(r: &Reading) -> Value {
    json!({"at": r.at, "plan": r.plan, "windows": r.windows.iter().map(|w| json!([w.kind, w.used_pct, w.resets_at])).collect::<Vec<_>>()})
}

fn reading_of(v: &Value) -> Option<(Vec<Window>, Option<String>)> {
    let at = v["at"].as_i64()?;
    let windows = v["windows"]
        .as_array()?
        .iter()
        .filter_map(|w| Some(Window::new(w[0].as_str()?.to_string(), None, w[1].as_f64()?, w[2].as_i64(), at)))
        .collect();
    Some((windows, v["plan"].as_str().map(String::from)))
}

/// The Claude account on this machine, from `~/.claude.json`: its email (for telling accounts apart, never shown
/// whole) and the plan its rate-limit tier names. Nothing else is read from it.
#[derive(Clone, Default)]
struct ClaudeAccount {
    email: Option<String>,
    plan: Option<String>,
    mtime: i64,
}

fn claude_account(home: &Path, was: &ClaudeAccount) -> ClaudeAccount {
    let path = home.join(".claude.json");
    let mt = std::fs::metadata(&path).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64);
    if mt == was.mtime {
        return was.clone();
    }
    let v: Value = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let a = &v["oauthAccount"];
    let tiers = [&a["userRateLimitTier"], &a["organizationRateLimitTier"], &a["seatTier"], &a["organizationType"]]
        .iter()
        .filter_map(|t| t.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let plan = if tiers.contains("20x") {
        Some("claude-max-20x")
    } else if tiers.contains("5x") || tiers.contains("max") {
        Some("claude-max-5x")
    } else if tiers.contains("enterprise") {
        Some("claude-enterprise")
    } else if tiers.contains("team") {
        Some("claude-team")
    } else if tiers.contains("pro") {
        Some("claude-pro")
    } else {
        None
    };
    ClaudeAccount { email: a["emailAddress"].as_str().map(String::from), plan: plan.map(String::from), mtime: mt }
}

/// A short stand-in for an account, the same on every device that has it, for telling accounts apart (FNV-1a).
pub fn account_id(email: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in email.trim().to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// `bob@example.com` → `b…@example.com`.
pub fn mask(email: &str) -> String {
    match email.split_once('@') {
        Some((user, domain)) => format!("{}…@{domain}", user.chars().next().unwrap_or('?')),
        None => "…".into(),
    }
}

/// What the status-bar relay recorded for `p`, if it did.
fn relay_record(home: &Path, p: Provider) -> Value {
    std::fs::read(link::relay_dir(home).join(format!("{}.json", p.id()))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

async fn run(state: Arc<State>, shared: Arc<Shared>, ctx: Ctx) -> anyhow::Result<()> {
    let dir = dir(&state);
    std::fs::create_dir_all(&dir)?;
    let mut scan: Option<Scan> = None;
    let mut trend = Trend::default();
    let mut account = ClaudeAccount::default();
    let mut last_save = std::time::Instant::now();
    let mut last_settle: Option<(std::time::Instant, String)> = None;
    let mut last_terms: Option<std::time::Instant> = None;
    let mut passes = 0u64;
    loop {
        let (home, _owner) = match user_home(&state, &shared.opts) {
            Ok(h) => h,
            Err(why) => {
                ctx.degraded(why);
                set_snapshot(&shared, json!({"at": time::now(), "waiting": why}));
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(30)) => {}
                    _ = shared.wake.notified() => {}
                }
                continue;
            }
        };
        if shared.clear.swap(false, std::sync::atomic::Ordering::SeqCst) {
            for f in ["tasks.jsonl", "daily.jsonl", "offsets.json"] {
                let _ = std::fs::remove_file(dir.join(f));
            }
            scan = None;
            *shared.store.lock().unwrap() = None;
        }
        if shared.store.lock().unwrap().is_none() {
            let d = dir.clone();
            let s = tokio::task::spawn_blocking(move || Store::load(&d)).await?;
            *shared.store.lock().unwrap() = Some(s);
        }
        let now = time::now();
        let found = config::detect(&home, now);
        let is_found = |p: Provider| found.iter().any(|f| f["provider"] == p.id() && f["found"] == true);
        let cfg = config::effective(&ctx.config, is_found);
        *shared.cfg.lock().unwrap() = Some(cfg.clone());
        let on: Vec<Provider> = adapters::ALL.into_iter().filter(|p| cfg.on(*p)).collect();
        // The files, read off the async threads; a long first read goes on pass after pass, gently.
        let mut s = match scan.take() {
            Some(s) => s,
            None => {
                let d = dir.clone();
                tokio::task::spawn_blocking(move || Scan::load(&d)).await?
            }
        };
        let h = home.clone();
        let on2 = on.clone();
        let (s2, batch, more) = tokio::task::spawn_blocking(move || {
            let (b, more) = s.pass(&h, &on2);
            (s, b, more)
        })
        .await?;
        s = s2;
        if !more && !s.backfilled {
            s.backfilled = true;
        }
        let backfilling = !s.backfilled;
        {
            let mut guard = shared.store.lock().unwrap();
            let store = guard.as_mut().expect("loaded above");
            for ev in &batch.evs {
                store.apply(ev);
            }
            for (p, session, m) in &batch.metas {
                store.meta(*p, session, m);
            }
        }
        // Which tasks run in which rapp terminal, looked at every 30 s.
        if last_terms.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            let found = terms(&state).await;
            // The Host's team is recorded only while the Host component runs and this device has an id.
            let dev = state.cfg.lock().unwrap().id.clone();
            let host_now = state.host_now.lock().unwrap().clone();
            let host = dev.as_deref().zip(host_now.as_ref());
            let live = shared.store.lock().unwrap().as_mut().map(|st| match_terms(st, &found, host, now)).unwrap_or_default();
            *shared.live.lock().unwrap() = live;
            last_terms = Some(std::time::Instant::now());
        }
        // The day rows are summed up again when something came in, at a new day, and once a minute.
        let due = last_settle.as_ref().is_none_or(|(t, d)| t.elapsed() > Duration::from_secs(60) || *d != time::day(now));
        if due || !batch.evs.is_empty() {
            if let Some(st) = shared.store.lock().unwrap().as_mut() {
                st.settle(now);
            }
            last_settle = Some((std::time::Instant::now(), time::day(now)));
        }
        if last_save.elapsed() > Duration::from_secs(30) || (!backfilling && passes == 0) || (s.backfilled && more) {
            let mut guard = shared.store.lock().unwrap();
            if let Some(st) = guard.as_mut() {
                if let Err(e) = st.save() {
                    state.log.event(rapp_net::log::Lvl::Warn, "ai_usage_save", json!({"err": format!("{e:#}")}));
                }
            }
            drop(guard);
            s.save(&dir);
            last_save = std::time::Instant::now();
        }
        if on.contains(&Provider::Claude) {
            account = claude_account(&home, &account);
        }
        let snap = snapshot(&shared, &home, &cfg, &found, &s, &account, &mut trend, backfilling, now);
        let missing: Vec<&str> = on
            .iter()
            .filter(|p| p.linkable() && !link::linked(**p, &home))
            .map(|p| match p {
                Provider::Claude => "Claude 未接入额度",
                _ => "agy 未接入额度",
            })
            .collect();
        if missing.is_empty() {
            ctx.running();
        } else {
            ctx.degraded(&missing.join("，"));
        }
        set_snapshot(&shared, snap);
        scan = Some(s);
        passes += 1;
        shared.passes.send_modify(|n| *n += 1);
        let wait = if backfilling { Duration::from_millis(50) } else { shared.opts.poll };
        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            _ = shared.wake.notified() => {}
        }
    }
}

/// A rapp text terminal on this device: where its foreground program works, which program, its id and label, and
/// the terminal that opened it.
struct Term {
    cwd: String,
    fg: String,
    id: String,
    label: Option<String>,
    by: Option<rapp_term::by::By>,
}

/// The local text terminals, from their endpoints on disk (never starts the terminal worker).
async fn terms(state: &State) -> Vec<Term> {
    use rapp_term::pty::local;
    let dir = state.home.join("term");
    let Ok(token) = local::token(&dir) else { return vec![] };
    let labels = state.labels.table();
    local::scan(&dir, &token)
        .await
        .into_iter()
        .filter_map(|s| {
            let id = rapp_term::serve::pty_id(&s);
            let label = labels["labels"][&id]["title"].as_str().filter(|t| !t.trim().is_empty()).map(String::from);
            Some(Term { cwd: s.cwd.clone()?, fg: s.fg.clone().unwrap_or_default(), id, label, by: s.by.clone() })
        })
        .collect()
}

/// Each task active in the last 10 minutes whose CLI runs in a terminal in its directory: that terminal (and its
/// label names the task). A task with no team yet gets the Host's (`host`: this device's id and the Host) when
/// every such terminal says the same (Host profile spec §4.2).
fn match_terms(store: &mut Store, terms: &[Term], host: Option<(&str, &host::HostNow)>, now: i64) -> BTreeMap<String, String> {
    let mut live = BTreeMap::new();
    let mut labels = Vec::new();
    let mut crews = Vec::new();
    for t in store.tasks.values().filter(|t| now - t.last <= 600) {
        let Some(cwd) = &t.cwd else { continue };
        let exe = Provider::of(&t.provider).map_or("", |p| p.exe());
        let found: Vec<&Term> = terms.iter().filter(|x| &x.cwd == cwd && (x.fg == exe || x.fg.starts_with(exe) || x.fg.contains(exe))).collect();
        if let Some(x) = found.first() {
            live.insert(t.id(), x.id.clone());
            if let Some(l) = &x.label {
                labels.push((t.id(), l.clone()));
            }
        }
        if t.crew.is_none() {
            if let Some(c) = crew_of(&found, terms, host) {
                crews.push((t.id(), c));
            }
        }
    }
    for (id, l) in labels {
        store.label(&id, &l);
    }
    for (id, c) in crews {
        store.set_crew(&id, c);
    }
    live
}

/// The team the terminals a task may run in (`found`, out of all of `terms`) agree on: the Host's own terminal, or
/// one it opened (`by::owns`). None when there is no Host, no terminal, or they do not agree.
fn crew_of(found: &[&Term], terms: &[Term], host: Option<(&str, &host::HostNow)>) -> Option<Crew> {
    let (dev, h) = host?;
    let me = h.term.as_deref()?;
    let caller = Caller { dev: dev.to_string(), term: me.to_string() };
    let one = |x: &Term| {
        if x.id == me {
            return Some(Crew::Own);
        }
        let parent_gone = x.by.as_ref().is_some_and(|b| !terms.iter().any(|y| y.id == b.term));
        owns(x.by.as_ref(), &caller, Some(&h.name), parent_gone).then_some(Crew::Child)
    };
    let mut each = found.iter().map(|x| one(x));
    let first = each.next()??;
    each.all(|c| c == Some(first)).then_some(first)
}

/// A local day of the Host's team for its ledger (Host profile spec §4.3).
#[derive(Clone, Debug, PartialEq)]
pub struct HostDay {
    pub crew: Option<store::CrewDay>,
    /// The day's share of the monthly fees, in US dollars; None when no fee is set.
    pub fee_usd: Option<f64>,
    /// What the whole device used that day, in US dollars; None when it has no row for it.
    pub device_usd: Option<f64>,
}

/// Local day `d` of the Host's team; None while the records are not loaded.
pub fn host_day(shared: &Shared, d: &str) -> Option<HostDay> {
    let guard = shared.store.lock().unwrap();
    let st = guard.as_ref()?;
    let crew = st.crew_row(d);
    let device_usd = st.daily.get(d).map(|r| {
        let usd: f64 = r["by_provider"].as_object().into_iter().flatten().map(|(_, v)| v["usd"].as_f64().unwrap_or(0.0)).sum();
        store::round2(usd)
    });
    drop(guard);
    let fee_usd = shared.cfg.lock().unwrap().as_ref().and_then(|c| Some(store::round2(month_fee_usd(c)? / f64::from(time::month_days(d)?))));
    Some(HostDay { crew, fee_usd, device_usd })
}

/// The monthly fees of the subscriptions on, in US dollars; None when none has one.
fn month_fee_usd(cfg: &config::Config) -> Option<f64> {
    let fees: Vec<f64> = cfg.subs.iter().filter(|s| s.on).filter_map(|s| s.monthly_fee.as_ref()).filter_map(|(a, c)| Some(a / price::per_usd(c)?)).collect();
    (!fees.is_empty()).then(|| fees.iter().sum())
}

/// While the numbers stay the same, the watch still sends them this often (seconds): each line's `at` tells the GUI
/// they are current, and a hub that hears nothing for much longer knows its watch is stuck.
pub const HEARTBEAT_SECS: i64 = 60;

fn set_snapshot(shared: &Shared, snap: Value) {
    use std::sync::atomic::Ordering;
    let at = snap["at"].as_i64().unwrap_or(0);
    let mut cur = shared.snapshot.lock().unwrap();
    // `at` alone changing is news only once a heartbeat is due.
    let same = {
        let strip = |v: &Value| {
            let mut v = v.clone();
            if let Some(o) = v.as_object_mut() {
                o.remove("at");
            }
            v
        };
        strip(&cur) == strip(&snap)
    };
    *cur = snap;
    drop(cur);
    if !same || at - shared.beat.load(Ordering::SeqCst) >= HEARTBEAT_SECS {
        shared.beat.store(at, Ordering::SeqCst);
        shared.tick.send_modify(|n| *n += 1);
    }
}

/// The plan a subscription counts as, and whether the user picked it: theirs, else the one recognised.
fn plan_of(cfg: &config::Config, p: Provider, auto: Option<&str>) -> (String, &'static str) {
    match cfg.sub(p).map(|s| s.plan.as_str()) {
        Some(plan) if plan != "auto" => (plan.to_string(), "user"),
        _ => (auto.unwrap_or("unknown").to_string(), "auto"),
    }
}

/// How a cost counts for a plan: `api` is money spent, `none` is not counted, anything else is an equivalent.
fn cost_kind(plan: &str) -> Option<bool> {
    match plan {
        "api" => Some(true),
        "none" => None,
        _ => Some(false),
    }
}

/// `row` with its cost: `{real?, equiv?, currency: "USD"}` by what each provider's plan makes of it.
pub fn with_cost(row: &Value, plans: &BTreeMap<String, String>) -> Value {
    let mut row = row.clone();
    let (mut real, mut equiv, mut unpriced) = (None::<f64>, None::<f64>, false);
    for (p, v) in row["by_provider"].as_object().into_iter().flatten() {
        let plan = plans.get(p).map(String::as_str).unwrap_or("unknown");
        let usd = v["usd"].as_f64().unwrap_or(0.0);
        unpriced |= v["unpriced"] == true;
        match cost_kind(plan) {
            Some(true) => real = Some(real.unwrap_or(0.0) + usd),
            Some(false) => equiv = Some(equiv.unwrap_or(0.0) + usd),
            None => {}
        }
    }
    let mut cost = json!({"currency": "USD"});
    if let Some(r) = real {
        cost["real"] = json!(store::round2(r));
    }
    if let Some(e) = equiv {
        cost["equiv"] = json!(store::round2(e));
    }
    if unpriced {
        cost["unpriced"] = json!(true);
    }
    row["cost"] = cost;
    row
}

/// The sum of `rows` (tasks counted per day, as the daily table does).
fn sum_rows<'a>(rows: impl Iterator<Item = &'a Value>) -> Value {
    let (mut tasks, mut busy, mut work) = (0u64, 0u64, 0u64);
    let mut tokens = price::Tokens::default();
    let mut by_provider: BTreeMap<String, (f64, bool)> = BTreeMap::new();
    for r in rows {
        tasks += r["tasks"].as_u64().unwrap_or(0);
        busy += r["busy_min"].as_u64().unwrap_or(0);
        work += r["work_min"].as_u64().unwrap_or(0);
        let t = &r["tokens"];
        tokens.add(&price::Tokens {
            input: t["input"].as_u64().unwrap_or(0),
            cache_write: t["cache_write"].as_u64().unwrap_or(0),
            write_1h: 0,
            cache_read: t["cache_read"].as_u64().unwrap_or(0),
            output: t["output"].as_u64().unwrap_or(0),
        });
        for (p, v) in r["by_provider"].as_object().into_iter().flatten() {
            let e = by_provider.entry(p.clone()).or_default();
            e.0 += v["usd"].as_f64().unwrap_or(0.0);
            e.1 |= v["unpriced"] == true;
        }
    }
    json!({
        "tasks": tasks, "busy_min": busy, "work_min": work, "tokens": tokens.json(),
        "by_provider": by_provider.iter().map(|(p, (usd, un))| (p.clone(), json!({"usd": store::round2(*usd), "unpriced": un}))).collect::<serde_json::Map<_, _>>(),
    })
}

/// Each provider's plan as costs count it.
pub fn plans(cfg: &config::Config, snap_subs: &Value) -> BTreeMap<String, String> {
    adapters::ALL
        .into_iter()
        .map(|p| {
            let auto = snap_subs.as_array().and_then(|a| a.iter().find(|s| s["provider"] == p.id())).and_then(|s| s["plan"].as_str());
            let plan = match cfg.sub(p).map(|s| s.plan.as_str()) {
                Some(pl) if pl != "auto" => pl.to_string(),
                _ => auto.unwrap_or("unknown").to_string(),
            };
            (p.id().to_string(), plan)
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn snapshot(
    shared: &Shared,
    home: &Path,
    cfg: &config::Config,
    found: &[Value],
    scan: &Scan,
    account: &ClaudeAccount,
    trend: &mut Trend,
    backfilling: bool,
    now: i64,
) -> Value {
    let mut subs = Vec::new();
    for p in adapters::ALL.into_iter().filter(|p| cfg.on(*p)) {
        let (windows, auto_plan, acct): (Vec<Window>, Option<String>, Option<String>) = match p {
            Provider::Claude => (quota::claude_windows(&relay_record(home, p)), account.plan.clone(), account.email.clone()),
            Provider::Codex => reading_of(&scan.codex).map_or((vec![], None, None), |(w, plan)| (w, plan, None)),
            Provider::Agy => (quota::agy_windows(&relay_record(home, p)), None, None),
        };
        let (plan, source) = plan_of(cfg, p, auto_plan.as_deref());
        let mut level = Level::Ok;
        let mut ws = Vec::new();
        for w in &windows {
            trend.note(p.id(), w);
            let (v, l) = quota::window_json(p.id(), w, trend, now);
            level = level.max(l);
            ws.push(v);
        }
        let mut v = json!({
            "provider": p.id(), "name": p.name(), "plan": plan, "plan_source": source, "caps": p.caps(),
            "windows": ws, "level": level.as_str(), "read_at": windows.iter().map(|w| w.read_at).max(),
        });
        if let Some(a) = acct {
            v["account"] = json!(account_id(&a));
            v["account_hint"] = json!(mask(&a));
        }
        if p.linkable() {
            v["quota_link"] = json!(link::linked(p, home));
        }
        if let Some((amount, cur)) = &cfg.sub(p).and_then(|s| s.monthly_fee.clone()) {
            v["monthly_fee"] = json!({"amount": amount, "currency": cur});
        }
        subs.push(v);
    }
    let subs = Value::Array(subs);
    let plans = plans(cfg, &subs);
    let guard = shared.store.lock().unwrap();
    let (today, week, month) = match guard.as_ref() {
        Some(st) => {
            let today = time::day(now);
            let (wd, md) = time::week_and_month(&today).unwrap_or((1, 1));
            let week_from = time::days_before(now, i64::from(wd) - 1);
            let month_from = time::days_before(now, i64::from(md) - 1);
            let t = st.daily.get(&today).cloned().unwrap_or_else(|| sum_rows(std::iter::empty()));
            let w = sum_rows(st.daily.range(week_from..).map(|(_, r)| r));
            let m = sum_rows(st.daily.range(month_from..).map(|(_, r)| r));
            (with_cost(&t, &plans), with_cost(&w, &plans), with_cost(&m, &plans))
        }
        None => (Value::Null, Value::Null, Value::Null),
    };
    drop(guard);
    // This month's fees in US dollars, for 「约几倍」.
    let mut month = month;
    if let Some(fee_usd) = month_fee_usd(cfg).filter(|f| *f > 0.0) {
        month["fee_usd"] = json!(store::round2(fee_usd));
    }
    json!({
        "at": now, "backfilling": backfilling, "currency": cfg.currency, "per_usd": price::per_usd(&cfg.currency),
        "priced_at": price::PRICED_AT, "subscriptions": subs, "today": today, "week": week, "month": month,
        "detected": found, "config": cfg.json(), "config_detected": cfg.detected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::HostNow;

    #[test]
    fn unchanged_numbers_still_go_out_every_heartbeat() {
        let shared = Shared::new(AiUsageOpts::system());
        let ticks = || *shared.tick.borrow();
        set_snapshot(&shared, json!({"at": 1000, "today": 1}));
        assert_eq!(ticks(), 1);
        set_snapshot(&shared, json!({"at": 1030, "today": 1}));
        assert_eq!(ticks(), 1, "only the time moved");
        set_snapshot(&shared, json!({"at": 1031, "today": 2}));
        assert_eq!(ticks(), 2, "a change goes out at once");
        set_snapshot(&shared, json!({"at": 1031 + HEARTBEAT_SECS, "today": 2}));
        assert_eq!(ticks(), 3, "the heartbeat");
        assert_eq!(shared.snapshot.lock().unwrap()["at"], 1031 + HEARTBEAT_SECS);
    }

    #[test]
    fn an_older_codex_reading_does_not_replace_a_newer_one() {
        let r = |at: i64, used: f64| Reading { at, windows: vec![Window::new("5h".into(), None, used, Some(at + 3600), at)], plan: None };
        let mut s = Scan::default();
        s.take_reading(&r(200, 40.0));
        s.take_reading(&r(100, 10.0));
        assert_eq!(s.codex["at"], 200);
        s.take_reading(&r(300, 45.0));
        assert_eq!(s.codex["at"], 300);
    }

    #[test]
    fn accounts_are_compared_not_shown() {
        assert_eq!(account_id("Bob@Example.com"), account_id(" bob@example.com"));
        assert_ne!(account_id("a@b.c"), account_id("a@b.d"));
        assert_eq!(mask("bob@example.com"), "b…@example.com");
    }

    #[test]
    fn a_task_takes_its_terminals_label() {
        let d = tempfile::tempdir().unwrap();
        let mut st = Store::load(d.path());
        let now = time::now();
        let ev = |s: &str, at: i64| adapters::Ev { provider: Provider::Claude, session: s.into(), at, sub: false, usage: None };
        st.apply(&ev("a", now - 60));
        st.apply(&ev("old", now - 3600));
        for id in ["a", "old"] {
            st.meta(Provider::Claude, id, &adapters::Meta { title: Some("first words".into()), cwd: Some("/w/rapp".into()) });
        }
        let terms = vec![Term { cwd: "/w/rapp".into(), fg: "claude".into(), id: "pty:abc".into(), label: Some("修断线".into()), by: None }];
        let live = match_terms(&mut st, &terms, None, now);
        assert_eq!(live.get("claude:a").map(String::as_str), Some("pty:abc"));
        assert!(!live.contains_key("claude:old"), "only tasks active now");
        assert_eq!(st.tasks["claude:a"].json(true)["title"], "修断线");
        assert_eq!(st.tasks["claude:old"].json(true)["title"], "first words");
    }

    fn term(id: &str, cwd: &str, by: Option<&str>) -> Term {
        let by = by.map(|t| rapp_term::by::By { dev: "d1".into(), term: t.into(), name: "host".into() });
        Term { cwd: cwd.into(), fg: "claude".into(), id: id.into(), label: None, by }
    }

    fn the_host() -> HostNow {
        HostNow { dir: "/h".into(), name: "host".into(), term: Some("term:pty:h".into()) }
    }

    /// A store with one Claude task per `(session, cwd)`, each active a minute ago.
    fn tasks_in(d: &Path, tasks: &[(&str, &str)]) -> (Store, i64) {
        let mut st = Store::load(d);
        let now = time::now();
        for (s, cwd) in tasks {
            st.apply(&adapters::Ev { provider: Provider::Claude, session: (*s).into(), at: now - 60, sub: false, usage: None });
            st.meta(Provider::Claude, s, &adapters::Meta { title: None, cwd: Some((*cwd).into()) });
        }
        (st, now)
    }

    fn crew(st: &Store, s: &str) -> Option<store::Crew> {
        st.tasks[&format!("claude:{s}")].crew
    }

    #[test]
    fn crew_self_child_other() {
        let d = tempfile::tempdir().unwrap();
        let (mut st, now) = tasks_in(d.path(), &[("a", "/h"), ("b", "/w"), ("c", "/u")]);
        let terms = vec![term("term:pty:h", "/h", None), term("term:pty:c", "/w", Some("term:pty:h")), term("term:pty:u", "/u", None)];
        let host = the_host();
        let live = match_terms(&mut st, &terms, Some(("d1", &host)), now);
        assert_eq!(live.len(), 3);
        assert_eq!(crew(&st, "a"), Some(store::Crew::Own));
        assert_eq!(crew(&st, "b"), Some(store::Crew::Child));
        assert_eq!(crew(&st, "c"), None);
        assert_eq!(st.tasks["claude:a"].json(true)["crew"], "self");
        assert_eq!(st.tasks["claude:b"].json(true)["crew"], "child");
        assert!(st.tasks["claude:c"].json(true).get("crew").is_none());
    }

    #[test]
    fn crew_child_after_host_reopened() {
        let d = tempfile::tempdir().unwrap();
        let (mut st, now) = tasks_in(d.path(), &[("b", "/w")]);
        let terms = vec![term("term:pty:h", "/h", None), term("term:pty:c", "/w", Some("term:pty:old"))];
        let host = the_host();
        match_terms(&mut st, &terms, Some(("d1", &host)), now);
        assert_eq!(crew(&st, "b"), Some(store::Crew::Child));
        // Another device's Host of the same name opened it: not this one's.
        let (mut st, now) = tasks_in(d.path(), &[("x", "/w")]);
        match_terms(&mut st, &terms, Some(("d2", &host)), now);
        assert_eq!(crew(&st, "x"), None);
    }

    #[test]
    fn crew_unclear_is_not_recorded() {
        let d = tempfile::tempdir().unwrap();
        let (mut st, now) = tasks_in(d.path(), &[("old", "/w")]);
        let host = the_host();
        let child = term("term:pty:c", "/w", Some("term:pty:h"));
        match_terms(&mut st, &[term("term:pty:h", "/h", None), child], Some(("d1", &host)), now);
        assert_eq!(crew(&st, "old"), Some(store::Crew::Child));
        st.apply(&adapters::Ev { provider: Provider::Claude, session: "new".into(), at: now - 30, sub: false, usage: None });
        st.meta(Provider::Claude, "new", &adapters::Meta { title: None, cwd: Some("/w".into()) });
        let terms = vec![term("term:pty:h", "/h", None), term("term:pty:c", "/w", Some("term:pty:h")), term("term:pty:u", "/w", None)];
        match_terms(&mut st, &terms, Some(("d1", &host)), now);
        assert_eq!(crew(&st, "new"), None);
        assert_eq!(crew(&st, "old"), Some(store::Crew::Child));
    }

    #[test]
    fn crew_needs_the_component() {
        let d = tempfile::tempdir().unwrap();
        let (mut st, now) = tasks_in(d.path(), &[("a", "/h"), ("b", "/w")]);
        let terms = vec![term("term:pty:h", "/h", None), term("term:pty:c", "/w", Some("term:pty:h"))];
        let live = match_terms(&mut st, &terms, None, now);
        assert_eq!(live.len(), 2, "the terminals are still found");
        let no_term = HostNow { term: None, ..the_host() };
        match_terms(&mut st, &terms, Some(("d1", &no_term)), now);
        assert_eq!((crew(&st, "a"), crew(&st, "b")), (None, None));
    }

    #[test]
    fn crew_sticks() {
        let d = tempfile::tempdir().unwrap();
        let (mut st, now) = tasks_in(d.path(), &[("a", "/h")]);
        let host = the_host();
        match_terms(&mut st, &[term("term:pty:h", "/h", None)], Some(("d1", &host)), now);
        assert_eq!(crew(&st, "a"), Some(store::Crew::Own));
        match_terms(&mut st, &[], None, now);
        match_terms(&mut st, &[term("term:pty:u", "/h", None)], Some(("d1", &host)), now);
        assert_eq!(crew(&st, "a"), Some(store::Crew::Own));
        st.save().unwrap();
        assert_eq!(crew(&Store::load(d.path()), "a"), Some(store::Crew::Own));
    }

    fn sub(p: Provider, on: bool, fee: Option<(f64, &str)>) -> config::Sub {
        config::Sub { provider: p, on, plan: "auto".into(), monthly_fee: fee.map(|(a, c)| (a, c.to_string())) }
    }

    #[test]
    fn fee_follows_monthly_fee() {
        let d = tempfile::tempdir().unwrap();
        let shared = Shared::new(AiUsageOpts::system());
        assert!(host_day(&shared, "2026-12-10").is_none(), "no records yet");
        *shared.store.lock().unwrap() = Some(Store::load(d.path()));
        let fee = |subs: Vec<config::Sub>| {
            *shared.cfg.lock().unwrap() = Some(config::Config { subs, currency: "USD".into(), detected: false });
            host_day(&shared, "2026-12-10").unwrap().fee_usd
        };
        let off = sub(Provider::Codex, false, Some((20.0, "USD")));
        assert_eq!(fee(vec![sub(Provider::Claude, true, Some((200.0, "USD"))), off.clone()]), Some(store::round2(200.0 / 31.0)));
        assert_eq!(fee(vec![sub(Provider::Claude, true, None), off.clone()]), None);
        assert_eq!(fee(vec![sub(Provider::Claude, true, Some((710.0, "CNY")))]), Some(store::round2(710.0 / price::per_usd("CNY").unwrap() / 31.0)));
        *shared.cfg.lock().unwrap() = None;
        let day = host_day(&shared, "2026-12-10").unwrap();
        assert_eq!((day.fee_usd, day.crew, day.device_usd), (None, None, None));
    }

    #[test]
    fn device_usd_is_the_days_providers() {
        let d = tempfile::tempdir().unwrap();
        let shared = Shared::new(AiUsageOpts::system());
        let mut st = Store::load(d.path());
        st.daily.insert("2026-12-10".into(), json!({"by_provider": {"claude": {"usd": 3.25}, "codex": {"usd": 1.5}}}));
        *shared.store.lock().unwrap() = Some(st);
        assert_eq!(host_day(&shared, "2026-12-10").unwrap().device_usd, Some(4.75));
        assert_eq!(host_day(&shared, "2026-12-09").unwrap().device_usd, None);
    }

    #[test]
    fn cost_follows_the_plan() {
        let row = json!({"by_provider": {"claude": {"usd": 10.0}, "codex": {"usd": 2.5, "unpriced": true}}});
        let mut plans = BTreeMap::new();
        plans.insert("claude".to_string(), "claude-max-20x".to_string());
        plans.insert("codex".to_string(), "api".to_string());
        let c = with_cost(&row, &plans)["cost"].clone();
        assert_eq!(c, json!({"currency":"USD","real":2.5,"equiv":10.0,"unpriced":true}));
        plans.insert("claude".to_string(), "none".to_string());
        let c = with_cost(&row, &plans)["cost"].clone();
        assert!(c.get("equiv").is_none(), "{c}");
    }

    #[test]
    fn prelogin_waits_for_user_login() {
        assert_eq!(resolve_user_home(None, true, Some(crate::supervise::Resident::System)), Err("等用户登录"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_system_mode_uses_current_user_home() {
        let res = resolve_user_home(None, false, Some(crate::supervise::Resident::System));
        assert!(res.is_ok(), "Windows system mode runs rapp-service as the logged-in user: {res:?}");
    }
}
