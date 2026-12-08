//! What the Host component does next (spec 2026-12-07, 判断 and 时间): its settings, and a decision made from the
//! terminals seen and what is remembered. No IO; every time is in Unix seconds.

use rapp_term::id::session_name;
use rapp_term::pty::fg::prog_name;
use rapp_term::pty::{input_box, launch, sysdialog};
use rapp_term::serve::commands::code;
use serde::Deserialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

// Shown as the component's reason.
pub const NO_DIR: &str = "Host 的目录不见了";
pub const NO_DESKTOP: &str = "桌面没有登录，开不出终端窗口";
pub const ASKING: &str = "系统在问能不能控制终端，请在这台电脑上点允许";
pub const DIALOG: &str = "这台电脑上弹出了系统的询问，请去看一下";
pub const DENIED: &str = "系统不让 rApp 控制终端，请在“系统设置 › 隐私与安全性 › 自动化”里允许";
pub const UNCLEAR: &str = "有终端没有应答，看不清 Host 在不在，先不开新的";
pub const OTHER_PROGRAM: &str = "叫这个名字的终端里在跑别的程序";
pub const SAME_NAME: &str = "有不止一个终端叫这个名字";
pub const LINE_NOT_EMPTY: &str = "命令行里有没执行的字，或者看不出是不是空的，没有启动 Host";
pub const OLD_TERMINAL: &str = "这个终端是旧版本开的，关掉它就会重新开一个";
pub const STARTS_FAILED: &str = "启动命令连续 3 次没能跑起来，10 分钟后再试";
pub const NO_STATUS: &str = "看不到 Host 的状态，没有送巡检";
pub const UNSENT_INPUT: &str = "Host 的输入框里有没发出去的字，巡检先停了";
pub const TERM_OFF: &str = "文字终端没有打开";

/// The component's settings. No `Debug`: the directory and the start command must not reach a log.
pub struct HostCfg {
    /// Empty when the settings name none and there is no default: it counts as one that is not there.
    pub dir: PathBuf,
    /// The program, then its arguments.
    pub start: Vec<String>,
    /// The terminal's name.
    pub name: String,
    /// Seconds between two patrols; 0: none.
    pub patrol: u64,
    /// Seconds at a question before the reminder; 0: none.
    pub blocked: u64,
}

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
            patrol: minute.saturating_mul(15),
            blocked: minute.saturating_mul(2),
        };
        let none = serde_json::Map::new();
        let fields = if v.is_null() { &none } else { v.as_object().ok_or("settings must be an object")? };
        for (k, v) in fields {
            let minutes = || v.as_u64().map(|n| n.saturating_mul(minute));
            match k.as_str() {
                "dir" => c.dir = v.as_str().ok_or("dir must be text")?.into(),
                "start" => {
                    let words = v.as_array().and_then(|a| a.iter().map(|w| w.as_str().map(String::from)).collect());
                    c.start = words.ok_or("start must be a list of texts")?;
                }
                "name" => c.name = v.as_str().ok_or("name must be text")?.into(),
                "patrol_minutes" => c.patrol = minutes().ok_or("patrol_minutes must be a whole number, 0 or more")?,
                "blocked_minutes" => c.blocked = minutes().ok_or("blocked_minutes must be a whole number, 0 or more")?,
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
        if c.line().len() > LINE_MAX {
            return Err("dir and start are too long".into());
        }
        Ok(c)
    }

    /// The command line that starts the Host, in its directory wherever the shell is by now.
    pub fn line(&self) -> String {
        #[cfg(windows)]
        {
            let quote = |s: &str| format!("'{}'", s.replace('\'', "''"));
            let start: Vec<String> = self.start.iter().map(|w| quote(w)).collect();
            format!("Set-Location -LiteralPath {}; if ($?) {{ & {} }}", quote(&self.dir.to_string_lossy()), start.join(" "))
        }
        #[cfg(not(windows))]
        {
            // As rapp-term's `launch::quote`, which is there on unix only.
            let quote = |s: &str| format!("'{}'", s.replace('\'', r"'\''"));
            let start: Vec<String> = self.start.iter().map(|w| quote(w)).collect();
            format!("cd {} && {}", quote(&self.dir.to_string_lossy()), start.join(" "))
        }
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
}

/// What the user is told about. The Host is at one of them at most: a question is another status, and what was typed
/// before it no longer counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum About {
    /// The question that began at `since`.
    Question { since: u64 },
    /// No patrols, for what seems to be in the input box.
    Unsent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Open the terminal.
    Open,
    /// Send the start command, if the prompt is still empty.
    Type { term: String },
    /// Send the patrol, if the status is still `seq`.
    Push { term: String, seq: u64 },
    /// Tell the user.
    Remind { term: String, about: About },
    /// Take the reminder back.
    Clear,
    /// Show why the Host is not (fully) looked after; with none of these, all is well.
    Degraded(String),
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
            line: 60,
            no_status: 120,
            unsent: 600,
        }
    }
}

