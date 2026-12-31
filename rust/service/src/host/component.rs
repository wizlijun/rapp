//! Host as a component: looks at the terminals every `HostOpts::tick` and does what `plan` decides. What it sends to a
//! terminal, the start command and the directory never go to the log; of each action only how it ended does.

use super::act::{self, Do, Order};
use super::check::{self, Check};
use super::cron;
use super::ledger::Books;
use super::login;
use super::maze;
use super::onboard;
use super::plan::{self, Action, HostCfg, Mem, TermRow, Waits};
use super::send;
use super::stuck;
use super::upgrade;
use crate::components::{Coded, Component, Ctx, Run, RunAs, Spec, Upgrade, Why};
use crate::state::State;
use crate::term;
use rapp_net::log::Lvl;
use rapp_patrol::config::{Config, NO_CONFIG};
use rapp_patrol::round::{self, Emit, Patrol};
use rapp_patrol::{store, terms as patrol_terms, wake_line, Now};
use rapp_term::pty::saved::Convo;
use rapp_term::pty::{launch, resume, sysdialog};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

pub static SPEC: Spec = Spec {
    id: "host",
    name: "Host",
    desc: "开机后让这台电脑的 Host 回到岗位，到点做它的定时任务",
    default_on: false,
    run_as: RunAs::User,
    config_version: 2,
};

/// The reason while its saved settings are bad: it does nothing, where others run on their defaults.
pub(crate) const BAD_CONFIG: &str = "设置有错，Host 先不动";
/// [`BAD_CONFIG`]'s code.
pub(crate) const BAD_CONFIG_CODE: &str = "comp_host_bad_config";
/// The reminder's key in the center service.
const KEY: &str = "host-say-stuck";
/// The key of the notice that the Host is not started for a harness set to ask for nothing.
const ALLOW_ALL_KEY: &str = "host-allow-all";
/// The key of the notice that the rules asking before `notemd share` were put back (notemd-share spec §3).
const SHARE_ASK_KEY: &str = "host-share-ask";
/// Notices of the rules put back that wait for the center service, at most; the oldest goes first.
const SHARE_ASK_UNSENT_MAX: usize = 10;
/// The Host's Claude Code settings, from its directory.
const CLAUDE_SETTINGS: &str = ".claude/settings.json";
/// The key of the notice that the Host's AI tool wants a sign-in.
const RELOGIN_KEY: &str = "host-relogin";
/// The key of the notice that one turn of the Host has been at work too long (reliability step 1 §6.2).
const STUCK_KEY: &str = "host-stuck-turn";
/// [`stuck_notice`]'s code.
const STUCK_CODE: &str = "host_stuck_turn";
/// How often `stuck_minutes` of the Host's rules is read again while its turn is at work.
const STUCK_READ: u64 = 60;
/// While the Host waits for a sign-in, nothing is typed into it; its tool's own status command is asked this many
/// minutes apart instead (host-component spec, AI 工具要重新登录).
const STATUS_MINUTES: u64 = 2;
/// How long that command may take.
const STATUS_WAIT: Duration = Duration::from_secs(15);
/// The bare line that tries whether the Host can answer again, at most this many minutes apart after the first: once its
/// tool's status command says it is signed in, or (a tool with no such command, or one that cannot tell) while its
/// error is the last thing on the screen and the input box is empty.
const TRY_MINUTES: u64 = 10;
/// That line. Nothing queued goes with it: a job's line or a reason to wake the Host waits until the screen shows the
/// sign-in gone, so a Host that still cannot answer loses none of them.
const TRY_LINE: &str = "巡检";
/// What the user was told of it, in the data directory's `local/`: a service started again takes it back too.
const RELOGIN_FILE: &str = "host-relogin.json";
/// The looks after a terminal was opened, beside those at every tick: its shell is soon ready for the start command.
const AFTER_OPEN: [Duration; 3] = [Duration::from_secs(2), Duration::from_secs(5), Duration::from_secs(10)];

/// How long the patrol's work on the Host's files may take: a disk that hangs keeps no look waiting longer.
const FILES_WAIT: Duration = Duration::from_secs(10);
/// How often rapp-term is asked whether the terminals the machine took away came back, till the Host was woken with them.
const BOOT_EVERY: Duration = Duration::from_secs(15);
/// How often the onboarding of this device's Host is looked at (onboard spec R5.2).
const ONBOARD_EVERY: Duration = Duration::from_secs(60);
/// The most a round's directory part (`who_round`) may take: past it, it is given up for this round.
const WHO_WAIT: Duration = Duration::from_secs(25);
/// Shown while the patrol is on and the Host's directory has no rules.
pub const NO_RULES_SAY: &str = "Host 的设置文件不见了，也没能自动补上";
/// [`NO_RULES_SAY`]'s code.
const NO_RULES_SAY_CODE: &str = "comp_no_rules";
pub const NO_RULES_FIX: &str = "看看 Host 目录在不在、能不能写；或者在 Host 目录里运行 rapp host init";
/// [`NO_RULES_FIX`]'s code.
const NO_RULES_FIX_CODE: &str = "comp_fix_no_rules";

pub fn no_rules() -> Why {
    Why::coded(NO_RULES_SAY_CODE, json!({}), NO_RULES_SAY).fixed(NO_RULES_FIX_CODE, json!({}), NO_RULES_FIX)
}
/// Shown while the patrol fails; why went to the Host.
pub(crate) const PATROL_FAILED: &str = "巡检出错了，已经告诉 Host";
/// [`PATROL_FAILED`]'s code.
const PATROL_FAILED_CODE: &str = "comp_patrol_failed";
pub(crate) const PATROL_SLOW: &str = "这一轮巡检没跑完，Host 的文件读得太慢";
/// [`PATROL_SLOW`]'s code.
const PATROL_SLOW_CODE: &str = "comp_patrol_slow";
/// Shown while `cron.json` cannot be read or written: no job runs.
const CRON_FAILED: &str = "定时任务的文件 cron.json 读不了或不对，定时任务先停了";
/// [`CRON_FAILED`]'s code.
const CRON_FAILED_CODE: &str = "comp_cron_failed";

/// The program a start line runs, as [`super::HostNow::program`] names it.
fn program_of(start: &[String]) -> String {
    start.first().map(|p| rapp_term::gate::split::prog_name(p).to_ascii_lowercase()).unwrap_or_default()
}

fn patrol_failed() -> Why {
    Why::coded(PATROL_FAILED_CODE, json!({}), PATROL_FAILED)
}

fn patrol_slow() -> Why {
    Why::coded(PATROL_SLOW_CODE, json!({}), PATROL_SLOW)
}

fn cron_failed() -> Why {
    Why::coded(CRON_FAILED_CODE, json!({}), CRON_FAILED)
}

/// How many terminals `host_first_input` remembers it logged.
const FIRST_IN_KEPT: usize = 16;
/// After the Return of `Action::Nudge`: when to look again, for the start command at the new prompt.
const NUDGE_LOOK: Duration = Duration::from_secs(2);
/// While the app waits on the component (`host_act`), it looks at least this often.
const WAITING_LOOK: Duration = Duration::from_secs(1);
/// While lines of `rapp host send` wait in the queue (SF-261217-03): how often the first is tried.
const QUEUE_LOOK: Duration = Duration::from_secs(1);
/// While only lines held for the end of the Host's turn wait (`rapp chat say --queue`): how often the first is tried.
const HELD_LOOK: Duration = Duration::from_secs(2);
/// 重新上岗: the Host runs this long in its new terminal before it counts as back; a conversation it could not take up
/// ends it sooner.
const BACK_SETTLE: Duration = Duration::from_secs(3);
/// 重新上岗: how long the old terminal has to be gone before the new one is opened.
const GONE_WAIT: Duration = Duration::from_secs(5);
/// A round asked for now while `rapp host patrol` runs one.
const ROUND_BUSY: &str = "另一轮巡检正在跑，等一会儿再试";
/// [`ROUND_BUSY`]'s code.
const ROUND_BUSY_CODE: &str = "hact_round_busy";
/// Why 立即上岗 and 重新上岗 did not take effect, when nothing else is known.
const NO_TERM: &str = "终端没出来";
/// [`NO_TERM`]'s code.
const NO_TERM_CODE: &str = "hact_no_term";
const NOT_BACK: &str = "终端没回来";
/// [`NOT_BACK`]'s code.
const NOT_BACK_CODE: &str = "hact_not_back";
/// 重新上岗 that could not end the Host's terminal, or saw it still there after `GONE_WAIT`.
const END_FAILED: &str = "没能关掉 Host 的终端，再试一次";
/// [`END_FAILED`]'s code.
const END_FAILED_CODE: &str = "hact_end_failed";

/// How long switching the component off waits for the heartbeat to say so.
const OFF_WAIT: Duration = Duration::from_secs(1);
/// How long the system has to say whether there is a desktop.
const DESKTOP_WAIT: Duration = Duration::from_secs(5);
/// How long a reply under way has to end once the component is to stop: less than the registry's grace (3 s), more
/// than rapp-term gives a terminal to answer.
const LAST_REPLY: Duration = Duration::from_secs(2);

/// The component's times, and what it asks the system.
#[derive(Clone)]
pub struct HostOpts {
    /// How often it looks.
    pub tick: Duration,
    /// How many seconds a minute of its settings lasts.
    pub minute: u64,
    pub waits: Waits,
    /// Whether this user has a desktop to open a window on.
    pub desktop: fn() -> bool,
    /// Whether the harness is checked before it is started (exec-permission spec §4.10): always, but for tests of other
    /// things, whose Host is a script.
    pub checks: bool,
    /// Where the Host's AI tool's status command runs (host-component spec, AI 工具要重新登录); none: the user's home.
    pub home: Option<PathBuf>,
}

impl HostOpts {
    pub fn system() -> HostOpts {
        HostOpts { tick: Duration::from_secs(30), minute: 60, waits: Waits::default(), desktop, checks: true, home: None }
    }
}

/// Logged in at the screen, or behind another account.
#[cfg(target_os = "macos")]
fn desktop() -> bool {
    use rapp_svc_macos::console::{MacSystem, System};
    // SAFETY: geteuid takes no pointers and cannot fail.
    MacSystem.owner_session(unsafe { libc::geteuid() })
}

/// rapp-term itself says so where there is none.
#[cfg(not(target_os = "macos"))]
fn desktop() -> bool {
    true
}

pub struct HostComponent {
    opts: HostOpts,
    /// The Host's directory when the settings name none; empty when there is none.
    dir: PathBuf,
    /// The settings were upgraded, and version 1's reminder may still be on the phone.
    old_key: Arc<AtomicBool>,
    /// What the user was told of a harness set to ask for nothing (`Host::allow_all`).
    allow_all: Arc<std::sync::Mutex<Option<String>>>,
    /// What the user was told of a sign-in the Host waits for (`Host::tell_login`); None until read from its file.
    relogin: Told,
    /// The Host's directory of the last run that had one: where `off` marks the switch.
    last_dir: Arc<std::sync::Mutex<Option<PathBuf>>>,
    /// The Host's terminal as the last runs saw it (`Host::last_term`).
    last_term: LastTerm,
    /// `Host::first_in_told`.
    first_in_told: Arc<std::sync::Mutex<Vec<String>>>,
}

/// The terminal the Host's settings named last, kept by the component across its runs: settings that rename it start a
/// new run, which takes it up by its id when no terminal has the new name (host-rename-fix).
type LastTerm = Arc<std::sync::Mutex<Option<Seen>>>;

/// The one terminal of the Host's name (`name`, in `dir`) at a look: its id.
#[derive(Clone)]
struct Seen {
    name: String,
    dir: PathBuf,
    term: String,
}

impl HostComponent {
    /// `id`: this device's. Without one there is no default directory: `agent` itself is there on every device.
    pub fn new(opts: HostOpts, data_root: &Path, id: Option<&str>) -> HostComponent {
        let id = id.filter(|id| !id.is_empty());
        let dir = id.map(|id| data_root.join("agent").join(id)).unwrap_or_default();
        HostComponent {
            opts,
            dir,
            old_key: Arc::default(),
            allow_all: Arc::default(),
            relogin: Arc::default(),
            last_dir: Arc::default(),
            last_term: Arc::default(),
            first_in_told: Arc::default(),
        }
    }
}

impl Component<State> for HostComponent {
    fn spec(&self) -> &'static Spec {
        &SPEC
    }

    /// Linux too (2026-12-29): a headless one opens the Host's terminal in tmux (headless design §3), a desktop one in its
    /// terminal app. What Linux lacks is said in the spec (决定 6).
    fn supported(&self) -> bool {
        cfg!(any(target_os = "macos", target_os = "linux", windows))
    }

    fn check(&self, config: &Value) -> Result<(), String> {
        self.check_saved(config)?;
        match config["dir"].as_str() {
            Some(d) if !Path::new(d).is_dir() => Err("dir is not there".into()),
            _ => Ok(()),
        }
    }

    /// Whether the directory is there is for each look: its disk may not be mounted yet.
    fn check_saved(&self, config: &Value) -> Result<(), String> {
        HostCfg::parse(config, &self.dir, self.opts.minute).map(drop)
    }

    fn upgrade(&self, from: u32, config: &Value, on: bool) -> Upgrade {
        let u = upgrade::upgrade(from, config, on);
        if !matches!(u, Upgrade::Fail(_)) {
            self.old_key.store(true, Ordering::SeqCst);
        }
        u
    }

    fn run(&self, state: Arc<State>, ctx: Ctx) -> Run {
        let opts = self.opts.clone();
        let cfg = HostCfg::parse(&ctx.config, &self.dir, opts.minute).ok().filter(|_| !ctx.bad_config());
        let old_key = self.old_key.clone();
        let allow_all = self.allow_all.clone();
        let relogin = self.relogin.clone();
        let last_dir = self.last_dir.clone();
        let last_term = self.last_term.clone();
        let first_in_told = self.first_in_told.clone();
        Box::pin(async move {
            let Some(cfg) = cfg else {
                ctx.degraded(Why::coded(BAD_CONFIG_CODE, json!({}), BAD_CONFIG));
                ctx.stopped().await;
                return Ok(());
            };
            *last_dir.lock().unwrap_or_else(|e| e.into_inner()) = Some(cfg.dir.clone());
            let mem = Mem::new(opts.waits.clone(), now());
            *state.host_now.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(super::HostNow { dir: cfg.dir.clone(), name: cfg.name.clone(), program: program_of(&cfg.start), term: None });
            // Terminals started from now on tell their AI tools how to reach the Host, except the Host's own (reliability
            // step 1 §10.7).
            super::skills::mark_host_now(&state.home, Some(&cfg.name));
            let books = Arc::new(std::sync::Mutex::new(Books::new(opts.minute)));
            let mut host = Host {
                state,
                opts,
                cfg,
                mem,
                soon: VecDeque::new(),
                failed: None,
                old_key,
                marked: None,
                allow_all,
                login: login::Watch::default(),
                relogin,
                sign_in: SignIn::default(),
                next_round: None,
                wake_n: 0,
                patrol_why: None,
                books,
                round_done: false,
                books_ok: true,
                greet_due: true,
                cron_migrated: false,
                cron_guard: cron::Guard::new(),
                cron_woke: Arc::default(),
                cron_ok: true,
                cron_problem: None,
                osascript_tried: false,
                share_ask_looked: false,
                share_ask_failed: false,
                share_ask_unsent: VecDeque::new(),
                waiting: Vec::new(),
                resume: None,
                resume_typed: None,
                resume_lost: false,
                round_now: false,
                name_due: true,
                last_term,
                adopt_due: true,
                held_told: Vec::new(),
                first_in_told,
                round_end: None,
                reread: Vec::new(),
                no_open: false,
                open_put_off: false,
                seen: Vec::new(),
                why: None,
                settings_why: None,
                blocked: false,
                cron_pending: Value::Null,
                models: Value::Null,
                maze: None,
                stuck_told: None,
                stuck_read: None,
                refused_at_work: None,
                skills_note: None,
                wake_noted: false,
                boot_done: false,
                boot_next: None,
                onboard_at: None,
            };
            let (gen, mut orders) = host.state.host_ctl.open();
            // What an earlier run was still to tell the Host (new settings start a new run).
            let dir = host.cfg.dir.clone();
            let left = off_thread(move || load_reread(&dir)).await.unwrap_or_default();
            if !left.is_empty() {
                host.queue_reread(left).await;
            }
            // Reliability step 1 §8: this version's skills, at the start of every run (the service's start, the component
            // switched on, new settings: another program too).
            let (dir, program) = (host.cfg.dir.clone(), program_of(&host.cfg.start));
            if let Some((done, note)) = off_thread(move || super::skills::at_start(&dir, &program)).await {
                match done {
                    Some(Ok(d)) => {
                        if let Some(f) = super::skills::log_fields(&d) {
                            host.state.log.event(Lvl::Info, "host_skills", f);
                        }
                    }
                    Some(Err(e)) => host.state.log.event(Lvl::Warn, "host_skills", json!({"ok": false, "err": e})),
                    None => {}
                }
                host.skills_note = note;
            }
            host.watch(&ctx, &mut orders).await;
            host.state.host_ctl.close(gen);
            if host.mem.reminder_stands() {
                host.clear();
            }
            // Nobody takes it back once this run is over; the next one tells it again if the turn still is at work.
            if host.stuck_told.is_some() {
                emit(&host.state, "host_stuck_clear", STUCK_KEY, clear_body());
            }
            // Off, or other settings: the next run marks it again.
            let unmark = host.ask(json!({"op": "mark_host", "term": null}), LAST_REPLY);
            let _ = tokio::time::timeout(LAST_REPLY, unmark).await;
            *host.state.host_now.lock().unwrap_or_else(|e| e.into_inner()) = None;
            host.state.host_down.store(false, Ordering::Relaxed);
            super::skills::mark_host_now(&host.state.home, None);
            Ok(())
        })
    }

    /// Switched off (not stopped with the service, nor started again with new settings): the heartbeat says so, so the
    /// stretch until it is on again is `off` even across a service restart. On a thread of its own, waited for a
    /// moment only: the disk may hang.
    fn off(&self, state: &State) {
        // What was told of a sign-in goes with it: nobody looks at the Host's screen any more.
        if relogin_told(&self.relogin, state) != Some(None) && emit(state, "host_relogin_clear", RELOGIN_KEY, clear_body()) {
            set_relogin_told(&self.relogin, state, None);
        }
        let Some(dir) = self.last_dir.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new().name("host-off".into()).spawn(move || {
            let _ = tx.send(rapp_patrol::attend::mark_off(&dir));
        });
        let _ = rx.recv_timeout(OFF_WAIT);
    }
}

