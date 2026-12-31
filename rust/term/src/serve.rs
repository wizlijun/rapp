//! `rapp-term serve`: the resident worker of one device. Each connection carries one request line, then a token
//! line, then the reply: a session list, a watch (a list now and again on every change), a new terminal window, or
//! a whole view (the session protocol of `pty::view`).
//!
//! The sessions are the `pty` ones of `rapp-term run` on this machine, which are reached over unix sockets.
//!
//! Nothing a session shows or is sent, and no new session's command, goes to the events or to stderr.

pub mod commands;
pub mod gate;
pub mod adopt;
pub mod boot;
pub mod approve;
pub mod kept;
pub mod risk;
mod clean;

use crate::by::{Caller, Far};
use crate::config::{self, TermConfig};
use crate::id::{clean_name, TermId};
use crate::key;
use crate::list::TermRow;
use crate::proto::{self, Out, MAX_LINE};
use crate::pty::launch;
use crate::pty::local::{self, Status};
use crate::pty::mask;
use crate::pty::records::{self, Deleted, Index, Start, Tally};
use crate::pty::reply::When;
use crate::pty::saved;
use crate::pty::sweep;
#[cfg(unix)]
use crate::pty::sysdialog;
use crate::shells::{self, Shell};
use crate::unread::Unread;
use crate::wire::{Got, Lines, MAX_IN_LINE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::Notify;
use tokio::task::JoinSet;
use tokio::time::MissedTickBehavior;

/// How long a connection has to send its request line and its token line, together.
const HEAD_WAIT: Duration = Duration::from_secs(30);
/// The backend of `rapp-term run` sessions.
const PTY: &str = "pty";

pub const BAD_TOKEN: &str = "bad token";
pub const BAD_REQUEST: &str = "bad request";
const BAD_ID: &str = "invalid term id";
const NO_TEXT_TERMINAL: &str = "no such text terminal";
/// `whose`: the process runs in no live terminal of this machine (or is not there, or not ours to look at).
pub const NOT_FOUND: &str = "not found";
/// The session's holder is there but did not answer in time: worth trying again, unlike [`NO_TEXT_TERMINAL`].
const TERM_BUSY: &str = "text terminal busy";
/// At most one `{"event":"activity"}` per view this often (the service only needs "used lately").
const ACTIVITY_EVERY: Duration = Duration::from_secs(5);
const OLD_RUN_END: &str = "this window was opened by an older version and cannot be ended";
const OLD_RUN: &str = "this window was opened by an older version and cannot be renamed";
const OLD_RUN_REPLY: &str = "this window was opened by an older version and cannot take a reply";
const INVALID_NAME: &str = "invalid name";
pub const UNKNOWN_APP: &str = "unknown terminal app";
const NOT_STARTED: &str = "the terminal window did not start in 10 s";
const NO_LAUNCHER: &str = "terminal app unavailable: a graphical desktop and installed terminal are required";
const NO_SHELL: &str = "this shell is not found any more";
/// `open_named`: a live terminal has that name.
const NAME_TAKEN: &str = "name taken";
const NO_DIR: &str = "no such directory";
/// `open`'s `from` for 新建: beside the terminal used last, else where the newest saved one was.
const FROM_LAST: &str = "last";
/// How often a new terminal looks for a system dialog on the screen while its window is awaited.
#[cfg(unix)]
const DIALOG_EVERY: Duration = Duration::from_millis(500);
/// What a new terminal is called, who opened it, whether its window may leave the front alone, whether one that comes
/// after its open failed finds nothing to run, and whether a restored one runs the command it pre-types at once.
#[derive(Default)]
struct NewTerm<'a> {
    name: Option<&'a str>,
    by: Option<&'a crate::by::By>,
    background: bool,
    #[cfg_attr(windows, allow(dead_code))]
    never_late: bool,
    #[cfg_attr(windows, allow(dead_code))]
    enter: bool,
    /// A restored one pre-types nothing (`run --bare`): a terminal opened again (kept-restart spec §4, boot-resume spec §9).
    bare: bool,
}

/// What `rapp-term run` is started with on Windows, where no `.command` file is (boot-resume spec §9): `--bare` only with
/// `--restore`, and never beside `--enter`, as `run` takes it.
#[cfg_attr(not(windows), allow(dead_code))]
fn win_run_args(dir: &std::path::Path, ticket: &str, shell: &str, cwd: Option<&std::path::Path>, restore: Option<&str>, new: &NewTerm<'_>) -> Vec<String> {
    let mut a: Vec<String> = vec!["run".into(), "--dir".into(), dir.to_string_lossy().into_owned(), "--ticket".into(), ticket.into()];
    if let Some(n) = new.name {
        a.extend(["--name".into(), n.into()]);
    }
    if let Some(b) = new.by.and_then(|b| serde_json::to_string(b).ok()) {
        a.extend(["--by".into(), b]);
    }
    if let Some(k) = restore {
        a.extend(["--restore".into(), k.into()]);
        if new.bare {
            a.push("--bare".into());
        } else if new.enter {
            a.push("--enter".into());
        }
    }
    if let Some(c) = cwd {
        a.extend(["--cwd".into(), c.to_string_lossy().into_owned()]);
    }
    a.extend(["--".into(), shell.into()]);
    let base = shell.rsplit(['/', '\\']).next().unwrap_or(shell);
    if base.eq_ignore_ascii_case("bash.exe") || base.eq_ignore_ascii_case("sh.exe") {
        a.push("-l".into());
    }
    a
}

/// Picks a shell that carries rApp's prompt hook (`pwsh` / `powershell` / Git `bash` on Windows; default elsewhere).
pub(super) fn preferred_hooked_shell(shells: &[Shell]) -> Option<&Shell> {
    #[cfg(windows)]
    {
        fn base(s: &Shell) -> &str {
            s.path.rsplit(['/', '\\']).next().unwrap_or(&s.path)
        }
        if let Some(s) = shells.iter().find(|s| base(s).eq_ignore_ascii_case("pwsh.exe")) {
            return Some(s);
        }
        if let Some(s) = shells.iter().find(|s| base(s).eq_ignore_ascii_case("powershell.exe")) {
            return Some(s);
        }
        if let Some(s) = shells.iter().find(|s| {
            base(s).eq_ignore_ascii_case("bash.exe") && {
                let l = s.path.to_ascii_lowercase();
                l.contains("\\git\\") || l.contains("/git/")
            }
        }) {
            return Some(s);
        }
    }
    shells.iter().find(|s| s.default)
}

/// An open whose asker closed before its turn; nobody reads it.
const ASKER_GONE: &str = "the asker left before the terminal window was opened";
/// The same for a reply.
const REPLY_ASKER_GONE: &str = "the asker left before the reply was sent";

pub struct ServeOpts {
    /// `term.json`, read afresh for every request.
    pub config: PathBuf,
    /// How often a watch scans for sessions and reads `term.json` again.
    pub poll: Duration,
    /// The directory `rapp-term run` keeps its sockets and token in (`pty/<pid>.sock`, `pty.token`).
    pub pty_dir: PathBuf,
    /// Run instead of `open -a`, for tests: `<program> <app> <file> [<tty to open beside>]`.
    pub launch_with: Option<PathBuf>,
    /// Look up the installed shells with this instead of the machine's own, for tests.
    pub shells_with: Option<Arc<dyn Fn() -> Vec<Shell> + Send + Sync>>,
    /// Look up the terminal apps with this instead of the machine's own, for tests.
    pub launchers_with: Option<Arc<dyn Fn() -> Vec<String> + Send + Sync>>,
    /// How long the terminal apps found are good for: one installed meanwhile shows after it.
    pub recheck: Duration,
    /// Look for system dialogs with this instead of on the machine's screen, for tests.
    pub dialogs_with: Option<Arc<dyn Fn() -> Vec<crate::pty::sysdialog::Dialog> + Send + Sync>>,
    /// Read the boot time with this instead of the machine's own, for tests.
    pub boot_with: Option<fn() -> Option<u64>>,
    /// How long a new terminal's shell has to come to its first prompt, where the command it was opened for is typed.
    pub prompt_wait: Duration,
    /// The data root, for the trust and audit records (exec-permission spec §4.3, §4.9): by default the one whose `local/`
    /// `config` is in; none when it is not in one (a test's), and then nothing is open and nothing is written.
    pub data_root: Option<PathBuf>,
    /// Whether the gates are on (exec-permission spec §4.4–§4.6). Always, but for tests of other things.
    pub gates: bool,
    /// How long a terminal handed to the Host and opened again waits for the Host to be marked before what it ran goes to a
    /// person (adopt-term spec §2.4): 5 minutes; `RAPP_TERM_HOST_WAIT_MS` for tests.
    pub host_wait: Duration,
    /// The boot time to go by instead of the machine's own (boot-resume spec §10): `RAPP_TERM_BOOT_AT`, for tests only.
    pub boot_at: Option<u64>,
}

impl ServeOpts {
    pub fn new(config: PathBuf) -> ServeOpts {
        let data_root = config
            .parent()
            .filter(|l| l.file_name().is_some_and(|n| n == "local"))
            .and_then(std::path::Path::parent)
            .map(std::path::Path::to_path_buf);
        let pty_dir = config.parent().unwrap_or(&config).join("term");
        ServeOpts {
            config,
            poll: Duration::from_secs(2),
            pty_dir,
            launch_with: None,
            shells_with: None,
            launchers_with: None,
            // Linux rechecks the desktop on demand.
            recheck: if cfg!(target_os = "linux") { Duration::ZERO } else { Duration::from_secs(30) },
            dialogs_with: None,
            boot_with: None,
            prompt_wait: Duration::from_secs(20),
            data_root,
            gates: true,
            boot_at: std::env::var("RAPP_TERM_BOOT_AT").ok().and_then(|s| s.parse().ok()),
            host_wait: std::env::var("RAPP_TERM_HOST_WAIT_MS").ok().and_then(|m| m.parse().ok()).map_or(Duration::from_secs(300), Duration::from_millis),
        }
    }
}

#[derive(Deserialize, Debug)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Req {
    List,
    Watch,
    View { term: String, sid: Option<u64> },
    Open {
        shell: Option<String>,
        app: String,
        /// A session to open beside: its directory, its shell and its window are the new one's.
        #[serde(default)]
        from: Option<String>,
    },
    End { term: String },
    /// Put `term`'s window back by hand on this host (SF-261211-03): top left of its screen, the standard size.
    Reset { term: String },
    /// Send text and keys to `term` with no view; with `seq`, only while its status is that one; with `when` (for
    /// this machine's own service, which never forwards it from a peer), only while that holds.
    Reply {
        term: String,
        #[serde(default)]
        seq: Option<u64>,
        #[serde(default)]
        text: Option<String>,
        #[serde(default)]
        enter: bool,
        #[serde(default)]
        keys: Vec<String>,
        #[serde(default)]
        when: Option<When>,
        /// The device of the person who answers, for the audit record.
        #[serde(default)]
        by: Option<String>,
    },
    Rename { term: String, name: String },
    /// Restore these saved terminals (all there are when none is named), one tab beside the other, in `app`.
    Restore {
        #[serde(default)]
        keys: Vec<String>,
        #[serde(default)]
        app: Option<String>,
    },
    /// Never offer these saved terminals again (all that are offered, when none is named).
    Forget {
        #[serde(default)]
        keys: Vec<String>,
    },
    /// Delete these records for good, snapshots and timelines. For this machine's own CLI, like `Saved`.
    Delete { keys: Vec<String> },
    /// The saved terminals with their directory and command, for this machine's own CLI: the service never
    /// forwards it from a peer.
    Saved,
    /// The live terminals called exactly `name`, and whether some holder did not answer. For this machine's own
    /// service, like `Saved`.
    Named { name: String },
    /// Open a terminal called `name` in `cwd`, unless there is one of that name. For this machine's own service.
    OpenNamed { name: String, cwd: String },
    /// Bring this machine's terminal `term` to the front in its Terminal window.
    Front { term: String },
    /// The terminal that process `pid` runs in: the nearest of its ancestors that is a terminal's holder, `busy` when that one
    /// does not answer ([`Worker::run_in`]). For this machine's own service, like `Saved`: it tells who ran a command that
    /// came in by its local socket.
    Whose { pid: u32 },
    /// The terminal the Host component looks after, by id; none: no terminal is. Every row of it then has
    /// `host_agent`. For this machine's own service, like `Saved`; kept in memory only.
    MarkHost {
        #[serde(default)]
        term: Option<String>,
    },
    /// The list of the terminals brought back since the machine started, and what came of each (boot-resume spec §7.2). For this
    /// machine's own service, like `Saved`.
    Boot,
    /// The Host was woken with the list of the machine started at `boot`: it is not told again.
    BootTold { boot: u64 },
    // The rest is what the `rapp term` commands ask ([`commands`]), for this machine's own service. `here` is this
    // device's id, `caller` the terminal the command was run in, `far` what its device says of it when that is another one,
    // `term` an id or a name.
    Told,
    /// With `caller_pid`, for the caller of a command to another device: when `term` is no terminal here any more, the one
    /// that process runs in ([`Worker::find_caller`]).
    Find {
        term: String,
        #[serde(default)]
        caller_pid: Option<u32>,
    },
    OpenCmd {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        /// The process that ran the command, as the service's IPC has it: when `caller` is no terminal here any more, the one
        /// that process runs in is ([`Worker::by_process`]).
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        #[serde(default)]
        name: Option<String>,
        cwd: String,
        #[serde(default)]
        argv: Vec<String>,
        /// How long to wait for a person when the command must be let through (exec-permission spec §4.6).
        #[serde(default)]
        hold: Option<u64>,
        /// The program's conversation is not given an id of ours ([`pin`](crate::pty::resume::pin)).
        #[serde(default)]
        no_pin: bool,
        /// Why it is opened, for the card (`--note`).
        #[serde(default)]
        note: Option<String>,
        /// It is opened to stay ([`kept`]).
        #[serde(default)]
        keep: bool,
    },
    /// Mark the terminal as one that stays ([`kept`]), or with `off` as one that does not.
    KeepCmd {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        term: String,
        #[serde(default)]
        off: bool,
    },
    Say {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        /// The process that ran the command, as the service's IPC has it: when `caller` is no terminal here any more, the one
        /// that process runs in is ([`Worker::by_process`]).
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        term: String,
        #[serde(flatten)]
        text: commands::Text,
    },
    /// May the command run in `caller` use `key` for `text`: a card on that terminal for a person, or at once for the
    /// Host what is let through ([`commands::AskReq`]). `here`: as for `say`; when not given, as last heard.
    Ask {
        #[serde(default)]
        here: Option<String>,
        #[serde(default)]
        caller: Option<Caller>,
        #[serde(default)]
        far: Option<Far>,
        #[serde(flatten)]
        ask: commands::AskReq,
    },
    Read {
        term: String,
        #[serde(default)]
        lines: u32,
    },
    /// What is written like a path on the screen, and the foreground program's directory; for the local service. With
    /// `lines`, that many rows of history before the screen are looked at too (at most `wire::MAX_HISTORY`); with `name`,
    /// only the paths of that last name are given (SF-261213-35).
    Paths {
        term: String,
        #[serde(default)]
        lines: u32,
        #[serde(default)]
        name: Option<String>,
    },
    EndOwn {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        /// The process that ran the command, as the service's IPC has it: when `caller` is no terminal here any more, the one
        /// that process runs in is ([`Worker::by_process`]).
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        term: String,
        /// Only whether the caller may end it (lesson-used spec §1): nothing is ended.
        #[serde(default)]
        check: bool,
    },
    /// Put the terminal away, to be taken up again (`resume_cmd`); with `force` also while its program works or asks.
    ParkCmd {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        /// The process that ran the command, as the service's IPC has it: when `caller` is no terminal here any more, the one
        /// that process runs in is ([`Worker::by_process`]).
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        term: String,
        #[serde(default)]
        force: bool,
    },
    /// Mark the terminal `term` 外部风险, or with `off` take the mark off (external-risk card spec §3.2). Marking is done at once,
    /// for anyone. Taking it off: never for the marked terminal itself (or one marked too), at once for `person` (the service
    /// made sure a person asked: the app, a paired client), else once a person allows it on a card on that terminal, waited
    /// for up to `hold` seconds ([`commands::RiskReq`]).
    Risk(commands::RiskReq),
    /// Hand the terminal `term` to this device's Host, or with `off` take it back (adopt-term spec §2.3): at once for a person
    /// (`person`, or a process in no terminal), else once a person allows it on a card ([`commands::AdoptReq`]).
    Adopt(commands::AdoptReq),
    /// The terminals handed to the Host, alive or not (`rapp host status`).
    Adopted,
    /// Close the empty terminals, and take the cut-off ones out of the restore list; with `dry` only say which (term-clean spec).
    Clean(clean::CleanReq),
    /// Undo what a clean did to these keys (term-clean spec §6).
    CleanUndo(clean::UndoReq),
    /// The terminals marked 外部风险, for the service to know whether there are any.
    Risks,
    /// The terminal `term` (the Host's, sent words from a terminal marked 外部风险) is in an external round until it rests
    /// again (§6): nothing it does is let through by `trust.json` meanwhile. A `say` with `external` begins one as well.
    ExternalRound { term: String },
    /// Take a terminal that is not alive up again; with `run` the command it pre-types is run at once.
    ResumeCmd {
        here: String,
        #[serde(default)]
        caller: Option<Caller>,
        /// The process that ran the command, as the service's IPC has it: when `caller` is no terminal here any more, the one
        /// that process runs in is ([`Worker::by_process`]).
        #[serde(default)]
        caller_pid: Option<u32>,
        #[serde(default)]
        far: Option<Far>,
        term: String,
        #[serde(default)]
        run: bool,
    },
    /// The terminals that are not alive, without their timelines.
    Hist,
    /// The record of one, alive or not, with a page of its timeline from the byte `from` on.
    Show {
        term: String,
        #[serde(default)]
        from: u64,
    },
    /// The terminals that are not alive, as another device may see them: those put away (`parked`) or the others, a page from
    /// the `from`th on.
    Ended {
        #[serde(default)]
        parked: bool,
        #[serde(default)]
        from: u64,
    },
    /// The record of one, as another device may see it, with a page of its timeline from the byte `from` on.
    Record {
        term: String,
        #[serde(default)]
        from: u64,
        /// The page holds about the last this many bytes instead (chat: the latest turns); `from` is not looked at then.
        #[serde(default)]
        tail: Option<u64>,
    },
    /// A person puts the terminal away, whoever opened it; with `force` also while its program works or asks.
    Park {
        term: String,
        #[serde(default)]
        force: bool,
    },
    /// A person takes a terminal that is not alive up again, named by its key or its id, in a window of `app` when that is one
    /// this machine has.
    Resume {
        term: String,
        #[serde(default)]
        app: Option<String>,
    },
}

/// The session list: this machine's sessions, and what it offers.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct TermList {
    pub terms: Vec<TermRow>,
    pub hosts: Vec<HostRow>,
}

/// One host of a `TermList`: this machine (`host` null).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct HostRow {
    pub host: Option<String>,
    /// The terminal programs this host offers to start a session with, the one to use first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub launchers: Vec<String>,
    /// Whether a person put `launchers` in order (`set_term_apps`); none from a version that cannot keep an order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordered: Option<bool>,
    /// The shells installed here, the user's own first, looked up on every list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shells: Vec<Shell>,
    /// The terminals that can be restored here, oldest start first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved: Vec<SavedRow>,
    /// How many terminals that are not alive have their records here; none where none are kept (Windows) and from a version that
    /// keeps none. With them it answers `ended` and `record`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<Tally>,
    /// The kept terminals that are not opened again any more after being taken away too often (kept-restart spec §5).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stopped: Vec<kept::StoppedRow>,
    /// This host takes `adopt` (adopt-term spec §2.2.4): the apps offer to hand its terminals to its Host only then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub adopt: bool,
    /// This host takes `clean` (term-clean spec §7.1): the apps offer 「清理」 only then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub clean: bool,
}