/// The shells a terminal can have of its own; the same as `SHELLS` in rapp-term's pty/holder.rs.
const SHELLS: [&str; 11] = ["zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "csh", "cmd", "powershell", "pwsh"];

/// The state of a program that is at work.
const WORKING: &str = "working";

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
        (Some(p), _) if cfg.start.first().is_some_and(|s| prog_name(s) == p) => Front::Host,
        (Some(_), _) | (None, Some(false)) => Front::Other,
        (None, _) => Front::Unknown,
    }
}

/// When the question `row` is at began. A status left behind by a program that is gone is none.
fn question(cfg: &HostCfg, row: &TermRow) -> Option<u64> {
    let ps = row.ps.as_ref().filter(|ps| ps.state == "blocked")?;
    (front(cfg, row) != Front::Shell).then_some(ps.since)
}

/// The terminals called exactly as the settings say (not `<name>-2`).
fn named<'a>(cfg: &HostCfg, terms: &'a [TermRow]) -> Vec<&'a TermRow> {
    terms.iter().filter(|t| t.name == cfg.name).collect()
}

/// One run of the Host.
struct HostRun {
    began: u64,
    /// Whether it was seen to start, and not running already when the component started.
    in_sight: bool,
    pushed: Option<u64>,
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

    /// Failed opens in a row, and why the last one failed.
    open_fails: u32,
    open_why: Option<String>,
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
    /// Since when the command line is not empty.
    line: Option<u64>,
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
    /// The question the Host is at: its `since`, and the same on this clock.
    question: Option<(u64, u64)>,
    /// The same of its work.
    working: Option<(u64, u64)>,
    /// What there is a reminder of.
    reminded: Option<About>,
    /// An earlier run of the component may have left a reminder.
    may_stand: bool,
    /// When the last `clear` was sent, as far as is known: an earlier run may have sent one just before the first look.
    cleared: Option<u64>,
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
            line: None,
            seq: None,
            unsent: None,
            pushed_seq: None,
            sent: None,
            input: None,
            others: None,
            question: None,
            working: None,
            reminded: None,
            may_stand: true,
            cleared: None,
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
                    HostRun { began, in_sight: self.watched, pushed: None, no_status: Some(began) }
                });
                run.no_status = if row.ps.is_some() { None } else { run.no_status.or(Some(now)) };
                if past(Some(run.began), self.waits.ran, now) {
                    (self.start_pending, self.start_fails) = (false, 0);
                }
            }
            Front::Shell => {
                self.watched = true;
                self.run = None;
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
        self.question = here(question(cfg, row), self.question);
        let working = row.ps.as_ref().filter(|ps| ps.state == WORKING).map(|ps| ps.since);
        self.working = here(working, self.working);
    }

    /// Whether input at `t` is what the component sent last.
    fn is_own(&self, t: u64) -> bool {
        self.sent.is_some_and(|(asked, answered)| t >= asked.saturating_sub(ROUNDING) && t <= answered + ROUNDING)
    }

    /// The terminal seen so far is gone, and what ran in it.
    fn left(&mut self, now: u64) {
        self.start_ended(now);
        (self.run, self.line, self.question, self.working) = (None, None, None, None);
        (self.seq, self.unsent, self.pushed_seq) = (None, None, None);
        (self.input, self.others) = (None, None);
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
            run.pushed = run.pushed.map(|t| t.min(now));
            run.no_status = run.no_status.map(|t| t.min(now));
        }
        let times = [
            self.term.as_mut().map(|t| &mut t.1),
            self.open_wait.as_mut().map(|w| &mut w.0),
            self.opened.as_mut(),
            self.typed.as_mut(),
            self.start_failed.as_mut(),
            self.line.as_mut(),
            self.unsent.as_mut(),
            self.unclear.as_mut(),
            self.others.as_mut(),
            self.cleared.as_mut(),
            self.question.as_mut().map(|q| &mut q.1),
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
            Some(launch::NO_DESKTOP) => NO_DESKTOP.into(),
            Some(rapp_term::config::OFF) => TERM_OFF.into(),
            Some(launch::GHOSTTY_DENIED) => DENIED.into(),
            Some(e) if is_asking(e) => ASKING.into(),
            // It may be about anything.
            Some(e) if sysdialog::is_message(e) => DIALOG.into(),
            _ => format!("终端窗口没有开出来，{}后再试", span(wait)),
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

    /// The patrol for the status seen last was sent, or not: the error is rapp-term's. With one that is not a sure
    /// refusal it may have been, and counts as sent: else a slow machine gets one more at every look. `asked`: as for
    /// `typed`.
    pub fn pushed(&mut self, r: Result<(), String>, asked: u64, now: u64) {
        match r.as_ref().map_err(String::as_str) {
            Err(TYPED) if self.seq != self.pushed_seq => self.unsent = self.unsent.or(Some(now)),
            Err(TYPED) => {}
            Err(e) if NOT_SENT.contains(&e) => self.unsent = None,
            Ok(()) | Err(_) => {
                (self.unsent, self.pushed_seq, self.sent) = (None, self.seq, Some((asked, now)));
                if let Some(run) = &mut self.run {
                    run.pushed = Some(now);
                }
            }
        }
    }

    /// The reminder was sent.
    pub fn reminded(&mut self, about: About) {
        (self.reminded, self.may_stand) = (Some(about), false);
    }

    /// Whether the Host has had no patrol for long, for what was typed.
    fn held_up(&self, now: u64) -> bool {
        self.run.is_some() && past(self.unsent, self.waits.unsent, now)
    }

    /// The reminder was taken back.
    pub fn cleared(&mut self, now: u64) {
        (self.reminded, self.may_stand, self.cleared) = (None, false, Some(now));
    }

    /// Whether a reminder was sent and not taken back: a component that stops does that first.
    pub fn reminder_stands(&self) -> bool {
        self.reminded.is_some()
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
    [launch::ASKING, launch::GHOSTTY_ASKING, launch::NO_ANSWER, launch::GHOSTTY_NO_ANSWER].contains(&e)
}

/// The status `page` (rapp-term's answer to `read`) was read at, if it shows an input box with nothing in it: what was
/// typed at that status is gone, and a patrol sent to it goes alone.
pub fn empty_box(page: &Value) -> Option<u64> {
    let at = |k: &str| page[k].as_u64().and_then(|n| u16::try_from(n).ok());
    input_box::is_empty(page["text"].as_str()?, at("cx")?, at("cy")?).then(|| page["st"]["seq"].as_u64())?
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

/// Whether rapp-term's error `e` says that the reply was surely not sent.
fn refused(e: &str) -> bool {
    e == TYPED || NOT_SENT.contains(&e)
}

fn span(secs: u64) -> String {
    if secs >= 60 && secs.is_multiple_of(60) {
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
        Some(About::Question { since }) => !rows.iter().any(|r| question(cfg, r) == Some(since)),
        Some(About::Unsent) => !mem.held_up(now),
        None => mem.may_stand && (cfg.blocked > 0 || cfg.patrol > 0) && !rows.iter().any(|r| question(cfg, r).is_some()),
    };
    if over && !(rows.is_empty() && mem.busy) {
        out.push(Action::Clear);
    }
    let (action, why) = match rows[..] {
        [] => {
            let wait = mem.open_wait.is_some_and(|(t, wait)| within(Some(t), wait, now));
            let unclear = past(mem.unclear, mem.waits.unclear, now).then_some(UNCLEAR);
            ((!mem.busy && mem.dir_ok && !wait).then_some(Action::Open), unclear.or(mem.open_why.as_deref()))
        }
        [row] => {
            let about = match mem.question {
                Some((since, at)) => (cfg.blocked > 0 && past(Some(at), cfg.blocked, now)).then_some(About::Question { since }),
                // Not while somebody is at it.
                None => (mem.held_up(now) && !within(mem.others, mem.waits.others, now)).then_some(About::Unsent),
            };
            if let Some(about) = about.filter(|a| !over && mem.reminded != Some(*a) && past(mem.cleared, AFTER_CLEAR, now)) {
                out.push(Action::Remind { term: row.id.clone(), about });
            }
            match front(cfg, row) {
                Front::Host => at_host(cfg, row, mem, now),
                Front::Other => (None, (!settling(mem, now)).then_some(OTHER_PROGRAM)),
                Front::Shell | Front::Unknown => at_shell(cfg, row, mem, now),
            }
        }
        _ => (None, Some(SAME_NAME)),
    };
    out.extend(action);
    let why = if mem.dir_ok { why } else { Some(NO_DIR) };
    out.extend(why.map(|w| Action::Degraded(w.into())));
    out
}

/// The shell may still be starting, or what it was told to start.
fn settling(mem: &Mem, now: u64) -> bool {
    within(mem.opened, mem.waits.settle, now) || within(mem.typed, mem.waits.settle, now)
}

fn at_host(cfg: &HostCfg, row: &TermRow, mem: &Mem, now: u64) -> (Option<Action>, Option<&'static str>) {
    let Some(run) = mem.run.as_ref().filter(|_| cfg.patrol > 0) else { return (None, None) };
    let due = match run.pushed {
        Some(t) => past(Some(t), cfg.patrol, now),
        None => past(Some(run.began), if run.in_sight { mem.waits.first_push } else { cfg.patrol }, now),
    };
    let due = due && !within(mem.others, mem.waits.others, now);
    // At work, a question may be up that the status does not tell yet: it waits for the end of that. Not for ever, the
    // status may be stuck.
    let due = due && !within(mem.working.map(|w| w.1), cfg.patrol, now);
    // Without a status there is no telling a question from an input box.
    let ps = row.ps.as_ref().filter(|ps| due && ps.state != "blocked");
    let push = ps.map(|ps| Action::Push { term: row.id.clone(), seq: ps.seq });
    let why = if mem.held_up(now) {
        Some(UNSENT_INPUT)
    } else {
        past(run.no_status, mem.waits.no_status, now).then_some(NO_STATUS)
    };
    (push, why)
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

    fn cfg_of(v: Value) -> HostCfg {
        parse(v).unwrap_or_else(|e| panic!("{e}"))
    }

    fn cfg() -> HostCfg {
        cfg_of(Value::Null)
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

    fn host_without_status() -> TermRow {
        row(json!({"fg": "claude", "shell": false}))
    }

    fn type_it() -> Action {
        Action::Type { term: "term:pty:1".into() }
    }

    fn push(seq: u64) -> Action {
        Action::Push { term: "term:pty:1".into(), seq }
    }

    fn remind(since: u64) -> Action {
        Action::Remind { term: "term:pty:1".into(), about: About::Question { since } }
    }

    fn remind_unsent() -> Action {
        Action::Remind { term: "term:pty:1".into(), about: About::Unsent }
    }

    fn degraded(why: &str) -> Action {
        Action::Degraded(why.into())
    }

    /// The component over time, in seconds since it started.
    struct Sim {
        cfg: HostCfg,
        mem: Mem,
        busy: bool,
        dir_ok: bool,
    }

    impl Sim {
        /// One that already knows that no reminder stands.
        fn new(cfg: HostCfg) -> Sim {
            let mut s = Sim::started(cfg);
            s.mem.cleared(T0);
            s
        }

        fn started(cfg: HostCfg) -> Sim {
            Sim { cfg, mem: Mem::new(Waits::default(), T0), busy: false, dir_ok: true }
        }

        /// What is decided at `t`; nothing is done about it.
        fn at(&mut self, t: u64, terms: &[TermRow]) -> Vec<Action> {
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
            ("patrol is off", json!({"patrol_minutes": 0}), vec![host("idle", 3, T0)], vec![host("idle", 3, T0)], 90_000, vec![]),
            ("blocked for 2 minutes", json!({}), vec![], vec![host("blocked", 3, T0)], 120, vec![remind(T0)]),
            ("blocked for less", json!({}), vec![], vec![host("blocked", 3, T0)], 119, vec![]),
            ("blocked, no reminders", json!({"blocked_minutes": 0}), vec![], vec![host("blocked", 3, T0)], 9000, vec![]),
            // 1. Never answers for the user: a patrol long due is not sent to a question.
            ("blocked, patrol due", json!({"blocked_minutes": 0}), vec![host("idle", 3, T0)], vec![host("blocked", 4, T0)], 9000, vec![]),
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
            ("no status, no patrol", json!({"patrol_minutes": 0}), vec![host_without_status()], vec![host_without_status()], 900, vec![]),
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
        let asking = "系统在问能不能控制终端，请在这台电脑上点允许";
        let dialog = format!("{} (SecurityAgent): x", sysdialog::PREFIX);
        for (e, why) in [
            (launch::NO_DESKTOP, "桌面没有登录，开不出终端窗口"),
            (launch::ASKING, asking),
            (launch::GHOSTTY_ASKING, asking),
            (launch::NO_ANSWER, asking),
            (launch::GHOSTTY_NO_ANSWER, asking),
            (&dialog, "这台电脑上弹出了系统的询问，请去看一下"),
            (launch::GHOSTTY_DENIED, "系统不让 rApp 控制终端，请在“系统设置 › 隐私与安全性 › 自动化”里允许"),
            // Allowed, only slow: nothing for the user to click.
            (launch::TERMINAL_SLOW, "终端窗口没有开出来，1 分钟后再试"),
            (launch::GHOSTTY_SLOW, "终端窗口没有开出来，1 分钟后再试"),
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
        let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 0})));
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
            assert!(matches!(&s.at(t, &[])[..], [Action::Degraded(w)] if w.starts_with("终端窗口没有开出来")));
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
        s.mem.pushed(Ok(()), T0 + 900, T0 + 900);
        assert_eq!(s.at(1799, &[host("idle", 5, 5)]), []);
        assert_eq!(s.at(1800, &[host("idle", 5, 5)]), [push(5)]);
    }

    #[test]
    fn a_host_the_component_started_gets_its_first_patrol_after_20_s() {
        let mut s = Sim::new(cfg());
        s.types(0);
        assert_eq!(s.at(19, &[host("idle", 3, T0)]), []);
        assert_eq!(s.at(20, &[host("idle", 3, T0)]), [push(3)]);
    }

    #[test]
    fn a_host_started_by_hand_in_sight_gets_its_first_patrol_soon() {
        let mut s = Sim::new(cfg());
        s.at(0, &[half_typed()]);
        assert_eq!(s.at(30, &[host("idle", 3, T0)]), []);
        assert_eq!(s.at(50, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.pushed(Ok(()), T0 + 50, T0 + 50);
        // An editor over it is not a new start.
        assert_eq!(s.at(80, &[vim()]), [degraded(OTHER_PROGRAM)]);
        assert_eq!(s.at(110, &[host("idle", 4, T0)]), []);
        assert_eq!(s.at(140, &[host("idle", 4, T0)]), []);
        // Another terminal is.
        let other = TermRow { id: "term:pty:2".into(), ..host("idle", 1, T0) };
        assert_eq!(s.at(170, std::slice::from_ref(&other)), []);
        assert_eq!(s.at(190, &[other]), [Action::Push { term: "term:pty:2".into(), seq: 1 }]);
    }

    #[test]
    fn a_refused_patrol_is_tried_again() {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        assert_eq!(s.at(900, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.pushed(Err("changed".into()), T0 + 900, T0 + 900);
        assert_eq!(s.at(930, &[host("working", 4, T0)]), [push(4)]);
        // It became a question: nothing until that is over.
        s.mem.pushed(Err("changed".into()), T0 + 930, T0 + 930);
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
            s.mem.pushed(Err("typed".into()), T0 + t, T0 + t);
        }
        let why = degraded("Host 的输入框里有没发出去的字，巡检先停了");
        assert_eq!(s.at(1500, &idle(3)), [remind_unsent(), push(3), why.clone()]);
        // It could not be sent: tried again. Then once.
        assert_eq!(s.at(1510, &idle(3)), [remind_unsent(), push(3), why.clone()]);
        s.mem.reminded(About::Unsent);
        assert_eq!(s.at(1520, &idle(3)), [push(3), why]);
        // Sent, so the status moved on: what was typed is gone.
        assert_eq!(s.at(1530, &idle(4)), [Action::Clear, push(4)]);
        s.mem.cleared(T0 + 1530);
        s.mem.pushed(Err("typed".into()), T0 + 1530, T0 + 1530);
        assert_eq!(s.at(1560, &idle(4)), [push(4)]);
        s.mem.pushed(Ok(()), T0 + 1560, T0 + 1560);
        assert_eq!(s.at(2200, &idle(4)), []);
    }

    /// One that is held up since 900, and whose reminder was sent at 1500.
    fn held_up() -> Sim {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        s.mem.pushed(Err("typed".into()), T0 + 900, T0 + 900);
        assert_eq!(s.at(1500, &[host("idle", 3, T0)]), [remind_unsent(), push(3), degraded(UNSENT_INPUT)]);
        s.mem.reminded(About::Unsent);
        s
    }

    #[test]
    fn the_reminder_of_unsent_input_goes_with_its_reason() {
        // The box was emptied, and the patrol sent at the same status.
        let mut s = held_up();
        s.mem.pushed(Ok(()), T0 + 1530, T0 + 1530);
        assert_eq!(s.at(1560, &[host("idle", 3, T0)]), [Action::Clear]);
        // The Host ended, or its terminal.
        assert_eq!(held_up().at(1530, &[prompt()])[0], Action::Clear);
        assert_eq!(held_up().at(1530, &[])[0], Action::Clear);
        let mut s = held_up();
        s.busy = true;
        assert!(!s.at(1530, &[]).contains(&Action::Clear), "not seen, but it may be there");
        // It asks something: that has its own reminder, after the other was taken back.
        let mut s = held_up();
        let q = [host("blocked", 4, T0 + 1510)];
        assert_eq!(s.at(1640, &q), [Action::Clear]);
        s.mem.cleared(T0 + 1640);
        assert_eq!(s.at(1642, &q), [remind(T0 + 1510)]);
    }

    #[test]
    fn nobody_is_reminded_while_typing() {
        let mut s = Sim::new(cfg());
        let typed = |t: u64| [TermRow { input: Some(T0 + t), ..host("idle", 3, T0) }];
        s.at(0, &typed(0));
        s.mem.pushed(Err("typed".into()), T0 + 900, T0 + 900);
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
            s.mem.pushed(r.map_err(String::from), T0 + 900, T0 + 900);
            // The status moved on: rapp-term would take a second one.
            for t in [930, 1799] {
                let want = if sent { vec![] } else { vec![push(4)] };
                assert_eq!(s.at(t, &[host("working", 4, T0)]), want, "{r:?} at {t}");
            }
            assert_eq!(s.at(1800, &[host("working", 4, T0)]), [push(4)], "{r:?}");
        }
    }

    #[test]
    fn the_components_own_patrol_is_not_unsent_input() {
        for first in [Ok(()), Err("text terminal busy".to_string())] {
            let mut s = Sim::new(cfg());
            s.at(0, &[host("idle", 3, T0)]);
            s.mem.pushed(first, T0 + 900, T0 + 900);
            // The Host says nothing new: the last patrol is what was typed at this status.
            for t in [1800, 1830, 2400, 9000] {
                assert_eq!(s.at(t, &[host("idle", 3, T0)]), [push(3)], "at {t}");
                s.mem.pushed(Err("typed".into()), T0 + t, T0 + t);
            }
            // At another status it was somebody else.
            assert_eq!(s.at(9030, &[host("idle", 4, T0)]), [push(4)]);
            s.mem.pushed(Err("typed".into()), T0 + 9030, T0 + 9030);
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
            let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
            s.at(0, &[prompt()]);
            s.mem.typed(Ok(()), T0 + 10 - took, T0 + 10);
            assert_eq!(s.at(30, &typed(3, 10 - off)), [push(3)], "{off}");
            s.mem.pushed(Ok(()), T0 + 40 - took, T0 + 40);
            assert_eq!(s.at(99, &typed(4, 40 - off)), [], "{off}");
            assert_eq!(s.at(100, &typed(4, 40 - off)), [push(4)], "{off}");
            s.mem.pushed(Ok(()), T0 + 100, T0 + 100);
            // Then somebody types.
            assert_eq!(s.at(160, &typed(5, 110)), [], "{off}");
            assert_eq!(s.at(409, &typed(5, 110)), [], "{off}");
            assert_eq!(s.at(410, &typed(5, 110)), [push(5)], "{off}");
        }
        // Somebody's right after, or right before: not the component's, however short the wait for its answer was.
        for (t, own) in [(37, false), (39, true), (41, true), (42, false)] {
            let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
            s.at(0, &[prompt()]);
            s.at(10, &typed(3, 0));
            s.mem.pushed(Ok(()), T0 + 40, T0 + 40);
            assert_eq!(s.at(100, &typed(4, t)), if own { vec![push(4)] } else { vec![] }, "{t}");
        }
        // It is the component's also once the Host it went to has ended.
        let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
        s.at(0, &typed(3, 0));
        s.mem.pushed(Ok(()), T0 + 60, T0 + 60);
        s.at(90, &[TermRow { input: Some(T0 + 60), ..half_typed() }]);
        s.at(91, &typed(4, 60));
        assert_eq!(s.at(111, &typed(4, 60)), [push(4)]);
    }

    #[test]
    fn a_patrol_waits_for_the_host_to_stop_working() {
        // (minutes between patrols, when the work began, when it is looked at, whether the patrol goes)
        for (patrol, since, t, goes) in [
            (15, 899, 900, false),
            (15, 600, 900, false),
            (15, 600, 1499, false),
            (15, 600, 1500, true),
            // Working for an interval already when it is due.
            (15, 0, 900, true),
            (1, 30, 60, false),
            (1, 30, 89, false),
            (1, 30, 90, true),
            (4, 100, 240, false),
            (4, 100, 339, false),
            (4, 100, 340, true),
        ] {
            let mut s = Sim::new(cfg_of(json!({"patrol_minutes": patrol})));
            s.at(0, &[host("idle", 3, T0)]);
            let want = if goes { vec![push(4)] } else { vec![] };
            assert_eq!(s.at(t, &[host("working", 4, T0 + since)]), want, "{patrol} {since} {t}");
            // It stops: at once.
            assert_eq!(s.at(t, &[host("idle", 5, T0 + t)]), [push(5)], "{patrol} {since} {t}");
        }
        // A status that stays at that gets one an interval.
        let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
        let stuck = [host("working", 4, T0)];
        s.at(0, &stuck);
        for t in [60, 120, 180] {
            assert_eq!(s.at(t - 1, &stuck), [], "at {t}");
            assert_eq!(s.at(t, &stuck), [push(4)], "at {t}");
            s.mem.pushed(Ok(()), T0 + t, T0 + t);
        }
        // Work that began in what is now the future.
        let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
        s.at(0, &stuck);
        for (t, want) in [(T0 - 5000, vec![]), (T0 - 4941, vec![]), (T0 - 4940, vec![push(4)])] {
            s.mem.see(&s.cfg, &stuck, false, true, t);
            assert_eq!(next(&s.cfg, &stuck, &s.mem, t), want, "at {t}");
        }
    }

    #[test]
    fn one_reminder_for_one_question() {
        let mut s = Sim::new(cfg());
        let q = |since| [host("blocked", 3, T0 + since)];
        assert_eq!(s.at(130, &q(10)), [remind(T0 + 10)]);
        // It could not be sent: tried again.
        assert_eq!(s.at(160, &q(10)), [remind(T0 + 10)]);
        assert!(!s.mem.reminder_stands());
        s.mem.reminded(About::Question { since: T0 + 10 });
        assert!(s.mem.reminder_stands());
        assert_eq!(s.at(190, &q(10)), []);
        assert_eq!(s.at(9000, &q(10)), []);
        // Another question: the old reminder goes, the new one has its own 2 minutes.
        assert_eq!(s.at(9030, &q(9020)), [Action::Clear]);
        s.mem.cleared(T0 + 9030);
        assert_eq!(s.at(9139, &q(9020)), []);
        assert_eq!(s.at(9140, &q(9020)), [remind(T0 + 9020)]);
        s.mem.reminded(About::Question { since: T0 + 9020 });
        // Asleep meanwhile: the next question is already old.
        assert_eq!(s.at(20_000, &q(9500)), [Action::Clear]);
        // It could not be sent: still before the new reminder.
        assert_eq!(s.at(20_030, &q(9500)), [Action::Clear]);
        s.mem.cleared(T0 + 20_030);
        assert_eq!(s.at(20_030, &q(9500)), []);
        assert_eq!(s.at(20_031, &q(9500)), []);
        assert_eq!(s.at(20_032, &q(9500)), [remind(T0 + 9500)]);
    }

    #[test]
    fn a_new_component_does_not_remind_at_its_first_look() {
        // The one before it took its reminder back just now.
        let q = [host("blocked", 3, T0 - 500)];
        let mut s = Sim::started(cfg());
        // However long that look took.
        assert_eq!(s.at(40, &q), []);
        assert_eq!(s.at(41, &q), []);
        assert_eq!(s.at(42, &q), [remind(T0 - 500)]);

        let mut s = Sim::started(cfg());
        s.at(40, &q);
        // The clock was set back.
        s.mem.see(&s.cfg, &q, false, true, T0 - 100);
        assert_eq!(next(&s.cfg, &q, &s.mem, T0 - 100), []);
        s.mem.see(&s.cfg, &q, false, true, T0 - 98);
        assert_eq!(next(&s.cfg, &q, &s.mem, T0 - 98), [remind(T0 - 500)]);
    }

    #[test]
    fn a_reminder_is_cleared_when_its_question_ends() {
        let asked = |terms: &[TermRow], busy: bool| {
            let mut s = Sim::new(cfg());
            s.at(0, &[host("blocked", 3, T0)]);
            s.mem.reminded(About::Question { since: T0 });
            s.busy = busy;
            s.at(150, terms).contains(&Action::Clear)
        };
        assert!(asked(&[host("working", 4, T0 + 140)], false));
        assert!(asked(&[host_without_status()], false));
        assert!(asked(&[], false), "the terminal is gone");
        assert!(!asked(&[], true), "not seen, but it may be there");
        // The Host was ended, and its last status is still there.
        assert!(asked(&[TermRow { fg: Some("zsh".into()), shell: Some(true), ..host("blocked", 3, T0) }], false));
        assert!(!asked(&[host("blocked", 3, T0), TermRow { id: "term:pty:2".into(), ..prompt() }], false));
    }

    #[test]
    fn a_new_component_clears_once_what_an_earlier_one_may_have_left() {
        let mut s = Sim::started(cfg());
        assert_eq!(s.at(0, &[host("blocked", 3, T0)]), []);
        assert_eq!(s.at(30, &[host("idle", 4, T0 + 10)]), [Action::Clear]);
        s.mem.cleared(T0 + 30);
        assert_eq!(s.at(60, &[host("idle", 4, T0 + 10)]), []);

        let mut s = Sim::started(cfg());
        assert_eq!(s.at(0, &[]), [Action::Clear, Action::Open]);
        // With no reminders of questions there are those of what holds the patrols up.
        for (patrol, want) in [(15, vec![Action::Clear, Action::Open]), (0, vec![Action::Open])] {
            let mut s = Sim::started(cfg_of(json!({"blocked_minutes": 0, "patrol_minutes": patrol})));
            assert_eq!(s.at(0, &[]), want, "{patrol}");
        }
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

        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        assert_eq!(look(&mut s, back, &[host("idle", 3, T0)]), []);
        assert_eq!(look(&mut s, back + 900, &[host("idle", 3, T0)]), [push(3)]);

        // Somebody typed in what is now the future.
        let mut s = Sim::new(cfg_of(json!({"patrol_minutes": 1})));
        let typed = [TermRow { input: Some(T0), ..host("idle", 3, T0) }];
        s.at(0, &typed);
        assert_eq!(look(&mut s, back, &typed), []);
        assert_eq!(look(&mut s, back + 299, &typed), []);
        assert_eq!(look(&mut s, back + 300, &typed), [push(3)]);

        let mut s = Sim::new(cfg());
        s.busy = true;
        s.at(0, &[]);
        s.mem.see(&s.cfg, &[], true, true, back);
        s.mem.see(&s.cfg, &[], true, true, back + 120);
        assert_eq!(next(&s.cfg, &[], &s.mem, back + 120), [degraded(UNCLEAR)]);

        // The question began in what is now the future.
        let mut s = Sim::new(cfg());
        s.at(0, &[host("blocked", 3, T0)]);
        assert_eq!(look(&mut s, back, &[host("blocked", 3, T0)]), []);
        assert_eq!(look(&mut s, back + 60, &[host("blocked", 3, T0)]), []);
        assert_eq!(look(&mut s, back + 120, &[host("blocked", 3, T0)]), [remind(T0)]);
    }

    #[test]
    fn a_long_sleep_sends_one_patrol() {
        let mut s = Sim::new(cfg());
        s.at(0, &[host("idle", 3, T0)]);
        assert_eq!(s.at(100_000, &[host("idle", 3, T0)]), [push(3)]);
        s.mem.pushed(Ok(()), T0 + 100_000, T0 + 100_000);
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
        assert_eq!(r.ps, Some(PsRow { state: "blocked".into(), seq: 9, since: 7 }));
    }

    #[test]
    fn settings_and_their_defaults() {
        let c = cfg();
        assert_eq!((c.dir.as_path(), &c.start[..], c.name.as_str()), (Path::new(DIR), &["claude".to_string()][..], "host"));
        assert_eq!((c.patrol, c.blocked), (900, 120));
        let dir = format!("{DIR}/x");
        let all = json!({"dir": dir, "start": ["a", ""], "name": "n", "patrol_minutes": 1, "blocked_minutes": 0});
        let c = HostCfg::parse(&all, Path::new(DIR), 2).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((c.dir.as_path(), &c.start[..], c.name.as_str()), (Path::new(&dir), &["a".to_string(), String::new()][..], "n"));
        assert_eq!((c.patrol, c.blocked), (2, 0));
        assert_eq!(cfg_of(json!({"patrol_minutes": u64::MAX})).patrol, u64::MAX);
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
            json!({"patrol_minutes": -77}),
            json!({"patrol_minutes": 77.5}),
            json!({"patrol_minutes": "77"}),
            json!({"blocked_minutes": -77}),
            json!({"blocked_minutes": 77.5}),
            json!({"start": ["claude", "zq".repeat(1000)]}),
        ] {
            let Err(e) = parse(v.clone()) else { panic!("taken: {v}") };
            assert!(!e.is_empty() && !e.contains("zq") && !e.contains("77") && !e.contains(DIR), "{v}: {e}");
        }
    }

    #[test]
    fn the_longest_start_line() {
        let with = |n: usize| parse(json!({"start": ["x".repeat(n)]}));
        let rest = cfg_of(json!({"start": ["x"]})).line().len() - 1;
        assert_eq!(with(2000 - rest).map(|c| c.line().len()), Ok(2000));
        assert!(with(2001 - rest).is_err());
    }

    #[test]
    fn the_start_line_is_quoted() {
        let c = HostCfg { dir: "/a b/it's".into(), start: vec!["claude".into(), "$(x) 'y'".into(), String::new()], ..cfg() };
        #[cfg(windows)]
        assert_eq!(c.line(), r"Set-Location -LiteralPath '/a b/it''s'; if ($?) { & 'claude' '$(x) ''y''' '' }");
        #[cfg(not(windows))]
        assert_eq!(c.line(), r"cd '/a b/it'\''s' && 'claude' '$(x) '\''y'\''' ''");
    }
}