/// One run of the component.
struct Host {
    state: Arc<State>,
    opts: HostOpts,
    cfg: HostCfg,
    mem: Mem,
    /// The looks still to come after an open.
    soon: VecDeque<Instant>,
    /// What failed last, and how: the same again is not logged at every look.
    failed: Option<(&'static str, String)>,
    /// Version 1's reminder is to be taken back.
    old_key: Arc<AtomicBool>,
    /// The Host Agent terminal as last shown to rapp-term; none before that worked.
    marked: Option<Option<String>>,
    /// Why it is not started, as the user was told it; none while it may be. Kept by the component across its runs: new
    /// settings start a new run, and that one takes the notice back.
    allow_all: Arc<std::sync::Mutex<Option<String>>>,
    /// What the looks at the Host's screen found of a sign-in it waits for.
    login: login::Watch,
    /// What the user was told of that sign-in; kept by the component across its runs and in a file.
    relogin: Told,
    /// While the Host waits for a sign-in: whether to try it with `TRY_LINE`, and when the status command and the last
    /// try were.
    sign_in: SignIn,
    /// When the next patrol is due (Unix seconds); none: look at `round.json` first.
    next_round: Option<u64>,
    /// How many of the queued reasons `Mem::wake` carries.
    wake_n: usize,
    /// Why the patrol is not doing its work, while it is not.
    patrol_why: Option<Why>,
    /// Attendance and the ledger, worked on off this thread.
    books: Arc<std::sync::Mutex<Books>>,
    /// A round of the patrol ended since the last look at the books.
    round_done: bool,
    /// Whether the last look at the books went well: a failure is logged once.
    books_ok: bool,
    /// Whether the Host's first line after `host_init` may still be due: until it went, or there was none.
    greet_due: bool,
    /// `say` was made the job `say` in this run (cron spec §7).
    cron_migrated: bool,
    /// The commands of scheduled jobs it started: stopped when it goes.
    cron_guard: cron::Guard,
    /// A command that failed queued a reason to wake the Host.
    cron_woke: Arc<AtomicBool>,
    /// Whether the last look at the jobs went well: a failure is logged once, and shown while it lasts.
    cron_ok: bool,
    /// Why `say` could not be made a job, shown until it is.
    cron_problem: Option<Why>,
    /// `Bash(osascript *)` was put in the Host's deny list in this run, or tried: once a run, so that one the owner took
    /// out is left out until the settings change.
    osascript_tried: bool,
    /// The rules asking before `notemd share` were looked at in this run (at its first look).
    share_ask_looked: bool,
    /// Putting them back failed, and that was logged: once until it works.
    share_ask_failed: bool,
    /// What the owner is still to be told of the rules put back, oldest first: a notice made before the center service is
    /// known (the first look of a start comes before it) waits for it, and goes at a later look.
    share_ask_unsent: VecDeque<Value>,
    /// What the app asked for and waits on (`host_act`), settled after each look.
    waiting: Vec<Waiting>,
    /// 重新上岗: the conversation the next start takes up.
    resume: Option<Convo>,
    /// The failed starts counted when a start that takes it up was typed: one more, and it could not.
    resume_typed: Option<u32>,
    /// The conversation to take up was not there, or could not be taken up: a new one began.
    resume_lost: bool,
    /// A round is asked for now, whenever the last one was (`apply`); how it ended, once it did.
    round_now: bool,
    /// Whether the next look checks the profile's name for the terminal to follow (name-line): at the start of a run,
    /// after a round, after a write that changed the name.
    name_due: bool,
    /// The Host's terminal as this run and the ones before saw it, and whether the first look is still to take it up when
    /// the settings gave it a new name (`adopt`).
    last_term: LastTerm,
    adopt_due: bool,
    /// The codes the start command was held for (`host_type_held`): each logged once a run.
    held_told: Vec<&'static str>,
    /// The terminals whose first seconds were logged (`host_first_input`), kept by the component across its runs; for a
    /// while.
    first_in_told: Arc<std::sync::Mutex<Vec<String>>>,
    round_end: Option<Result<Value, Why>>,
    /// The parts of the settings the Host is still to be told of (`act::line`), while their line waits; kept in
    /// `.rapp-host/reread` too, so that the next run tells it when this one ends first.
    reread: Vec<String>,
    /// The look of an `apply`: a terminal to open is left to the next look (it can take most of a minute), and whether one was.
    no_open: bool,
    open_put_off: bool,
    /// The terminals with the Host's name at the last look.
    seen: Vec<TermRow>,
    /// Why the component is not fully at work, as the last look showed it; and of that, what is down to the settings
    /// (the directory, the rules, the jobs, the start check, the text terminals): what keeps a write from taking effect.
    why: Option<Why>,
    settings_why: Option<Why>,
    /// Whether the last look held off opening/starting the Host (`Check::AllowAll`).
    blocked: bool,
    /// What the item's `detail` carries: the command jobs that wait for the owner, and the MODELS.md rows the owner
    /// confirmed (Null: none).
    cron_pending: Value,
    models: Value,
    /// The maze (host roles and maze spec): loaded at the first look with the Host's directory.
    maze: Option<maze::run::Maze>,
    /// The status (`seq`) of the turn at work the owner was told of (reliability step 1 §6.2), until it is taken back.
    stuck_told: Option<u64>,
    /// `stuck_minutes` of the Host's rules, and when it was read.
    stuck_read: Option<(u64, u64)>,
    /// The Host's terminal as `deliver` saw it when it refused a line for work: for how long, and why.
    refused_at_work: Option<TermRow>,
    /// What the next wake says of the skills this version wrote (reliability step 1 §8.6), once.
    skills_note: Option<String>,
    /// The wake waiting to go carries [`Self::skills_note`].
    wake_noted: bool,
    /// The Host was woken with the list of the terminals brought back after this start of the machine, or there was none
    /// (boot-resume spec §7.2); and when rapp-term is asked about it again till then.
    boot_done: bool,
    boot_next: Option<Instant>,
    /// When the onboarding was last looked at ([`Host::onboard_tick`]).
    onboard_at: Option<Instant>,
}

/// The component item's `detail`: `{cron_pending?, models?}`, Null when it has neither.
fn detail(cron_pending: &Value, models: &Value) -> Value {
    let mut d = serde_json::Map::new();
    for (k, v) in [("cron_pending", cron_pending), ("models", models)] {
        if !v.is_null() {
            d.insert(k.into(), v.clone());
        }
    }
    if d.is_empty() {
        Value::Null
    } else {
        Value::Object(d)
    }
}

/// What the app waits on.
struct Waiting {
    until: Instant,
    reply: oneshot::Sender<Value>,
    kind: Wait,
}

enum Wait {
    /// 立即上岗: the Host in its terminal.
    Up,
    /// 重新上岗: the Host in a terminal other than `old`, since when it has been there.
    Back { old: Option<String>, since: Option<(String, Instant)> },
}

/// What a patrol that is due finds before it starts.
enum Begun {
    /// Not due yet: somebody ran one; the next is due then.
    Later(u64),
    /// Its round, and how many seconds there are between two.
    Run(Box<Patrol>, u64),
    NoConfig,
    /// One runs already (`rapp host patrol`).
    Busy,
    Failed(String),
}

/// Whether a patrol is due in `dir` at `now`, and if it is, the round, its lock taken. `minute`: seconds in one. `force`:
/// due whenever the last one was (asked for now).
fn begin(dir: &Path, now: Now, minute: u64, force: bool) -> Begun {
    let cfg = match Config::load(dir) {
        Ok(c) => c,
        Err(e) if e == NO_CONFIG => return Begun::NoConfig,
        Err(e) => return Begun::Failed(e),
    };
    let every = cfg.every_minutes.saturating_mul(minute);
    if let Some(last) = round::last_round(dir).filter(|l| l.epoch > 0 && !force) {
        if last.epoch.saturating_add(every) > now.epoch && last.epoch <= now.epoch {
            return Begun::Later(last.epoch + every);
        }
    }
    match Patrol::begin(dir, now, "component") {
        Ok(p) => Begun::Run(Box::new(p), every),
        Err(e) if e == store::BUSY => Begun::Busy,
        Err(e) => Begun::Failed(e),
    }
}

/// How long `term_rows` waits for rapp-term: an answer to the app waits for it.
const ROWS_WAIT: Duration = Duration::from_secs(5);

/// The terminals of this device as rapp-term tells the patrol, and whether some did not answer; the error says why there
/// are none.
async fn told(state: &Arc<State>, wait: Duration) -> Result<(Vec<patrol_terms::Row>, bool, patrol_terms::Notes), String> {
    let v = term::local(state, &json!({"op": "told"}), wait).await;
    if let Some(e) = v["error"].as_str() {
        return Err(e.into());
    }
    if v["busy"] == true && v["terms"].as_array().is_none_or(Vec::is_empty) {
        return Err("有终端没有回应，看不清有哪些终端".into());
    }
    Ok((patrol_terms::rows_from_ls(&v), v["busy"] == true, patrol_terms::notes_from_ls(&v)))
}

/// The terminals of this device, for the first round of a new Host (`round::init`): none when they cannot be seen.
pub(super) async fn term_rows(state: &Arc<State>) -> Vec<patrol_terms::Row> {
    if !term::usable(state) {
        return Vec::new();
    }
    told(state, ROWS_WAIT).await.map(|(rows, ..)| rows).unwrap_or_default()
}

/// `f` on a thread of its own, given up after `FILES_WAIT`: not `spawn_blocking`, one that hangs would keep the service
/// from ending.
async fn off_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    off_thread_for(FILES_WAIT, f).await
}

/// `off_thread`, given up after `wait`.
pub(crate) async fn off_thread_for<T: Send + 'static>(wait: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let _ = std::thread::Builder::new().name("host-patrol".into()).spawn(move || {
        let _ = tx.send(f());
    });
    tokio::time::timeout(wait, rx).await.ok()?.ok()
}

impl Host {
    /// Looks until the component is to stop, and does what the app asks (`host_act`) as it comes.
    async fn watch(&mut self, ctx: &Ctx, orders: &mut mpsc::Receiver<Order>) {
        let mut look = true;
        loop {
            if look {
                if self.look(ctx).await.is_none() {
                    return;
                }
                self.settle();
            }
            let queued = self.state.host_queue.len() > 0;
            if queued && self.drain(ctx).await.is_none() {
                return;
            }
            let now = Instant::now();
            while self.soon.front().is_some_and(|t| *t <= now) {
                self.soon.pop_front();
            }
            let mut next = self.soon.front().map_or(now + self.opts.tick, |t| (*t).min(now + self.opts.tick));
            if !self.waiting.is_empty() {
                next = next.min(now + WAITING_LOOK);
            }
            if self.state.host_queue.typing() > 0 {
                next = next.min(now + QUEUE_LOOK);
            } else if self.state.host_queue.len() > 0 {
                next = next.min(now + HELD_LOOK);
            }
            look = tokio::select! {
                biased;
                _ = ctx.stopped() => return,
                Some(o) = orders.recv() => match self.take(ctx, o).await {
                    Some(look) => look,
                    None => return,
                },
                _ = tokio::time::sleep_until(next) => true,
            };
        }
    }

    /// Does what the app asked, or begins to; whether to look now. None when the component is to stop.
    async fn take(&mut self, ctx: &Ctx, o: Order) -> Option<bool> {
        match o.what {
            Do::Apply(parts) => {
                self.apply(ctx, &parts, o.reply).await?;
                Some(std::mem::take(&mut self.open_put_off))
            }
            Do::Onboard => {
                match self.up() {
                    Some(term) => drop(o.reply.send(json!({"ok": true, "term": term, "already": true}))),
                    None => {
                        self.mem.hurry();
                        self.waiting.push(Waiting { until: o.until, reply: o.reply, kind: Wait::Up });
                    }
                }
                Some(true)
            }
            Do::Restart => {
                self.restart(ctx, o).await?;
                Some(true)
            }
            Do::Send { line, left, behind, external, queue } => {
                let out = self.host_send(ctx, &line, o.until, &left, behind, external, queue).await?;
                let _ = o.reply.send(out);
                Some(false)
            }
        }
    }

    /// After a write (apply-now spec §3): the Host is told what it reads again, a round runs now when the patrol's part
    /// changed, and a look shows whether the settings work; the answer is sent then.
    async fn apply(&mut self, ctx: &Ctx, parts: &[String], reply: oneshot::Sender<Value>) -> Option<()> {
        let mut all = std::mem::take(&mut self.reread);
        all.extend(parts.iter().filter(|p| !all.contains(p)).cloned().collect::<Vec<_>>());
        let (told, later) = self.queue_reread(all).await;
        let patrol = parts.iter().any(|p| p == "patrol");
        (self.round_now, self.round_end) = (patrol, None);
        self.name_due |= parts.iter().any(|p| p == "name");
        self.no_open = true;
        let looked = self.look(ctx).await;
        self.no_open = false;
        looked?;
        self.settle();
        self.round_now = false;
        let mut out = json!({"ok": true, "told": told, "later": later, "round": null});
        if let Some(why) = &self.settings_why {
            out = act::failed_why("apply", why);
        } else if patrol && self.cfg.patrol {
            match self.round_end.take() {
                Some(Ok(r)) => out["round"] = r,
                Some(Err(e)) => out = act::failed_why("apply", &e),
                None => out = act::failed_why("apply", &patrol_slow()),
            }
        }
        let _ = reply.send(out);
        Some(())
    }

    /// The line that tells the Host to read `all` again (one waits at a time: the newest, with every part it is still to
    /// hear of), queued and kept; whether there is one, and whether some of it waits for 重新上岗.
    async fn queue_reread(&mut self, all: Vec<String>) -> (bool, bool) {
        let dir = self.cfg.dir.clone();
        let soul = off_thread(move || rapp_patrol::soul::file_name(&dir)).await.unwrap_or("SOUL.md");
        let prog = self.cfg.start.first().map(|p| rapp_term::pty::fg::prog_name(p)).unwrap_or_default();
        let (line, later) = act::line(&all, soul, rapp_patrol::tools::skills_of(&prog).place());
        let told = line.is_some();
        self.mem.lines.retain(|(id, _)| !id.is_empty());
        if let Some(line) = line {
            self.mem.lines.push_back((String::new(), line));
            self.reread = all;
        }
        self.keep_reread().await;
        (told, later)
    }

    /// `reread` in the Host's directory (none: the file goes).
    async fn keep_reread(&self) {
        let (dir, parts) = (self.cfg.dir.clone(), self.reread.clone());
        if !matches!(off_thread(move || save_reread(&dir, &parts)).await, Some(Ok(()))) {
            self.state.log.event(Lvl::Warn, "host_reread_kept", json!({}));
        }
    }

