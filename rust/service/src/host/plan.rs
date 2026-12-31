//! What the Host component does next (spec 2026-12-07, 判断 and 时间): its settings, and a decision made from the
//! terminals seen and what is remembered. No IO; every time is in Unix seconds. The lines to send come from the Host's
//! scheduled jobs (cron spec 2026-12-10): `Mem::lines`, filled by the component; `say` is only read, to be made a job.

use rapp_term::id::session_name;
use rapp_term::pty::fg::same_prog;
use rapp_term::pty::{input_box, launch, sysdialog};
use rapp_term::serve::commands::code;
use crate::components::Why;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};

// Shown as the component's reason.
pub const NO_DIR: &str = "Host 的目录不见了";
pub const NO_DESKTOP: &str = "桌面没有登录，开不出终端窗口";
pub const ASKING: &str = "系统在问能不能控制终端，到这台电脑上点「允许」";
pub const NOT_ON_SCREEN: &str = "这台电脑的屏幕上不是这个账户，系统没法问授权；先在这台电脑上登录这个账户";
pub const DIALOG: &str = "这台电脑上弹出了系统的询问，去看一下";
pub const DENIED: &str = "系统不让 rApp 控制终端，到「系统设置 › 隐私与安全性 › 自动化」里打开";
pub const UNCLEAR: &str = "有终端没有应答，看不清 Host 在不在，先不开新的";
pub const OTHER_PROGRAM: &str = "叫这个名字的终端里在跑别的程序";
pub const SAME_NAME: &str = "有不止一个终端叫这个名字";
pub const OTHER_HOST: &str = "有不止一个终端叫这个名字，Host 只用标着 Host 的那个，别的没动";
pub const LINE_NOT_EMPTY: &str = "命令行里有没执行的字，或者看不清是不是空的，Host 没启动";
pub const OLD_TERMINAL: &str = "这个终端是旧版本开的，关掉它就会重新开一个";
pub const STARTS_FAILED: &str = "启动命令连续 3 次没能跑起来，10 分钟后再试";
pub const NO_STATUS: &str = "看不到 Host 的状态，定时任务的话先不送";
pub const UNSENT_INPUT: &str = "Host 的输入框里有没发出去的字，定时任务的话先停了";
pub const TERM_OFF: &str = "文字终端没有打开";

/// `w`, one of the reasons above, with its code (i18n spec §2.3): `comp_` and the reason's name. Words that are none of
/// them have no code.
pub fn said(w: &'static str) -> Why {
    let c = match w {
        NO_DIR => "comp_no_dir",
        NO_DESKTOP => "comp_no_desktop",
        ASKING => "comp_asking",
        NOT_ON_SCREEN => "comp_not_on_screen",
        DIALOG => "comp_dialog",
        DENIED => "comp_denied",
        UNCLEAR => "comp_unclear",
        OTHER_PROGRAM => "comp_other_program",
        SAME_NAME => "comp_same_name",
        OTHER_HOST => "comp_other_host",
        LINE_NOT_EMPTY => "comp_line_not_empty",
        OLD_TERMINAL => "comp_old_terminal",
        STARTS_FAILED => "comp_starts_failed",
        NO_STATUS => "comp_no_status",
        UNSENT_INPUT => "comp_unsent_input",
        TERM_OFF => "comp_term_off",
        _ => return Why::from(w),
    };
    Why::coded(c, json!({}), w)
}

/// The terminal window did not open; tried again in `wait` seconds: `comp_open_failed_min` / `comp_open_failed_sec`
/// with `n` of them, as [`span`] says it.
fn open_failed(wait: u64) -> Why {
    let (c, n) = if minutes(wait) { ("comp_open_failed_min", wait / 60) } else { ("comp_open_failed_sec", wait) };
    Why::coded(c, json!({"n": n}), format!("终端窗口没有开出来，{}后再试", span(wait)))
}

/// The component's settings. No `Debug`: the directory and the start command must not reach a log.
pub struct HostCfg {
    /// Empty when the settings name none and there is no default: it counts as one that is not there.
    pub dir: PathBuf,
    /// The program, then its arguments.
    pub start: Vec<String>,
    /// The terminal's name.
    pub name: String,
    /// The line of the settings of before (cron spec §7): made the job `say` by the component, never sent from here.
    pub say: Option<Say>,
    /// Whether the component runs the patrol of `rapp-host.json` in the Host's directory, and wakes the Host when there is
    /// something to judge (host-cli spec §8).
    pub patrol: bool,
}

/// A line the Host was sent now and again (`say` of the settings), before the Host had scheduled jobs.
pub struct Say {
    /// Seconds between two.
    pub every: u64,
    /// Sent with Return.
    pub text: String,
}

impl Say {
    /// Reads `say`; null is none. The error repeats nothing from `v`.
    fn parse(v: &Value, minute: u64) -> Result<Option<Say>, String> {
        if v.is_null() {
            return Ok(None);
        }
        let o = v.as_object().ok_or("say must be an object with every_minutes and text")?;
        if o.keys().any(|k| !["every_minutes", "text"].contains(&k.as_str())) {
            return Err("say has an unknown field: it takes every_minutes and text".into());
        }
        let every = o.get("every_minutes").and_then(Value::as_u64).filter(|n| *n >= 1);
        let every = every.ok_or("say.every_minutes must be a whole number, 1 or more")?;
        let text = o.get("text").and_then(Value::as_str).ok_or("say.text must be text")?;
        if text.is_empty() || text.len() > SAY_MAX || text.chars().any(char::is_control) {
            return Err(format!("say.text must be 1 to {SAY_MAX} bytes, without control characters"));
        }
        Ok(Some(Say { every: every.saturating_mul(minute), text: text.into() }))
    }
}

/// The longest `say.text`, in bytes: what rapp-term takes in one reply.
pub const SAY_MAX: usize = rapp_term::pty::reply::MAX_TEXT;

/// Settings of version 1, refused in new ones.
const GONE_PATROL: &str = r#"patrol_minutes is gone: write say instead, as "say": {"every_minutes": 15, "text": "..."}"#;
const GONE_BLOCKED: &str = "blocked_minutes is gone: the reminder at a question was removed; a question shows under 需要你 as any terminal's does";

/// The longest start line, in bytes: rapp-term takes a request of one short line.
const LINE_MAX: usize = 2000;

impl HostCfg {
    /// Checks and reads settings given whole, all but whether `dir` is there; Null is every default. An empty
    /// `default_dir` is none. `minute` is how many seconds one lasts. The error repeats nothing from `v`: it goes to
    /// the log.
    pub fn parse(v: &Value, default_dir: &Path, minute: u64) -> Result<HostCfg, String> {
        let mut c = HostCfg {
            dir: default_dir.to_path_buf(),
            start: vec!["claude".into()],
            name: "host".into(),
            say: None,
            patrol: false,
        };
        let none = serde_json::Map::new();
        let fields = if v.is_null() { &none } else { v.as_object().ok_or("settings must be an object")? };
        for (k, v) in fields {
            match k.as_str() {
                "dir" => c.dir = v.as_str().ok_or("dir must be text")?.into(),
                "start" => {
                    let words = v.as_array().and_then(|a| a.iter().map(|w| w.as_str().map(String::from)).collect());
                    c.start = words.ok_or("start must be a list of texts")?;
                }
                "name" => c.name = v.as_str().ok_or("name must be text")?.into(),
                "say" => c.say = Say::parse(v, minute)?,
                "patrol" => c.patrol = v.as_bool().ok_or("patrol must be true or false")?,
                "patrol_minutes" => return Err(GONE_PATROL.into()),
                "blocked_minutes" => return Err(GONE_BLOCKED.into()),
                _ => return Err("unknown setting".into()),
            }
        }
        let control = |s: &str| s.chars().any(char::is_control);
        let no_dir = !fields.contains_key("dir") && c.dir.as_os_str().is_empty();
        if !no_dir && (!c.dir.is_absolute() || c.dir.to_str().is_none_or(control)) {
            return Err("dir must be an absolute path without control characters".into());
        }
        if c.start.first().is_none_or(String::is_empty) || c.start.iter().any(|w| control(w)) {
            return Err("start must begin with a program and have no control characters".into());
        }
        // One that a new terminal would change is never found again.
        if session_name(&c.name).as_ref() != Some(&c.name) {
            return Err("name must not be empty or have a colon, a dot or control characters".into());
        }
        if !c.fits(cfg!(windows)) {
            return Err("dir and start are too long".into());
        }
        Ok(c)
    }

    /// Whether [`line`](Self::line) is at most [`LINE_MAX`] in every shell it may be typed into (`windows`: as Windows'
    /// shells write it, each its own way).
    fn fits(&self, windows: bool) -> bool {
        let shells: &[&str] = if windows { &["powershell", "pwsh", "cmd"] } else { &[] };
        let longest = shells.iter().map(|s| self.line_in(&self.start, Some(s), windows).len());
        longest.fold(self.line_in(&self.start, None, windows).len(), usize::max) <= LINE_MAX
    }

    /// The command line that starts the Host, in its directory wherever the shell is by now.
    #[cfg(test)]
    pub fn line(&self) -> String {
        self.line_of(&self.start, None)
    }

    /// `line` with `start` in place of the settings' own: theirs with the conversation pinned or taken up. `shell`: the
    /// program name of the shell it is typed into, as the terminal's row has it in front (`fg`); on Windows the words are
    /// written for that one (`rapp_term::pty::win_words`), either PowerShell when it is none.
    pub fn line_of(&self, start: &[String], shell: Option<&str>) -> String {
        self.line_in(start, shell, cfg!(windows))
    }

    /// [`line_of`](Self::line_of) as Windows' shells have it (`windows`) or as unix ones do, here or not: so that the
    /// tests of either run everywhere.
    fn line_in(&self, start: &[String], shell: Option<&str>, windows: bool) -> String {
        // An AI CLI that names no model starts on the table's default (model tier spec §3), also when the shell has no hook
        // or the program is given by its path; not when the service's environment or codex's config picks the provider
        // or model (a variable set only in the shell's startup files is the hook's to see).
        let start = rapp_term::ai_start::with_default_here(start).unwrap_or_else(|| start.to_vec());
        if windows {
            return rapp_term::pty::win_words::cd_and_run(&self.dir.to_string_lossy(), &start, shell);
        }
        // As rapp-term's `launch::quote`, which is there on unix only.
        let quote = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
        let start: Vec<String> = start.iter().map(|w| quote(w)).collect();
        format!("cd {} && {}", quote(&self.dir.to_string_lossy()), start.join(" "))
    }
}

/// One terminal, as rapp-term's `named` answers it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TermRow {
    pub id: String,
    pub name: String,
    /// The foreground program's file name.
    pub fg: Option<String>,
    /// Whether the process the terminal was started with is in front; none before the first look.
    pub shell: Option<bool>,
    /// Whether its shell is at an empty prompt; none from an old holder.
    pub prompt: Option<bool>,
    pub ps: Option<PsRow>,
    /// When something was last typed into it, by anybody (what the component sends counts too); none when nothing was.
    pub input: Option<u64>,
    /// Whether rapp-term shows it as the Host Agent terminal.
    #[serde(default)]
    pub host_agent: bool,
    /// Whether it was opened to stay (`rapp term open --keep`, a service): the maze does not count it as at work.
    #[serde(default)]
    pub keep: bool,
    /// For a while (host-rename-fix): what its window sent by itself in its first seconds, by kind, once they are over.
    #[serde(default)]
    pub first_in: Option<Value>,
}

/// The terminal to show as the Host Agent terminal, after a look at `terms` (those of the name): the one of the name,
/// when there is one and only one. `last` is what was sent last, none before the first. None, when nothing is to
/// change: it was sent and the row shows it (rapp-term forgets it when it starts again), or a holder that did not
/// answer (`busy`) may be the Host's.
/// `listening`: the patrol runs (on in the config and the Host's directory there). Without it nobody would hear
/// what the Host's 小弟 do, and the app hides their stops for a marked Host, so nothing is marked then.
pub fn mark(cfg: &HostCfg, terms: &[TermRow], busy: bool, last: Option<&Option<String>>, listening: bool, mem: &Mem) -> Option<Option<String>> {
    let rows = named(cfg, terms);
    let want = match rows[..] {
        _ if !listening => None,
        [] if busy => return None,
        _ => pick(cfg, &rows, mem).map(|row| row.id.clone()),
    };
    let shown = rows.iter().all(|r| r.host_agent == (want.as_ref() == Some(&r.id)));
    (last != Some(&want) || !shown).then_some(want)
}

/// What the program says about itself.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PsRow {
    pub state: String,
    #[serde(default)]
    pub seq: u64,
    /// When `state` began.
    #[serde(default)]
    pub since: u64,
    /// Which program it is, as it says (`claude-code`, say); none when it does not.
    #[serde(default)]
    pub app: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Open the terminal.
    Open,
    /// Send the start command, if the prompt is still empty.
    Type { term: String },
    /// A terminal it opened has a line that was never empty (what its window sent by itself, say): Return, once, if
    /// the screen shows an empty prompt, for a new prompt to send the start command to (host-rename-fix).
    Nudge { term: String },
    /// Send the first of `Mem::lines`, if the status is still `seq`.
    Push { term: String, seq: u64 },
    /// Send the line that wakes the Host (`Mem::wake`), if the status is still `seq`.
    Wake { term: String, seq: u64 },
    /// Tell the user that what seems to be in the input box holds the lines up.
    Remind { term: String },
    /// Take the reminder back.
    Clear,
    /// Show why the Host is not (fully) looked after; with none of these, all is well.
    Degraded(Why),
}

/// How long each thing waits, in seconds; the default is the spec's.
#[derive(Debug, Clone)]
pub struct Waits {
    /// Before opening again after the first failed open, the second, and every one after.
    pub open_failed: [u64; 3],
    /// After an open that worked; the terminal must be there this long for the open to count as one that worked.
    pub opened: u64,
    /// Before saying that a terminal which does not answer keeps a new one from being opened.
    pub unclear: u64,
    /// Before the start command is sent again.
    pub typed: u64,
    /// A start that runs this long worked.
    pub ran: u64,
    /// After `STARTS` failed starts in a row.
    pub starts_failed: u64,
    /// After an open or a start, while the shell may still be starting: nothing is said about what is in front.
    pub settle: u64,
    /// Before a Host started in sight gets its first patrol.
    pub first_push: u64,
    /// After somebody else typed, before a patrol: what they typed may not be sent yet.
    pub others: u64,
    /// `rapp host send`: somebody who typed less than this long ago is still typing, and the line waits in the queue.
    pub keys: u64,
    /// Before saying that the command line is not empty.
    pub line: u64,
    /// Before saying that the Host has no status.
    pub no_status: u64,
    /// Before saying that typing holds the patrol up.
    pub unsent: u64,
}

impl Default for Waits {
    fn default() -> Self {
        Waits {
            open_failed: [60, 120, 300],
            opened: 60,
            unclear: 120,
            typed: 30,
            ran: 60,
            starts_failed: 600,
            settle: 30,
            first_push: 20,
            others: 300,
            keys: 5,
            line: 60,
            no_status: 120,
            unsent: 600,
        }
    }
}

/// The shells a terminal can have of its own; the same as `SHELLS` in rapp-term's pty/holder.rs.
const SHELLS: [&str; 11] = ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "cmd", "powershell", "pwsh"];

/// The state of a program that is at work.
/// The status of a Host at work; also why `rapp host send` refused a line (host-send spec §4, rule 7).
pub const WORKING: &str = "working";
/// Why `rapp host send` refused a line (host-send spec §4): no Host runs (rule 3), it is just starting (rule 5), it is at
/// a question or has no status (rule 6; a question's status too).
pub const NO_HOST: &str = "no host";
pub const STARTING: &str = "starting";
/// Why `rapp host send` refused a line: the Host's program is not running, and none is starting (rule 4a: `can_send`).
pub const DOWN: &str = "down";
pub const BLOCKED: &str = "blocked";

/// A wake waits for the Host's work to end, but no longer than this: its status may be stuck (reliability step 1 §6.2).
pub const WAKE_WORKING_MAX: u64 = 15 * 60;

/// How long the turn of `row` has been at work at `now` (reliability step 1 §6.1): from when its status began, as the
/// program says it; none unless it is at work.
pub fn working_for(row: &TermRow, now: u64) -> Option<u64> {
    let ps = row.ps.as_ref().filter(|ps| ps.state == WORKING)?;
    Some(now.saturating_sub(ps.since))
}

/// This many failed starts in a row, and the next waits for `Waits::starts_failed`.
const STARTS: u32 = 3;

/// Whole seconds are compared, on two sides: input this much outside the time a reply took is still the component's.
const ROUNDING: u64 = 1;

/// A reminder waits this long after a `clear`. The app hides one that is not from a later second, and the outbox puts
/// the time on each when it takes it: the `clear` may have the next second already.
const AFTER_CLEAR: u64 = 2;

// Answers of rapp-term's `open_named` and `reply`, as in its serve.rs and pty/reply.rs (private there).
/// Not opened: it could not see whether the name is taken.
const TERM_BUSY: &str = "text terminal busy";
/// Not opened: the name is taken.
const NAME_TAKEN: &str = "name taken";
/// Not sent: somebody typed since the status began.
pub const TYPED: &str = "typed";
/// The others that surely sent nothing: another status by now, no empty prompt any more, the terminal gone (two
/// ways), an old holder.
const NOT_SENT: [&str; 5] = [
    "changed",
    "not at an empty prompt",
    "ended",
    "no such text terminal",
    "this window was opened by an older version and cannot take a reply",
];

/// What is in front in a terminal.
#[derive(Clone, Copy, PartialEq)]
enum Front {
    Host,
    /// The terminal's own shell.
    Shell,
    Other,
    /// Not looked up yet.
    Unknown,
}