/// A terminal that can be restored, as a list shows it: never its directory, environments or command.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedRow {
    pub key: String,
    pub name: String,
    /// The program it last ran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prog: Option<String>,
    /// When it was saved last (Unix seconds).
    pub saved: u64,
    /// Whether it was saved before this machine last started.
    pub boot: bool,
    /// Whether a program in it reported a command that takes its session up again; never the command.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resume: bool,
}

/// What every connection shares.
pub struct Worker {
    opts: ServeOpts,
    token: String,
    /// The unread state of this machine's sessions.
    unread: Arc<Mutex<Unread>>,
    events: UnboundedSender<Value>,
    /// The terminal apps as last found (`ServeOpts::recheck`).
    launchers: Arc<Mutex<Launchers>>,
    /// One window opening at a time (an `open`, or one terminal of a `restore`).
    opening: tokio::sync::Mutex<()>,
    /// The system dialogs the last failed open met.
    #[cfg(unix)]
    blamed: Mutex<sysdialog::Blamed>,
    /// How long the steps of the last new terminal took (SF-261213-33): the `took` of its `open` answer.
    took: Mutex<Option<Value>>,
    /// Bumped when a rename is done, so every watch hears it and a watch does not wait out its `poll` to show the new name.
    rescan: tokio::sync::watch::Sender<u64>,
    /// The holder pid of each session id seen in a scan, kept while its socket file is there: a session missing
    /// from a later scan is gone only when its holder is.
    seen: Seen,
    /// The records of the terminals that are not alive.
    records: Arc<Mutex<Index>>,
    /// The terminals being restored, by key: none while that is under way; after a start that failed, until when its window
    /// may come all the same.
    restoring: Arc<Mutex<HashMap<String, Option<Instant>>>>,
    /// True while an ended-tab sweep runs: one at a time.
    sweeping: Arc<AtomicBool>,
    /// The Host Agent terminal (`MarkHost`).
    host: Host,
    /// The terminals opened to stay ([`kept`]).
    kept: kept::Kept,
    /// What came of opening them again (kept-restart spec).
    restart: Arc<kept::Book>,
    /// Those being opened again, and those to try again later.
    tries: Mutex<commands::RestartTries>,
    /// The terminals marked 外部风险 ([`risk`]).
    risk: risk::Risks,
    /// The terminals handed to the Host ([`adopt`]).
    adopted: adopt::Adopted,
    /// When an `adopt.json` that could not be read was put aside, since serve started (adopt-term spec §2.1.1 C1).
    adopt_bad: Mutex<Option<u64>>,
    /// The terminals in an external round ([`risk`]).
    rounds: risk::Rounds,
    /// This device's id, as the last `rapp term` command said (`here`); none since serve started until one did.
    here: Mutex<Option<String>>,
    /// The gates' cards and notes (exec-permission spec §4.4–§4.8).
    pub(crate) gate: Arc<gate::Gate>,
    /// The list of this start of the machine ([`boot`]), once the first look made or read it.
    boot: Mutex<Option<boot::Batch>>,
    /// The questions the rules of `approve.json` answered (approve-tier spec §3.7).
    approved: approve::Answered,
}

/// The id of the Host Agent terminal, when there is one.
type Host = Arc<Mutex<Option<String>>>;

/// Puts `host_agent` on the rows of the Host Agent terminal.
fn mark_host(rows: &mut [TermRow], host: &Mutex<Option<String>>) {
    let host = lock(host);
    for r in rows {
        r.host_agent = host.as_deref() == Some(r.id.as_str());
    }
}

/// Puts `adopted` on the rows of the terminals handed to the Host.
fn mark_adopted(rows: &mut [TermRow], adopted: &adopt::Adopted) {
    let adopted = lock(adopted);
    for r in rows {
        r.adopted = adopted.contains_key(&r.id);
    }
}

/// Puts `keep` on the rows of the terminals opened to stay.
fn mark_kept(rows: &mut [TermRow], kept: &Mutex<std::collections::BTreeSet<String>>) {
    let kept = lock(kept);
    for r in rows {
        r.keep = kept.contains(&r.id);
    }
}

/// Puts `restarted` on the rows of the kept terminals that were opened again (kept-restart spec §7). `statuses` are those `rows`
/// were made of.
fn mark_restarted(rows: &mut [TermRow], statuses: &[Status], book: &kept::Book) {
    for r in rows {
        let pid = statuses.iter().find(|s| pty_id(s) == r.id).map(|s| s.pid);
        r.restarted = pid.and_then(|p| book.restarted(&r.id, p)).unwrap_or(0);
        r.restart_ran = pid.filter(|_| r.restarted > 0).and_then(|p| book.ran(&r.id, p));
    }
}

/// Puts `risk` on the rows of the terminals marked 外部风险, and `external_round` on those in an external round.
fn mark_risk(rows: &mut [TermRow], risks: &Mutex<std::collections::BTreeSet<String>>, rounds: &Mutex<HashMap<String, risk::Round>>) {
    let risks = lock(risks);
    for r in rows {
        r.risk = risks.contains(&r.id);
        r.external_round = risk::in_round(rounds, &r.id);
    }
}

/// The JetKVM build keeps no context record (rapp-edge design §3.1): no row is in a project.
#[cfg(not(feature = "full"))]
fn mark_projects(_rows: &mut [TermRow], _statuses: &[Status], _root: Option<&std::path::Path>) {}

/// Each row's [`TermRow::projects`] (SF-261217-04): read from this device's context record under `root`
/// (`local/ctx.json`, as `rapp ctx here` writes it) against the directory its program works in. Nothing without a root,
/// a record or a directory. `statuses` are those `rows` were made of.
#[cfg(feature = "full")]
fn mark_projects(rows: &mut [TermRow], statuses: &[Status], root: Option<&std::path::Path>) {
    let Some(root) = root else { return };
    let table = rapp_ctx::local::load_local(root);
    if table.is_empty() {
        return;
    }
    let mut dirs = Vec::new();
    for (id, here) in table {
        let dir = PathBuf::from(&here.dir);
        // The record may name a link (`/tmp` for `/private/tmp`), or the program's directory may: both ways count.
        if let Ok(real) = std::fs::canonicalize(&dir) {
            if real != dir {
                dirs.push((id.clone(), real));
            }
        }
        dirs.push((id, dir));
    }
    let cwds: HashMap<String, &str> = statuses.iter().filter_map(|s| Some((pty_id(s), s.cwd.as_deref()?))).collect();
    for r in rows {
        r.projects = cwds.get(&r.id).map(|c| projects_at(std::path::Path::new(c), &dirs)).unwrap_or_default();
    }
}

/// Of `dirs` (project id, directory; an id may come more than once), the ids whose directory is `cwd` or holds it: those
/// of the deepest such directory only, each once, in `dirs` order. Relative paths count for nothing.
#[cfg_attr(not(feature = "full"), allow(dead_code))]
fn projects_at(cwd: &std::path::Path, dirs: &[(String, PathBuf)]) -> Vec<String> {
    if !cwd.is_absolute() {
        return Vec::new();
    }
    let (mut depth, mut out) = (0, Vec::<String>::new());
    for (id, dir) in dirs {
        if !dir.is_absolute() || !cwd.starts_with(dir) {
            continue;
        }
        let d = dir.components().count();
        if d > depth {
            (depth, out) = (d, Vec::new());
        }
        if d == depth && !out.contains(id) {
            out.push(id.clone());
        }
    }
    out
}

#[derive(Default)]
struct Launchers {
    /// When they were looked up, and what was there.
    found: Option<(Instant, Vec<String>)>,
    /// A lookup runs in the background: one at a time.
    looking: bool,
}

/// Session id (its key, or its name) to holder pid.
type Seen = Arc<Mutex<std::collections::HashMap<String, u32>>>;

/// Accept connections on `listener` until `stop` completes; then end every connection and return.
pub async fn serve(
    listener: TcpListener,
    token: String,
    opts: ServeOpts,
    events: UnboundedSender<Value>,
    stop: impl Future<Output = ()>,
) {
    let w = Arc::new(Worker::new(token, opts, events));
    // Cards that nobody waits on still go void, expire, and end what they opened.
    let sweeper = {
        let w = w.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_secs(1)).await;
                // And until every window sent a card was sent none; and while there are rules of `approve.json` to answer by.
                let rules = w.approve_rules();
                if w.gate.any_waiting() || w.gate.any_lit() || !rules.is_empty() {
                    let (live, partial) = w.pty_scan().await;
                    w.sweep_cards(&live, partial).await;
                    if !rules.is_empty() {
                        w.approve_round(&live, partial, rules).await;
                    }
                }
            }
        })
    };
    // Kept terminals that were taken away come back (kept-restart spec §2), and those the machine took away when it went down
    // (boot-resume spec); on Windows too (§9).
    let restarter = {
        let w = w.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(commands::RESTART_EVERY).await;
                w.restart_round().await;
            }
        })
    };
    let mut conns = JoinSet::new();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            a = listener.accept() => match a {
                Ok((s, _)) => {
                    let w = w.clone();
                    conns.spawn(async move { w.conn(s).await });
                }
                // Out of descriptors and the like: wait a little rather than spin.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
            Some(_) = conns.join_next(), if !conns.is_empty() => {}
        }
    }
    conns.shutdown().await;
    sweeper.abort();
    restarter.abort();
}

impl Worker {
    pub fn new(token: String, opts: ServeOpts, events: UnboundedSender<Value>) -> Worker {
        let opts_root = opts.data_root.clone();
        let kept = Arc::new(Mutex::new(kept::load(&opts.pty_dir)));
        let restart = Arc::new(kept::Book::load(&opts.pty_dir));
        let risks = Arc::new(Mutex::new(risk::load(&opts.pty_dir)));
        let (adopted, adopt_bad) = adopt::load(&opts.pty_dir);
        if adopt_bad.is_some() {
            eprintln!("{{\"ev\":\"adopt_bad\",\"file\":\"adopt.json.bad\"}}");
        }
        // Looked up before the first list, so none waits for it; with no `recheck` every list looks for itself.
        let found = (!opts.recheck.is_zero()).then(|| {
            let found = opts.launchers_with.as_ref().map_or_else(|| launch::launchers(&[]), |f| f());
            (Instant::now(), found)
        });
        let launchers = Arc::new(Mutex::new(Launchers { found, looking: false }));
        let w = Worker {
            opts,
            token,
            unread: Arc::new(Mutex::new(Unread::new(unix_now()))),
            events,
            launchers,
            opening: Default::default(),
            #[cfg(unix)]
            blamed: Default::default(),
            took: Default::default(),
            rescan: tokio::sync::watch::channel(0).0,
            seen: Default::default(),
            records: Default::default(),
            restoring: Default::default(),
            sweeping: Default::default(),
            host: Default::default(),
            kept,
            restart,
            tries: Default::default(),
            risk: risks,
            adopted: Arc::new(Mutex::new(adopted)),
            adopt_bad: Mutex::new(adopt_bad),
            rounds: Default::default(),
            here: Default::default(),
            gate: Arc::new(gate::Gate::new(opts_root)),
            boot: Default::default(),
            approved: Default::default(),
        };
        // Tabs whose holder ended while no worker ran.
        if w.sweeps() {
            if let Ok(h) = tokio::runtime::Handle::try_current() {
                let (dir, running) = (w.opts.pty_dir.clone(), w.sweeping.clone());
                h.spawn_blocking(move || sweep::sweep_once(&dir, &running, sweep::close_tabs));
            }
        }
        w
    }

    /// Whether `s` is the Host Agent terminal.
    fn is_host(&self, s: &Status) -> bool {
        lock(&self.host).as_deref() == Some(pty_id(s).as_str())
    }

    /// Notes this device's id, from a request of this machine's own service; an empty one (a request that is no
    /// answer) keeps what was heard.
    fn heard_here(&self, here: &str) {
        if here.is_empty() {
            return;
        }
        let mut h = lock(&self.here);
        if h.as_deref() != Some(here) {
            *h = Some(here.into());
        }
    }

    /// The live `run` sessions of this machine; none when the token cannot be had.
    async fn pty_statuses(&self) -> Vec<Status> {
        scan_pty(&self.opts.pty_dir, &self.seen).await.0
    }

    /// The statuses, and whether some holder did not answer in time (then one missing from them may still be there).
    pub(crate) async fn pty_scan(&self) -> (Vec<Status>, bool) {
        scan_pty(&self.opts.pty_dir, &self.seen).await
    }