    /// 重新上岗 (apply-now spec §4): the Host's terminal ended, and opened again at the next look with the settings as they are;
    /// its start takes up the conversation rApp pinned, when there is one its program can take up. `settle` answers.
    async fn restart(&mut self, ctx: &Ctx, o: Order) -> Option<()> {
        let rows: Vec<String> = self.seen.iter().map(|r| r.id.clone()).collect();
        if rows.len() > 1 {
            let _ = o.reply.send(act::failed_why("restart", &plan::said(plan::SAME_NAME)));
            return Some(());
        }
        let dir = self.cfg.dir.clone();
        let saved = unless_stopped(ctx, off_thread(move || load_convo(&dir))).await?.flatten();
        self.resume = saved.filter(|c| resume::back_argv(&self.cfg.start, c).is_some());
        (self.resume_typed, self.resume_lost) = (None, self.resume.is_none());
        let old = rows.into_iter().next();
        if let Some(id) = &old {
            let r = unless_stopped(ctx, self.ask(json!({"op": "end", "term": id}), term::ASK_WAIT)).await?;
            self.ended("host_end", &r.as_ref().map(drop).map_err(Clone::clone));
            if r.is_err() {
                // What rapp-term said is in the log (`host_end`); the app shows words of its own.
                self.resume = None;
                let _ = o.reply.send(act::failed_coded("restart", END_FAILED_CODE, END_FAILED));
                return Some(());
            }
            // Gone before another is opened: else the next look takes the old one for the Host's.
            // One still there then is not opened beside: two terminals with the Host's name would stop it.
            let end = Instant::now() + GONE_WAIT;
            loop {
                let (terms, busy) = unless_stopped(ctx, self.terms()).await?;
                let there = terms.iter().any(|t| t.id == *id);
                if !busy && !there {
                    break;
                }
                if Instant::now() >= end {
                    if there {
                        self.resume = None;
                        let _ = o.reply.send(act::failed_coded("restart", END_FAILED_CODE, END_FAILED));
                        return Some(());
                    }
                    break;
                }
                unless_stopped(ctx, tokio::time::sleep(Duration::from_millis(200))).await?;
            }
        }
        self.mem.hurry();
        self.waiting.push(Waiting { until: o.until, reply: o.reply, kind: Wait::Back { old, since: None } });
        Some(())
    }

    /// The Host's terminal, while the Host runs in it.
    fn up(&self) -> Option<String> {
        self.mem.host_term().map(String::from)
    }

    /// Once a look saw it: a start that could not take up its conversation is followed at once by one without it.
    fn resume_failed(&mut self) {
        if self.resume_typed.is_some_and(|n| self.mem.start_fails() > n) {
            (self.resume, self.resume_typed, self.resume_lost) = (None, None, true);
            self.state.log.event(Lvl::Warn, "host_resume", json!({"ok": false}));
            self.mem.hurry();
        }
    }

    /// After a look: what the app waits on is answered once it is done, or by its time.
    fn settle(&mut self) {
        let (up, now) = (self.up(), Instant::now());
        for mut w in std::mem::take(&mut self.waiting) {
            let done = match &mut w.kind {
                Wait::Up => up.as_ref().map(|t| json!({"ok": true, "term": t})),
                Wait::Back { old, since } => match up.as_ref().filter(|t| Some(*t) != old.as_ref()) {
                    Some(t) => {
                        let at = match since {
                            Some((id, at)) if id == t => *at,
                            _ => since.insert((t.clone(), now)).1,
                        };
                        (now.duration_since(at) >= BACK_SETTLE).then(|| act::back(t, !self.resume_lost))
                    }
                    None => {
                        *since = None;
                        None
                    }
                },
            };
            let back = matches!(w.kind, Wait::Back { .. });
            let out = match done {
                Some(v) => v,
                None if self.blocked || now >= w.until => match back {
                    true => act::failed_or("restart", &self.why, NOT_BACK_CODE, NOT_BACK),
                    false => act::failed_or("onboard", &self.why, NO_TERM_CODE, NO_TERM),
                },
                None => {
                    self.waiting.push(w);
                    continue;
                }
            };
            if back {
                (self.resume, self.resume_typed) = (None, None);
            }
            let _ = w.reply.send(out);
        }
    }

    /// The Host's start command for its next start, and the conversation it is in: the one to take up after 重新上岗,
    /// else one pinned now, when its program takes that (`resume::pin`); else the settings' as it is.
    fn start_words(&self) -> (Vec<String>, Option<Convo>) {
        if let Some(c) = &self.resume {
            if let Some(argv) = resume::back_argv(&self.cfg.start, c) {
                return (argv, Some(c.clone()));
            }
        }
        let hex = &mut || rapp_term::pty::local::random16() + &rapp_term::pty::local::random16();
        match resume::pin(&self.cfg.start, hex) {
            Some((argv, c)) => (argv, Some(c)),
            None => (self.cfg.start.clone(), None),
        }
    }