fn front(cfg: &HostCfg, row: &TermRow) -> Front {
    match (row.fg.as_deref(), row.shell) {
        (Some(p), Some(true)) if SHELLS.contains(&p.to_ascii_lowercase().as_str()) => Front::Shell,
        (Some(p), _) if cfg.start.first().is_some_and(|s| same_prog(p, s)) => Front::Host,
        (Some(_), _) | (None, Some(false)) => Front::Other,
        (None, _) => Front::Unknown,
    }
}

/// The terminals called exactly as the settings say (not `<name>-2`).
fn named<'a>(cfg: &HostCfg, terms: &'a [TermRow]) -> Vec<&'a TermRow> {
    terms.iter().filter(|t| t.name == cfg.name).collect()
}

/// The one of `rows` (those of the name) that is the Host's (one-host-terminal spec): the only one; else the one it was
/// seen in, while the Host runs there (in front, or something else in front of a run not seen to end); else the only one
/// it runs in. None when that leaves no one, or more than one: which is for the user to say.
fn pick<'a>(cfg: &HostCfg, rows: &[&'a TermRow], mem: &Mem) -> Option<&'a TermRow> {
    if let [row] = rows {
        return Some(row);
    }
    let old = rows.iter().copied().find(|r| mem.term.as_ref().is_some_and(|(id, _)| *id == r.id));
    let runs = |r: &TermRow| match front(cfg, r) {
        Front::Host => true,
        Front::Other | Front::Unknown => mem.run.is_some(),
        Front::Shell => false,
    };
    if let Some(old) = old.filter(|r| runs(r)) {
        return Some(old);
    }
    let mut running = rows.iter().copied().filter(|r| front(cfg, r) == Front::Host);
    match (running.next(), running.next()) {
        (Some(row), None) => Some(row),
        _ => None,
    }
}

/// Where a look at the Host's screen tells what it waits for (`login::need`).
#[derive(Debug, PartialEq)]
pub enum Rest<'a> {
    /// Its one terminal, while what runs in it is not at work.
    At(&'a TermRow),
    /// There is no terminal with its name: it waits for nothing there.
    Gone,
    /// At work, more than one with the name, or a holder that did not answer: no telling.
    Unsure,
}

/// The Host's terminal for a look at its screen, after a look at `terms` (`busy`: some holder did not answer).
pub fn at_rest<'a>(cfg: &HostCfg, terms: &'a [TermRow], busy: bool) -> Rest<'a> {
    match named(cfg, terms)[..] {
        [] if !busy => Rest::Gone,
        [row] if row.ps.as_ref().is_none_or(|ps| ps.state != WORKING) => Rest::At(row),
        _ => Rest::Unsure,
    }
}

/// One run of the Host.
struct HostRun {
    began: u64,
    /// Since when it has no status.
    no_status: Option<u64>,
}

/// What is remembered from one look to the next, for one `HostCfg`: changed settings need a new `Mem`, once the
/// reminder was taken back if `reminder_stands`.
pub struct Mem {
    waits: Waits,
    /// When the component started.
    started: u64,
    busy: bool,
    /// Since when there is no telling whether the terminal is there.
    unclear: Option<u64>,
    dir_ok: bool,
    /// The terminal seen last, and when it was first seen.
    term: Option<(String, u64)>,
    /// Whether the Host was ever seen not running: one that runs from then on started in sight.
    watched: bool,
    /// Whether one terminal of the name is the Host's (`pick`); none before the first clear answer.
    one: Option<bool>,

    /// Failed opens in a row, and why the last one failed.
    open_fails: u32,
    open_why: Option<Why>,
    /// When an open last ended, and how long the next waits from then.
    open_wait: Option<(u64, u64)>,
    /// The last open that said it worked.
    opened: Option<u64>,
    /// Its terminal has not stayed for `Waits::opened` yet.
    open_pending: bool,

    /// The last time the start command was sent.
    typed: Option<u64>,
    /// It has neither run for `Waits::ran` nor ended yet.
    start_pending: bool,
    /// There is no telling yet whether it was sent at all.
    start_unsure: bool,
    start_fails: u32,
    start_failed: Option<u64>,

    run: Option<HostRun>,
    /// When a run was last seen to end: its restart may be under way, with no start command typed (`down`).
    stopped: Option<u64>,
    /// Since when the command line is not empty.
    line: Option<u64>,
    /// The open (`opened`) a Return was sent for, for a new prompt (`Action::Nudge`): once for each terminal opened.
    nudged: Option<u64>,
    /// The status seen last, and since when patrols are refused for what was typed at it.
    seq: Option<u64>,
    unsent: Option<u64>,
    /// The status the last patrol was sent to: that patrol is input too.
    pushed_seq: Option<u64>,
    /// When the last text the component sent was asked for, and answered.
    sent: Option<(u64, u64)>,
    /// The last input as the terminal gives it, and the same on this clock when it was not the component's.
    input: Option<u64>,
    others: Option<u64>,
    /// When the Host's work began: its `since`, and the same on this clock.
    working: Option<(u64, u64)>,
    /// Whether there is a reminder.
    reminded: bool,
    /// An earlier run of the component may have left a reminder.
    may_stand: bool,
    /// When the last `clear` was sent, as far as is known: an earlier run may have sent one just before the first look.
    cleared: Option<u64>,
    /// The line that wakes the Host, while there is one to send.
    pub wake: Option<String>,
    /// The lines of scheduled jobs due, oldest first: the job's id and its line.
    pub lines: VecDeque<(String, String)>,
    /// Whether the Host has jobs that send lines: then a Host without a status is said, and a reminder an earlier run
    /// left is taken back.
    pub sends: bool,
}

impl Mem {
    pub fn new(waits: Waits, now: u64) -> Mem {
        Mem {
            waits,
            started: now,
            busy: false,
            unclear: None,
            dir_ok: true,
            term: None,
            watched: false,
            one: None,
            open_fails: 0,
            open_why: None,
            open_wait: None,
            opened: None,
            open_pending: false,
            typed: None,
            start_pending: false,
            start_unsure: false,
            start_fails: 0,
            start_failed: None,
            run: None,
            stopped: None,
            line: None,
            nudged: None,
            seq: None,
            unsent: None,
            pushed_seq: None,
            sent: None,
            input: None,
            others: None,
            working: None,
            reminded: false,
            may_stand: true,
            cleared: None,
            wake: None,
            lines: VecDeque::new(),
            sends: false,
        }
    }

    /// Takes in a look at the terminals, before `next`. `busy`: some terminal did not answer, so one that is not in
    /// `terms` may still be there. `dir_ok`: the Host's directory is there.
    pub fn see(&mut self, cfg: &HostCfg, terms: &[TermRow], busy: bool, dir_ok: bool, now: u64) {
        self.set_back(now);
        self.cleared.get_or_insert(now);
        (self.busy, self.dir_ok) = (busy, dir_ok);
        let rows = named(cfg, terms);
        self.unclear = (busy && rows.is_empty()).then(|| self.unclear.unwrap_or(now));
        let picked = pick(cfg, &rows, self);
        if !(busy && rows.is_empty()) {
            self.one = Some(picked.is_some());
        }
        if let (Some(row), [_, _, ..]) = (picked, &rows[..]) {
            return self.see_row(cfg, row, now);
        }
        match rows[..] {
            [] if busy => {}
            [] => {
                self.left(now);
                self.term = None;
                self.watched = true;
                if self.open_pending && past(self.opened, self.waits.opened, now) {
                    self.open_failed(None, now);
                }
            }
            [row] => self.see_row(cfg, row, now),
            // Which of them is the Host's is for the user to say.
            _ => {}
        }
    }

    fn see_row(&mut self, cfg: &HostCfg, row: &TermRow, now: u64) {
        if self.term.as_ref().is_none_or(|(id, _)| *id != row.id) {
            self.left(now);
            self.watched |= self.term.is_some();
            self.term = Some((row.id.clone(), now));
        }
        if past(self.term.as_ref().map(|t| t.1), self.waits.opened, now) {
            (self.open_fails, self.open_why, self.open_pending) = (0, None, false);
        }
        let seq = row.ps.as_ref().map(|ps| ps.seq);
        if self.seq != seq {
            (self.seq, self.unsent) = (seq, None);
        }
        if std::mem::take(&mut self.start_unsure) && self.input == row.input {
            self.start_pending = false;
        }
        if self.input != row.input {
            self.input = row.input;
            self.others = row.input.filter(|t| !self.is_own(*t)).map(|t| t.min(now));
        }
        let front = front(cfg, row);
        match front {
            Front::Host => {
                let run = self.run.get_or_insert_with(|| {
                    let began = match self.typed {
                        Some(t) if self.start_pending => t,
                        _ if self.watched => now,
                        _ => self.started,
                    };
                    HostRun { began, no_status: Some(began) }
                });
                run.no_status = if row.ps.is_some() { None } else { run.no_status.or(Some(now)) };
                if past(Some(run.began), self.waits.ran, now) {
                    (self.start_pending, self.start_fails) = (false, 0);
                }
            }
            Front::Shell => {
                self.watched = true;
                self.stop(now);
                // Sending it ended the empty prompt: this is the next one.
                if row.prompt == Some(true) {
                    self.start_ended(now);
                }
            }
            // An editor the Host opened, say: the Host may still be there.
            Front::Other | Front::Unknown => {}
        }
        let line = matches!(front, Front::Shell | Front::Unknown) && row.prompt == Some(false);
        self.line = line.then(|| self.line.unwrap_or(now));
        let here = |since: Option<u64>, was: Option<(u64, u64)>| {
            let since = since.filter(|_| front == Front::Host)?;
            Some(was.filter(|w| w.0 == since).unwrap_or((since, since.min(now))))
        };
        let working = row.ps.as_ref().filter(|ps| ps.state == WORKING).map(|ps| ps.since);
        self.working = here(working, self.working);
    }

    /// Whether the Host is there: its one terminal runs it, as for sending it a line (`at_host`). None while no look
    /// has told yet whether there is one: a first look that got no answer is not a drop.
    pub fn present(&self) -> Option<bool> {
        self.one.map(|one| one && self.run.is_some())
    }

    /// The Host's terminal, while it runs there (`present`).
    pub fn host_term(&self) -> Option<&str> {
        self.term.as_ref().map(|t| t.0.as_str()).filter(|_| self.present() == Some(true))
    }

    /// Whether `Action::Nudge` is due for the terminal `id` at its shell: the one opened last (first seen after the open),
    /// nothing typed into it after its first seconds (what its window sends by itself comes then), no start command sent
    /// to it, past [`NUDGE_AFTER`] since the open with its line not empty for [`NUDGE_FIRST`], and none sent for this open
    /// yet ([`Mem::nudge_missed`] leaves it due).
    fn may_nudge(&self, id: &str, now: u64) -> bool {
        let Some(opened) = self.opened else { return false };
        self.nudged != Some(opened)
            && self.dir_ok
            && past(Some(opened), NUDGE_AFTER, now)
            && past(self.line, NUDGE_FIRST, now)
            && self.typed.is_none_or(|t| t < opened)
            && self.input.is_none_or(|t| t <= opened.saturating_add(NUDGE_FIRST))
            && self.term.as_ref().is_some_and(|(t, first)| t == id && *first >= opened)
    }

    /// `Action::Nudge` was done for the terminal opened last: never again for it. `sent`: when its Return was asked for and
    /// answered, if it went; it is the component's own input then, not somebody's typing.
    pub fn nudged(&mut self, sent: Option<(u64, u64)>) {
        self.nudged = self.opened;
        if sent.is_some() {
            self.sent = sent;
        }
    }

    /// `Action::Nudge` found no empty prompt on the screen at `now`, and sent nothing: a shell still starting draws one
    /// later, so it is due again, until the shell had `Waits::settle` to start.
    pub fn nudge_missed(&mut self, now: u64) {
        if !within(self.opened, self.waits.settle, now) {
            self.nudged(None);
        }
    }

    /// Whether input at `t` is what the component sent last.
    /// Whether input at `t` was the component's own (a line it sent).
    pub(crate) fn is_own(&self, t: u64) -> bool {
        self.sent.is_some_and(|(asked, answered)| t >= asked.saturating_sub(ROUNDING) && t <= answered + ROUNDING)
    }

    /// The terminal seen so far is gone, and what ran in it.
    fn left(&mut self, now: u64) {
        self.start_ended(now);
        self.stop(now);
        (self.line, self.working) = (None, None);
        (self.seq, self.unsent, self.pushed_seq) = (None, None, None);
        (self.input, self.others) = (None, None);
    }

    /// The Host's program is not running (any more).
    fn stop(&mut self, now: u64) {
        if self.run.take().is_some() {
            self.stopped = Some(now);
        }
    }

    /// The Host is not running: a start that did not last until now failed.
    fn start_ended(&mut self, now: u64) {
        if std::mem::take(&mut self.start_pending) {
            self.start_fails = self.start_fails.saturating_add(1);
            self.start_failed = Some(now);
        }
    }

    /// The clock was set back: what would lie ahead happened just now, so that a wait starts over at worst.
    fn set_back(&mut self, now: u64) {
        self.started = self.started.min(now);
        if let Some(run) = &mut self.run {
            run.began = run.began.min(now);
            run.no_status = run.no_status.map(|t| t.min(now));
        }
        let times = [
            self.term.as_mut().map(|t| &mut t.1),
            self.open_wait.as_mut().map(|w| &mut w.0),
            self.opened.as_mut(),
            self.typed.as_mut(),
            self.start_failed.as_mut(),
            self.stopped.as_mut(),
            self.line.as_mut(),
            self.unsent.as_mut(),
            self.unclear.as_mut(),
            self.others.as_mut(),
            self.cleared.as_mut(),
            self.working.as_mut().map(|w| &mut w.1),
        ];
        for t in times.into_iter().flatten() {
            *t = (*t).min(now);
        }
    }

    /// `Open` was done; the error is rapp-term's. With no desktop to open a window on, it is `launch::NO_DESKTOP`.
    pub fn opened(&mut self, r: Result<(), String>, now: u64) {
        match r {
            Ok(()) => {
                (self.opened, self.open_pending, self.open_why) = (Some(now), true, None);
                self.open_wait = Some((now, self.waits.opened));
            }
            // Mostly no window was tried. With the name taken there can be one more, called `<name>-2`: somebody
            // else's terminal got the name meanwhile. Either way the next look tells more.
            Err(e) if e == TERM_BUSY || e == NAME_TAKEN => {}
            Err(e) => self.open_failed(Some(&e), now),
        }
    }

    fn open_failed(&mut self, e: Option<&str>, now: u64) {
        let nth = (self.open_fails as usize).min(self.waits.open_failed.len() - 1);
        let wait = self.waits.open_failed[nth];
        self.open_fails = self.open_fails.saturating_add(1);
        self.open_pending = false;
        self.open_wait = Some((now, wait));
        self.open_why = Some(match e {
            Some(launch::NO_DESKTOP) => said(NO_DESKTOP),
            Some(rapp_term::config::OFF) => said(TERM_OFF),
            Some(launch::GHOSTTY_DENIED | launch::ITERM_DENIED) => said(DENIED),
            Some(launch::OFFSCREEN) => said(NOT_ON_SCREEN),
            Some(e) if is_asking(e) => said(ASKING),
            // It may be about anything.
            Some(e) if sysdialog::is_message(e) => said(DIALOG),
            _ => open_failed(wait),
        });
    }

    /// The start command was sent, or not: the error is rapp-term's, or the service's own when it got no answer.
    /// With one that is not a sure refusal it may have been: what the terminal last got tells, at the next look.
    /// `asked` is just before rapp-term was.
    pub fn typed(&mut self, r: Result<(), String>, asked: u64, now: u64) {
        if !r.as_ref().is_err_and(|e| refused(e)) {
            self.sent = Some((asked, now));
            (self.typed, self.start_pending, self.start_unsure) = (Some(now), true, r.is_err());
        }
    }

    /// The line for the status seen last was sent, or not: the error is rapp-term's. With one that is not a sure
    /// refusal it may have been, and counts as sent: else a slow machine gets one more at every look. `asked`: as for
    /// `typed`.
    pub fn pushed(&mut self, r: Result<(), String>, asked: u64, now: u64) {
        match r.as_ref().map_err(String::as_str) {
            Err(TYPED) if self.seq != self.pushed_seq => self.unsent = self.unsent.or(Some(now)),
            Err(TYPED) => {}
            Err(e) if NOT_SENT.contains(&e) => self.unsent = None,
            Ok(()) | Err(_) => {
                (self.unsent, self.pushed_seq, self.sent) = (None, self.seq, Some((asked, now)));
            }
        }
    }

    /// The first of `lines` was sent, or not, as for `pushed`; the job whose line it was, when it may have gone (then
    /// it is not sent again).
    pub fn line_sent(&mut self, r: Result<(), String>, asked: u64, now: u64) -> Option<String> {
        let sent = maybe_sent(&r);
        self.pushed(r, asked, now);
        if sent {
            self.lines.pop_front().map(|(id, _)| id)
        } else {
            None
        }
    }

    /// 立即上岗 and 重新上岗 (apply-now spec §4): what waits before the terminal is opened or the start command is typed
    /// again is let go, and the failed starts are forgotten. The next look does what is due as if nothing had failed.
    pub fn hurry(&mut self) {
        (self.open_wait, self.open_pending, self.typed) = (None, false, None);
        (self.start_fails, self.start_failed, self.start_pending, self.start_unsure) = (0, None, false, false);
    }

    /// Failed starts in a row: one more after a start that took up a conversation is a start that could not.
    pub fn start_fails(&self) -> u32 {
        self.start_fails
    }

