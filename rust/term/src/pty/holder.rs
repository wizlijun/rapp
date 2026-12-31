//! `rapp-term run`: holds a program in a pty inside the terminal window it was started from. The window shows and
//! types exactly as if the program ran there directly; the output also feeds an emulator, which viewers reach over
//! the unix socket `pty/<pid>.sock` (the local protocol in `local`).
//!
//! `run` ends only when the program exits, or on SIGHUP (the window was closed), SIGTERM, SIGINT or SIGQUIT sent
//! to its pid (^C and ^\ typed in the window go to the program: the window is raw); never because of a viewer, a
//! missing `serve` or a socket error. It answers none of the program's terminal queries (the window does) except
//! the OSC 7501 probe, which it answers itself while `programStatus` is on. A viewer may ask the window to resize
//! (`fit`), and the pty follows the window.
//!
//! The exit code is the program's, 1 when the program was killed by a signal; 128 + the signal when `run` itself
//! got SIGHUP (129), SIGINT (130), SIGQUIT (131) or SIGTERM (143).

use super::console::{self, ConsoleEvent};
use super::fg::LaunchInfo;
#[cfg(unix)]
use super::fit::tmux_pane;
use super::fit::Window;
use super::grid::Emu;
use super::pr;
use super::ps::{Ps, Tracker, MAX_REPLIES, PROBE_REPLY};
use super::record;
use super::saved::{self, Snapshot};
use super::{hist, local, view, Heard, Meta, Shared};
use crate::by::By;
use crate::id::{clean_name, default_name, session_name, TermId};
use crate::key;
use anyhow::anyhow;
#[cfg(unix)]
use anyhow::Context;
#[cfg(unix)]
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use portable_pty::ExitStatus;
use std::io::{Read, Write};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

#[cfg(unix)]
const SIGHUP: i32 = libc::SIGHUP;
#[cfg(not(unix))]
const SIGHUP: i32 = 1;
#[cfg(all(test, unix))]
const SIGTERM: i32 = libc::SIGTERM;
#[cfg(all(test, not(unix)))]
const SIGTERM: i32 = 15;

/// How often a synchronized update whose end never came is checked for its timeout.
const TICK: Duration = Duration::from_millis(50);
/// How long viewers get to be told the program ended.
const VIEWERS_WAIT: Duration = Duration::from_secs(1);
/// How long the program's last output gets to come in after it exited. A process it left behind can keep the pty
/// open for ever.
const DRAIN_WAIT: Duration = Duration::from_secs(1);
/// How long the program gets to end on SIGHUP before it is killed.
#[cfg(unix)]
const KILL_WAIT: Duration = Duration::from_secs(1);
/// How long the program gets to end after closing ConPTY before `TerminateProcess`.
#[cfg(windows)]
const WIN_KILL_WAIT: Duration = Duration::from_secs(2);
/// How long the end of run waits for the disk.
const DISK_WAIT: Duration = Duration::from_millis(500);
/// The size when the window's cannot be read.
const DEFAULT_SIZE: (u16, u16) = (80, 24);
/// A snapshot is written once nothing changed for this long.
const SNAPSHOT_QUIET: Duration = Duration::from_secs(2);
/// ... or once things kept changing for this long, so a program that never settles is still saved.
const SNAPSHOT_MAX_WAIT: Duration = Duration::from_secs(10);
/// How long a restored terminal waits for its shell's first prompt before it pre-types the command anyway, when the
/// shell has no hook to mark its prompts.
const PREFILL_WAIT: Duration = Duration::from_secs(2);
/// How long a restored terminal waits for a hooked shell's first prompt; past it the command is not typed at all.
const PREFILL_HOOKED_WAIT: Duration = Duration::from_secs(30);
/// How often, and how far apart, a snapshot to restore that cannot be read is tried again.
const RESTORE_TRIES: u32 = 5;
const RESTORE_GAP: Duration = Duration::from_millis(200);
/// How long after the program exited by itself a signal to `run` still counts as the reason (a shutdown that
/// stopped the program first, which caught its SIGTERM and exited cleanly).
const LATE_SIGNAL_WAIT: Duration = Duration::from_millis(150);
/// The shells a snapshot names as its shell when one is the command.
const SHELLS: [&str; 11] = ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "cmd", "powershell", "pwsh"];

/// Whether `prog`, a program's name, is one of the shells a terminal runs (`.exe` and case aside).
pub(crate) fn is_shell(prog: &str) -> bool {
    let p = prog.to_ascii_lowercase();
    SHELLS.contains(&p.strip_suffix(".exe").unwrap_or(&p))
}

fn default_shell() -> String {
    #[cfg(unix)]
    {
        std::env::var("SHELL").unwrap_or_default()
    }
    #[cfg(windows)]
    {
        std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into())
    }
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(unix)]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
    }
}

pub struct RunOpts {
    pub name: Option<String>,
    /// `$HOME` when not given.
    pub cwd: Option<PathBuf>,
    /// The `term` directory holding `pty/`.
    pub dir: PathBuf,
    pub ticket: Option<String>,
    /// Empty: the user's login shell.
    pub command: Vec<String>,
    /// Answer the OSC 7501 probe and track the program's status (`programStatus` in term.json).
    pub program_status: bool,
    /// Give the program an OSC 7577 token and take its reports (`programResume` in term.json).
    pub program_resume: bool,
    /// Start zsh, bash and fish through the shell hook (`shellHook` in term.json).
    pub shell_hook: bool,
    /// Whether the timeline is switched on at the start (`history` in term.json).
    pub history: bool,
    /// The key of the terminal to restore (`saved/<key>.json`): its key, name, directory, environments and command.
    pub restore: Option<String>,
    /// The command a restored terminal pre-types is run at once (`--enter`), not left for the user to press Enter.
    pub enter: bool,
    /// A restored terminal pre-types nothing (`--bare`): what runs in it is typed by `serve`, through the gates, once its shell is
    /// at its first prompt (kept-restart spec §4; on Windows too, boot-resume spec §9).
    pub bare: bool,
    /// Who opened this terminal (`--by`), overriding `RAPP_TERM_BY` when given (used on Windows across `rapp-svc`).
    pub by: Option<crate::by::By>,
}

/// Standard input is not a terminal.
#[derive(Debug)]
pub struct NoTerminal;

impl std::fmt::Display for NoTerminal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("rapp-term run needs a terminal window")
    }
}

impl std::error::Error for NoTerminal {}

/// How to start the command through the shell hook; none when it is not a hooked shell or the hook files cannot be
/// written (the shell then starts as it is).
fn hook_launch(opts: &RunOpts, restore: Option<&super::shell::Restore>) -> Option<super::shell::Launch> {
    let zdotdir = std::env::var_os("ZDOTDIR");
    // A ZDOTDIR that is not UTF-8 could not be put back as it was: no hook rather than the wrong startup files.
    let zdotdir = match &zdotdir {
        Some(z) => Some(z.to_str()?),
        None => None,
    };
    let dir = super::shell::install(&opts.dir).ok()?;
    let l = super::shell::launch(&opts.command, &dir, zdotdir, restore)?;
    // The AI CLIs' defaults, for the hook's functions of their names (model tier spec §3).
    let codex = crate::ai_start::codex_dir(home_dir().as_deref());
    let crew = opts.by.is_some() || crate::by::from_env().is_some();
    let mut env = crate::ai_start::env(codex.as_deref());
    env.extend(crate::ai_start::check_env(crew));
    // The line about this device's Host for AI tools started in here (reliability step 1 §10), read once at the start.
    let cfg = crate::config::load(&crate::config::beside(&opts.dir)).unwrap_or_default();
    let host = opts.dir.parent().and_then(crate::ai_start::host_now);
    env.extend(crate::ai_start::host_hint_env(&cfg, host.as_deref(), opts.name.as_deref()));
    Some(l.with_env(env, &crate::ai_start::vars()))
}

/// Whether the restored command is to be pre-typed now. A hooked shell marks its prompts, so it is typed only at the
/// first one: whatever asks something before it (a `[Y/n]` in a startup file) must not get the command as its
/// answer, and a shell that shows no prompt in `PREFILL_HOOKED_WAIT` never gets it. Without the hook there is no
/// mark to wait for: it is typed after `PREFILL_WAIT`.
async fn prefill_due(prompted: &tokio::sync::Notify, hooked: bool) -> bool {
    match hooked {
        true => tokio::time::timeout(PREFILL_HOOKED_WAIT, prompted.notified()).await.is_ok(),
        false => {
            let _ = tokio::time::timeout(PREFILL_WAIT, prompted.notified()).await;
            true
        }
    }
}

/// The key of a new terminal, and whether its timeline is this terminal's ([`Meta::timeline`]). Called with the name lock held.
/// When none can be claimed, as `hist/` cannot be written, it is the next one that no terminal and no timeline has.
fn new_key(dir: &Path, live: &[local::Status], now: u64) -> (String, bool) {
    let taken = |k: &str| live.iter().any(|s| s.key.as_deref() == Some(k)) || saved::path(dir, k).exists();
    while let Ok(key) = hist::claim(dir, now) {
        // One given without a claim has no file in `hist/` to say so. The empty one made now stays, so that the next is another.
        if !taken(&key) {
            return (key, true);
        }
    }
    let mut key = key::after(None, now);
    while taken(&key) || hist::path(dir, &key).exists() {
        key = key::after(Some(&key), now);
    }
    (key, false)
}

/// What a restored terminal pre-types: nothing when it is `bare`, and its prompt is then free for what `serve` types
/// (kept-restart spec §4, boot-resume spec §9).
fn bare_prefill(shared: &Shared, bare: bool, text: Option<String>) -> Option<String> {
    if !bare {
        return text;
    }
    shared.shell.lock().unwrap_or_else(|e| e.into_inner()).prefill = false;
    None
}

/// Run the program until it exits or the window goes; its exit code.
pub async fn run(mut opts: RunOpts) -> anyhow::Result<i32> {
    // Windows: refuse to start rather than silently falling back to the system ConPTY.
    #[cfg(windows)]
    if super::conpty::bundled_dll_path().map(|p| !p.is_file()).unwrap_or(true) {
        return Err(anyhow!(super::conpty::MISSING_DLL));
    }
    if !console::is_terminal() {
        return Err(NoTerminal.into());
    }
    // First, so that a window closed during setup still ends run the way it should.
    let mut con = console::console();
    let events = con.events();
    local::ensure_dirs(&opts.dir)?;
    let token: Arc<str> = local::token(&opts.dir)?.into();
    let pid = std::process::id();
    let _ = local::endpoint_path(&opts.dir, pid)?;
    let command = match opts.command.is_empty() {
        true => default_shell(),
        false => opts.command.join(" "),
    };
    let base = match &opts.name {
        Some(n) => session_name(n).ok_or_else(|| anyhow!("invalid name"))?,
        None => session_name(default_name(&command)).unwrap_or_else(|| "shell".into()),
    };
    let (rows, cols) = con.size().unwrap_or((DEFAULT_SIZE.1, DEFAULT_SIZE.0));
    // The terminal to restore: its snapshot, unless there is none for the key. One that cannot be read stops run
    // rather than start a new terminal beside it.
    let mut restoring = match opts.restore.clone() {
        Some(k) => {
            let dir = opts.dir.clone();
            tokio::task::spawn_blocking(move || saved::to_restore(&dir, &k, RESTORE_TRIES, RESTORE_GAP)).await??
        }
        None => None,
    };

    // The name (and a restored key): picked and bound under the lock, so two runs starting together never get the same.
    let dir = opts.dir.clone();
    let lock = tokio::task::spawn_blocking(move || local::name_lock(&dir)).await??;
    let live = local::scan(&opts.dir, &token).await;
    // A key that is live already is that terminal's: this one starts as a new terminal.
    // So is one whose holder is alive but too busy to answer the scan.
    let live_key = |r: &saved::Snapshot| {
        live.iter().any(|s| s.key.as_deref() == Some(r.key.as_str()))
            || r.pid != Some(pid) && saved::held(&opts.dir, r, saved::boot_time())
    };
    if restoring.as_ref().is_some_and(live_key) {
        restoring = None;
    }
    // Switched off since: what was reported before is not used either.
    if let Some(r) = restoring.as_mut().filter(|_| !opts.program_resume) {
        r.resume = None;
    }
    let (key, timeline) = match &restoring {
        Some(r) => (r.key.clone(), true),
        None => new_key(&opts.dir, &live, now()),
    };
    let taken: Vec<String> = live.into_iter().map(|s| s.name).collect();
    let base = restoring.as_ref().and_then(|r| session_name(&r.name)).unwrap_or(base);
    let name = local::pick_name(&base, &taken);
    let named = restoring.as_ref().map_or(opts.name.is_some(), |r| r.named);
    // Only a name somebody asked for makes a copy: a shell called after its program asked for none. One restored under
    // its own name is the copy it was.
    let base = match () {
        _ if !named => None,
        _ if name == base => restoring.as_ref().and_then(|r| r.base.clone()),
        _ => Some(base),
    };
    let by = restoring
        .as_ref()
        .map_or_else(|| opts.by.clone().or_else(crate::by::from_env), |r| r.by.clone());
    let started = restoring.as_ref().map_or_else(now, |r| r.started);
    // What a restored terminal pre-types, and so which way it takes its program's conversation up: told from its first status on.
    let fill = restoring.as_ref().and_then(|r| {
        let locale = super::resume::locale(|k| Some(std::env::var_os(k)?.to_string_lossy().into_owned()));
        super::resume::fill(r, &shell_of(&opts.command), &|| super::resume::is_utf8(&locale), |d| Path::new(d).is_dir())
    });
    let filled = restoring.as_ref().map(|_| fill.as_ref().map_or("none", |f| f.how));
    // Whoever opens it again, which `by` does not tell.
    let start = match (now(), opts.by.clone().or_else(crate::by::from_env)) {
        (at, by) if restoring.is_some() => {
            // What it pre-types, as a command is kept: without the handle of the conversation (`convo` says by which).
            let cmd = fill.as_ref().and_then(|f| saved::clean_cmd(&super::resume::split_convo(&f.text).0).0).map(|c| super::mask::mask(&c));
            hist::Line::Resume { at, by, convo: filled.map(Into::into), cmd }
        }
        (at, by) => hist::Line::Open { at, by },
    };
    let (input, input_rx) = mpsc::unbounded_channel();
    let ai_record = home_dir().map(|h| super::ai::record_path(&h, &key));
    let shared = Arc::new(Shared {
        emu: Mutex::new(Emu::new(cols, rows)),
        rev: watch::channel(0).0,
        input,
        meta: Meta { key, timeline, name: Mutex::new(name), base: Mutex::new(base), command, shell: shell_of(&opts.command), started, pid, ticket: opts.ticket.clone(), named: AtomicBool::new(named), by },
        viewers: AtomicU32::new(0),
        ended: watch::channel(false).0,
        activity: AtomicU64::new(now()),
        fit: Mutex::default(),
        ps: Mutex::new(None),
        tracker: Mutex::new(None),
        title: Mutex::new(None),
        fg: Mutex::default(),
        fg_rev: watch::channel(0).0,
        ai: Mutex::new(super::ai::Watch::new(ai_record)),
        shell: Mutex::default(),
        resumes: Mutex::default(),
        input_at: AtomicU64::new(0),
        typed_at: AtomicU64::new(0),
        input_ms: AtomicU64::new(0),
        seq_ms: AtomicU64::new(0),
        working_ms: AtomicU64::new(0),
        next: Mutex::new(None),
        ps_seq: AtomicU64::new(0),
        shell_last: AtomicBool::new(false),
        dirty: watch::channel(0).0,
        clip: watch::channel("".into()).0,
        tty: con.name(),
        term_program: term_program(),
        #[cfg(unix)]
        pty: std::sync::OnceLock::new(),
        #[cfg(windows)]
        child_pid: std::sync::OnceLock::new(),
        first: Mutex::new(restoring.as_ref().and_then(|r| r.first.clone())),
        end: tokio::sync::Notify::new(),
        end_by: Default::default(),
        parking: AtomicBool::new(false),
        tagging: AtomicBool::new(false),
        tag_tries: Default::default(),
        tag_prog: Default::default(),
        local: opts.dir.parent().map(Path::to_path_buf),
        parked: AtomicBool::new(false),
        filled: filled.map_or_else(std::sync::OnceLock::new, std::sync::OnceLock::from),
        prompted: tokio::sync::Notify::new(),
        secret_asked: AtomicBool::new(false),
        tap: std::sync::OnceLock::new(),
        window_card: Mutex::new(None),
        window_answer: Mutex::new(None),
        window_off: AtomicU64::new(0),
        // Before this holder's own socket/port file is there; one above it is another's.
        nested: super::window_card::under_holder(pid, &opts.dir),
        start_dir: Default::default(),
        // Where it went on with a timeline: only that tells what became of it. `run_unix`/`run_win` takes it back while that is off.
        convo: Mutex::new(super::convo::Now {
            known: restoring.as_ref().and_then(|r| r.convo.clone()).filter(|_| timeline),
            no_tag: false,
        }),
        first_in: Mutex::new(super::first_in::FirstIn::new(now_ms())),
    });
    let (listener, path) = local::listen(&opts.dir, pid).await?;
    let bound = Bound(path);
    // Accepting before the lock goes, so the next run's scan finds this one answering.
    tokio::spawn(accept(listener, shared.clone(), token));
    drop(lock);

    let restore = restoring.as_ref().map(|r| super::shell::Restore { venv: r.venv.clone(), conda: r.conda.clone() });
    let hook = if opts.shell_hook { hook_launch(&opts, restore.as_ref()) } else { None };
    shared.shell.lock().unwrap_or_else(|e| e.into_inner()).hook = hook.is_some();
    // The restored command waits for the user, pre-typed; its directory and (through the hook) environments are
    // the snapshot's until the shell reports its own. One that cannot be typed waits too, for the next restore.
    if let Some(r) = &restoring {
        // Over the one given: a session is often found only from the directory it was in.
        let dir = fill.as_ref().and_then(|f| f.cwd.clone());
        if let Some(d) = &dir {
            opts.cwd = Some(d.into());
        }
        let mut st = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
        st.pending = super::resume::waiting(r, &shell_of(&opts.command));
        st.pending_resume = r.resume.clone().filter(saved::Resume::ok);
        st.prefill = fill.is_some();
        st.cwd = dir.or_else(|| r.cwd.clone());
        if hook.is_some() {
            (st.venv, st.conda, st.conda_name) = (r.venv.clone(), r.conda.clone(), r.conda_name.clone());
        }
    }
    let reported = fill.as_ref().is_some_and(|f| f.reported);
    let prefill_text = fill.map(|f| f.text);
    let start_dir = restoring.as_ref().and_then(|r| r.cwd.as_ref()).map(PathBuf::from).filter(|d| d.is_dir());
    // Where it opens, as below: a path on its screen may be written from there (SF-261213-30).
    if let Some(d) = opts.cwd.clone().or_else(|| start_dir.clone()).or_else(home_dir) {
        let _ = shared.start_dir.set(d);
    }

    #[cfg(unix)]
    {
        run_unix(opts, con, events, shared, bound, cols, rows, hook, prefill_text, reported, start_dir, start, input_rx).await
    }
    #[cfg(windows)]
    {
        run_win(opts, con, events, shared, bound, cols, rows, hook, prefill_text, reported, start_dir, start, input_rx).await
    }
}