    /// None when the component is to stop. Only then is anything given up halfway, and never a reply: what was asked
    /// for could still be sent after the switch was answered.
    async fn look(&mut self, ctx: &Ctx) -> Option<()> {
        // At every look until the center service has it.
        if self.old_key.load(Ordering::SeqCst) {
            let clear = json!({"level": "clear", "text": ""});
            if emit(&self.state, "host_clear_old", upgrade::OLD_KEY, clear) {
                self.old_key.store(false, Ordering::SeqCst);
            }
        }
        self.send_share_ask();
        // Asked here first: `term::local` logs a `term.json` it cannot read each time.
        if !term::usable(&self.state) {
            ctx.degraded(plan::TERM_OFF);
            self.seen.clear();
            (self.why, self.settings_why) = (Some(plan::TERM_OFF.into()), Some(plan::TERM_OFF.into()));
            // The service and the component are up: the Host is off its terminal (`term`), from this look on.
            if unless_stopped(ctx, tokio::fs::metadata(&self.cfg.dir)).await?.is_ok_and(|m| m.is_dir()) {
                unless_stopped(ctx, self.keep_books(now(), Some(false), false)).await?;
            }
            return Some(());
        }
        if std::mem::take(&mut self.name_due) {
            self.follow_name(ctx).await?;
        }
        if self.adopt_due {
            self.adopt(ctx).await?;
        }
        let (terms, busy) = unless_stopped(ctx, self.terms()).await?;
        self.seen.clone_from(&terms);
        self.keep_last(&terms);
        self.log_first_in(&terms);
        self.state.host_down.store(plan::down(&self.mem, now()), Ordering::Relaxed);
        let dir_ok = unless_stopped(ctx, tokio::fs::metadata(&self.cfg.dir)).await?.is_ok_and(|m| m.is_dir());
        if let Some(want) = plan::mark(&self.cfg, &terms, busy, self.marked.as_ref(), self.cfg.patrol && dir_ok, &self.mem) {
            let r = unless_stopped(ctx, self.ask(json!({"op": "mark_host", "term": want}), term::ASK_WAIT)).await?;
            if r.is_ok() {
                if let Some(h) = self.state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    h.term = want.clone();
                }
            }
            self.marked = r.is_ok().then_some(want);
            self.ended("host_mark", &r.map(drop));
        }
        if self.cfg.patrol && dir_ok {
            unless_stopped(ctx, self.patrol()).await?;
            unless_stopped(ctx, self.after_upgrade()).await?;
            unless_stopped(ctx, self.boot_wake()).await?;
            self.maze_tick(ctx, &terms).await?;
        } else if dir_ok {
            self.maze_off();
        }
        unless_stopped(ctx, self.update_notice()).await?;
        if dir_ok {
            unless_stopped(ctx, self.cron(ctx)).await?;
            unless_stopped(ctx, self.look_models(ctx)).await?;
            self.onboard_tick(ctx, &terms).await?;
        }
        let at = now();
        self.mem.see(&self.cfg, &terms, busy, dir_ok, at);
        self.look_stuck(ctx, &terms, busy, at).await?;
        self.resume_failed();
        unless_stopped(ctx, self.look_login(&terms, busy)).await?;
        match self.login.now().flatten() {
            None => self.sign_in = SignIn::default(),
            // Its sign-in page: nothing, ever (Return would pick a way to sign in).
            Some(n) if n.menu => self.sign_in.release = None,
            Some(_) => unless_stopped(ctx, self.may_release(at)).await?,
        }
        // Not started, nor its program, while its harness is set to ask for nothing (exec-permission spec §4.10).
        let home = rapp_net::config::user_home().unwrap_or_default();
        let checked = if self.opts.checks { check::check(&self.cfg.start, &self.cfg.dir, &home) } else { Check::Fine };
        let checked = match checked {
            // Its settings were not there to read: the missing directory is what is said.
            Check::Warn(_) if !dir_ok => Check::Fine,
            Check::Warn(_) if !self.osascript_tried => {
                self.osascript_tried = true;
                let dir = self.cfg.dir.clone();
                let r = unless_stopped(ctx, off_thread(move || rapp_patrol::install::deny_osascript(&dir))).await?;
                // What failed names the Host's directory: only that it did goes to the log.
                let ok = matches!(r, Some(Ok(_)));
                self.state.log.event(if ok { Lvl::Info } else { Lvl::Warn }, "host_deny_osascript", json!({"ok": ok, "wrote": matches!(r, Some(Ok(true)))}));
                match ok {
                    true => check::check(&self.cfg.start, &self.cfg.dir, &home),
                    false => Check::Warn(check::osascript_warn()),
                }
            }
            c => c,
        };
        self.told_allow_all(&checked);
        // Before the Host is let go at all in this run: its Claude Code asks before every notemd share.
        if dir_ok && !self.share_ask_looked {
            self.share_ask_looked = true;
            self.share_ask(ctx).await?;
        }
        let blocked = matches!(checked, Check::AllowAll(_));
        self.blocked = blocked;
        // Not while its directory is not there: its disk may not be mounted.
        if dir_ok {
            unless_stopped(ctx, self.keep_books(at, self.mem.present(), blocked)).await?;
        }
        // A Host that waits for a sign-in cannot take a line: what is due waits (a job's line stays queued, a reason to
        // wake it stays in the queue) until it can.
        let signing = matches!(self.login.now(), Some(Some(_)));
        for action in plan::next(&self.cfg, &terms, &self.mem, at) {
            if let Action::Degraded(why) = &action {
                self.note_held(why);
            }
            if blocked && matches!(action, Action::Open | Action::Type { .. } | Action::Nudge { .. }) {
                continue;
            }
            if signing && matches!(action, Action::Push { .. } | Action::Wake { .. }) {
                continue;
            }
            if self.no_open && matches!(action, Action::Open) {
                self.open_put_off = true;
                continue;
            }
            // A terminal of the name before may still be taken up (`adopt`): none is opened until that is known.
            if self.adopt_due && matches!(action, Action::Open) {
                continue;
            }
            if dir_ok && matches!(action, Action::Open) {
                self.share_ask(ctx).await?;
            }
            self.act(ctx, action).await?;
        }
        if signing && self.sign_in.release.is_some() {
            self.try_line(ctx, &terms, busy).await?;
        }
        if self.greet_due && !blocked && !signing && self.mem.present() == Some(true) {
            self.greet(ctx, &terms).await?;
        }
        // Asked again, so that a window that did not open is said now and not at the next look.
        let why = self.login.now().flatten().map(login::why);
        let why = why.or_else(|| {
            plan::next(&self.cfg, &terms, &self.mem, now()).into_iter().find_map(|a| match a {
                Action::Degraded(why) => Some(why),
                _ => None,
            })
        });
        let why = why.or_else(|| self.patrol_why.clone().filter(|_| self.cfg.patrol));
        let why = why.or_else(|| (!self.cron_ok).then(cron_failed));
        let why = why.or_else(|| self.cron_problem.clone());
        // What keeps written settings from taking effect (`apply`).
        let settings = match &checked {
            Check::AllowAll(w) => Some(w.clone()),
            _ => None,
        };
        let settings = settings
            .or_else(|| (!dir_ok).then(|| plan::said(plan::NO_DIR)))
            .or_else(|| self.patrol_why.clone().filter(|_| self.cfg.patrol))
            .or_else(|| (!self.cron_ok).then(cron_failed))
            .or_else(|| self.cron_problem.clone());
        self.settings_why = settings;
        self.why = reason(checked, why);
        match self.why.clone() {
            Some(why) => ctx.degraded(why),
            None => ctx.running(),
        }
        Some(())
    }

    /// The owner hears once that the Host's turn has been at work too long (reliability step 1 §6.2): a 需要你 with how long
    /// and the line it began with, taken back once the turn ends. None when the component is to stop.
    async fn look_stuck(&mut self, ctx: &Ctx, terms: &[TermRow], busy: bool, at: u64) -> Option<()> {
        let row = self.mem.host_term().and_then(|id| terms.iter().find(|r| r.id == id));
        // A look that could not tell says nothing of the turn.
        if row.is_none() && busy {
            return Some(());
        }
        let minutes = match row.and_then(|r| plan::working_for(r, at)) {
            Some(_) => self.stuck_minutes(ctx, at).await?,
            None => self.stuck_read.map_or(rapp_patrol::config::STUCK_MINUTES, |r| r.1),
        };
        let (told, say) = stuck_step(self.stuck_told, row, at, minutes);
        match say {
            StuckSay::Nothing => self.stuck_told = told,
            StuckSay::Clear => {
                if emit(&self.state, "host_stuck_clear", STUCK_KEY, clear_body()) {
                    self.stuck_told = told;
                }
            }
            StuckSay::Tell { mins } => {
                let Some(row) = row else { return Some(()) };
                let since = row.ps.as_ref().map_or(at, |p| p.since);
                let cause = unless_stopped(ctx, stuck::turn_cause(&self.state, &row.id, since)).await?;
                let mut body = stuck_notice(&self.cfg.name, mins, cause.as_deref());
                body["session"] = json!(row.id);
                if emit(&self.state, "host_stuck", STUCK_KEY, body) {
                    self.stuck_told = told;
                }
            }
        }
        Some(())
    }

    /// `stuck_minutes` of the Host's rules, read again at most every [`STUCK_READ`] seconds; the default when there are
    /// none or they cannot be read. None when the component is to stop.
    async fn stuck_minutes(&mut self, ctx: &Ctx, at: u64) -> Option<u64> {
        if let Some((read, m)) = self.stuck_read {
            if read <= at && at - read < STUCK_READ {
                return Some(m);
            }
        }
        let dir = self.cfg.dir.clone();
        let m = unless_stopped(ctx, off_thread(move || Config::load(&dir).map(|c| c.stuck_minutes))).await?;
        let m = m.and_then(Result::ok).unwrap_or(rapp_patrol::config::STUCK_MINUTES);
        self.stuck_read = Some((at, m));
        Some(m)
    }

    /// The maze, once a minute (plan Task 8): gathers, decides, queues the line, gives the Esc; the lines not sent yet
    /// are tried at every look. None when the component is to stop.
    async fn maze_tick(&mut self, ctx: &Ctx, terms: &[TermRow]) -> Option<()> {
        let at = now();
        let dir = self.cfg.dir.clone();
        let mut m = self.maze.take().unwrap_or_else(|| maze::run::Maze::load(&dir));
        let mut save = false;
        if m.due(at) && crate::sink::own_id(&self.state).is_some() {
            let d = dir.clone();
            // rapp-host.json not there or broken: no maze and no wake this minute, not the default share (merge 12-20).
            let rules = off_thread(move || maze::run::rules_at(&d)).await.unwrap_or_else(|| Err("off_thread".into()));
            match m.rules_read(rules.is_ok()) {
                Some(false) => self.state.log.event(Lvl::Warn, "maze_rules", json!({"ok": false, "why": rules.as_ref().err()})),
                Some(true) => self.state.log.event(Lvl::Info, "maze_rules", json!({"ok": true})),
                None => {}
            }
            // Quota off and nothing under way: nothing to decide, nothing to ask anybody.
            if let Ok(rules) = rules {
                if rules.share > 0 || m.inside() {
                    save |= self.maze_decide(ctx, &mut m, &rules, terms, at).await?;
                }
            }
        }
        while let Some(line) = m.file.unsent.first().cloned() {
            match self.deliver(ctx, &line, &|| None, false, false, false).await? {
                // Went, or may have: never twice.
                Ok(_) | Err((_, true)) => {
                    m.line_sent(&line, now());
                    save = true;
                }
                Err((_, false)) => break,
            }
        }
        if save {
            let file = m.file.clone();
            let ok = off_thread(move || maze::run::save_file(&dir, &file)).await.is_some_and(|r| r.is_ok());
            if !ok {
                self.state.log.event(Lvl::Warn, "maze_save", json!({"ok": false}));
            }
        }
        self.maze = Some(m);
        Some(())
    }

    /// The onboarding of this device's Host (onboard spec R5.2, R5.6), at most every [`ONBOARD_EVERY`] and only while it
    /// has its terminal: the lines that wait for it, and the nudge after an hour with no word from it. None when the
    /// component is to stop.
    async fn onboard_tick(&mut self, ctx: &Ctx, terms: &[TermRow]) -> Option<()> {
        if self.onboard_at.is_some_and(|t| t.elapsed() < ONBOARD_EVERY) {
            return Some(());
        }
        let Some(term) = terms.iter().find(|r| r.host_agent).map(|r| r.id.clone()) else { return Some(()) };
        let (Some(me), Some(d)) = (crate::sink::own_id(&self.state), crate::center_doc::dest(&self.state)) else { return Some(()) };
        self.onboard_at = Some(Instant::now());
        // Each line claimed before it is sent: one that went but was not written off is not sent again.
        while let Some(line) = onboard::claim(&d, &me, rapp_net::audit::now_ms()).await {
            match self.deliver(ctx, &line, &|| None, false, false, false).await? {
                // Went, or may have: never twice.
                Ok(_) | Err((_, true)) => {
                    if !onboard::delivered(&d, &me, &line, rapp_net::audit::now_ms()).await {
                        return Some(());
                    }
                }
                Err((_, false)) => {
                    onboard::unclaim(&d, &me, &line).await;
                    return Some(());
                }
            }
        }
        let state = self.state.clone();
        let nudge = onboard::nudge(&d, &onboard::Live { state: &state, me: me.clone() }, &me, rapp_net::audit::now_ms()).await;
        if let Some(mut body) = nudge {
            body["session"] = json!(term);
            emit(&self.state, "host_onboard_nudge", &rapp_patrol::onboard::key(&me), body);
        }
        Some(())
    }

    /// This minute's decision for `m`, its lines queued and its Esc given; whether `maze.json` is to be saved. None when
    /// the component is to stop.
    async fn maze_decide(&mut self, ctx: &Ctx, m: &mut maze::run::Maze, rules: &rapp_patrol::config::MazeRules, terms: &[TermRow], at: u64) -> Option<bool> {
        let dir = self.cfg.dir.clone();
        let (from, local) = maze::run::share_now(at);
        let mut save = m.roll(from);
        let program = self.cfg.start.first().map(|p| rapp_term::gate::split::prog_name(p).to_ascii_lowercase()).unwrap_or_default();
        let spans = m.spans_now(at);
        let g = unless_stopped(ctx, maze::run::gather(&self.state, &dir, rules, &spans, &program, at, local)).await?;
        if let Some(o) = g.owner_last.filter(|_| g.owner_read) {
            save |= m.note_owner(local + chrono::Duration::seconds(o as i64 - at as i64));
        }
        let row = terms.iter().find(|r| r.host_agent);
        let working = row.and_then(|r| r.ps.as_ref()).filter(|p| p.state == "working");
        // At work in the maze is not new work; lines waiting for it are.
        let waiting = self.mem.wake.is_some() || !self.mem.lines.is_empty() || self.state.host_queue.len() > 0;
        let i = maze::decide::Inputs {
            now: at,
            local,
            roles: g.roles.as_ref(),
            rules,
            host_busy: waiting || (working.is_some() && !m.inside()),
            awake: &g.awake,
            owner_last: g.owner_last,
            owner_read: g.owner_read,
            quota: g.budget.maze,
            used: g.used,
        };
        let host = row.map(|r| maze::run::HostTerm { id: r.id.clone(), working_since: working.map(|p| p.since), claude: self.claude_host() });
        m.look = g.look;
        for out in m.tick(&i, host.as_ref()) {
            match out {
                maze::run::Out::Line { key, log, .. } => {
                    let what = match key {
                        "maze" => "maze_start",
                        "look" => "maze_look",
                        _ => "maze_up",
                    };
                    self.state.log.event(Lvl::Info, what, log);
                }
                maze::run::Out::Esc(term) => {
                    let say = json!({"op": "say", "here": "", "term": term, "text": "", "enter": false, "keys": ["Esc"]});
                    let r = unless_stopped(ctx, self.ask(say, term::ASK_WAIT)).await?;
                    self.state.log.event(Lvl::Info, "maze_esc", json!({"ok": r.is_ok()}));
                }
                maze::run::Out::Late => self.state.log.event(Lvl::Info, "maze_wrap_late", json!({})),
                maze::run::Out::Save => save = true,
            }
        }
        // Every Monday the dream window follows the owner's last 14 days (plan Task 9).
        let today = local.date();
        if maze::adapt::adapt_due(today, m.file.adapted_on.as_deref(), rules.dream.adapt) {
            let window = maze::adapt::sleep_of(&maze::run::days_of(&m.file), today).map(|s| maze::adapt::window_of(&s));
            let done = match window {
                Some(w) if w.0 != w.1 && w != (rules.dream.start, rules.dream.end) => {
                    let d = dir.clone();
                    match off_thread(move || maze::adapt::write_window(&d, w, today)).await {
                        Some(Ok(true)) => {
                            self.state.log.event(Lvl::Info, "maze_adapt", json!({"ok": true}));
                            true
                        }
                        // Changed meanwhile, or the disk is slow: the next minute.
                        Some(Ok(false)) | None => false,
                        Some(Err(_)) => {
                            self.state.log.event(Lvl::Warn, "maze_adapt", json!({"ok": false}));
                            true
                        }
                    }
                }
                _ => true,
            };
            if done {
                m.file.adapted_on = Some(today.format("%Y-%m-%d").to_string());
                save = true;
            }
        }
        // What host_get shows while it is fresh (review 8).
        *self.state.maze_view.lock().unwrap_or_else(|e| e.into_inner()) = Some((at, maze::run::view(&m.file, &g, today)));
        Some(save)
    }

    /// The patrol is off (or the directory gone): a maze under way ends without a word (review 6).
    fn maze_off(&mut self) {
        let dir = self.cfg.dir.clone();
        let m = self.maze.get_or_insert_with(|| maze::run::Maze::load(&dir));
        if m.reset(now()) {
            self.state.log.event(Lvl::Info, "maze_reset", json!({}));
            if maze::run::save_file(&dir, &m.file).is_err() {
                self.state.log.event(Lvl::Warn, "maze_save", json!({"ok": false}));
            }
        }
    }

    /// Attendance at this look, and the ledger when it is due (`Books::look`). `held_off`: the start check did not pass.
    async fn keep_books(&mut self, now: u64, present: Option<bool>, held_off: bool) {
        let (state, dir, books) = (self.state.clone(), self.cfg.dir.clone(), self.books.clone());
        let round = std::mem::take(&mut self.round_done);
        let r = off_thread(move || {
            // One still at it, on a disk that hangs: this look is left out.
            let mut b = match books.try_lock() {
                Ok(b) => b,
                Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
                Err(std::sync::TryLockError::WouldBlock) => return Err(String::new()),
            };
            let ai_on = state.components.is_on(crate::ai_usage::ID);
            b.look(state.ai_usage.as_deref(), ai_on, state.started_at, &dir, now, present, held_off, round)
        })
        .await;
        // What failed names the Host's directory: only that it did goes to the log.
        let ok = matches!(r, Some(Ok(())));
        if ok != self.books_ok {
            self.books_ok = ok;
            self.state.log.event(if ok { Lvl::Info } else { Lvl::Warn }, "host_books", json!({"ok": ok}));
        }
    }

    /// name-line: the profile renamed (in the settings page, or its file by hand), the Host's terminal takes the new name,
    /// on one line (`rapp_patrol::profile::follow`): the circle and `rapp host send` go by the terminal's name. The
    /// terminal is renamed first, then the settings keep the name, which starts the component again: the new run finds
    /// its terminal by the new name. Settings that cannot be saved put the terminal's old name back. None when the
    /// component is to stop (as it is when the settings were taken).
    async fn follow_name(&mut self, ctx: &Ctx) -> Option<()> {
        use rapp_patrol::profile::{follow, followed, Follow};
        let (dir, now) = (self.cfg.dir.clone(), self.cfg.name.clone());
        let Some(f) = unless_stopped(ctx, off_thread(move || follow(&dir, &now))).await? else { return Some(()) };
        let name = match f {
            Follow::Same => return Some(()),
            Follow::Seen(p) => {
                let dir = self.cfg.dir.clone();
                if !matches!(unless_stopped(ctx, off_thread(move || followed(&dir, &p))).await?, Some(Ok(()))) {
                    self.state.log.event(Lvl::Warn, "host_name_kept", json!({}));
                }
                return Some(());
            }
            Follow::Rename(n) => n,
        };
        let (terms, busy) = unless_stopped(ctx, self.terms()).await?;
        if busy && terms.is_empty() {
            // Its terminal may be the one that did not answer: after the next round.
            return Some(());
        }
        let rename = |term: &str, to: &str| json!({"op": "rename", "term": term, "name": to});
        let mut done = Vec::new();
        for t in &terms {
            match unless_stopped(ctx, self.ask(rename(&t.id, &name), term::ASK_WAIT)).await? {
                Ok(_) => done.push(t.id.clone()),
                Err(_) => break,
            }
        }
        let renamed = done.len() == terms.len();
        if renamed {
            let old = std::mem::replace(&mut self.cfg.name, name.clone());
            if let Some(h) = self.state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                h.name.clone_from(&name);
            }
            let (state, dir, to, n) = (self.state.clone(), self.cfg.dir.clone(), name.clone(), done.len());
            let (tx, rx) = oneshot::channel();
            // Saved from a task of its own: the settings taken stop this run, which then cannot wait for the answer.
            tokio::spawn(async move {
                let list = state.components.list_json();
                let item = list.as_array().into_iter().flatten().find(|c| c["id"] == "host").cloned().unwrap_or_default();
                let mut config = item["config"].clone();
                let out = if config.is_object() {
                    config["name"] = json!(to);
                    state.components.set(&state, "host", None, Some(config), item["rev"].as_u64(), json!({"via": "profile_name"})).await
                } else {
                    json!({"ok": false})
                };
                let ok = out["ok"] == true;
                if ok && !matches!(off_thread(move || followed(&dir, &to)).await, Some(Ok(()))) {
                    state.log.event(Lvl::Warn, "host_name_kept", json!({}));
                }
                state.log.event(if ok { Lvl::Info } else { Lvl::Warn }, "host_term_name", json!({"ok": ok, "terms": n}));
                let _ = tx.send(ok);
            });
            if unless_stopped(ctx, rx).await? == Ok(true) {
                return Some(());
            }
            self.cfg.name = old;
            if let Some(h) = self.state.host_now.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                h.name.clone_from(&self.cfg.name);
            }
        } else {
            self.state.log.event(Lvl::Warn, "host_term_name", json!({"ok": false, "terms": done.len()}));
        }
        // Not all of it: the terminals renamed take the old name again, to be found by it; tried again after a round.
        for id in terms.iter().map(|t| &t.id).filter(|id| renamed || done.contains(id)) {
            let _ = unless_stopped(ctx, self.ask(rename(id, &self.cfg.name), term::ASK_WAIT)).await?;
        }
        Some(())
    }

    /// The terminals with the Host's name, and whether there may be one more.
    async fn terms(&self) -> (Vec<TermRow>, bool) {
        self.named(&self.cfg.name).await
    }

    /// The terminals called `name`, and whether there may be one more.
    async fn named(&self, name: &str) -> (Vec<TermRow>, bool) {
        let answer = self.ask(json!({"op": "named", "name": name}), term::ASK_WAIT).await;
        let rows = answer.ok().and_then(|v| Some((serde_json::from_value(v["terms"].clone()).ok()?, v["busy"] == true)));
        rows.unwrap_or((Vec::new(), true))
    }

    /// host-rename-fix: settings that gave the Host's terminal a new name (an app from before this fix wrote it straight
    /// into them) start a run that finds no terminal by it. The one the runs before saw, there still with its old name and
    /// in the same directory, takes the new name, as `follow_name` renames it, and no second one is opened; when that
    /// fails, one is opened as before. Once a run, or again at the next look while a holder does not answer. None when
    /// the component is to stop.
    async fn adopt(&mut self, ctx: &Ctx) -> Option<()> {
        let last = self.last_term.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let Some(last) = last.filter(|l| l.name != self.cfg.name && l.dir == self.cfg.dir) else {
            self.adopt_due = false;
            return Some(());
        };
        let (now, busy) = unless_stopped(ctx, self.terms()).await?;
        let (old, old_busy) = unless_stopped(ctx, self.named(&last.name)).await?;
        if busy || (old_busy && old.is_empty()) {
            return Some(());
        }
        self.adopt_due = false;
        if !now.is_empty() || !old.iter().any(|t| t.id == last.term) {
            return Some(());
        }
        let rename = json!({"op": "rename", "term": last.term, "name": self.cfg.name});
        let r = unless_stopped(ctx, self.ask(rename, term::ASK_WAIT)).await?;
        if r.is_ok() {
            *self.last_term.lock().unwrap_or_else(|e| e.into_inner()) = Some(Seen { name: self.cfg.name.clone(), ..last });
        }
        // Neither name goes to the log: only whether it worked.
        self.state.log.event(if r.is_ok() { Lvl::Info } else { Lvl::Warn }, "host_term_adopt", json!({"ok": r.is_ok()}));
        Some(())
    }

    /// The Host's terminal at this look, for the next run (`adopt`): the one of its name, or of them the one marked as
    /// the Host's.
    fn keep_last(&self, terms: &[TermRow]) {
        let marked = self.marked.clone().flatten();
        let one = match terms {
            [t] => Some(t),
            _ => terms.iter().find(|t| marked.as_ref() == Some(&t.id)),
        };
        if let Some(t) = one {
            let seen = Seen { name: self.cfg.name.clone(), dir: self.cfg.dir.clone(), term: t.id.clone() };
            *self.last_term.lock().unwrap_or_else(|e| e.into_inner()) = Some(seen);
        }
    }

    /// For a while (host-rename-fix): what the window of each terminal of the Host's name sent by itself in its first
    /// seconds, by kind, logged once (`host_first_input`).
    fn log_first_in(&mut self, terms: &[TermRow]) {
        let mut told = self.first_in_told.lock().unwrap_or_else(|e| e.into_inner());
        for t in terms {
            let Some(f) = &t.first_in else { continue };
            if told.contains(&t.id) {
                continue;
            }
            // The newest few: a Host's terminals are not many.
            if told.len() >= FIRST_IN_KEPT {
                told.remove(0);
            }
            told.push(t.id.clone());
            self.state.log.event(Lvl::Info, "host_first_input", json!({"before": f["before"], "after": f["after"]}));
        }
    }

    /// The start command held for what is in the command line, or an old terminal: logged the first time in a run, by
    /// its code only (`host_type_held`).
    fn note_held(&mut self, why: &Why) {
        const HELD: [&str; 2] = ["comp_line_not_empty", "comp_old_terminal"];
        let Some(code) = why.say_codes.iter().find_map(|c| HELD.into_iter().find(|h| *h == c.code)) else { return };
        if !self.held_told.contains(&code) {
            self.held_told.push(code);
            self.state.log.event(Lvl::Info, "host_type_held", json!({"code": code}));
        }
    }

    /// None when the component is to stop and this was not done.
    async fn act(&mut self, ctx: &Ctx, action: Action) -> Option<()> {
        match action {
            Action::Open => {
                // It can take most of a minute.
                let r = unless_stopped(ctx, self.open()).await?;
                if r.is_ok() {
                    self.soon = AFTER_OPEN.map(|d| Instant::now() + d).into();
                }
                self.ended("host_open", &r);
                self.mem.opened(r, now());
            }
            Action::Type { term } => {
                let asked = now();
                let (start, convo) = self.start_words();
                // The shell in front (`plan::at_shell` types only then): on Windows its words are written for it.
                let shell = self.seen.iter().find(|t| t.id == term).and_then(|t| t.fg.clone());
                let text = self.cfg.line_of(&start, shell.as_deref());
                let r = self.reply(ctx, json!({"term": term, "text": text, "when": "prompt"})).await?;
                self.ended("host_type", &r);
                let sent = plan::maybe_sent(&r);
                self.mem.typed(r, asked, now());
                if let Some(c) = convo.filter(|_| sent) {
                    if self.resume.as_ref() == Some(&c) {
                        self.resume_typed = Some(self.mem.start_fails());
                    }
                    // Where 重新上岗 finds it: what it says is the Host's, so it is not logged.
                    let dir = self.cfg.dir.clone();
                    if !matches!(off_thread(move || save_convo(&dir, &c)).await, Some(Ok(()))) {
                        self.state.log.event(Lvl::Warn, "host_convo_kept", json!({}));
                    }
                }
            }
            Action::Nudge { term } => {
                let page = unless_stopped(ctx, self.ask(json!({"op": "read", "term": term}), term::ASK_WAIT)).await?;
                let empty = page.as_ref().is_ok_and(plan::shell_line_empty);
                let asked = now();
                let sent = match empty {
                    true => Some(self.reply(ctx, json!({"term": term})).await?),
                    false => None,
                };
                match empty {
                    true => self.mem.nudged(sent.as_ref().filter(|r| plan::maybe_sent(r)).map(|_| (asked, now()))),
                    // A shell still starting: again at the next look.
                    false => self.mem.nudge_missed(asked),
                }
                self.state.log.event(Lvl::Info, "host_nudge", json!({"empty": empty, "ok": sent.as_ref().map(Result::is_ok)}));
                if sent.as_ref().is_some_and(Result::is_ok) {
                    // The new prompt is there in a moment: the start command goes then, not at the next tick.
                    let at = Instant::now() + NUDGE_LOOK;
                    let i = self.soon.partition_point(|t| *t <= at);
                    self.soon.insert(i, at);
                }
            }
            Action::Push { term, seq } => {
                let asked = now();
                let Some(text) = self.mem.lines.front().map(|(_, t)| t.clone()) else { return Some(()) };
                let mut r = self.reply(ctx, json!({"term": term, "text": text, "seq": seq})).await?;
                if r.as_ref().is_err_and(|e| e == plan::TYPED) {
                    r = self.push_to_empty_box(ctx, &term, &text).await?;
                }
                self.ended("host_push", &r);
                let sent = self.mem.line_sent(r, asked, now());
                // The line about written settings (`apply`): no job's.
                if sent.as_deref() == Some("") {
                    self.reread.clear();
                    self.keep_reread().await;
                }
                if let Some(id) = sent.filter(|id| !id.is_empty()) {
                    let dir = self.cfg.dir.clone();
                    let (at, ended) = (self.cron_ms(asked as i64 * 1000), self.cron_ms(cron::now_ms()));
                    let ran = cron::Ran { id, ok: true, started_ms: at, ended_ms: ended, exit: None, summary: None, how: None };
                    if !matches!(off_thread(move || cron::finished(&dir, &ran, true)).await, Some(Ok(_))) {
                        self.state.log.event(Lvl::Warn, "host_cron_record", json!({}));
                    }
                }
            }
            Action::Wake { term, seq } => {
                let asked = now();
                let Some(text) = self.mem.wake.clone() else { return Some(()) };
                let mut r = self.reply(ctx, json!({"term": term, "text": text, "seq": seq})).await?;
                if r.as_ref().is_err_and(|e| e == plan::TYPED) {
                    r = self.push_to_empty_box(ctx, &term, &text).await?;
                }
                self.ended("host_wake", &r);
                if plan::maybe_sent(&r) {
                    let (dir, n) = (self.cfg.dir.clone(), self.wake_n);
                    if !matches!(off_thread(move || round::take_wakes(&dir, n)).await, Some(Ok(()))) {
                        self.state.log.event(Lvl::Warn, "host_wake_kept", json!({}));
                    }
                    (self.mem.wake, self.wake_n) = (None, 0);
                    if std::mem::take(&mut self.wake_noted) {
                        let dir = self.cfg.dir.clone();
                        let _ = off_thread(move || rapp_patrol::install::clear_refreshed_note(&dir)).await;
                        self.skills_note = None;
                    }
                }
                self.mem.pushed(r, asked, now());
            }
            Action::Remind { term } => {
                let text = remind_text(&self.cfg.name);
                let mut body = json!({"level": "ask", "text": text, "session": term});
                put_text_code(&mut body, &Coded::new(REMIND_CODE, json!({"name": self.cfg.name})), None);
                if self.emit("host_remind", body) {
                    self.mem.reminded();
                }
            }
            Action::Clear => self.clear(),
            // `look` shows it.
            Action::Degraded(_) => {}
        }
        Some(())
    }

    async fn open(&self) -> Result<(), String> {
        // On macOS rapp-term would only see that no window came.
        if !self.has_desktop().await {
            return Err(launch::NO_DESKTOP.into());
        }
        let req = json!({"op": "open_named", "name": self.cfg.name, "cwd": self.cfg.dir});
        self.ask(req, term::RESTORE_WAIT_PER_KEY).await.map(drop)
    }

    /// True also when the system does not say: rapp-term then finds out.
    async fn has_desktop(&self) -> bool {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let desktop = self.opts.desktop;
        // Not `spawn_blocking`: one that hangs would keep the service from ending.
        let _ = std::thread::Builder::new().name("host-desktop".into()).spawn(move || tx.send(desktop()));
        !matches!(tokio::time::timeout(DESKTOP_WAIT, rx).await, Ok(Ok(false)))
    }

    /// The line `text`, when it was refused for what was typed: typing that was deleted, or a menu that was left, changes
    /// no status, and would hold the patrols up for ever. So it goes if the screen shows that nothing is in the input
    /// box. Somebody who types just between the look and the patrol gets both in one line; none did for
    /// `Waits::others`. Else the refusal stays. None as for `reply`.
    async fn push_to_empty_box(&self, ctx: &Ctx, term: &str, text: &str) -> Option<Result<(), String>> {
        Some(self.say_to_empty_box(ctx, term, text).await?.map(drop))
    }

    /// `push_to_empty_box`, with the status the line went to.
    async fn say_to_empty_box(&self, ctx: &Ctx, term: &str, text: &str) -> Option<Result<Option<u64>, String>> {
        let page = unless_stopped(ctx, self.ask(json!({"op": "read", "term": term}), term::ASK_WAIT)).await?;
        let Some(seq) = page.ok().and_then(|p| plan::empty_box(&p)) else { return Some(Err(plan::TYPED.into())) };
        // `here` is for answers only.
        let say = json!({"op": "say", "here": "", "term": term, "text": text, "enter": true, "seq": seq});
        Some(self.send(ctx, say).await?.map(|()| Some(seq)).map_err(plan::say_error))
    }

    /// The Host's first line after `host_init` (`settings::greet_path`), once it is there: sent as the line of `say` is,
    /// and deleted only once it went. None when the component is to stop.
    async fn greet(&mut self, ctx: &Ctx, terms: &[TermRow]) -> Option<()> {
        let path = super::settings::greet_path(&self.cfg.dir);
        let p = path.clone();
        // A disk that hangs: the next look.
        let Some(text) = unless_stopped(ctx, off_thread(move || std::fs::read_to_string(p).ok())).await? else { return Some(()) };
        let Some(text) = text.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) else {
            self.greet_due = false;
            return Some(());
        };
        let Some((term, seq)) = plan::greet_to(&self.cfg, terms) else { return Some(()) };
        let asked = now();
        let r = self.reply(ctx, json!({"term": term, "text": text, "seq": seq})).await?;
        self.ended("host_greet", &r);
        let sent = r.is_ok();
        self.mem.pushed(r, asked, now());
        if sent {
            self.greet_due = false;
            if !matches!(off_thread(move || std::fs::remove_file(path)).await, Some(Ok(()))) {
                self.state.log.event(Lvl::Warn, "host_greet_kept", json!({}));
            }
        }
        Some(())
    }

    /// `what` and Return, to a terminal. None as for `send`.
    async fn reply(&self, ctx: &Ctx, mut what: Value) -> Option<Result<(), String>> {
        (what["op"], what["enter"]) = (json!("reply"), json!(true));
        self.send(ctx, what).await
    }

    /// A request that sends something to a terminal. None when the component is to stop: nothing was asked for. One
    /// under way then still has `LAST_REPLY` to end.
    async fn send(&self, ctx: &Ctx, what: Value) -> Option<Result<(), String>> {
        Some(self.send_for(ctx, what).await?.map(drop))
    }

    /// `send`, with rapp-term's answer.
    async fn send_for(&self, ctx: &Ctx, what: Value) -> Option<Result<Value, String>> {
        if ctx.is_stopped() {
            return None;
        }
        let ask = self.ask(what, term::ASK_WAIT);
        tokio::pin!(ask);
        let r = match unless_stopped(ctx, &mut ask).await {
            Some(r) => r,
            None => tokio::time::timeout(LAST_REPLY, ask).await.unwrap_or_else(|_| Err("stopped".into())),
        };
        Some(r)
    }

    /// `rapp host send` (host-send spec §4): `line` to the Host's terminal (the one marked as the Host Agent's), now, if
    /// `plan::can_send` lets it and nobody is typing ([`Host::deliver`]); the answer for `send::here_unless`, with the
    /// status it went to when that is known (`TYPED`: it goes into the queue). A line asked for `until` is not sent later:
    /// whoever asked has been told it was not; nor once `left`: nobody waits for it. `behind`: lines wait in the queue,
    /// so it is only told whether it may go behind them. None when the component is to stop.
    #[allow(clippy::too_many_arguments)]
    async fn host_send(&mut self, ctx: &Ctx, line: &str, until: Instant, left: &AtomicBool, behind: bool, external: bool, queue: bool) -> Option<Value> {
        if Instant::now() >= until {
            return Some(rapp_net::line::err(send::BUSY));
        }
        if left.load(Ordering::Relaxed) {
            return Some(rapp_net::line::err(send::LEFT));
        }
        // Whoever asked waits so long for the answer: none is begun after that, and it is not sent.
        let stop = || match left.load(Ordering::Relaxed) {
            true => Some(send::LEFT),
            false => send::too_late(until, Instant::now()).then_some(send::BUSY),
        };
        Some(match self.deliver(ctx, line, &stop, behind, external, queue).await? {
            Ok((term, seq, how)) => json!({"ok": true, "term": term, "seq": seq, "how": how.word()}),
            // At work: how long, and the line the turn began with (reliability step 1 §6.2).
            Err((e, _)) if e == plan::WORKING => {
                let at = now();
                let row = self.refused_at_work.take();
                let Some((row, secs)) = row.and_then(|r| plan::working_for(&r, at).map(|s| (r, s))) else { return Some(rapp_net::line::err(&e)) };
                let since = row.ps.as_ref().map_or(at, |p| p.since);
                let on = unless_stopped(ctx, stuck::turn_cause(&self.state, &row.id, since)).await?;
                send::at_work(secs, on)
            }
            Err((e, _)) => rapp_net::line::err(&e),
        })
    }

    /// The first line of `rapp host send`'s queue (SF-261217-03) to the Host, once nobody types; lines whose time is
    /// over are given up. One that may have gone is never sent again. None when the component is to stop.
    async fn drain(&mut self, ctx: &Ctx) -> Option<()> {
        send::expire(&self.state, Instant::now());
        // A line held for the end of a turn goes to the terminal it was held in, or nowhere.
        send::void_moved(&self.state);
        let Some((id, line, external, queue)) = self.state.host_queue.head() else { return Some(()) };
        match self.deliver(ctx, &line, &|| None, false, external, queue).await? {
            Ok((term, ..)) => send::delivered(&self.state, id, &term, send::SENT),
            Err((_, true)) => send::delivered(&self.state, id, "", send::UNSURE),
            // Asked for behind the turn, and its program has no way for that: held for the end of the turn from now on.
            Err((e, false)) if queue && e == plan::WORKING => send::hold_for_turn(&self.state, id),
            // It waits on: still typing, at work, at a question, or not there now.
            Err((_, false)) => {}
        }
        Some(())
    }

    /// `say` to a terminal: the status it went to; a question that came meanwhile is `plan::BLOCKED`. None as for `send`.
    async fn say_it(&self, ctx: &Ctx, say: Value) -> Option<Result<Option<u64>, String>> {
        Some(match self.send_for(ctx, say).await? {
            Ok(v) => Ok(v["seq"].as_u64()),
            Err(e) if e == rapp_term::serve::commands::code::ASKING => Err(plan::BLOCKED.to_string()),
            Err(e) => Err(e),
        })
    }

    /// Sends `line` to the Host's terminal: when `plan::can_send` lets it (keys of the last `Waits::keys` are somebody
    /// typing, `TYPED`), and the screen shows no half line in its input box (`TYPED` too). A screen that cannot tell
    /// holds nothing up. rapp-term looks at the keys once more as it sends. `stop`: why it is not to be begun after all,
    /// asked before each step. `dry`: only whether it would go (`send::BEHIND`). `external`: it comes from a card marked 外部风险,
    /// and the Host's terminal is in an external round from just before it goes (external-risk card spec §6). The terminal and
    /// the status it went to; else why not, and whether it may have gone all the same. `queue`: it is to wait for the turn
    /// the Host is at (`plan::can_send`); with how it went. None when the component is to stop.
    #[allow(clippy::type_complexity)]
    async fn deliver(
        &mut self,
        ctx: &Ctx,
        line: &str,
        stop: &(dyn Fn() -> Option<&'static str> + Sync),
        dry: bool,
        external: bool,
        queue: bool,
    ) -> Option<Result<(String, Option<u64>, plan::SendHow), (String, bool)>> {
        let (terms, busy) = unless_stopped(ctx, self.terms()).await?;
        // A look that could not tell is no answer that there is no Host.
        self.refused_at_work = None;
        let Some(row) = terms.into_iter().find(|r| r.host_agent) else { return Some(Err((send::no_row(busy).into(), false))) };
        let asked = now();
        // Antigravity's keys follow its setting, read here, where it runs: only when it is the one at work.
        let agy = match row.ps.as_ref().is_some_and(|p| p.app.as_deref() == Some(plan::AGY)) {
            true => check::agy_queued(&self.cfg.start, &self.cfg.dir, &rapp_net::config::user_home().unwrap_or_default()),
            false => plan::AgyQueued::Unknown,
        };
        let how = match plan::can_send(&row, &self.mem, asked, queue, agy) {
            Ok(how) => how,
            Err(e) => {
                self.ended("host_send", &Err(e.into()));
                if e == plan::WORKING {
                    self.refused_at_work = Some(row);
                }
                return Some(Err((e.into(), false)));
            }
        };
        if let Some(why) = stop() {
            return Some(Err((why.into(), false)));
        }
        // Half a line in its box: somebody is typing, and it is not sent over it.
        let page = unless_stopped(ctx, self.ask(json!({"op": "read", "term": row.id}), term::ASK_WAIT)).await?;
        if page.as_ref().ok().and_then(plan::draft) == Some(true) {
            self.ended("host_send", &Err(plan::TYPED.into()));
            return Some(Err((plan::TYPED.into(), false)));
        }
        if dry {
            return Some(Err((send::BEHIND.into(), false)));
        }
        // The look took a while.
        if let Some(why) = stop() {
            return Some(Err((why.into(), false)));
        }
        // Keys that come between the look and the send: rapp-term refuses it then. Not for the component's own.
        let quiet = (!row.input.is_some_and(|t| self.mem.is_own(t))).then(|| self.opts.waits.keys.saturating_mul(1000));
        let mut say = json!({"op": "say", "here": "", "term": row.id, "text": line, "enter": true, "quiet_ms": quiet});
        if external {
            // A `say` begins the round itself, before its words go in; a `reply` does not, so it is begun here first. Begun for
            // a line that then does not go, it is over once the Host rests (or in 30 s): stricter for a while, never looser.
            say["external"] = json!(true);
            let begun = unless_stopped(ctx, self.ask(json!({"op": "external_round", "term": row.id}), term::ASK_WAIT)).await?;
            if !begun.as_ref().is_ok_and(|v| v["ok"] == true) {
                self.ended("host_send", &Err("external round".into()));
                return Some(Err((send::BUSY.into(), false)));
            }
        }
        let r = match how {
            // Free: as a wake goes, if the status is still the one on the screen just read (its number has the shell's
            // part, which the list's has not). Without that page, as a wake goes, by the list's.
            plan::SendHow::Reply { seq } => match page.as_ref().ok().and_then(|p| p["st"]["seq"].as_u64()) {
                Some(now_seq) => {
                    say["seq"] = json!(now_seq);
                    // The status it went to, as the component counts them (the list's).
                    self.say_it(ctx, say).await?.map(|_| Some(seq))
                }
                None => self.reply(ctx, json!({"term": row.id, "text": line, "seq": seq})).await?.map(|()| Some(seq)),
            },
            // At work: its status changes too fast to send for one. The words, then the keys its program takes them with.
            plan::SendHow::Say(keys) | plan::SendHow::Queue(keys) => self.say_it(ctx, keyed(say, keys)).await?,
        };
        let ended = r.as_ref().map(drop).map_err(Clone::clone);
        self.ended("host_send", &ended);
        let maybe = plan::maybe_sent(&ended) && !ended.as_ref().is_err_and(|e| e == plan::BLOCKED);
        if maybe {
            self.mem.own_input(asked, now(), r.as_ref().ok().copied().flatten());
        }
        Some(r.map(|seq| (row.id, seq, how)).map_err(|e| (e, maybe)))
    }

    /// A look at the Host's screen for a sign-in its AI tool wants (host-component spec, AI 工具要重新登录), while it is
    /// not at work; then the user is told once, or it is taken back: also once the Host runs a program whose screen is
    /// not read, or has no terminal. A 小弟's is the Host's to tell.
    async fn look_login(&mut self, terms: &[TermRow], busy: bool) {
        let program = self.cfg.start.first().map(String::as_str).unwrap_or_default();
        if !login::watched(program) {
            self.login.none();
        } else {
            self.sign_in.error_at_rest = false;
            let seen = match plan::at_rest(&self.cfg, terms, busy) {
                plan::Rest::At(row) => {
                    let page = self.ask(json!({"op": "read", "term": row.id}), term::ASK_WAIT).await;
                    let seen = page.as_ref().ok().and_then(|p| p["text"].as_str().map(|t| login::need(program, t)));
                    // Its error, and an empty box under it: a line typed now goes where the user's would.
                    let empty = page.as_ref().is_ok_and(|p| plan::empty_box(p).is_some());
                    self.sign_in.error_at_rest = empty && matches!(seen, Some(Some(n)) if !n.menu);
                    seen
                }
                plan::Rest::Gone => Some(None),
                plan::Rest::Unsure => None,
            };
            self.login.look(seen);
        }
        let Some(now) = self.login.now() else { return };
        let device = self.state.own_name.name.get();
        let want = now.map(|n| login::ask_text(&device, n));
        if relogin_told(&self.relogin, &self.state).as_ref() == Some(&want) {
            return;
        }
        let sent = match &want {
            Some(text) => {
                let mut body = json!({"level": "ask", "text": text});
                if let Some(n) = now {
                    put_text_code(&mut body, &login::ask_code(&device), Some(&login::why(n)));
                }
                if let Some(s) = self.marked.clone().flatten() {
                    body["session"] = json!(s);
                }
                emit(&self.state, "host_relogin", RELOGIN_KEY, body)
            }
            None => emit(&self.state, "host_relogin_clear", RELOGIN_KEY, clear_body()),
        };
        if sent {
            set_relogin_told(&self.relogin, &self.state, want);
        }
    }

    /// While the Host waits for a sign-in (not at its sign-in page): whether to try it with `TRY_LINE` now. Its tool's
    /// status command says yes (asked every `STATUS_MINUTES`); without one that can tell, the screen: its error the last
    /// thing on it and the input box empty. The first try at once, the next `TRY_MINUTES` after the last.
    async fn may_release(&mut self, at: u64) {
        if self.sign_in.release.is_some() {
            return;
        }
        let minute = self.opts.minute;
        let due = self.sign_in.tried_at.is_none_or(|t| at >= t.saturating_add(TRY_MINUTES.saturating_mul(minute)));
        let program = self.cfg.start.first().cloned().unwrap_or_default();
        if let Some(args) = login::status_args(&program) {
            if self.sign_in.status_at.is_some_and(|t| at < t.saturating_add(STATUS_MINUTES.saturating_mul(minute))) {
                return;
            }
            self.sign_in.status_at = Some(at);
            let home = self.opts.home.clone().or_else(rapp_net::config::user_home).unwrap_or_default();
            match signed_in(&program, args, &home).await {
                Some(true) => {
                    if due {
                        self.sign_in.release = Some(Release::Status);
                    }
                    return;
                }
                Some(false) => return,
                None => {}
            }
        }
        if self.sign_in.error_at_rest && due {
            self.sign_in.release = Some(Release::Screen);
        }
    }

    /// The bare `TRY_LINE`, to a Host that may be signed in again: what it answers puts the old error out of sight, or
    /// shows it again. None when the component is to stop.
    async fn try_line(&mut self, ctx: &Ctx, terms: &[TermRow], busy: bool) -> Option<()> {
        let plan::Rest::At(row) = plan::at_rest(&self.cfg, terms, busy) else { return Some(()) };
        let Some(seq) = row.ps.as_ref().map(|ps| ps.seq) else { return Some(()) };
        let asked = now();
        (self.sign_in.release, self.sign_in.tried_at) = (None, Some(asked));
        let r = self.reply(ctx, json!({"term": row.id, "text": TRY_LINE, "seq": seq})).await?;
        self.ended("host_try_sign_in", &r);
        self.mem.pushed(r, asked, now());
        Some(())
    }

    /// Whether the Host runs Claude Code, and the start checks are on: its settings get the rules that ask before every
    /// `notemd share` (notemd-share spec §2).
    fn claude_host(&self) -> bool {
        let prog = self.cfg.start.first().map(|p| rapp_term::gate::split::prog_name(p).to_ascii_lowercase());
        self.opts.checks && prog.and_then(|p| rapp_patrol::tools::find(&p)).is_some_and(|t| t.program == "claude")
    }

    /// Puts back the rules that ask before every `notemd share` in a Claude Code Host's settings, before the Host
    /// Agent terminal is opened (notemd-share spec §3). Never holds the Host up.
    async fn share_ask(&mut self, ctx: &Ctx) -> Option<()> {
        if !self.claude_host() {
            return Some(());
        }
        let dir = self.cfg.dir.clone();
        if let Some(r) = unless_stopped(ctx, off_thread(move || rapp_patrol::install::ask_share(&dir))).await? {
            self.told_share_ask(r, "start");
        }
        Some(())
    }

    /// What came of putting those rules back: the owner hears only of what was written, in one notice, and the log has
    /// one line; nothing missing, nothing said. A failure is logged once, without the path (it names the Host's
    /// directory).
    fn told_share_ask(&mut self, r: Result<Vec<&'static str>, String>, via: &str) {
        match r {
            Ok(added) if added.is_empty() => {}
            Ok(added) => {
                self.share_ask_failed = false;
                self.state.log.event(Lvl::Info, "host_share_ask", json!({"added": added, "via": via}));
                if self.share_ask_unsent.len() >= SHARE_ASK_UNSENT_MAX {
                    self.share_ask_unsent.pop_front();
                }
                self.share_ask_unsent.push_back(share_ask_body(&self.cfg.name, &added));
                self.send_share_ask();
            }
            Err(_) if self.share_ask_failed => {}
            Err(_) => {
                self.share_ask_failed = true;
                self.state.log.event(Lvl::Warn, "host_share_ask", json!({"ok": false, "via": via}));
            }
        }
    }

    /// Tells the owner what is still to be told of the rules put back, oldest first, while the center service takes it.
    fn send_share_ask(&mut self) {
        while let Some(body) = self.share_ask_unsent.front() {
            if !emit(&self.state, "host_share_ask_told", SHARE_ASK_KEY, body.clone()) {
                return;
            }
            self.share_ask_unsent.pop_front();
        }
    }

    /// Tells the user once that the Host is not started for a harness set to ask for nothing, and audits it; takes it back
    /// once that is put right.
    fn told_allow_all(&mut self, checked: &Check) {
        let told = self.allow_all.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let set = |v: Option<String>| *self.allow_all.lock().unwrap_or_else(|e| e.into_inner()) = v;
        match checked {
            Check::AllowAll(why) if told.as_deref() != Some(allow_all_text(why).as_str()) => {
                let text = format!("{} 没有启动：{}", self.cfg.name, allow_all_text(why));
                let mut body = json!({"level": "ask", "text": text});
                put_text_code(&mut body, &Coded::new(NOT_STARTED_CODE, json!({"name": self.cfg.name})), Some(why));
                if emit(&self.state, "host_allow_all", ALLOW_ALL_KEY, body) {
                    set(Some(allow_all_text(why)));
                }
                if let Some(root) = self.state.own_name.data_root() {
                    let line = rapp_net::audit::Line {
                        ts: rapp_net::audit::now_ms(),
                        via: rapp_net::audit::via::HOST_START.into(),
                        who: rapp_net::audit::who::TERM.into(),
                        text: Some(allow_all_text(why)),
                        decision: rapp_net::audit::decision::REFUSED.into(),
                        ..Default::default()
                    };
                    if rapp_net::audit::append(root, &line).is_err() {
                        self.state.log.event(Lvl::Warn, "audit_failed", json!({}));
                    }
                }
            }
            Check::AllowAll(_) => {}
            _ if told.is_some() && emit(&self.state, "host_allow_all_clear", ALLOW_ALL_KEY, json!({"level": "clear", "text": ""})) => {
                set(None);
            }
            _ => {}
        }
    }

    /// The scheduled jobs at this look (cron spec §4): `say` made a job once a run, what is due, the lines queued, the
    /// commands started (each records its own end), the jobs that wait for their owner shown beside the status.
    async fn cron(&mut self, ctx: &Ctx) {
        let dir = self.cfg.dir.clone();
        let minute = self.opts.minute.max(1);
        let say = self.cfg.say.as_ref().map(|s| json!({"every_minutes": s.every / minute, "text": s.text}));
        let migrate = !self.cron_migrated;
        let approved = cron::approved_path(&self.state);
        // Still at it: a line waiting, a command running (whichever component started it).
        let mut queued: Vec<String> = self.mem.lines.iter().map(|(id, _)| id.clone()).collect();
        queued.extend(cron::running_ids());
        let free = cron::free();
        let woke = self.cron_woke.swap(false, Ordering::SeqCst);
        let now = self.cron_ms(cron::now_ms());
        let d = dir.clone();
        let r = off_thread(move || {
            let looked = cron::look(&d, approved.as_deref(), say.as_ref(), migrate, now, &queued, free);
            (looked, woke.then(|| round::wakes(&d)))
        })
        .await;
        let Some((looked, wakes)) = r else { return self.cron_failed("slow") };
        if let Some(q) = wakes {
            self.set_wake(q);
        }
        let l = match looked {
            Ok(l) => l,
            Err(_) => return self.cron_failed("failed"),
        };
        if !self.cron_ok {
            self.state.log.event(Lvl::Info, "host_cron_look", json!({"ok": true}));
        }
        if l.problem.is_some() && l.problem != self.cron_problem {
            self.state.log.event(Lvl::Warn, "host_cron_say", json!({"migrated": false}));
        }
        // An old `say` that could not be made a job is tried again at each look, until it can.
        (self.cron_ok, self.cron_migrated, self.mem.sends) = (true, l.problem.is_none(), l.sends);
        self.cron_problem = l.problem;
        for a in l.acts {
            match a {
                rapp_patrol::cron::Act::Line { id, message } => self.mem.lines.push_back((id, message)),
                rapp_patrol::cron::Act::Command { job } => self.start_command(dir.clone(), *job),
                rapp_patrol::cron::Act::Skip { .. } => {}
            }
        }
        self.cron_pending = if l.pending.is_empty() { Value::Null } else { json!(l.pending) };
        ctx.detail(detail(&self.cron_pending, &self.models));
    }

    /// The MODELS.md rows the owner confirmed, for every device that shows the Host's cards (model tier spec §5): in the
    /// item's `detail.models`. A look that takes too long keeps what was there.
    async fn look_models(&mut self, ctx: &Ctx) {
        let dir = self.cfg.dir.clone();
        let Some(rows) = off_thread(move || rapp_patrol::models::confirmed_rows(&dir)).await else { return };
        self.models = rows.map_or(Value::Null, |r| r.iter().map(rapp_patrol::models::Row::json).collect());
        ctx.detail(detail(&self.cron_pending, &self.models));
    }

    /// The jobs' clock at `ms`: the wall clock, faster when a minute of the settings is shorter than 60 s (in tests),
    /// so that `every 2m` is two of those minutes.
    fn cron_ms(&self, ms: i64) -> i64 {
        ms.saturating_mul(60) / self.opts.minute.clamp(1, 60) as i64
    }

    /// The jobs could not be looked at: why (never what the file says) is logged once.
    fn cron_failed(&mut self, how: &str) {
        if self.cron_ok {
            self.state.log.event(Lvl::Warn, "host_cron_look", json!({"ok": false, "how": how}));
        }
        self.cron_ok = false;
    }

    /// Runs command job `job` on a task of its own; its end is recorded there, and a failure that queued a reason to wake
    /// the Host says so to the next look. What it runs and prints never goes to the log.
    fn start_command(&mut self, dir: PathBuf, job: rapp_patrol::cron::Job) {
        // One run of a job at a time, and `MAX_RUNNING` in all, whichever component started them.
        if !self.cron_guard.claim(&job.id) {
            return;
        }
        let (woke, log) = (self.cron_woke.clone(), self.state.log.clone());
        let fast = 60 / self.opts.minute.clamp(1, 60) as i64;
        let walls = cron::walls(&self.state);
        tokio::spawn(async move {
            let (r, alert) = cron::run_for(dir, job, fast, walls).await;
            log.event(if r.ok { Lvl::Info } else { Lvl::Warn }, "host_cron_run", json!({"ok": r.ok, "exit": r.exit}));
            if alert {
                woke.store(true, Ordering::SeqCst);
            }
        });
    }

    /// A round of the patrol, when one is due (host-cli spec §8.2); then what is queued to wake the Host.
    async fn patrol(&mut self) {
        let now = Now::local();
        // Asked for now (`apply`): how it ends is told.
        let forced = std::mem::take(&mut self.round_now);
        if !forced && self.next_round.is_some_and(|t| now.epoch < t) {
            return;
        }
        let (dir, minute, name) = (self.cfg.dir.clone(), self.opts.minute, self.cfg.name.clone());
        let at = now.clone();
        let share = self.claude_host();
        let begun = off_thread(move || {
            // A Host at work without its rules (switched on by hand, its directory moved, the file deleted): the
            // default is written, so the patrol runs without the owner having to find `rapp host init`.
            let healed = (!dir.join(rapp_patrol::config::FILE).exists()).then(|| round::heal(&dir, &name, at.at.date()));
            // The round that finds the Host's Claude Code settings changed puts back what asks before notemd share
            // (notemd-share spec §3); before the round takes its lock, which `refresh_rules` takes too.
            let fixed = (share && round::rule_changed(&dir, CLAUDE_SETTINGS)).then(|| rapp_patrol::install::ask_share(&dir));
            let b = begin(&dir, at, minute, forced);
            (b, round::wakes(&dir), healed, fixed)
        })
        .await;
        let begun = begun.map(|(b, w, healed, fixed)| {
            match healed {
                Some(Ok(true)) => self.state.log.event(Lvl::Info, "host_heal", json!({"ok": true})),
                // Why never goes to the log: it names the directory.
                Some(Err(_)) => self.state.log.event(Lvl::Warn, "host_heal", json!({"ok": false})),
                _ => {}
            }
            (b, w, fixed)
        });
        let ended = |r: Result<Value, Why>| forced.then_some(r);
        let Some((begun, queued, fixed)) = begun else {
            self.patrol_why = Some(patrol_slow());
            self.next_round = Some(now.epoch + 15 * minute);
            self.round_end = ended(Err(patrol_slow()));
            return;
        };
        if let Some(r) = fixed {
            self.told_share_ask(r, "patrol");
        }
        self.set_wake(queued);
        let (p, every) = match begun {
            Begun::Later(t) => {
                (self.next_round, self.patrol_why) = (Some(t), None);
                return;
            }
            Begun::NoConfig => {
                (self.next_round, self.patrol_why) = (Some(now.epoch + minute), Some(no_rules()));
                self.round_end = ended(Err(Why::coded(NO_RULES_SAY_CODE, json!({}), NO_RULES_SAY)));
                return;
            }
            Begun::Busy => {
                self.next_round = Some(now.epoch + minute);
                self.round_end = ended(Err(Why::coded(ROUND_BUSY_CODE, json!({}), ROUND_BUSY)));
                return;
            }
            Begun::Failed(e) => {
                self.round_end = ended(Err(patrol_failed()));
                return self.patrol_failed(now, e, 15 * minute).await;
            }
            Begun::Run(p, every) => (p, every),
        };
        // The round reads the profile; the next look sees whether its name changed (a file edited by hand).
        self.name_due = true;
        self.next_round = Some(now.epoch + every);
        let told = told(&self.state, term::ASK_WAIT).await;
        let state = self.state.clone();
        let Some((p, mut r)) = off_thread(move || {
            let mut p = p;
            // The security check's line of yesterday, while this device sums it up (security patrol spec §6.3).
            p.set_daily_extra(crate::sec::notify::daily_for_host(&state));
            // Those that did not answer are as they were: not gone.
            let told = told.map(|(mut rows, busy, notes)| {
                if busy {
                    p.fill_missing(&mut rows);
                }
                p.set_notes(notes);
                rows
            });
            let r = p.round(told);
            (p, r)
        })
        .await
        else {
            self.patrol_why = Some(patrol_slow());
            self.round_end = ended(Err(patrol_slow()));
            return;
        };
        // As the Host's own `rapp emit` did: the reports are of its terminal.
        let session = self.marked.clone().flatten();
        for e in &mut r.emits {
            let mut sink = false;
            let mut body = json!({"level": e.level, "text": e.text});
            if let Some(s) = &session {
                body["session"] = json!(s);
            }
            for _ in 0..Emit::TRIES {
                sink = emit(&self.state, "host_report", &e.key, body.clone());
                if sink {
                    break;
                }
            }
            e.sent(sink, json!({"sink": sink}).to_string());
        }
        let sent = r.emits.len();
        let dir = self.cfg.dir.clone();
        let done = off_thread(move || {
            let o = p.finish(r, false, true);
            let last = round::last_round(&dir).map(|l| json!({"at": l.at, "epoch": l.epoch}));
            (o, round::wakes(&dir), last)
        })
        .await;
        match done {
            Some((Ok(o), queued, last)) => {
                self.state.log.event(Lvl::Info, "host_patrol", json!({"reports": sent, "wakes": o.wakes.len()}));
                self.set_wake(queued);
                self.patrol_why = None;
                self.round_done = true;
                self.round_end = ended(Ok(last.unwrap_or_else(|| json!({"epoch": now.epoch}))));
                self.who_round().await;
            }
            Some((Err(e), ..)) => {
                self.round_end = ended(Err(patrol_failed()));
                self.patrol_failed(now, e, every).await;
            }
            None => {
                self.patrol_why = Some(patrol_slow());
                self.round_end = ended(Err(patrol_slow()));
            }
        }
    }

    /// The directory's part of a round (who-directory spec §5.5, §7.5): the Host's scope copied into its entry, this
    /// device's services checked and reported, and each that went from up to down queued to wake the Host. All of it
    /// within `WHO_WAIT`, so that a slow center service does not hold up the patrol; the log has counts, never what an
    /// entry says.
    async fn who_round(&mut self) {
        let (state, dir, name) = (self.state.clone(), self.cfg.dir.clone(), self.cfg.name.clone());
        let Ok(out) = tokio::time::timeout(WHO_WAIT, crate::who::round(&state, &dir, &name)).await else {
            return self.state.log.event(Lvl::Warn, "host_who", json!({"ok": false, "why": "timeout"}));
        };
        match out.failed {
            // No center service chosen, or no device id yet: nothing to say each round.
            Some("no_center" | "no_id") => return,
            Some(why) => return self.state.log.event(Lvl::Warn, "host_who", json!({"ok": false, "why": why})),
            None if !out.ran => return,
            None => {}
        }
        let synced = match &out.synced {
            Some(Ok(true)) => "wrote",
            Some(Ok(false)) | None => "same",
            Some(Err(_)) => "failed",
        };
        let ok = synced != "failed" && out.reported;
        let lvl = if ok { Lvl::Info } else { Lvl::Warn };
        self.state.log.event(lvl, "host_who", json!({"ok": ok, "synced": synced, "reported": out.reported, "wakes": out.wakes.len()}));
        if !out.wakes.is_empty() {
            // Read again: what `patrol` set came before these.
            let dir = self.cfg.dir.clone();
            if let Some(queued) = off_thread(move || round::wakes(&dir)).await {
                self.set_wake(queued);
            }
        }
    }

    /// A new version of rApp is put in by this service, not the Host (reliability step 1 §5.1). Once it runs, the Host is
    /// woken once with what the release says it is to do (`host` in `latest.json`, §5.2); a release without it wakes
    /// nobody. Only with the patrol on.
    async fn after_upgrade(&mut self) {
        let (state, dir) = (self.state.clone(), self.cfg.dir.clone());
        let r = off_thread(move || {
            let c = crate::update::cache(&state);
            let current = state.update.lock().unwrap().current.clone()?;
            let (version, told) = upgraded_wake(&c, &current, &dir)?;
            Some((version, told.map(|t| t.then(|| round::wakes(&dir)))))
        })
        .await
        .flatten();
        match r {
            Some((version, Ok(Some(queued)))) => {
                self.state.log.event(Lvl::Info, "host_upgraded", json!({"version": version}));
                self.set_wake(queued);
            }
            // Its directory's disk may be gone: the next look tries again, and says so once.
            Some((version, Err(_))) => self.state.log.event(Lvl::Warn, "host_upgraded", json!({"version": version, "ok": false})),
            _ => {}
        }
    }

    /// The owner hears once that this device could not upgrade to a version: 3 failures, a day without it going in
    /// (reliability step 1 §5.2), or at once when its signature changed or this computer's clock is wrong (sf-clock); the
    /// row goes once that version is in, or once the clock is right again. With
    /// automatic upgrades off, a plain notice once a version instead. Sent again at each look until the center service
    /// takes it.
    async fn update_notice(&mut self) {
        let state = self.state.clone();
        let Some(n) = off_thread(move || crate::update::owner_notice(&state, now())).await.flatten() else { return };
        use crate::update::OwnerNotice;
        let state = self.state.clone();
        match n {
            // A plain notice, not 需要你; the Host is not woken for it.
            OwnerNotice::Off { version, body } => {
                if emit(&state, "host_update_off", crate::update::UPDATE_OFF_KEY, body) {
                    off_thread(move || crate::update::told_auto_off(&state, version)).await;
                }
            }
            OwnerNotice::Tell { version, body, clock } => {
                if emit(&state, "host_update_failed", crate::update::UPDATE_FAILED_KEY, body) {
                    off_thread(move || crate::update::told_owner(&state, Some(version), clock)).await;
                }
            }
            OwnerNotice::Clear => {
                if emit(&state, "host_update_failed_clear", crate::update::UPDATE_FAILED_KEY, clear_body()) {
                    off_thread(move || crate::update::told_owner(&state, None, false)).await;
                }
            }
            // The clock is right again (sf-clock): the row goes; the version goes in as usual.
            OwnerNotice::TakeBack => {
                if emit(&state, "host_update_failed_clear", crate::update::UPDATE_FAILED_KEY, clear_body()) {
                    off_thread(move || crate::update::took_back(&state)).await;
                }
            }
        }
    }

    /// A round that could not run or end: why is queued for the Host, once.
    async fn patrol_failed(&mut self, now: Now, e: String, wait: u64) {
        self.state.log.event(Lvl::Warn, "host_patrol", json!({"ok": false}));
        let (dir, at) = (self.cfg.dir.clone(), now.clone());
        if let Some(queued) = off_thread(move || {
            round::note_error(&dir, &at, "component", &e);
            round::wakes(&dir)
        })
        .await
        {
            self.set_wake(queued);
        }
        (self.next_round, self.patrol_why) = (Some(now.epoch + wait), Some(patrol_failed()));
    }

    /// Once the terminals the machine took away came back (boot-resume spec §7.2): the list goes into the Host's directory and
    /// its reason into the queue to wake the Host, once for each start of the machine; rapp-term is told so. Asked at most
    /// every `BOOT_EVERY` till then.
    async fn boot_wake(&mut self) {
        if self.boot_done || self.boot_next.is_some_and(|t| Instant::now() < t) {
            return;
        }
        self.boot_next = Some(Instant::now() + BOOT_EVERY);
        let Ok(v) = self.ask(json!({"op": "boot"}), term::ASK_WAIT).await else { return };
        // Not looked yet, or not over: asked again later. Told by an earlier run: nothing more.
        if v["told"] == true {
            self.boot_done = true;
            return;
        }
        if v["made"] != true || v["done"] != true {
            return;
        }
        let dir = self.cfg.dir.clone();
        let body = v.clone();
        let queued = off_thread(move || rapp_patrol::boot::queue(&dir, &body).map(|q| (q, round::wakes(&dir)))).await;
        match queued {
            Some(Ok((q, wakes))) => {
                self.state.log.event(Lvl::Info, "host_boot_wake", json!({"woke": q, "rows": v["rows"].as_array().map_or(0, Vec::len)}));
                if q {
                    self.set_wake(wakes);
                }
            }
            // Why never goes to the log: it names the directory.
            _ => {
                self.state.log.event(Lvl::Warn, "host_boot_wake", json!({"ok": false}));
                return;
            }
        }
        let told = self.ask(json!({"op": "boot_told", "boot": v["boot"]}), term::ASK_WAIT).await;
        self.ended("host_boot_told", &told.map(drop));
        self.boot_done = true;
    }

    /// What is queued to wake the Host.
    fn set_wake(&mut self, queued: Vec<String>) {
        let (line, n) = wake_line(&queued);
        let (line, noted) = if n > 0 { super::skills::with_note(line, self.skills_note.as_deref()) } else { (line, false) };
        (self.wake_n, self.wake_noted) = (n, noted);
        self.mem.wake = (n > 0).then_some(line);
    }

    /// The answer of this machine's own rapp-term; the error is its text.
    async fn ask(&self, req: Value, wait: Duration) -> Result<Value, String> {
        let v = term::local(&self.state, &req, wait).await;
        match v["error"].as_str() {
            Some(e) => Err(e.into()),
            None => Ok(v),
        }
    }

    fn clear(&mut self) {
        if self.emit("host_clear", json!({"level": "clear", "text": ""})) {
            self.mem.cleared(now());
        }
    }

    /// Tells the center service, as `rapp emit` does; false when there is none.
    fn emit(&self, ev: &str, body: Value) -> bool {
        emit(&self.state, ev, KEY, body)
    }

    /// Logs how an action ended.
    fn ended(&mut self, ev: &'static str, r: &Result<(), String>) {
        let Err(e) = r else {
            self.failed = None;
            return self.state.log.event(Lvl::Info, ev, json!({"ok": true}));
        };
        // Not what the dialog says.
        let e = if sysdialog::is_message(e) { sysdialog::PREFIX } else { e };
        if self.failed.as_ref().is_some_and(|(was, how)| *was == ev && how == e) {
            return;
        }
        self.state.log.event(Lvl::Warn, ev, json!({"ok": false, "err": e}));
        self.failed = Some((ev, e.into()));
    }
}