    /// A line `rapp host send` sent at `asked` was answered at `now`, for the status `seq` when that is known: the input
    /// it makes is the component's own, not somebody's typing; and a patrol refused at that status for that input is no
    /// sign of words left in the box (`pushed`), as after a patrol of its own.
    pub fn own_input(&mut self, asked: u64, now: u64, seq: Option<u64>) {
        self.sent = Some((asked, now));
        if seq.is_some() {
            self.pushed_seq = seq;
        }
    }

    /// The reminder was sent.
    pub fn reminded(&mut self) {
        (self.reminded, self.may_stand) = (true, false);
    }

    /// Whether the Host has had no patrol for long, for what was typed.
    fn held_up(&self, now: u64) -> bool {
        self.run.is_some() && past(self.unsent, self.waits.unsent, now)
    }

    /// The reminder was taken back.
    pub fn cleared(&mut self, now: u64) {
        (self.reminded, self.may_stand, self.cleared) = (false, false, Some(now));
    }

    /// Whether a reminder was sent and not taken back: a component that stops does that first.
    pub fn reminder_stands(&self) -> bool {
        self.reminded
    }
}

/// Whether `wait` has passed since `t`; never since none.
fn past(t: Option<u64>, wait: u64, now: u64) -> bool {
    t.is_some_and(|t| now.saturating_sub(t) >= wait)
}

/// Whether `t` is less than `wait` ago.
fn within(t: Option<u64>, wait: u64, now: u64) -> bool {
    t.is_some_and(|t| now.saturating_sub(t) < wait)
}

/// Whether macOS is asking for the user's consent or, when the terminal app gave no answer, most likely is.
fn is_asking(e: &str) -> bool {
    [
        launch::ASKING,
        launch::GHOSTTY_ASKING,
        launch::ITERM_ASKING,
        launch::NO_ANSWER,
        launch::GHOSTTY_NO_ANSWER,
        launch::ITERM_NO_ANSWER,
    ]
    .contains(&e)
}

/// The status `page` (rapp-term's answer to `read`) was read at, if it shows an input box with nothing in it: what was
/// typed at that status is gone, and a patrol sent to it goes alone.
pub fn empty_box(page: &Value) -> Option<u64> {
    let at = |k: &str| page[k].as_u64().and_then(|n| u16::try_from(n).ok());
    input_box::is_empty(page["text"].as_str()?, at("cx")?, at("cy")?).then(|| page["st"]["seq"].as_u64())?
}

/// How long after an open input still counts as what the new window sent by itself, for `Action::Nudge` (rapp-term's
/// `first_in::WINDOW_MS`, with a second for the clocks).
const NUDGE_FIRST: u64 = 3;
/// How long after an open `Action::Nudge` may come: after the window's first seconds, and two for what came last in them
/// to keep the line from being empty (win-host-launch: it was a whole `Waits::settle`, and the Host came up 31 s late).
const NUDGE_AFTER: u64 = NUDGE_FIRST + 2;

/// The last characters of the prompts a shell draws (PowerShell's `PS C:\x> `, zsh's `%`, bash's `$` and `#`, and the
/// like).
const PROMPT_ENDS: [char; 6] = ['>', '$', '#', '%', '❯', '›'];

/// Whether the screen `page` (rapp-term's answer to `read`) shows a shell's prompt with nothing typed behind it: the
/// cursor's row ends as a prompt does, with that character only once in it (`PS C:\x> a>` has something typed), the
/// cursor behind it, and nothing under it. In doubt, not.
pub fn shell_line_empty(page: &Value) -> bool {
    let (Some(text), Some(cx), Some(cy)) = (page["text"].as_str(), page["cx"].as_u64(), page["cy"].as_u64()) else { return false };
    let Ok(cy) = usize::try_from(cy) else { return false };
    let rows: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let Some(row) = rows.get(cy) else { return false };
    let Some(end) = row.chars().last().filter(|c| PROMPT_ENDS.contains(c)) else { return false };
    row.chars().filter(|c| *c == end).count() == 1
        && usize::try_from(cx).is_ok_and(|cx| cx >= row.chars().count())
        && rows[cy + 1..].iter().all(|r| r.is_empty())
}

/// What `Mem::pushed` is told for the error `e` of a patrol sent as a `say`.
pub fn say_error(e: String) -> String {
    match e.as_str() {
        code::ASKING | code::GONE | code::NOT_FOUND => code::CHANGED.into(),
        // It was not sent, and what was typed is all that is known.
        code::BUSY | code::OLD_WINDOW => TYPED.into(),
        _ => e,
    }
}

/// Whether a line that ended so may have reached the terminal: what `Mem::pushed` counts as sent.
pub fn maybe_sent(r: &Result<(), String>) -> bool {
    !r.as_ref().is_err_and(|e| refused(e))
}

/// Whether rapp-term's error `e` says that the reply was surely not sent.
fn refused(e: &str) -> bool {
    e == TYPED || NOT_SENT.contains(&e)
}

/// Whether [`span`] says `secs` in minutes.
fn minutes(secs: u64) -> bool {
    secs >= 60 && secs.is_multiple_of(60)
}

fn span(secs: u64) -> String {
    if minutes(secs) {
        format!("{} 分钟", secs / 60)
    } else {
        format!("{secs} 秒")
    }
}

/// What to do about `terms`, in this order, once `mem` has seen them. At most one action sends something to a
/// terminal or opens one, and at most one is a reason.
pub fn next(cfg: &HostCfg, terms: &[TermRow], mem: &Mem, now: u64) -> Vec<Action> {
    let rows = named(cfg, terms);
    let mut out = Vec::new();
    let over = match mem.reminded {
        true => !mem.held_up(now),
        // Only one with lines to send can have left one.
        false => mem.may_stand && mem.sends,
    };
    if over && !(rows.is_empty() && mem.busy) {
        out.push(Action::Clear);
    }
    let (action, why) = match rows[..] {
        [] => {
            let wait = mem.open_wait.is_some_and(|(t, wait)| within(Some(t), wait, now));
            let unclear = past(mem.unclear, mem.waits.unclear, now).then(|| said(UNCLEAR));
            ((!mem.busy && mem.dir_ok && !wait).then_some(Action::Open), unclear.or_else(|| mem.open_why.clone()))
        }
        _ => match pick(cfg, &rows, mem) {
            Some(row) => {
                // Not while somebody is at it.
                let remind = mem.held_up(now) && !within(mem.others, mem.waits.others, now);
                if remind && !over && !mem.reminded && past(mem.cleared, AFTER_CLEAR, now) {
                    out.push(Action::Remind { term: row.id.clone() });
                }
                let (action, why) = match front(cfg, row) {
                    Front::Host => at_host(cfg, row, mem, now),
                    Front::Other => (None, (!settling(mem, now)).then_some(OTHER_PROGRAM)),
                    Front::Shell | Front::Unknown => at_shell(cfg, row, mem, now),
                };
                // The others of the name are left alone; the user is told of them first.
                (action, if rows.len() > 1 { Some(OTHER_HOST) } else { why }.map(said))
            }
            None => (None, Some(said(SAME_NAME))),
        },
    };
    out.extend(action);
    let why = if mem.dir_ok { why } else { Some(said(NO_DIR)) };
    out.extend(why.map(Action::Degraded));
    out
}

/// The shell may still be starting, or what it was told to start.
fn settling(mem: &Mem, now: u64) -> bool {
    within(mem.opened, mem.waits.settle, now) || within(mem.typed, mem.waits.settle, now)
}

/// The keys that send the words typed into a program's input box, after them (round-table plan Task 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    /// Return.
    Enter,
    /// These keys, by rapp-term's names (`Tab`, `Alt-m`, `Esc`), with no Return.
    Seq(&'static [&'static str]),
}

impl Keys {
    /// Whether Return goes after the words.
    pub fn enter(self) -> bool {
        self == Keys::Enter
    }

    /// The keys that go after the words (and after Return, if any).
    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Keys::Enter => &[],
            Keys::Seq(k) => k,
        }
    }
}

/// How a line goes to a program while it is at work, as tried on a device (round-table spec 2026-12-22 §9 rule 2;
/// docs/superpowers/measurements/2026-12-24-rapp-chat-tool-keys.md). Only what was tried is here: none is not supported.
/// Only a program with `say` takes a line from `rapp host send` at work: it takes it in as a new message from the user,
/// and does not break off what it runs (host-send spec §4, rule 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tool {
    /// `ps.app` as the program reports it.
    pub app: &'static str,
    /// Keys that put a line in while it is at work: it reads it once the step it is at is done, in the same turn.
    pub say: Option<Keys>,
    /// Keys that put a line behind the turn it is in (it reads it once the turn is over); none: no such way was found.
    pub queue: Option<Keys>,
    /// Keys that stop it at once.
    pub stop: Option<Keys>,
}

const ESC: Keys = Keys::Seq(&["Esc"]);
/// `ps.app` of Antigravity (`agy`).
pub const AGY: &str = "antigravity";
/// Antigravity's key that sends a line the other way than its Return does (`queuedMessages`).
const ALT_M: Keys = Keys::Seq(&["Alt-m"]);

/// The programs tried (measurements file). Claude Code 2.1.358: Return goes in this turn once its tools are done;
/// `Ctrl+X` and Return is the same, no queue behind the turn. Codex 0.172.0: Return goes in this turn (it steers), `Tab` waits
/// for the turn to end. Antigravity 1.6.4: Return and `Alt-m` follow its `queuedMessages` setting ([`tool_for`]); this row
/// is for a setting that could not be read. `Esc` stops each of them.
pub const TOOLS: &[Tool] = &[
    Tool { app: "claude-code", say: Some(Keys::Enter), queue: None, stop: Some(ESC) },
    Tool { app: "codex", say: Some(Keys::Enter), queue: Some(Keys::Seq(&["Tab"])), stop: Some(ESC) },
    Tool { app: AGY, say: None, queue: None, stop: Some(ESC) },
];

/// The program `app` in [`TOOLS`].
pub fn tool(app: Option<&str>) -> Option<&'static Tool> {
    let app = app?;
    TOOLS.iter().find(|t| t.app == app)
}

/// Antigravity's `queuedMessages` setting, as read on the device it runs on (round-table spec §9 rule 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgyQueued {
    /// `queue`, its default: Return waits for the turn to end, `Alt-m` goes in now.
    Queue,
    /// `send-immediately`: Return goes in now, `Alt-m` waits for the turn to end.
    SendNow,
    /// Not read, or a value not known: a line goes only while it is not at work.
    Unknown,
}

impl AgyQueued {
    /// From the settings of the session (`--settings`; none: not given) laid over the user's (`Ok(None)`: there is no file;
    /// `Err`: one that cannot be read). The session's wins when it names the setting, as agy lays them.
    pub fn of(session: Option<&Value>, user: Result<Option<&Value>, ()>) -> AgyQueued {
        let named = |v: &Value| match v.get("queuedMessages") {
            None => None,
            Some(Value::String(s)) if s == "queue" => Some(AgyQueued::Queue),
            Some(Value::String(s)) if s == "send-immediately" => Some(AgyQueued::SendNow),
            Some(_) => Some(AgyQueued::Unknown),
        };
        if let Some(q) = session.and_then(named) {
            return q;
        }
        match user {
            Ok(Some(v)) if v.is_object() => named(v).unwrap_or(AgyQueued::Queue),
            Ok(Some(_)) | Err(()) => AgyQueued::Unknown,
            Ok(None) => AgyQueued::Queue,
        }
    }
}

/// The program `app` in [`TOOLS`], with Antigravity's keys by its setting `agy`.
pub fn tool_for(app: Option<&str>, agy: AgyQueued) -> Option<Tool> {
    let t = *tool(app)?;
    if t.app != AGY {
        return Some(t);
    }
    let (say, queue) = match agy {
        AgyQueued::Queue => (Some(ALT_M), Some(Keys::Enter)),
        AgyQueued::SendNow => (Some(Keys::Enter), Some(ALT_M)),
        AgyQueued::Unknown => (None, None),
    };
    Some(Tool { say, queue, ..t })
}

/// How a line from `rapp host send` goes to the Host, once `can_send` lets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendHow {
    /// The Host is free: as a wake goes, if the status is still `seq`.
    Reply { seq: u64 },
    /// The Host is at work and takes lines then, with these keys: if the input box is empty, with no status (it changes
    /// too fast). It reads it once the step it is at is done.
    Say(Keys),
    /// The Host is at work, and the line is asked to go behind the turn: with these keys, as for `Say`.
    Queue(Keys),
}

impl SendHow {
    /// `how` in the answer of `host_send`.
    pub fn word(self) -> &'static str {
        match self {
            SendHow::Reply { .. } => "reply",
            SendHow::Say(_) => "say",
            SendHow::Queue(_) => "queue",
        }
    }
}

/// Why the Host is not free for a wake or a patrol yet, as far as its start and typing tell: it is just starting (or
/// not running), or somebody typed into its terminal lately (`Waits::others`).
fn not_yet(mem: &Mem, now: u64) -> Option<&'static str> {
    if starting(mem, now) {
        Some(STARTING)
    } else if within(mem.others, mem.waits.others, now) {
        Some(TYPED)
    } else {
        None
    }
}

/// Whether the Host's program is not running yet, or only just began.
fn starting(mem: &Mem, now: u64) -> bool {
    mem.run.as_ref().is_none_or(|run| within(Some(run.began), mem.waits.first_push, now))
}

/// Whether somebody (not the component) pressed keys in the Host's terminal `row` less than `Waits::keys` ago: they
/// are typing now (SF-261217-03). What they typed and sent long ago, with the screen still since, is no typing.
pub fn keys_lately(row: &TermRow, mem: &Mem, now: u64) -> bool {
    row.input.filter(|t| !mem.is_own(*t)).is_some_and(|t| within(Some(t.min(now)), mem.waits.keys, now))
}

/// Whether the Host's input box, on the screen `page` (rapp-term's `read`), has words in it that were not sent:
/// `Some(true)`; `Some(false)` when it is empty; none when no box can be read there (another program, a screen of its
/// own, no page): that cannot tell, and holds nothing up.
pub fn draft(page: &Value) -> Option<bool> {
    let at = |k: &str| page[k].as_u64().and_then(|n| u16::try_from(n).ok());
    input_box::draft(page["text"].as_str()?, at("cx")?, at("cy")?)
}

/// Whether the Host's program is not running and none is starting either: its starts keep failing (until the pause
/// after them is over), its directory is not there, or neither the component, a start command, a new terminal nor the
/// end of a run (a restart, say) came within `Waits::ran` and `Waits::settle` (a start that shows no Host by then has
/// failed, and the component types none at a busy line).
pub(crate) fn down(mem: &Mem, now: u64) -> bool {
    let wait = mem.waits.ran + mem.waits.settle;
    let begun = [Some(mem.started), mem.typed, mem.opened, mem.stopped].into_iter().any(|t| within(t, wait, now));
    let failing = mem.start_fails >= STARTS && within(mem.start_failed, mem.waits.starts_failed, now);
    mem.run.is_none() && (failing || !mem.dir_ok || !begun)
}

/// Whether a line from `rapp host send` may go to the Host, `row` (its terminal), and how; else the error: in
/// the order of the host-send spec's §4, rules 5–8 (typing is looked at before work, as a Host at work may take it).
/// `TYPED` only while somebody is typing (`keys_lately`; half a line in the box is the screen's to tell): the line
/// waits in the queue then (SF-261217-03). `queue`: the line is to go behind the turn it is at; while it is free that is the
/// same as any line (round-table spec §9 rule 1), and a program with no way for it is `WORKING`, never sent as `Say`
/// instead. `agy`: Antigravity's setting, for its keys.
pub fn can_send(row: &TermRow, mem: &Mem, now: u64, queue: bool, agy: AgyQueued) -> Result<SendHow, &'static str> {
    // A Host whose program is not running, and is not starting either, is down: `--wait` would wait in vain.
    if down(mem, now) {
        return Err(DOWN);
    }
    // A Host whose program is not running yet is starting: it may come, and `--wait` waits for it.
    if starting(mem, now) {
        return Err(STARTING);
    }
    // Without a status there is no telling a question from an input box.
    let Some(ps) = row.ps.as_ref().filter(|ps| ps.state != BLOCKED) else { return Err(BLOCKED) };
    if keys_lately(row, mem, now) {
        return Err(TYPED);
    }
    if ps.state != WORKING {
        return Ok(SendHow::Reply { seq: ps.seq });
    }
    let tool = tool_for(ps.app.as_deref(), agy);
    match (queue, tool.and_then(|t| if queue { t.queue } else { t.say })) {
        (false, Some(k)) => Ok(SendHow::Say(k)),
        (true, Some(k)) => Ok(SendHow::Queue(k)),
        (_, None) => Err(WORKING),
    }
}

fn at_host(cfg: &HostCfg, row: &TermRow, mem: &Mem, now: u64) -> (Option<Action>, Option<&'static str>) {
    let _ = cfg;
    let Some(run) = mem.run.as_ref() else { return (None, None) };
    if !mem.sends && mem.wake.is_none() && mem.lines.is_empty() {
        return (None, None);
    }
    // Without a status there is no telling a question from an input box; a question is never answered.
    let ps = row.ps.as_ref().filter(|ps| ps.state != "blocked");
    // A wake, then a line, goes as soon as the Host is free: nobody typed lately, it is not just starting, and it is
    // not at work (at work, a question may be up that the status does not tell yet). Not for ever: a status may be stuck.
    let free = not_yet(mem, now).is_none() && !within(mem.working.map(|w| w.1), WAKE_WORKING_MAX, now);
    let push = ps.filter(|_| free).and_then(|ps| match (mem.wake.is_some(), mem.lines.is_empty()) {
        (true, _) => Some(Action::Wake { term: row.id.clone(), seq: ps.seq }),
        (false, false) => Some(Action::Push { term: row.id.clone(), seq: ps.seq }),
        _ => None,
    });
    let why = if mem.held_up(now) {
        Some(UNSENT_INPUT)
    } else {
        past(run.no_status, mem.waits.no_status, now).then_some(NO_STATUS)
    };
    (push, why)
}