    /// The live session whose id ends in `name`; when there is none, [`NO_TEXT_TERMINAL`] only if its holder is
    /// gone for sure, else [`TERM_BUSY`] (a holder too slow to answer, a token that could not be read just now).
    async fn find_pty(&self, name: &str) -> Result<Status, &'static str> {
        let dir = &self.opts.pty_dir;
        let (statuses, busy) = scan_pty(dir, &self.seen).await;
        if let Some(st) = statuses.iter().find(|s| is_session(s, name)) {
            return Ok(st.clone());
        }
        let known = lock(&self.seen).get(name).copied();
        let alive = match known {
            // Its socket is still there (a scan removes a dead one), no other session answered from it, and its
            // process lives.
            Some(pid) => {
                local::endpoint_path(dir, pid).is_ok_and(|p| p.exists())
                    && !statuses.iter().any(|s| s.pid == pid)
                    && saved::pid_alive(pid)
            }
            // Never seen by this worker: it may be the socket that did not answer.
            None => busy,
        };
        if alive {
            Err(TERM_BUSY)
        } else {
            lock(&self.seen).remove(name);
            Err(NO_TEXT_TERMINAL)
        }
    }

    async fn conn(&self, s: TcpStream) {
        let _ = s.set_nodelay(true);
        let (r, mut w) = s.into_split();
        let mut r = BufReader::new(r);
        let head = tokio::time::timeout(HEAD_WAIT, async {
            let req = read_line(&mut r).await?;
            let token = read_line(&mut r).await?;
            Some((req, token))
        })
        .await;
        // Silence, a closed connection or a line that is not whole: nothing to answer.
        let Ok(Some((req, token))) = head else { return };
        if !token.as_deref().is_some_and(|t| same(t, self.token.as_bytes())) {
            let _ = reply(&mut w, &json!({ "error": BAD_TOKEN })).await;
            return;
        }
        let Some(req) = req.and_then(|l| serde_json::from_slice::<Req>(&l).ok()) else {
            let _ = reply(&mut w, &json!({ "error": BAD_REQUEST })).await;
            return;
        };
        let cfg = self.config();
        let _ = match req {
            Req::View { term, sid } => match cfg {
                Ok(_) => self.view(&term, sid, r, &mut w).await,
                Err(e) => put(&mut w, &Out::Error { error: e.into() }).await,
            },
            Req::Watch => match cfg {
                Ok(_) => self.watch(r, &mut w).await,
                Err(e) => reply(&mut w, &json!({ "error": e })).await,
            },
            Req::List => {
                let v = match cfg {
                    Ok(_) => serde_json::to_value(fit(self.list().await)).expect("a list always serializes"),
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Rename { term, name } => {
                let v = match cfg {
                    Ok(_) => match self.rename(&term, &name).await {
                        Ok(()) => json!({ "ok": true }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Reply { term, seq, text, enter, keys, when, by } => {
                let what = json!({ "seq": seq, "text": text, "enter": enter, "keys": keys, "when": when });
                let v = match cfg {
                    // A person lets the question through beyond once (approve-tier spec §3.6): nothing of the keys reaches the terminal.
                    Ok(_) if approve::is_tier_key(&keys) => self.allow_tier(&term, seq, &keys, by).await,
                    // A card of rapp: a person answers it, and nothing reaches the terminal.
                    Ok(_) if self.gate.waiting(&term).is_some() || gate::is_card_key(&keys) => {
                        self.answer_card(&term, seq, &keys, text.as_deref(), by).await
                    }
                    Ok(_) => match self.reply(&term, &what, when, closed(&mut r)).await {
                        Ok(st) => {
                            if commands::answers_permission(&st, seq) {
                                self.audit_person_answer(&st, by, &keys);
                            }
                            json!({ "ok": true })
                        }
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::End { term } => {
                let v = match cfg {
                    Ok(_) => match self.end(&term).await {
                        Ok(()) => json!({ "ok": true }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                let sent = reply(&mut w, &v).await;
                if v.get("ok").is_some() {
                    self.sweep_later();
                }
                sent
            }
            Req::Open { shell, app, from } => {
                let v = match self.open(shell.as_deref(), &app, from.as_deref(), closed(&mut r)).await {
                    Ok(st) => {
                        let mut v = opened(&app, &st);
                        if let Some(t) = lock(&self.took).take() {
                            v["took"] = t;
                        }
                        v
                    }
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Restore { keys, app } => {
                let v = match cfg {
                    Ok(_) => {
                        let (ids, latest, e) = self.restore(&keys, app.as_deref(), closed(&mut r)).await;
                        let mut v = match e {
                            None => json!({ "ok": true, "ids": ids }),
                            Some(e) => json!({ "error": e, "ids": ids }),
                        };
                        if !latest.is_empty() {
                            v["latest"] = json!(latest);
                        }
                        v
                    }
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Forget { keys } => {
                let v = match cfg {
                    Ok(_) => match self.forget(keys).await {
                        Ok(n) => json!({ "ok": true, "forgot": n }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Delete { keys } => {
                let v = match cfg {
                    Ok(_) => match self.delete(&keys).await {
                        Ok(d) => json!({ "ok": true, "deleted": d.n, "left": d.left }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Front { term } => {
                let v = match cfg {
                    Ok(_) => match self.front(&term).await {
                        Ok(()) => json!({ "ok": true }),
                        Err(e) => json!({ "error": e.as_str() }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Reset { term } => {
                let v = match cfg {
                    Ok(_) => match self.reset(&term).await {
                        Ok(()) => json!({ "ok": true }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Risk(req) => {
                if let Some(h) = req.here.as_deref() {
                    self.heard_here(h);
                }
                let v = match cfg {
                    Ok(_) => self.risk_cmd(&req, closed(&mut r)).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Adopt(req) => {
                let v = match cfg {
                    Ok(_) => self.adopt_cmd(&req, closed(&mut r)).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Adopted => {
                let v = match cfg {
                    Ok(_) => self.adopted_list().await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Risks => {
                let v = match cfg {
                    Ok(_) => json!({ "ok": true, "terms": lock(&self.risk).iter().collect::<Vec<_>>() }),
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::ExternalRound { term } => {
                let v = match cfg {
                    Ok(_) => self.external_round(&term).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Whose { pid } => {
                let v = match cfg {
                    Ok(_) => self.whose(pid).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Saved => {
                let v = match cfg {
                    Ok(_) => json!({ "ok": true, "saved": self.saved_local().await }),
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Clean(req) => {
                let v = match cfg {
                    Ok(_) => self.clean(req).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::CleanUndo(req) => {
                let v = match cfg {
                    Ok(_) => self.clean_undo(req).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::MarkHost { term } => {
                // Known after a restart too: which terminals were the Host's, and which its crew (boot-resume spec §3.3).
                if let Some(t) = &term {
                    boot::note_host(&self.opts.pty_dir, t, unix_now());
                }
                let changed = std::mem::replace(&mut *lock(&self.host), term.clone()) != term;
                if changed {
                    // Every watch hears it now, not at its next `poll`.
                    self.rescan.send_modify(|g| *g += 1);
                }
                reply(&mut w, &json!({ "ok": true })).await
            }
            Req::Named { name } => {
                let v = match cfg {
                    Ok(_) => self.named(&name).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::OpenNamed { name, cwd } => {
                let v = match cfg {
                    Ok(_) => match self.open_named(&name, &cwd, closed(&mut r)).await {
                        Ok(id) => json!({ "id": id }),
                        Err(e) => json!({ "error": e }),
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Boot => {
                let v = match cfg {
                    Ok(_) => self.boot_reply().await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::BootTold { boot } => {
                let v = match cfg {
                    Ok(_) => self.boot_told(boot),
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Told => {
                let v = match cfg {
                    Ok(_) => self.told().await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Find { term, caller_pid } => {
                let v = match cfg {
                    Ok(_) => self.find_caller(&term, caller_pid).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::OpenCmd { here, caller, caller_pid, far, name, cwd, argv, hold, no_pin, note, keep } => {
                self.heard_here(&here);
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => {
                            let who = commands::Asker::new(&here, c.caller.as_ref(), far.as_ref());
                            let how = commands::How { hold, no_pin, keep };
                            c.told(self.open_cmd(who, name.as_deref(), &cwd, &argv, how, note.as_deref(), closed(&mut r)).await)
                        }
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::KeepCmd { here, caller, caller_pid, far, term, off } => {
                self.heard_here(&here);
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => {
                            let who = commands::Asker::new(&here, c.caller.as_ref(), far.as_ref());
                            c.told(self.keep_cmd(who, &term, off).await)
                        }
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Say { here, caller, caller_pid, far, term, text } => {
                self.heard_here(&here);
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => {
                            let who = commands::Asker::new(&here, c.caller.as_ref(), far.as_ref());
                            c.told(self.say(who, &here, &term, &text, closed(&mut r)).await)
                        }
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Ask { here, caller, far, ask } => {
                let here = match here.filter(|h| !h.is_empty()) {
                    Some(h) => {
                        self.heard_here(&h);
                        h
                    }
                    // Only this machine's own service asks: a caller with no `far` is one of this device's.
                    None => lock(&self.here).clone().or_else(|| caller.as_ref().filter(|_| far.is_none()).map(|c| c.dev.clone())).unwrap_or_default(),
                };
                let who = commands::Asker::new(&here, caller.as_ref(), far.as_ref());
                let v = match cfg {
                    Ok(_) => self.ask(who, &ask, closed(&mut r)).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Read { term, lines } => {
                let v = match cfg {
                    Ok(_) => self.read(&term, lines).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Paths { term, lines, name } => {
                let v = match cfg {
                    Ok(_) => self.paths(&term, lines, name.as_deref()).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::EndOwn { here, caller, caller_pid, far, term, check } => {
                self.heard_here(&here);
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => c.told(self.end_own(commands::Asker::new(&here, c.caller.as_ref(), far.as_ref()), &term, check).await),
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::ParkCmd { here, caller, caller_pid, far, term, force } => {
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => c.told(self.park_cmd(commands::Asker::new(&here, c.caller.as_ref(), far.as_ref()), &term, force).await),
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::ResumeCmd { here, caller, caller_pid, far, term, run } => {
                let v = match cfg {
                    Ok(_) => match self.by_process(&here, caller, far.as_ref(), caller_pid).await {
                        Ok(c) => c.told(self.resume_cmd(commands::Asker::new(&here, c.caller.as_ref(), far.as_ref()), &term, run).await),
                        Err(v) => v,
                    },
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Hist => {
                let line = match cfg {
                    Ok(_) => self.hist().await,
                    Err(e) => json!({ "error": e }).to_string(),
                };
                reply_line(&mut w, line).await
            }
            Req::Show { term, from } => {
                let line = match cfg {
                    Ok(_) => self.show(&term, from).await,
                    Err(e) => json!({ "error": e }).to_string(),
                };
                reply_line(&mut w, line).await
            }
            Req::Ended { parked, from } => {
                let v = match cfg {
                    Ok(_) => self.ended_rows(parked, from).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Record { term, from, tail } => {
                let v = match cfg {
                    Ok(_) => self.record_for_peer(&term, from, tail).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Park { term, force } => {
                let v = match cfg {
                    Ok(_) => self.park(&term, force).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
            Req::Resume { term, app } => {
                let v = match cfg {
                    Ok(_) => self.resume(&term, app.as_deref()).await,
                    Err(e) => json!({ "error": e }),
                };
                reply(&mut w, &v).await
            }
        };
        let _ = w.shutdown().await;
    }

    /// `term.json` as it is now, or the fixed words for why it cannot be used.
    fn config(&self) -> Result<TermConfig, &'static str> {
        config::load(&self.opts.config).map_err(|_| config::INVALID).and_then(|c| match c.allow {
            true => Ok(c),
            false => Err(config::OFF),
        })
    }

    /// This machine's sessions and what it offers.
    pub async fn list(&self) -> TermList {
        let (statuses, partial) = self.pty_scan().await;
        self.sweep_cards(&statuses, partial).await;
        let mut terms = pty_rows(&self.unread, &statuses, unix_now());
        mark_host(&mut terms, &self.host);
        mark_kept(&mut terms, &self.kept);
        mark_adopted(&mut terms, &self.adopted);
        mark_restarted(&mut terms, &statuses, &self.restart);
        risk::look(&self.rounds, &statuses, !partial, pty_id);
        mark_risk(&mut terms, &self.risk, &self.rounds);
        mark_projects(&mut terms, &statuses, self.opts.data_root.as_deref());
        self.gate.apply(&mut terms);
        if self.opts.gates {
            approve::mark_tiers(&mut terms, &statuses, &self.gate);
        }
        TermList { terms, hosts: self.hosts(&statuses).await }
    }

    /// This machine as a host, with the shells it has now, the terminals that can be restored (not those of `live` or of any other
    /// holder still there) and how many records there are.
    async fn hosts(&self, live: &[Status]) -> Vec<HostRow> {
        let boot = self.boot_time();
        let listed = self.with_records(live, |r, dir, live, boot| r.listed(dir, live, boot, unix_now())).await;
        let (saved, records) = match listed {
            Ok((saved, tally)) => (saved, records::HISTORY.then_some(tally)),
            Err(_) => (Vec::new(), None),
        };
        let saved = saved
            .into_iter()
            .map(|s| SavedRow {
                boot: boot.is_some_and(|b| s.saved < b),
                resume: s.resume.is_some(),
                key: s.key,
                name: s.name,
                prog: s.prog.map(plain),
                saved: s.saved,
            })
            .collect();
        let order = self.app_order();
        let launchers = launch::in_order(self.found_launchers().await, &order);
        let stopped = self.stopped_rows();
        vec![HostRow { host: None, launchers, ordered: Some(!order.is_empty()), shells: self.shells(), saved, records, stopped, adopt: true, clean: true }]
    }

    fn shells(&self) -> Vec<Shell> {
        self.opts.shells_with.as_ref().map_or_else(installed_shells, |f| f())
    }

    fn boot_time(&self) -> Option<u64> {
        self.opts.boot_at.or_else(|| self.opts.boot_with.map_or_else(saved::boot_time, |f| f()))
    }

    /// What `f` makes of the records, given the `term` directory, the boot time and the keys of the terminals alive now: those of
    /// `live`, and those of every holder whose socket a scan saw and is still there (one too slow to answer is not gone).
    /// The error is a panic.
    async fn with_records<T: Send + 'static>(
        &self,
        live: &[Status],
        f: impl FnOnce(&mut Index, &std::path::Path, &HashSet<String>, Option<u64>) -> T + Send + 'static,
    ) -> Result<T, tokio::task::JoinError> {
        let (records, restoring, seen) = (self.records.clone(), self.restoring.clone(), self.seen.clone());
        let (dir, boot) = (self.opts.pty_dir.clone(), self.boot_time());
        let mut live: HashSet<String> = live.iter().filter_map(|s| s.key.clone()).collect();
        // There can be thousands of files to read: not on the thread that carries what is typed and shown.
        let work = move || {
            let mut records = lock(&records);
            // Only now, and in this order: a terminal that is not being restored any more is in `seen` by then.
            records.starting = starting(&mut lock(&restoring), Instant::now());
            live.extend(lock(&seen).keys().cloned());
            // Its window came after all.
            lock(&restoring).retain(|k, until| until.is_none() || !live.contains(k));
            f(&mut records, &dir, &live, boot)
        };
        tokio::task::spawn_blocking(work).await
    }

    /// The terminals to offer to be restored, oldest start first ([`Index::restorable`]).
    async fn restorable(&self, live: &[Status]) -> Vec<saved::Snapshot> {
        self.with_records(live, |r, dir, live, boot| r.restorable(dir, live, boot, unix_now())).await.unwrap_or_default()
    }

    /// The same, freshly scanned.
    async fn restorable_now(&self) -> Vec<saved::Snapshot> {
        let live = self.pty_statuses().await;
        self.restorable(&live).await
    }

    /// [`Worker::with_records`], freshly scanned, for an `f` that marks or deletes what the user says. The name lock is held from
    /// before the scan until `f` is done: a terminal restored by hand has it until its socket is there, so either the scan asks
    /// it or it starts afterwards. One that does not answer the scan is known only if an earlier scan saw it or its snapshot
    /// says so ([`saved::held`]); an `f` that must not miss it runs only when all have answered (`all`). [`TERM_BUSY`] when they
    /// have not, or when the lock is not to be had in [`NAME_WAIT`]; [`NOT_CHANGED`] when `f` panicked.
    async fn change_records<T: Send + 'static>(
        &self,
        all: bool,
        f: impl FnOnce(&mut Index, &std::path::Path, &HashSet<String>, Option<u64>) -> T + Send + 'static,
    ) -> Result<T, &'static str> {
        let dir = self.opts.pty_dir.clone();
        let get = move || local::ensure_dirs(&dir).and_then(|()| local::name_lock_within(&dir, NAME_WAIT));
        let Ok(Ok(names)) = tokio::task::spawn_blocking(get).await else { return Err(TERM_BUSY) };
        let scan = scan_told(&self.opts.pty_dir, &self.seen).await;
        if all && scan.silent + scan.closed > 0 {
            return Err(TERM_BUSY);
        }
        let work = move |r: &mut Index, dir: &std::path::Path, live: &HashSet<String>, boot: Option<u64>| {
            let done = f(r, dir, live, boot);
            drop(names);
            done
        };
        self.with_records(&scan.live, work).await.map_err(|_| NOT_CHANGED)
    }

    /// Never offer the saved terminals `keys` again, for none all that could be restored ([`Index::clear`]); how many.
    async fn forget(&self, keys: Vec<String>) -> Result<usize, &'static str> {
        self.change_records(false, move |r, dir, live, boot| r.clear(dir, live, boot, unix_now(), &keys)).await
    }

    /// Delete the records `keys`, as a person writes them ([`key::named`], [`Index::delete`]). Not while a holder gives no answer:
    /// it may be that of one of them.
    async fn delete(&self, keys: &[String]) -> Result<Deleted, &'static str> {
        let keys: Vec<String> = keys.iter().map(|k| key::named(k).unwrap_or_else(|| k.clone())).collect();
        self.change_records(true, move |r, dir, live, boot| r.delete(dir, live, boot, &keys)).await
    }

    /// The saved terminals not alive, with their directory and command: only for this machine's own CLI.
    async fn saved_local(&self) -> Vec<Value> {
        let boot = self.boot_time();
        self.restorable_now()
            .await
            .into_iter()
            .map(|s| {
                let mut v = json!({
                    "key": s.key,
                    "name": s.name,
                    "saved": s.saved,
                    "boot": boot.is_some_and(|b| s.saved < b),
                });
                // What a program put there may hold control or bidi characters: they are not shown.
                for (k, x) in [("prog", s.prog.map(plain)), ("cmd", s.cmd.map(plain)), ("cwd", s.cwd)] {
                    if let Some(x) = x {
                        v[k] = json!(x);
                    }
                }
                if s.resume.is_some() {
                    v["resume"] = json!(true);
                }
                v
            })
            .collect()
    }

    /// The live terminals, and whether one more may be: some holder did not answer, or not with a status.
    async fn sure_statuses(&self) -> (Vec<Status>, bool) {
        let s = scan_told(&self.opts.pty_dir, &self.seen).await;
        (s.live, s.silent > 0 || s.refused)
    }

    /// The live terminals called exactly `name` (not its `-2`), as `named` answers; `busy` when some holder gave no
    /// status, so that one more may be. An old holder's `prompt` is null. `input` (the second it was last
    /// typed in, a `reply` counted too) is left out when there was none.
    async fn named(&self, name: &str) -> Value {
        let (statuses, busy) = self.sure_statuses().await;
        let terms: Vec<Value> = statuses
            .iter()
            .filter(|s| s.name == name)
            .map(|s| {
                let mut v = json!({ "id": pty_id(s), "name": s.name, "fg": s.fg, "shell": s.shell, "prompt": s.prompt() });
                if self.is_host(s) {
                    v["host_agent"] = json!(true);
                }
                self.gate.apply_json(&mut v);
                if let Some(ps) = &s.ps {
                    v["ps"] = json!(ps);
                }
                if s.input != 0 {
                    v["input"] = json!(s.input);
                }
                // For a while (host-rename-fix): what its window sent by itself at first, by kind.
                if let Some(f) = &s.first_in {
                    v["first_in"] = json!(f);
                }
                v
            })
            .collect();
        json!({ "ok": true, "busy": busy, "terms": terms })
    }

    /// The terminal that process `pid` runs in, by its id and name ([`Worker::run_in`]); [`NOT_FOUND`] when it runs in none,
    /// `busy` when the one it runs in does not answer now: never one further out.
    async fn whose(&self, pid: u32) -> Value {
        match self.run_in(pid).await {
            Ok(Some(s)) => json!({ "ok": true, "term": pty_id(&s), "name": s.name, "risk": lock(&self.risk).contains(&pty_id(&s)) }),
            Ok(None) => json!({ "error": NOT_FOUND }),
            Err(e) => json!({ "error": e }),
        }
    }

    /// This machine's terminal apps, the one to use first.
    async fn available_launchers(&self) -> Vec<String> {
        launch::in_order(self.found_launchers().await, &self.app_order())
    }

    /// The order in `term.json`; none when it cannot be read just now.
    fn app_order(&self) -> Vec<String> {
        config::load(&self.opts.config).map(|c| c.apps).unwrap_or_default()
    }

    /// What is there as last found; past `recheck` that still goes out at once while a lookup runs in the background, and
    /// the next list has its result. A lookup is waited for only when `recheck` is zero (Linux).
    async fn found_launchers(&self) -> Vec<String> {
        let (last, wait) = {
            let mut l = lock(&self.launchers);
            match &l.found {
                Some((at, found)) if !self.opts.recheck.is_zero() => {
                    let found = found.clone();
                    if l.looking || at.elapsed() < self.opts.recheck {
                        return found;
                    }
                    l.looking = true;
                    (found, false)
                }
                _ => (Vec::new(), true),
            }
        };
        let (with, kept, known) = (self.opts.launchers_with.clone(), self.launchers.clone(), last.clone());
        // It starts programs, and on Linux the user bus can be unavailable: kept off the I/O runtime.
        let look = tokio::task::spawn_blocking(move || {
            let found = with.map_or_else(|| launch::launchers(&known), |f| f());
            *lock(&kept) = Launchers { found: Some((Instant::now(), found.clone())), looking: false };
            found
        });
        if wait { look.await.unwrap_or_default() } else { last }
    }

    /// Send the session list now and again whenever it changes, until the other end closes; if terminal sessions
    /// are turned off meanwhile, one error line ends it. `term.json` is read again every `poll`; one that cannot
    /// be read is passed over.
    async fn watch<R, W>(&self, mut r: R, w: &mut W) -> std::io::Result<()>
    where
        R: AsyncBufRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let changed = Arc::new(Notify::new());
        // The watch's own task: it goes when the watch does.
        let mut tasks = JoinSet::new();
        let pty = Arc::new(Mutex::new(None));
        tasks.spawn(ask_pty(
            self.opts.pty_dir.clone(),
            self.unread.clone(),
            self.opts.poll,
            pty.clone(),
            changed.clone(),
            self.rescan.subscribe(),
            self.sweeps().then(|| self.sweeping.clone()),
            self.seen.clone(),
            self.host.clone(),
            (self.kept.clone(), self.restart.clone(), self.adopted.clone()),
            (self.risk.clone(), self.rounds.clone()),
            self.gate.clone(),
        ));
        let mut sent: Option<TermList> = None;
        let mut tick = tokio::time::interval(self.opts.poll);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        // The first tick is now: `term.json` was just read.
        tick.tick().await;
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    // Halfway through being rewritten, perhaps: that is passed over.
                    if let Err(config::OFF) = self.config() {
                        return reply(w, &json!({ "error": config::OFF })).await;
                    }
                }
                _ = changed.notified() => {}
                _ = closed(&mut r) => return Ok(()),
            }
            let Some(terms) = lock(&pty).clone() else {
                continue;
            };
            // The shells and the saved terminals are looked up on every pass: one installed or removed, or one
            // restored or forgotten, is a change too. The watch's own scans keep the live holders in `seen`.
            let list = fit(TermList { terms, hosts: self.hosts(&[]).await });
            if sent.as_ref() != Some(&list) {
                reply(w, &serde_json::to_value(&list).expect("a list always serializes")).await?;
                sent = Some(list);
            }
        }
    }

    /// Call the session `term` by `name`; it keeps its id.
    async fn rename(&self, term: &str, name: &str) -> Result<(), String> {
        let id = match TermId::parse(term) {
            Ok(id) if id.backend == PTY && id.host.is_none() => id,
            _ => return Err(BAD_ID.into()),
        };
        let name = clean_name(name).ok_or(INVALID_NAME)?;
        let st = self.find_pty(&id.name).await?;
        if st.key.is_none() {
            return Err(OLD_RUN.into());
        }
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| NO_TEXT_TERMINAL)?;
        let token = local::token(&self.opts.pty_dir).map_err(|_| TERM_BUSY)?;
        match local::rename(&path, &token, &name).await {
            Ok(()) => {
                self.rescan.send_modify(|g| *g += 1);
                Ok(())
            }
            Err(local::Probe::Refused(e)) if e == "unsupported" => Err(OLD_RUN.into()),
            Err(local::Probe::Refused(e)) if e == INVALID_NAME => Err(INVALID_NAME.into()),
            Err(local::Probe::Busy | local::Probe::Unsent) => Err(TERM_BUSY.into()),
            Err(_) => Err(NO_TEXT_TERMINAL.into()),
        }
    }

    /// The reply `r` to the session `term`, straight to its run. The run's own refusals (`changed`, `typed`…)
    /// come back as they are. An old run does not know `when` and would send all the same, so it never gets one.
    /// When `gone` completes while the run is looked for (its asker gave up waiting), nothing is sent. Closing only
    /// the sending side looks the same here, so an asker keeps it open until it has its answer.
    async fn reply(
        &self,
        term: &str,
        r: &Value,
        when: Option<When>,
        gone: impl Future<Output = ()>,
    ) -> Result<Status, String> {
        let id = match TermId::parse(term) {
            Ok(id) if id.backend == PTY && id.host.is_none() => id,
            _ => return Err(BAD_ID.into()),
        };
        let st = tokio::select! {
            biased;
            _ = gone => return Err(REPLY_ASKER_GONE.into()),
            st = self.find_pty(&id.name) => st?,
        };
        if st.key.is_none() || !st.reply || (when.is_some() && st.prompt().is_none()) {
            return Err(OLD_RUN_REPLY.into());
        }
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| NO_TEXT_TERMINAL)?;
        let token = local::token(&self.opts.pty_dir).map_err(|_| TERM_BUSY)?;
        match local::reply(&path, &token, r).await {
            Ok(()) => Ok(st),
            Err(local::Probe::Refused(e)) if e == "unsupported" => Err(OLD_RUN_REPLY.into()),
            Err(local::Probe::Refused(e)) => Err(e),
            Err(local::Probe::Busy | local::Probe::Unsent) => Err(TERM_BUSY.into()),
            Err(local::Probe::Gone) => Err(NO_TEXT_TERMINAL.into()),
        }
    }

    /// End the session `term`: its program is hung up and its window's holder exits.
    async fn end(&self, term: &str) -> Result<(), String> {
        let id = match TermId::parse(term) {
            Ok(id) if id.backend == PTY && id.host.is_none() => id,
            _ => return Err(BAD_ID.into()),
        };
        let st = self.find_pty(&id.name).await?;
        if st.key.is_none() {
            return Err(OLD_RUN_END.into());
        }
        match self.end_run(&st, None).await {
            Ok(()) => Ok(()),
            Err(local::Probe::Refused(e)) if e == "unsupported" => Err(OLD_RUN_END.into()),
            Err(local::Probe::Busy | local::Probe::Unsent) => Err(TERM_BUSY.into()),
            Err(_) => Err(NO_TEXT_TERMINAL.into()),
        }
    }

    /// Ask the run `st` is of to end, for a command run in the terminal `by` or, with none, for a person.
    async fn end_run(&self, st: &Status, by: Option<&crate::by::By>) -> Result<(), local::Probe> {
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| local::Probe::Gone)?;
        let token = local::token(&self.opts.pty_dir).map_err(|_| local::Probe::Unsent)?;
        local::end(&path, &token, by).await?;
        self.rescan.send_modify(|g| *g += 1);
        Ok(())
    }

    /// Whether the ended-tab sweep runs here: on macOS, and never with a test launcher.
    fn sweeps(&self) -> bool {
        cfg!(target_os = "macos") && self.opts.launch_with.is_none()
    }

    /// Sweeps 1.5 s, 3.5 s and 6 s from now: the holder just told to end leaves its marker only after its own
    /// waits (each up to a second), and a marker must be a second old to be taken.
    fn sweep_later(&self) {
        if !self.sweeps() {
            return;
        }
        let (dir, running) = (self.opts.pty_dir.clone(), self.sweeping.clone());
        tokio::spawn(async move {
            let start = tokio::time::Instant::now();
            for at in SWEEP_AFTER_END {
                tokio::time::sleep_until(start + at).await;
                let (dir, running) = (dir.clone(), running.clone());
                let _ = tokio::task::spawn_blocking(move || sweep::sweep_once(&dir, &running, sweep::close_tabs)).await;
            }
        });
    }

    /// Whether a window of `app` can be opened here, as `launchers` (this machine's now) says.
    fn app_ok(&self, app: &str, launchers: &[String]) -> Result<(), &'static str> {
        let test = self.opts.launch_with.is_some();
        if !launch::known(app) && !(test && ["Terminal", "iTerm", "Ghostty"].contains(&app)) {
            return Err(UNKNOWN_APP);
        }
        #[cfg(windows)]
        if app == "控制台窗口" {
            return Ok(());
        }
        if !test && !launchers.iter().any(|l| l == app) {
            return Err(NO_LAUNCHER);
        }
        Ok(())
    }

    /// Open a window of `app` that runs `rapp-term run` with `shell` (the default one when none is named) as a login
    /// shell, and wait for that `run` to show itself: its status. One at a time, so each wait has only its
    /// own ticket to look for. When `gone` completes before this open's turn (its asker gave up waiting), no window
    /// is opened: nobody would be told of it, and a backlog of such opens would all start at once.
    ///
    /// `from` is a session to open beside, or [`FROM_LAST`]: beside the one typed in last, else in the directory of
    /// the newest saved terminal, else at home.
    async fn open(
        &self,
        shell: Option<&str>,
        app: &str,
        from: Option<&str>,
        gone: impl Future<Output = ()>,
    ) -> Result<Status, String> {
        self.app_ok(app, &self.available_launchers().await)?;
        let shells = self.shells();
        let source = match from {
            Some(FROM_LAST) => self.last_source(&shells).await,
            Some(f) => match TermId::parse(f).ok().filter(|id| id.backend == PTY && id.host.is_none()) {
                Some(id) => {
                    let statuses = self.pty_statuses().await;
                    source_of(statuses.iter().find(|s| is_session(s, &id.name)), &shells)
                }
                None => Source::default(),
            },
            None => Source::default(),
        };
        let shell = shell.or(source.shell.as_deref());
        let found = match shell {
            Some(p) => shells.iter().find(|s| s.path == p),
            None => shells.iter().find(|s| s.default),
        };
        let shell = found.ok_or(NO_SHELL)?.path.clone();
        tokio::pin!(gone);
        let _one = tokio::select! {
            biased;
            _ = &mut gone => return Err(ASKER_GONE.into()),
            one = self.opening.lock() => one,
        };
        self.start(app, &shell, source.cwd.as_deref(), None, source.tty.as_deref()).await
    }

    /// Open a terminal called `name` in `cwd`, as `open_cmd` opens one: in this machine's first terminal app, which does
    /// not come to the front, with a hooked shell (PowerShell/pwsh on Windows, default shell on Unix). Refused when the name is taken, or
    /// when a holder that gives no status may have it; looked at with `opening` held, so that two of these never both open.
    async fn open_named(&self, name: &str, cwd: &str, gone: impl Future<Output = ()>) -> Result<String, String> {
        // A name `run` would change is no good: the terminal would not be found by it.
        if crate::id::session_name(name).as_deref() != Some(name) {
            return Err(INVALID_NAME.into());
        }
        let cwd = std::path::Path::new(cwd);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err(NO_DIR.into());
        }
        let app = self.first_app(&self.available_launchers().await).ok_or(NO_LAUNCHER)?;
        let shells = self.shells();
        let shell = preferred_hooked_shell(&shells).ok_or(NO_SHELL)?.path.clone();
        tokio::pin!(gone);
        let _one = tokio::select! {
            biased;
            _ = &mut gone => return Err(ASKER_GONE.into()),
            one = self.opening.lock() => one,
        };
        let (live, busy) = self.sure_statuses().await;
        if live.iter().any(|s| s.name == name) {
            return Err(NAME_TAKEN.into());
        }
        if busy {
            return Err(TERM_BUSY.into());
        }
        // One that comes late is welcome: it is found by its name.
        let new = NewTerm { name: Some(name), background: true, ..NewTerm::default() };
        let st = self.start_named(&app, &shell, Some(cwd), None, None, new).await?;
        // A `run` started by hand meanwhile can have taken the name: this one is then called `<name>-2`.
        if st.name != name {
            return Err(NAME_TAKEN.into());
        }
        Ok(pty_id(&st))
    }

    /// The terminal app used when none is asked for: the first this machine has.
    fn first_app(&self, launchers: &[String]) -> Option<String> {
        launchers.first().cloned().or_else(|| self.opts.launch_with.is_some().then(|| "Terminal".into()))
    }

    /// Bring the live local pty session `term` to the front by its holder's tty.
    async fn front(&self, term: &str) -> Result<(), launch::FrontRefused> {
        let id = TermId::parse(term).ok().filter(|id| id.backend == PTY && id.host.is_none());
        let Some(id) = id else { return Err(launch::FrontRefused::NotFound) };
        let statuses = self.pty_statuses().await;
        let st = statuses.iter().find(|s| is_session(s, &id.name));
        let tty = st.and_then(|s| s.tty.clone()).filter(|t| !t.is_empty());
        let Some(tty) = tty else { return Err(launch::FrontRefused::NotFound) };
        let with = self.opts.launch_with.clone();
        #[cfg(unix)]
        let app = st.and_then(|s| s.term_program.clone());
        #[cfg(unix)]
        let front = move || launch::front(&tty, app.as_deref(), with.as_deref());
        #[cfg(windows)]
        let front = move || launch::front(&tty, with.as_deref());
        tokio::task::spawn_blocking(front)
            .await
            .unwrap_or(Err(launch::FrontRefused::NotFound))
    }

    /// 复位 asked on this host, where no console views `term` (SF-261211-03): its window goes to the top left of its
    /// screen and the standard size. A Ghostty window is made here; any other is asked by its holder, as a viewer
    /// asks. `not-found` as [`Self::front`] says it.
    async fn reset(&self, term: &str) -> Result<(), &'static str> {
        const NOT_FOUND: &str = "not-found";
        let id = TermId::parse(term).ok().filter(|id| id.backend == PTY && id.host.is_none()).ok_or(NOT_FOUND)?;
        let st = self.find_pty(&id.name).await.map_err(|e| if e == TERM_BUSY { TERM_BUSY } else { NOT_FOUND })?;
        let ghostty = st.tty.clone().filter(|t| !t.is_empty() && st.term_program.as_deref() == Some("ghostty"));
        if let Some(tty) = ghostty {
            let (cols, rows) = crate::pty::fit::STANDARD;
            crate::pty::ghostty_size::fit(&tty, st.pid, cols, rows, true);
            return Ok(());
        }
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| NOT_FOUND)?;
        let token = local::token(&self.opts.pty_dir).map_err(|_| TERM_BUSY)?;
        let stream = local::connect(&path, "view", &token).await.map_err(|_| TERM_BUSY)?;
        let (r, mut w) = stream.into_split();
        // Its hello and panes first: the holder writes them before it reads.
        let mut lines = Lines::new(BufReader::new(r), MAX_LINE);
        for _ in 0..2 {
            match tokio::time::timeout(Duration::from_secs(5), lines.next()).await {
                Ok(Ok(Got::Line(_))) => {}
                _ => return Err(TERM_BUSY),
            }
        }
        let line = format!("{}\n", json!({"t": "reset", "pane": "%0"}));
        w.write_all(line.as_bytes()).await.map_err(|_| TERM_BUSY)?;
        w.flush().await.map_err(|_| TERM_BUSY)?;
        Ok(())
    }

    /// What 新建 takes after: the live terminal typed in last (moved last, when none was typed in); with none, the
    /// directory of the newest saved terminal, if it still is one; with none of those, nothing (home).
    async fn last_source(&self, shells: &[Shell]) -> Source {
        let statuses = self.pty_statuses().await;
        if let Some(st) = statuses.iter().max_by_key(|s| (s.input, s.activity)) {
            return source_of(Some(st), shells);
        }
        let newest = self.restorable(&statuses).await.into_iter().max_by_key(|s| s.saved);
        Source { cwd: newest.and_then(|s| s.cwd).map(PathBuf::from).filter(|p| p.is_dir()), ..Source::default() }
    }

    /// Restore the saved terminals `keys` (all of them for none), oldest start first, each a tab beside the one
    /// before, in `app` (when it is not one this machine has, its first). One window at a time, under the same lock
    /// as `open`, so a 新建 can go in between; a terminal that came alive meanwhile (another restore) is passed over.
    /// The ids opened; those of them whose command takes up the last conversation where it starts, which may be another one
    /// (`latest`, [`Fill::how`](crate::pty::resume::Fill::how)); and the first failure, which ends it.
    async fn restore(
        &self,
        keys: &[String],
        app: Option<&str>,
        gone: impl Future<Output = ()>,
    ) -> (Vec<String>, Vec<String>, Option<String>) {
        let (mut ids, mut latest) = (Vec::new(), Vec::new());
        let launchers = self.available_launchers().await;
        let app = match app.filter(|a| self.app_ok(a, &launchers).is_ok()) {
            Some(a) => a.to_string(),
            None => match self.first_app(&launchers) {
                Some(a) => a,
                None => return (ids, latest, Some(NO_LAUNCHER.into())),
            },
        };
        // A key that is no snapshot's (a bad one among them) is passed over.
        let wanted: Vec<String> = self
            .restorable_now()
            .await
            .into_iter()
            .map(|s| s.key)
            .filter(|k| keys.is_empty() || keys.contains(k))
            .collect();
        let shells = self.shells();
        let mut tty: Option<String> = None;
        tokio::pin!(gone);
        for key in wanted {
            let _one = tokio::select! {
                biased;
                _ = &mut gone => return (ids, latest, Some(ASKER_GONE.into())),
                one = self.opening.lock() => one,
            };
            // Before it is looked up again: who clears or deletes it does that before the lookup, or sees this.
            lock(&self.restoring).insert(key.clone(), None);
            let started = self.restore_one(&key, &app, &shells, tty.as_deref()).await;
            if let Ok(Some(st)) = &started {
                lock(&self.seen).insert(st.key.clone().unwrap_or_else(|| st.name.clone()), st.pid);
            }
            match &started {
                Err(e) if may_come(e) => lock(&self.restoring).insert(key, Some(Instant::now() + LAUNCH_KEEP)),
                _ => lock(&self.restoring).remove(&key),
            };
            match started {
                Ok(Some(st)) => {
                    if st.filled() == Some("latest") {
                        latest.push(pty_id(&st));
                    }
                    ids.push(pty_id(&st));
                    tty = st.tty.filter(|t| !t.is_empty()).or(tty);
                }
                Ok(None) => {}
                Err(e) => return (ids, latest, Some(e)),
            }
        }
        (ids, latest, None)
    }

    /// Restore the saved terminal `key` beside `tty`: its status, none when it cannot be restored any more. The caller holds
    /// `opening`.
    async fn restore_one(&self, key: &str, app: &str, shells: &[Shell], tty: Option<&str>) -> Result<Option<Status>, String> {
        let Some(snap) = self.restorable_now().await.into_iter().find(|s| s.key == key) else { return Ok(None) };
        // Its shell when it is still installed, else the default one.
        let shell = shells.iter().find(|s| s.path == snap.shell).or_else(|| shells.iter().find(|s| s.default));
        let shell = shell.ok_or(NO_SHELL)?;
        let cwd = snap.cwd.map(PathBuf::from).filter(|p| p.is_dir());
        self.start(app, &shell.path, cwd.as_deref(), Some(key), tty).await.map(Some)
    }

    /// Open the window (the caller holds `opening`) and wait for its `run`: its status.
    #[cfg(unix)]
    async fn start(
        &self,
        app: &str,
        shell: &str,
        cwd: Option<&std::path::Path>,
        restore: Option<&str>,
        tty: Option<&str>,
    ) -> Result<Status, String> {
        self.start_named(app, shell, cwd, restore, tty, NewTerm::default()).await
    }

    /// [`Worker::start`], with the terminal called `name`.
    #[cfg(unix)]
    async fn start_named(
        &self,
        app: &str,
        shell: &str,
        cwd: Option<&std::path::Path>,
        restore: Option<&str>,
        tty: Option<&str>,
        new: NewTerm<'_>,
    ) -> Result<Status, String> {
        const FAILED: &str = "could not open the terminal window";
        let dir = &self.opts.pty_dir;
        local::ensure_dirs(dir).map_err(|_| FAILED)?;
        sweep_launch(&dir.join("launch"));
        let token = local::token(dir).map_err(|_| FAILED)?;
        let bin = std::env::current_exe().map_err(|_| FAILED)?;
        let ticket = ticket();
        let prefill = match (new.bare, new.enter) {
            (true, _) => launch::Prefill::Bare,
            (false, true) => launch::Prefill::Run,
            (false, false) => launch::Prefill::Wait,
        };
        let body = launch::command_file(&bin, dir, &ticket, shell, cwd, restore, new.name, new.by, prefill);
        // A terminal in tmux: TERM, COLORTERM and a UTF-8 language as a terminal app gives (Linux alignment check #12).
        let body = if app == launch::TMUX { launch::tmux_env(&body) } else { body };
        let file = dir.join("launch").join(format!("{ticket}.command"));
        write_private(&file, &body).map_err(|_| FAILED)?;
        let how = if new.background { launch::How::Background } else { launch::How::Front };
        let res = self.wait_for(&file, app, &ticket, dir, &token, tty, how).await;
        // A window that may still read it is left its file, for the sweep. Not one that must not come late.
        if new.never_late || !matches!(&res, Err(e) if may_come(e)) {
            let _ = std::fs::remove_file(&file);
        }
        res
    }

    /// Open the window on Windows directly (no `.command` script file) and wait for its `run`.
    #[cfg(windows)]
    async fn start(
        &self,
        app: &str,
        shell: &str,
        cwd: Option<&std::path::Path>,
        restore: Option<&str>,
        tty: Option<&str>,
    ) -> Result<Status, String> {
        self.start_named(app, shell, cwd, restore, tty, NewTerm::default()).await
    }

    /// [`Worker::start`] on Windows, with optional `--name` and `--by`.
    #[cfg(windows)]
    async fn start_named(
        &self,
        app: &str,
        shell: &str,
        cwd: Option<&std::path::Path>,
        restore: Option<&str>,
        _tty: Option<&str>,
        new: NewTerm<'_>,
    ) -> Result<Status, String> {
        const FAILED: &str = "could not open the terminal window";
        const WT_FALLBACK_WAIT: Duration = Duration::from_millis(2500);

        let dir = &self.opts.pty_dir;
        local::ensure_dirs(dir).map_err(|_| FAILED)?;
        let token = local::token(dir).map_err(|_| FAILED)?;
        let bin = std::env::current_exe().map_err(|_| FAILED)?;
        let ticket = ticket();
        let run_args = win_run_args(dir, &ticket, shell, cwd, restore, &new);
        let title = new.name.unwrap_or_else(|| crate::id::default_name(shell)).to_string();
        let bg = new.background;
        let (app_s, bin_c, args_c, cwd_c, title_c, with) = (
            app.to_string(),
            bin.clone(),
            run_args.clone(),
            cwd.map(PathBuf::from),
            title.clone(),
            self.opts.launch_with.clone(),
        );
        let started = tokio::task::spawn_blocking(move || {
            launch::open_win(&app_s, &bin_c, &args_c, cwd_c.as_deref(), &title_c, with.as_deref(), bg)
        })
        .await;
        let mut used_wt = match started {
            Ok(Ok(wt)) => wt,
            Ok(Err(e)) if e.to_string() == launch::START_TIMEOUT => return Err(launch::START_TIMEOUT.into()),
            _ => return Err(FAILED.into()),
        };
        let began = tokio::time::Instant::now();
        let end = began + OPEN_WAIT;
        loop {
            let found = local::scan(dir, &token).await.into_iter().find(|s| s.ticket.as_deref() == Some(&ticket));
            if let Some(s) = found {
                return Ok(s);
            }
            // Probe T5 fallback: if wt.exe did not bring up `run` within 2.5 s (e.g. non-interactive desktop or
            // service session), fall back to a classic console window once.
            if used_wt && began.elapsed() >= WT_FALLBACK_WAIT {
                used_wt = false;
                let (bin_f, args_f, cwd_f, title_f) = (bin.clone(), run_args.clone(), cwd.map(PathBuf::from), title.clone());
                let _ = tokio::task::spawn_blocking(move || {
                    launch::spawn_console(&bin_f, &args_f, cwd_f.as_deref(), &title_f, bg)
                })
                .await;
            }
            if tokio::time::Instant::now() >= end {
                return Err(NOT_STARTED.into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The system dialogs on this Mac's screen now.
    #[cfg(unix)]
    async fn dialogs(&self) -> Vec<sysdialog::Dialog> {
        let with = self.opts.dialogs_with.clone();
        tokio::task::spawn_blocking(move || with.map_or_else(sysdialog::on_screen, |f| f())).await.unwrap_or_default()
    }

    /// Whether a prompt comes up on this Mac's screen within [`PROMPT_LOOK`]: macOS just said it would ask.
    #[cfg(unix)]
    async fn prompt_seen(&self) -> bool {
        let end = tokio::time::Instant::now() + PROMPT_LOOK;
        loop {
            if !self.dialogs().await.is_empty() {
                return true;
            }
            if tokio::time::Instant::now() >= end {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    /// The error for `dialogs`, over which an open failed; None when there are none.
    #[cfg(unix)]
    fn blame(&self, dialogs: &[sysdialog::Dialog]) -> Option<String> {
        let m = sysdialog::message(dialogs)?;
        self.blamed.lock().unwrap_or_else(|e| e.into_inner()).set(dialogs, Instant::now());
        Some(m)
    }

    #[cfg(unix)]
    #[allow(clippy::too_many_arguments)]
    async fn wait_for(
        &self,
        file: &std::path::Path,
        app: &str,
        ticket: &str,
        dir: &std::path::Path,
        token: &str,
        source_tty: Option<&str>,
        how: launch::How,
    ) -> Result<Status, String> {
        let (app, file, with) = (app.to_string(), file.to_path_buf(), self.opts.launch_with.clone());
        let tty = source_tty.map(str::to_string);
        // The ttys of the terminals rapp opened, for a new Ghostty or iTerm tab to go beside (only they use them).
        let ours: Vec<String> = if (app == launch::GHOSTTY || app == launch::ITERM) && with.is_none() {
            self.pty_statuses().await.into_iter().filter_map(|s| s.tty).filter(|t| !t.is_empty()).collect()
        } else {
            Vec::new()
        };
        // A system dialog on that Mac (a permission prompt, a security check) holds the window up with nothing on the
        // asker's screen: one that comes up while opening or waiting ends the wait, and the error says what it is so the
        // person goes to answer it. One already up may be about anything: it is tried, and only when no window came is
        // that one named. One an open failed over refuses the next at once, for as long as the window of the failed one
        // may still come. Not with a test launcher.
        let watch = self.opts.dialogs_with.is_some() || cfg!(target_os = "macos") && with.is_none();
        // Each step's time goes into the answer (`took`), so a slow one can be told apart (SF-261213-33).
        let began = tokio::time::Instant::now();
        let before = if watch { self.dialogs().await } else { Vec::new() };
        let looked_ms = began.elapsed().as_millis() as u64;
        let still = self.blamed.lock().unwrap_or_else(|e| e.into_inner()).of(&before, Instant::now(), LAUNCH_KEEP);
        if let Some(m) = sysdialog::message(&still) {
            return Err(m);
        }
        // The endpoints before the window: its `run` is looked for among the new ones (and in a whole scan now and then,
        // for one whose path an ended one had).
        let known = local::endpoints(dir);
        let mut opening = tokio::task::spawn_blocking({
            let app = app.clone();
            move || launch::open(&app, &file, with.as_deref(), tty.as_deref(), &ours, how)
        });
        let started = loop {
            tokio::select! {
                r = &mut opening => break r,
                _ = tokio::time::sleep(DIALOG_EVERY), if watch => {
                    // The open runs on (it is bounded) and its window, if it comes, is found by the sweep or a list.
                    if let Some(m) = self.blame(&sysdialog::fresh(&before, self.dialogs().await)) {
                        return Err(m);
                    }
                }
            }
        };
        let launched = tokio::time::Instant::now();
        let cut_off = match started {
            Ok(Ok(l)) => l == launch::Launched::CutOff,
            // macOS would ask: said so only when a prompt is on the screen to answer, else where to allow it instead.
            Ok(Err(e)) if launch::not_asked(&e.to_string()).is_some() => {
                let e = e.to_string();
                let seen = !watch || self.prompt_seen().await;
                return Err(launch::asked_words(&e, seen).into());
            }
            Ok(Err(e)) if e.to_string() == launch::NO_DESKTOP => return Err(launch::NO_DESKTOP.into()),
            Ok(Err(e)) if e.to_string() == launch::START_TIMEOUT => return Err(launch::START_TIMEOUT.into()),
            Ok(Err(e)) if e.to_string() == launch::GHOSTTY_DENIED => return Err(launch::GHOSTTY_DENIED.into()),
            Ok(Err(e)) if e.to_string() == launch::ITERM_DENIED => return Err(launch::ITERM_DENIED.into()),
            Ok(Err(e)) if e.to_string() == launch::TERMINAL_DENIED => return Err(launch::TERMINAL_DENIED.into()),
            _ => return Err("could not open the terminal window".into()),
        };
        let end = tokio::time::Instant::now() + OPEN_WAIT;
        let mut looked = tokio::time::Instant::now();
        let mut whole = tokio::time::Instant::now();
        loop {
            let all = whole.elapsed() >= WHOLE_SCAN_EVERY;
            let statuses = if all {
                whole = tokio::time::Instant::now();
                local::scan(dir, token).await
            } else {
                local::scan_new(dir, token, &known).await
            };
            let found = statuses.into_iter().find(|s| s.ticket.as_deref() == Some(ticket));
            if let Some(s) = found {
                let ms = |from: tokio::time::Instant, to: tokio::time::Instant| (to - from).as_millis() as u64;
                let now = tokio::time::Instant::now();
                *lock(&self.took) = Some(json!({
                    "look": looked_ms,
                    "launch": ms(began, launched).saturating_sub(looked_ms),
                    "run": ms(launched, now),
                    "all": ms(began, now),
                }));
                return Ok(s);
            }
            let now = tokio::time::Instant::now();
            if watch && (now >= end || now - looked >= DIALOG_EVERY) {
                looked = now;
                let up = self.dialogs().await;
                let new = sysdialog::fresh(&before, up.clone());
                if let Some(m) = self.blame(if new.is_empty() && now >= end { &up } else { &new }) {
                    return Err(m);
                }
            }
            if now >= end {
                if !cut_off {
                    return Err(NOT_STARTED.into());
                }
                let asked = app.clone();
                let allowed = tokio::task::spawn_blocking(move || crate::pty::consent::allowed(&asked)).await.unwrap_or(false);
                return Err(launch::no_answer(&app, allowed).into());
            }
            tokio::time::sleep(RUN_LOOK_EVERY).await;
        }
    }

    /// Pump the session `term` over the connection; one `Out::Error` when it cannot start. A view with a `sid`
    /// reports how many inputs it carried when it ends.
    async fn view<R, W>(&self, term: &str, sid: Option<u64>, r: R, w: &mut W) -> std::io::Result<()>
    where
        R: AsyncBufRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let id = match TermId::parse(term) {
            Ok(id) if id.backend == PTY && id.host.is_none() => id,
            _ => return put(w, &Out::Error { error: BAD_ID.into() }).await,
        };
        self.view_pty(id, sid, r, w).await
    }
}

impl Worker {
    /// Pump the `run` session `id` over the connection: lines go both ways as they are, the pump of `run` being
    /// the one that speaks the session protocol. A view with a `sid` reports its inputs when it ends.
    async fn view_pty<R, W>(&self, id: TermId, sid: Option<u64>, r: R, w: &mut W) -> std::io::Result<()>
    where
        R: AsyncBufRead + Unpin,
        W: AsyncWrite + Unpin,
    {
        let st = match self.find_pty(&id.name).await {
            Ok(st) => st,
            Err(e) => return put(w, &Out::Error { error: e.into() }).await,
        };
        let (path, key) = match (local::endpoint_path(&self.opts.pty_dir, st.pid), format!("{PTY}:{}", st.pid)) {
            (Ok(p), k) => (p, k),
            _ => return put(w, &Out::Error { error: NO_TEXT_TERMINAL.into() }).await,
        };
        let stream = match local::token(&self.opts.pty_dir) {
            Ok(t) => local::connect(&path, "view", &t)
                .await
                .map_err(|e| if local::unreached(&path, &e) == local::Probe::Gone { NO_TEXT_TERMINAL } else { TERM_BUSY }),
            Err(_) => Err(TERM_BUSY),
        };
        let stream = match stream {
            Ok(s) => s,
            Err(e) => return put(w, &Out::Error { error: e.into() }).await,
        };
        let inputs = Arc::new(AtomicU64::new(0));
        let _ended = sid.map(|sid| Ended { events: &self.events, sid, term: id.to_string(), inputs: inputs.clone() });
        let (run_r, mut run_w) = stream.into_split();
        let unread = self.unread.clone();
        // A Ghostty window ignores `ESC[8;r;ct`: its holder hands the size here, to be made through accessibility.
        let ghostty = st.tty.clone().filter(|t| !t.is_empty() && st.term_program.as_deref() == Some("ghostty")).map(|t| (t, st.pid));
        // Either direction ending ends the view.
        tokio::select! {
            res = to_run(r, &mut run_w, &inputs, &self.events) => res,
            res = from_run(BufReader::new(run_r), w, &unread, &key, ghostty.as_ref().map(|(t, p)| (t.as_str(), *p))) => res,
        }
    }
}

/// The lines the viewer sends, on to `run`; a line too long for a message goes on as one `run` calls a bad message,
/// which it answers with a bad message of its own. `inputs` counts a `Keys`, a `Type` and the last chunk of a
/// paste, and tells the service someone is using this device, at most every `ACTIVITY_EVERY`.
async fn to_run<R, S>(r: R, run: &mut S, inputs: &AtomicU64, events: &UnboundedSender<Value>) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    S: AsyncWrite + Unpin,
{
    let mut lines = Lines::new(r, MAX_IN_LINE);
    let mut told: Option<std::time::Instant> = None;
    loop {
        match lines.next().await? {
            Got::Eof => return Ok(()),
            Got::TooLong => run.write_all(b"{}\n").await?,
            Got::Line(mut l) => {
                if let Ok(m) = serde_json::from_slice::<proto::In>(&l) {
                    if matches!(
                        m,
                        proto::In::Keys { .. } | proto::In::Type { .. } | proto::In::Text { more: false, .. }
                    ) {
                        inputs.fetch_add(1, Ordering::Relaxed);
                        if told.is_none_or(|t| t.elapsed() >= ACTIVITY_EVERY) {
                            told = Some(std::time::Instant::now());
                            let _ = events.send(json!({"event": "activity"}));
                        }
                    }
                }
                l.push(b'\n');
                run.write_all(&l).await?;
            }
        }
    }
}

/// The lines `run` sends, on to the viewer; a screen means the session was looked at. A window size (`Out::Window`) is
/// acted on here for a Ghostty holder (`ghostty`: its window tty and pid) and goes no further.
async fn from_run<R, W>(
    r: R,
    w: &mut W,
    unread: &Mutex<Unread>,
    key: &str,
    ghostty: Option<(&str, u32)>,
) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut lines = Lines::new(r, MAX_LINE);
    loop {
        match lines.next().await? {
            Got::Eof => return Ok(()),
            // `run` keeps to the limit itself.
            Got::TooLong => {}
            Got::Line(mut l) => {
                if l.starts_with(br#"{"t":"window""#) {
                    if let (Some((tty, pid)), Ok(proto::Out::Window { cols, rows, home })) =
                        (ghostty, serde_json::from_slice::<proto::Out>(&l))
                    {
                        crate::pty::ghostty_size::fit(tty, pid, cols, rows, home);
                    }
                    continue;
                }
                if l.starts_with(br#"{"t":"screen""#) {
                    lock(unread).seen(key, unix_now());
                }
                l.push(b'\n');
                w.write_all(&l).await?;
                w.flush().await?;
            }
        }
    }
}

/// The `ended` event of a view with a `sid`, sent when the view is over however it ends: the send is synchronous,
/// so it also goes out from a task being aborted.
struct Ended<'a> {
    events: &'a UnboundedSender<Value>,
    sid: u64,
    term: String,
    inputs: Arc<AtomicU64>,
}

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        let n = self.inputs.load(Ordering::Relaxed);
        let _ = self.events.send(json!({ "event": "ended", "sid": self.sid, "term": self.term, "inputs": n }));
    }
}

/// The live `run` sessions in `dir`, none when its token cannot be had; and whether a socket did not answer in
/// time (with no token, whether there is any socket). Each one's holder pid goes in `seen`, which keeps only the
/// pids whose socket file is still there.
async fn scan_pty(dir: &std::path::Path, seen: &Seen) -> (Vec<Status>, bool) {
    let s = scan_told(dir, seen).await;
    (s.live, s.silent > 0)
}

/// [`scan_pty`], and whether a holder answered with no status.
async fn scan_told(dir: &std::path::Path, seen: &Seen) -> local::Scan {
    let got = match local::token(dir) {
        Ok(t) => local::scan_told(dir, &t).await,
        Err(_) => local::Scan { silent: local::endpoints(dir).len(), ..Default::default() },
    };
    let mut seen = lock(seen);
    seen.retain(|_, pid| local::endpoint_path(dir, *pid).is_ok_and(|p| p.exists()));
    for s in &got.live {
        seen.insert(s.key.clone().unwrap_or_else(|| s.name.clone()), s.pid);
    }
    got
}

/// The id of a `run` session: its key, or its name when it was started by a version that has no key.
pub fn pty_id(s: &Status) -> String {
    let name = s.key.clone().unwrap_or_else(|| s.name.clone());
    TermId { backend: PTY.into(), host: None, name }.to_string()
}

/// Whether the id's last part `id_name` is this session's: its key, or its name when it has no key.
pub fn is_session(s: &Status, id_name: &str) -> bool {
    match &s.key {
        Some(k) => k == id_name,
        None => s.name == id_name,
    }
}

/// The `pty` rows of `statuses`: one pane each, and attached by as many viewers as `run` counts.
fn pty_rows(unread: &Mutex<Unread>, statuses: &[Status], now: u64) -> Vec<TermRow> {
    let mut rows = status_rows(unread, statuses, now);
    number_clashes(&mut rows, statuses);
    rows
}

/// Titles that read the same as another row's name or title get ` · 2`, ` · 3` in the order the sessions were
/// opened (by pid); a name is never changed and goes first, so a clash with one numbers only the titles.
fn number_clashes(rows: &mut [TermRow], statuses: &[Status]) {
    let mut groups: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        groups.entry(r.title.clone().unwrap_or_else(|| r.name.clone())).or_default().push(i);
    }
    for (text, mut ix) in groups {
        if ix.len() < 2 {
            continue;
        }
        ix.sort_by_key(|&i| (rows[i].title.is_some(), statuses[i].pid));
        for (n, &i) in ix.iter().enumerate().skip(1) {
            if rows[i].title.is_some() {
                rows[i].title = Some(format!("{text} · {}", n + 1));
            }
        }
    }
}

/// The answer to an open in `app` that brought up `st`: its id, and `instead_of` when it is in Terminal because macOS
/// refuses rApp control of `app`.
fn opened(app: &str, st: &Status) -> serde_json::Value {
    let mut v = json!({ "id": pty_id(st) });
    if launch::in_terminal_instead(app, st.term_program.as_deref()) {
        v["instead_of"] = json!(app);
    }
    v
}

/// What a new terminal takes from the session it is opened beside.
#[derive(Default, Debug, PartialEq)]
struct Source {
    /// Its directory, when it still is one.
    cwd: Option<PathBuf>,
    /// The path of the installed shell its program is.
    shell: Option<String>,
    tty: Option<String>,
}

/// `Source` of the session `st`; nothing for none.
fn source_of(st: Option<&Status>, shells: &[Shell]) -> Source {
    let Some(st) = st else { return Source::default() };
    let shell = shells
        .iter()
        .find(|s| st.command == s.path || st.command.strip_prefix(&s.path).is_some_and(|r| r.starts_with(' ')))
        .map(|s| s.path.clone());
    Source {
        cwd: st.cwd.as_ref().map(PathBuf::from).filter(|p| p.is_dir()),
        shell,
        tty: st.tty.clone().filter(|t| !t.is_empty()),
    }
}

/// One row per status, in the same order.
fn status_rows(unread: &Mutex<Unread>, statuses: &[Status], now: u64) -> Vec<TermRow> {
    let u = lock(unread);
    statuses
        .iter()
        .map(|s| TermRow {
            id: pty_id(s),
            host: None,
            name: s.name.clone(),
            command: s.command.clone(),
            panes: 1,
            attached: s.viewers,
            activity: s.activity,
            dead: false,
            unread: {
                let key = format!("{PTY}:{}", s.pid);
                match &s.ps {
                    Some(ps) => u.is_unread_ps(&key, ps, now),
                    None => u.is_unread(&key, s.activity, now),
                }
            },
            ps: s.ps.clone(),
            title: s.title.clone(),
            fg: s.fg.clone(),
            shell: s.shell,
            reply: s.reply,
            by: s.by().cloned(),
            st: s.st(),
            resume: s.resume(),
            host_agent: false,
            keep: false,
            adopted: false,
            risk: false,
            external_round: false,
            card: None,
            tier: None,
            notes: vec![],
            first: s.first().map(|f| mask::outward(&plain(f.to_string()))),
            started: s.started(),
            ai: s.ai.clone(),
            need: s.need.clone(),
            projects: Vec::new(),
            restarted: 0,
            restart_ran: None,
            input: s.input,
            typed: s.typed,
        })
        .collect()
}

/// `text` without control, bidi and invisible characters, as the program's own message is cleaned.
fn plain(text: String) -> String {
    text.chars().filter(|&c| !(c.is_control() || crate::pty::ps::invisible(c))).collect()
}

/// Scan for `run` sessions every `poll`, or at once when `rescan` changes; each answer goes in `rows`, and `changed`
/// hears when it differs. With `sweeping` (where sweeps run), each pass sweeps the ended tabs too, one at a time.
#[allow(clippy::too_many_arguments)]
async fn ask_pty(
    dir: PathBuf,
    unread: Arc<Mutex<Unread>>,
    poll: Duration,
    rows: Arc<Mutex<Option<Vec<TermRow>>>>,
    changed: Arc<Notify>,
    mut rescan: tokio::sync::watch::Receiver<u64>,
    sweeping: Option<Arc<AtomicBool>>,
    seen: Seen,
    host: Host,
    (kept, restart, adopted): (kept::Kept, Arc<kept::Book>, adopt::Adopted),
    (risks, rounds): (risk::Risks, risk::Rounds),
    gate: Arc<gate::Gate>,
) {
    loop {
        if let Some(running) = sweeping.clone() {
            let d = dir.clone();
            tokio::task::spawn_blocking(move || sweep::sweep_once(&d, &running, sweep::close_tabs));
        }
        let (statuses, busy) = scan_pty(&dir, &seen).await;
        let mut got = pty_rows(&unread, &statuses, unix_now());
        mark_host(&mut got, &host);
        mark_kept(&mut got, &kept);
        mark_adopted(&mut got, &adopted);
        mark_restarted(&mut got, &statuses, &restart);
        risk::look(&rounds, &statuses, !busy, pty_id);
        mark_risk(&mut got, &risks, &rounds);
        gate.apply(&mut got);
        approve::mark_tiers(&mut got, &statuses, &gate);
        {
            let mut last = lock(&rows);
            if last.as_ref() != Some(&got) {
                *last = Some(got);
                changed.notify_one();
            }
        }
        tokio::select! {
            _ = tokio::time::sleep(poll) => {}
            _ = rescan.changed() => {}
        }
    }
}

/// When the sweeps after an `end` run, from the end's answer.
const SWEEP_AFTER_END: [Duration; 3] =
    [Duration::from_millis(1500), Duration::from_millis(3500), Duration::from_millis(6000)];

/// Whether the window may still come though the open failed with `e`: it is slow to start, or held up by a system dialog, and
/// once that is answered the window starts after all.
fn may_come(e: &str) -> bool {
    #[cfg(unix)]
    let held_up = launch::is_no_answer(e) || sysdialog::is_message(e);
    #[cfg(not(unix))]
    let held_up = false;
    held_up || e == NOT_STARTED || e == launch::START_TIMEOUT
}

/// The terminals in `restoring` (see [`Worker::restoring`]) at `now`. Those whose window did not come in time go.
fn starting(restoring: &mut HashMap<String, Option<Instant>>, now: Instant) -> HashMap<String, Start> {
    restoring.retain(|_, until| until.is_none_or(|t| now < t));
    restoring.iter().map(|(k, until)| (k.clone(), if until.is_some() { Start::MayCome } else { Start::UnderWay })).collect()
}

/// A change to the records broke off: some of it may be done.
const NOT_CHANGED: &str = "the records could not be changed";

/// How long a change to the records waits for the name lock. A holder has it for one scan and the binding of its socket.
const NAME_WAIT: Duration = Duration::from_secs(3);

/// How often a new window's `run` is looked for among the new endpoints (SF-261213-33: each look is of those only).
#[cfg(unix)]
const RUN_LOOK_EVERY: Duration = Duration::from_millis(25);

/// How often that look is a whole scan all the same, for a `run` whose endpoint path an ended one had.
#[cfg(unix)]
const WHOLE_SCAN_EVERY: Duration = Duration::from_secs(1);

/// How long a refused open looks for the prompt macOS said it would show (SF-261213-33).
#[cfg(unix)]
const PROMPT_LOOK: Duration = Duration::from_secs(2);

/// How long `open` waits for the window's `run` to appear.
const OPEN_WAIT: Duration = Duration::from_secs(10);

/// How long a `launch/*.command` file is kept when its window was not seen starting: a cold Terminal start with a
/// slow shell rc can take longer than `OPEN_WAIT`.
const LAUNCH_KEEP: Duration = Duration::from_secs(5 * 60);

/// Removes the `.command` files in `launch` last written more than `LAUNCH_KEEP` ago.
#[cfg_attr(not(unix), allow(dead_code))]
fn sweep_launch(launch: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(launch) else {
        return;
    };
    let now = SystemTime::now();
    for e in entries.flatten() {
        let p = e.path();
        if p.extension() != Some(std::ffi::OsStr::new("command")) {
            continue;
        }
        let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if age.is_some_and(|a| a > LAUNCH_KEEP) {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// 16 hex characters nobody could have guessed; not a session's key, which can be.
fn ticket() -> String {
    local::random16()
}

/// Write `body` to a new file only its owner can use.
#[cfg(unix)]
fn write_private(path: &std::path::Path, body: &str) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(path)?;
    f.write_all(body.as_bytes())
}

/// The shells on this machine now; none where they are not looked up yet.
fn installed_shells() -> Vec<Shell> {
    #[cfg(unix)]
    return shells::here();
    #[cfg(windows)]
    return shells::installed();
    #[cfg(not(any(unix, windows)))]
    Vec::new()
}

/// Read and drop whatever the other end sends, until it closes.
async fn closed<R: AsyncBufRead + Unpin>(r: &mut R) {
    while let Ok(b) = r.fill_buf().await {
        if b.is_empty() {
            return;
        }
        let n = b.len();
        r.consume(n);
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A list that fits in one line: when the sessions do not all fit, the ones at the end are left out.
fn fit(mut list: TermList) -> TermList {
    let terms = std::mem::take(&mut list.terms);
    // The line's newline, and a comma before every row but the first.
    let mut used = serde_json::to_string(&list).expect("a list always serializes").len() + 1;
    for r in terms {
        let n = serde_json::to_string(&r).expect("a row always serializes").len() + usize::from(!list.terms.is_empty());
        if used + n > MAX_LINE {
            break;
        }
        used += n;
        list.terms.push(r);
    }
    list
}

/// One line of at most `MAX_LINE` bytes with its newline: `Some(None)` for a line too long (read past, never held
/// whole), `None` when the connection ends first.
async fn read_line<R: AsyncBufRead + Unpin>(r: &mut R) -> Option<Option<Vec<u8>>> {
    let mut buf = Vec::new();
    let mut over = false;
    loop {
        let chunk = r.fill_buf().await.ok()?;
        if chunk.is_empty() {
            return None;
        }
        let (part, used, ends) = match chunk.iter().position(|&b| b == b'\n') {
            Some(i) => (&chunk[..i], i + 1, true),
            None => (chunk, chunk.len(), false),
        };
        if !over {
            if buf.len() + part.len() + 1 > MAX_LINE {
                over = true;
                buf = Vec::new();
            } else {
                buf.extend_from_slice(part);
            }
        }
        r.consume(used);
        if ends {
            return Some((!over).then_some(buf));
        }
    }
}

/// Whether `a` and `b` are the same bytes, in a time that does not depend on where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
        diff |= usize::from(x);
    }
    std::hint::black_box(diff) == 0
}

/// One JSON line, flushed.
async fn reply<W: AsyncWrite + Unpin>(w: &mut W, v: &Value) -> std::io::Result<()> {
    reply_line(w, serde_json::to_string(v).expect("a value always serializes")).await
}

/// The JSON `line`, flushed.
async fn reply_line<W: AsyncWrite + Unpin>(w: &mut W, mut line: String) -> std::io::Result<()> {
    line.push('\n');
    w.write_all(line.as_bytes()).await?;
    w.flush().await
}

/// One wire message, flushed.
async fn put<W: AsyncWrite + Unpin>(w: &mut W, m: &Out) -> std::io::Result<()> {
    w.write_all(proto::encode(m).as_bytes()).await?;
    w.flush().await
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_compare_whole() {
        assert!(same(b"abc", b"abc"));
        assert!(!same(b"abc", b"abd") && !same(b"abc", b"ab") && !same(b"ab", b"abc") && !same(b"", b"a"));
        assert!(!same(b"ab\0", b"ab"));
    }

    #[tokio::test]
    async fn inputs_send_activity_throttled() {
        let input = b"{\"t\":\"keys\",\"pane\":\"0\",\"keys\":[\"a\"]}\n{\"t\":\"keys\",\"pane\":\"0\",\"keys\":[\"b\"]}\n";
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let inputs = AtomicU64::new(0);
        let mut sink = Vec::new();
        to_run(&input[..], &mut sink, &inputs, &tx).await.unwrap();
        assert_eq!(inputs.load(Ordering::Relaxed), 2);
        assert_eq!(rx.try_recv().unwrap(), json!({"event": "activity"}));
        assert!(rx.try_recv().is_err(), "one activity event for two keys in a row");
    }

    #[tokio::test]
    async fn a_wheel_is_not_activity() {
        let input = b"{\"t\":\"wheel\",\"pane\":\"0\",\"x\":0,\"y\":0,\"lines\":3}\n";
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let inputs = AtomicU64::new(0);
        let mut sink = Vec::new();
        to_run(&input[..], &mut sink, &inputs, &tx).await.unwrap();
        assert_eq!(inputs.load(Ordering::Relaxed), 0);
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn lines_are_held_to_max_line() {
        let ok = vec![b'a'; MAX_LINE - 1];
        let long = vec![b'b'; MAX_LINE];
        let mut input = ok.clone();
        input.push(b'\n');
        input.extend_from_slice(&long);
        input.extend_from_slice(b"\nx\ny");
        let mut r = BufReader::with_capacity(16, &input[..]);
        assert_eq!(read_line(&mut r).await, Some(Some(ok)));
        assert_eq!(read_line(&mut r).await, Some(None));
        assert_eq!(read_line(&mut r).await, Some(Some(b"x".to_vec())));
        assert_eq!(read_line(&mut r).await, None);
    }

    /// Boot-resume spec §9: a terminal opened again on Windows is started bare; `--bare` only with `--restore`, never with `--enter`.
    #[test]
    fn win_run_args_carry_bare_only_with_restore() {
        let d = std::path::Path::new("D:\\t");
        let shell = "C:\\Program Files\\Git\\bin\\bash.exe";
        let bare = NewTerm { bare: true, enter: true, ..NewTerm::default() };
        let a = win_run_args(d, "tk", shell, None, Some("0123456789abcdef"), &bare);
        assert_eq!(a, ["run", "--dir", "D:\\t", "--ticket", "tk", "--restore", "0123456789abcdef", "--bare", "--", shell, "-l"]);
        let enter = NewTerm { enter: true, name: Some("w"), ..NewTerm::default() };
        let a = win_run_args(d, "tk", "pwsh.exe", Some(std::path::Path::new("C:\\w")), Some("0123456789abcdef"), &enter);
        assert_eq!(a, ["run", "--dir", "D:\\t", "--ticket", "tk", "--name", "w", "--restore", "0123456789abcdef", "--enter", "--cwd", "C:\\w", "--", "pwsh.exe"]);
        let a = win_run_args(d, "tk", "pwsh.exe", None, None, &bare);
        assert!(!a.iter().any(|w| w == "--bare" || w == "--enter"), "{a:?}");
    }

    /// The same on Windows itself, as `start_named` builds it there.
    #[cfg(windows)]
    #[test]
    fn a_window_opened_again_on_windows_is_bare() {
        let new = NewTerm { bare: true, background: true, ..NewTerm::default() };
        let a = win_run_args(std::path::Path::new("C:\\d"), "t", "pwsh.exe", None, Some("0123456789abcdef"), &new);
        assert!(a.windows(2).any(|w| w == ["0123456789abcdef", "--bare"]), "{a:?}");
    }

    #[test]
    fn boot_requests_parse() {
        assert!(matches!(serde_json::from_str(r#"{"op":"boot"}"#).unwrap(), Req::Boot));
        assert!(matches!(serde_json::from_str(r#"{"op":"boot_told","boot":5}"#).unwrap(), Req::BootTold { boot: 5 }));
        assert!(serde_json::from_str::<Req>(r#"{"op":"boot_told"}"#).is_err());
    }

    /// Boot-resume spec §3, §7.2: the first look after the machine started makes its list once, out of the snapshots and the
    /// Host terminals marked before; `boot` tells what came of each, `boot_told` is kept; a serve started again reads the list.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_boot_makes_its_list_once_and_tells_what_came_of_it() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let boot = || Some(unix_now() - 100);
        let w = Arc::new(worker_in(d.path(), Some(boot)));
        let dir = w.opts.pty_dir.clone();
        crate::pty::local::ensure_dirs(&dir).unwrap();
        let down = unix_now() - 110;
        let host = "term:pty:00000000000000f0";
        boot::note_host(&dir, host, down - 1000);
        let snap = |n: u64, cmd: Option<&str>, by: Option<&str>| crate::pty::saved::Snapshot {
            cmd: cmd.map(String::from),
            prog: cmd.map(|c| c.split(' ').next().unwrap().to_string()),
            by: by.map(|t| crate::by::By { dev: "d".into(), term: t.into(), name: "boss".into() }),
            end: Some(crate::pty::saved::End { how: "signal".into(), at: down, ..Default::default() }),
            ..snapshot(&format!("{n:016x}"), Some("/"), down)
        };
        for s in [snap(1, Some("workd x"), Some(host)), snap(2, Some("llmd serve"), None), snap(3, None, None), snap(0xf0, Some("claude"), None)] {
            crate::pty::saved::write(&dir, &s).unwrap();
        }
        assert_eq!(w.boot_reply().await, json!({"ok": true, "made": false}), "before the first look");
        w.restart_round().await;
        let v = w.boot_reply().await;
        let mut rows: Vec<(String, String)> =
            v["rows"].as_array().unwrap().iter().map(|r| (r["id"].as_str().unwrap().to_string(), r["kind"].as_str().unwrap().to_string())).collect();
        rows.sort();
        assert_eq!(rows, [("term:pty:0000000000000001".to_string(), "crew".to_string()), ("term:pty:0000000000000002".into(), "owner".into())], "{v}");
        assert_eq!((&v["host"]["old"], &v["host"]["new"], &v["done"], &v["told"]), (&json!(host), &Value::Null, &json!(false), &json!(false)), "{v}");
        assert!(v["rows"].as_array().unwrap().iter().all(|r| ["retry", "pending", "open"].contains(&r["state"].as_str().unwrap())), "{v}");
        assert_eq!(w.boot_told(1), json!({"error": "not found"}), "another start");
        assert_eq!(w.boot_told(v["boot"].as_u64().unwrap()), json!({"ok": true}));
        // Started again within the same start of the machine: the same list, told. One cleared meanwhile is not looked for.
        let cleared = crate::pty::saved::Snapshot { cleared: true, ..snap(2, Some("llmd serve"), None) };
        crate::pty::saved::write(&dir, &cleared).unwrap();
        let again = Arc::new(worker_in(d.path(), Some(boot)));
        again.restart_round().await;
        let v2 = again.boot_reply().await;
        assert_eq!((v2["told"].clone(), v2["rows"].as_array().unwrap().len()), (json!(true), 2), "{v2}");
        let state = |id: &str| v2["rows"].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap()["state"].clone();
        assert_eq!(state("term:pty:0000000000000002"), json!("gone"), "{v2}");
        assert_eq!(again.boot_ids().1, ["term:pty:0000000000000001".to_string()].into(), "only the crew is still looked for");
    }

    #[test]
    fn requests_parse() {
        let r: Req = serde_json::from_str(r#"{"op":"view","term":"term:pty:w","sid":7}"#).unwrap();
        assert!(matches!(r, Req::View { sid: Some(7), .. }));
        // Removed requests are bad requests now.
        assert!(matches!(serde_json::from_str(r#"{"op":"watch"}"#).unwrap(), Req::Watch));
        let r: Req = serde_json::from_str(r#"{"op":"rename","term":"term:pty:ab","name":"x"}"#).unwrap();
        assert!(matches!(r, Req::Rename { .. }));
        assert!(matches!(serde_json::from_str(r#"{"op":"ended"}"#).unwrap(), Req::Ended { parked: false, from: 0 }));
        let r: Req = serde_json::from_str(r#"{"op":"ended","parked":true,"from":3}"#).unwrap();
        assert!(matches!(r, Req::Ended { parked: true, from: 3 }), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"record","term":"x","from":5}"#).unwrap();
        assert!(matches!(r, Req::Record { ref term, from: 5, tail: None } if term == "x"), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"record","term":"x","tail":4096}"#).unwrap();
        assert!(matches!(r, Req::Record { from: 0, tail: Some(4096), .. }), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"record","term":"x"}"#).unwrap();
        assert!(matches!(r, Req::Record { from: 0, .. }), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"park","term":"x"}"#).unwrap();
        assert!(matches!(r, Req::Park { ref term, force: false } if term == "x"), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"park","term":"x","force":true}"#).unwrap();
        assert!(matches!(r, Req::Park { force: true, .. }), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"resume","term":"x"}"#).unwrap();
        assert!(matches!(r, Req::Resume { ref term, app: None } if term == "x"), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"resume","term":"x","app":"Terminal"}"#).unwrap();
        assert!(matches!(r, Req::Resume { app: Some(ref a), .. } if a == "Terminal"), "{r:?}");
        for bad in [
            r#"{"op":"nope"}"#,
            r#"{"op":"new","host":null,"command":["sh"],"cols":1,"rows":2}"#,
            r#"{"op":"open"}"#,
            r#"{"op":"record"}"#,
            r#""list""#,
            "{",
        ] {
            assert!(serde_json::from_str::<Req>(bad).is_err(), "{bad}");
        }
    }

    fn status_with(ps: Option<crate::pty::ps::Ps>) -> Status {
        Status {
            v: 1,
            name: "w".into(),
            command: "c".into(),
            cols: 80,
            rows: 24,
            activity: 1050,
            viewers: 0,
            pid: 7,
            ticket: None,
            key: None,
            ps,
            title: None,
            fg: None,
            cwd: None,
            shell: None,
            tty: None,
            term_program: None,
            input: 0,
            typed: None,
            reply: false,
            prompt: None,
            unhooked: false,
            start_ask: false,
            by: None,
            st: None,
            say: false,
            base: None,
            resume: false,
            answer: None,
            shown: None,
            nested: false,
            filled: None,
            first: None,
            started: 0,
            ai: None,
            need: None,
            first_in: None,
            ps_lost: None,
        }
    }

    #[test]
    fn rows_carry_resume_and_a_change_of_it_makes_a_new_row() {
        let (with, without) = (Status { resume: true, ..status_with(None) }, status_with(None));
        let u = Mutex::new(Unread::default());
        let (a, b) = (status_rows(&u, &[with], 1100), status_rows(&u, &[without], 1100));
        assert!(a[0].resume && !b[0].resume);
        // The watch pushes rows when they differ: a resume that comes or goes is enough.
        assert_ne!(a, b);
        let (a, b) = (serde_json::to_value(&a).unwrap(), serde_json::to_value(&b).unwrap());
        assert_eq!(a[0]["resume"], true);
        assert!(b[0].get("resume").is_none(), "{b}");
    }

    /// What it is for leaves the device masked once more, and without control characters; when it was opened goes as it is.
    #[test]
    fn rows_carry_first_masked_and_started() {
        let told = Status { first: Some("修 API_KEY=abc 的 bug\u{7}".into()), started: 100, ..status_with(None) };
        let rows = status_rows(&Mutex::new(Unread::default()), &[told, status_with(None)], 1100);
        assert_eq!((rows[0].first.as_deref(), rows[0].started), (Some("修 API_KEY=‹密钥› 的 bug"), 100));
        assert_eq!(rows[1].first, None);
        let j = serde_json::to_value(&rows).unwrap();
        assert!(j[1].get("first").is_none() && j[1].get("started").is_none(), "{j}");
    }

    /// The AI CLI in front and its model go out as they are; a row of another program has none, and a change of model is a new row.
    #[test]
    fn rows_carry_ai() {
        let ai = crate::pty::ai::Ai { prog: "claude".into(), model: Some("claude-opus-5-5".into()), effort: Some("high".into()) };
        let on = Status { fg: Some("claude".into()), ai: Some(ai.clone()), ..status_with(None) };
        let u = Mutex::new(Unread::default());
        let rows = status_rows(&u, &[on.clone(), status_with(None)], 1100);
        assert_eq!(rows[0].ai.as_ref(), Some(&ai));
        let j = serde_json::to_value(&rows).unwrap();
        assert_eq!(j[0]["ai"], json!({ "prog": "claude", "model": "claude-opus-5-5", "effort": "high" }));
        assert!(j[1].get("ai").is_none(), "{j}");
        let other = crate::pty::ai::Ai { model: Some("claude-sonnet-5-5".into()), ..ai };
        assert_ne!(rows, status_rows(&u, &[Status { ai: Some(other), ..on }, status_with(None)], 1100));
        // A holder of before says nothing of it.
        let old: Status = serde_json::from_value(json!({"v": 2, "name": "w", "command": "c", "cols": 80, "rows": 24, "activity": 0, "viewers": 0, "pid": 7})).unwrap();
        assert_eq!(old.ai, None);
    }

    #[test]
    fn rows_carry_need() {
        let on = Status { need: Some("codex 不行".into()), ..status_with(None) };
        let u = Mutex::new(Unread::default());
        let rows = status_rows(&u, &[on, status_with(None)], 1100);
        let j = serde_json::to_value(&rows).unwrap();
        assert_eq!(j[0]["need"], "codex 不行");
        assert!(j[1].get("need").is_none(), "{j}");
    }

    #[test]
    fn rows_carry_by_and_st() {
        let by = crate::by::By { dev: "d1".into(), term: "term:pty:ab".into(), name: "boss".into() };
        let st = crate::pty::st::St { state: "done".into(), seq: 3 };
        let opened = Status { by: Some(by.clone()), st: Some(st.clone()), ..status_with(None) };
        let rows = status_rows(&Mutex::new(Unread::default()), &[opened, status_with(None)], 1100);
        assert_eq!((rows[0].by.as_ref(), rows[0].st.as_ref()), (Some(&by), Some(&st)));
        let j = serde_json::to_value(&rows).unwrap();
        assert_eq!(j[0]["by"], json!({ "dev": "d1", "term": "term:pty:ab", "name": "boss" }));
        assert_eq!(j[0]["st"], json!({ "state": "done", "seq": 3 }));
        assert!(j[1].get("by").is_none() && j[1].get("st").is_none(), "{j}");
    }

    #[test]
    fn status_rows_tell_typed_0_from_no_typed() {
        let u = Mutex::new(Unread::default());
        let mut new = status_with(None);
        new.input = 1_020;
        new.typed = Some(0);
        // An old holder's status has no `typed` key at all.
        let mut old: serde_json::Value = serde_json::to_value(&new).unwrap();
        old.as_object_mut().unwrap().remove("typed");
        let old: Status = serde_json::from_value(old).unwrap();
        let j = serde_json::to_value(status_rows(&u, &[new, old], 1100)).unwrap();
        assert_eq!((&j[0]["typed"], &j[0]["input"]), (&json!(0), &json!(1_020)), "{j}");
        assert!(j[1].get("typed").is_none() && j[1]["input"] == 1_020, "{j}");
    }

    #[test]
    fn status_rows_carry_reply_bit() {
        let u = Mutex::new(Unread::default());
        let mut new = status_with(None);
        new.reply = true;
        // An old holder's status has no `reply` key at all.
        let mut old: serde_json::Value = serde_json::to_value(status_with(None)).unwrap();
        old.as_object_mut().unwrap().remove("reply");
        let old: Status = serde_json::from_value(old).unwrap();
        let rows = status_rows(&u, &[new, old], 1100);
        assert!(rows[0].reply && !rows[1].reply);
        let j = serde_json::to_value(&rows).unwrap();
        assert_eq!(j[0]["reply"], true);
        assert!(j[1].get("reply").is_none(), "{j}");
    }

    #[test]
    fn rows_carry_ps_and_unread_follows_it() {
        let ps = crate::pty::ps::Ps {
            state: "blocked".into(),
            kind: None,
            app: None,
            msg: None,
            progress: None,
            since: 0,
            stopped: 0,
            seq: 1,
            asked: None,
            ask: None,
            children: vec![],
            children_more: 0,
        };
        let unread = Mutex::new(Unread::new(1000));
        // Still moving (activity 1 s ago): the old rule says no, blocked says yes.
        let rows = pty_rows(&unread, &[status_with(Some(ps.clone())), status_with(None)], 1051);
        assert!(rows[0].unread && rows[0].ps.as_ref() == Some(&ps));
        assert!(!rows[1].unread && rows[1].ps.is_none());
        let json = serde_json::to_string(&rows[0]).unwrap();
        assert!(json.contains(r#""ps":{"state":"blocked""#), "{json}");
        assert!(!serde_json::to_string(&rows[1]).unwrap().contains("\"ps\""));
    }

    #[test]
    fn a_status_title_lands_in_the_row() {
        let unread = Mutex::new(Unread::new(1000));
        let mut st = status_with(None);
        st.title = Some("~/git/rapp".into());
        let rows = pty_rows(&unread, &[st, status_with(None)], 1051);
        assert_eq!(rows[0].title.as_deref(), Some("~/git/rapp"));
        assert!(serde_json::to_string(&rows[0]).unwrap().contains(r#""title":"~/git/rapp""#));
        assert!(!serde_json::to_string(&rows[1]).unwrap().contains("title"));
    }

    #[test]
    fn an_open_says_when_it_is_in_terminal_instead() {
        let st = |p: &str| Status { term_program: Some(p.into()), ..status_with(None) };
        assert_eq!(opened("Ghostty", &st("Apple_Terminal"))["instead_of"], "Ghostty");
        for (app, p) in [("Ghostty", "ghostty"), ("Terminal", "Apple_Terminal")] {
            let v = opened(app, &st(p));
            assert!(v["id"].is_string() && v.get("instead_of").is_none(), "{v}");
        }
    }

    #[test]
    fn clashing_titles_are_numbered_in_opening_order() {
        let unread = Mutex::new(Unread::new(1000));
        let st = |name: &str, pid: u32, title: Option<&str>| {
            let mut s = status_with(None);
            s.name = name.into();
            s.pid = pid;
            s.title = title.map(Into::into);
            s
        };
        // Listed by name (zsh-10 before zsh-2), opened by pid: zsh 30, zsh-2 10, zsh-10 20.
        let rows = pty_rows(
            &unread,
            &[
                st("zsh", 30, Some("~/git/rapp")),
                st("zsh-10", 20, Some("~/git/rapp")),
                st("zsh-2", 10, Some("~/git/rapp")),
                st("zsh-3", 40, Some("vim x")),
                st("zsh-4", 50, None),
            ],
            1051,
        );
        let shown: Vec<_> = rows.iter().map(|r| r.title.clone().unwrap_or_else(|| r.name.clone())).collect();
        assert_eq!(shown, ["~/git/rapp · 3", "~/git/rapp · 2", "~/git/rapp", "vim x", "zsh-4"]);
    }

    #[test]
    fn a_title_that_clashes_with_a_name_is_numbered_and_the_name_stays() {
        let unread = Mutex::new(Unread::new(1000));
        let mut named = status_with(None);
        named.name = "~/git/rapp".into();
        named.pid = 99;
        let mut titled = status_with(None);
        titled.name = "zsh".into();
        titled.pid = 1;
        titled.title = Some("~/git/rapp".into());
        let rows = pty_rows(&unread, &[named, titled], 1051);
        assert_eq!(rows[0].name, "~/git/rapp");
        assert_eq!(rows[0].title, None);
        assert_eq!(rows[1].title.as_deref(), Some("~/git/rapp · 2"));
    }

    #[test]
    fn a_long_list_is_cut_to_one_line() {
        let row = |i: usize| TermRow {
            id: format!("term:pty:{i}"),
            host: None,
            name: format!("{i}{}", "n".repeat(200)),
            command: "c".into(),
            panes: 1,
            attached: 0,
            activity: 0,
            dead: false,
            unread: false,
            ps: None,
            title: Some("t".repeat(64)),
            fg: None,
            shell: None,
            reply: false,
            by: None,
            st: None,
            resume: false,
            host_agent: false,
            keep: false,
            adopted: false,
            risk: false,
            external_round: false,
            card: None,
            tier: None,
            notes: vec![],
            first: None,
            started: 0,
            ai: None,
            need: None,
            projects: Vec::new(),
            restarted: 0,
            restart_ran: None,
            input: 0,
            typed: None,
        };
        let hosts =
            vec![HostRow { host: None, launchers: Vec::new(), ordered: None, shells: installed_shells(), saved: Vec::new(), records: None, stopped: Vec::new(), adopt: false, clean: false }];
        let list = TermList { terms: (0..1000).map(row).collect(), hosts };
        let cut = fit(list.clone());
        assert!(!cut.terms.is_empty() && cut.terms.len() < 1000);
        assert!(serde_json::to_string(&cut).unwrap().len() < MAX_LINE);
        assert_eq!(cut.terms[..], list.terms[..cut.terms.len()]);
        let small = TermList { terms: list.terms[..3].to_vec(), hosts: list.hosts.clone() };
        assert_eq!(fit(small.clone()), small);
    }

    fn shells_for_test() -> Vec<Shell> {
        let sh = |path: &str, default: bool| Shell { path: path.into(), name: path.rsplit('/').next().unwrap().into(), default };
        vec![sh("/bin/zsh", true), sh("/opt/my shells/fish", false)]
    }

    #[test]
    fn rows_carry_fg_and_shell() {
        let mut st = status_with(None);
        st.fg = Some("vim".into());
        st.shell = Some(false);
        let u = Mutex::new(Unread::new(1000));
        let rows = status_rows(&u, &[st, status_with(None)], 1100);
        assert_eq!((rows[0].fg.as_deref(), rows[0].shell), (Some("vim"), Some(false)));
        assert_eq!((rows[1].fg.as_deref(), rows[1].shell), (None, None));
        let v = serde_json::to_value(&rows[1]).unwrap();
        assert!(v.get("fg").is_none() && v.get("shell").is_none());
    }

    #[test]
    fn open_from_uses_source_shell() {
        let mut st = status_with(None);
        st.command = "/opt/my shells/fish -l".into();
        st.tty = Some("/dev/ttys004".into());
        let src = source_of(Some(&st), &shells_for_test());
        assert_eq!(src.shell.as_deref(), Some("/opt/my shells/fish"));
        assert_eq!(src.tty.as_deref(), Some("/dev/ttys004"));
        st.command = "/usr/bin/cat".into();
        assert_eq!(source_of(Some(&st), &shells_for_test()).shell, None);
        assert_eq!(source_of(None, &shells_for_test()), Source::default());
    }

    #[test]
    fn open_from_missing_cwd_falls_back() {
        let d = tempfile::tempdir().unwrap();
        let mut st = status_with(None);
        st.cwd = Some(d.path().to_string_lossy().into_owned());
        assert_eq!(source_of(Some(&st), &[]).cwd.as_deref(), Some(d.path()));
        let gone = d.path().to_path_buf();
        drop(d);
        st.cwd = Some(gone.to_string_lossy().into_owned());
        assert_eq!(source_of(Some(&st), &[]).cwd, None);
    }

    #[test]
    fn open_and_end_requests_parse() {
        let r: Req = serde_json::from_str(r#"{"op":"open","app":"Terminal"}"#).unwrap();
        assert!(matches!(r, Req::Open { from: None, .. }));
        let r: Req = serde_json::from_str(r#"{"op":"open","app":"Terminal","from":"term:pty:ab"}"#).unwrap();
        assert!(matches!(r, Req::Open { from: Some(_), .. }));
        assert!(matches!(serde_json::from_str(r#"{"op":"end","term":"x"}"#).unwrap(), Req::End { .. }));
    }

    #[test]
    fn req_parses_restore_forget_saved() {
        let r: Req = serde_json::from_str(r#"{"op":"restore"}"#).unwrap();
        assert!(matches!(r, Req::Restore { ref keys, app: None } if keys.is_empty()), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"restore","keys":["0123456789abcdef"],"app":"Terminal"}"#).unwrap();
        assert!(
            matches!(r, Req::Restore { ref keys, app: Some(ref a) } if keys == &["0123456789abcdef"] && a == "Terminal"),
            "{r:?}"
        );
        let r: Req = serde_json::from_str(r#"{"op":"forget"}"#).unwrap();
        assert!(matches!(r, Req::Forget { ref keys } if keys.is_empty()), "{r:?}");
        let r: Req = serde_json::from_str(r#"{"op":"forget","keys":["0123456789abcdef"]}"#).unwrap();
        assert!(matches!(r, Req::Forget { ref keys } if keys.len() == 1), "{r:?}");
        assert!(matches!(serde_json::from_str(r#"{"op":"saved"}"#).unwrap(), Req::Saved));
        let r: Req = serde_json::from_str(r#"{"op":"front","term":"term:pty:ab"}"#).unwrap();
        assert!(matches!(r, Req::Front { ref term } if term == "term:pty:ab"), "{r:?}");
        assert!(serde_json::from_str::<Req>(r#"{"op":"restore","keys":"x"}"#).is_err());
    }

    #[test]
    fn host_row_saved_is_optional() {
        let h = HostRow {
            host: None,
            launchers: vec!["Terminal".into()],
            ordered: None,
            shells: shells_for_test(),
            saved: Vec::new(),
            records: None,
            stopped: Vec::new(),
            adopt: false,
            clean: false,
        };
        let v = serde_json::to_value(&h).unwrap();
        assert!(v.get("saved").is_none() && v.get("ordered").is_none() && v.get("records").is_none(), "{v}");
        let old = r#"{"host":null,"launchers":["Terminal"],"shells":[{"name":"zsh","path":"/bin/zsh","default":true}]}"#;
        let back: HostRow = serde_json::from_str(old).unwrap();
        assert!(back.saved.is_empty());
        assert_eq!(back.launchers, ["Terminal"]);
        let row = SavedRow { key: "0123456789abcdef".into(), name: "t".into(), prog: None, saved: 5, boot: true, resume: false };
        let h = HostRow { saved: vec![row.clone()], records: Some(Tally { parked: 1, ended: 2 }), ..back };
        let v = serde_json::to_value(&h).unwrap();
        assert_eq!(v["saved"], json!([{"key": "0123456789abcdef", "name": "t", "saved": 5, "boot": true}]));
        assert_eq!(v["records"], json!({"parked": 1, "ended": 2}));
        let back: HostRow = serde_json::from_value(v).unwrap();
        assert_eq!((back.saved, back.records), (vec![row], h.records));
    }

    /// A worker on `dir`, with the test shells, a launcher that does nothing and `boot` for the boot time.
    fn worker_in(dir: &std::path::Path, boot: Option<fn() -> Option<u64>>) -> Worker {
        let mut opts = ServeOpts::new(dir.join("term.json"));
        opts.launch_with = Some(PathBuf::from("/usr/bin/true"));
        opts.shells_with = Some(Arc::new(shells_for_test));
        opts.boot_with = boot;
        Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0)
    }

    /// A worker on `dir` that finds the terminal apps `found` holds, and how often it looked.
    fn worker_finding(dir: &std::path::Path, recheck: Duration, found: Arc<Mutex<Vec<&'static str>>>) -> (Worker, Arc<AtomicU64>) {
        let looked = Arc::new(AtomicU64::new(0));
        let mut opts = ServeOpts::new(dir.join("term.json"));
        opts.shells_with = Some(Arc::new(shells_for_test));
        opts.recheck = recheck;
        let n = looked.clone();
        opts.launchers_with = Some(Arc::new(move || {
            n.fetch_add(1, Ordering::SeqCst);
            lock(&found).iter().map(|s| s.to_string()).collect()
        }));
        (Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0), looked)
    }

    #[tokio::test]
    async fn an_empty_here_keeps_the_device_heard() {
        let dir = tempfile::tempdir().unwrap();
        let w = worker_in(dir.path(), None);
        w.heard_here("");
        assert_eq!(*lock(&w.here), None);
        w.heard_here("d1");
        w.heard_here("");
        assert_eq!(lock(&w.here).as_deref(), Some("d1"));
    }

    #[tokio::test]
    async fn launchers_follow_term_json() {
        let d = tempfile::tempdir().unwrap();
        let found = Arc::new(Mutex::new(vec!["Terminal", "iTerm"]));
        let (w, _) = worker_finding(d.path(), Duration::from_secs(3600), found);
        let h = w.hosts(&[]).await.remove(0);
        assert_eq!((h.ordered, &h.launchers[..]), (Some(false), &["Terminal".to_string(), "iTerm".into()][..]));
        // Ghostty is not there (any more): the next one is the first.
        std::fs::write(d.path().join("term.json"), r#"{"apps":["Ghostty","iTerm","Terminal"]}"#).unwrap();
        let h = w.hosts(&[]).await.remove(0);
        assert_eq!((h.ordered, &h.launchers[..]), (Some(true), &["iTerm".to_string(), "Terminal".into()][..]));
        assert_eq!(w.first_app(&w.available_launchers().await).as_deref(), Some("iTerm"));
        // Halfway through being rewritten: as found, never an error.
        std::fs::write(d.path().join("term.json"), "{").unwrap();
        assert_eq!(w.available_launchers().await, ["Terminal", "iTerm"]);
    }

    #[tokio::test]
    async fn launchers_are_looked_up_again_after_recheck() {
        let d = tempfile::tempdir().unwrap();
        let found = Arc::new(Mutex::new(vec!["Terminal"]));
        let (w, looked) = worker_finding(d.path(), Duration::from_secs(3600), found.clone());
        w.available_launchers().await;
        lock(&found).push("Ghostty");
        assert_eq!(w.available_launchers().await, ["Terminal"]);
        assert_eq!(looked.load(Ordering::SeqCst), 1);
        let (w, looked) = worker_finding(d.path(), Duration::ZERO, found.clone());
        assert_eq!(w.available_launchers().await, ["Terminal", "Ghostty"]);
        lock(&found).push("iTerm");
        assert_eq!(w.available_launchers().await, ["Terminal", "Ghostty", "iTerm"]);
        assert_eq!(looked.load(Ordering::SeqCst), 2);
    }

    /// A lookup that hangs holds nobody up: the list as last found goes out at once, and only one lookup runs.
    #[tokio::test]
    async fn a_slow_lookup_holds_up_no_list_and_runs_once() {
        let d = tempfile::tempdir().unwrap();
        let found = Arc::new(Mutex::new(vec!["Terminal"]));
        let (w, looked) = worker_finding(d.path(), Duration::from_millis(1), found.clone());
        assert_eq!(w.available_launchers().await, ["Terminal"]);
        tokio::time::sleep(Duration::from_millis(5)).await;
        {
            let mut held = lock(&found);
            held.push("Ghostty");
            for _ in 0..3 {
                // The lookup waits for `found`, which is held here: this answers all the same.
                let now = futures_now(w.available_launchers()).expect("it waited for the lookup");
                assert_eq!(now, ["Terminal"]);
            }
        }
        let end = Instant::now() + Duration::from_secs(5);
        while w.available_launchers().await != ["Terminal", "Ghostty"] {
            assert!(Instant::now() < end, "the new one never showed");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(looked.load(Ordering::SeqCst) >= 2);
    }

    /// What `f` gives without waiting for anything; None when it would wait.
    fn futures_now<T>(f: impl Future<Output = T>) -> Option<T> {
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        match std::pin::pin!(f).poll(&mut cx) {
            std::task::Poll::Ready(v) => Some(v),
            std::task::Poll::Pending => None,
        }
    }

    fn snapshot(key: &str, cwd: Option<&str>, saved: u64) -> crate::pty::saved::Snapshot {
        crate::pty::saved::Snapshot {
            v: 1,
            key: key.into(),
            name: format!("n{}", &key[15..]),
            shell: "/bin/zsh".into(),
            cwd: cwd.map(Into::into),
            cmd: Some("vim /secret/notes.txt".into()),
            prog: Some("vim".into()),
            venv: Some("/secret/venv".into()),
            started: saved - 10,
            saved,
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn hosts_lists_restorable_without_cwd() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let now = unix_now();
        let (dead, live) = ("0123456789abcde1", "0123456789abcde2");
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot(dead, Some("/secret/dir"), now - 60)).unwrap();
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot(live, Some("/secret/dir"), now - 30)).unwrap();
        let mut st = status_with(None);
        st.key = Some(live.into());
        let hosts = w.hosts(&[st]).await;
        assert_eq!(hosts.len(), 1);
        assert_eq!(
            hosts[0].saved,
            [SavedRow { key: dead.into(), name: "n1".into(), prog: Some("vim".into()), saved: now - 60, boot: false, resume: false }]
        );
        let json = serde_json::to_string(&hosts).unwrap();
        assert!(!json.contains("secret") && !json.contains("venv") && !json.contains("cmd"), "{json}");
        // The live one's file is still there.
        assert!(crate::pty::saved::read(&w.opts.pty_dir, live).is_some());
    }

    /// Written as it is: `saved::write` waits for the disk, which takes long for thousands.
    fn put_snap(dir: &std::path::Path, s: &crate::pty::saved::Snapshot) {
        std::fs::create_dir_all(dir.join("saved")).unwrap();
        std::fs::write(crate::pty::saved::path(dir, &s.key), serde_json::to_vec(s).unwrap()).unwrap();
    }

    fn key_of(n: u64) -> String {
        format!("{n:016x}")
    }

    /// The record of one that ended `how` at `at`, with its directory and command.
    fn ended_snap(n: u64, how: &str, at: u64) -> crate::pty::saved::Snapshot {
        let end = crate::pty::saved::End { how: how.into(), at, state: Some("idle".into()), by: None, ..Default::default() };
        crate::pty::saved::Snapshot { end: Some(end), first: Some(format!("修 {n}")), ..snapshot(&key_of(n), Some("/secret/dir"), at) }
    }

    /// Three put away (1, 2, 3) and two ended (4, 5), the higher the later.
    fn three_parked_two_ended(dir: &std::path::Path, now: u64) {
        for (n, how) in [(1, "parked"), (2, "parked"), (3, "parked"), (4, "exited"), (5, "ended")] {
            put_snap(dir, &ended_snap(n, how, now - 100 + n));
        }
    }

    fn row_keys(v: &Value) -> Vec<String> {
        v["rows"].as_array().unwrap().iter().map(|r| r["key"].as_str().unwrap().to_string()).collect()
    }

    #[tokio::test]
    async fn ended_rows_split_parked_and_page() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let (dir, now) = (w.opts.pty_dir.clone(), unix_now());
        three_parked_two_ended(&dir, now);
        let parked = w.ended_rows(true, 0).await;
        assert_eq!((&parked["ok"], row_keys(&parked)), (&json!(true), [3, 2, 1].map(key_of).to_vec()));
        assert!(parked.get("next").is_none(), "{parked}");
        let rest = w.ended_rows(false, 0).await;
        assert_eq!(row_keys(&rest), [5, 4].map(key_of));
        assert!(rest.get("next").is_none(), "{rest}");
        assert!(!rest.to_string().contains("/secret"), "{rest}");
        // Thousands, each with a long first line.
        for n in 100..2100 {
            put_snap(&dir, &crate::pty::saved::Snapshot { first: Some("修".repeat(80)), ..ended_snap(n, "exited", now - 10_000 - n) });
        }
        let (mut all, mut from, mut pages) = (Vec::new(), 0, 0);
        loop {
            let page = w.ended_rows(false, from).await;
            let size = serde_json::to_string(&page).unwrap().len();
            assert!(size <= 60_000, "{size}");
            all.extend(row_keys(&page));
            pages += 1;
            let Some(next) = page.get("next") else { break };
            from = next.as_u64().unwrap();
        }
        assert!(pages > 2, "{pages}");
        let want: Vec<String> = Index::default()
            .ended(&dir, &HashSet::new(), None)
            .into_iter()
            .filter(|s| s.end.as_ref().is_none_or(|e| e.how != "parked"))
            .map(|s| s.key)
            .collect();
        assert_eq!(want.len(), 2002);
        assert_eq!(all, want);
    }

    #[tokio::test]
    async fn hosts_have_the_tally() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        three_parked_two_ended(&w.opts.pty_dir, unix_now());
        let list = w.list().await;
        let tally = crate::pty::records::Tally { parked: 3, ended: 2 };
        assert_eq!(list.hosts[0].records, crate::pty::records::HISTORY.then_some(tally));
    }

    #[tokio::test]
    async fn a_record_for_another_device() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let dir = w.opts.pty_dir.clone();
        let argv = ["claude", "--resume", "0b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4"].map(String::from).to_vec();
        let convo = crate::pty::saved::Convo { prog: "claude".into(), how: "id".into(), value: "0b5c1d2e".into() };
        let resume = crate::pty::saved::Resume::of(&argv, Some("/secret/dir"), 5);
        let s = crate::pty::saved::Snapshot { convo: Some(convo), resume, ..ended_snap(1, "exited", unix_now() - 60) };
        put_snap(&dir, &s);
        let lines = [
            json!({"t": "open", "at": 1}),
            json!({"t": "in", "at": 2, "src": "text", "text": "修 API_KEY=abc123 的 bug"}),
            json!({"t": "stop", "at": 3, "state": "idle", "seq": 1, "text": "done"}),
        ];
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        std::fs::write(crate::pty::hist::path(&dir, &key_of(1)), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        let id = format!("term:pty:{}", key_of(1));
        let v = w.record_for_peer(&id, 0, None).await;
        assert_eq!((&v["ok"], &v["term"], &v["live"]), (&json!(true), &json!(id), &json!(false)), "{v}");
        let row = v["row"].as_object().unwrap();
        assert!(["cwd", "cmd", "convo", "resume", "venv"].iter().all(|k| !row.contains_key(*k)), "{v}");
        assert_eq!((&row["how"], &row["first"]), (&json!("exited"), &json!("修 1")));
        assert!(!v.to_string().contains("/secret") && !v.to_string().contains("0b5c1d2e"), "{v}");
        // What the user said leaves the device masked once more.
        let mut want = lines.to_vec();
        want[1]["text"] = json!("修 API_KEY=‹密钥› 的 bug");
        assert_eq!(v["lines"], json!(want));
        assert!(v.get("next").is_none(), "{v}");
        assert_eq!(w.record_for_peer(&key_of(1), 0, None).await, v);
        for t in ["n1", "term:pty:0000000000000009", "0000000000000009", "../x"] {
            assert_eq!(w.record_for_peer(t, 0, None).await, json!({"error": "not found"}), "{t}");
        }
    }

    /// With `tail` the page holds the last whole lines of about that many bytes, and says where it begins.
    #[tokio::test]
    async fn record_tail_starts_at_a_whole_line() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let dir = w.opts.pty_dir.clone();
        put_snap(&dir, &ended_snap(1, "exited", unix_now() - 60));
        let lines: Vec<String> = (0..10).map(|n| format!("{}\n", json!({"t": "in", "at": n, "src": "text", "text": "abcdefgh"}))).collect();
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        std::fs::write(crate::pty::hist::path(&dir, &key_of(1)), lines.concat()).unwrap();
        let last3: usize = lines[7..].iter().map(String::len).sum();
        let v = w.record_for_peer(&key_of(1), 0, Some(last3 as u64 - 5)).await;
        let at: Vec<u64> = v["lines"].as_array().unwrap().iter().map(|l| l["at"].as_u64().unwrap()).collect();
        assert_eq!(at, [8, 9], "{v}");
        assert_eq!(v["tail"], json!(true));
        let total: usize = lines.iter().map(String::len).sum();
        assert_eq!(v["from"], json!((total - last3 + 5) as u64));
        assert!(v.get("next").is_none(), "{v}");
        // More than the file is all of it.
        let v = w.record_for_peer(&key_of(1), 0, Some(1 << 20)).await;
        assert_eq!(v["lines"].as_array().unwrap().len(), 10, "{v}");
        assert_eq!(v["from"], json!(0));
        // Without it, no word of it.
        assert!(w.record_for_peer(&key_of(1), 0, None).await.get("tail").is_none());
    }

    /// Puts the record of `n` into the archive, as one past the newest 5000 goes.
    fn shelve(dir: &std::path::Path, n: u64) {
        let s = crate::pty::saved::read(dir, &key_of(n)).unwrap();
        crate::pty::archive::put(dir, &s).unwrap();
        let _ = crate::pty::hist::remove(dir, &key_of(n));
        std::fs::remove_file(crate::pty::saved::path(dir, &key_of(n))).unwrap();
    }

    /// One in the archive is listed, shown, found by its name and paged as before (term-archive spec §2.4).
    #[tokio::test]
    async fn a_record_in_the_archive_is_found_as_before() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let dir = w.opts.pty_dir.clone();
        let now = unix_now();
        three_parked_two_ended(&dir, now);
        put_snap(&dir, &crate::pty::saved::Snapshot { name: "old one".into(), ..ended_snap(9, "exited", now - 5000) });
        let lines: Vec<String> = (0..10).map(|n| format!("{}\n", json!({"t": "in", "at": n, "src": "text", "text": "abcdefgh"}))).collect();
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        std::fs::write(crate::pty::hist::path(&dir, &key_of(9)), lines.concat()).unwrap();
        let before = (w.show(&key_of(9), 0).await, w.record_for_peer(&key_of(9), 0, None).await);
        let tail_before = w.record_for_peer(&key_of(9), 0, Some(100)).await;
        shelve(&dir, 9);
        // `hist`: last, marked, and the archive told.
        let hist: Value = serde_json::from_str(&w.hist().await).unwrap();
        let rows = hist["hist"].as_array().unwrap();
        assert_eq!((rows.len(), &rows[5]["key"], &rows[5]["archived"]), (6, &json!(key_of(9)), &json!(true)), "{hist}");
        assert!(rows[..5].iter().all(|r| r.get("archived").is_none()), "{hist}");
        assert_eq!((&hist["archive"]["n"], &hist["archive"]["max"]), (&json!(1), &json!(crate::pty::archive::MAX_BYTES)));
        assert!(hist["archive"]["bytes"].as_u64().unwrap() > 0);
        // `show`, by its key and by its name: the same, but that it says it is in the archive.
        let mut shown: Value = serde_json::from_str(&w.show(&key_of(9), 0).await).unwrap();
        assert_eq!(shown["snap"]["archived"], json!(true));
        shown["snap"].as_object_mut().unwrap().remove("archived");
        assert_eq!(shown, serde_json::from_str::<Value>(&before.0).unwrap());
        let by_name: Value = serde_json::from_str(&w.show("old one", 0).await).unwrap();
        assert_eq!(by_name["term"], shown["term"]);
        // Another device's record, its tail too, and the list.
        let mut peer = w.record_for_peer(&key_of(9), 0, None).await;
        assert_eq!(peer["row"]["archived"], json!(true));
        peer["row"].as_object_mut().unwrap().remove("archived");
        assert_eq!(peer, before.1);
        let mut tail = w.record_for_peer(&key_of(9), 0, Some(100)).await;
        tail["row"].as_object_mut().unwrap().remove("archived");
        assert_eq!(tail, tail_before);
        let rest = w.ended_rows(false, 0).await;
        assert_eq!(row_keys(&rest), [5, 4, 9].map(key_of));
        // A page past its end, as for a file.
        let past: Value = serde_json::from_str(&w.show(&key_of(9), 1 << 20).await).unwrap();
        assert_eq!((&past["ok"], &past["lines"]), (&json!(true), &json!([])));
    }

    /// Masking makes a page longer than it was in the file: what does not fit any more comes on the next one.
    #[tokio::test]
    async fn a_record_page_for_another_device_fits_its_line() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let dir = w.opts.pty_dir.clone();
        put_snap(&dir, &ended_snap(1, "exited", unix_now() - 60));
        let line = |n: usize| json!({"t": "in", "at": n, "src": "text", "text": "key=a ".repeat(200)});
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        std::fs::write(crate::pty::hist::path(&dir, &key_of(1)), (0..150).map(|n| format!("{}\n", line(n))).collect::<String>()).unwrap();
        let masked = "key=‹密钥› ".repeat(200);
        let (mut got, mut from, mut pages) = (Vec::new(), 0, 0);
        loop {
            let v = w.record_for_peer(&key_of(1), from, None).await;
            let size = serde_json::to_string(&v).unwrap().len();
            assert!(size <= 60_000, "{size}");
            let lines = v["lines"].as_array().unwrap();
            assert!(!lines.is_empty() && lines.iter().all(|l| l["text"] == masked), "{from}");
            got.extend(lines.iter().map(|l| l["at"].as_u64().unwrap()));
            pages += 1;
            let Some(next) = v.get("next") else { break };
            from = next.as_u64().unwrap();
        }
        assert!(pages > 4, "{pages}");
        assert_eq!(got, (0..150).collect::<Vec<u64>>());
    }

    /// A snapshot that can be taken up again with a command nobody may see.
    fn snapshot_with_resume(key: &str, saved: u64) -> crate::pty::saved::Snapshot {
        let argv = ["claude", "--resume", "0b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4"].map(String::from).to_vec();
        let resume = crate::pty::saved::Resume::of(&argv, Some("/secret/dir"), 5).expect("a command that may be kept");
        crate::pty::saved::Snapshot { resume: Some(resume), ..snapshot(key, Some("/secret/dir"), saved) }
    }

    #[tokio::test]
    async fn the_lists_of_restorable_terminals_say_whether_one_can_resume() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let now = unix_now();
        let (with, without) = ("0123456789abcde1", "0123456789abcde2");
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot_with_resume(with, now - 60)).unwrap();
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot(without, Some("/secret/dir"), now - 30)).unwrap();
        let saved = w.hosts(&[]).await.remove(0).saved;
        assert_eq!(saved.iter().map(|s| (s.key.as_str(), s.resume)).collect::<Vec<_>>(), [(with, true), (without, false)]);
        let json = serde_json::to_value(&saved).unwrap();
        assert_eq!(json[0]["resume"], true);
        assert!(json[1].get("resume").is_none(), "{json}");
        let local = w.saved_local().await;
        assert_eq!(local[0]["resume"], true);
        assert!(local[1].get("resume").is_none(), "{local:?}");
        // Whether, never what.
        for text in [json.to_string(), serde_json::to_string(&local).unwrap()] {
            assert!(!text.contains("argv") && !text.contains("0b5c1d2e"), "{text}");
        }
    }

    #[tokio::test]
    async fn the_lists_of_saved_terminals_drop_control_and_invisible_characters() {
        let d = tempfile::tempdir().unwrap();
        let w = worker_in(d.path(), None);
        let s = crate::pty::saved::Snapshot {
            cmd: Some("ec\x1b[31mho\u{202e} \u{200b}hi\n".into()),
            prog: Some("v\u{7}i\u{feff}m".into()),
            ..snapshot("0123456789abcde1", None, unix_now() - 5)
        };
        crate::pty::saved::write(&w.opts.pty_dir, &s).unwrap();
        let local = w.saved_local().await;
        assert_eq!((&local[0]["cmd"], &local[0]["prog"]), (&json!("ec[31mho hi"), &json!("vim")), "{local:?}");
        assert_eq!(w.hosts(&[]).await[0].saved[0].prog.as_deref(), Some("vim"));
    }

    /// Nobody knows how far it came.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_change_that_panics_is_not_done() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let w = worker_in(d.path(), None);
        let r = w.change_records(false, |_, _, _, _| -> usize { panic!("for the test") }).await;
        assert_eq!(r, Err("the records could not be changed"));
        // It is in nobody's way afterwards.
        assert_eq!(w.change_records(true, |_, _, _, _| 7).await, Ok(7));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_busy_live_holder_is_not_pruned_offered_or_restored() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let w = worker_in(d.path(), Some(|| Some(1)));
        let now = unix_now();
        // A holder (this process) whose socket takes connections but never answers: busy, so no scan lists it.
        let sock = crate::pty::local::socket_path(&w.opts.pty_dir, std::process::id()).unwrap();
        std::fs::create_dir_all(sock.parent().unwrap()).unwrap();
        let _busy = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let k = "0123456789abcde0";
        let held = crate::pty::saved::Snapshot { pid: Some(std::process::id()), ..snapshot(k, None, now - 40 * 86_400) };
        crate::pty::saved::write(&w.opts.pty_dir, &held).unwrap();
        for i in 1..=50u64 {
            crate::pty::saved::write(&w.opts.pty_dir, &snapshot(&format!("{:016x}", 0x100 + i), None, now - i)).unwrap();
        }
        let live = w.pty_statuses().await;
        assert!(live.iter().all(|s| s.key.as_deref() != Some(k)), "it is busy: no scan lists it");
        let hosts = w.hosts(&live).await;
        assert_eq!(hosts[0].saved.len(), 50);
        assert!(hosts[0].saved.iter().all(|s| s.key != k), "not offered");
        assert_eq!(crate::pty::saved::read(&w.opts.pty_dir, k), Some(held.clone()), "neither 30 days nor 50 prune it");
        let (ids, _, err) = w.restore(&[k.to_string()], None, std::future::pending()).await;
        assert_eq!((ids, err), (Vec::<String>::new(), None), "no second holder");
        assert!(crate::pty::saved::read(&w.opts.pty_dir, k).is_some());
    }

    #[tokio::test]
    async fn boot_flag_from_boot_time() {
        let d = tempfile::tempdir().unwrap();
        let now = unix_now();
        let (before, after) = ("0123456789abcde1", "0123456789abcde2");
        let w = worker_in(d.path(), Some(|| Some(unix_now() - 500)));
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot(before, None, now - 1000)).unwrap();
        crate::pty::saved::write(&w.opts.pty_dir, &snapshot(after, None, now - 10)).unwrap();
        let boot: Vec<_> = w.hosts(&[]).await[0].saved.iter().map(|s| (s.key.clone(), s.boot)).collect();
        assert_eq!(boot, [(before.to_string(), true), (after.to_string(), false)]);
        // The boot time unknown: none is from before it.
        let w = worker_in(d.path(), Some(|| None));
        assert!(w.hosts(&[]).await[0].saved.iter().all(|s| !s.boot));
    }

    #[test]
    fn a_window_that_may_come_is_waited_for_a_while() {
        let now = Instant::now();
        let at = |secs| now + Duration::from_secs(secs);
        let mut r: HashMap<String, Option<Instant>> = [("a".into(), None), ("b".into(), Some(at(5))), ("c".into(), Some(at(9)))].into();
        let of = |l: &[(&str, Start)]| l.iter().map(|(k, s)| (k.to_string(), *s)).collect::<HashMap<_, _>>();
        assert_eq!(starting(&mut r, now), of(&[("a", Start::UnderWay), ("b", Start::MayCome), ("c", Start::MayCome)]));
        assert_eq!(starting(&mut r, at(5)), of(&[("a", Start::UnderWay), ("c", Start::MayCome)]));
        assert_eq!(starting(&mut r, at(9)), of(&[("a", Start::UnderWay)]));
        assert!(may_come(NOT_STARTED) && may_come(launch::START_TIMEOUT) && !may_come(NO_SHELL));
    }

    #[test]
    fn tickets_are_not_keys() {
        let tickets: HashSet<String> = (0..1000).map(|_| ticket()).collect();
        assert_eq!(tickets.len(), 1000);
        for t in &tickets {
            assert!(t.len() == 16 && t.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')), "{t}");
        }
    }

    #[test]
    fn the_sweep_removes_old_command_files_and_keeps_fresh_ones() {
        let d = tempfile::tempdir().unwrap();
        let aged = |name: &str, age: Duration| {
            let f = std::fs::File::create(d.path().join(name)).unwrap();
            f.set_modified(SystemTime::now() - age).unwrap();
        };
        aged("old.command", Duration::from_secs(6 * 60));
        aged("fresh.command", Duration::from_secs(60));
        aged("old.txt", Duration::from_secs(6 * 60));
        sweep_launch(d.path());
        let mut left: Vec<String> =
            std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, ["fresh.command", "old.txt"]);
    }

    /// SF-261217-04: which projects a terminal's directory is in.
    #[test]
    fn projects_at_takes_the_deepest_directory_that_holds_it() {
        // A path from the root is absolute on Windows only with a drive: "/a" there becomes "C:/a".
        let abs = |p: &str| if cfg!(windows) && p.starts_with('/') { format!("C:{p}") } else { p.to_string() };
        let d = |id: &str, p: &str| (id.to_string(), PathBuf::from(abs(p)));
        let dirs = [d("rapp", "/Users/b/git/rapp"), d("sub", "/Users/b/git/rapp/website"), d("twin", "/Users/b/git/rapp"), d("x", "/Users/b/git/rapp2")];
        let at = |c: &str| projects_at(std::path::Path::new(&abs(c)), &dirs);
        assert_eq!(at("/Users/b/git/rapp"), ["rapp", "twin"], "the repo itself, both projects that share it");
        assert_eq!(at("/Users/b/git/rapp/.worktrees/sf/rust"), ["rapp", "twin"], "below it, a worktree too");
        assert_eq!(at("/Users/b/git/rapp/website/src"), ["sub"], "the deeper one only");
        assert_eq!(at("/Users/b/git/rapp2/a"), ["x"], "a name that only begins the same is not below");
        assert!(at("/Users/b/git").is_empty(), "above it");
        assert!(at("/tmp").is_empty(), "elsewhere");
        assert!(at("git/rapp").is_empty(), "relative");
        assert!(projects_at(std::path::Path::new(&abs("/a/b")), &[d("r", "a")]).is_empty(), "a relative record");
        assert_eq!(projects_at(std::path::Path::new(&abs("/a/b")), &[d("r", "/a"), d("r", "/a/")]), ["r"], "each once");
    }

    #[test]
    #[cfg(feature = "full")]
    fn mark_projects_reads_the_context_record() {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("repo");
        std::fs::create_dir_all(repo.join("sub")).unwrap();
        let mut table = std::collections::BTreeMap::new();
        table.insert("p1".to_string(), rapp_ctx::local::Here { dir: repo.display().to_string(), repo: "git@h:a/b.git".into() });
        let status = |pid: u32, cwd: Option<PathBuf>| Status { pid, key: Some(format!("k{pid}")), cwd: cwd.map(|c| c.display().to_string()), ..status_with(None) };
        let statuses = [status(1, Some(repo.join("sub"))), status(2, Some(root.path().to_path_buf())), status(3, None)];
        let u = Mutex::new(Unread::default());
        let fresh = || status_rows(&u, &statuses, 1100);
        // No record yet, and no data root: nothing.
        let mut rows = fresh();
        mark_projects(&mut rows, &statuses, Some(root.path()));
        assert!(rows.iter().all(|r| r.projects.is_empty()));
        rapp_ctx::local::save_local(root.path(), &table).unwrap();
        let mut rows = fresh();
        mark_projects(&mut rows, &statuses, None);
        assert!(rows.iter().all(|r| r.projects.is_empty()));
        let mut rows = fresh();
        mark_projects(&mut rows, &statuses, Some(root.path()));
        let got: Vec<_> = rows.iter().map(|r| r.projects.clone()).collect();
        assert_eq!(got, [vec!["p1".to_string()], vec![], vec![]]);
        // Ids only on the wire, never the directory; none at all when empty.
        let j = serde_json::to_value(&rows).unwrap();
        assert_eq!(j[0]["projects"], json!(["p1"]));
        assert!(j[1].get("projects").is_none(), "{j}");
        assert!(!j.to_string().contains(&repo.display().to_string()), "{j}");
    }
}