/// The release's line for the Host (`host` in `latest.json`) queued in `dir` once the version it came with is `current`:
/// the version and whether it was queued now (once a version); None when there is no line for the running version.
fn upgraded_wake(c: &rapp_update::Cache, current: &str, dir: &Path) -> Option<(String, Result<bool, String>)> {
    let (version, line) = crate::update::upgraded_line(c, current)?;
    let told = round::tell_upgraded(dir, &version, &line);
    Some((version, told))
}

/// Tells the center service `body` under `key`, as `rapp emit` does; false when there is none.
fn emit(state: &State, ev: &str, key: &str, mut body: Value) -> bool {
    (body["t"], body["src"], body["key"]) = (json!("emit"), json!("emit"), json!(key));
    let sent = state.outbox.emit(body);
    if sent {
        state.log.event(Lvl::Info, ev, json!({}));
    }
    sent
}

/// Why a Host that waits for a sign-in is tried with `TRY_LINE`.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Release {
    /// Its tool's status command said it is signed in.
    Status,
    /// Its error is the last thing on its screen, with an empty input box.
    Screen,
}

/// What is kept while the Host waits for a sign-in; all of it goes once it does not.
#[derive(Debug, Default)]
struct SignIn {
    release: Option<Release>,
    status_at: Option<u64>,
    tried_at: Option<u64>,
    /// At the last look: its error under nothing else, the input box empty.
    error_at_rest: bool,
}