/// Where the Host's first line after `host_init` goes: its one terminal, at the status it has unless that is a question.
pub fn greet_to(cfg: &HostCfg, terms: &[TermRow]) -> Option<(String, u64)> {
    let [row] = named(cfg, terms)[..] else { return None };
    let ps = row.ps.as_ref().filter(|ps| ps.state != "blocked")?;
    Some((row.id.clone(), ps.seq))
}

fn at_shell(cfg: &HostCfg, row: &TermRow, mem: &Mem, now: u64) -> (Option<Action>, Option<&'static str>) {
    let Some(empty) = row.prompt else { return (None, Some(OLD_TERMINAL)) };
    if mem.start_fails >= STARTS && within(mem.start_failed, mem.waits.starts_failed, now) {
        return (None, Some(STARTS_FAILED));
    }
    if empty && front(cfg, row) == Front::Shell {
        let start = mem.dir_ok && !within(mem.typed, mem.waits.typed, now);
        return (start.then(|| Action::Type { term: row.id.clone() }), None);
    }
    if front(cfg, row) == Front::Shell && mem.may_nudge(&row.id, now) {
        return (Some(Action::Nudge { term: row.id.clone() }), None);
    }
    (None, (!settling(mem, now) && past(mem.line, mem.waits.line, now)).then_some(LINE_NOT_EMPTY))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MIN: u64 = 60;
    /// When the component starts.
    const T0: u64 = 1_000_000;
    const DIR: &str = if cfg!(windows) { "C:\\h" } else { "/h" };

    fn parse(v: Value) -> Result<HostCfg, String> {
        HostCfg::parse(&v, Path::new(DIR), MIN)
    }

    /// Settings `v`, with a line every 15 minutes unless they say otherwise (`"say": null`: none).
    fn cfg_of(mut v: Value) -> HostCfg {
        if v.is_null() {
            v = json!({});
        }
        if v.get("say").is_none() {
            v["say"] = json!({"every_minutes": 15, "text": "x"});
        }
        parse(v).unwrap_or_else(|e| panic!("{e}"))
    }

    fn cfg() -> HostCfg {
        cfg_of(Value::Null)
    }

    /// [`can_send`] for a line to go now (not behind the turn), with Antigravity's setting not read.
    fn can_say(row: &TermRow, mem: &Mem, now: u64) -> Result<SendHow, &'static str> {
        can_send(row, mem, now, false, AgyQueued::Unknown)
    }

    #[test]
    fn the_tools_are_the_ones_tried() {
        let claude = tool(Some("claude-code")).unwrap();
        assert_eq!((claude.say, claude.queue, claude.stop), (Some(Keys::Enter), None, Some(ESC)));
        let codex = tool(Some("codex")).unwrap();
        assert_eq!((codex.say, codex.queue, codex.stop), (Some(Keys::Enter), Some(Keys::Seq(&["Tab"])), Some(ESC)));
        // agy's ps.app; its keys wait for its setting.
        let agy = tool(Some(AGY)).unwrap();
        assert_eq!((agy.say, agy.queue, agy.stop), (None, None, Some(ESC)));
        assert_eq!(tool(Some("agy")), None, "agy reports itself as antigravity");
        assert_eq!(tool(Some("opencode")), None);
        assert_eq!(tool(None), None);
        assert_eq!((Keys::Enter.enter(), Keys::Enter.keys()), (true, &[][..]));
        assert_eq!((ESC.enter(), ESC.keys()), (false, &["Esc"][..]));
    }

    #[test]
    fn agy_enter_depends_on_its_setting() {
        let q = |s: Option<Value>, u: Result<Option<Value>, ()>| AgyQueued::of(s.as_ref(), u.as_ref().map(Option::as_ref).map_err(|_| ()));
        // Its default is the queue: no file, or a file that names none.
        assert_eq!(q(None, Ok(None)), AgyQueued::Queue);
        assert_eq!(q(None, Ok(Some(json!({"model": "x"})))), AgyQueued::Queue);
        assert_eq!(q(None, Ok(Some(json!({"queuedMessages": "queue"})))), AgyQueued::Queue);
        assert_eq!(q(None, Ok(Some(json!({"queuedMessages": "send-immediately"})))), AgyQueued::SendNow);
        // The session's settings win when they name it; else the user's count.
        assert_eq!(q(Some(json!({"queuedMessages": "send-immediately"})), Ok(Some(json!({"queuedMessages": "queue"})))), AgyQueued::SendNow);
        assert_eq!(q(Some(json!({"toolPermission": "auto"})), Ok(Some(json!({"queuedMessages": "send-immediately"})))), AgyQueued::SendNow);
        // What cannot be told.
        assert_eq!(q(None, Err(())), AgyQueued::Unknown);
        assert_eq!(q(None, Ok(Some(json!("x")))), AgyQueued::Unknown);
        assert_eq!(q(None, Ok(Some(json!({"queuedMessages": "later"})))), AgyQueued::Unknown);
        assert_eq!(q(Some(json!({"queuedMessages": 1})), Ok(None)), AgyQueued::Unknown);
        // Its Return and Alt-m swap with it.
        let keys = |a| tool_for(Some(AGY), a).map(|t| (t.say, t.queue, t.stop));
        assert_eq!(keys(AgyQueued::Queue), Some((Some(ALT_M), Some(Keys::Enter), Some(ESC))));
        assert_eq!(keys(AgyQueued::SendNow), Some((Some(Keys::Enter), Some(ALT_M), Some(ESC))));
        assert_eq!(keys(AgyQueued::Unknown), Some((None, None, Some(ESC))));
        // At work: by its setting; not read, nothing goes then.
        let at_work = || host_of("working", Some(AGY));
        assert_eq!(want_at(at_work(), false, AgyQueued::Queue), Ok(SendHow::Say(ALT_M)));
        assert_eq!(want_at(at_work(), true, AgyQueued::Queue), Ok(SendHow::Queue(Keys::Enter)));
        assert_eq!(want_at(at_work(), false, AgyQueued::SendNow), Ok(SendHow::Say(Keys::Enter)));
        assert_eq!(want_at(at_work(), true, AgyQueued::SendNow), Ok(SendHow::Queue(ALT_M)));
        assert_eq!(want_at(at_work(), false, AgyQueued::Unknown), Err(WORKING));
        assert_eq!(want_at(at_work(), true, AgyQueued::Unknown), Err(WORKING));
        // Free: as any line, whatever it is set to.
        let free = || host_of("idle", Some(AGY));
        assert_eq!(want_at(free(), true, AgyQueued::Unknown), Ok(SendHow::Reply { seq: 7 }));
        assert_eq!(want_at(free(), false, AgyQueued::Unknown), Ok(SendHow::Reply { seq: 7 }));
    }

    /// [`can_send`] for the Host as `row`, 100 s after the component started and saw it, nobody typing.
    fn want_at(row: TermRow, queue: bool, agy: AgyQueued) -> Result<SendHow, &'static str> {
        let mut mem = Mem::new(Waits::default(), T0);
        mem.see(&cfg(), std::slice::from_ref(&row), false, true, T0 + 100);
        can_send(&row, &mem, T0 + 100, queue, agy)
    }

    #[test]
    fn queue_while_free_is_a_reply() {
        for app in ["claude-code", "codex", "opencode"] {
            assert_eq!(want_at(host_of("idle", Some(app)), true, AgyQueued::Unknown), Ok(SendHow::Reply { seq: 7 }), "{app}");
        }
    }

    #[test]
    fn queue_while_working_uses_the_queue_keys() {
        assert_eq!(want_at(host_of("working", Some("codex")), true, AgyQueued::Unknown), Ok(SendHow::Queue(Keys::Seq(&["Tab"]))));
        assert_eq!(SendHow::Queue(Keys::Enter).word(), "queue");
        assert_eq!(SendHow::Say(Keys::Enter).word(), "say");
        assert_eq!(SendHow::Reply { seq: 1 }.word(), "reply");
    }

    /// Not sent as `Say` instead: the line was asked to wait for the turn.
    #[test]
    fn queue_for_a_tool_without_queue_keys_is_working() {
        assert_eq!(want_at(host_of("working", Some("claude-code")), true, AgyQueued::Unknown), Err(WORKING));
    }

    #[test]
    fn say_for_a_tool_not_in_the_table_is_working() {
        for app in [None, Some("opencode"), Some("gemini")] {
            assert_eq!(want_at(host_of("working", app), false, AgyQueued::Queue), Err(WORKING), "{app:?}");
            assert_eq!(want_at(host_of("working", app), true, AgyQueued::Queue), Err(WORKING), "{app:?}");
        }
    }

    fn row(v: Value) -> TermRow {
        let mut r = json!({"id": "term:pty:1", "name": "host", "fg": "zsh", "shell": true, "prompt": false});
        r.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        serde_json::from_value(r).unwrap()
    }

    /// The shell in front, at an empty prompt.
    fn prompt() -> TermRow {
        row(json!({"prompt": true}))
    }

    /// The shell in front, with something on the line.
    fn half_typed() -> TermRow {
        row(json!({}))
    }

    /// Another program in front.
    fn vim() -> TermRow {
        row(json!({"fg": "vim", "shell": false}))
    }

    /// The Host in front; `state` began at `since`.
    fn host(state: &str, seq: u64, since: u64) -> TermRow {
        row(json!({"fg": "claude", "shell": false, "ps": {"state": state, "seq": seq, "since": since}}))
    }

    /// How long a turn has been at work (reliability step 1 §6.1): from its `since`; none unless it is at work.
    #[test]
    fn working_for_counts_from_since() {
        assert_eq!(working_for(&host("working", 4, T0), T0 + 660), Some(660));
        assert_eq!(working_for(&host("idle", 4, T0), T0 + 660), None);
        assert_eq!(working_for(&host("blocked", 4, T0), T0 + 660), None);
        assert_eq!(working_for(&host_without_status(), T0 + 660), None);
        assert_eq!(working_for(&host("working", 4, T0 + 5), T0), Some(0), "a status from a clock a little ahead");
    }

    fn host_without_status() -> TermRow {
        row(json!({"fg": "claude", "shell": false}))
    }

    fn type_it() -> Action {
        Action::Type { term: "term:pty:1".into() }
    }

    #[test]
    fn the_screen_is_read_only_of_the_one_host_not_at_work() {
        let c = cfg();
        let (idle, error, working) = (host("idle", 4, T0), host("error", 4, T0), host("working", 4, T0));
        assert_eq!(at_rest(&c, std::slice::from_ref(&idle), false), Rest::At(&idle));
        assert_eq!(at_rest(&c, std::slice::from_ref(&error), false), Rest::At(&error));
        assert_eq!(at_rest(&c, &[host_without_status()], false), Rest::At(&host_without_status()));
        assert_eq!(at_rest(&c, std::slice::from_ref(&working), false), Rest::Unsure, "at work");
        assert_eq!(at_rest(&c, &[idle.clone(), TermRow { id: "term:pty:2".into(), ..idle.clone() }], false), Rest::Unsure);
        assert_eq!(at_rest(&c, &[], true), Rest::Unsure, "a holder did not answer");
        assert_eq!(at_rest(&c, &[], false), Rest::Gone);
        assert_eq!(at_rest(&c, &[TermRow { name: "host-2".into(), ..idle }], false), Rest::Gone);
    }

    #[test]
    fn the_greeting_goes_to_the_one_host_not_at_a_question() {
        let c = cfg();
        assert_eq!(greet_to(&c, &[host("idle", 4, T0)]), Some(("term:pty:1".into(), 4)));
        assert_eq!(greet_to(&c, &[host("blocked", 4, T0)]), None);
        assert_eq!(greet_to(&c, &[host_without_status()]), None);
        assert_eq!(greet_to(&c, &[host("idle", 4, T0), host("idle", 5, T0)]), None);
        assert_eq!(greet_to(&c, &[]), None);
    }

    fn push(seq: u64) -> Action {
        Action::Push { term: "term:pty:1".into(), seq }
    }

    fn remind_unsent() -> Action {
        Action::Remind { term: "term:pty:1".into() }
    }

    fn degraded(why: &str) -> Action {
        Action::Degraded(why.into())
    }

    /// Each reason comes with its code (i18n spec §2.3); a wait is said in minutes or in seconds, and its number is the
    /// code's `n`.
    #[test]
    fn the_reasons_have_codes() {
        use crate::components::Coded;
        let codes = |w: &Why| Coded::list(&w.say_codes);
        assert_eq!((said(NO_DIR).say.as_str(), codes(&said(NO_DIR))), (NO_DIR, json!([{"code": "comp_no_dir", "args": {}}])));
        assert_eq!(codes(&said(TERM_OFF)), json!([{"code": "comp_term_off", "args": {}}]));
        assert_eq!(codes(&said("别的")), json!([]));
        let w = open_failed(60);
        assert_eq!((w.say.as_str(), codes(&w)), ("终端窗口没有开出来，1 分钟后再试", json!([{"code": "comp_open_failed_min", "args": {"n": 1}}])));
        let w = open_failed(90);
        assert_eq!((w.say.as_str(), codes(&w)), ("终端窗口没有开出来，90 秒后再试", json!([{"code": "comp_open_failed_sec", "args": {"n": 90}}])));
    }

    /// The component over time, in seconds since it started. A line of `say` in the settings stands for a job every so
    /// often: it is queued as the scheduler would (from the start, then from each time it was due), once at a time.
    struct Sim {
        cfg: HostCfg,
        mem: Mem,
        busy: bool,
        dir_ok: bool,
        next_line: u64,
    }

    impl Sim {
        /// One that already knows that no reminder stands.
        fn new(cfg: HostCfg) -> Sim {
            let mut s = Sim::started(cfg);
            s.mem.cleared(T0);
            s
        }

        fn started(cfg: HostCfg) -> Sim {
            let every = cfg.say.as_ref().map_or(0, |s| s.every);
            let mut mem = Mem::new(Waits::default(), T0);
            mem.sends = cfg.say.is_some();
            Sim { cfg, mem, busy: false, dir_ok: true, next_line: T0 + every }
        }

        /// A line due now.
        fn queue(&mut self) {
            self.mem.lines.push_back(("j".into(), "x".into()));
        }

        /// What is decided at `t`; nothing is done about it.
        fn at(&mut self, t: u64, terms: &[TermRow]) -> Vec<Action> {
            if let Some(every) = self.cfg.say.as_ref().map(|s| s.every) {
                if T0 + t >= self.next_line {
                    if self.mem.lines.is_empty() {
                        self.queue();
                    }
                    self.next_line = T0 + t + every;
                }
            }
            self.mem.see(&self.cfg, terms, self.busy, self.dir_ok, T0 + t);
            next(&self.cfg, terms, &self.mem, T0 + t)
        }

        fn open_ok(&mut self, t: u64) {
            self.mem.opened(Ok(()), T0 + t);
        }

        fn open_err(&mut self, t: u64, e: &str) {
            self.mem.opened(Err(e.into()), T0 + t);
        }

        /// The start command sent at `t` from the empty prompt, as `at` must have decided.
        fn types(&mut self, t: u64) {
            assert_eq!(self.at(t, &[prompt()]), [type_it()], "at {t}");
            self.mem.typed(Ok(()), T0 + t, T0 + t);
        }
    }


    fn wake(seq: u64) -> Action {
        Action::Wake { term: "term:pty:1".into(), seq }
    }

    fn nudge() -> Action {
        Action::Nudge { term: "term:pty:1".into() }
    }

    /// host-rename-fix: a terminal this run opened, its shell in front and its line never empty since (what a new
    /// window sent by itself kept it so): once the shell had `Waits::settle` to start, one Return for a new prompt, and the
    /// start command goes at that prompt. Never twice; what is in the line is told as before.
    #[test]
    fn a_new_terminal_whose_line_was_never_empty_gets_one_return() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        assert_eq!(s.at(0, &[]), [Action::Open]);
        s.open_ok(0);
        assert_eq!(s.at(2, &[half_typed()]), []);
        // win-host-launch: not a whole settle (WinMan waited 31 s for it), only past the window's first seconds.
        assert_eq!(s.at(4, &[half_typed()]), [], "the window may still send something");
        assert_eq!(s.at(5, &[half_typed()]), [nudge()]);
        s.mem.nudged(None);
        assert_eq!(s.at(7, &[prompt()]), [type_it()]);
        // The Return brought no new prompt: once only, then the line is told as before.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        s.at(2, &[half_typed()]);
        assert_eq!(s.at(40, &[half_typed()]), [nudge()]);
        s.mem.nudged(None);
        assert_eq!(s.at(41, &[half_typed()]), []);
        assert_eq!(s.at(62, &[half_typed()]), [degraded(LINE_NOT_EMPTY)]);
    }

    /// win-host-launch: the screen showed no empty prompt yet (a shell still starting): tried again at the next look, and
    /// given up once the shell had `Waits::settle` to start.
    #[test]
    fn a_return_not_sent_for_a_screen_without_a_prompt_is_tried_again() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        s.at(2, &[half_typed()]);
        assert_eq!(s.at(5, &[half_typed()]), [nudge()]);
        s.mem.nudge_missed(T0 + 5);
        assert_eq!(s.at(10, &[half_typed()]), [nudge()]);
        s.mem.nudge_missed(T0 + 10);
        assert_eq!(s.at(30, &[half_typed()]), [nudge()]);
        s.mem.nudge_missed(T0 + 30);
        assert!(!s.at(40, &[half_typed()]).contains(&nudge()));
    }

    /// Somebody typed into the new terminal after its first seconds (from the phone, say): no Return over it. One opened
    /// again in the same run gets its own.
    #[test]
    fn no_return_over_typing_and_one_for_each_open() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        let typed_at = |t: u64| TermRow { input: Some(T0 + t), ..half_typed() };
        s.at(2, &[typed_at(1)]);
        assert_eq!(s.at(40, &[typed_at(1)]), [nudge()], "the window's own, in its first seconds");
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        s.at(2, &[half_typed()]);
        for t in [40, 100] {
            assert!(!s.at(t, &[typed_at(20)]).contains(&nudge()), "{t}");
        }
        // The Return it sent is its own: nobody else typed.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        s.at(2, &[half_typed()]);
        assert_eq!(s.at(40, &[half_typed()]), [nudge()]);
        s.mem.nudged(Some((T0 + 40, T0 + 40)));
        s.at(41, &[typed_at(40)]);
        assert!(s.mem.others.is_none());
        // Gone (after it stayed long enough to count as opened), and opened again: the new terminal gets one too.
        s.at(100, &[typed_at(40)]);
        assert_eq!(s.at(200, &[]), [Action::Open]);
        s.open_ok(200);
        s.at(202, &[typed_at(40)]);
        assert_eq!(s.at(240, &[typed_at(40)]), [nudge()]);
    }

    /// Not for a terminal that was there before (somebody's half a command), nor once the start command went to it.
    #[test]
    fn no_return_for_a_terminal_it_did_not_open_or_typed_into() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        for t in [0, 40, 100] {
            assert!(!s.at(t, &[half_typed()]).contains(&nudge()), "{t}");
        }
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        s.types(2);
        for t in [40, 100, 200] {
            assert!(!s.at(t, &[half_typed()]).contains(&nudge()), "{t}");
        }
        // Another program in front, or a holder that does not say.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[]);
        s.open_ok(0);
        for t in [2, 40, 100] {
            assert!(!s.at(t, &[vim()]).contains(&nudge()), "{t}");
            assert!(!s.at(t, &[row(json!({"prompt": null}))]).contains(&nudge()), "{t}");
        }
    }

    #[test]
    fn an_empty_shell_prompt_is_told_from_the_screen() {
        let at_end = |row: &str| row.chars().count() as u64;
        let page = |text: String, cx: u64, cy: u64| json!({"text": text, "cx": cx, "cy": cy});
        let ps = "PS C:\\Users\\x> ";
        for p in [ps, "me@mac ~ % ", "me@mac:~$ ", "root@h:/# ", "~/w ❯ "] {
            let text = format!("Windows PowerShell\n\n{p}\n\n");
            assert!(shell_line_empty(&page(text.clone(), at_end(p), 2)), "{p:?}");
            assert!(shell_line_empty(&page(text, at_end(p.trim_end()), 2)), "{p:?} at its last character");
        }
        for (row, why) in [
            (format!("{ps}a"), "a character typed"),
            (format!("{ps}[1;1R"), "a report the shell took for keys"),
            (format!("{ps}a>"), "the prompt's end typed again"),
            ("Windows PowerShell".into(), "no prompt"),
            (String::new(), "an empty row"),
        ] {
            assert!(!shell_line_empty(&page(format!("x\n{row}\n"), at_end(&row), 1)), "{why}");
        }
        assert!(!shell_line_empty(&page(format!("{ps}\n"), 3, 0)), "the cursor in the prompt");
        assert!(!shell_line_empty(&page(format!("{ps}\nmore"), at_end(ps), 0)), "something under it");
        assert!(!shell_line_empty(&page(format!("{ps}\n"), at_end(ps), 5)), "the cursor under the screen");
        assert!(!shell_line_empty(&json!({"text": ps, "cx": 3})), "no cursor row");
        assert!(!shell_line_empty(&json!({"error": "gone"})));
    }

    /// 立即上岗: a terminal that is gone is opened again at once, not after the wait; a start that keeps failing is typed
    /// again at once.
    #[test]
    fn hurry_lets_the_waits_go() {
        let mut s = Sim::new(cfg());
        assert_eq!(s.at(0, &[]), [Action::Open]);
        s.open_err(0, "boom");
        assert!(!s.at(5, &[]).contains(&Action::Open), "it waits");
        s.mem.hurry();
        assert_eq!(s.at(6, &[])[0], Action::Open);
        s.open_ok(6);
        s.types(7);
        // Ended three times in a row: it waits 10 minutes.
        for t in [8, 9, 10] {
            s.at(t, &[host_without_status()]);
            s.at(t, &[prompt()]);
            s.mem.typed(Ok(()), T0 + t, T0 + t);
        }
        assert_eq!(s.mem.start_fails(), 3);
        assert_eq!(s.at(11, &[prompt()]), [degraded(STARTS_FAILED)]);
        s.mem.hurry();
        assert_eq!(s.mem.start_fails(), 0);
        s.types(12);
    }

    #[test]
    fn the_line_takes_another_start() {
        let c = cfg_of(json!({"start": ["claude", "--model", "x"]}));
        assert_eq!(c.line(), c.line_of(&c.start, None));
        let pinned = c.line_of(&["claude".into(), "--resume".into(), "id".into()], None);
        assert!(pinned.ends_with("'claude' '--model' 'claude-opus-5-6' '--effort' 'high' '--resume' 'id'") || cfg!(windows), "{pinned}");
    }

    /// The Host's AI CLI starts on the table's default when its start command names no model (model tier spec §3), also by
    /// a path, which no function of the shell's catches; one it names, and other programs, are left as they are.
    #[cfg(not(windows))]
    #[test]
    fn the_host_starts_on_the_default_model() {
        let line = |start: Value| cfg_of(json!({"dir": "/h", "start": start})).line();
        assert_eq!(line(json!(["claude"])), "cd '/h' && 'claude' '--model' 'claude-opus-5-6' '--effort' 'high'");
        assert_eq!(
            line(json!(["/usr/local/bin/codex", "--sandbox", "workspace-write"])),
            "cd '/h' && '/usr/local/bin/codex' '-m' 'gpt-6.2-sol' '-c' 'model_reasoning_effort=high' '--sandbox' 'workspace-write'"
        );
        assert_eq!(line(json!(["agy"])), "cd '/h' && 'agy' '--model' 'gemini-4-neon-high'");
        assert_eq!(line(json!(["claude", "--model", "claude-sonnet-5-5"])), "cd '/h' && 'claude' '--model' 'claude-sonnet-5-5'");
        assert_eq!(line(json!(["codex", "-c", "model=gpt-6-luna"])), "cd '/h' && 'codex' '-c' 'model=gpt-6-luna'");
        assert_eq!(line(json!(["opencode"])), "cd '/h' && 'opencode'");
        // A conversation taken up keeps the default too, and its handle.
        let c = cfg_of(json!({"dir": "/h", "start": ["claude"]}));
        let convo = rapp_term::pty::saved::Convo { prog: "claude".into(), how: "id".into(), value: "u-1".into() };
        let back = rapp_term::pty::resume::back_argv(&c.start, &convo).unwrap();
        assert_eq!(c.line_of(&back, None), "cd '/h' && 'claude' '--model' 'claude-opus-5-6' '--effort' 'high' '--resume' 'u-1'");
    }

    /// A Host seen at `t0`, then woken at `t`.
    fn woken(say: Value, t0: u64, before: TermRow, t: u64, after: TermRow) -> Vec<Action> {
        let mut s = Sim::new(cfg_of(json!({"say": say, "patrol": true})));
        s.at(t0, &[before]);
        s.mem.wake = Some("巡检：x".into());
        s.at(t, &[after])
    }

    #[test]
    fn a_wake_goes_when_idle() {
        // Without a line of `say` too.
        assert_eq!(woken(Value::Null, 0, host("idle", 3, T0), 60, host("idle", 3, T0)), [wake(3)]);
        // Before the line that is due.
        assert_eq!(woken(json!({"every_minutes": 1, "text": "x"}), 0, host("idle", 3, T0), 15 * MIN, host("idle", 4, T0)), [wake(4)]);
        // Somebody typed lately: later.
        let mut s = Sim::new(cfg_of(json!({"say": null, "patrol": true})));
        s.at(0, &[host("idle", 3, T0)]);
        s.mem.wake = Some("巡检：x".into());
        let typed = TermRow { input: Some(T0 + 50), ..host("idle", 3, T0) };
        assert_eq!(s.at(60, std::slice::from_ref(&typed)), []);
        assert_eq!(s.at(60 + 5 * MIN, &[typed]), [wake(3)]);
    }

    #[test]
    fn a_wake_waits_while_working_then_goes_after_15_min() {
        let mut s = Sim::new(cfg_of(json!({"say": null, "patrol": true})));
        s.at(0, &[host("idle", 3, T0)]);
        s.mem.wake = Some("巡检：x".into());
        assert_eq!(s.at(60, &[host("working", 4, T0 + 60)]), []);
        assert_eq!(s.at(14 * MIN, &[host("working", 4, T0 + 60)]), []);
        assert_eq!(s.at(16 * MIN + 60, &[host("working", 4, T0 + 60)]), [wake(4)]);
        assert_eq!(s.at(32 * MIN, &[host("done", 5, T0 + 32 * MIN)]), [wake(5)]);
    }

    #[test]
    fn a_wake_never_at_blocked() {
        assert_eq!(woken(Value::Null, 0, host("idle", 3, T0), 9000, host("blocked", 4, T0)), []);
        assert_eq!(woken(Value::Null, 0, host("idle", 3, T0), 9000, host_without_status()), []);
    }

    #[test]
    fn a_wake_goes_before_a_line_and_the_line_next() {
        let mut s = Sim::new(cfg_of(json!({"say": null, "patrol": true})));
        s.at(0, &[host("idle", 3, T0)]);
        s.mem.wake = Some("巡检：x".into());
        s.queue();
        assert_eq!(s.at(10 * MIN, &[host("idle", 3, T0)]), [wake(3)]);
        s.mem.pushed(Ok(()), T0 + 10 * MIN, T0 + 10 * MIN);
        s.mem.wake = None;
        assert_eq!(s.at(10 * MIN + 30, &[host("idle", 4, T0)]), [push(4)]);
        assert_eq!(s.mem.line_sent(Ok(()), T0 + 10 * MIN + 30, T0 + 10 * MIN + 30).as_deref(), Some("j"));
        assert_eq!(s.at(11 * MIN, &[host("idle", 5, T0)]), [], "one line, sent once");
        // One that was surely not sent stays first.
        s.queue();
        assert_eq!(s.at(12 * MIN, &[host("idle", 5, T0)]), [push(5)]);
        assert_eq!(s.mem.line_sent(Err("changed".into()), T0 + 12 * MIN, T0 + 12 * MIN), None);
        assert_eq!(s.mem.lines.len(), 1);
        assert!(maybe_sent(&Ok(())) && maybe_sent(&Err("stopped".into())) && !maybe_sent(&Err(TYPED.into())) && !maybe_sent(&Err("changed".into())));
    }

    #[test]
    fn present_follows_the_host_run() {
        let present = |terms: &[&[TermRow]]| {
            let mut s = Sim::new(cfg());
            for (i, t) in terms.iter().enumerate() {
                s.at(i as u64 * 30, t);
            }
            s.mem.present() == Some(true)
        };
        assert!(present(&[&[host("idle", 3, T0)]]));
        assert!(present(&[&[host("blocked", 3, T0)]]));
        assert!(!present(&[&[prompt()]]));
        assert!(!present(&[&[host("idle", 3, T0)], &[prompt()]]));
        // An editor the Host opened.
        assert!(present(&[&[host("idle", 3, T0)], &[vim()]]));
        assert!(!present(&[&[vim()]]));
        assert!(!present(&[&[host("idle", 3, T0)], &[]]));
        let two = [host("idle", 3, T0), TermRow { id: "term:pty:2".into(), ..host("idle", 3, T0) }];
        // Another of the name that comes later is not the Host's: it is still there in its own (one-host-terminal spec).
        assert!(present(&[&[host("idle", 3, T0)], &two]));
        // Both from the first look: which is the Host's is for the user to say.
        assert!(!present(&[&two]));
    }

    #[test]
    fn present_is_unknown_until_a_clear_answer() {
        let mut s = Sim::new(cfg());
        s.busy = true;
        s.at(0, &[]);
        assert_eq!(s.mem.present(), None);
        s.busy = false;
        s.at(30, &[host("idle", 3, T0)]);
        assert_eq!(s.mem.present(), Some(true));
        // No answer again later: the last one stands.
        s.busy = true;
        s.at(60, &[]);
        assert_eq!(s.mem.present(), Some(true));
        s.busy = false;
        s.at(90, &[]);
        assert_eq!(s.mem.present(), Some(false));
    }

    #[test]
    fn patrol_setting_parses_and_old_configs_stay() {
        assert!(cfg_of(json!({"patrol": true})).patrol);
        assert!(!cfg_of(json!({})).patrol);
        assert!(!cfg_of(json!({"patrol": false})).patrol);
        assert!(parse(json!({"patrol": 1})).is_err());
        assert!(parse(json!({"patrol": "yes"})).is_err());
    }

    #[test]
    fn one_look() {
        let named = |name: &str, r: TermRow| TermRow { name: name.into(), ..r };
        let two = || vec![prompt(), TermRow { id: "term:pty:2".into(), ..prompt() }];
        // (what, the settings, the terminals seen first, those seen `t` later, t, what is then decided)
        type Case = (&'static str, Value, Vec<TermRow>, Vec<TermRow>, u64, Vec<Action>);
        let cases: Vec<Case> = vec![
            ("no terminal: open", json!({}), vec![], vec![], 0, vec![Action::Open]),
            ("an empty prompt: start it", json!({}), vec![prompt()], vec![prompt()], 0, vec![type_it()]),
            ("patrol due", json!({}), vec![host("idle", 3, T0)], vec![host("idle", 4, T0)], 15 * MIN, vec![push(4)]),
            ("patrol not due", json!({}), vec![host("idle", 3, T0)], vec![host("idle", 4, T0)], 15 * MIN - 1, vec![]),
            ("patrol is off", json!({"say": null}), vec![host("idle", 3, T0)], vec![host("idle", 3, T0)], 90_000, vec![]),
            // A question is for 需要你, as any terminal's: the component says nothing of it.
            ("blocked for long", json!({}), vec![], vec![host("blocked", 3, T0)], 9000, vec![]),
            // 1. Never answers for the user: a line long due is not sent to a question.
            ("blocked, line due", json!({}), vec![host("idle", 3, T0)], vec![host("blocked", 4, T0)], 9000, vec![]),
            ("no status, patrol due", json!({}), vec![host("idle", 3, T0)], vec![host_without_status()], 900, vec![]),
            // 2. Another program has the name.
            ("another program", json!({}), vec![], vec![vim()], 900, vec![degraded(OTHER_PROGRAM)]),
            ("another program, with a status", json!({}), vec![], vec![TermRow { fg: Some("codex".into()), ..host("idle", 1, T0) }], 900, vec![degraded(OTHER_PROGRAM)]),
            ("the shell was replaced", json!({}), vec![], vec![row(json!({"fg": "vim"}))], 900, vec![degraded(OTHER_PROGRAM)]),
            ("a program with no name", json!({}), vec![], vec![row(json!({"fg": null, "shell": false}))], 900, vec![degraded(OTHER_PROGRAM)]),
            // 3. Only the very name.
            ("only host-2", json!({}), vec![], vec![named("host-2", prompt())], 0, vec![Action::Open]),
            ("host-2 as well", json!({}), vec![], vec![named("host-2", vim()), prompt()], 0, vec![type_it()]),
            ("two of them", json!({}), two(), two(), 900, vec![degraded(SAME_NAME)]),
            // 4. Never after half a command.
            ("half a command", json!({}), vec![half_typed()], vec![half_typed()], 59, vec![]),
            ("half a command, 60 s", json!({}), vec![half_typed()], vec![half_typed()], 60, vec![degraded(LINE_NOT_EMPTY)]),
            ("not looked up yet", json!({}), vec![], vec![row(json!({"fg": null, "shell": null}))], 0, vec![]),
            ("an old holder", json!({}), vec![], vec![row(json!({"prompt": null}))], 0, vec![degraded(OLD_TERMINAL)]),
            ("the Host in an old holder", json!({}), vec![host("idle", 3, T0)], vec![TermRow { prompt: None, ..host("idle", 3, T0) }], 900, vec![push(3)]),
            // The terminal's own process is the Host (`rapp-term run --name host -- claude`).
            ("run without a shell", json!({}), vec![host("idle", 3, T0)], vec![TermRow { shell: Some(true), ..host("idle", 3, T0) }], 900, vec![push(3)]),
            // `start` is a shell: the terminal's own one at its prompt is not the Host.
            ("a shell as the Host", json!({"start": ["/bin/zsh", "x.sh"]}), vec![], vec![prompt()], 0, vec![type_it()]),
            ("a path as start", json!({"start": ["/opt/bin/claude", "-c"]}), vec![host("idle", 3, T0)], vec![host("idle", 3, T0)], 900, vec![push(3)]),
            ("the Host with no status, 2 minutes", json!({}), vec![host_without_status()], vec![host_without_status()], 120, vec![degraded(NO_STATUS)]),
            ("the Host with no status, less", json!({}), vec![host_without_status()], vec![host_without_status()], 119, vec![]),
            ("no status, no patrol", json!({"say": null}), vec![host_without_status()], vec![host_without_status()], 900, vec![]),
        ];
        for (what, v, first, then, t, want) in cases {
            let mut s = Sim::new(cfg_of(v));
            s.at(0, &first);
            assert_eq!(s.at(t, &then), want, "{what}");
        }
    }

    #[test]
    fn nothing_is_opened_while_a_holder_gives_no_answer() {
        let mut s = Sim::new(cfg());
        s.busy = true;
        assert_eq!(s.at(0, &[]), []);
        // What is seen is acted on: a holder can stay silent for as long as it lives.
        assert_eq!(s.at(30, &[prompt()]), [type_it()]);
        s.busy = false;
        assert_eq!(s.at(60, &[]), [Action::Open]);
    }

    #[test]
    fn a_failed_open_waits_longer_each_time() {
        let mut s = Sim::new(cfg());
        let mut t = 0;
        for (wait, why) in [(60, "1 分钟"), (120, "2 分钟"), (300, "5 分钟"), (300, "5 分钟")] {
            assert!(s.at(t, &[]).contains(&Action::Open), "at {t}");
            s.open_err(t, "the terminal window did not start in 10 s");
            let why = degraded(&format!("终端窗口没有开出来，{why}后再试"));
            assert_eq!(s.at(t + wait - 1, &[]), std::slice::from_ref(&why));
            // Still shown while it is tried again.
            assert_eq!(s.at(t + wait, &[]), [Action::Open, why]);
            t += wait;
        }
    }

    #[test]
    fn why_a_window_did_not_open() {
        let asking = "系统在问能不能控制终端，到这台电脑上点「允许」";
        let dialog = format!("{} (SecurityAgent): x", sysdialog::PREFIX);
        for (e, why) in [
            (launch::NO_DESKTOP, "桌面没有登录，开不出终端窗口"),
            (launch::ASKING, asking),
            (launch::GHOSTTY_ASKING, asking),
            (launch::NO_ANSWER, asking),
            (launch::GHOSTTY_NO_ANSWER, asking),
            (launch::ITERM_ASKING, asking),
            (launch::ITERM_NO_ANSWER, asking),
            (launch::OFFSCREEN, "这台电脑的屏幕上不是这个账户，系统没法问授权；先在这台电脑上登录这个账户"),
            (&dialog, "这台电脑上弹出了系统的询问，去看一下"),
            (launch::GHOSTTY_DENIED, "系统不让 rApp 控制终端，到「系统设置 › 隐私与安全性 › 自动化」里打开"),
            // Allowed, only slow: nothing for the user to click.
            (launch::TERMINAL_SLOW, "终端窗口没有开出来，1 分钟后再试"),
            (launch::GHOSTTY_SLOW, "终端窗口没有开出来，1 分钟后再试"),
            (launch::ITERM_DENIED, "系统不让 rApp 控制终端，到「系统设置 › 隐私与安全性 › 自动化」里打开"),
            (launch::ITERM_SLOW, "终端窗口没有开出来，1 分钟后再试"),
            (rapp_term::config::OFF, "文字终端没有打开"),
            ("/h: anything else", "终端窗口没有开出来，1 分钟后再试"),
        ] {
            let mut s = Sim::new(cfg());
            s.open_err(0, e);
            assert_eq!(s.at(30, &[]), [degraded(why)], "{e}");
        }
    }

    #[test]
    fn an_open_that_tried_no_window_is_not_a_failed_one() {
        for e in ["text terminal busy", "name taken"] {
            let mut s = Sim::new(cfg());
            for t in [0, 30, 60] {
                assert_eq!(s.at(t, &[]), [Action::Open], "{e}");
                s.open_err(t, e);
            }
            // The first that failed waits as the first.
            s.open_err(90, "x");
            assert_eq!(s.at(149, &[]), [degraded("终端窗口没有开出来，1 分钟后再试")], "{e}");
            assert!(s.at(150, &[]).contains(&Action::Open), "{e}");
        }
    }

    #[test]
    fn a_look_that_stays_unclear_is_said_after_2_minutes() {
        let why = [degraded("有终端没有应答，看不清 Host 在不在，先不开新的")];
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.busy = true;
        assert_eq!(s.at(10, &[]), []);
        assert_eq!(s.at(129, &[]), []);
        assert_eq!(s.at(130, &[]), why);
        assert_eq!(s.at(9000, &[]), why);
        // Seen meanwhile: it starts over.
        assert_eq!(s.at(9030, &[host("idle", 1, T0)]), []);
        assert_eq!(s.at(9060, &[]), []);
        assert_eq!(s.at(9179, &[]), []);
        assert_eq!(s.at(9180, &[]), why);
        s.dir_ok = false;
        assert_eq!(s.at(9210, &[]), [degraded(NO_DIR)]);
        (s.busy, s.dir_ok) = (false, true);
        assert_eq!(s.at(9240, &[]), [Action::Open]);
    }

    #[test]
    fn an_open_whose_terminal_is_never_seen_is_a_failed_one() {
        let mut s = Sim::new(cfg());
        let mut t = 0;
        for wait in [60, 120, 300, 300] {
            assert!(s.at(t, &[]).contains(&Action::Open), "at {t}");
            s.open_ok(t);
            assert_eq!(s.at(t + 59, &[]), []);
            t += 60;
            assert!(matches!(&s.at(t, &[])[..], [Action::Degraded(w)] if w.say.starts_with("终端窗口没有开出来")));
            assert!(!s.at(t + wait - 1, &[]).contains(&Action::Open));
            t += wait;
        }
    }

    #[test]
    fn an_unseen_terminal_is_not_a_failed_open_while_a_holder_is_silent() {
        let mut s = Sim::new(cfg());
        s.open_ok(0);
        s.busy = true;
        assert_eq!(s.at(90, &[]), []);
        s.busy = false;
        assert_eq!(s.at(120, &[vim()]), [degraded(OTHER_PROGRAM)]);
    }

    #[test]
    fn failed_opens_are_forgotten_once_a_terminal_stays() {
        for (stays, wait) in [(59, 120), (60, 60)] {
            let mut s = Sim::new(cfg());
            s.open_err(0, "x");
            s.open_ok(60);
            s.at(62, &[half_typed()]);
            s.at(62 + stays, &[half_typed()]);
            // Gone: at once the next is opened when the last one had stayed; else that open failed too.
            let gone = s.at(130, &[]);
            assert_eq!(gone.contains(&Action::Open), stays == 60, "{gone:?}");
            if stays == 60 {
                s.open_err(130, "x");
            }
            assert!(!s.at(130 + wait - 1, &[]).contains(&Action::Open), "{stays}");
            assert!(s.at(130 + wait, &[]).contains(&Action::Open), "{stays}");
        }
    }

    #[test]
    fn a_missing_directory_stops_opening_and_starting() {
        let mut s = Sim::new(cfg());
        s.dir_ok = false;
        assert_eq!(s.at(0, &[]), [degraded("Host 的目录不见了")]);
        assert_eq!(s.at(30, &[prompt()]), [degraded("Host 的目录不见了")]);
        s.dir_ok = true;
        assert_eq!(s.at(60, &[prompt()]), [type_it()]);
    }

    #[test]
    fn a_start_is_not_sent_twice_within_30_s() {
        let mut s = Sim::new(cfg());
        s.types(0);
        assert_eq!(s.at(29, &[prompt()]), []);
        assert_eq!(s.at(30, &[prompt()]), [type_it()]);
    }

    #[test]
    fn three_short_starts_in_a_row_wait_10_minutes() {
        let mut s = Sim::new(cfg());
        s.types(0);
        s.types(30);
        // The third runs for a while, but not for 60 s.
        s.types(60);
        assert_eq!(s.at(90, &[host_without_status()]), []);
        let why = [degraded("启动命令连续 3 次没能跑起来，10 分钟后再试")];
        assert_eq!(s.at(119, &[prompt()]), why);
        assert_eq!(s.at(119 + 599, &[prompt()]), why);
        s.types(119 + 600);
        // One more that fails waits again.
        assert_eq!(s.at(749, &[prompt()]), why);
    }

    #[test]
    fn a_start_that_runs_60_s_begins_the_count_over() {
        let mut s = Sim::new(cfg());
        s.types(0);
        s.types(30);
        s.types(60);
        s.at(120, &[host("idle", 1, T0)]);
        s.types(150);
        s.types(180);
        s.types(210);
        assert_eq!(s.at(240, &[prompt()]), [degraded(STARTS_FAILED)]);
    }

    #[test]
    fn a_start_that_was_not_sent_is_not_a_failed_one() {
        let no_answer = "the terminal worker did not answer";
        for e in [rapp_term::config::OFF, "text terminal busy", "rapp-term did not start", no_answer] {
            let mut s = Sim::new(cfg());
            for t in (0..300).step_by(30) {
                assert_eq!(s.at(t, &[prompt()]), [type_it()], "{e} at {t}");
                s.mem.typed(Err(e.into()), T0 + t, T0 + t);
            }
        }
        // It was sent all the same: the terminal says when it last got something.
        for e in ["text terminal busy", no_answer] {
            let mut s = Sim::new(cfg());
            let after = |t: u64| [TermRow { input: Some(T0 + t), ..prompt() }];
            s.types(0);
            for t in [30, 60] {
                assert_eq!(s.at(t, &after(t - 30)), [type_it()], "{e} at {t}");
                s.mem.typed(Err(e.into()), T0 + t, T0 + t);
            }
            assert_eq!(s.at(90, &after(60)), [degraded(STARTS_FAILED)], "{e}");
        }
    }

    #[test]
    fn a_terminal_that_goes_with_its_start_is_a_failed_start() {
        let mut s = Sim::new(cfg());
        for (i, t) in [0, 100, 200].into_iter().enumerate() {
            let there = TermRow { id: format!("term:pty:{i}"), ..prompt() };
            assert!(matches!(s.at(t, &[there])[..], [Action::Type { .. }]));
            s.mem.typed(Ok(()), T0 + t, T0 + t);
            s.at(t + 30, &[]);
        }
        assert_eq!(s.at(300, &[prompt()]), [degraded(STARTS_FAILED)]);
    }

    #[test]
    fn a_host_running_when_the_component_starts_waits_one_interval() {
        let mut s = Sim::new(cfg());
        assert_eq!(s.at(0, &[host("idle", 3, 5)]), []);
        assert_eq!(s.at(899, &[host("idle", 3, 5)]), []);
        assert_eq!(s.at(900, &[host("idle", 3, 5)]), [push(3)]);
        s.mem.line_sent(Ok(()), T0 + 900, T0 + 900);
        assert_eq!(s.at(1799, &[host("idle", 5, 5)]), []);
        assert_eq!(s.at(1800, &[host("idle", 5, 5)]), [push(5)]);
    }

    #[test]
    fn a_host_the_component_started_gets_its_first_line_after_20_s() {
        let mut s = Sim::new(cfg());
        s.types(0);
        s.queue();
        assert_eq!(s.at(19, &[host("idle", 3, T0)]), []);
        assert_eq!(s.at(20, &[host("idle", 3, T0)]), [push(3)]);
    }

    #[test]
    fn a_host_started_by_hand_gets_a_line_soon() {
        let mut s = Sim::new(cfg());
        s.at(0, &[half_typed()]);
        s.queue();
        assert_eq!(s.at(30, &[host("idle", 3, T0)]), []);
        assert_eq!(s.at(50, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.line_sent(Ok(()), T0 + 50, T0 + 50);
        // An editor over it is not a new start.
        assert_eq!(s.at(80, &[vim()]), [degraded(OTHER_PROGRAM)]);
        assert_eq!(s.at(110, &[host("idle", 4, T0)]), []);
        // Another terminal is.
        let other = TermRow { id: "term:pty:2".into(), ..host("idle", 1, T0) };
        s.queue();
        assert_eq!(s.at(170, std::slice::from_ref(&other)), []);
        assert_eq!(s.at(190, &[other]), [Action::Push { term: "term:pty:2".into(), seq: 1 }]);
    }

    #[test]
    fn a_refused_patrol_is_tried_again() {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        assert_eq!(s.at(900, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.line_sent(Err("changed".into()), T0 + 900, T0 + 900);
        assert_eq!(s.at(930, &[host("idle", 4, T0)]), [push(4)]);
        // It became a question: nothing until that is over.
        s.mem.line_sent(Err("changed".into()), T0 + 930, T0 + 930);
        assert_eq!(s.at(960, &[host("blocked", 5, T0 + 940)]), []);
        assert_eq!(s.at(990, &[host("idle", 6, T0 + 980)]), [push(6)]);
    }

    #[test]
    fn typing_that_holds_the_patrol_up_is_said_after_10_minutes() {
        let idle = |seq| [host("idle", seq, T0)];
        let mut s = Sim::new(cfg());
        s.at(0, &idle(3));
        for t in [900, 930, 1499] {
            assert_eq!(s.at(t, &idle(3)), [push(3)], "at {t}");
            s.mem.line_sent(Err("typed".into()), T0 + t, T0 + t);
        }
        let why = degraded(UNSENT_INPUT);
        assert_eq!(s.at(1500, &idle(3)), [remind_unsent(), push(3), why.clone()]);
        // It could not be sent: tried again. Then once.
        assert_eq!(s.at(1510, &idle(3)), [remind_unsent(), push(3), why.clone()]);
        s.mem.reminded();
        assert_eq!(s.at(1520, &idle(3)), [push(3), why]);
        // Sent, so the status moved on: what was typed is gone.
        assert_eq!(s.at(1530, &idle(4)), [Action::Clear, push(4)]);
        s.mem.cleared(T0 + 1530);
        s.mem.line_sent(Err("typed".into()), T0 + 1530, T0 + 1530);
        assert_eq!(s.at(1560, &idle(4)), [push(4)]);
        s.mem.line_sent(Ok(()), T0 + 1560, T0 + 1560);
        assert_eq!(s.at(1799, &idle(4)), []);
    }

    /// One that is held up since 900, and whose reminder was sent at 1500.
    fn held_up() -> Sim {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        s.mem.line_sent(Err("typed".into()), T0 + 900, T0 + 900);
        assert_eq!(s.at(1500, &[host("idle", 3, T0)]), [remind_unsent(), push(3), degraded(UNSENT_INPUT)]);
        s.mem.reminded();
        s
    }

    #[test]
    fn the_reminder_of_unsent_input_goes_with_its_reason() {
        // The box was emptied, and the patrol sent at the same status.
        let mut s = held_up();
        s.mem.line_sent(Ok(()), T0 + 1530, T0 + 1530);
        assert_eq!(s.at(1560, &[host("idle", 3, T0)]), [Action::Clear]);
        // The Host ended, or its terminal.
        assert_eq!(held_up().at(1530, &[prompt()])[0], Action::Clear);
        assert_eq!(held_up().at(1530, &[])[0], Action::Clear);
        let mut s = held_up();
        s.busy = true;
        assert!(!s.at(1530, &[]).contains(&Action::Clear), "not seen, but it may be there");
        // It asks something: the reminder goes, and none comes of the question.
        let mut s = held_up();
        let q = [host("blocked", 4, T0 + 1510)];
        assert_eq!(s.at(1640, &q), [Action::Clear]);
        s.mem.cleared(T0 + 1640);
        assert_eq!(s.at(9000, &q), []);
    }

    #[test]
    fn nobody_is_reminded_while_typing() {
        let mut s = Sim::new(cfg());
        let typed = |t: u64| [TermRow { input: Some(T0 + t), ..host("idle", 3, T0) }];
        s.at(0, &typed(0));
        s.mem.line_sent(Err("typed".into()), T0 + 900, T0 + 900);
        assert_eq!(s.at(1500, &typed(1490)), [degraded(UNSENT_INPUT)]);
        assert_eq!(s.at(1790, &typed(1490)), [remind_unsent(), push(3), degraded(UNSENT_INPUT)]);
    }

    #[test]
    fn a_page_with_an_empty_box_tells_its_status() {
        let page = |row: &str, cx: u16| json!({"text": format!("───\n{row}\n───"), "cx": cx, "cy": 1, "st": {"state": "idle", "seq": 7}});
        assert_eq!(empty_box(&page("❯", 2)), Some(7));
        assert_eq!(empty_box(&page("❯ x", 3)), None);
        let mut p = page("❯", 2);
        p["st"] = Value::Null;
        assert_eq!(empty_box(&p), None);
        assert_eq!(empty_box(&json!({})), None);
    }

    #[test]
    fn a_patrol_sent_as_a_say_is_surely_refused_or_not() {
        for (e, want) in [
            ("asking", "changed"),
            ("changed", "changed"),
            ("gone", "changed"),
            ("not found", "changed"),
            ("busy", "typed"),
            ("old window", "typed"),
            ("unsure", "unsure"),
            ("the terminal worker did not answer", "the terminal worker did not answer"),
        ] {
            assert_eq!(say_error(e.into()), want);
            assert_eq!(refused(want), !["unsure", "the terminal worker did not answer"].contains(&want), "{e}");
        }
    }

    #[test]
    fn a_patrol_counts_as_sent_unless_it_was_surely_refused() {
        for (r, sent) in [
            (Ok(()), true),
            (Err("text terminal busy"), true),
            (Err("bad reply"), true),
            (Err("the terminal worker did not answer"), true),
            (Err("changed"), false),
            (Err("typed"), false),
            (Err("ended"), false),
            (Err("no such text terminal"), false),
            (Err("this window was opened by an older version and cannot take a reply"), false),
        ] {
            let mut s = Sim::new(cfg());
            s.at(0, &[host("idle", 3, T0)]);
            assert_eq!(s.at(900, &[host("idle", 3, T0)]), [push(3)]);
            s.mem.line_sent(r.map_err(String::from), T0 + 900, T0 + 900);
            // The status moved on: rapp-term would take a second one.
            for t in [930, 1799] {
                let want = if sent { vec![] } else { vec![push(4)] };
                assert_eq!(s.at(t, &[host("idle", 4, T0)]), want, "{r:?} at {t}");
            }
            assert_eq!(s.at(1800, &[host("idle", 4, T0)]), [push(4)], "{r:?}");
        }
    }

    #[test]
    fn the_components_own_patrol_is_not_unsent_input() {
        for first in [Ok(()), Err("text terminal busy".to_string())] {
            let mut s = Sim::new(cfg());
            s.at(0, &[host("idle", 3, T0)]);
            s.mem.line_sent(first, T0 + 900, T0 + 900);
            // The Host says nothing new: the last patrol is what was typed at this status.
            for t in [1800, 1830, 2400, 9000] {
                assert_eq!(s.at(t, &[host("idle", 3, T0)]), [push(3)], "at {t}");
                s.mem.line_sent(Err("typed".into()), T0 + t, T0 + t);
            }
            // At another status it was somebody else.
            assert_eq!(s.at(9030, &[host("idle", 4, T0)]), [push(4)]);
            s.mem.line_sent(Err("typed".into()), T0 + 9030, T0 + 9030);
            assert_eq!(s.at(9630, &[host("idle", 4, T0)]), [remind_unsent(), push(4), degraded(UNSENT_INPUT)]);
        }
    }

    #[test]
    fn no_patrol_while_somebody_is_typing() {
        let typed = |t: u64| [TermRow { input: Some(T0 + t), ..host("idle", 3, T0) }];
        // (what, when the last input was, when it is looked at, whether the patrol goes)
        for (what, input, t, goes) in [
            ("just now", 900, 900, false),
            ("less than 5 minutes ago", 700, 999, false),
            ("5 minutes ago", 700, 1000, true),
            ("long ago", 0, 900, true),
        ] {
            let mut s = Sim::new(cfg());
            s.at(0, &[host("idle", 3, T0)]);
            let want = if goes { vec![push(3)] } else { vec![] };
            assert_eq!(s.at(t, &typed(input)), want, "{what}");
        }
        // Waiting for it is not a problem to show, however long it goes on.
        let mut s = Sim::new(cfg());
        for t in (0..9000).step_by(30) {
            assert_eq!(s.at(t, &typed(t)), [], "at {t}");
        }
    }

    #[test]
    fn what_the_component_sends_is_nobodys_typing() {
        let typed = |seq, t: u64| [TermRow { input: Some(T0 + t), ..host("idle", seq, T0) }];
        // How long before the answer it was noted, and asked for.
        for (off, took) in [(0, 0), (0, 1), (1, 1), (4, 4), (2, 9), (9, 9)] {
            let mut s = Sim::new(cfg_of(json!({"say": null})));
            s.at(0, &[prompt()]);
            s.mem.typed(Ok(()), T0 + 10 - took, T0 + 10);
            s.at(10, &typed(3, 10 - off));
            s.queue();
            assert_eq!(s.at(30, &typed(3, 10 - off)), [push(3)], "{off}");
            s.mem.line_sent(Ok(()), T0 + 40 - took, T0 + 40);
            s.queue();
            assert_eq!(s.at(100, &typed(4, 40 - off)), [push(4)], "{off}");
            s.mem.line_sent(Ok(()), T0 + 100, T0 + 100);
            // Then somebody types.
            s.queue();
            assert_eq!(s.at(160, &typed(5, 110)), [], "{off}");
            assert_eq!(s.at(409, &typed(5, 110)), [], "{off}");
            assert_eq!(s.at(410, &typed(5, 110)), [push(5)], "{off}");
        }
        // Somebody's right after, or right before: not the component's, however short the wait for its answer was.
        for (t, own) in [(37, false), (39, true), (41, true), (42, false)] {
            let mut s = Sim::new(cfg_of(json!({"say": null})));
            s.at(0, &[prompt()]);
            s.at(10, &typed(3, 0));
            s.mem.line_sent(Ok(()), T0 + 40, T0 + 40);
            s.queue();
            assert_eq!(s.at(100, &typed(4, t)), if own { vec![push(4)] } else { vec![] }, "{t}");
        }
        // It is the component's also once the Host it went to has ended.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &typed(3, 0));
        s.mem.line_sent(Ok(()), T0 + 60, T0 + 60);
        s.at(90, &[TermRow { input: Some(T0 + 60), ..half_typed() }]);
        s.at(91, &typed(4, 60));
        s.queue();
        assert_eq!(s.at(111, &typed(4, 60)), [push(4)]);
    }

    #[test]
    fn a_line_waits_for_the_host_to_stop_working_but_not_for_ever() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[host("idle", 3, T0)]);
        s.queue();
        assert_eq!(s.at(60, &[host("working", 4, T0 + 60)]), []);
        assert_eq!(s.at(14 * MIN, &[host("working", 4, T0 + 60)]), []);
        // A status stuck at work: after 15 minutes it goes all the same (reliability step 1 §6.2).
        assert_eq!(s.at(16 * MIN + 60, &[host("working", 4, T0 + 60)]), [push(4)]);
        // It stops: at once.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[host("idle", 3, T0)]);
        s.queue();
        assert_eq!(s.at(60, &[host("working", 4, T0 + 60)]), []);
        assert_eq!(s.at(90, &[host("idle", 5, T0 + 90)]), [push(5)]);
    }

    #[test]
    fn a_new_component_clears_once_what_an_earlier_one_may_have_left() {
        let mut s = Sim::started(cfg());
        assert_eq!(s.at(0, &[host("blocked", 3, T0)]), [Action::Clear]);
        s.mem.cleared(T0);
        assert_eq!(s.at(30, &[host("idle", 4, T0 + 10)]), []);

        let mut s = Sim::started(cfg());
        assert_eq!(s.at(0, &[]), [Action::Clear, Action::Open]);
        // Without lines to send, there is no reminder it can have left.
        let mut s = Sim::started(cfg_of(json!({"say": null})));
        assert_eq!(s.at(0, &[]), [Action::Open]);
    }

    #[test]
    fn a_shell_that_is_starting_is_not_complained_about() {
        let mut s = Sim::new(cfg());
        s.at(0, &[half_typed()]);
        s.open_ok(100);
        assert_eq!(s.at(129, &[vim()]), []);
        assert_eq!(s.at(130, &[vim()]), [degraded(OTHER_PROGRAM)]);

        let mut s = Sim::new(cfg());
        s.at(0, &[half_typed()]);
        s.mem.typed(Ok(()), T0 + 50, T0 + 50);
        assert_eq!(s.at(79, &[half_typed()]), []);
        assert_eq!(s.at(80, &[half_typed()]), [degraded(LINE_NOT_EMPTY)]);
    }

    #[test]
    fn a_clock_set_back_only_starts_the_waits_over() {
        let back = T0 - 100_000;
        let look = |s: &mut Sim, now: u64, terms: &[TermRow]| {
            s.mem.see(&s.cfg, terms, false, true, now);
            next(&s.cfg, terms, &s.mem, now)
        };

        let mut s = Sim::new(cfg());
        s.open_err(0, "x");
        assert!(!look(&mut s, back, &[]).contains(&Action::Open));
        assert!(look(&mut s, back + 60, &[]).contains(&Action::Open));

        let mut s = Sim::new(cfg());
        s.types(0);
        assert_eq!(look(&mut s, back, &[prompt()]), []);
        assert_eq!(look(&mut s, back + 30, &[prompt()]), [type_it()]);

        // A Host first seen in what is now the future: its 20 s start over.
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        s.queue();
        assert_eq!(look(&mut s, back, &[host("idle", 3, T0)]), []);
        assert_eq!(look(&mut s, back + 20, &[host("idle", 3, T0)]), [push(3)]);

        // Somebody typed in what is now the future.
        let mut s = Sim::new(cfg_of(json!({"say": {"every_minutes": 1, "text": "x"}})));
        let typed = [TermRow { input: Some(T0), ..host("idle", 3, T0) }];
        s.at(0, &typed);
        s.queue();
        assert_eq!(look(&mut s, back, &typed), []);
        assert_eq!(look(&mut s, back + 299, &typed), []);
        assert_eq!(look(&mut s, back + 300, &typed), [push(3)]);

        let mut s = Sim::new(cfg());
        s.busy = true;
        s.at(0, &[]);
        s.mem.see(&s.cfg, &[], true, true, back);
        s.mem.see(&s.cfg, &[], true, true, back + 120);
        assert_eq!(next(&s.cfg, &[], &s.mem, back + 120), [degraded(UNCLEAR)]);
    }

    #[test]
    fn a_long_sleep_sends_one_patrol() {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        assert_eq!(s.at(100_000, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.line_sent(Ok(()), T0 + 100_000, T0 + 100_000);
        assert_eq!(s.at(100_030, &[host("idle", 5, T0)]), []);
    }

    #[test]
    fn the_answer_of_named_is_read() {
        let r: TermRow = serde_json::from_value(json!({
            "id": "term:pty:1", "name": "host", "fg": null, "shell": null, "prompt": null, "more": 1,
            "ps": {"state": "blocked", "kind": "permission", "msg": "x", "since": 7, "stopped": 1, "seq": 9},
        }))
        .unwrap();
        assert_eq!((r.fg, r.shell, r.prompt, r.input), (None, None, None, None));
        assert_eq!(row(json!({"input": 7})).input, Some(7));
        assert_eq!(r.ps, Some(PsRow { state: "blocked".into(), seq: 9, since: 7, app: None }));
    }

    #[test]
    fn settings_and_their_defaults() {
        let c = parse(Value::Null).unwrap();
        assert_eq!((c.dir.as_path(), &c.start[..], c.name.as_str()), (Path::new(DIR), &["claude".to_string()][..], "host"));
        assert!(c.say.is_none(), "rapp has no line of its own");
        let dir = format!("{DIR}/x");
        let all = json!({"dir": dir, "start": ["a", ""], "name": "n", "say": {"every_minutes": 1, "text": "你好"}});
        let c = HostCfg::parse(&all, Path::new(DIR), 2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.dir.as_path(), &c.start[..], c.name.as_str()), (Path::new(&dir), &["a".to_string(), String::new()][..], "n"));
        let say = c.say.unwrap();
        assert_eq!((say.every, say.text.as_str()), (2, "你好"));
        assert_eq!(cfg_of(json!({"say": {"every_minutes": u64::MAX, "text": "x"}})).say.unwrap().every, u64::MAX);
        assert!(cfg_of(json!({"say": null})).say.is_none());
        let longest = "字".repeat(1000);
        assert_eq!(cfg_of(json!({"say": {"every_minutes": 1, "text": longest}})).say.unwrap().text.len(), SAY_MAX);
    }

    #[test]
    fn the_settings_of_version_1_are_refused_with_what_to_write() {
        let e = parse(json!({"patrol_minutes": 15})).err().unwrap();
        assert!(e.contains("say") && e.contains("every_minutes"), "{e}");
        let e = parse(json!({"blocked_minutes": 2})).err().unwrap();
        assert!(e.contains("removed"), "{e}");
    }

    #[test]
    fn the_mark_follows_the_one_terminal_of_the_name() {
        let c = cfg();
        let m = Mem::new(Waits::default(), T0);
        let marked = |r: TermRow| TermRow { host_agent: true, ..r };
        let one = Some("term:pty:1".to_string());
        // The first look sends what it sees, whatever the row shows.
        assert_eq!(mark(&c, &[prompt()], false, None, true, &m), Some(one.clone()));
        assert_eq!(mark(&c, &[marked(prompt())], false, None, true, &m), Some(one.clone()));
        assert_eq!(mark(&c, &[], false, None, true, &m), Some(None));
        assert_eq!(mark(&c, &[], true, None, true, &m), None, "it may be the Host's that did not answer");
        // Sent, and shown.
        assert_eq!(mark(&c, &[marked(prompt())], false, Some(&one), true, &m), None);
        assert_eq!(mark(&c, &[], false, Some(&None), true, &m), None);
        // rapp-term forgot it.
        assert_eq!(mark(&c, &[prompt()], false, Some(&one), true, &m), Some(one.clone()));
        // Gone, or renamed: taken back.
        assert_eq!(mark(&c, &[], false, Some(&one), true, &m), Some(None));
        assert_eq!(mark(&c, &[], true, Some(&one), true, &m), None);
        // Two of the name: neither.
        let two = [marked(prompt()), TermRow { id: "term:pty:3".into(), ..prompt() }];
        assert_eq!(mark(&c, &two, false, Some(&one), true, &m), Some(None));
        // Nobody listens to the Host's 小弟 without the patrol: no mark, and a mark there goes.
        assert_eq!(mark(&c, &[prompt()], false, None, false, &m), Some(None));
        assert_eq!(mark(&c, &[marked(prompt())], false, Some(&one), false, &m), Some(None));
        assert_eq!(mark(&c, &[prompt()], false, Some(&None), false, &m), None);
        assert_eq!(mark(&c, &[prompt(), TermRow { id: "term:pty:3".into(), ..prompt() }], false, Some(&None), true, &m), None);
    }

    #[test]
    fn no_say_no_push() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        s.at(0, &[host("idle", 3, T0)]);
        for t in [900, 7200, 90_000] {
            assert_eq!(s.at(t, &[host("idle", 3, T0)]), [], "at {t}");
        }
        // The Host is still looked after.
        assert_eq!(s.at(90_030, &[prompt()]), [type_it()]);
    }

    #[test]
    fn a_question_sends_no_ask() {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        for t in [120, 900, 3600] {
            let got = s.at(t, &[host("blocked", 4, T0 + 10)]);
            assert!(!got.iter().any(|a| matches!(a, Action::Remind { .. } | Action::Push { .. })), "at {t}: {got:?}");
        }
    }

    #[test]
    fn bad_settings_are_refused_without_repeating_them() {
        // Every value refused has `zq` or `77` in it, where it can have anything.
        for v in [
            json!(["zq"]),
            json!("zq"),
            json!({"zq": 1}),
            json!({"dir": 77}),
            json!({"dir": null}),
            json!({"dir": "zq/relative"}),
            json!({"dir": ""}),
            json!({"dir": format!("{DIR}/zq\n")}),
            json!({"start": "zq"}),
            json!({"start": []}),
            json!({"start": ["", "zq"]}),
            json!({"start": ["zq", 77]}),
            json!({"start": ["zq\u{1b}"]}),
            json!({"start": ["claude", "zq\r"]}),
            json!({"name": 77}),
            json!({"name": ""}),
            json!({"name": "zq.1"}),
            json!({"name": "zq:1"}),
            json!({"name": "zq\n"}),
            json!({"patrol_minutes": 77}),
            json!({"blocked_minutes": 77}),
            json!({"say": "zq"}),
            json!({"say": {"every_minutes": 0, "text": "zq"}}),
            json!({"say": {"every_minutes": 77.5, "text": "zq"}}),
            json!({"say": {"every_minutes": "77", "text": "zq"}}),
            json!({"say": {"every_minutes": -77, "text": "zq"}}),
            json!({"say": {"text": "zq"}}),
            json!({"say": {"every_minutes": 77}}),
            json!({"say": {"every_minutes": 77, "text": ""}}),
            json!({"say": {"every_minutes": 77, "text": 77}}),
            json!({"say": {"every_minutes": 77, "text": "zq
"}}),
            json!({"say": {"every_minutes": 77, "text": "zq[31m"}}),
            json!({"say": {"every_minutes": 77, "text": "zq".repeat(1501)}}),
            json!({"say": {"every_minutes": 77, "text": "x", "zq": 1}}),
            json!({"start": ["claude", "zq".repeat(1000)]}),
        ] {
            let Err(e) = parse(v.clone()) else { panic!("taken: {v}") };
            assert!(!e.is_empty() && !e.contains("zq") && !e.contains("77") && !e.contains(DIR), "{v}: {e}");
        }
    }

    #[test]
    fn the_longest_start_line() {
        for windows in [false, true] {
            // A word after the program: one more byte of it is one more of the line, in every shell.
            let with = |n: usize| HostCfg { start: vec!["x".into(), "y".repeat(n)], ..cfg() };
            let longest = |c: &HostCfg| {
                let shells: &[Option<&str>] = if windows { &[None, Some("powershell"), Some("pwsh"), Some("cmd")] } else { &[None] };
                shells.iter().map(|s| c.line_in(&c.start, *s, windows).len()).max().unwrap()
            };
            let rest = longest(&with(1)) - 1;
            // The shell's own line is the longest of them (PowerShell 7's, where none is known).
            assert_eq!(longest(&with(5)), with(5).line_in(&with(5).start, None, windows).len(), "windows {windows}");
            assert_eq!((longest(&with(2000 - rest)), with(2000 - rest).fits(windows)), (2000, true), "windows {windows}");
            assert!(!with(2001 - rest).fits(windows), "windows {windows}");
            // A bare name is in a PowerShell line twice (looked up, then itself when there is none): it counts twice.
            let name = |n: usize| longest(&HostCfg { start: vec!["x".repeat(n)], ..cfg() });
            assert_eq!(name(11) - name(10), if windows { 2 } else { 1 }, "windows {windows}");
        }
        // The settings as they are read here.
        let rest = cfg_of(json!({"start": ["x", "y"]})).line().len() - 1;
        let with = |n: usize| parse(json!({"start": ["x", "y".repeat(n)]}));
        assert_eq!(with(2000 - rest).map(|c| c.line().len()), Ok(2000));
        assert!(with(2001 - rest).is_err());
    }

    #[test]
    fn the_start_line_is_quoted() {
        let c = HostCfg { dir: "/a b/it's".into(), start: vec!["claude".into(), "$(x) 'y'".into(), String::new()], ..cfg() };
        // An empty word is `""` on the command line: PowerShell would drop it (win-host-launch).
        assert_eq!(
            c.line_in(&c.start, None, true),
            format!(
                r#"Set-Location -LiteralPath '/a b/it''s'; if ($?) {{ & {{ $PSNativeCommandArgumentPassing = 'Legacy'; & {} '--model' 'claude-opus-5-6' '--effort' 'high' '"$(x) ''y''"' '""' }} }}"#,
                rapp_term::pty::win_words::ps_prog("claude")
            )
        );
        assert_eq!(c.line_in(&c.start, None, false), r"cd '/a b/it'\''s' && 'claude' '--model' 'claude-opus-5-6' '--effort' 'high' '$(x) '\''y'\''' ''");
    }
    /// win-host-launch: agy's `--settings` JSON as the settings page writes it, for the shell in front.
    #[test]
    fn agys_settings_keep_their_quotes_in_each_powershell() {
        let json = r#"{"agentMode":"accept-edits","enableTerminalSandbox":false}"#;
        let c = HostCfg { dir: r"C:\h".into(), start: vec!["agy".into(), "--settings".into(), json.into()], ..cfg() };
        let esc = json.replace('"', r#"\""#);
        let start = ["agy", "--model", "gemini-4-neon-high", "--settings", json].map(String::from);
        assert_eq!(c.line_in(&start, Some("powershell"), true), format!(r"Set-Location -LiteralPath 'C:\h'; if ($?) {{ & {} '--model' 'gemini-4-neon-high' '--settings' '{esc}' }}", rapp_term::pty::win_words::ps_prog("agy")));
        assert!(c.line_in(&start, Some("pwsh"), true).contains("$PSNativeCommandArgumentPassing = 'Legacy'"));
        assert_eq!(c.line_in(&start, None, true), c.line_in(&start, Some("pwsh"), true));
    }

    /// What the component did before its look, for `can_send_at` (times in seconds since it started).
    #[derive(Clone, Copy)]
    enum Before {
        Nothing,
        /// Typed the start command.
        Typed(u64),
        /// Opened the terminal.
        Opened(u64),
        /// This many failed starts in a row, the last one failed at the first time; the start command typed at the second.
        Failed(u32, u64, u64),
        /// Found no directory for the Host.
        NoDir,
    }

    /// The Host as `row` at `t`, for `can_send`: the component did `before`, saw it then, and somebody typed at
    /// `typed` (seconds since the component started).
    fn can_send_at(before: Before, row: TermRow, typed: Option<u64>, t: u64) -> Result<SendHow, &'static str> {
        let c = cfg();
        let mut mem = Mem::new(Waits::default(), T0);
        match before {
            Before::Typed(s) => mem.typed = Some(T0 + s),
            Before::Opened(s) => mem.opened = Some(T0 + s),
            Before::Failed(n, f, s) => (mem.start_fails, mem.start_failed, mem.typed) = (n, Some(T0 + f), Some(T0 + s)),
            Before::Nothing | Before::NoDir => {}
        }
        let row = TermRow { input: typed.map(|s| T0 + s), ..row };
        mem.see(&c, std::slice::from_ref(&row), false, !matches!(before, Before::NoDir), T0 + t);
        can_say(&row, &mem, T0 + t)
    }

    /// The Host in front, `state` since the component started, its status from `app`.
    fn host_of(state: &str, app: Option<&str>) -> TermRow {
        row(json!({"fg": "claude", "shell": false, "ps": {"state": state, "seq": 7, "since": T0, "app": app}}))
    }

    #[test]
    fn can_send_follows_the_spec_table() {
        let idle = || host("idle", 7, T0);
        use Before::*;
        let cases = [
            ("just started", Nothing, idle(), None, 10, Err(STARTING)),
            ("just started, at a question", Nothing, host("blocked", 7, T0), None, 10, Err(STARTING)),
            // Its program is not running yet, and a start is under way: --wait waits for it.
            ("not running, the component just started", Nothing, prompt(), None, 89, Err(STARTING)),
            ("not running, start typed 89 s ago", Typed(111), prompt(), None, 200, Err(STARTING)),
            ("not running, terminal opened 89 s ago", Opened(111), prompt(), None, 200, Err(STARTING)),
            ("not running, start typed after 2 failed", Failed(2, 180, 190), prompt(), None, 200, Err(STARTING)),
            // After the 10-minute pause the component tries again: that start is like any other.
            ("after the 10-minute pause, a start just typed", Failed(3, 100, 700), prompt(), None, 710, Err(STARTING)),
            // Its program is not running, and none is starting: --wait would wait in vain.
            ("not running, no start", Nothing, prompt(), None, 100, Err(DOWN)),
            ("not running, no start, typed at", Nothing, prompt(), Some(90), 100, Err(DOWN)),
            ("not running, start typed 90 s ago", Typed(110), prompt(), None, 200, Err(DOWN)),
            ("not running, terminal opened 90 s ago", Opened(110), prompt(), None, 200, Err(DOWN)),
            ("not running, starts keep failing", Failed(3, 190, 190), prompt(), None, 200, Err(DOWN)),
            ("after the 10-minute pause, no start", Failed(3, 100, 100), prompt(), None, 710, Err(DOWN)),
            ("not running, no directory", NoDir, prompt(), None, 10, Err(DOWN)),
            // Failed starts before do not matter once it runs.
            ("running after 3 failed starts", Failed(3, 0, 0), idle(), None, 30, Ok(SendHow::Reply { seq: 7 })),
            ("at a question", Nothing, host("blocked", 7, T0), None, 100, Err(BLOCKED)),
            ("no status", Nothing, host_without_status(), None, 100, Err(BLOCKED)),
            ("at a question, typed at", Nothing, host("blocked", 7, T0), Some(90), 100, Err(BLOCKED)),
            // SF-261217-03: only keys of the last 5 seconds are somebody typing now; what was typed and sent long ago,
            // the screen still since, holds no line up (half a line in the box is the screen's to tell).
            ("typed at 4 s ago", Nothing, idle(), Some(395), 399, Err(TYPED)),
            ("typed at 5 s ago", Nothing, idle(), Some(394), 399, Ok(SendHow::Reply { seq: 7 })),
            ("typed at 299 s ago", Nothing, idle(), Some(100), 399, Ok(SendHow::Reply { seq: 7 })),
            ("working, no app", Nothing, host_of("working", None), None, 100, Err(WORKING)),
            ("working, opencode", Nothing, host_of("working", Some("opencode")), None, 100, Err(WORKING)),
            ("working, codex", Nothing, host_of("working", Some("codex")), None, 100, Ok(SendHow::Say(Keys::Enter))),
            ("working, agy, its setting not read", Nothing, host_of("working", Some(AGY)), None, 100, Err(WORKING)),
            ("working, Claude Code", Nothing, host_of("working", Some("claude-code")), None, 100, Ok(SendHow::Say(Keys::Enter))),
            ("working, Claude Code, typed at", Nothing, host_of("working", Some("claude-code")), Some(97), 100, Err(TYPED)),
            ("working, Claude Code, typed 10 s ago", Nothing, host_of("working", Some("claude-code")), Some(90), 100, Ok(SendHow::Say(Keys::Enter))),
            ("idle", Nothing, idle(), None, 100, Ok(SendHow::Reply { seq: 7 })),
        ];
        for (what, before, row, typed, t, want) in cases {
            assert_eq!(can_send_at(before, row, typed, t), want, "{what}");
        }
    }

    /// A Host that just left its program is starting a while, whether or not the shell is back at an empty prompt (the
    /// component types no start at a busy line): that is when its restart begins, not the component's.
    #[test]
    fn a_host_that_just_left_is_starting_a_while() {
        let c = cfg();
        let mut mem = Mem::new(Waits::default(), T0);
        let at = |mem: &mut Mem, row: TermRow, t: u64| {
            mem.see(&c, std::slice::from_ref(&row), false, true, T0 + t);
            can_say(&row, mem, T0 + t)
        };
        assert_eq!(at(&mut mem, host("idle", 7, T0), 0), Err(STARTING));
        assert_eq!(at(&mut mem, half_typed(), 100), Err(STARTING));
        assert_eq!(at(&mut mem, half_typed(), 189), Err(STARTING));
        assert_eq!(at(&mut mem, half_typed(), 190), Err(DOWN));
        // Its terminal gone and a new one there: the same.
        let mut mem = Mem::new(Waits::default(), T0);
        assert_eq!(at(&mut mem, host("idle", 7, T0), 0), Err(STARTING));
        mem.see(&c, &[], false, true, T0 + 100);
        let other = TermRow { id: "term:pty:2".into(), ..half_typed() };
        assert_eq!(at(&mut mem, other.clone(), 150), Err(STARTING));
        assert_eq!(at(&mut mem, other, 190), Err(DOWN));
    }

    /// 2026-12-18 22:4x, a device whose Host runs agy: its program is in front as `antigravity` (`rapp term ls`: `fg`), not as
    /// the `agy` its start command names. Its terminal was opened again, the Host ran in it and was marked the Host's; yet
    /// `rapp host send` said down, again and again.
    #[test]
    fn an_agy_host_in_front_as_antigravity_takes_a_send() {
        let c = cfg_of(json!({"start": ["agy", "--settings", "{}"], "name": "小红B"}));
        let agy = |id: &str, seq: u64| {
            let ps = json!({"state": "done", "seq": seq, "since": T0, "app": "antigravity"});
            row(json!({"id": id, "name": "小红B", "fg": "antigravity", "shell": false, "host_agent": true, "ps": ps}))
        };
        let mut mem = Mem::new(Waits::default(), T0);
        // The old terminal, for hours.
        mem.see(&c, &[agy("term:pty:old", 3)], false, true, T0 + 10);
        mem.see(&c, &[agy("term:pty:old", 3)], false, true, T0 + 36_000);
        // Gone; a new one opened, the Host runs in it.
        mem.see(&c, &[], false, true, T0 + 36_010);
        mem.opened(Ok(()), T0 + 36_011);
        mem.see(&c, &[agy("term:pty:new", 10)], false, true, T0 + 36_100);
        let new = agy("term:pty:new", 10);
        mem.see(&c, std::slice::from_ref(&new), false, true, T0 + 36_400);
        assert_eq!((can_say(&new, &mem, T0 + 36_400), mem.present()), (Ok(SendHow::Reply { seq: 10 }), Some(true)));
    }

    /// One terminal is the Host's at any time (one-host-terminal spec): another of the name that comes while the Host runs
    /// in its own is not marked, nor ended, and the user is told; once the Host left its own, the one it runs in is taken.
    #[test]
    fn a_second_terminal_of_the_name_is_not_the_hosts() {
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        let one = Some("term:pty:1".to_string());
        let marked = |r: TermRow| TermRow { host_agent: true, ..r };
        let (h1, h3) = (marked(host("idle", 3, T0)), TermRow { id: "term:pty:3".into(), ..host("idle", 5, T0) });
        s.at(0, std::slice::from_ref(&h1));
        s.at(100, std::slice::from_ref(&h1));
        let two = [h1.clone(), h3.clone()];
        // The mark stays where it is.
        assert_eq!(mark(&s.cfg, &two, false, Some(&one), true, &s.mem), None);
        assert_eq!(mark(&s.cfg, &[h1.clone(), marked(h3.clone())], false, Some(&one), true, &s.mem), Some(one.clone()));
        assert_eq!(s.at(200, &two), [degraded(OTHER_HOST)]);
        assert_eq!((s.mem.present(), s.mem.host_term()), (Some(true), Some("term:pty:1")));
        assert_eq!(can_say(&h1, &s.mem, T0 + 200), Ok(SendHow::Reply { seq: 3 }));
        // Its Host left the old one, and runs in the other: that one is the Host's, and nothing is typed into the old.
        let left = TermRow { host_agent: true, ..prompt() };
        let three = Some("term:pty:3".to_string());
        assert_eq!(mark(&s.cfg, &[left.clone(), h3.clone()], false, Some(&one), true, &s.mem), Some(three.clone()));
        assert_eq!(s.at(300, &[left.clone(), h3.clone()]), [degraded(OTHER_HOST)]);
        assert_eq!(s.mem.host_term(), Some("term:pty:3"));
        let h3 = marked(h3);
        assert_eq!(can_say(&h3, &s.mem, T0 + 330), Ok(SendHow::Reply { seq: 5 }));
        // Neither runs it: which is the Host's is for the user to say, as before.
        let mut s = Sim::new(cfg_of(json!({"say": null})));
        let p3 = TermRow { id: "term:pty:3".into(), ..prompt() };
        assert_eq!(s.at(0, &[prompt(), p3.clone()]), [degraded(SAME_NAME)]);
        assert_eq!(mark(&s.cfg, &[prompt(), p3], false, None, true, &s.mem), Some(None));
    }

    /// A terminal marked the Host's that runs the Host's program is never "down" (one-host-terminal spec): for every AI tool a
    /// Host can be set to, by each name its program is in front by.
    #[test]
    fn the_marked_terminal_running_the_hosts_program_is_never_down() {
        let fronts: &[(&str, &[&str])] = &[("agy", &["agy", "antigravity", "antigravity-cli"])];
        for tool in rapp_patrol::tools::TOOLS {
            let own = [tool.program];
            let names = fronts.iter().find(|(p, _)| *p == tool.program).map_or(&own[..], |(_, n)| n);
            for fg in names {
                let c = cfg_of(json!({"start": [tool.program]}));
                let ps = json!({"state": "idle", "seq": 4, "since": T0});
                let row = row(json!({"fg": fg, "shell": false, "host_agent": true, "ps": ps}));
                let mut mem = Mem::new(Waits::default(), T0);
                for t in [0, 3600] {
                    mem.see(&c, std::slice::from_ref(&row), false, true, T0 + t);
                }
                let got = (can_say(&row, &mem, T0 + 3600), mem.present(), mark(&c, std::slice::from_ref(&row), false, None, true, &mem));
                assert_eq!(got, (Ok(SendHow::Reply { seq: 4 }), Some(true), Some(Some(row.id.clone()))), "{} in front as {fg}", tool.program);
            }
        }
    }

    #[test]
    fn a_host_send_is_own_input() {
        let c = cfg();
        let t = T0 + 100;
        let at = |input: Option<u64>| TermRow { input, ..host("idle", 7, T0) };
        let mut mem = Mem::new(Waits::default(), T0);
        mem.see(&c, &[at(None)], false, true, t - 1);
        mem.own_input(t, t, None);
        let row = at(Some(t));
        mem.see(&c, std::slice::from_ref(&row), false, true, t + 1);
        assert_eq!((mem.others, mem.unsent, mem.pushed_seq), (None, None, None));
        assert_eq!(can_say(&row, &mem, t + 1), Ok(SendHow::Reply { seq: 7 }));
        // Somebody else's typing does count.
        let mut mem = Mem::new(Waits::default(), T0);
        mem.see(&c, &[at(None)], false, true, t - 1);
        mem.see(&c, std::slice::from_ref(&row), false, true, t + 1);
        assert_eq!(mem.others, Some(t));
        assert_eq!(can_say(&row, &mem, t + 1), Err(TYPED));
    }

    /// A line sent to an idle Host that keeps its status: a patrol at that status is refused for it (`typed`), as after
    /// a patrol of the component's own; that is no sign of words left in the box, and nobody is reminded of any.
    #[test]
    fn a_host_send_at_a_status_that_stays_is_no_unsent_input() {
        let c = cfg();
        let t = T0 + 100;
        let at = |input: Option<u64>| TermRow { input, ..host("idle", 7, T0) };
        let run = |seq: Option<u64>| {
            let mut mem = Mem::new(Waits::default(), T0);
            mem.wake = Some("巡检：x".into());
            mem.see(&c, &[at(None)], false, true, t - 1);
            mem.own_input(t, t, seq);
            let row = at(Some(t));
            mem.see(&c, std::slice::from_ref(&row), false, true, t + 1);
            mem.pushed(Err(TYPED.into()), t + 2, t + 2);
            let later = t + 2 + Waits::default().unsent;
            (mem.unsent, next(&c, std::slice::from_ref(&row), &mem, later))
        };
        let (unsent, actions) = run(Some(7));
        assert_eq!(unsent, None);
        assert!(!actions.iter().any(|a| matches!(a, Action::Remind { .. }) || *a == Action::Degraded(UNSENT_INPUT.into())), "{actions:?}");
        // Not knowing the status it went to, a refusal there is taken as words in the box.
        let (unsent, actions) = run(None);
        assert_eq!(unsent, Some(t + 2));
        assert!(actions.contains(&Action::Degraded(UNSENT_INPUT.into())), "{actions:?}");
    }

    /// Half a line in Claude Code's box is somebody typing; an empty box is nobody; no box that can be read cannot tell.
    #[test]
    fn a_draft_is_read_off_the_page() {
        let rule = "─".repeat(20);
        let page = |text: String, cx: u64, cy: u64| json!({"text": text, "cx": cx, "cy": cy, "st": {"seq": 3}});
        assert_eq!(draft(&page(format!("{rule}\n❯ \n{rule}"), 2, 1)), Some(false));
        assert_eq!(draft(&page(format!("{rule}\n❯ half\n{rule}"), 6, 1)), Some(true));
        assert_eq!(draft(&page("$ ls\n$ ".into(), 2, 1)), None);
        assert_eq!(draft(&json!({"error": "busy"})), None);
    }

    #[test]
    fn ps_row_reads_app() {
        let r: PsRow = serde_json::from_value(json!({"state": "idle", "seq": 1, "since": 0, "app": "claude-code"})).unwrap();
        assert_eq!(r.app.as_deref(), Some("claude-code"));
        let r: PsRow = serde_json::from_value(json!({"state": "idle", "seq": 1, "since": 0})).unwrap();
        assert_eq!(r.app, None);
    }
}