/// `reported`: `prefill_text` is a command the terminal's program reported. `start`: the line its timeline goes on with.
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
async fn run_unix(
    opts: RunOpts,
    mut con: Box<dyn console::Console>,
    mut events: mpsc::UnboundedReceiver<ConsoleEvent>,
    shared: Arc<Shared>,
    bound: Bound,
    cols: u16,
    rows: u16,
    hook: Option<super::shell::Launch>,
    prefill_text: Option<String>,
    reported: bool,
    start_dir: Option<PathBuf>,
    start: hist::Line,
    input_rx: mpsc::UnboundedReceiver<Vec<u8>>,
) -> anyhow::Result<i32> {
    let pair = native_pty_system()
        .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
        .map_err(|_| anyhow!("cannot open a pty"))?;
    let mut cmd = match opts.command.split_first() {
        None => CommandBuilder::new_default_prog(),
        Some((program, args)) => {
            let mut c = CommandBuilder::new(program);
            match &hook {
                Some(l) => {
                    c.args(&l.args);
                    for (k, v) in &l.set {
                        c.env(k, v);
                    }
                    for k in &l.unset {
                        c.env_remove(k);
                    }
                }
                None => c.args(args),
            }
            c
        }
    };
    // The id the list reports for this terminal, so `rapp emit` can say which terminal it came from.
    cmd.env("RAPP_TERM", TermId { backend: "pty".into(), host: None, name: shared.meta.key.clone() }.to_string());
    // It says who opened this terminal, not one opened from it.
    cmd.env_remove(crate::by::ENV);
    // No startup file is to ask before the first prompt (term-commands spec §15.2).
    for (k, v) in super::shell::quiet_start(|k| std::env::var_os(k).is_some()) {
        cmd.env(k, v);
    }
    // Never the token of a terminal that this one runs in: no report made with it would count here.
    let euid = unsafe { libc::geteuid() };
    match resume_token(opts.program_resume, euid) {
        Some(token) => {
            cmd.env(pr::TOKEN_ENV, token.as_str());
            let mut table = pr::Table::new(token, euid);
            if reported {
                table.restored();
            }
            *shared.resumes.lock().unwrap_or_else(|e| e.into_inner()) = Some(table);
        }
        None => cmd.env_remove(pr::TOKEN_ENV),
    }
    if let Some(d) = opts.cwd.clone().or(start_dir).or_else(home_dir) {
        cmd.cwd(d);
    }
    // The program's own words may quote the command, so they are not passed on.
    let mut child = pair.slave.spawn_command(cmd).map_err(|_| anyhow!("could not start the program"))?;
    drop(pair.slave);
    let mut killer = child.clone_killer();
    let child_pid = child.process_id();
    let (from_pty, to_pty) = match (pair.master.try_clone_reader(), pair.master.take_writer()) {
        (Ok(r), Ok(w)) => (r, w),
        _ => {
            let _ = killer.kill();
            return Err(anyhow!("cannot use the pty"));
        }
    };
    if let Err(e) = con.enter_raw().context("cannot put the window in raw mode") {
        let _ = killer.kill();
        return Err(e);
    }

    let (drained_tx, drained) = oneshot::channel();
    let is_tty = console::is_stdout_terminal();
    let pane = tmux_pane();
    // Its tmux session has its name in it (Linux alignment check #4).
    if let Some(p) = &pane {
        super::launch::tmux_rename(p, &shared.meta.name(), shared.meta.ticket.as_deref().unwrap_or(&shared.meta.key));
    }
    let mut win_obj = Window::new(std::io::stdout()).tty(is_tty).tmux(pane);
    if is_tty {
        win_obj = win_obj.titles(home_dir().unwrap_or_default());
    }
    let window = Arc::new(Mutex::new(win_obj));
    let (sh, win) = (shared.clone(), window.clone());
    let tracker = opts.program_status.then(Tracker::default);
    // A copy of the master of its own, to look up the foreground group the moment a title or a Ctrl-O arrives.
    let fg_fd = pair.master.as_raw_fd().and_then(|fd| {
        let d = unsafe { libc::dup(fd) };
        // SAFETY: a descriptor `dup` just made, owned by nobody else.
        (d >= 0).then(|| unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(d) })
    });
    if let Some(fd) = fg_fd {
        let _ = shared.pty.set((fd, child_pid.unwrap_or(0)));
    }
    if !opts.history {
        *shared.convo.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
    }
    // Only now that the program runs: what cannot be started leaves an empty timeline, which is cleaned up.
    if shared.meta.timeline {
        record::spawn(shared.clone(), opts.dir.clone(), start, opts.history);
    }
    std::thread::spawn(move || pump_output(from_pty, &win, &sh, drained_tx, Emu::feed, tracker, fresh_fg));
    let to_window = shared.input.clone();
    // It may stay blocked on a read when run ends; the process exits under it.
    let kb = shared.clone();
    std::thread::spawn(move || pump_keyboard(to_window, &kb));
    std::thread::spawn(move || pump_input(to_pty, input_rx));
    let (exit_tx, mut exited) = oneshot::channel();
    std::thread::spawn(move || {
        let _ = exit_tx.send(child.wait());
    });

    // The only writer of this terminal's snapshot (`saved::write` has one temporary file per key and process).
    let snapshots = tokio::spawn(keep_snapshot(shared.clone(), opts.dir.clone()));
    let prefill_text = bare_prefill(&shared, opts.bare, prefill_text);
    spawn_prefill_with(&shared, prefill_text, hook.is_some(), opts.enter);

    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut fg_tick = tokio::time::interval(FG_EVERY);
    fg_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut leftover_probes = 0;
    let mut stale = Stale::default();
    let end = loop {
        tokio::select! {
            // A signal first: a shutdown that stops everything ends the program too, and the snapshot is kept then.
            biased;
            Some(ev) = events.recv() => match ev {
                ConsoleEvent::Stop(sig) => break End::Signal(sig),
                ConsoleEvent::Closed => break End::Signal(SIGHUP),
                ConsoleEvent::Resized { rows, cols } => resize(pair.master.as_ref(), &shared, cols, rows),
            },
            _ = shared.end.notified() => break End::Ended,
            status = &mut exited => break exit_end(status),
            _ = fg_tick.tick() => {
                probe_fg(&shared, pair.master.process_group_leader(), child_pid.unwrap_or(0));
                follow_ai(&shared);
                follow_asks(&shared);
                forget_need(&shared);
                super::autotag::tick(&shared);
                clear_leftovers(&window, &shared, &mut leftover_probes);
                drop_stale(&shared, &mut stale);
                sweep_resumes(&shared, Instant::now());
            }
            _ = tick.tick() => {
                tick_sync(&shared, Emu::tick);
                resize_window(&window, &shared);
                refresh_title(&window, &shared);
                card_tick(&window, &shared);
            }
        }
    };
    // Stopped before the program is: what it looks like while it goes is not what to restore. Abort and then remove
    // cannot race a write only because the runtime is current_thread and the task writes synchronously: no write is
    // in flight while this code runs.
    snapshots.abort();
    // Put away, its program at rest: what runs now is what to take up again, and the last snapshot may be from before it ran.
    if matches!(end, End::Ended) && shared.parked.load(Ordering::Acquire) {
        let _ = saved::write_unsynced(&opts.dir, &snapshot_of(&shared, &shared.meta.shell, shared.meta.started, now()));
    }
    // Nor is what the program says of itself then.
    let state = shared.ps.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.state.clone());
    let by = shared.end_by.get().cloned().flatten();
    // For the same reason the timeline of a program that is stopped from here ends before that.
    let closing = end.stop_signal().is_some().then(|| close_timeline(&shared, &end, &by));
    let mut front_left = false;
    let code = match (&end, end.stop_signal()) {
        (End::Exited { code, .. }, _) => *code,
        (_, stop) => {
            let sig = stop.unwrap_or(SIGHUP);
            // The hangup stops the program in front too (the shell passes it on, or the pty's end does): it is waited for
            // below, or a kept terminal opened again at once finds its port still taken (fb-ports).
            let front = super::front::front(&shared);
            let _ = killer.kill();
            if tokio::time::timeout(KILL_WAIT, &mut exited).await.is_err() {
                if let Some(p) = child_pid {
                    console::kill_tree(p, true);
                }
                let _ = tokio::time::timeout(KILL_WAIT, &mut exited).await;
            }
            if let Some(g) = front {
                front_left = !super::front::gone(g, super::front::FRONT_WAIT).await;
            }
            128 + sig
        }
    };
    // A clean exit during a shutdown may be the program's answer to a signal that is about to reach run as well.
    let late = async {
        while let Some(ev) = events.recv().await {
            match ev {
                ConsoleEvent::Stop(sig) => return sig,
                ConsoleEvent::Closed => return SIGHUP,
                ConsoleEvent::Resized { .. } => {}
            }
        }
        std::future::pending::<i32>().await
    };
    let end = Arc::new(settle(end, late).await);
    let cut_off = end.cut_off();
    if cut_off {
        let (end, sh, dir, by) = (end.clone(), shared.clone(), opts.dir.clone(), by.clone());
        on_disk(move || finish_record(&end, &sh, &dir, by, state, front_left)).await;
    } else {
        finish_record(&end, &shared, &opts.dir, by.clone(), state, front_left);
    }
    // The last screen is in before anyone is told it was the last; each viewer sends it before saying so.
    let _ = tokio::time::timeout(DRAIN_WAIT, drained).await;
    // One that exited by itself may have said how it stopped just before that.
    let closing = closing.unwrap_or_else(|| close_timeline(&shared, &end, &by));
    shared.ended.send_replace(true);
    let until = Instant::now() + VIEWERS_WAIT;
    while shared.viewers.load(Ordering::Relaxed) > 0 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(bound);
    // Only now: it takes a while, and until the endpoint is gone the terminal counts as one that is open.
    let synced = async {
        if !cut_off {
            let (dir, key) = (opts.dir.clone(), shared.meta.key.clone());
            on_disk(move || saved::sync(&dir, &key)).await;
        }
    };
    tokio::join!(closing, synced);
    drop(con);
    // Last: the marker tells `serve` the window is left empty and can be closed.
    if opts.ticket.is_some() && console::is_stdout_terminal() {
        if let Some(name) = shared.tty.as_deref().and_then(marker_name) {
            let secs = now();
            let _ = std::fs::write(opts.dir.join("ended").join(name), secs.to_string());
        }
    }
    Ok(code)
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
async fn run_win(
    opts: RunOpts,
    mut con: Box<dyn console::Console>,
    mut events: mpsc::UnboundedReceiver<ConsoleEvent>,
    shared: Arc<Shared>,
    bound: Bound,
    cols: u16,
    rows: u16,
    hook: Option<super::shell::Launch>,
    prefill_text: Option<String>,
    reported: bool,
    start_dir: Option<PathBuf>,
    start: hist::Line,
    input_rx: mpsc::UnboundedReceiver<Vec<u8>>,
) -> anyhow::Result<i32> {
    let mut pty = super::conpty::ConPty::open_beside_exe(cols, rows)?;
    let (program, args, mut env_set, mut env_unset) = match opts.command.split_first() {
        None => (default_shell(), Vec::new(), Vec::new(), Vec::new()),
        Some((prog, rest)) => match &hook {
            Some(l) => (prog.clone(), l.args.clone(), l.set.clone(), l.unset.clone()),
            None => (prog.clone(), rest.to_vec(), Vec::new(), Vec::new()),
        },
    };
    env_set.push((
        "RAPP_TERM".into(),
        TermId { backend: "pty".into(), host: None, name: shared.meta.key.clone() }.to_string(),
    ));
    env_unset.push(crate::by::ENV.into());
    // No startup file is to ask before the first prompt (term-commands spec §15.2).
    env_set.extend(super::shell::quiet_start(|k| std::env::var_os(k).is_some()));
    let uid = super::fg::own_uid();
    match resume_token(opts.program_resume, uid) {
        Some(token) => {
            env_set.push((pr::TOKEN_ENV.into(), token.as_str().into()));
            let mut table = pr::Table::new(token, uid);
            if reported {
                table.restored();
            }
            *shared.resumes.lock().unwrap_or_else(|e| e.into_inner()) = Some(table);
        }
        None => env_unset.push(pr::TOKEN_ENV.into()),
    }
    let cwd_dir = opts.cwd.clone().or(start_dir).or_else(home_dir);
    // Seed the foreground directory with the starting directory so unhooked shells (cmd.exe) report it immediately.
    if let Some(initial_cwd) = cwd_dir.clone().or_else(|| std::env::current_dir().ok()) {
        shared.fg.lock().unwrap_or_else(|e| e.into_inner()).cwd = Some(initial_cwd);
    }
    let child = pty
        .spawn(&program, &args, cwd_dir.as_deref(), &env_set, &env_unset)
        .map_err(|_| anyhow!("could not start the program"))?;
    let child = Arc::new(child);
    let child_pid = child.pid();
    let _ = shared.child_pid.set(child_pid);
    let (from_pty, to_pty) = match (pty.take_reader(), pty.take_writer()) {
        (Some(r), Some(w)) => (r, w),
        _ => {
            pty.close();
            child.terminate();
            return Err(anyhow!("cannot use the pty"));
        }
    };
    if let Err(e) = con.enter_raw() {
        pty.close();
        child.terminate();
        return Err(e.into());
    }
    let pty = Arc::new(pty);

    let (drained_tx, drained) = oneshot::channel();
    let is_tty = console::is_stdout_terminal();
    let mut win_obj = Window::new(console::win::WinStdout).tty(is_tty);
    if is_tty {
        win_obj = win_obj.titles(home_dir().unwrap_or_default());
    }
    let window = Arc::new(Mutex::new(win_obj));
    let (sh, win) = (shared.clone(), window.clone());
    let tracker = opts.program_status.then(Tracker::default);
    if !opts.history {
        *shared.convo.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
    }
    if shared.meta.timeline {
        record::spawn(shared.clone(), opts.dir.clone(), start, opts.history);
    }
    let fresh_fg = move |sh: &Shared| {
        probe_fg(sh, super::fg::foreground(child_pid), child_pid);
    };
    std::thread::spawn(move || pump_output(from_pty, &win, &sh, drained_tx, Emu::feed, tracker, fresh_fg));
    let to_window = shared.input.clone();
    let kb = shared.clone();
    std::thread::spawn(move || pump_keyboard(to_window, &kb));
    std::thread::spawn(move || pump_input(Box::new(to_pty), input_rx));
    let (exit_tx, mut exited) = oneshot::channel();
    let waiter = child.clone();
    std::thread::spawn(move || {
        let _ = exit_tx.send(waiter.wait());
    });

    let snapshots = tokio::spawn(keep_snapshot(shared.clone(), opts.dir.clone()));
    let prefill_text = bare_prefill(&shared, opts.bare, prefill_text);
    spawn_prefill_with(&shared, prefill_text, hook.is_some(), opts.enter);

    let mut tick = tokio::time::interval(TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut fg_tick = tokio::time::interval(FG_EVERY);
    fg_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut leftover_probes = 0;
    let mut stale = Stale::default();
    let end = loop {
        tokio::select! {
            biased;
            Some(ev) = events.recv() => match ev {
                ConsoleEvent::Closed => break End::Signal(SIGHUP),
                ConsoleEvent::Stop(sig) => break End::Signal(sig),
                ConsoleEvent::Resized { rows, cols } => {
                    let _ = pty.resize(cols, rows);
                    guarded(&shared, Some((cols, rows)), |emu| emu.resize(cols, rows));
                    shared.rev.send_modify(|r| *r += 1);
                }
            },
            _ = shared.end.notified() => break End::Ended,
            status = &mut exited => break win_exit_end(status),
            _ = fg_tick.tick() => {
                probe_fg(&shared, super::fg::foreground(child_pid), child_pid);
                super::autotag::tick(&shared);
                clear_leftovers(&window, &shared, &mut leftover_probes);
                drop_stale(&shared, &mut stale);
                sweep_resumes(&shared, Instant::now());
            }
            _ = tick.tick() => {
                tick_sync(&shared, Emu::tick);
                resize_window(&window, &shared);
                refresh_title(&window, &shared);
                card_tick(&window, &shared);
            }
        }
    };
    snapshots.abort();
    if matches!(end, End::Ended) && shared.parked.load(Ordering::Acquire) {
        let _ = saved::write_unsynced(&opts.dir, &snapshot_of(&shared, &shared.meta.shell, shared.meta.started, now()));
    }
    let state = shared.ps.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|p| p.state.clone());
    let by = shared.end_by.get().cloned().flatten();
    let closing = end.stop_signal().is_some().then(|| close_timeline(&shared, &end, &by));
    // What the close ends besides the shell is waited for below, as on unix (fb-ports): Windows gives it a few seconds after
    // its close event, and until then it may hold its port.
    let front = end.stop_signal().and_then(|_| super::front::front(child_pid));
    // Closing the pseudo console ends attached processes and tells OpenConsole.exe to flush remaining output to
    // `pump_output` and close its write pipe, so `drained` completes without stalling.
    let closer = pty.clone();
    tokio::task::spawn_blocking(move || closer.close());
    let code = match &end {
        End::Exited { code, .. } => *code,
        End::Ended => {
            if tokio::time::timeout(WIN_KILL_WAIT, &mut exited).await.is_err() {
                child.terminate();
                let _ = tokio::time::timeout(Duration::from_secs(1), &mut exited).await;
            }
            // Exit 0 when rApp ended the terminal so a Windows Terminal tab closes by itself (spec §9.4).
            0
        }
        End::Signal(sig) => {
            if tokio::time::timeout(WIN_KILL_WAIT, &mut exited).await.is_err() {
                child.terminate();
                let _ = tokio::time::timeout(Duration::from_secs(1), &mut exited).await;
            }
            128 + *sig
        }
    };
    let front_left = match front {
        Some(p) => !super::front::gone(p, super::front::FRONT_WAIT).await,
        None => false,
    };
    let end = Arc::new(end);
    let cut_off = end.cut_off();
    if cut_off {
        let (end, sh, dir, by) = (end.clone(), shared.clone(), opts.dir.clone(), by.clone());
        on_disk(move || finish_record(&end, &sh, &dir, by, state, front_left)).await;
    } else {
        finish_record(&end, &shared, &opts.dir, by.clone(), state, front_left);
    }
    let _ = tokio::time::timeout(DRAIN_WAIT, drained).await;
    let closing = closing.unwrap_or_else(|| close_timeline(&shared, &end, &by));
    shared.ended.send_replace(true);
    let until = Instant::now() + VIEWERS_WAIT;
    while shared.viewers.load(Ordering::Relaxed) > 0 && Instant::now() < until {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    drop(bound);
    let synced = async {
        if !cut_off {
            let (dir, key) = (opts.dir.clone(), shared.meta.key.clone());
            on_disk(move || saved::sync(&dir, &key)).await;
        }
    };
    tokio::join!(closing, synced);
    drop(con);
    Ok(code)
}

#[cfg(windows)]
fn win_exit_end(status: Result<std::io::Result<u32>, oneshot::error::RecvError>) -> End {
    match status {
        Ok(Ok(code)) => End::Exited { code: code as i32, signaled: false },
        _ => End::Exited { code: 1, signaled: true },
    }
}

/// [`spawn_prefill_with`], left for the user to run.
#[cfg(test)]
fn spawn_prefill(shared: &Arc<Shared>, prefill_text: Option<String>, hooked: bool) {
    spawn_prefill_with(shared, prefill_text, hooked, false);
}

/// Pre-types the command of a restored terminal once it is due ([`prefill_due`]); with `enter`, an Enter behind it runs it.
fn spawn_prefill_with(shared: &Arc<Shared>, prefill_text: Option<String>, hooked: bool, enter: bool) {
    if let Some(text) = prefill_text {
        let sh = shared.clone();
        tokio::spawn(async move {
            let due = prefill_due(&sh.prompted, hooked).await;
            // No line end of its own, nor any other control character: only the Enter asked for runs it.
            let text: String = text.chars().filter(|c| !c.is_control()).collect();
            let mut line = sh.shell.lock().unwrap_or_else(|e| e.into_inner());
            line.prefill = false;
            if due && !text.is_empty() {
                line.pre_typed();
                let mut bytes = text.into_bytes();
                if enter {
                    bytes.push(b'\r');
                }
                let _ = sh.input.send(bytes);
            }
        });
    }
}

/// How often the foreground program is looked up.
const FG_EVERY: Duration = Duration::from_secs(1);

/// The marker's file name for a tty path: its basename (`/dev/ttys012` gives `ttys012`).
#[cfg_attr(not(unix), allow(dead_code))]
fn marker_name(tty: &str) -> Option<String> {
    let base = tty.rsplit('/').next()?;
    (!base.is_empty()).then(|| base.to_string())
}

/// The holder's `TERM_PROGRAM`, read once: the app its window is in. Empty is none.
fn term_program() -> Option<String> {
    if let Some(v) = std::env::var("TERM_PROGRAM").ok().filter(|v| !v.is_empty()) {
        return Some(v);
    }
    #[cfg(windows)]
    if std::env::var_os("WT_SESSION").is_some_and(|v| !v.is_empty()) {
        return Some("Windows Terminal".into());
    }
    None
}

/// Reads the foreground group into `shared.fg`; on a change bumps `shared.fg_rev`.
fn probe_fg(shared: &Shared, pgrp: Option<i32>, child_pid: u32) {
    let mut fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
    let was = fg.prog.clone();
    let changed = fg.update(pgrp, child_pid);
    if let Some(tap) = shared.tap.get().filter(|_| fg.prog != was) {
        tap.prog(fg.prog.as_deref());
    }
    drop(fg);
    if changed {
        shared.fg_rev.send_modify(|v| *v += 1);
        shared.touch();
    }
}

/// A program in front: the shell no longer waits for the person ([`ShellState::need`](super::shell::ShellState::need)).
/// Not from [`probe_fg`], which runs with `shell` locked at times.
#[cfg(unix)]
fn forget_need(shared: &Shared) {
    let program = {
        let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
        fg.probed && !fg.shell
    };
    if program && shared.shell.lock().unwrap_or_else(|e| e.into_inner()).need.take().is_some() {
        shared.touch();
    }
}

/// Reads what an AI CLI that came to the front was started with (model-tier plan, segment 2). Once per program, never on
/// the way of what is typed; what cannot be read says nothing.
#[cfg(unix)]
fn follow_ai(shared: &Shared) {
    let (prog, pgrp) = {
        let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
        (fg.prog.clone(), fg.pgrp)
    };
    let mut ai = shared.ai.lock().unwrap_or_else(|e| e.into_inner());
    ai.follow(prog.as_deref(), pgrp, now(), |pid, prog| {
        let argv = super::fg::launch_info(pid).map(|(argv, _)| argv).unwrap_or_default();
        // The whole environment, for a few names in it; dropped here.
        let env = super::ai::reads_env(prog).then(|| super::fg::program_env(pid)).flatten();
        let get = |k: &str| env.as_ref()?.iter().find(|(n, _)| n.to_str() == Some(k)).map(|(_, v)| v.to_string_lossy().into_owned());
        super::ai::at_start(prog, &argv, &get, home_dir().as_deref())
    });
}

/// agy's status line says an approval waits, a subagent's too, which its OSC 7501 status may tell as `working` (fb-needs):
/// a question while no report came after it ([`Tracker::statusline_asks`]).
#[cfg(unix)]
fn follow_asks(shared: &Shared) {
    let (prog, pgrp) = {
        let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
        (fg.prog.clone(), fg.pgrp)
    };
    let at = shared.ai.lock().unwrap_or_else(|e| e.into_inner()).asks(prog.as_deref(), pgrp);
    let mut ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut tracker = shared.tracker.lock().unwrap_or_else(|e| e.into_inner());
    if tracker.is_some() {
        retrack(shared, &mut ps, &mut tracker, |t| t.statusline_asks(at, now()));
    }
}

/// [`probe_fg`] now. Nothing before the pty is there.
pub(super) fn fresh_fg(shared: &Shared) {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        if let Some((fd, child_pid)) = shared.pty.get() {
            let g = unsafe { libc::tcgetpgrp(fd.as_raw_fd()) };
            probe_fg(shared, (g > 0).then_some(g), *child_pid);
        }
    }
    #[cfg(windows)]
    if let Some(&child_pid) = shared.child_pid.get() {
        probe_fg(shared, super::fg::foreground(child_pid), child_pid);
    }
}

/// Whether the terminal's own shell is in front. By name too: after `exec vim`, or a command run without a shell,
/// the holder's own process is the program.
pub(super) fn own_shell(fg: &super::fg::Fg) -> bool {
    fg.probed && fg.shell && fg.prog.as_deref().is_some_and(|p| SHELLS.contains(&p.to_ascii_lowercase().as_str()))
}

/// Probes in a row that must see the shell in front of a full-screen program's leftovers before they are cleared:
/// one could be the moment the program exits, its own clean-up still on the way.
const LEFTOVER_PROBES: u8 = 2;