/// Whether the tool `program` is signed in, by its own read-only command `args`, run as this user in `home` (not the
/// Host's directory, whose settings the Host can write): exit 0 yes, 1 no; None when it cannot tell (not found, another
/// exit, past `STATUS_WAIT`).
async fn signed_in(program: &str, args: &[&str], home: &Path) -> Option<bool> {
    let path = login::find_program(program, std::env::var_os("PATH").as_deref(), home)?;
    let mut c = tokio::process::Command::new(path);
    c.args(args).current_dir(home).kill_on_drop(true);
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    // A group of its own: past its time, what it started (node, say) goes with it.
    #[cfg(unix)]
    c.process_group(0);
    let mut child = c.spawn().ok()?;
    let pid = child.id();
    match tokio::time::timeout(STATUS_WAIT, child.wait()).await {
        Ok(Ok(s)) => match s.code() {
            Some(0) => Some(true),
            Some(1) => Some(false),
            _ => None,
        },
        Ok(Err(_)) => None,
        Err(_) => {
            if let Some(p) = pid {
                cron::kill_group(p);
            }
            let _ = child.kill().await;
            None
        }
    }
}

/// What the user was told of a sign-in the Host waits for: none told, a text, or (outer None) not read yet.
type Told = Arc<std::sync::Mutex<Option<Option<String>>>>;

fn clear_body() -> Value {
    json!({"level": "clear", "text": ""})
}

/// Where `Told` is kept; none without a data directory.
fn told_path(state: &State) -> Option<PathBuf> {
    Some(rapp_net::config::local(state.own_name.data_root()?).join(RELOGIN_FILE))
}

/// What was told, read from its file the first time; None when that cannot be known (no data directory, a file that
/// cannot be read): then it is said again, a `clear` as much as an `ask`.
fn relogin_told(t: &Told, state: &State) -> Option<Option<String>> {
    let mut g = t.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = told_path(state).and_then(|p| match std::fs::read_to_string(p) {
            Ok(s) => serde_json::from_str::<Value>(&s).ok().map(|v| v["text"].as_str().map(String::from)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
            Err(_) => None,
        });
    }
    g.clone()
}

/// What was told now; kept in its file too (none: the file goes). A file that cannot be written is only logged: the
/// next service says it once more.
fn set_relogin_told(t: &Told, state: &State, text: Option<String>) {
    if let Some(p) = told_path(state) {
        let r = match &text {
            Some(s) => std::fs::create_dir_all(p.parent().unwrap_or(&p)).and_then(|_| std::fs::write(&p, json!({"text": s}).to_string())),
            None => std::fs::remove_file(&p).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
        };
        if r.is_err() {
            state.log.event(Lvl::Warn, "host_relogin_kept", json!({}));
        }
    }
    *t.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
}

/// What `f` gives; None, with `f` given up, once the component is to stop.
async fn unless_stopped<F: Future>(ctx: &Ctx, f: F) -> Option<F::Output> {
    tokio::select! {
        biased;
        _ = ctx.stopped() => None,
        r = f => Some(r),
    }
}

/// What the user is told, and what is audited, of a harness set to ask for nothing: the cause too, so that another cause is
/// told again.
fn allow_all_text(why: &Why) -> String {
    act::say_why(why)
}

/// What the status says: the other reason, then a hint that does not stop the Host (it is not a notice: status text only).
pub(crate) fn reason(checked: Check, why: Option<Why>) -> Option<Why> {
    match checked {
        Check::AllowAll(w) => Some(w),
        Check::Unknown(p) => why.or_else(|| {
            let say = format!("rApp 看不懂 {p} 的权限设置，没检查它会不会不问你就做");
            Some(Why::coded("comp_unknown_perms", json!({"prog": p}), say))
        }),
        Check::Warn(w) => Some(match why {
            Some(y) => y.and(w),
            None => w,
        }),
        Check::Fine => why,
    }
}

/// What the owner is told of the rules put back: what, and which.
fn share_ask_text(name: &str, added: &[&str]) -> String {
    format!("{name} 分享笔记前要先问你，这条设置刚才缺了，已经补上（{}）", added.join("、"))
}

/// The notice of the rules put back: [`share_ask_text`], with its code `notice_share_ask` (`rules`: the rules as
/// the text has them, joined with 「、」).
fn share_ask_body(name: &str, added: &[&str]) -> Value {
    let mut body = json!({"level": "info", "text": share_ask_text(name, added)});
    put_text_code(&mut body, &Coded::new("notice_share_ask", json!({"name": name, "rules": added.join("、")})), None);
    body
}

/// The reminder that the Host's input line may hold words that were not sent.
pub(crate) fn remind_text(name: &str) -> String {
    format!("{name} 的定时任务停了，输入框里可能有没发出去的字，去看一下")
}

/// [`remind_text`]'s code.
const REMIND_CODE: &str = "notice_cron_stopped";

/// What [`stuck_step`] says to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StuckSay {
    Nothing,
    /// Tell the owner: the turn has been at work `mins` minutes.
    Tell { mins: u64 },
    /// Take the notice back.
    Clear,
}

/// Whether to tell the owner of the Host's turn, `row` its terminal (none: not there), at work too long at `now`
/// (reliability step 1 §6.2): once `minutes` of one status at work have gone (0: never), once a status (`told`, the
/// one told of); taken back once that status is over. What is told of from then on.
fn stuck_step(told: Option<u64>, row: Option<&TermRow>, now: u64, minutes: u64) -> (Option<u64>, StuckSay) {
    let at_work = row.and_then(|r| Some((r.ps.as_ref()?.seq, plan::working_for(r, now)?)));
    match (told, at_work) {
        (Some(t), Some((seq, _))) if t == seq && minutes > 0 => (told, StuckSay::Nothing),
        (Some(_), _) => (None, StuckSay::Clear),
        (None, Some((seq, secs))) if minutes > 0 && secs >= minutes.saturating_mul(60) => (Some(seq), StuckSay::Tell { mins: secs / 60 }),
        (None, _) => (None, StuckSay::Nothing),
    }
}

/// The 需要你 that the Host `name`'s turn has been at work `mins` minutes, with the line it began with when there is
/// one: `host_stuck_turn` with `name`, `mins` and `cause` (null: none).
fn stuck_notice(name: &str, mins: u64, cause: Option<&str>) -> Value {
    let text = match cause {
        Some(c) => format!("{name} 这一轮已经 {mins} 分钟了：{c}"),
        None => format!("{name} 这一轮已经 {mins} 分钟了"),
    };
    let mut body = json!({"level": "ask", "text": text});
    put_text_code(&mut body, &Coded::new(STUCK_CODE, json!({"name": name, "mins": mins, "cause": cause})), None);
    body
}
/// The code of the notice that the Host is not started (「{name} 没有启动：{why}」).
const NOT_STARTED_CODE: &str = "notice_not_started";