/// A full-screen program killed before it cleaned up leaves the alt screen (and mouse reports) on with the shell back
/// in front; the wheel then scrolls nothing, there or in the window. Once `LEFTOVER_PROBES` probes in a row saw that,
/// both are switched off, in the window and the emulator alike, as `printf '\e[?1049l'` would. Never waits for the
/// window, like `resize_window`.
fn clear_leftovers<W: Write>(window: &Mutex<Window<W>>, shared: &Shared, probes: &mut u8) {
    if !own_shell(&shared.fg.lock().unwrap_or_else(|e| e.into_inner())) {
        *probes = 0;
        return;
    }
    // The window's lock first: the output pump writes the window and feeds the emulator under it, so what the
    // emulator has on is what the window has on.
    let mut w = match window.try_lock() {
        Ok(w) => w,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let off = guarded(shared, None, |emu| emu.leftovers()).unwrap_or_default();
    if off.is_empty() {
        *probes = 0;
        return;
    }
    *probes = probes.saturating_add(1);
    if *probes < LEFTOVER_PROBES || !w.at_rest() {
        return;
    }
    // A window that is gone fails quietly; the emulator is cleared all the same.
    let _ = w.output(&off);
    guarded(shared, None, |emu| emu.feed(&off));
    drop(w);
    *probes = 0;
    shared.rev.send_modify(|r| *r += 1);
}

/// Probes in a row that must see the shell in front before a program's status is dropped: one could be the moment the
/// program exits, its last report still on the way.
const STALE_PROBES: u8 = 2;

/// What the main loop keeps for [`drop_stale`] from probe to probe.
#[derive(Default)]
struct Stale {
    /// A probe has seen another program in front: this shell gives its jobs groups of their own. Once set it stays.
    /// One without job control (`sh -c 'claude; …'`, a script) shares its group with the program it runs, and looks
    /// to be in front all the while: there the status of a live program would be dropped.
    jobs: bool,
    /// Probes in a row that saw the shell in front of a status to drop.
    probes: u8,
}

/// A program killed while it worked or waited for an answer never says it is gone, and a shell without prompt marks does
/// not either. Once `STALE_PROBES` probes in a row saw the shell back in front, what only a running program can be (idle,
/// working, blocked) is dropped; done and error stay. The tracker drops it, not `ps` alone: below a child that asks
/// there may be a root that is done.
fn drop_stale(shared: &Shared, stale: &mut Stale) {
    let shell = {
        let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
        stale.jobs |= fg.probed && !fg.shell;
        own_shell(&fg)
    };
    if !shell || !stale.jobs {
        stale.probes = 0;
        return;
    }
    let mut ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut tracker = shared.tracker.lock().unwrap_or_else(|e| e.into_inner());
    if !tracker.as_ref().is_some_and(|t| t.has_transient()) {
        stale.probes = 0;
        return;
    }
    stale.probes += 1;
    if stale.probes < STALE_PROBES {
        return;
    }
    stale.probes = 0;
    let pushed = tracker.as_ref().map(Tracker::pushed);
    retrack(shared, &mut ps, &mut tracker, |t| t.shell_is_back(now()));
    let lost = lost_since(tracker.as_ref(), pushed);
    drop((ps, tracker));
    tell_lost(shared, &lost);
}

/// What the tracker began to note as lost since it said `pushed` ([`Tracker::pushed`]).
fn lost_since(tracker: Option<&Tracker>, pushed: Option<u64>) -> Vec<super::ps::PsLost> {
    match (tracker, pushed) {
        (Some(t), Some(before)) => t.lost_after(before).to_vec(),
        _ => Vec::new(),
    }
}

/// Puts what was lost into the timeline (why and the state, never what the program said), and has the status told again.
fn tell_lost(shared: &Shared, lost: &[super::ps::PsLost]) {
    if lost.is_empty() {
        return;
    }
    if let Some(tap) = shared.tap.get() {
        for l in lost {
            tap.ps_lost(&l.why, l.state.as_deref());
        }
    }
    shared.touch();
}

/// The OSC 7577 token of this terminal; none when that is off, and none for root.
fn resume_token(on: bool, euid: u32) -> Option<pr::Token> {
    if on && euid != 0 { pr::Token::new() } else { None }
}

/// Runs `f` on what the programs reported to be taken up again with; it says whether the choice changed. False when
/// there is no such table (any more): one that `f` panicked on is dropped, as nothing a program prints may end run.
fn with_resumes(shared: &Shared, f: impl FnOnce(&mut pr::Table) -> bool) -> bool {
    let mut resumes = shared.resumes.lock().unwrap_or_else(|e| e.into_inner());
    let Some(t) = resumes.as_mut() else { return false };
    let changed = std::panic::catch_unwind(AssertUnwindSafe(|| f(t)));
    if changed.is_err() {
        *resumes = None;
    }
    drop(resumes);
    if *changed.as_ref().unwrap_or(&true) {
        shared.touch();
    }
    changed.is_ok()
}

/// Takes the OSC 7577 reports in a chunk of output. Without a table the scanner goes too. With the first record the
/// restored command has run, so `pending_resume` goes: it must not come back when the record does not last.
fn feed_resumes(scan: &mut Option<pr::Scanner>, shared: &Shared, bytes: &[u8], procs: &dyn pr::Procs) {
    #[cfg(unix)]
    let root = shared.pty.get().map(|(_, r)| *r);
    #[cfg(windows)]
    let root = shared.child_pid.get().copied();
    let (Some(sc), Some(root)) = (scan.as_mut(), root) else { return };
    let mut changed = false;
    let on = with_resumes(shared, |t| {
        sc.feed(bytes, |body| changed |= t.report(body, root, now(), Instant::now(), procs));
        changed
    });
    // With `resumes` free again.
    if changed && shared.shell.lock().unwrap_or_else(|e| e.into_inner()).pending_resume.take().is_some() {
        shared.touch();
    }
    if !on {
        *scan = None;
    }
}

/// Once a second: the reports of processes that are gone go. Not called any more once run ends: what is there then is
/// what to restore.
fn sweep_resumes(shared: &Shared, at: Instant) {
    with_resumes(shared, |t| t.to_sweep() && t.sweep(at, &pr::System));
}

/// Why the main loop stopped.
#[derive(Debug, PartialEq)]
enum End {
    /// The program exited, with this code; `signaled` when a signal killed it (or its status is unknown).
    Exited { code: i32, signaled: bool },
    /// The `end` op (结束终端, ⌘W): the program is stopped like on SIGHUP.
    Ended,
    /// run got this signal.
    Signal(i32),
}

impl End {
    /// The signal the program is stopped with when run ends it; none when it exited by itself.
    #[cfg_attr(not(unix), allow(dead_code))]
    fn stop_signal(&self) -> Option<i32> {
        match self {
            End::Exited { .. } => None,
            End::Ended => Some(SIGHUP),
            End::Signal(s) => Some(*s),
        }
    }

    /// Whether neither the user nor the program ended it: the terminal is to be restored.
    fn cut_off(&self) -> bool {
        matches!(self, End::Exited { signaled: true, .. } | End::Signal(_))
    }

    /// How a record names it, and whose command it was: `by`, when it was one.
    fn told(&self, by: Option<By>) -> (&'static str, Option<By>) {
        match self {
            End::Exited { signaled: false, .. } => ("exited", None),
            End::Ended => ("ended", by),
            End::Exited { signaled: true, .. } | End::Signal(_) => ("signal", None),
        }
    }
}

/// The ending for the program's exit status.
#[cfg_attr(not(unix), allow(dead_code))]
fn exit_end(status: Result<std::io::Result<ExitStatus>, oneshot::error::RecvError>) -> End {
    let signaled = !matches!(&status, Ok(Ok(s)) if s.signal().is_none());
    End::Exited { code: exit_code(status), signaled }
}

/// A clean exit becomes `Signal` when `late` (a signal to run) comes within `LATE_SIGNAL_WAIT`; any other ending
/// stays as it is, at once.
#[cfg_attr(not(unix), allow(dead_code))]
async fn settle(end: End, late: impl std::future::Future<Output = i32>) -> End {
    match end {
        End::Exited { signaled: false, .. } => match tokio::time::timeout(LATE_SIGNAL_WAIT, late).await {
            Ok(sig) => End::Signal(sig),
            Err(_) => end,
        },
        end => end,
    }
}

/// Does `f`, which waits for the disk, on another thread: who asks for the status meanwhile gets an answer. After
/// `DISK_WAIT` the end of run goes on without it.
async fn on_disk(f: impl FnOnce() + Send + 'static) {
    let _ = tokio::time::timeout(DISK_WAIT, tokio::task::spawn_blocking(f)).await;
}

/// Ends the timeline. It is told with the call; the future waits for the disk, up to `DISK_WAIT`, and is for when the endpoint is gone.
fn close_timeline(shared: &Shared, end: &End, by: &Option<By>) -> impl std::future::Future<Output = ()> {
    let (how, by) = how_ended(end, shared, by.clone());
    let closing = shared.tap.get().map(|t| t.close(hist::Line::End { at: now(), how: how.into(), by }, DISK_WAIT));
    async {
        if let Some(c) = closing {
            c.await;
        }
    }
}

/// [`End::told`], and `parked` for an `end` that a `park` asked for.
fn how_ended(end: &End, shared: &Shared, by: Option<By>) -> (&'static str, Option<By>) {
    match end {
        End::Ended if shared.parked.load(Ordering::Acquire) => ("parked", by),
        _ => end.told(by),
    }
}

/// The snapshot after a run ended: the last one written, with how it ended, the program's `state` before, and for an `end`
/// whose command it was. After a signal from outside (a closed window, a logout or shutdown, an upgrade, a program killed by
/// a signal) the terminal is offered to be restored; one the user ended (the program exited by itself, or `end`) is not.
fn finish_record(end: &End, shared: &Shared, dir: &Path, by: Option<By>, state: Option<String>, front_left: bool) {
    let (how, by) = how_ended(end, shared, by);
    let (meta, at) = (&shared.meta, now());
    let mut s = saved::read(dir, &meta.key).unwrap_or_else(|| snapshot_of(shared, &meta.shell, meta.started, at));
    (s.name, s.base) = meta.names();
    s.named = meta.named.load(Ordering::Relaxed);
    s.first = shared.first.lock().unwrap_or_else(|e| e.into_inner()).clone();
    // The last snapshot may be from before what the thread found since: what it does not know any more is not kept. Put away,
    // it may even be from before the program ran, or was tagged: what `park` left is taken, which is of the program that ran.
    let known = shared.convo.lock().unwrap_or_else(|e| e.into_inner()).known.clone();
    s.convo = match how {
        "parked" => known,
        _ => s.convo.filter(|c| known.as_ref() == Some(c)),
    };
    s.saved = at;
    s.end = Some(saved::End { how: how.into(), at, state, by, front_left });
    s.cleared = false;
    // One to restore is on the disk before it takes the place of the last one, which is: a power cut may come right after.
    let write = if end.cut_off() { saved::write } else { saved::write_unsynced };
    if write(dir, &s).is_err() && !end.cut_off() {
        // The one without its end would be offered to the user who ended it.
        saved::remove(dir, &meta.key);
    }
}

/// Deletes the snapshot, and the timeline the terminal took its key with if it is empty.
#[cfg(test)]
fn drop_record(shared: &Shared, dir: &Path) {
    let key = &shared.meta.key;
    saved::remove(dir, key);
    if shared.meta.timeline && std::fs::metadata(hist::path(dir, key)).is_ok_and(|m| m.len() == 0) {
        let _ = hist::remove(dir, key);
    }
}

/// The shell a snapshot names: the command when it is one, else the login shell.
fn shell_of(command: &[String]) -> String {
    match command.first() {
        Some(c) if SHELLS.contains(&super::fg::prog_name(c).to_ascii_lowercase().as_str()) => c.clone(),
        _ => default_shell(),
    }
}

/// Keeps `saved/<key>.json` up to date: written at start, then each time things settle after a change, when the
/// snapshot (its time aside) is not the one written last. Ends when aborted.
async fn keep_snapshot(shared: Arc<Shared>, dir: PathBuf) {
    let mut changes = shared.dirty.subscribe();
    let mut last: Option<Snapshot> = None;
    loop {
        let s = snapshot_of(&shared, &shared.meta.shell, shared.meta.started, now());
        if last.as_ref().map(|l| Snapshot { saved: s.saved, ..l.clone() }).as_ref() != Some(&s) {
            // Written here, not on a blocking thread: once aborted, no write is left half done.
            if saved::write(&dir, &s).is_ok() {
                last = Some(s);
            }
        }
        if changes.changed().await.is_err() {
            return;
        }
        let cap = tokio::time::Instant::now() + SNAPSHOT_MAX_WAIT;
        loop {
            let quiet = (tokio::time::Instant::now() + SNAPSHOT_QUIET).min(cap);
            tokio::select! {
                r = changes.changed() => if r.is_err() { return },
                _ = tokio::time::sleep_until(quiet) => break,
            }
        }
    }
}

/// What the terminal looks like now, for `saved/<key>.json`.
pub fn snapshot_of(shared: &Shared, shell_path: &str, started: u64, now: u64) -> Snapshot {
    snapshot_with(shared, shell_path, started, now, super::fg::launch_info)
}

/// `snapshot_of` with the foreground program's argv and environment read by `launch_info`.
fn snapshot_with(
    shared: &Shared,
    shell_path: &str,
    started: u64,
    now: u64,
    launch_info: impl Fn(i32) -> Option<LaunchInfo>,
) -> Snapshot {
    let st = shared.shell.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let fg_cwd = fg.cwd.as_ref().map(|p| p.to_string_lossy().into_owned());
    let cwd = if st.hooked { st.cwd.clone().or(fg_cwd) } else { fg_cwd.or(st.cwd.clone()) };
    let (mut venv, mut conda, mut conda_name) = (st.venv.clone(), st.conda.clone(), st.conda_name.clone());
    // The words of the conversation go before the rest is looked at: an id would have all of it taken for a secret.
    let clean = |line: &str| saved::clean_cmd(&super::resume::split_convo(line).0);
    let (cmd, prog) = if let Some(p) = &st.pending {
        (Some(p.clone()), saved::clean_cmd(p).1)
    } else if let Some(r) = &st.running {
        clean(r)
    } else if from_fg(&st, &fg) {
        // No hook, or a hook that cannot report runs (bash with a DEBUG trap of the user's): what the program in front
        // was started with. Not when the hook reports runs: it keeps out what it does not report (a command kept out
        // of history).
        match fg.pgrp.and_then(&launch_info) {
            Some((argv, env)) => {
                let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
                (venv, conda, conda_name) = (get("VIRTUAL_ENV"), get("CONDA_PREFIX"), get("CONDA_DEFAULT_ENV"));
                clean(&argv.join(" "))
            }
            None => (None, None),
        }
    } else {
        (None, None)
    };
    // The one the conversation is of has to be the program the command is for.
    let runs = runs_now(&st, &fg);
    let convo = shared.convo.lock().unwrap_or_else(|e| e.into_inner()).known.clone();
    let convo = convo.filter(|c| runs.as_deref() == Some(c.prog.as_str()));
    let (name, base) = shared.meta.names();
    Snapshot {
        v: 1,
        key: shared.meta.key.clone(),
        name,
        named: shared.meta.named.load(Ordering::Relaxed),
        shell: shell_path.to_string(),
        cwd,
        venv,
        conda,
        conda_name,
        cmd,
        prog,
        started,
        saved: now,
        pid: Some(shared.meta.pid),
        by: shared.meta.by.clone(),
        base,
        resume: shared.resume(),
        convo,
        end: None,
        first: shared.first.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        cleared: false,
        archived: false,
    }
}

/// Which program the command is for (`st` is what `shell` holds): the one pre-typed to be taken up again, before it runs; the one the
/// hook reported to run; or, where no runs are reported, the one in front.
pub(super) fn runs_now(st: &super::shell::ShellState, fg: &super::fg::Fg) -> Option<String> {
    if let Some(p) = &st.pending {
        return saved::clean_cmd(p).1;
    }
    if let Some(r) = &st.running {
        return saved::clean_cmd(&super::resume::split_convo(r).0).1;
    }
    from_fg(st, fg).then(|| fg.prog.clone()).flatten()
}

/// Whether what runs is only to be seen in front: there is no hook, or one that cannot report runs, and the shell is not there.
fn from_fg(st: &super::shell::ShellState, fg: &super::fg::Fg) -> bool {
    (!st.hooked || st.norun) && fg.probed && !fg.shell
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The Unix millisecond now.
fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg_attr(not(unix), allow(dead_code))]
fn exit_code(status: Result<std::io::Result<ExitStatus>, oneshot::error::RecvError>) -> i32 {
    match status {
        Ok(Ok(s)) => i32::try_from(s.exit_code()).unwrap_or(1),
        _ => 1,
    }
}

/// The window changed size: so do the pty and the emulator.
#[cfg(unix)]
fn resize(master: &dyn MasterPty, shared: &Shared, cols: u16, rows: u16) {
    let _ = master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
    guarded(shared, Some((cols, rows)), |emu| emu.resize(cols, rows));
    shared.rev.send_modify(|r| *r += 1);
}

/// Apply a synchronized update whose end never came once its time is up, through `tick`.
fn tick_sync(shared: &Shared, tick: impl FnOnce(&mut Emu)) {
    // Applying replays the held bytes through the parser, so it can panic like a feed.
    let applied = guarded(shared, None, |emu| {
        if !emu.sync_pending() {
            return false;
        }
        tick(emu);
        !emu.sync_pending()
    });
    // None: a fresh emulator, which viewers are shown too.
    if applied != Some(false) {
        shared.rev.send_modify(|r| *r += 1);
    }
}

/// A resize a viewer asked for, while the program's output is quiet. Never waits for the window: the output pump
/// may be in a slow write to it, and this runs on the main loop; the next tick tries again.
fn resize_window<W: Write>(window: &Mutex<Window<W>>, shared: &Shared) {
    if ignores_resize(shared) {
        let handed = {
            let mut f = shared.fit.lock().unwrap_or_else(|e| e.into_inner());
            // A reset asked on the host itself is made there: nobody to hand it to.
            let size = f.hand_to_actor();
            // Last: one size is handed at a time, and a reset asked for by hand wins.
            let reset = f.hand_reset();
            f.take_reset();
            size | reset
        };
        if handed {
            // Wakes the viewers: the actor's sends the size on to its service.
            shared.rev.send_modify(|r| *r += 1);
        }
        return;
    }
    // Accepted risk: the ~12-byte write below can still block if the host terminal stops reading; rare, so not
    // worth a thread of its own.
    let mut w = match window.try_lock() {
        Ok(w) => w,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    // A window that is gone fails quietly, as its output does.
    let _ = w.resize_if_idle(&shared.fit);
}

/// Whether the window ignores `ESC[8;r;ct`: Ghostty on macOS does, so its size goes to the console's service, which
/// resizes it through accessibility.
fn ignores_resize(shared: &Shared) -> bool {
    cfg!(target_os = "macos") && shared.term_program.as_deref() == Some("ghostty")
}

/// Writes the window's title if it is due. Never waits for the window, like `resize_window`.
fn refresh_title<W: Write>(window: &Mutex<Window<W>>, shared: &Shared) {
    let mut w = match window.try_lock() {
        Ok(w) => w,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let _ = w.refresh_title(&fg, Instant::now());
}

/// The program's output: to the window first, with any resize a viewer asked for once it is between sequences, then
/// to the emulator through `feed`. Says so on `drained` when the pty is done. `fresh_fg` probes the foreground
/// program into `shared.fg` now: a title is credited to the program in front when it arrives, and a prompt to the
/// shell that drew it, not to the one the last once-a-second probe saw.
pub(super) fn pump_output<W: Write>(
    mut pty: impl Read,
    window: &Mutex<Window<W>>,
    shared: &Shared,
    drained: oneshot::Sender<()>,
    feed: impl Fn(&mut Emu, &[u8]),
    tracker: Option<Tracker>,
    fresh_fg: impl Fn(&Shared),
) {
    // Shared with the main loop (`drop_stale`).
    *shared.tracker.lock().unwrap_or_else(|e| e.into_inner()) = tracker;
    let mut b = vec![0u8; 64 * 1024];
    let mut titles = Some(super::title::Titles::default());
    let mut shell_scan = Some(super::ps::Scanner::default());
    let mut resume_scan = Some(pr::Scanner::default());
    let mut clips = super::clip::Clips::default();
    let mut dsh = DshLook::default();
    loop {
        let n = match pty.read(&mut b) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        // Held until the shell state has this chunk as well: whoever asks for the state takes `ps` first, and must not
        // find only one of the two moved on.
        let mut ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
        // The probe's answer is queued before the window sees the chunk, so the window's own answers to whatever
        // the program sent after the probe come behind it. The tracker is outside `guarded`: an emulator panic
        // cannot stop it. At most MAX_REPLIES answers per chunk keeps an unread input queue bounded by the output.
        let mut tracker = shared.tracker.lock().unwrap_or_else(|e| e.into_inner());
        let on = tracker.is_some();
        let at = now();
        let seq = ps.as_ref().map(|p| p.seq);
        let pushed = tracker.as_ref().map(Tracker::pushed);
        let fed = track(&mut tracker, |t| t.feed(&b[..n], at));
        match (&fed, tracker.as_ref()) {
            (Some(fed), Some(t)) if fed.changed || fed.turned => shared.put_ps(&mut ps, t.ps().cloned(), t.shell_last()),
            // The tracker panicked and is gone: the status stops, the output keeps flowing.
            (None, None) if on => shared.put_ps(&mut ps, None, false),
            _ => {}
        }
        let lost = lost_since(tracker.as_ref(), pushed);
        // Not held while the answer takes `shell` and looks up who is in front, nor while the window is written.
        drop(tracker);
        tell_lost(shared, &lost);
        if let Some(fed) = fed.filter(|f| f.probes > 0) {
            let answer = PROBE_REPLY.repeat(fed.probes.min(MAX_REPLIES));
            let _line = shared.fill_line(&answer);
            let _ = shared.input.send(answer);
        }
        // Titles are kept whether or not the tracker runs. A panic there only ends the titles.
        let mut titled = false;
        if let Some(t) = titles.as_mut() {
            // Whether this chunk set a title at all, the same one again included: that one replaced a title of ours too.
            match std::panic::catch_unwind(AssertUnwindSafe(|| (t.feed(&b[..n]).then(|| t.shown()), t.wrote()))) {
                Ok((shown, wrote)) => {
                    if let Some(shown) = shown {
                        *shared.title.lock().unwrap_or_else(|e| e.into_inner()) = shown;
                    }
                    titled = wrote;
                }
                Err(_) => titles = None,
            }
        }
        // The timeline has the new status already. The runs in this chunk are told once the emulator has it as well: the screen of
        // the status would be taken without it. Each with whether the program reported after it.
        let (turned, mut runs) = (ps.as_ref().map(|p| p.seq) != seq, Vec::new());
        // 7502 reports and prompts keep the shell state. The bytes still go to the window below. A panic there only
        // ends the shell state.
        if let Some(sc) = shell_scan.as_mut() {
            let fed = std::panic::catch_unwind(AssertUnwindSafe(|| {
                sc.feed(&b[..n], |e| match e {
                    super::ps::Event::Shell(r) => {
                        #[cfg(windows)]
                        let new_cwd = match &r {
                            super::shell::Report::State { cwd, .. } => cwd.clone(),
                            _ => None,
                        };
                        if let (Some(tap), super::shell::Report::Run(c)) = (shared.tap.get(), &r) {
                            if turned {
                                runs.push((c.clone(), false));
                            } else {
                                tap.cmd(c);
                            }
                        }
                        shared.shell.lock().unwrap_or_else(|e| e.into_inner()).apply(r);
                        #[cfg(windows)]
                        if let Some(d) = new_cwd {
                            let mut fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
                            let p = PathBuf::from(d);
                            fg.hook_cwd = Some(p.clone());
                            if fg.cwd.as_ref() != Some(&p) {
                                fg.cwd = Some(p);
                                drop(fg);
                                shared.fg_rev.send_modify(|v| *v += 1);
                            }
                        }
                        shared.touch();
                    }
                    super::ps::Event::Report(_) => runs.iter_mut().for_each(|(_, before)| *before = true),
                    #[cfg(windows)]
                    super::ps::Event::Cwd(d) if !d.is_empty() => {
                        let hooked = shared.shell.lock().unwrap_or_else(|e| e.into_inner()).hooked;
                        if !hooked {
                            let mut fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner());
                            let p = PathBuf::from(d);
                            if fg.cwd.as_ref() != Some(&p) {
                                fg.cwd = Some(p);
                                drop(fg);
                                shared.fg_rev.send_modify(|v| *v += 1);
                                shared.touch();
                            }
                        }
                    }
                    super::ps::Event::Prompt { own } => {
                        // A shell on another machine marks its prompts too, through the `ssh` in front here. Only
                        // where `prompt` and `st` are reported.
                        #[cfg(unix)]
                        fresh_fg(shared);
                        let mut st = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
                        let was = st.running.clone();
                        st.prompt(own);
                        let changed = st.running != was;
                        drop(st);
                        // Only now: the pre-typed command is to fill this prompt's line, not to be emptied by it.
                        shared.prompted.notify_one();
                        if changed {
                            shared.touch();
                        }
                    }
                    _ => {}
                })
            }));
            if fed.is_err() {
                shell_scan = None;
            }
        }
        drop(ps);
        clips.feed(&b[..n], |text| {
            shared.clip.send_replace(text.into());
        });
        feed_resumes(&mut resume_scan, shared, &b[..n], &pr::System);
        // A window that is gone is no reason to stop: viewers still see the screen.
        {
            let mut w = window.lock().unwrap_or_else(|e| e.into_inner());
            // A card's line is not to scroll up with the output: it goes before it, and is drawn again after.
            lift_card(&mut w, shared);
            let _ = w.output(&b[..n]);
            if titled {
                w.title_seen();
            }
            if !ignores_resize(shared) {
                let _ = w.resize_if_idle(&shared.fit);
            }
            // A new title from the program shows at once, not at the next tick, with the program in front now.
            if w.title_fresh() {
                fresh_fg(shared);
                let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let _ = w.refresh_title(&fg, Instant::now());
            }
            // Under the window's lock, so bytes of our own (`clear_leftovers`) reach both in the same order.
            guarded(shared, None, |emu| feed(emu, &b[..n]));
            put_card(&mut w, shared);
        }
        if let Some(tap) = shared.tap.get() {
            runs.iter().for_each(|(c, before)| if *before { tap.cmd_before(c) } else { tap.cmd(c) });
        }
        let reads = shared.ps.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|p| p.reads_screen()).and_then(|p| p.app.clone());
        if let Some(app) = reads {
            // The screen first, with neither lock held. If the main loop dropped the question since, `saw` takes nothing.
            let seen = shared.asks(Some(&app));
            if seen.is_some() || shared.on_screen(|s| super::ask::unread(&s.lines)) == Some(true) {
                let mut ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
                let mut tracker = shared.tracker.lock().unwrap_or_else(|e| e.into_inner());
                retrack(shared, &mut ps, &mut tracker, |t| match seen {
                    Some(s) => t.saw(s.ask, s.cols),
                    None => t.unread(),
                });
            }
            super::reply::finish(shared);
        }
        dsh.look(shared);
        shared.activity.store(now(), Ordering::Relaxed);
        shared.rev.send_modify(|r| *r += 1);
    }
    let _ = drained.send(());
}

/// dsh-tui shows the conversation it is in at the top of its screen (`<model> • session-<uuid>` under `DEEPSEEK HARNESS`)
/// when it starts and when it goes on in another one (`/new`), and takes no id of ours; its footer tells the model and
/// the effort, which `/model` and `/effort` change. Both are read at most once a second while it is in front.
#[derive(Default)]
struct DshLook {
    last: Option<Instant>,
    /// The conversation told last.
    told: Option<saved::Convo>,
}

impl DshLook {
    fn look(&mut self, shared: &Shared) {
        if shared.fg.lock().unwrap_or_else(|e| e.into_inner()).prog.as_deref() != Some("dsh-tui") {
            *self = DshLook::default();
            return;
        }
        if self.last.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.last = Some(Instant::now());
        let Some((convo, said)) = shared.on_screen(|s| {
            let rows: Vec<String> = s.lines.iter().map(|l| crate::screen::strip_escapes(l)).collect();
            let convo = rows.windows(2).filter(|w| w[0].trim() == "DEEPSEEK HARNESS").find_map(|w| super::resume::dsh_session(&w[1]));
            let said = rows.iter().rfind(|l| !l.trim().is_empty()).and_then(|l| super::ai::dsh_footer(l));
            (convo, said)
        }) else {
            return;
        };
        if let Some(said) = said {
            if shared.ai.lock().unwrap_or_else(|e| e.into_inner()).saw("dsh-tui", said) {
                shared.touch();
            }
        }
        if let (Some(c), Some(tap)) = (convo.filter(|c| self.told.as_ref() != Some(c)), shared.tap.get()) {
            tap.convo(c.clone());
            self.told = Some(c);
        }
    }
}

/// Runs `f` on the tracker; if it panics the tracker is dropped (None) and so is the result. Nothing the program
/// prints may stop `pump_output`, the only thread draining the pty.
fn track<T>(tracker: &mut Option<Tracker>, f: impl FnOnce(&mut Tracker) -> T) -> Option<T> {
    let t = tracker.as_mut()?;
    match std::panic::catch_unwind(AssertUnwindSafe(|| f(t))) {
        Ok(v) => Some(v),
        Err(_) => {
            *tracker = None;
            None
        }
    }
}

/// [`track`] for an `f` that says whether it changed the status: puts the new one. With a tracker that panicked the
/// status goes too. `ps` and `tracker` are what `shared` holds.
fn retrack(shared: &Shared, ps: &mut Option<Ps>, tracker: &mut Option<Tracker>, f: impl FnOnce(&mut Tracker) -> bool) {
    let changed = track(tracker, f);
    match tracker.as_ref() {
        Some(t) if changed == Some(true) => shared.put_ps(ps, t.ps().cloned(), t.shell_last()),
        Some(_) => {}
        None => shared.put_ps(ps, None, false),
    }
}

/// Runs `f` on the emulator; None when it panicked, and the emulator is then a fresh one (in the next history
/// generation) of size `fresh`, or else of the size it had. No escape sequence may end run (the main loop ticks and resizes it) or stop its output
/// (`pump_output` is the only thread draining the pty). All that changes the emulator goes through here, so here it is
/// noted whether it shows a question for a secret.
fn guarded<T>(shared: &Shared, fresh: Option<(u16, u16)>, f: impl FnOnce(&mut Emu) -> T) -> Option<T> {
    let mut emu = shared.emu.lock().unwrap_or_else(|e| e.into_inner());
    let (cols, rows) = fresh.unwrap_or_else(|| emu.size());
    match std::panic::catch_unwind(AssertUnwindSafe(|| (f(&mut emu), emu.asks()))) {
        Ok((v, asks)) => {
            shared.secret_asked.store(asks, Ordering::Relaxed);
            Some(v)
        }
        Err(_) => {
            // The window is raw: the line ends with its own carriage return. A window that is gone fails quietly.
            let line = b"rapp-term: the emulator failed on the program's output; viewers start from a blank screen\r\n";
            let _ = std::io::stderr().write_all(line);
            *emu = emu.reborn(cols, rows);
            None
        }
    }
}

/// The window's keyboard, into the same queue viewers type into. What the window sends by itself goes along, but is
/// not noted as typing.
fn pump_keyboard(input: mpsc::UnboundedSender<Vec<u8>>, shared: &Shared) {
    let mut stdin = std::io::stdin();
    let mut b = [0u8; 4096];
    loop {
        match stdin.read(&mut b) {
            Ok(0) => return,
            Ok(n) => {
                if !from_keyboard(&input, shared, &b[..n], now_ms()) {
                    return;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// One read `bytes` from the window's keyboard at the Unix millisecond `now_ms`. An n to the card shown there is
/// its answer and goes no further, not even as typing; the rest goes to the program. False once the queue is gone.
fn from_keyboard(input: &mpsc::UnboundedSender<Vec<u8>>, shared: &Shared, bytes: &[u8], now_ms: u64) -> bool {
    if answer_card(shared, bytes, now_ms) {
        return true;
    }
    let typed = !super::reports::only_reports(bytes);
    // What the window sends by itself is no typing: the prompt stays empty (a new Windows window answers at once,
    // host-rename-fix). The line is held all the same, so that a `reply` cannot come between.
    let line = if typed { shared.fill_line(bytes) } else { shared.line() };
    shared.first_in.lock().unwrap_or_else(|e| e.into_inner()).note(bytes, now_ms, line.marked);
    if typed {
        shared.hear(&line, Heard::Keys);
    }
    if input.send(bytes.to_vec()).is_err() {
        return false;
    }
    if typed {
        shared.note_typed();
    }
    true
}

/// Whether `bytes` from the window's keyboard answered the card shown there; the answer is then kept for the status and
/// the card is gone (the line goes at the next tick). Other keys typed while its line is up put the card off there
/// ([`super::window_card::puts_off`]): it goes too, is not shown again, and waits for the phone or the computer.
fn answer_card(shared: &Shared, bytes: &[u8], now_ms: u64) -> bool {
    use super::window_card::{puts_off, take, Take};
    let mut card = shared.window_card.lock().unwrap_or_else(|e| e.into_inner());
    if shared.nested {
        return false;
    }
    match take(card.as_ref(), bytes, now_ms) {
        Take::Taken(a) => {
            *card = None;
            *shared.window_answer.lock().unwrap_or_else(|e| e.into_inner()) = Some(a);
            drop(card);
            shared.touch();
            true
        }
        Take::Pass => {
            if puts_off(card.as_ref(), bytes) {
                let off = card.take().map_or(0, |u| u.card.seq);
                shared.window_off.store(off, Ordering::Relaxed);
                drop(card);
                shared.touch();
            }
            false
        }
    }
}

/// Shows `card` in the window, or takes the one there away (none). The answer to the card shown is kept while that card
/// is shown again; it is not shown once more then, nor one typing put off. Keys answer it only once its line was drawn
/// ([`put_card`]). Serve sends it again and again: what it was not sent for [`super::window_card::KEEP_MS`] goes. A
/// holder under another one shows nothing.
fn show_card(shared: &Shared, card: Option<super::window_card::WindowCard>) {
    use super::window_card::Up;
    let mut shown = shared.window_card.lock().unwrap_or_else(|e| e.into_inner());
    let mut answer = shared.window_answer.lock().unwrap_or_else(|e| e.into_inner());
    let Some(card) = card.filter(|_| !shared.nested) else {
        (*shown, *answer) = (None, None);
        return;
    };
    if answer.is_some_and(|a| a.seq == card.seq) || shared.window_off.load(Ordering::Relaxed) == card.seq {
        return;
    }
    *answer = None;
    let now = now_ms();
    match shown.as_mut().filter(|u| u.card.seq == card.seq) {
        // The same card again keeps when its line was first drawn: the half second runs from then. In other words, it
        // is drawn again, and counts from then.
        Some(u) => {
            u.sent = now;
            if u.card != card {
                (u.card, u.at, u.redraw) = (card, 0, true);
            }
        }
        None => *shown = Some(Up::new(card, now)),
    }
}

/// Takes the card's line off the row it is on, the row the emulator has put back, before more output reaches the window.
/// `w` is the window, locked; the emulator has not been fed what is to come.
fn lift_card<W: Write>(w: &mut Window<W>, shared: &Shared) {
    if !w.card.up || !w.at_rest() {
        return;
    }
    put_back(w, shared, w.card.rows);
    w.card.up = false;
}

/// Writes the emulator's row `at` (from 1) over the window's; nothing when the screen has no such row now.
fn put_back<W: Write>(w: &mut Window<W>, shared: &Shared, at: u16) {
    // Even inside a synchronized update: what the window shows now is what the emulator was fed.
    let row = guarded(shared, None, |emu| emu.screen().lines.get(usize::from(at).wrapping_sub(1)).cloned()).flatten();
    if let Some(row) = row {
        let _ = w.own(&super::window_card::repaint(&row, at));
    }
}

/// Brings the window to what `shared.window_card` holds: its line over the last row (with the title and one bell when
/// it is new), or, with none, the row back and the title let go. Only between sequences. `w` is the window, locked.
fn put_card<W: Write>(w: &mut Window<W>, shared: &Shared) {
    use super::window_card::{banner, Drawn, TITLE};
    if !w.is_tty() || !w.at_rest() {
        return;
    }
    let want = shared.window_card.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|u| u.card.clone());
    let Some(card) = want else {
        lift_card(w, shared);
        if w.card.seq.take().is_some() {
            let fg = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let own = shared.title.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let _ = w.release_title(&fg, own.as_deref(), Instant::now());
        }
        return;
    };
    let (cols, rows) = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).size();
    let new = w.card.seq != Some(card.seq);
    let redraw = shared.window_card.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|u| u.redraw);
    // The window changed size under the line: its old row comes back where it still is, the line goes to the new last.
    let moved = w.card.up && (w.card.cols, w.card.rows) != (cols, rows);
    if moved && w.card.rows != rows {
        put_back(w, shared, w.card.rows);
    }
    if new || moved || redraw || !w.card.up {
        let _ = w.own(&banner(&card.line, cols, rows));
    }
    if new {
        let _ = w.hold_title(TITLE);
        let _ = w.own(b"\x07");
    } else {
        let _ = w.title_again();
    }
    w.card = Drawn { seq: Some(card.seq), up: true, cols, rows };
    // Keys answer it from now on, after the quiet half second; y only if the line was not cut.
    let mut shown = shared.window_card.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(u) = shown.as_mut().filter(|u| u.card == card) {
        if u.at == 0 {
            u.at = now_ms().max(1);
        }
        (u.whole, u.redraw) = (super::window_card::width(&card.line) <= usize::from(cols), false);
    }
}

/// [`put_card`] from the main loop, once a card serve stopped sending is let go. Never waits for the window, like
/// `resize_window`.
fn card_tick<W: Write>(window: &Mutex<Window<W>>, shared: &Shared) {
    {
        let mut shown = shared.window_card.lock().unwrap_or_else(|e| e.into_inner());
        if shown.as_ref().is_some_and(|u| now_ms().saturating_sub(u.sent) > super::window_card::KEEP_MS) {
            *shown = None;
        }
    }
    let mut w = match window.try_lock() {
        Ok(w) => w,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    put_card(&mut w, shared);
}

/// The queue into the pty, for as long as run lives. Once the pty stops taking bytes (the program is gone) the
/// rest is dropped, so viewers sending more never see an error for it.
fn pump_input(mut pty: Box<dyn Write + Send>, mut input: mpsc::UnboundedReceiver<Vec<u8>>) {
    let mut open = true;
    while let Some(b) = input.blocking_recv() {
        if open {
            open = pty.write_all(&b).and_then(|()| pty.flush()).is_ok();
        }
    }
}

/// Connections, each on its own task: whatever goes wrong with one ends only that one.
async fn accept(listener: local::Listener, shared: Arc<Shared>, token: Arc<str>) {
    loop {
        match listener.accept().await {
            Ok((s, _)) => {
                tokio::spawn(client(s, shared.clone(), token.clone()));
            }
            // Out of files or the like: this connection is lost, the next may work.
            Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
        }
    }
}

async fn client(s: local::Stream, shared: Arc<Shared>, token: Arc<str>) {
    let (r, mut w) = s.into_split();
    let mut r = BufReader::new(r);
    let head = match local::read_head(&mut r, &token).await {
        Ok(h) => h,
        Err(e) => {
            let _ = w.write_all(format!("{}\n", serde_json::json!({ "error": e })).as_bytes()).await;
            return;
        }
    };
    match head.op.as_str() {
        "status" => {
            let line = serde_json::to_string(&shared.status()).expect("always serializes");
            let _ = w.write_all(format!("{line}\n").as_bytes()).await;
        }
        "view" => {
            let _ = view::serve(shared, r, w).await;
        }
        "rename" => {
            let reply = match head.name.as_deref().and_then(clean_name) {
                Some(n) => {
                    // The tmux session it lives in follows (Linux alignment check #4).
                    #[cfg(unix)]
                    if let Some(p) = tmux_pane() {
                        super::launch::tmux_rename(&p, &n, shared.meta.ticket.as_deref().unwrap_or(&shared.meta.key));
                    }
                    shared.meta.rename(n);
                    shared.touch();
                    serde_json::json!({ "ok": true })
                }
                None => serde_json::json!({ "error": "invalid name" }),
            };
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
        // Bytes with no view, so no fit and no resize. Nothing about the text is logged.
        "reply" => {
            let reply = match head.reply.as_ref() {
                Some(r) => match super::reply::apply(&shared, r) {
                    Ok(()) => serde_json::json!({ "ok": true }),
                    Err(e) => e,
                },
                None => serde_json::json!({ "error": "empty" }),
            };
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
        // The same for the `rapp term` commands, which must know the state.
        "say" => {
            let reply = match super::reply::say(&shared, &head.say.unwrap_or_default()) {
                Ok(seq) => serde_json::json!({ "ok": true, "seq": seq }),
                Err(e) => e,
            };
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
        // The screen once: no view, so nobody counts as watching and no size changes.
        "read" => {
            let reply = read_page(&shared, head.lines);
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
        // A yes-or-no question of the startup files, before the hook is up: looked at, and with `go` said no to (term-commands
        // spec §15.3). Nothing about the question is logged.
        "skip_ask" => {
            let reply = super::start_ask::skip(&shared, head.go, head.quiet_ms);
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
        // A rApp card over the window's last row, answered with y or n typed there; none takes it away.
        "card" => {
            show_card(&shared, head.card);
            let _ = w.write_all(b"{\"ok\":true}\n").await;
        }
        "park" => {
            let reply = super::park::park(&shared, head.by, head.force).await;
            // As for `end`: the answer first.
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
            let _ = w.flush().await;
            if reply["ok"] == true {
                shared.end.notify_one();
            }
        }
        "end" => {
            // The answer goes first; only then does the run begin to end.
            let _ = w.write_all(b"{\"ok\":true}\n").await;
            let _ = w.flush().await;
            let _ = shared.end_by.set(head.by);
            shared.end.notify_one();
        }
        _ => {
            let reply = serde_json::json!({ "error": "unsupported", "v": local::LOCAL_V });
            let _ = w.write_all(format!("{reply}\n").as_bytes()).await;
        }
    }
}

/// What a `read` answers.
fn read_page(shared: &Shared, lines: u32) -> serde_json::Value {
    // The state first: the screen is then as new or newer, save for the output the pump is just dealing with.
    let (st, shell) = {
        let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
        let line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
        (shared.st_told(&ps, &line), line.cwd.clone())
    };
    let p = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).page(lines);
    // Where a relative path on it may be written from, besides the program's directory of the status (SF-261213-30): the
    // directory its shell reported and the one it opened in. The worker keeps them to itself.
    let opened = shared.start_dir.get().map(|p| p.to_string_lossy().into_owned());
    serde_json::json!({
        "ok": true, "st": st, "cols": p.cols, "rows": p.rows, "cx": p.cx, "cy": p.cy, "text": p.text, "cut": p.cut,
        "dirs": {"shell": shell, "opened": opened},
    })
}

/// The endpoint file, removed on every way out.
struct Bound(PathBuf);

impl Drop for Bound {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[tokio::test(start_paused = true)]
    async fn a_hooked_shell_is_pre_typed_only_at_its_prompt() {
        // The first prompt comes after 3 s (a slow startup, a [Y/n] question first).
        let n = Arc::new(tokio::sync::Notify::new());
        let due = tokio::spawn({
            let n = n.clone();
            async move { prefill_due(&n, true).await }
        });
        tokio::time::sleep(Duration::from_millis(2500)).await;
        assert!(!due.is_finished(), "not at 2 s: the shell has not prompted");
        tokio::time::sleep(Duration::from_millis(500)).await;
        n.notify_one();
        assert!(due.await.unwrap());
    }

    #[tokio::test(start_paused = true)]
    async fn a_hooked_shell_that_never_prompts_is_never_pre_typed() {
        let n = tokio::sync::Notify::new();
        let t = tokio::time::Instant::now();
        assert!(!prefill_due(&n, true).await);
        assert_eq!(t.elapsed(), PREFILL_HOOKED_WAIT);
    }

    #[tokio::test(start_paused = true)]
    async fn an_unhooked_shell_is_pre_typed_after_2_s() {
        let n = tokio::sync::Notify::new();
        let t = tokio::time::Instant::now();
        assert!(prefill_due(&n, false).await);
        assert_eq!(t.elapsed(), PREFILL_WAIT);
        // A prompt already marked (the permit kept) is not waited for.
        n.notify_one();
        let t = tokio::time::Instant::now();
        assert!(prefill_due(&n, true).await);
        assert_eq!(t.elapsed(), Duration::ZERO);
    }

    /// Statuses of live terminals with these keys.
    fn live(keys: &[&str]) -> Vec<local::Status> {
        let one = |k: &&str| serde_json::json!({"v": 2, "name": "n", "command": "", "cols": 80, "rows": 24, "activity": 0, "viewers": 0, "pid": 9, "key": k});
        keys.iter().map(|k| serde_json::from_value(one(k)).unwrap()).collect()
    }

    fn save(dir: &Path, key: &str) {
        saved::write(dir, &Snapshot { key: key.into(), ..Default::default() }).unwrap();
    }

    #[test]
    fn a_key_that_cannot_be_claimed_is_still_nobody_elses() {
        const NOW: u64 = 1_796_734_500;
        let d = tempfile::tempdir().unwrap();
        // No directory can be made there.
        std::fs::write(d.path().join("hist"), "").unwrap();
        assert_eq!(new_key(d.path(), &[], NOW), ("1796734500T00".into(), false));
        let live = live(&["1796734500T00"]);
        assert_eq!(new_key(d.path(), &live, NOW), ("1796734500T01".into(), false));
        save(d.path(), "1796734500T01");
        assert_eq!(new_key(d.path(), &live, NOW), ("1796734500T02".into(), false));
    }

    /// The directory can be read and not made private: it is a link. A key claimed while that still worked has its timeline.
    #[cfg(unix)]
    #[test]
    fn nor_does_it_have_anothers_timeline() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("elsewhere")).unwrap();
        std::os::unix::fs::symlink("elsewhere", d.path().join("hist")).unwrap();
        std::fs::write(hist::path(d.path(), "1796734500T00"), "").unwrap();
        assert_eq!(new_key(d.path(), &[], 1_796_734_500), ("1796734500T01".into(), false));
    }

    #[test]
    fn a_claim_leaves_out_keys_given_without_one() {
        const NOW: u64 = 1_796_734_500;
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("hist"), "").unwrap();
        assert_eq!(new_key(d.path(), &[], NOW), ("1796734500T00".into(), false));
        save(d.path(), "1796734500T01");
        // It can be written again, in the same second: one of the two is live, the other can be restored.
        std::fs::remove_file(d.path().join("hist")).unwrap();
        let live = live(&["1796734500T00"]);
        assert_eq!(new_key(d.path(), &live, NOW), ("1796734500T02".into(), true));
        assert_eq!(new_key(d.path(), &live, NOW), ("1796734500T03".into(), true));
    }

    /// Hands out one chunk per read.
    struct Chunks(VecDeque<&'static [u8]>);

    impl Read for Chunks {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            let Some(c) = self.0.pop_front() else { return Ok(0) };
            b[..c.len()].copy_from_slice(c);
            Ok(c.len())
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_snapshot_stays_and_says_how_it_ended() {
        let by = By { dev: "d1".into(), term: "term:pty:ab".into(), name: "boss".into() };
        let cases = [
            (End::Exited { code: 0, signaled: false }, "exited", None),
            (End::Exited { code: 3, signaled: false }, "exited", None),
            (End::Exited { code: 1, signaled: true }, "signal", None),
            (End::Ended, "ended", Some(by.clone())),
            (End::Signal(SIGHUP), "signal", None),
            (End::Signal(SIGTERM), "signal", None),
        ];
        for (end, how, whose) in cases {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            // Cleared before it was restored, and never written since.
            let last = Snapshot { cwd: Some("/w".into()), cmd: Some("vim x".into()), cleared: true, ..snapshot_with(&sh, "/bin/zsh", 10, 20, no_info) };
            saved::write(d.path(), &last).unwrap();
            // Since the last write.
            sh.meta.rename("mine".into());
            *sh.first.lock().unwrap() = Some("why".into());
            let before = now();
            let synced = saved::SYNCED.get();
            finish_record(&end, &sh, d.path(), Some(by.clone()), Some("done".into()), false);
            // One to restore must outlast a power cut that comes right after.
            assert_eq!(saved::SYNCED.get() - synced, usize::from(how == "signal"), "{end:?}");
            let got = saved::read(d.path(), &last.key).unwrap();
            let at = got.end.as_ref().unwrap().at;
            assert!((before..=now()).contains(&at), "{at}");
            let ended = saved::End { how: how.into(), at, state: Some("done".into()), by: whose, front_left: false };
            assert_eq!(got, Snapshot { name: "mine".into(), named: true, first: Some("why".into()), cleared: false, saved: at, end: Some(ended), ..last });
        }
    }

    /// A snapshot is written once things settle: the end may come first, with the handle let go since.
    #[cfg(unix)]
    #[test]
    fn the_end_keeps_only_a_convo_that_still_holds() {
        let id = saved::Convo { prog: "claude".into(), how: "id".into(), value: "22c8464d-35c8-454b-9bfe-739267c093a4".into() };
        for (now, kept) in [(Some(id.clone()), true), (None, false)] {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            saved::write(d.path(), &Snapshot { convo: Some(id.clone()), ..snapshot_with(&sh, "/bin/zsh", 10, 20, no_info) }).unwrap();
            sh.convo.lock().unwrap().known = now;
            finish_record(&End::Signal(SIGTERM), &sh, d.path(), None, None, false);
            assert_eq!(saved::read(d.path(), &sh.meta.key).unwrap().convo, kept.then(|| id.clone()));
        }
    }

    /// Put away, it ends as `parked`, with the handle `park` left: the last snapshot may be from before the program was tagged.
    #[cfg(unix)]
    #[test]
    fn a_parked_end_takes_the_handle_park_left() {
        let by = By { dev: "d1".into(), term: "term:pty:ab".into(), name: "boss".into() };
        let tag = saved::Convo { prog: "codex".into(), how: "tag".into(), value: "rapp-k".into() };
        for (end, how, convo) in [(End::Ended, "parked", Some(tag.clone())), (End::Signal(SIGTERM), "signal", None)] {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            sh.parked.store(true, Ordering::Relaxed);
            saved::write(d.path(), &snapshot_with(&sh, "/bin/zsh", 10, 20, no_info)).unwrap();
            sh.convo.lock().unwrap().known = Some(tag.clone());
            finish_record(&end, &sh, d.path(), Some(by.clone()), None, false);
            let got = saved::read(d.path(), &sh.meta.key).unwrap();
            assert_eq!((got.end.unwrap().how.as_str(), got.convo), (how, convo), "{end:?}");
        }
        assert_eq!(how_ended(&End::Ended, &shared(30, 4), Some(by.clone())), ("ended", Some(by)));
    }

    /// Taken up again and put away before its command ran: the handle it was taken up with stays. Nothing is sent to the shell.
    #[cfg(unix)]
    #[tokio::test]
    async fn parked_before_the_resumed_command_ran_keeps_its_handle() {
        let u = "22c8464d-35c8-454b-9bfe-739267c093a4";
        let id = saved::Convo { prog: "claude".into(), how: "id".into(), value: u.into() };
        let d = tempfile::tempdir().unwrap();
        let (sh, mut rx) = shared_with_input(30, 4);
        let sh = Arc::new(sh);
        sh.convo.lock().unwrap().known = Some(id.clone());
        {
            let mut st = sh.shell.lock().unwrap();
            (st.hooked, st.marked, st.pending) = (true, true, Some(format!("claude --resume {u}")));
        }
        saved::write(d.path(), &snapshot_with(&sh, "/bin/zsh", 10, 20, no_info)).unwrap();
        assert_eq!(super::super::park::park(&sh, None, false).await, serde_json::json!({ "ok": true }));
        assert!(rx.try_recv().is_err(), "nothing is typed behind the pre-typed command");
        // One at a time.
        assert_eq!(super::super::park::park(&sh, None, false).await["error"], "busy");
        finish_record(&End::Ended, &sh, d.path(), None, None, false);
        let got = saved::read(d.path(), &sh.meta.key).unwrap();
        assert_eq!((got.end.unwrap().how.as_str(), got.convo), ("parked", Some(id)));
    }

    /// An `end` that came while a `park` waited is what it ends as.
    #[cfg(unix)]
    #[tokio::test]
    async fn an_end_that_came_first_is_no_park() {
        let sh = Arc::new(shared(30, 4));
        let _ = sh.end_by.set(None);
        assert_eq!(super::super::park::park(&sh, None, false).await["error"], "ended");
        assert_eq!(how_ended(&End::Ended, &sh, None).0, "ended");
    }

    #[cfg(unix)]
    #[test]
    fn one_with_no_snapshot_to_read_gets_one_at_its_end() {
        for bad in [None, Some("{")] {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            if let Some(text) = bad {
                std::fs::create_dir(d.path().join("saved")).unwrap();
                std::fs::write(saved::path(d.path(), &sh.meta.key), text).unwrap();
            }
            finish_record(&End::Ended, &sh, d.path(), None, None, false);
            let s = saved::read(d.path(), &sh.meta.key).unwrap();
            assert_eq!((s.name.as_str(), s.shell.as_str(), s.started), ("t", "/bin/zsh", 10));
            assert_eq!(s.end.map(|e| e.how).as_deref(), Some("ended"));
        }
    }

    /// fb-ports: what stayed in front after the hangup is in the end record, for the serve that opens it again to say so.
    #[cfg(unix)]
    #[test]
    fn the_end_says_whether_what_ran_in_front_stayed() {
        for left in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            finish_record(&End::Signal(SIGTERM), &sh, d.path(), None, Some("idle".into()), left);
            let end = saved::read(d.path(), &sh.meta.key).unwrap().end.unwrap();
            assert_eq!((end.how.as_str(), end.front_left), ("signal", left));
            let text = std::fs::read_to_string(saved::path(d.path(), &sh.meta.key)).unwrap();
            assert_eq!(text.contains("front_left"), left, "only one that stayed says so: {text}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_stuck_disk_holds_up_no_end() {
        let t = Instant::now();
        on_disk(|| std::thread::sleep(Duration::from_secs(2))).await;
        assert!(t.elapsed() < Duration::from_millis(1500), "{:?}", t.elapsed());
    }

    /// Without its end it would be offered to the user who ended it.
    #[cfg(unix)]
    #[test]
    fn an_end_that_cannot_be_written_takes_the_snapshot_along_but_for_a_signal() {
        for (end, stays) in [(End::Ended, false), (End::Exited { code: 0, signaled: false }, false), (End::Signal(SIGTERM), true)] {
            let d = tempfile::tempdir().unwrap();
            let sh = shared(30, 4);
            save(d.path(), &sh.meta.key);
            // Where the next write begins.
            std::fs::create_dir(d.path().join(format!("saved/.{}.{}.tmp", sh.meta.key, std::process::id()))).unwrap();
            finish_record(&end, &sh, d.path(), None, None, false);
            assert_eq!(saved::read(d.path(), &sh.meta.key).map(|s| s.end), stays.then_some(None), "{end:?}");
        }
    }

    /// As Windows does, which keeps no history yet.
    #[test]
    fn a_record_that_is_not_kept_goes_with_its_empty_timeline() {
        for (timeline, text, left) in [(true, "", false), (true, "{}\n", true), (false, "", true)] {
            let d = tempfile::tempdir().unwrap();
            let mut sh = shared(30, 4);
            sh.meta.timeline = timeline;
            save(d.path(), &sh.meta.key);
            let lines = hist::path(d.path(), &sh.meta.key);
            std::fs::create_dir(d.path().join("hist")).unwrap();
            std::fs::write(&lines, text).unwrap();
            drop_record(&sh, d.path());
            assert_eq!((saved::path(d.path(), &sh.meta.key).exists(), lines.exists()), (false, left), "{timeline} {text:?}");
        }
    }

    #[test]
    fn a_signal_death_is_told_from_an_exit() {
        let st = |s: ExitStatus| exit_end(Ok(Ok(s)));
        assert_eq!(st(ExitStatus::with_exit_code(0)), End::Exited { code: 0, signaled: false });
        assert_eq!(st(ExitStatus::with_exit_code(2)), End::Exited { code: 2, signaled: false });
        assert_eq!(st(ExitStatus::with_signal("Killed: 9")), End::Exited { code: 1, signaled: true });
        assert_eq!(exit_end(Ok(Err(std::io::Error::other("x")))), End::Exited { code: 1, signaled: true });
        assert_eq!((End::Ended.stop_signal(), End::Signal(15).stop_signal()), (Some(SIGHUP), Some(15)));
        assert_eq!(End::Exited { code: 0, signaled: false }.stop_signal(), None);
    }

    #[tokio::test]
    async fn a_signal_right_after_a_clean_exit_keeps_the_snapshot() {
        let clean = || End::Exited { code: 0, signaled: false };
        let soon = async {
            tokio::time::sleep(Duration::from_millis(30)).await;
            SIGTERM
        };
        assert_eq!(settle(clean(), soon).await, End::Signal(SIGTERM));
        // No signal: a clean exit, after the wait.
        let t = Instant::now();
        assert_eq!(settle(clean(), std::future::pending()).await, clean());
        assert!(t.elapsed() >= LATE_SIGNAL_WAIT);
        // Too late: still a clean exit.
        let late = async {
            tokio::time::sleep(LATE_SIGNAL_WAIT * 3).await;
            SIGTERM
        };
        assert_eq!(settle(clean(), late).await, clean());
        // Anything else is not waited on.
        let t = Instant::now();
        assert_eq!(settle(End::Exited { code: 1, signaled: true }, std::future::pending()).await, End::Exited { code: 1, signaled: true });
        assert_eq!(settle(End::Ended, std::future::pending()).await, End::Ended);
        assert!(t.elapsed() < LATE_SIGNAL_WAIT);
    }

    // `hook_cwd` is only on Windows: the update fills it there.
    #[cfg_attr(not(windows), allow(clippy::needless_update))]
    fn fg_of(prog: &str, cwd: &str, shell: bool, pgrp: i32) -> super::super::fg::Fg {
        super::super::fg::Fg { prog: Some(prog.into()), cwd: Some(cwd.into()), shell, probed: true, pgrp: Some(pgrp), ..Default::default() }
    }

    type Info = Option<LaunchInfo>;

    fn no_info(_: i32) -> Info {
        panic!("the foreground program is not read here")
    }

    fn state(cwd: &str, venv: Option<&str>) -> super::super::shell::Report {
        super::super::shell::Report::State {
            cwd: Some(cwd.into()),
            venv: venv.map(Into::into),
            conda: Some("/c/ml".into()),
            conda_name: Some("ml".into()),
            norun: false,
        }
    }

    #[test]
    fn snapshot_of_prefers_hook_state_over_fg() {
        let sh = shared(30, 4);
        *sh.fg.lock().unwrap() = fg_of("zsh", "/fg/dir", true, 5);
        sh.shell.lock().unwrap().apply(state("/hook/dir", Some("/hook/.venv")));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.v, s.key.as_str(), s.name.as_str(), s.named, s.shell.as_str()), (1, "0123456789abcdef", "t", false, "/bin/zsh"));
        assert_eq!((s.started, s.saved), (10, 20));
        assert_eq!((s.cwd.as_deref(), s.venv.as_deref()), (Some("/hook/dir"), Some("/hook/.venv")));
        assert_eq!((s.conda.as_deref(), s.conda_name.as_deref()), (Some("/c/ml"), Some("ml")));
        assert_eq!((s.cmd, s.prog), (None, None));
        // A program in front elsewhere: the shell's own directory and environments, the hook's command line, cleaned.
        *sh.fg.lock().unwrap() = fg_of("claude", "/fg/other", false, 9);
        sh.shell.lock().unwrap().apply(super::super::shell::Report::Run("KEY=x claude --model opus".into()));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cwd.as_deref(), s.venv.as_deref()), (Some("/hook/dir"), Some("/hook/.venv")));
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref()), (Some("claude --model opus"), Some("claude")));
        // A command line holding a secret keeps only its program.
        sh.shell.lock().unwrap().apply(super::super::shell::Report::Run("claude --api-key sk-zzz".into()));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog.as_deref()), (None, Some("claude")));
        // A rename is in it too.
        *sh.meta.name.lock().unwrap() = "mine".into();
        sh.meta.named.store(true, Ordering::Relaxed);
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.name.as_str(), s.named), ("mine", true));
    }

    #[test]
    fn snapshot_of_pending_wins_until_run() {
        let sh = shared(30, 4);
        *sh.fg.lock().unwrap() = fg_of("zsh", "/fg/dir", true, 5);
        sh.shell.lock().unwrap().pending = Some("claude --continue".into());
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref()), (Some("claude --continue"), Some("claude")));
        // The hook comes up and draws a prompt: still waiting for the user.
        sh.shell.lock().unwrap().apply(state("/w", None));
        sh.shell.lock().unwrap().prompt(true);
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!(s.cmd.as_deref(), Some("claude --continue"));
        // The user runs something: that is the command now; once it is done, none.
        sh.shell.lock().unwrap().apply(super::super::shell::Report::Run("ls -l".into()));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref()), (Some("ls -l"), Some("ls")));
        sh.shell.lock().unwrap().prompt(true);
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog), (None, None));
    }

    #[test]
    fn snapshot_of_fallback_reads_foreground_argv() {
        let sh = shared(30, 4);
        *sh.fg.lock().unwrap() = fg_of("npm", "/w/app", false, 42);
        let info = |pid: i32| -> Info {
            assert_eq!(pid, 42);
            let env = vec![("VIRTUAL_ENV".to_string(), "/w/.venv".to_string()), ("CONDA_PREFIX".into(), "/c/ml".into())];
            Some((vec!["npm".into(), "run".into(), "dev".into()], env))
        };
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, info);
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref(), s.cwd.as_deref()), (Some("npm run dev"), Some("npm"), Some("/w/app")));
        assert_eq!((s.venv.as_deref(), s.conda.as_deref(), s.conda_name), (Some("/w/.venv"), Some("/c/ml"), None));
        // A secret in the argv keeps only the program; an unreadable process gives nothing.
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, |_| Some((vec!["tool".into(), "--token".into(), "x".into()], vec![])));
        assert_eq!((s.cmd, s.prog.as_deref()), (None, Some("tool")));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, |_| None);
        assert_eq!((s.cmd, s.prog, s.venv, s.cwd.as_deref()), (None, None, None, Some("/w/app")));
    }

    #[test]
    fn snapshot_of_fallback_only_when_the_hook_cannot_report_runs() {
        let sh = shared(30, 4);
        *sh.fg.lock().unwrap() = fg_of("sleep", "/fg/dir", false, 42);
        // A hook that reports runs reported none: the line was kept out of history, and stays out.
        sh.shell.lock().unwrap().apply(state("/hook/dir", None));
        let s = snapshot_with(&sh, "/bin/bash", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog), (None, None));
        // A bash hook that stepped back for an existing DEBUG trap: what the program in front was started with.
        let norun = super::super::shell::Report::State {
            cwd: Some("/hook/dir".into()),
            venv: None,
            conda: None,
            conda_name: None,
            norun: true,
        };
        sh.shell.lock().unwrap().apply(norun);
        let info = |pid: i32| -> Info {
            assert_eq!(pid, 42);
            Some((vec!["sleep".into(), "30".into()], vec![]))
        };
        let s = snapshot_with(&sh, "/bin/bash", 10, 20, info);
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref(), s.cwd.as_deref()), (Some("sleep 30"), Some("sleep"), Some("/hook/dir")));
        // Still filtered.
        let s = snapshot_with(&sh, "/bin/bash", 10, 20, |_| Some((vec!["tool".into(), "--password".into(), "x".into()], vec![])));
        assert_eq!((s.cmd, s.prog.as_deref()), (None, Some("tool")));
        // The shell itself in front: nothing to read.
        *sh.fg.lock().unwrap() = fg_of("bash", "/fg/dir", true, 5);
        let s = snapshot_with(&sh, "/bin/bash", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog), (None, None));
    }

    #[test]
    fn snapshot_of_shell_idle_has_no_cmd() {
        let sh = shared(30, 4);
        // No hook, the shell in front: its directory, nothing else.
        *sh.fg.lock().unwrap() = fg_of("zsh", "/fg/dir", true, 5);
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog, s.venv, s.conda, s.cwd.as_deref()), (None, None, None, None, Some("/fg/dir")));
        // Hooked, at a prompt.
        sh.shell.lock().unwrap().apply(state("/hook/dir", None));
        sh.shell.lock().unwrap().prompt(true);
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd, s.prog, s.venv, s.cwd.as_deref()), (None, None, None, Some("/hook/dir")));
    }

    #[test]
    fn the_snapshot_has_the_convo_only_while_its_program_runs() {
        const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";
        let sh = shared(30, 4);
        let id = saved::Convo { prog: "claude".into(), how: "id".into(), value: U.into() };
        *sh.convo.lock().unwrap() = super::super::convo::Now { known: Some(id.clone()), no_tag: false };
        *sh.fg.lock().unwrap() = fg_of("claude", "/fg/dir", false, 9);
        sh.shell.lock().unwrap().apply(state("/hook/dir", None));
        sh.shell.lock().unwrap().apply(super::super::shell::Report::Run(format!("claude --model haiku --session-id {U}")));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        // Without the id, which would have the whole line taken for one with a secret.
        assert_eq!((s.cmd.as_deref(), s.prog.as_deref(), s.convo.as_ref()), (Some("claude --model haiku"), Some("claude"), Some(&id)));
        // Another program runs now.
        sh.shell.lock().unwrap().apply(super::super::shell::Report::Run("npm test".into()));
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd.as_deref(), s.convo), (Some("npm test"), None));
        // Back at the prompt: nothing runs.
        sh.shell.lock().unwrap().prompt(true);
        assert_eq!(snapshot_with(&sh, "/bin/zsh", 10, 20, no_info).convo, None);
        // Restored, its command not run yet.
        sh.shell.lock().unwrap().pending = Some("claude --model haiku".into());
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, no_info);
        assert_eq!((s.cmd.as_deref(), s.convo.as_ref()), (Some("claude --model haiku"), Some(&id)));
        // Without a hook, the program in front, and what it was started with.
        let sh = shared(30, 4);
        *sh.convo.lock().unwrap() = super::super::convo::Now { known: Some(id.clone()), no_tag: false };
        *sh.fg.lock().unwrap() = fg_of("claude", "/fg/dir", false, 42);
        let info = |_: i32| -> Info { Some((vec!["claude".into(), "--session-id".into(), U.into(), "--model".into(), "haiku".into()], vec![])) };
        let s = snapshot_with(&sh, "/bin/zsh", 10, 20, info);
        assert_eq!((s.cmd.as_deref(), s.convo.as_ref()), (Some("claude --model haiku"), Some(&id)));
        *sh.fg.lock().unwrap() = fg_of("vim", "/fg/dir", false, 42);
        assert_eq!(snapshot_with(&sh, "/bin/zsh", 10, 20, info).convo, None);
    }

    #[test]
    fn marker_name_is_the_tty_basename() {
        assert_eq!(marker_name("/dev/ttys012").as_deref(), Some("ttys012"));
        assert_eq!(marker_name("/dev/"), None);
        assert_eq!(marker_name(""), None);
    }

    fn shared(cols: u16, rows: u16) -> Shared {
        shared_with_input(cols, rows).0
    }

    fn shared_with_input(cols: u16, rows: u16) -> (Shared, mpsc::UnboundedReceiver<Vec<u8>>) {
        let (input, rx) = mpsc::unbounded_channel();
        let sh = Shared {
            emu: Mutex::new(Emu::new(cols, rows)),
            rev: watch::channel(0).0,
            input,
            meta: Meta { key: "0123456789abcdef".into(), timeline: false, name: Mutex::new("t".into()), base: Mutex::default(), command: "sh".into(), shell: "/bin/zsh".into(), started: 10, pid: 1, ticket: None, named: AtomicBool::new(false), by: None },
            viewers: AtomicU32::new(0),
            ended: watch::channel(false).0,
            activity: AtomicU64::new(0),
            fit: Mutex::default(),
            ps: Mutex::new(None),
            tracker: Mutex::new(None),
            title: Mutex::new(None),
            fg: Mutex::default(),
            fg_rev: watch::channel(0).0,
            ai: Mutex::default(),
            shell: Mutex::default(),
            resumes: Mutex::default(),
            input_at: AtomicU64::new(0),
            typed_at: AtomicU64::new(0),
            input_ms: AtomicU64::new(0),
            seq_ms: AtomicU64::new(0),
            working_ms: AtomicU64::new(0),
            next: Mutex::new(None),
            ps_seq: AtomicU64::new(0),
            shell_last: AtomicBool::new(false),
            dirty: watch::channel(0).0,
        clip: watch::channel("".into()).0,
            tty: None,
            term_program: None,
            #[cfg(unix)]
            pty: std::sync::OnceLock::new(),
            #[cfg(windows)]
            child_pid: std::sync::OnceLock::new(),
            first: Mutex::default(),
            end: tokio::sync::Notify::new(),
            end_by: Default::default(),
            parking: AtomicBool::new(false),
        tagging: AtomicBool::new(false),
        tag_tries: Default::default(),
        tag_prog: Default::default(),
        local: None,
            parked: AtomicBool::new(false),
            filled: Default::default(),
            prompted: tokio::sync::Notify::new(),
            secret_asked: AtomicBool::new(false),
            tap: std::sync::OnceLock::new(),
            window_card: Mutex::new(None),
            window_answer: Mutex::new(None),
            window_off: AtomicU64::new(0),
            nested: false,
            start_dir: Default::default(),
            convo: Mutex::default(),
            first_in: Mutex::default(),
        };
        (sh, rx)
    }

    /// Before each write to the window, notes what is already queued for the program, then the write.
    struct Ordered {
        rx: mpsc::UnboundedReceiver<Vec<u8>>,
        log: Vec<String>,
    }

    impl Write for Ordered {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            while let Ok(v) = self.rx.try_recv() {
                self.log.push(format!("reply:{}", v.len()));
            }
            self.log.push("window".into());
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_title_reaches_the_status_even_with_program_status_off() {
        let (sh, _rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"\x1b]1;~/git/rapp\x07"[..]]));
        pump_output(pty, &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        assert_eq!(sh.status().title.as_deref(), Some("~/git/rapp"));
    }

    #[test]
    // `hook_cwd` is only on Windows: the update fills it there.
    #[cfg_attr(not(windows), allow(clippy::needless_update))]
    fn a_title_is_credited_to_the_program_in_front_when_it_arrives() {
        use super::super::fg::Fg;
        let (sh, _rx) = shared_with_input(30, 4);
        let fgd = |prog: &str, shell: bool| Fg { prog: Some(prog.into()), cwd: Some("/h/x".into()), shell, probed: true, pgrp: None, ..Default::default() };
        // The last once-a-second probe still saw the shell; vim has just started and sets its title.
        *sh.fg.lock().unwrap() = fgd("zsh", true);
        let window = Mutex::new(Window::new(Vec::new()).titles("/h".into()));
        let (tx, _d) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"\x1b]0;notes.txt\x07"[..]]));
        pump_output(pty, &window, &sh, tx, Emu::feed, None, |sh: &Shared| *sh.fg.lock().unwrap() = fgd("vim", false));
        let mut w = window.lock().unwrap();
        assert!(w.get_ref().ends_with("~/x · vim — notes.txt\x07".as_bytes()), "{:?}", String::from_utf8_lossy(w.get_ref()));
        // The next tick's probe agrees: the title stays.
        let at = Instant::now() + Duration::from_secs(2);
        w.refresh_title(&fgd("vim", false), at).unwrap();
        assert!(w.get_ref().ends_with("~/x · vim — notes.txt\x07".as_bytes()));
    }

    #[test]
    fn a_shell_back_in_front_of_a_dead_programs_alt_screen_leaves_it_on_the_second_probe() {
        let (sh, _rx) = shared_with_input(30, 4);
        sh.emu.lock().unwrap().feed(b"1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n\x1b[?1049h\x1b[?1000h");
        *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        let window = Mutex::new(Window::new(Vec::new()));
        let mut streak = 0;
        clear_leftovers(&window, &sh, &mut streak);
        assert!(window.lock().unwrap().get_ref().is_empty(), "one probe could be the moment the program exits");
        assert!(sh.emu.lock().unwrap().screen().alt);
        clear_leftovers(&window, &sh, &mut streak);
        let out = window.lock().unwrap().get_ref().clone();
        assert!(out.ends_with(b"\x1b[?1049l"), "{:?}", String::from_utf8_lossy(&out));
        let s = sh.emu.lock().unwrap().screen();
        assert!(!s.alt && s.hist > 0, "back on the main screen, with its history to scroll");
        assert!(sh.emu.lock().unwrap().leftovers().is_empty());
        clear_leftovers(&window, &sh, &mut streak);
        assert_eq!(window.lock().unwrap().get_ref(), &out, "written once");
    }

    #[test]
    fn a_full_screen_program_in_front_keeps_its_alt_screen() {
        let (sh, _rx) = shared_with_input(30, 4);
        sh.emu.lock().unwrap().feed(b"\x1b[?1049h");
        let window = Mutex::new(Window::new(Vec::new()));
        // vim started from the shell; then `exec vim`, where the holder's own process runs vim.
        for fg in [fg_of("vim", "/h", false, 9), fg_of("vim", "/h", true, 5)] {
            *sh.fg.lock().unwrap() = fg;
            let mut streak = 0;
            for _ in 0..3 {
                clear_leftovers(&window, &sh, &mut streak);
            }
            assert!(window.lock().unwrap().get_ref().is_empty());
            assert!(sh.emu.lock().unwrap().screen().alt);
        }
    }

    #[test]
    fn leftovers_wait_for_the_window_between_sequences() {
        let (sh, _rx) = shared_with_input(30, 4);
        *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        let window = Mutex::new(Window::new(Vec::new()));
        // The program stopped in the middle of a sequence: nothing goes in until the window is back at rest.
        window.lock().unwrap().output(b"\x1b[?1049h\x1b[3").unwrap();
        sh.emu.lock().unwrap().feed(b"\x1b[?1049h");
        let mut streak = 0;
        clear_leftovers(&window, &sh, &mut streak);
        clear_leftovers(&window, &sh, &mut streak);
        assert!(sh.emu.lock().unwrap().screen().alt);
        window.lock().unwrap().output(b"m").unwrap();
        clear_leftovers(&window, &sh, &mut streak);
        assert!(!sh.emu.lock().unwrap().screen().alt);
    }

    #[test]
    fn a_hand_named_session_reports_no_title() {
        let (sh, _rx) = shared_with_input(30, 4);
        sh.meta.named.store(true, Ordering::Relaxed);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        pump_output(Chunks(VecDeque::from([&b"\x1b]0;vim\x07"[..]])), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        assert_eq!(sh.status().title, None);
    }

    #[test]
    fn the_probe_answer_is_queued_before_the_window_sees_the_probe() {
        let (sh, rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Ordered { rx, log: vec![] }));
        let (tx, _d) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"\x1b]7501;?\x07\x1b[c"[..]]));
        pump_output(pty, &window, &sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
        assert_eq!(window.lock().unwrap().get_ref().log, ["reply:10", "window"]);
    }

    #[cfg(unix)]
    #[test]
    fn agy_s_status_line_saying_an_approval_waits_is_a_question() {
        let sh = shared(80, 24);
        let d = tempfile::tempdir().unwrap();
        let path = super::super::ai::record_path(d.path(), "1796734500T0A");
        *sh.ai.lock().unwrap() = super::super::ai::Watch::new(Some(path.clone()));
        *sh.fg.lock().unwrap() = super::super::fg::Fg { prog: Some("agy".into()), probed: true, pgrp: Some(42), ..Default::default() };
        *sh.tracker.lock().unwrap() = Some(Tracker::default());
        let start = now();
        sh.ai.lock().unwrap().follow(Some("agy"), Some(42), start, |_, _| super::super::ai::Said::default());
        let state = |sh: &Shared| sh.ps.lock().unwrap().as_ref().map(|p| p.state.clone());
        follow_asks(&sh);
        assert_eq!(state(&sh), None, "no record yet");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!(r#"{{"at": {}, "prog": "agy", "model": "m", "asks": true}}"#, start + 1)).unwrap();
        follow_asks(&sh);
        assert_eq!(state(&sh).as_deref(), Some("blocked"));
        // Another program in front: not its record.
        *sh.fg.lock().unwrap() = super::super::fg::Fg { prog: Some("zsh".into()), probed: true, shell: true, pgrp: Some(5), ..Default::default() };
        follow_asks(&sh);
        assert_eq!(state(&sh), None);
    }

    #[test]
    fn a_panicking_tracker_is_dropped_and_output_keeps_flowing() {
        let mut t = Some(Tracker::default());
        assert!(track(&mut t, |_| panic!("tracker fell over")).is_none());
        assert!(t.is_none());
        assert!(track(&mut t, |t| t.feed(b"x", 1)).is_none());
    }

    #[test]
    fn a_tracker_that_panics_later_takes_its_status_along() {
        let (sh, _rx) = shared_with_input(30, 4);
        print(&sh, ASKING);
        let seq = sh.status().ps.unwrap().seq;
        retrack(&sh, &mut sh.ps.lock().unwrap(), &mut sh.tracker.lock().unwrap(), |_| panic!("tracker fell over"));
        assert!(sh.tracker.lock().unwrap().is_none());
        assert_eq!((sh.status().ps, sh.ps_seq.load(Ordering::Relaxed)), (None, seq + 1));
    }

    #[test]
    fn a_report_updates_shared_ps() {
        let (sh, _rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"\x1b]7501;state=blocked:kind=permission:app=claude-code\x07"[..]]));
        pump_output(pty, &window, &sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
        let ps = sh.status().ps.unwrap();
        assert_eq!((ps.state.as_str(), ps.kind.as_deref()), ("blocked", Some("permission")));
    }

    const ASKING: &[u8] = b"\x1b]7501;state=blocked:kind=permission:app=claude-code\x07";

    /// More output through the pump, to the tracker the output before it left.
    fn print(sh: &Shared, b: &'static [u8]) {
        let t = sh.tracker.lock().unwrap().take().unwrap_or_default();
        let (tx, _d) = oneshot::channel();
        pump_output(Chunks(VecDeque::from([b])), &Mutex::new(Window::new(Vec::new())), sh, tx, Emu::feed, Some(t), |_: &Shared| {});
    }

    /// A probe saw the program in front; now the shell is.
    fn shell_after_claude(sh: &Shared) -> Stale {
        let mut stale = Stale::default();
        *sh.fg.lock().unwrap() = fg_of("claude", "/h", false, 9);
        drop_stale(sh, &mut stale);
        *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        stale
    }

    /// The hook says the shell waits for the person (model tier spec §3): the status carries it until the next command runs,
    /// or a program comes to the front.
    #[test]
    fn a_need_lasts_until_the_next_run_or_a_program() {
        let (sh, _rx) = super::super::reply::tests::shared();
        // "codex 不行" and "codex -m x", as the hook reports them.
        print(&sh, b"\x1b]7502;run;Y29kZXg=\x07\x1b]7502;need;Y29kZXgg5LiN6KGM\x07\x1b]133;A;rapp=1\x07");
        assert_eq!(sh.status().need.as_deref(), Some("codex 不行"));
        print(&sh, b"\x1b]7502;run;Y29kZXggLW0geA==\x07");
        assert_eq!(sh.status().need, None);
        // Again; then a program in front.
        print(&sh, b"\x1b]7502;need;Y29kZXgg5LiN6KGM\x07");
        *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        assert_eq!(sh.status().need.as_deref(), Some("codex 不行"));
        *sh.fg.lock().unwrap() = fg_of("vim", "/h", false, 9);
        assert_eq!(sh.status().need, None, "not while a program is in front");
        assert!(sh.shell.lock().unwrap().need.is_some());
        #[cfg(unix)]
        {
            forget_need(&sh);
            *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
            assert_eq!(sh.status().need, None, "the program in front ended it");
        }
    }

    #[test]
    fn the_shell_back_in_front_twice_ends_what_only_a_running_program_can_be() {
        let reports = [(ASKING, "blocked"), (b"\x1b]7501;state=working\x07", "working"), (b"\x1b]7501;state=idle\x07", "idle")];
        for (report, state) in reports {
            let (sh, _rx) = super::super::reply::tests::shared();
            print(&sh, report);
            let seq = sh.st().unwrap().seq;
            let mut stale = shell_after_claude(&sh);
            drop_stale(&sh, &mut stale);
            assert_eq!(sh.status().ps.unwrap().state, state, "one probe could be the moment the program exits");
            drop_stale(&sh, &mut stale);
            assert_eq!((sh.status().ps, sh.st()), (None, None), "{state}");
            let after = sh.ps_seq.load(Ordering::Relaxed);
            assert!(after > seq, "{state}");
            // Nothing left to drop.
            drop_stale(&sh, &mut stale);
            drop_stale(&sh, &mut stale);
            assert_eq!((sh.ps_seq.load(Ordering::Relaxed), stale.probes), (after, 0), "{state}");
        }
    }

    #[test]
    fn a_shell_never_seen_to_give_way_keeps_the_status() {
        let (sh, _rx) = super::super::reply::tests::shared();
        print(&sh, ASKING);
        let was = sh.status().ps;
        *sh.fg.lock().unwrap() = fg_of("sh", "/h", true, 5);
        let mut stale = Stale::default();
        for _ in 0..5 {
            drop_stale(&sh, &mut stale);
            assert_eq!(sh.status().ps, was);
        }
    }

    #[test]
    fn done_and_error_outlive_the_program() {
        for (root, state) in [(&b"\x1b]7501;state=done:app=codex\x07"[..], "done"), (b"\x1b]7501;state=error:app=codex\x07", "error")] {
            let (sh, _rx) = super::super::reply::tests::shared();
            // Reported long ago, to tell when the state below the question began anew.
            let mut t = Tracker::default();
            t.feed(root, 10);
            t.feed(b"\x1b]7501;state=blocked:id=a:kind=question\x07", 20);
            sh.set_ps(t.ps().cloned());
            *sh.tracker.lock().unwrap() = Some(t);
            let was = sh.status().ps.unwrap();
            assert_eq!((was.state.as_str(), was.children.len(), was.since), ("blocked", 1, 20));
            let t0 = now();
            let mut stale = shell_after_claude(&sh);
            for _ in 0..4 {
                drop_stale(&sh, &mut stale);
            }
            let ps = sh.status().ps.unwrap();
            assert_eq!((ps.state.as_str(), ps.children.len(), ps.seq), (state, 0, was.seq + 1));
            assert!((t0..=now()).contains(&ps.since), "{}", ps.since);
            assert_eq!(ps.stopped, ps.since);
        }
    }

    #[test]
    fn another_program_in_front_keeps_the_status() {
        let (sh, _rx) = super::super::reply::tests::shared();
        print(&sh, ASKING);
        let was = sh.status().ps;
        let mut stale = Stale::default();
        let mut probe = |fg: super::super::fg::Fg| {
            *sh.fg.lock().unwrap() = fg;
            drop_stale(&sh, &mut stale);
            sh.status().ps
        };
        for _ in 0..5 {
            assert_eq!(probe(fg_of("claude", "/h", false, 9)), was);
        }
        // Seen between two looks at the shell, it starts the count again.
        for (prog, shell) in [("zsh", true), ("claude", false), ("zsh", true)] {
            assert_eq!(probe(fg_of(prog, "/h", shell, 5)), was);
        }
        assert_eq!(probe(fg_of("zsh", "/h", true, 5)), None);
    }

    #[test]
    fn a_report_after_the_clean_up_counts_again() {
        let (sh, _rx) = super::super::reply::tests::shared();
        print(&sh, b"\x1b]7501;state=blocked:id=a:kind=question\x07");
        let mut stale = shell_after_claude(&sh);
        drop_stale(&sh, &mut stale);
        drop_stale(&sh, &mut stale);
        let seq = sh.ps_seq.load(Ordering::Relaxed);
        assert_eq!(sh.status().ps, None);
        print(&sh, b"\x1b]7501;state=working\x07");
        let ps = sh.status().ps.unwrap();
        assert_eq!((ps.state.as_str(), ps.children.len(), ps.seq), ("working", 0, seq + 1));
        assert_eq!(sh.st().unwrap().seq, seq + 1);
    }

    #[test]
    fn a_child_that_changes_does_not_hide_what_was_typed() {
        use super::super::reply::{apply, Reply};
        let (sh, mut rx) = super::super::reply::tests::shared();
        print(&sh, b"\x1b]7501;state=idle\x07");
        let st = sh.st();
        // Half a line, with no Enter yet.
        sh.note_input();
        let reports = [(&b"\x1b]7501;state=working:id=a\x07"[..], 1), (b"\x1b]7501;state=done:id=a\x07", 1), (b"\x1b]7501;state=clear:id=a\x07", 0)];
        for (report, children) in reports {
            print(&sh, report);
            // As the Host component does: for the status it just saw.
            let ps = sh.status().ps.unwrap();
            assert_eq!(ps.children.len(), children);
            let r = Reply { seq: Some(ps.seq), text: Some("x".into()), enter: true, ..Default::default() };
            assert_eq!(apply(&sh, &r), Err(serde_json::json!({ "error": "typed", "seq": ps.seq })));
            // Nor is it what `rapp term wait --after` waits for.
            assert_eq!(sh.st(), st);
        }
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn with_the_question_gone_the_hooks_word_is_the_state() {
        let (sh, _rx) = super::super::reply::tests::shared();
        let st = || sh.st().map(|s| (s.state, s.seq)).unwrap();
        print(&sh, b"\x1b]7502;state;cwd=L3Q=\x07\x1b]133;A;rapp=1\x07\x1b]7502;run;bHM=\x07");
        print(&sh, ASKING);
        assert_eq!(st(), ("blocked".into(), 3));
        let mut stale = shell_after_claude(&sh);
        drop_stale(&sh, &mut stale);
        drop_stale(&sh, &mut stale);
        assert_eq!(st(), ("working".into(), 4), "no new prompt yet");
        print(&sh, b"\x1b]133;A;rapp=1\x07");
        assert_eq!(st(), ("done".into(), 5));
    }

    #[test]
    fn what_opencode_asks_is_read_once_the_screen_has_it() {
        let (cols, lines) = crate::pty::ask::tests::sample("permission-120");
        let draw = |from: &str, to: &str| -> Vec<u8> {
            let rows = lines.iter().enumerate().map(|(i, l)| format!("\x1b[{};1H{}", i + 1, l.replace(from, to)));
            format!("\x1b[?2026h{}\x1b[?2026l", rows.collect::<String>()).into_bytes()
        };
        let (first, second) = (draw("", ""), draw("touch", "rm -f"));
        // The last box is cut short inside its redraw.
        let part = &draw("touch", "mv")[..9000];
        let report = &b"\x1b]7501;state=blocked:kind=permission:app=opencode\x07"[..];
        let run = |chunks: Vec<&[u8]>| {
            let (sh, _rx) = shared_with_input(cols, lines.len() as u16);
            let window = Mutex::new(Window::new(Vec::new()));
            let (tx, _d) = oneshot::channel();
            let pty = Chunks(chunks.into_iter().map(|c| c.to_vec()).collect::<Vec<_>>().leak().iter().map(|c| &c[..]).collect());
            pump_output(pty, &window, &sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
            let ps = sh.status().ps.unwrap();
            (ps.seq, ps.ask.map(|a| a.text))
        };
        assert_eq!(run(vec![report]), (1, None));
        assert_eq!(run(vec![report, &first]), (1, Some("touch 120.txt".into())));
        assert_eq!(run(vec![report, &first, &second]), (2, Some("rm -f 120.txt".into())));
        assert_eq!(run(vec![report, &first, part]), (1, Some("touch 120.txt".into())));
        let other = &b"\x1b]7501;state=blocked:kind=permission:app=codex\x07"[..];
        assert_eq!(run(vec![other, &first]), (1, None));
    }

    #[test]
    fn a_7502_report_updates_shared_shell_and_bumps_dirty() {
        let (sh, _rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let before = *sh.dirty.borrow();
        let pty = Chunks(VecDeque::from([&b"\x1b]7502;state;cwd=L3RtcA==\x07\x1b]7502;run;bHM=\x07"[..]]));
        pump_output(pty, &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        let st = sh.shell.lock().unwrap().clone();
        assert!(st.hooked);
        assert_eq!((st.cwd.as_deref(), st.running.as_deref()), (Some("/tmp"), Some("ls")));
        assert!(*sh.dirty.borrow() > before);
        // A prompt ends the run.
        let (tx, _d) = oneshot::channel();
        pump_output(Chunks(VecDeque::from([&b"\x1b]133;A\x07"[..]])), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        assert_eq!(sh.shell.lock().unwrap().running, None);
    }

    #[cfg(unix)]
    #[test]
    fn the_hooks_mark_empties_the_line_and_probes_who_is_in_front() {
        let (sh, _rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let pump = |b: &'static [u8], front: fn(&Shared)| {
            let (tx, _d) = oneshot::channel();
            pump_output(Chunks(VecDeque::from([b])), &window, &sh, tx, Emu::feed, None, front);
            let line = sh.shell.lock().unwrap();
            sh.at_empty_prompt(&line)
        };
        let zsh = |sh: &Shared| *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        assert!(!pump(b"\x1b]133;A;rapp=1\x07", zsh), "no hook");
        assert!(pump(b"\x1b]7502;state;cwd=L3RtcA==\x07\x1b]133;A;rapp=1\x07", zsh));
        assert!(!pump(b"\x1b]7502;run;bHM=\x07", zsh));
        assert!(!pump(b"\x1b]133;A\x07", zsh), "any other mark");
        // A prompt of a shell on another machine: the last once-a-second probe still saw this one's shell.
        assert!(!pump(b"\x1b]133;A;rapp=1\x07", |sh| *sh.fg.lock().unwrap() = fg_of("ssh", "/h", false, 9)));
        assert!(pump(b"\x1b]133;A;rapp=1\x07", zsh));
    }

    #[tokio::test(start_paused = true)]
    async fn a_pre_typed_command_fills_the_line() {
        let (sh, mut rx) = shared_with_input(30, 4);
        *sh.fg.lock().unwrap() = fg_of("zsh", "/h", true, 5);
        *sh.shell.lock().unwrap() = super::super::shell::ShellState { hooked: true, prefill: true, ..Default::default() };
        let sh = Arc::new(sh);
        spawn_prefill(&sh, Some("claude -c".into()), true);
        sh.shell.lock().unwrap().prompt(true);
        assert!(!sh.at_empty_prompt(&sh.shell.lock().unwrap()), "it is about to be typed");
        sh.prompted.notify_one();
        assert_eq!(rx.recv().await.unwrap(), b"claude -c");
        let line = sh.shell.lock().unwrap().clone();
        assert!(!line.prefill && !line.empty);
        assert_eq!(sh.status().input, 0, "nobody typed it");
    }

    /// With `enter` it runs: one Enter behind it, and no line end of its own.
    #[tokio::test(start_paused = true)]
    async fn a_command_to_run_gets_one_enter() {
        let (sh, mut rx) = shared_with_input(30, 4);
        *sh.shell.lock().unwrap() = super::super::shell::ShellState { hooked: true, prefill: true, ..Default::default() };
        let sh = Arc::new(sh);
        spawn_prefill_with(&sh, Some("claude -c\n".into()), true, true);
        sh.prompted.notify_one();
        assert_eq!(rx.recv().await.unwrap(), b"claude -c\r");
    }

    #[tokio::test(start_paused = true)]
    async fn a_command_never_pre_typed_leaves_the_line_to_the_next_prompt() {
        let (sh, mut rx) = shared_with_input(30, 4);
        *sh.shell.lock().unwrap() = super::super::shell::ShellState { hooked: true, prefill: true, ..Default::default() };
        let sh = Arc::new(sh);
        spawn_prefill(&sh, Some("claude -c".into()), true);
        tokio::time::sleep(PREFILL_HOOKED_WAIT + Duration::from_secs(1)).await;
        assert!(!sh.shell.lock().unwrap().prefill);
        assert!(rx.try_recv().is_err());
    }

    #[cfg(unix)]
    fn card(seq: u64) -> super::super::window_card::WindowCard {
        super::super::window_card::WindowCard { seq, line: format!("rApp：card {seq}"), deny_only: false }
    }

    /// As if the card's line had been drawn at the Unix millisecond `at`.
    #[cfg(unix)]
    fn drawn(sh: &Shared, at: u64) {
        let mut c = sh.window_card.lock().unwrap();
        let u = c.as_mut().unwrap();
        (u.at, u.whole) = (at, true);
    }

    #[cfg(unix)]
    fn pump_into(sh: &Shared, window: &Mutex<Window<Vec<u8>>>, b: &'static [u8]) {
        let (tx, _d) = oneshot::channel();
        pump_output(Chunks(VecDeque::from([b])), window, sh, tx, Emu::feed, None, |_: &Shared| {});
    }

    /// What the window sends by itself leaves an empty prompt empty, and still goes to the program; a key does not
    /// (host-rename-fix: a new Windows window answers at once, and its prompt never was empty for the Host's start).
    #[test]
    fn the_windows_own_reports_leave_the_prompt_empty() {
        let (sh, mut rx) = shared_with_input(20, 4);
        {
            let mut l = sh.shell.lock().unwrap();
            l.hooked = true;
            l.prompt(true);
            assert!(l.empty);
        }
        for r in [&b"\x1b[I"[..], b"\x1b[1;1R", b"\x1b[13;28;13;0;0;1_", b"\x1b[16;42;0;1;16;1_\x1b[O"] {
            assert!(from_keyboard(&sh.input, &sh, r, 1000));
            assert_eq!(rx.try_recv().unwrap(), r);
            assert!(sh.shell.lock().unwrap().empty, "{r:?}");
        }
        // Shift with F3, and a key pressed in win32-input-mode.
        for k in [&b"\x1b[1;2R"[..], b"\x1b[65;30;97;1;0;1_"] {
            sh.shell.lock().unwrap().prompt(true);
            assert!(from_keyboard(&sh.input, &sh, k, 1000));
            assert!(!sh.shell.lock().unwrap().empty, "{k:?}");
        }
    }

    /// The half second counts from when the line was first in the window: a card never drawn takes no key.
    #[cfg(unix)]
    #[test]
    fn a_card_counts_from_when_its_line_was_drawn() {
        let (sh, mut rx) = shared_with_input(20, 4);
        show_card(&sh, Some(card(4)));
        let later = now_ms() + 10_000;
        // A window that is no terminal.
        let blind = Mutex::new(Window::new(Vec::new()).tty(false));
        card_tick(&blind, &sh);
        assert!(blind.lock().unwrap().get_ref().is_empty());
        assert!(from_keyboard(&sh.input, &sh, b"y", later));
        assert_eq!(rx.try_recv().unwrap(), b"y");
        // Output stopped inside a sequence, or the window busy.
        let window = Mutex::new(Window::new(Vec::new()));
        window.lock().unwrap().output(b"\x1b[3").unwrap();
        card_tick(&window, &sh);
        {
            let _busy = window.lock().unwrap();
            card_tick(&window, &sh);
        }
        assert_eq!(sh.window_card.lock().unwrap().as_ref().map(|u| u.at), Some(0));
        assert!(from_keyboard(&sh.input, &sh, b"n", later));
        assert_eq!(rx.try_recv().unwrap(), b"n");
        assert_eq!(sh.status().answer(), None);
        // Drawn now.
        window.lock().unwrap().output(b"1m").unwrap();
        let before = now_ms();
        card_tick(&window, &sh);
        let at = sh.window_card.lock().unwrap().as_ref().unwrap().at;
        assert!(at >= before, "{at} < {before}");
        assert!(from_keyboard(&sh.input, &sh, b"n", at + 500));
        assert!(rx.try_recv().is_err());
        assert_eq!(sh.status().answer().map(|a| (a.seq, a.allow)), Some((4, false)));
    }

    /// After the window changed size the line goes to the new last row, and the row it was on comes back.
    #[cfg(unix)]
    #[test]
    fn a_resized_window_gets_the_line_at_its_new_last_row() {
        use super::super::window_card::{banner, repaint};
        let (sh, _rx) = shared_with_input(20, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let len = || window.lock().unwrap().get_ref().len();
        let out = |from: usize| window.lock().unwrap().get_ref()[from..].to_vec();
        pump_into(&sh, &window, b"\x1b[4;1Hbottom\x1b[1;1H");
        show_card(&sh, Some(card(4)));
        card_tick(&window, &sh);
        // Taller: the old row from the emulator, then the line at the bottom. No second bell.
        sh.emu.lock().unwrap().resize(20, 6);
        let at = len();
        card_tick(&window, &sh);
        let mut want = repaint(&sh.emu.lock().unwrap().screen().lines[3], 4);
        want.extend(banner("rApp：card 4", 20, 6));
        assert_eq!(out(at), want);
        // Once.
        let at = len();
        card_tick(&window, &sh);
        assert_eq!(out(at), b"");
        // Shorter: its old row is gone, only the line goes.
        sh.emu.lock().unwrap().resize(20, 3);
        let at = len();
        card_tick(&window, &sh);
        assert_eq!(out(at), banner("rApp：card 4", 20, 3));
        // Narrower: the line again, cut to the new width.
        sh.emu.lock().unwrap().resize(12, 3);
        let at = len();
        card_tick(&window, &sh);
        assert_eq!(out(at), banner("rApp：card 4", 12, 3));
        // Output and the end put back the row the line is on now.
        let row = |sh: &Shared| sh.emu.lock().unwrap().screen().lines[2].clone();
        let (at, before) = (len(), row(&sh));
        pump_into(&sh, &window, b"x");
        assert!(out(at).starts_with(&repaint(&before, 3)));
        show_card(&sh, None);
        let at = len();
        card_tick(&window, &sh);
        assert!(out(at).starts_with(&repaint(&row(&sh), 3)));
    }

    /// The program setting the title it had already, again, also writes over the card's.
    #[cfg(unix)]
    #[test]
    fn the_cards_title_stays_when_the_program_sends_its_same_title_again() {
        use super::super::window_card::{banner, title, TITLE};
        let (sh, _rx) = shared_with_input(20, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        show_card(&sh, Some(card(4)));
        card_tick(&window, &sh);
        let at = window.lock().unwrap().get_ref().len();
        let (tx, _d) = oneshot::channel();
        let same: &[u8] = b"\x1b]2;vim\x07";
        pump_output(Chunks(VecDeque::from([same, same])), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        let out = window.lock().unwrap().get_ref()[at..].to_vec();
        let mut tail = same.to_vec();
        tail.extend(banner("rApp：card 4", 20, 4));
        tail.extend(title(TITLE));
        assert!(out.ends_with(&tail), "{:?}", String::from_utf8_lossy(&out));
        let n = out.windows(title(TITLE).len()).filter(|w| *w == title(TITLE).as_slice()).count();
        assert_eq!(n, 2);
    }

    /// A title the program sets while the card waits does not replace the card's; the program has its latest back after.
    #[cfg(unix)]
    #[test]
    fn the_cards_title_stays_until_it_goes_and_the_programs_latest_comes_back() {
        use super::super::window_card::{banner, repaint, title, TITLE};
        let (sh, _rx) = shared_with_input(20, 4);
        *sh.title.lock().unwrap() = Some("vim".into());
        let window = Mutex::new(Window::new(Vec::new()));
        let len = || window.lock().unwrap().get_ref().len();
        let out = |from: usize| window.lock().unwrap().get_ref()[from..].to_vec();
        show_card(&sh, Some(card(4)));
        card_tick(&window, &sh);
        let row = sh.emu.lock().unwrap().screen().lines[3].clone();
        let at = len();
        pump_into(&sh, &window, b"\x1b]2;vim2\x07");
        let mut want = repaint(&row, 4);
        want.extend(b"\x1b]2;vim2\x07");
        want.extend(banner("rApp：card 4", 20, 4));
        want.extend(title(TITLE));
        assert_eq!(out(at), want);
        // Output with no title leaves it be.
        let at = len();
        pump_into(&sh, &window, b"z");
        let mut want = repaint(&row, 4);
        want.extend(b"z");
        want.extend(banner("rApp：card 4", 20, 4));
        assert_eq!(out(at), want);
        show_card(&sh, None);
        let at = len();
        card_tick(&window, &sh);
        let mut want = repaint(&sh.emu.lock().unwrap().screen().lines[3], 4);
        want.extend(title("vim2"));
        assert_eq!(out(at), want);
    }

    #[cfg(unix)]
    #[test]
    fn an_n_typed_in_the_window_refuses_the_card_and_a_y_allows_nothing() {
        use super::super::window_card::WindowAnswer;
        let (sh, mut rx) = shared_with_input(30, 4);
        // A y allows nothing (SF-261213-08): it is typing like any key, and puts the card off there.
        show_card(&sh, Some(card(3)));
        drawn(&sh, 500);
        assert!(from_keyboard(&sh.input, &sh, b"y", 1100));
        assert_eq!(rx.try_recv().unwrap(), b"y");
        assert_eq!(sh.status().answer(), None);
        assert!(sh.window_card.lock().unwrap().is_none());
        show_card(&sh, Some(card(4)));
        drawn(&sh, 1000);
        assert_eq!(sh.status().answer(), None);
        assert!(from_keyboard(&sh.input, &sh, b"n", 1600));
        assert!(rx.try_recv().is_err(), "the program got the n");
        assert_eq!(sh.status().answer(), Some(WindowAnswer { seq: 4, allow: false }));
        // Kept while serve sends the same card again, which is not shown again.
        show_card(&sh, Some(card(4)));
        assert_eq!(sh.status().answer(), Some(WindowAnswer { seq: 4, allow: false }));
        assert!(sh.window_card.lock().unwrap().is_none());
        // Gone with another card.
        show_card(&sh, Some(card(5)));
        drawn(&sh, 2000);
        assert_eq!(sh.status().answer(), None);
        assert!(from_keyboard(&sh.input, &sh, b"N", 2600));
        assert!(rx.try_recv().is_err());
        assert_eq!(sh.status().answer(), Some(WindowAnswer { seq: 5, allow: false }));
        // The same card shown again later keeps when it first came.
        show_card(&sh, Some(card(6)));
        drawn(&sh, 3000);
        show_card(&sh, Some(card(6)));
        assert_eq!(sh.window_card.lock().unwrap().as_ref().map(|u| u.at), Some(3000));
        show_card(&sh, None);
        assert_eq!(sh.status().answer(), None);
        assert!(sh.window_card.lock().unwrap().is_none());
        // With no card a y is only a y.
        assert!(from_keyboard(&sh.input, &sh, b"y", 9900));
        assert_eq!(rx.try_recv().unwrap(), b"y");
    }

    /// Serve shows the card over the socket and reads the answer in the status. A y sent with `reply` is no answer.
    #[cfg(unix)]
    #[tokio::test]
    async fn only_the_window_answers_a_card_shown_over_the_socket() {
        use super::super::window_card::WindowAnswer;
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        local::ensure_dirs(d.path()).unwrap();
        let (l, path) = local::listen(d.path(), 77).await.unwrap();
        let (sh, mut rx) = shared_with_input(30, 4);
        let sh = Arc::new(sh);
        tokio::spawn(accept(l, sh.clone(), "tok".into()));
        local::card(&path, "tok", Some(&card(4))).await.unwrap();
        assert_eq!(sh.window_card.lock().unwrap().as_ref().map(|u| u.card.clone()), Some(card(4)));
        // Drawn long ago.
        drawn(&sh, 1);
        let _ = local::reply(&path, "tok", &serde_json::json!({ "text": "y" })).await;
        let _ = sh.input.send(b"y".to_vec());
        let st = local::status(&path, "tok").await.unwrap();
        assert_eq!(st.answer(), None);
        assert!(!serde_json::to_string(&st).unwrap().contains("answer"));
        while rx.try_recv().is_ok() {}
        assert!(from_keyboard(&sh.input, &sh, b"n", now() * 1000));
        assert!(rx.try_recv().is_err());
        assert_eq!(local::status(&path, "tok").await.unwrap().answer(), Some(WindowAnswer { seq: 4, allow: false }));
        local::card(&path, "tok", None).await.unwrap();
        assert_eq!(local::status(&path, "tok").await.unwrap().answer(), None);
    }

    /// The line goes over the last row with the title and one bell, comes back after the program's output, and the row
    /// is put back from the emulator when the card goes.
    #[cfg(unix)]
    #[test]
    fn the_card_line_stays_over_the_program_and_the_row_comes_back() {
        use super::super::window_card::{banner, repaint, title, TITLE};
        let (sh, _rx) = shared_with_input(20, 4);
        *sh.title.lock().unwrap() = Some("vim".into());
        let window = Mutex::new(Window::new(Vec::new()));
        let out = |from: usize| window.lock().unwrap().get_ref()[from..].to_vec();
        let pump = |b: &'static [u8]| {
            let (tx, _d) = oneshot::channel();
            pump_output(Chunks(VecDeque::from([b])), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        };
        pump(b"\x1b[4;1Hbottom\x1b[1;1H");
        let at = window.lock().unwrap().get_ref().len();
        show_card(&sh, Some(card(4)));
        card_tick(&window, &sh);
        let mut want = banner("rApp：card 4", 20, 4);
        want.extend(title(TITLE));
        want.push(0x07);
        assert_eq!(out(at), want);
        // Once.
        let at = window.lock().unwrap().get_ref().len();
        card_tick(&window, &sh);
        assert_eq!(out(at), b"");
        // Around the program's output: the row the program had first, then the line again, with no bell.
        let row = sh.emu.lock().unwrap().screen().lines[3].clone();
        assert!(row.contains("bottom"), "{row:?}");
        pump(b"x");
        let mut want = repaint(&row, 4);
        want.extend(b"x");
        want.extend(banner("rApp：card 4", 20, 4));
        assert_eq!(out(at), want);
        // Not while the output stops inside a sequence.
        let at = window.lock().unwrap().get_ref().len();
        pump(b"\x1b[3");
        let mut want = repaint(&row, 4);
        want.extend(b"\x1b[3");
        assert_eq!(out(at), want);
        let at = window.lock().unwrap().get_ref().len();
        pump(b"1m");
        let mut want = b"1m".to_vec();
        want.extend(banner("rApp：card 4", 20, 4));
        assert_eq!(out(at), want);
        // Answered: the row is put back and the program's title with it.
        let at = window.lock().unwrap().get_ref().len();
        show_card(&sh, None);
        card_tick(&window, &sh);
        let mut want = repaint(&sh.emu.lock().unwrap().screen().lines[3], 4);
        want.extend(title("vim"));
        assert_eq!(out(at), want);
        let at = window.lock().unwrap().get_ref().len();
        pump(b"y");
        card_tick(&window, &sh);
        assert_eq!(out(at), b"y");
    }

    /// Typing in the window while the card's line is up puts the card off there: the key goes to the program as ever, the
    /// line goes, and the same card sent again is not shown. A y or n then is typing too.
    #[cfg(unix)]
    #[test]
    fn typing_in_the_window_puts_its_card_off_there() {
        let (sh, mut rx) = shared_with_input(30, 4);
        show_card(&sh, Some(card(5)));
        // Before its line is drawn nobody saw it: typing then leaves it be.
        assert!(from_keyboard(&sh.input, &sh, b"q", 1000));
        assert_eq!(rx.try_recv().unwrap(), b"q");
        assert_eq!(sh.status().shown, Some(5));
        drawn(&sh, 2000);
        // The window's reports are no typing.
        assert!(from_keyboard(&sh.input, &sh, b"\x1b[I", 2600));
        assert_eq!(sh.status().shown, Some(5));
        while rx.try_recv().is_ok() {}
        // Too soon after it appeared: typing, which goes to the program and puts the card off.
        assert!(from_keyboard(&sh.input, &sh, b"n", 2300));
        assert_eq!(rx.try_recv().unwrap(), b"n");
        assert!(sh.input_ms.load(Ordering::Relaxed) > 0);
        assert!(sh.window_card.lock().unwrap().is_none());
        assert_eq!((sh.status().shown, sh.status().answer()), (None, None));
        // An n later is only an n.
        assert!(from_keyboard(&sh.input, &sh, b"N", 2900));
        assert_eq!(rx.try_recv().unwrap(), b"N");
        assert_eq!(sh.status().answer(), None);
        // Serve sending it again does not bring it back; another card comes.
        show_card(&sh, Some(card(5)));
        assert!(sh.window_card.lock().unwrap().is_none());
        show_card(&sh, Some(card(6)));
        assert_eq!(sh.status().shown, Some(6));
        drawn(&sh, 3000);
        // Any other key as well.
        assert!(from_keyboard(&sh.input, &sh, b"x", 4000));
        assert_eq!(rx.try_recv().unwrap(), b"x");
        assert!(sh.window_card.lock().unwrap().is_none());
    }

    /// A card serve stops sending goes from the window after [`KEEP_MS`]; each send keeps it, and when its line was drawn.
    #[cfg(unix)]
    #[test]
    fn a_card_serve_stops_sending_goes() {
        use super::super::window_card::{repaint, KEEP_MS};
        let (sh, _rx) = shared_with_input(20, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        show_card(&sh, Some(card(4)));
        card_tick(&window, &sh);
        let at = sh.window_card.lock().unwrap().as_ref().unwrap().at;
        let sent = |sh: &Shared, ms: u64| sh.window_card.lock().unwrap().as_mut().unwrap().sent = ms;
        // Sent a while ago, but not that long.
        sent(&sh, now_ms() - KEEP_MS + 2000);
        card_tick(&window, &sh);
        assert_eq!(sh.status().shown, Some(4));
        // Sent again: kept, drawn when it was.
        sent(&sh, 1);
        show_card(&sh, Some(card(4)));
        let u = sh.window_card.lock().unwrap().clone().unwrap();
        assert!(u.sent + 1000 > now_ms() && u.at == at, "{u:?}");
        // Not sent for too long: gone, and its row put back.
        sent(&sh, now_ms() - KEEP_MS - 1);
        let len = window.lock().unwrap().get_ref().len();
        card_tick(&window, &sh);
        assert_eq!(sh.status().shown, None);
        let out = window.lock().unwrap().get_ref()[len..].to_vec();
        assert!(out.starts_with(&repaint(&sh.emu.lock().unwrap().screen().lines[3], 4)), "{:?}", String::from_utf8_lossy(&out));
    }

    /// A holder run under another one shows no card and takes no key; its status says so.
    #[cfg(unix)]
    #[test]
    fn a_nested_holder_never_shows_or_answers_a_card() {
        let (mut sh, mut rx) = shared_with_input(30, 4);
        sh.nested = true;
        show_card(&sh, Some(card(4)));
        assert!(sh.window_card.lock().unwrap().is_none());
        let st = sh.status();
        assert!(!st.answerable() && st.shown.is_none());
        // Even if one got there.
        *sh.window_card.lock().unwrap() = Some(super::super::window_card::Up::new(card(4), 1));
        drawn(&sh, 1);
        assert!(from_keyboard(&sh.input, &sh, b"y", now_ms()));
        assert_eq!(rx.try_recv().unwrap(), b"y");
        assert_eq!(sh.status().answer(), None);
        let (sh, _rx) = shared_with_input(30, 4);
        assert!(sh.status().answerable());
    }

    /// A line wider than the window is cut, and then y allows nothing; serve's same card in other words is drawn again,
    /// its half second from then.
    #[cfg(unix)]
    #[test]
    fn a_cut_line_takes_only_n_and_a_changed_line_is_drawn_again() {
        use super::super::window_card::{banner, WindowAnswer, WindowCard};
        let (sh, mut rx) = shared_with_input(20, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let long = WindowCard { seq: 4, line: "rApp：Host 想在这里运行 rm -rf ~/x —— 按 y".into(), deny_only: false };
        show_card(&sh, Some(long.clone()));
        card_tick(&window, &sh);
        let at = sh.window_card.lock().unwrap().as_ref().unwrap().at;
        assert!(!sh.window_card.lock().unwrap().as_ref().unwrap().whole);
        assert!(from_keyboard(&sh.input, &sh, b"n", at + 600));
        assert!(rx.try_recv().is_err());
        assert_eq!(sh.status().answer(), Some(WindowAnswer { seq: 4, allow: false }));
        // In other words that fit: drawn again, and y counts from then.
        show_card(&sh, None);
        card_tick(&window, &sh);
        show_card(&sh, Some(WindowCard { seq: 7, line: "rApp：ls".into(), deny_only: false }));
        card_tick(&window, &sh);
        let first = sh.window_card.lock().unwrap().as_ref().unwrap().at;
        let short = WindowCard { seq: 7, line: "rApp：ls -l".into(), deny_only: false };
        show_card(&sh, Some(short.clone()));
        let len = window.lock().unwrap().get_ref().len();
        std::thread::sleep(std::time::Duration::from_millis(5));
        card_tick(&window, &sh);
        assert_eq!(window.lock().unwrap().get_ref()[len..].to_vec(), banner(&short.line, 20, 4));
        let u = sh.window_card.lock().unwrap().clone().unwrap();
        assert!(u.whole && !u.redraw && u.at > first, "{u:?} {first}");
    }

    #[test]
    fn keys_from_the_window_move_typed_at() {
        let (sh, _rx) = shared_with_input(30, 4);
        // A new holder always says `typed`, 0 too: a reader tells it from an old holder that says nothing.
        assert_eq!(sh.status().typed, Some(0));
        assert!(from_keyboard(&sh.input, &sh, b"x", 0));
        assert!(sh.typed_at.load(Ordering::Relaxed) > 0);
        assert!(sh.status().typed > Some(0) && sh.status().input > 0);
    }

    #[test]
    fn input_moves_input_at() {
        let (sh, _rx) = shared_with_input(30, 4);
        assert_eq!(sh.status().input, 0);
        sh.note_input();
        assert!(sh.input_at.load(Ordering::Relaxed) > 0);
        assert!(sh.status().input > 0);
    }

    #[tokio::test]
    async fn a_rename_makes_the_session_hand_named_and_hides_its_title() {
        let (sh, _rx) = shared_with_input(30, 4);
        *sh.title.lock().unwrap() = Some("vim".into());
        assert_eq!(sh.status().title.as_deref(), Some("vim"));
        let sh = Arc::new(sh);
        #[cfg(unix)]
        let (a, b) = tokio::net::UnixStream::pair().unwrap();
        #[cfg(windows)]
        let (a, b) = {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = l.local_addr().unwrap();
            let c = tokio::net::TcpStream::connect(addr);
            let s = l.accept();
            let (c, s) = tokio::join!(c, s);
            (s.unwrap().0, c.unwrap())
        };
        let task = tokio::spawn(client(a, sh.clone(), "tok".into()));
        let (r, mut w) = b.into_split();
        w.write_all(b"{\"op\":\"rename\",\"v\":1,\"name\":\"mine\"}\ntok\n").await.unwrap();
        let mut line = String::new();
        tokio::io::AsyncBufReadExt::read_line(&mut BufReader::new(r), &mut line).await.unwrap();
        task.await.unwrap();
        assert!(line.contains("\"ok\":true"), "{line}");
        assert!(sh.meta.named.load(Ordering::Relaxed));
        assert_eq!(sh.status().title, None);
    }

    #[test]
    fn a_flood_of_probes_gets_64_answers() {
        let (sh, mut rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let flood: &'static [u8] = Box::leak(b"\x1b]7501;?\x07".repeat(1000).into_boxed_slice());
        pump_output(Chunks(VecDeque::from([flood])), &window, &sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
        assert_eq!(rx.try_recv().unwrap().len(), 64 * PROBE_REPLY.len());
        assert!(rx.try_recv().is_err());
        assert_eq!(window.lock().unwrap().get_ref().as_slice(), flood); // the output was not stalled
    }

    #[test]
    fn status_keeps_updating_when_the_emulator_panics() {
        let (sh, _rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"\x1b]7501;state=working\x07"[..]]));
        pump_output(pty, &window, &sh, tx, |_: &mut Emu, _: &[u8]| panic!("the emulator fell over"), Some(Tracker::default()), |_: &Shared| {});
        assert_eq!(sh.status().ps.unwrap().state, "working");
    }

    #[test]
    fn off_means_byte_for_byte_today() {
        let (sh, mut rx) = shared_with_input(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        let bytes: &[u8] = b"\x1b]7501;?\x07\x1b]7501;state=working\x07hi";
        pump_output(Chunks(VecDeque::from([bytes])), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        assert_eq!(window.lock().unwrap().get_ref().as_slice(), bytes);
        assert!(rx.try_recv().is_err() && sh.status().ps.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn root_gets_no_token() {
        assert!(resume_token(true, 501).is_some());
        assert!(resume_token(true, 0).is_none());
        assert!(resume_token(false, 501).is_none());
    }

    /// Takes reports of the process `root` and those below it; the token they need.
    #[cfg(unix)]
    fn take_resumes(sh: &Shared, root: u32) -> String {
        let token = pr::Token::new().unwrap();
        let text = token.as_str().to_string();
        *sh.resumes.lock().unwrap() = Some(pr::Table::new(token, unsafe { libc::geteuid() }));
        sh.pty.set((std::fs::File::open("/dev/null").unwrap().into(), root)).unwrap();
        text
    }

    /// An OSC 7577 report of `pid`, made now.
    #[cfg(unix)]
    fn report_7577(pid: u32, rest: &str, token: &str) -> Vec<u8> {
        let body = pr::tests::signed(&format!("pid={pid}:time={}:{rest}", now()), token);
        format!("\x1b]7577;{body}\x1b\\").into_bytes()
    }

    /// `pid` says now that `argv` (in base64) takes its session up again.
    #[cfg(unix)]
    fn resume_report(pid: u32, argv: &str, token: &str) -> Vec<u8> {
        report_7577(pid, &format!("argv={argv}"), token)
    }

    #[cfg(unix)]
    fn pump(sh: &Shared, bytes: &[u8]) -> Vec<u8> {
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _d) = oneshot::channel();
        pump_output(bytes, &window, sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
        let out = window.lock().unwrap().get_ref().clone();
        out
    }

    /// The command and the directory of the choice.
    #[cfg(unix)]
    fn chosen(sh: &Shared) -> Option<(Vec<String>, Option<String>)> {
        sh.resumes.lock().unwrap().as_ref().unwrap().choice().map(|r| (r.argv.clone(), r.cwd.clone()))
    }

    #[cfg(unix)]
    #[test]
    fn a_report_with_the_token_counts_and_a_forged_one_does_not() {
        let (sh, _rx) = shared_with_input(30, 4);
        let me = std::process::id();
        let token = take_resumes(&sh, me);
        let dirty = || *sh.dirty.borrow();
        let before = dirty();
        pump(&sh, &resume_report(me, "YQ==", "dummy-token-replace-me"));
        assert_eq!((chosen(&sh), dirty()), (None, before));
        let report = resume_report(me, "YQ==,LWM=", &token);
        pump(&sh, &report);
        let here = std::env::current_dir().unwrap().canonicalize().unwrap().to_str().unwrap().to_string();
        let want = Some((vec!["a".to_string(), "-c".into()], Some(here)));
        assert_eq!((chosen(&sh), dirty()), (want.clone(), before + 1));
        pump(&sh, &report);
        pump(&sh, &resume_report(me, "Yg==", "dummy-token-replace-me"));
        assert_eq!((chosen(&sh), dirty()), (want, before + 1), "nothing new to save");
    }

    #[cfg(unix)]
    #[test]
    fn a_report_in_two_reads_is_one() {
        let me = std::process::id();
        let len = resume_report(me, "YQ==", "dummy-token-replace-me").len();
        for cut in [1, 5, len / 2, len - 1] {
            let (sh, _rx) = shared_with_input(30, 4);
            let token = take_resumes(&sh, me);
            let report = resume_report(me, "YQ==", &token);
            let (a, b) = report.split_at(cut);
            let window = Mutex::new(Window::new(Vec::new()));
            let (tx, _d) = oneshot::channel();
            // Never hands out bytes of both in one read.
            pump_output(a.chain(b), &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
            assert_eq!(chosen(&sh).map(|(argv, _)| argv), Some(vec!["a".to_string()]), "{cut}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_restored_program_that_had_no_record_left_takes_no_later_one_along() {
        let me = std::process::id();
        // It took its record back, or lost it with a report that was refused.
        for rest in ["clear=1", "argv="] {
            let (sh, _rx) = shared_with_input(30, 4);
            let token = take_resumes(&sh, me);
            sh.resumes.lock().unwrap().as_mut().unwrap().restored();
            let mut first = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
            pump(&sh, &resume_report(first.id(), "YQ==", &token));
            let had = chosen(&sh).is_some();
            pump(&sh, &report_7577(first.id(), rest, &token));
            let has = chosen(&sh).is_some();
            let _ = first.kill();
            let _ = first.wait();
            assert_eq!((had, has), (true, false), "{rest}");
            sweep_resumes(&sh, Instant::now());
            pump(&sh, &resume_report(me, "Yg==", &token));
            sweep_resumes(&sh, Instant::now());
            assert_eq!(chosen(&sh).map(|(argv, _)| argv), Some(vec!["b".to_string()]), "{rest}");
        }
    }

    #[cfg(unix)]
    fn resume_of(sh: &Shared) -> Option<saved::Resume> {
        snapshot_with(sh, "/bin/zsh", 10, 20, |_| None).resume
    }

    /// The command a terminal was restored with waits for Enter; what was reported of it.
    #[cfg(unix)]
    fn wait_with_resume(sh: &Shared) -> saved::Resume {
        let old = saved::Resume { argv: vec!["old".into()], cwd: Some("/w".into()), at: 5 };
        let mut st = sh.shell.lock().unwrap();
        (st.pending, st.pending_resume) = (Some("old".into()), Some(old.clone()));
        old
    }

    #[cfg(unix)]
    #[test]
    fn the_snapshot_has_what_was_reported() {
        let (sh, _rx) = shared_with_input(30, 4);
        let me = std::process::id();
        let token = take_resumes(&sh, me);
        assert_eq!(resume_of(&sh), None);
        let before = now();
        pump(&sh, &resume_report(me, "YQ==,YiBj", &token));
        let here = std::env::current_dir().unwrap().canonicalize().unwrap().to_str().unwrap().to_string();
        let got = resume_of(&sh).unwrap();
        assert_eq!((got.argv, got.cwd), (vec!["a".to_string(), "b c".into()], Some(here)));
        assert!((before..=now()).contains(&got.at));
        // It names "/r": that goes before where the process is.
        pump(&sh, &report_7577(me, "argv=YQ==:cwd=L3I=", &token));
        assert_eq!(resume_of(&sh).unwrap().cwd.as_deref(), Some("/r"));
        pump(&sh, &report_7577(me, "clear=1", &token));
        assert_eq!(resume_of(&sh), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_report_that_may_not_be_stored_is_none_and_not_the_one_before() {
        let (sh, _rx) = shared_with_input(30, 4);
        let me = std::process::id();
        let token = take_resumes(&sh, me);
        // "a --token=x"
        pump(&sh, &resume_report(me, "YQ==,LS10b2tlbj14", &token));
        assert!(chosen(&sh).is_some());
        wait_with_resume(&sh);
        assert_eq!(resume_of(&sh), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_report_from_a_strange_directory_is_not_kept() {
        let d = tempfile::tempdir().unwrap();
        let odd = d.path().join("a\nb");
        std::fs::create_dir(&odd).unwrap();
        let (sh, _rx) = shared_with_input(30, 4);
        let token = take_resumes(&sh, std::process::id());
        let mut child = std::process::Command::new("/bin/sleep").arg("30").current_dir(&odd).spawn().unwrap();
        pump(&sh, &resume_report(child.id(), "YQ==", &token));
        let (read, control) = (chosen(&sh), resume_of(&sh));
        // One byte more than fits, and one that fits.
        let of_len = |n: usize| {
            use base64::Engine as _;
            let d = base64::engine::general_purpose::STANDARD.encode(format!("/{}", "x".repeat(n - 1)));
            pump(&sh, &report_7577(child.id(), &format!("argv=YQ==:cwd={d}"), &token));
            resume_of(&sh)
        };
        let (long, fits) = (of_len(4097), of_len(4096));
        let _ = child.kill();
        let _ = child.wait();
        assert!(read.is_some_and(|(_, cwd)| cwd.is_some_and(|c| c.ends_with("a\nb"))));
        let got = |r: Option<saved::Resume>| r.map(|r| (r.argv.join(" "), r.cwd.map(|c| c.len())));
        assert_eq!((got(control), got(long), got(fits)), (None, None, Some(("a".into(), Some(4096)))));
    }

    #[cfg(unix)]
    #[test]
    fn a_restored_resume_is_kept_until_the_command_runs() {
        let (sh, _rx) = shared_with_input(30, 4);
        take_resumes(&sh, std::process::id());
        let old = wait_with_resume(&sh);
        pump(&sh, b"\x1b]7502;state;cwd=L3Q=\x07\x1b]133;A;rapp=1\x07");
        assert_eq!(resume_of(&sh), Some(old));
        pump(&sh, b"\x1b]7502;run;bHM=\x07");
        assert_eq!(resume_of(&sh), None);
    }

    /// Without the hook no run is reported: the first record says that the command ran.
    #[cfg(unix)]
    #[test]
    fn a_restored_resume_never_comes_back_after_the_first_record() {
        // How that record goes: taken back later, in the same read, or with a process that did not last.
        for how in ["later", "at once", "died"] {
            let (sh, _rx) = shared_with_input(30, 4);
            let token = take_resumes(&sh, std::process::id());
            sh.resumes.lock().unwrap().as_mut().unwrap().restored();
            let old = wait_with_resume(&sh);
            let mut child = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
            pump(&sh, &resume_report(child.id(), "YQ==", "dummy-token-replace-me"));
            let forged = resume_of(&sh);
            let mut bytes = resume_report(child.id(), "YQ==", &token);
            let clear = report_7577(child.id(), "clear=1", &token);
            if how == "at once" {
                bytes.extend(&clear);
            }
            pump(&sh, &bytes);
            let had = resume_of(&sh).map(|r| r.argv);
            if how == "later" {
                pump(&sh, &clear);
            }
            let _ = child.kill();
            let _ = child.wait();
            if how == "died" {
                sweep_resumes(&sh, Instant::now());
            }
            assert_eq!((forged, had), (Some(old), (how != "at once").then(|| vec!["a".to_string()])), "{how}");
            assert_eq!(resume_of(&sh), None, "{how}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_launched_program_counts_until_it_is_gone_and_one_whose_parent_ended_never_does() {
        use std::io::BufRead;
        // Each prints the pid of its `sleep`: one below the shell, and one whose own parent ends at once.
        for (script, below) in [("sleep 30 & echo $!; wait", true), ("sh -c 'sleep 30 >/dev/null & echo $!'; echo; exec sleep 30", false)] {
            let mut root = std::process::Command::new("/bin/sh").args(["-c", script]).stdout(std::process::Stdio::piped()).spawn().unwrap();
            let mut lines = std::io::BufReader::new(root.stdout.take().unwrap()).lines();
            let pid: u32 = lines.next().unwrap().unwrap().parse().unwrap();
            if !below {
                // The empty line comes once the inner shell is gone.
                lines.next().unwrap().unwrap();
            }
            let (sh, _rx) = shared_with_input(30, 4);
            let token = take_resumes(&sh, root.id());
            pump(&sh, &resume_report(pid, "YQ==", &token));
            let got = chosen(&sh).map(|(argv, _)| argv);
            let t0 = Instant::now();
            sweep_resumes(&sh, t0);
            let kept = chosen(&sh).is_some();
            unsafe { libc::kill(pid as i32, libc::SIGKILL) };
            let _ = root.kill();
            let _ = root.wait();
            while super::super::fg::proc_of(pid).is_some() && t0.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(5));
            }
            let dirty = *sh.dirty.borrow();
            assert_eq!((got, kept), (below.then(|| vec!["a".to_string()]), below), "{script}");
            sweep_resumes(&sh, t0);
            assert_eq!((chosen(&sh).is_some(), *sh.dirty.borrow()), (below, dirty), "{script}");
            sweep_resumes(&sh, t0 + Duration::from_secs(2));
            assert_eq!((chosen(&sh), *sh.dirty.borrow()), (None, dirty + below as u64), "{script}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_panic_over_a_report_ends_the_reports_and_nothing_else() {
        struct Broken;
        impl pr::Procs for Broken {
            fn look(&self, _: u32) -> Option<pr::Proc> {
                panic!("the lookup fell over")
            }
            fn cwd(&self, _: u32) -> Option<String> {
                None
            }
        }
        let (sh, _rx) = shared_with_input(30, 4);
        let token = take_resumes(&sh, 1);
        let mut scan = Some(pr::Scanner::default());
        feed_resumes(&mut scan, &sh, b"hi", &Broken);
        assert!(scan.is_some() && sh.resumes.lock().unwrap().is_some());
        let report = resume_report(5, "YQ==", &token);
        feed_resumes(&mut scan, &sh, &report, &Broken);
        assert!(scan.is_none() && sh.resumes.lock().unwrap().is_none());
        sweep_resumes(&sh, Instant::now());
        assert_eq!(pump(&sh, &report), report);
    }

    #[cfg(unix)]
    #[test]
    fn off_the_bytes_are_the_same() {
        let me = std::process::id();
        for on in [true, false] {
            let (sh, mut rx) = shared_with_input(30, 4);
            let token = if on { take_resumes(&sh, me) } else { "dummy-token-replace-me".into() };
            let mut bytes = b"hi \xff\r\n\x1b]7501;?\x07\x1b]7501;state=working\x07".to_vec();
            bytes.extend(resume_report(me, "YQ==", &token));
            bytes.extend(b"\x1b]7577;?\x07\x1b]7577;pid=1:mac=0\x07there\x1b]7577;pid=");
            assert!(pump(&sh, &bytes) == bytes, "{on}");
            assert_eq!(rx.try_recv().unwrap(), PROBE_REPLY, "{on}");
            assert!(rx.try_recv().is_err(), "{on}");
            assert_eq!(sh.resumes.lock().unwrap().as_ref().map(|t| t.choice().is_some()), on.then_some(true));
        }
    }

    #[test]
    fn an_emulator_panic_never_stops_the_window_s_output() {
        let sh = shared(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, mut drained) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"one "[..], b"boom ", b"two"]));
        pump_output(pty, &window, &sh, tx, |emu: &mut Emu, b: &[u8]| {
            assert!(!b.starts_with(b"boom"), "the emulator fell over");
            emu.feed(b);
        }, None, |_: &Shared| {});
        assert_eq!(window.lock().unwrap().get_ref().as_slice(), b"one boom two");
        assert!(drained.try_recv().is_ok());
        // A fresh emulator, at the old size, with what came after.
        let s = sh.emu.lock().unwrap().screen();
        assert_eq!((s.cols, s.rows, s.lines[0].as_str()), (30, 4, "two"));
    }

    #[test]
    fn what_a_program_copies_is_kept_for_the_viewers() {
        let sh = shared(30, 4);
        let window = Mutex::new(Window::new(Vec::new()));
        let (tx, _drained) = oneshot::channel();
        let pty = Chunks(VecDeque::from([&b"a\x1b]52;c;aG"[..], b"k=\x07"]));
        pump_output(pty, &window, &sh, tx, Emu::feed, None, |_: &Shared| {});
        assert_eq!(&**sh.clip.borrow(), "hi");
        // The window has the sequence as well: the terminal on this machine sets its own clipboard.
        assert_eq!(window.lock().unwrap().get_ref().as_slice(), b"a\x1b]52;c;aGk=\x07");
    }

    #[test]
    fn an_emulator_panic_on_a_tick_is_caught_and_shown() {
        let sh = shared(30, 4);
        // A synchronized update whose end never comes.
        sh.emu.lock().unwrap().feed(b"\x1b[?2026hheld");
        assert!(sh.emu.lock().unwrap().sync_pending());
        let rev = sh.rev.subscribe();
        tick_sync(&sh, |_: &mut Emu| panic!("the emulator fell over"));
        let emu = sh.emu.lock().unwrap();
        assert!(!emu.sync_pending());
        assert_eq!((emu.size(), emu.screen().lines[0].as_str()), ((30, 4), ""));
        assert!(rev.has_changed().unwrap(), "viewers are told");
    }

    #[test]
    fn an_emulator_that_panics_on_a_resize_comes_back_at_the_new_size() {
        let sh = shared(30, 4);
        let done = guarded(&sh, Some((50, 6)), |_: &mut Emu| panic!("the emulator fell over"));
        assert!(done.is_none());
        assert_eq!(sh.emu.lock().unwrap().size(), (50, 6));
        assert_eq!(guarded(&sh, None, |e: &mut Emu| e.size()), Some((50, 6)));
    }
}