/// Puts the code of a notice's `text` beside it (i18n spec §2.3): `text_code` and `text_args`. With `why`, the app fills
/// in the code's `why` and `how` from `text_why_codes` and `text_fix_codes` (`why`'s codes); nothing is put when the
/// app could not say all of `why`, and it shows `text`.
fn put_text_code(body: &mut Value, c: &Coded, why: Option<&Why>) {
    if let Some(w) = why {
        if w.say_codes.is_empty() || (w.fix.is_some() && w.fix_codes.is_empty()) {
            return;
        }
        body["text_why_codes"] = Coded::list(&w.say_codes);
        if w.fix.is_some() {
            body["text_fix_codes"] = Coded::list(&w.fix_codes);
        }
    }
    (body["text_code"], body["text_args"]) = (json!(c.code), c.args.clone());
}

/// Where the conversation of the Host's last start is kept (`.rapp-host/convo`), for 重新上岗.
fn convo_path(dir: &Path) -> PathBuf {
    rapp_patrol::store::Store::of(dir).root.join("convo")
}

/// The conversation of the Host's last start; none when none was kept, or it cannot be read.
fn load_convo(dir: &Path) -> Option<Convo> {
    serde_json::from_slice(&std::fs::read(convo_path(dir)).ok()?).ok()
}

/// Where the parts of the settings the Host is still to be told of are kept (`.rapp-host/reread`).
fn reread_path(dir: &Path) -> PathBuf {
    rapp_patrol::store::Store::of(dir).root.join("reread")
}

/// What the Host is still to be told of; none when nothing was kept, or it cannot be read.
fn load_reread(dir: &Path) -> Vec<String> {
    std::fs::read(reread_path(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Keeps `parts`; none: the file goes. A Host directory that is not there is not made (its disk may not be mounted).
fn save_reread(dir: &Path, parts: &[String]) -> Result<(), String> {
    let p = reread_path(dir);
    if parts.is_empty() {
        return match std::fs::remove_file(&p) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        };
    }
    if !dir.is_dir() {
        return Err("no directory".into());
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    rapp_patrol::store::write_atomic(&p, &serde_json::to_vec(parts).map_err(|e| e.to_string())?)
}

fn save_convo(dir: &Path, c: &Convo) -> Result<(), String> {
    let p = convo_path(dir);
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    rapp_patrol::store::write_atomic(&p, &serde_json::to_vec(c).map_err(|e| e.to_string())?)
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A `say` to rapp-term with the keys its program takes a line with at work (`plan::TOOLS`), after the words.
fn keyed(mut say: Value, keys: plan::Keys) -> Value {
    (say["enter"], say["keys"]) = (json!(keys.enter()), json!(keys.keys()));
    say
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_line_goes_with_its_keys() {
        let say = || json!({"op": "say", "here": "", "term": "term:pty:1", "text": "x", "enter": true, "quiet_ms": 5000});
        let tab = keyed(say(), plan::Keys::Seq(&["Tab"]));
        assert_eq!((&tab["text"], &tab["enter"], &tab["keys"], &tab["quiet_ms"]), (&json!("x"), &json!(false), &json!(["Tab"]), &json!(5000)));
        let enter = keyed(say(), plan::Keys::Enter);
        assert_eq!((&enter["enter"], &enter["keys"]), (&json!(true), &json!([])));
    }
    use serde_json::json;

    fn host(dir: &str) -> HostComponent {
        HostComponent {
            opts: HostOpts::system(),
            dir: dir.into(),
            old_key: Arc::default(),
            allow_all: Arc::default(),
            relogin: Arc::default(),
            last_dir: Arc::default(),
            last_term: Arc::default(),
            first_in_told: Arc::default(),
        }
    }

    /// The Host runs wherever the service does: macOS, Windows, and Linux, a headless one (tmux) included (linux-tests,
    /// 2026-12-29 fix of `supported()`). On Linux this is the only test that says so.
    #[test]
    fn the_host_is_supported_here() {
        assert!(host("/nowhere").supported(), "{}", std::env::consts::OS);
    }

    /// Reliability step 1 §5.2 (§11.1 item 9): once the version a release's `host` line came with runs here, the Host is
    /// woken with that line, once; another version running, or no line, wakes nobody.
    #[test]
    fn a_host_line_wakes_the_host_once() {
        let d = tempfile::tempdir().unwrap();
        let mut c = rapp_update::Cache { host: Some("重装巡检技能".into()), host_version: Some("0.5.0".into()), ..Default::default() };
        assert_eq!(upgraded_wake(&c, "0.4.1", d.path()), None, "not running it yet");
        assert!(round::wakes(d.path()).is_empty());
        assert_eq!(upgraded_wake(&c, "0.5.0", d.path()), Some(("0.5.0".into(), Ok(true))));
        assert_eq!(round::wakes(d.path()), ["已升级到 0.5.0。要你做：重装巡检技能"]);
        let (line, n) = wake_line(&round::wakes(d.path()));
        assert_eq!((line.as_str(), n), ("巡检：已升级到 0.5.0。要你做：重装巡检技能", 1));
        round::take_wakes(d.path(), 1).unwrap();
        assert_eq!(upgraded_wake(&c, "0.5.0", d.path()), Some(("0.5.0".into(), Ok(false))), "once a version");
        assert!(round::wakes(d.path()).is_empty());
        c = rapp_update::Cache { host_version: Some("0.5.1".into()), ..Default::default() };
        assert_eq!(upgraded_wake(&c, "0.5.1", d.path()), None, "a release without a line");
        assert!(round::wakes(d.path()).is_empty());
    }

    fn host_at(state: &str, seq: u64, since: u64) -> TermRow {
        let r = json!({"id": "term:pty:1", "name": "host", "fg": "claude", "shell": false, "prompt": false,
            "ps": {"state": state, "seq": seq, "since": since}});
        serde_json::from_value(r).unwrap()
    }

    /// One turn at work too long is told once, and taken back when it ends (reliability step 1 §11.1, 15 and 16).
    #[test]
    fn a_turn_at_work_too_long_is_told_once_and_taken_back() {
        const T: u64 = 1_000_000;
        let r = host_at("working", 4, T);
        assert_eq!(stuck_step(None, Some(&r), T + 9 * 60, 10), (None, StuckSay::Nothing));
        assert_eq!(stuck_step(None, Some(&r), T + 10 * 60, 10), (Some(4), StuckSay::Tell { mins: 10 }));
        assert_eq!(stuck_step(None, Some(&r), T + 11 * 60 + 30, 10), (Some(4), StuckSay::Tell { mins: 11 }));
        // The same turn: not again.
        assert_eq!(stuck_step(Some(4), Some(&r), T + 12 * 60, 10), (Some(4), StuckSay::Nothing));
        // Another status, at work or not, or no Host: taken back.
        assert_eq!(stuck_step(Some(4), Some(&host_at("working", 5, T + 12 * 60)), T + 12 * 60, 10), (None, StuckSay::Clear));
        assert_eq!(stuck_step(Some(4), Some(&host_at("idle", 5, T + 12 * 60)), T + 12 * 60, 10), (None, StuckSay::Clear));
        assert_eq!(stuck_step(Some(4), None, T + 12 * 60, 10), (None, StuckSay::Clear));
        assert_eq!(stuck_step(None, Some(&host_at("idle", 5, T)), T + 60 * 60, 10), (None, StuckSay::Nothing));
        assert_eq!(stuck_step(None, None, T, 10), (None, StuckSay::Nothing));
        // Set to 0: never; one told before is taken back.
        assert_eq!(stuck_step(None, Some(&r), T + 60 * 60, 0), (None, StuckSay::Nothing));
        assert_eq!(stuck_step(Some(4), Some(&r), T + 60 * 60, 0), (None, StuckSay::Clear));
    }

    #[test]
    fn the_stuck_notice_says_how_long_and_the_line() {
        let b = stuck_notice("森", 12, Some("巡检：看一下"));
        assert_eq!((&b["level"], &b["text"]), (&json!("ask"), &json!("森 这一轮已经 12 分钟了：巡检：看一下")));
        assert_eq!((&b["text_code"], &b["text_args"]), (&json!("host_stuck_turn"), &json!({"name": "森", "mins": 12, "cause": "巡检：看一下"})));
        let b = stuck_notice("森", 12, None);
        assert_eq!(b["text"], "森 这一轮已经 12 分钟了");
        assert_eq!(b["text_args"], json!({"name": "森", "mins": 12, "cause": null}));
    }

    /// Notices carry the code of their text beside it (i18n spec §2.3): the app fills in `why`/`how` from the why's
    /// codes, and a why it cannot say all of leaves the notice without a code.
    #[test]
    fn notices_carry_the_code_of_their_text() {
        let b = share_ask_body("森", &["Bash(notemd share*)", "Bash(x)"]);
        assert_eq!(b["text"], "森 分享笔记前要先问你，这条设置刚才缺了，已经补上（Bash(notemd share*)、Bash(x)）");
        assert_eq!((&b["text_code"], &b["text_args"]), (&json!("notice_share_ask"), &json!({"name": "森", "rules": "Bash(notemd share*)、Bash(x)"})));
        let t = tempfile::tempdir().unwrap();
        let Check::AllowAll(why) = check::check(&["claude".into(), "--dangerously-skip-permissions".into()], t.path(), t.path()) else { panic!() };
        let mut body = json!({"text": "x"});
        put_text_code(&mut body, &Coded::new(NOT_STARTED_CODE, json!({"name": "森"})), Some(&why));
        assert_eq!(
            body,
            json!({"text": "x", "text_code": "notice_not_started", "text_args": {"name": "森"},
                "text_why_codes": [{"code": "comp_allow_all", "args": {}}],
                "text_fix_codes": [{"code": "comp_fix_drop_flag", "args": {"flag": "--dangerously-skip-permissions"}}]})
        );
        let mut body = json!({"text": "x"});
        put_text_code(&mut body, &Coded::new(NOT_STARTED_CODE, json!({})), Some(&Why::with_fix("w", "f")));
        assert_eq!(body, json!({"text": "x"}), "words without codes");
        let r = reason(Check::Unknown("aider".into()), None).unwrap();
        assert_eq!(Coded::list(&r.say_codes), json!([{"code": "comp_unknown_perms", "args": {"prog": "aider"}}]));
        assert_eq!(Coded::list(&no_rules().fix_codes), json!([{"code": "comp_fix_no_rules", "args": {}}]));
    }

    #[test]
    fn detail_carries_jobs_and_confirmed_models() {
        assert_eq!(detail(&Value::Null, &Value::Null), Value::Null);
        let jobs = json!([{"id": "backup", "sig": "s"}]);
        assert_eq!(detail(&jobs, &Value::Null), json!({"cron_pending": jobs}));
        // Only rows the owner confirmed get here.
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(rapp_patrol::config::FILE), "{\"version\": 1}\n").unwrap();
        rapp_patrol::models::ensure_draft(t.path()).unwrap();
        assert_eq!(rapp_patrol::models::confirmed_rows(t.path()), None);
        let rev = rapp_patrol::models::read(t.path()).unwrap().rev;
        let confirm = rapp_patrol::models::Change { confirm: true, ..Default::default() };
        rapp_patrol::models::set(t.path(), &rev, &confirm).unwrap();
        let rows: Value = rapp_patrol::models::confirmed_rows(t.path()).unwrap().iter().map(rapp_patrol::models::Row::json).collect();
        let d = detail(&jobs, &rows);
        assert_eq!(d["cron_pending"], jobs);
        assert_eq!(d["models"][1], json!({"vendor": "anthropic", "model": "claude-opus-5-6", "effort": "H", "tier": "strong"}));
        assert_eq!(detail(&Value::Null, &rows), json!({"models": rows}));
    }

    #[test]
    fn another_cause_is_told_again() {
        let a = Why::with_fix("s", "启动命令里去掉 --x");
        let b = Why::with_fix("s", "~/.claude/settings.json 里的 permissions.defaultMode 不要用 bypassPermissions");
        assert_ne!(allow_all_text(&a), allow_all_text(&b));
        assert!(allow_all_text(&a).contains("--x") && allow_all_text(&b).contains("defaultMode"));
        // What `told_allow_all` compares: the same cause once, another cause again.
        let mut told: Option<String> = None;
        let mut notices = 0;
        for w in [&a, &a, &b, &b] {
            if told.as_deref() != Some(allow_all_text(w).as_str()) {
                notices += 1;
                told = Some(allow_all_text(w));
            }
        }
        assert_eq!(notices, 2);
    }

    #[test]
    fn a_warning_is_said_with_the_other_reason_and_not_instead_of_it() {
        let w = || Check::Warn(Why::with_fix("W", "f"));
        assert_eq!(reason(w(), None), Some(Why::with_fix("W", "f")));
        assert_eq!(reason(w(), Some("patrol".into())), Some(Why::with_fix("patrol；W", "f")));
        assert_eq!(reason(w(), Some(Why::with_fix("p", "g"))), Some(Why::with_fix("p；W", "g；f")));
        assert_eq!(reason(Check::Fine, Some("patrol".into())), Some("patrol".into()));
        assert_eq!(reason(Check::Unknown("x".into()), Some("patrol".into())), Some("patrol".into()));
        assert_eq!(reason(Check::AllowAll("A".into()), Some("patrol".into())), Some("A".into()));
    }

    /// A round asked for now runs whenever the last one was; else it waits for its time.
    #[test]
    fn a_forced_round_does_not_wait() {
        let t = tempfile::tempdir().unwrap();
        let today = chrono::Local::now().date_naive();
        round::init(t.path(), &[], "host", today).unwrap();
        // A round just now.
        let s = rapp_patrol::store::Store::of(t.path());
        let mut last = round::last_round(t.path()).unwrap_or_default();
        last.epoch = Now::local().epoch;
        s.save(round::ROUND, &last).unwrap();
        assert!(matches!(begin(t.path(), Now::local(), 60, false), Begun::Later(_)));
        assert!(matches!(begin(t.path(), Now::local(), 60, true), Begun::Run(..)));
    }

    #[test]
    fn what_the_host_is_still_to_hear_of_is_kept() {
        let t = tempfile::tempdir().unwrap();
        let gone = t.path().join("gone");
        assert!(save_reread(&gone, &["call".into()]).is_err());
        assert!(!gone.exists(), "a Host directory that is not there is not made");
        assert!(load_reread(t.path()).is_empty());
        save_reread(t.path(), &["call".into(), "soul".into()]).unwrap();
        assert_eq!(load_reread(t.path()), ["call", "soul"]);
        save_reread(t.path(), &[]).unwrap();
        assert!(!reread_path(t.path()).exists());
        save_reread(t.path(), &[]).unwrap();
        std::fs::create_dir_all(reread_path(t.path()).parent().unwrap()).unwrap();
        std::fs::write(reread_path(t.path()), "{").unwrap();
        assert!(load_reread(t.path()).is_empty(), "one that cannot be read is none");
    }

    #[test]
    fn the_conversation_is_kept_for_a_restart() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(load_convo(t.path()), None);
        let c = Convo { prog: "claude".into(), how: "id".into(), value: "01234567-89ab-4def-8123-456789abcdef".into() };
        save_convo(t.path(), &c).unwrap();
        assert_eq!(load_convo(t.path()), Some(c));
        std::fs::write(convo_path(t.path()), "{").unwrap();
        assert_eq!(load_convo(t.path()), None, "one that cannot be read is none");
    }

    #[test]
    fn a_device_without_an_id_has_no_default_directory() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("agent/5")).unwrap();
        for (id, there) in [(Some("5"), true), (Some("6"), false), (Some(""), false), (None, false)] {
            let h = HostComponent::new(HostOpts::system(), t.path(), id);
            // Good settings: what is shown is that the directory is not there.
            assert_eq!(h.check_saved(&Value::Null), Ok(()), "{id:?}");
            let cfg = HostCfg::parse(&Value::Null, &h.dir, 60).unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(cfg.dir.is_dir(), there, "{id:?}");
            // One the settings name is as good as ever.
            assert_eq!(h.check(&json!({"dir": t.path()})), Ok(()), "{id:?}");
            assert!(h.check_saved(&json!({"dir": ""})).is_err(), "{id:?}");
        }
    }

    #[test]
    fn settings_of_a_missing_directory_are_refused_only_when_given() {
        let t = tempfile::tempdir().unwrap();
        let (there, gone) = (t.path().to_path_buf(), t.path().join("zq"));
        let h = host(gone.to_str().unwrap());
        assert_eq!(h.check(&json!({"dir": there})), Ok(()));
        assert_eq!(h.check(&json!({"dir": gone})), Err("dir is not there".into()));
        // A disk that is not mounted now: they stay good.
        assert_eq!(h.check_saved(&json!({"dir": gone})), Ok(()));
        // The default one is nobody's setting; the component says that it is not there.
        assert_eq!(h.check(&json!({"say": {"every_minutes": 5, "text": "x"}})), Ok(()));
        assert!(h.check(&json!({"dir": there, "start": []})).is_err() && h.check_saved(&json!({"start": []})).is_err());
    }
}
