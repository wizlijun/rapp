//! What the `rapp term` commands ask of this machine's terminals: list, find, open, say, read and end, and what is recorded of
//! those that were. Only this machine's own service sends these, never one forwarded from a peer; for a command run on
//! another device it makes its own, and says what that device said of the caller ([`by::Far`]). What is recorded it asks for
//! only for itself. The terminal is found, and who opened it is checked, here and nowhere else. What is sent, shown, run or
//! recorded is in no event and no error, but for the last rows of the screen of a new terminal that never came to its prompt,
//! for the one who opened it (`no prompt`, term-commands spec §15.4).

use super::{preferred_hooked_shell, pty_id, NewTerm, Worker, ASKER_GONE, NO_LAUNCHER, NO_SHELL, PTY, REPLY_ASKER_GONE, TERM_BUSY};
use crate::by::{self, By, Caller, Far};
use crate::id::{is_term, TermId};
use crate::key;
use crate::pty::{archive, hist};
use crate::pty::launch;
use crate::pty::local::{self, Probe, Status};
use crate::pty::mask;
use crate::pty::reply::{When, MAX_KEYS, MAX_TEXT, NOT_AT_PROMPT};
use crate::pty::resume;
use crate::pty::saved::{self, Loaded, Snapshot};
use serde::Deserialize;
use serde_json::{json, Value};
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// Why a command was not done: the `error` of its answer, which has `term` too once the terminal was found. An open can
/// also fail with one of `open`'s own errors.
pub mod code {
    pub const NOT_FOUND: &str = "not found";
    /// More than one terminal has the name; `ids` are theirs.
    pub const AMBIGUOUS: &str = "ambiguous";
    /// A terminal did not answer, and nothing was sent: worth trying again.
    pub const BUSY: &str = "busy";
    /// The terminal was opened by an older version that cannot do this.
    pub const OLD_WINDOW: &str = "old window";
    /// Its program waits for an answer, and this was not meant as one.
    pub const ASKING: &str = "asking";
    /// Its state is not the one the text was for.
    pub const CHANGED: &str = "changed";
    /// Somebody typed since the question began.
    pub const TYPED: &str = "typed";
    pub const TOO_LONG: &str = "too long";
    pub const UNKNOWN_KEY: &str = "unknown key";
    /// Its program asks for a permission, which takes a key, and this was a text.
    pub const NOT_A_KEY: &str = "not a key";
    pub const EMPTY: &str = "empty";
    /// The command was run in no live terminal of this device, and in none another device speaks for.
    pub const NO_CALLER: &str = "no caller";
    /// The caller did not open this terminal.
    pub const NOT_OWN: &str = "not own";
    /// It is the caller's if `parent`, a terminal on the caller's device, is gone, which only that device can tell: to be
    /// asked again with it as `gone` in [`Far`](crate::by::Far).
    pub const PARENT: &str = "parent?";
    /// The caller has [`MAX_CHILDREN`](super::MAX_CHILDREN) terminals open, not counting those opened to stay.
    pub const TOO_MANY: &str = "too many";
    pub const INVALID_NAME: &str = "invalid name";
    pub const NO_DIR: &str = "no such directory";
    /// The new terminal's shell never came to a prompt; the terminal was ended again.
    pub const NO_PROMPT: &str = "no prompt";
    /// What was to run in the new terminal did not, and the terminal could not be ended again for all that is known.
    pub const LEFT_OPEN: &str = "left open";
    pub const INVALID_COMMAND: &str = "invalid command";
    pub const UNSUPPORTED: &str = "unsupported";
    /// The text, or the request to end, was on its way and no answer came: it may have arrived.
    pub const UNSURE: &str = "unsure";
    /// The terminal was found, and ended before this was done.
    pub const GONE: &str = "gone";
    /// There is a record of the terminal, and it could not be read.
    pub const UNREADABLE: &str = "unreadable";
    /// The terminal to take up again is alive: there is nothing to take up.
    pub const LIVE: &str = "live";
    /// The Host sent a 小弟 off on an AI CLI without naming its model (model tier spec §3).
    pub const NO_MODEL: &str = "no model";
    /// A clean asked by a terminal that another one opened (a crew): it may only look (term-clean spec §5).
    pub const ONLY_HOST: &str = "only host";
    /// A clean asked for from another device: it may only look (term-clean spec §5).
    pub const FAR_CLEAN: &str = "far clean";
    /// An undo of a terminal that no clean closed or took out of the restore list (term-clean spec §6).
    pub const NOT_CLEANED: &str = "not cleaned";
}

/// The most terminals one caller has open at a time, not counting those opened to stay ([`kept`](super::kept)), of which
/// it may have as many as it likes (slots-unlimited).
pub const MAX_CHILDREN: usize = 8;

/// How [`Worker::open_cmd`] opens a terminal.
#[derive(Clone, Copy, Debug, Default)]
pub struct How {
    /// How long to wait for a person when the command must be let through (exec-permission spec §4.6).
    pub hold: Option<u64>,
    /// The program's conversation is not given an id of ours ([`resume::pin`]).
    pub no_pin: bool,
    /// It is opened to stay ([`kept`](super::kept)).
    pub keep: bool,
}
/// How long a holder that closed the connection is left alone before it is asked again.
const CLOSED_AGAIN: Duration = Duration::from_millis(200);
/// How long an open with nothing to run waits for the new terminal's first state.
const STATE_WAIT: Duration = Duration::from_secs(5);
/// How often a new terminal is asked whether its shell is at the prompt.
const PROMPT_EVERY: Duration = Duration::from_millis(100);
/// How long a yes-or-no question of a new terminal's startup files stands on its screen before it is said no to: by then the
/// program reads its answer, and the terminal driver is set the way it reads it (term-commands spec §15.3).
const ASK_SETTLE: Duration = Duration::from_millis(300);
/// How long a person typing into such a terminal keeps a `rapp term send` of a no out.
const SEND_QUIET_MS: u64 = 3000;
/// The most such questions said no to in one new terminal.
const MAX_SKIPS: u32 = 5;
/// The most rows of the screen a `no prompt` has, and the most characters of each.
const SCREEN_ROWS: usize = 6;
const SCREEN_COLS: usize = 200;
/// How long a new terminal that did not answer is left alone before it is asked to end again.
const END_AGAIN: Duration = Duration::from_secs(1);
/// How long a `park` that was done waits for the holder to be gone, and how often it looks.
const PARK_GONE_WAIT: Duration = Duration::from_secs(6);
const PARK_GONE_EVERY: Duration = Duration::from_millis(50);

/// The yes-or-no questions of a new terminal's startup files said no to while its first prompt is waited for (term-commands
/// spec §15.3).
#[derive(Default)]
pub(super) struct Skips {
    /// Since when a question stands there.
    since: Option<tokio::time::Instant>,
    /// How many were said no to.
    pub(super) done: u32,
    /// The number of the output when the last no went: a question still there with no output since is the same one, whose
    /// program reads without showing what it got.
    sent_rev: Option<u64>,
    /// The run cannot do it (an old one).
    off: bool,
}

/// The terminal a command was run in: one of this device's, or with `far` one on another.
#[derive(Clone, Copy)]
pub(super) struct Asker<'a> {
    caller: &'a Caller,
    far: Option<&'a Far>,
}

impl<'a> Asker<'a> {
    /// None without a `caller`, with a `far` for one on this device `here`, and with none for one on another: that one
    /// cannot be looked up here.
    pub(super) fn new(here: &str, caller: Option<&'a Caller>, far: Option<&'a Far>) -> Option<Asker<'a>> {
        caller.filter(|c| (c.dev == here) == far.is_none()).map(|caller| Asker { caller, far })
    }
}

/// The caller a command is done for ([`Worker::by_process`]).
pub(super) struct ByProcess {
    pub(super) caller: Option<Caller>,
    /// The terminal the process that ran it runs in, when that one and not the given one is the caller.
    moved: Option<String>,
}

impl ByProcess {
    /// The answer `v`, with the terminal it was done for as `caller` when that is not the one the service gave: its trace has
    /// that one.
    pub(super) fn told(&self, mut v: Value) -> Value {
        if let Some(term) = &self.moved {
            v["caller"] = json!(term);
        }
        v
    }
}

/// What a `say` sends; with `answer`, as the answer to the question that began the state of that number. With `seq`,
/// only while the state has that one (the Host component's, for the screen it just read).
#[derive(Deserialize, Debug)]
pub(super) struct Text {
    #[serde(default)]
    text: String,
    #[serde(default)]
    enter: bool,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    answer: Option<u64>,
    #[serde(default)]
    seq: Option<u64>,
    /// How long to wait for a person when it must be let through (exec-permission spec §4.4).
    #[serde(default)]
    hold: Option<u64>,
    /// Why (a send), or an opinion of the question (an answer): §4.4, §4.8.
    #[serde(default)]
    note: Option<String>,
    /// The answers to a permission question: only these, no text (§4.5).
    #[serde(default)]
    allow_once: bool,
    #[serde(default)]
    deny: bool,
    /// Not sent when anything was typed into the terminal less than this many milliseconds ago (the Host component's
    /// `rapp host send`, SF-261217-03); the run looks, as it sends. An old run does not know it.
    #[serde(default)]
    quiet_ms: Option<u64>,
    /// The words came from a terminal marked 外部风险 (external-risk card spec §6): the terminal they go to is in an external
    /// round from now until it rests again.
    #[serde(default)]
    external: bool,
}

/// What a `risk` asks ([`Worker::risk_cmd`]). `caller` is the terminal the command was run in, `caller_pid` the process that ran
/// it; `far` what its device says of it when that is another one; `here` this device's id.
#[derive(Deserialize, Debug)]
pub struct RiskReq {
    pub term: String,
    #[serde(default)]
    pub off: bool,
    /// The service made sure a person asks (the app on this machine, a paired client): taken off at once.
    #[serde(default)]
    pub person: bool,
    #[serde(default)]
    pub caller: Option<Caller>,
    #[serde(default)]
    pub caller_pid: Option<u32>,
    #[serde(default)]
    pub far: Option<Far>,
    #[serde(default)]
    pub here: Option<String>,
    /// How long to wait for a person, as `--hold` (exec-permission spec §4.6).
    #[serde(default)]
    pub hold: Option<u64>,
}

/// Whether what `st`'s program asks is answered with a key: a permission, or it does not say what. Claude Code (2.1.339)
/// takes a text pasted there for its next message and leaves the box up; typed, "no" and Enter are a yes. To a question
/// the text is the answer.
fn takes_a_key(st: &Status) -> bool {
    !matches!(st.ps.as_ref().and_then(|p| p.kind.as_deref()), Some("question" | "auth"))
}

/// `argv` as one line for a shell (`fish`: for that one), which hands its words on as they are. A plain word stays
/// unquoted, so that an alias still is one. None with a control character other than a newline: typed in, it would be
/// a key.
pub fn quote_words(argv: &[String], fish: bool) -> Option<String> {
    let plain = |i: usize, c: char| c.is_ascii_alphanumeric() || "_@%+:,./-".contains(c) || (c == '=' && i > 0);
    let word = |w: &String| {
        if w.chars().any(|c| c.is_control() && c != '\n') {
            return None;
        }
        if !w.is_empty() && w.char_indices().all(|(i, c)| plain(i, c)) {
            return Some(w.clone());
        }
        // Between single quotes fish still takes a backslash for an escape.
        Some(if fish { format!("'{}'", w.replace('\\', r"\\").replace('\'', r"\'")) } else { launch::quote(w) })
    };
    Some(argv.iter().map(word).collect::<Option<Vec<_>>>()?.join(" "))
}

/// Shell-aware command quoting for `open_cmd`: supports PowerShell/pwsh and cmd.exe on Windows
/// alongside POSIX shells and fish.
pub fn quote_words_for(argv: &[String], shell_path: &str) -> Option<String> {
    let base = shell_path.rsplit(['/', '\\']).next().unwrap_or(shell_path);
    if base.eq_ignore_ascii_case("powershell.exe")
        || base.eq_ignore_ascii_case("pwsh.exe")
        || base.eq_ignore_ascii_case("powershell")
        || base.eq_ignore_ascii_case("pwsh")
    {
        if argv.iter().flat_map(|w| w.chars()).any(|c| c.is_control() && c != '\n') {
            return None;
        }
        // Each word as it is, `"` too, and a bare name as its .exe or .cmd, not npm's .ps1 (win-host-launch).
        return crate::pty::win_words::ps_call(argv, crate::pty::win_words::WinShell::of(base)).map(|c| c.text);
    }
    if base.eq_ignore_ascii_case("cmd.exe") || base.eq_ignore_ascii_case("cmd") {
        if argv.iter().flat_map(|w| w.chars()).any(char::is_control) {
            return None;
        }
        return crate::pty::win_words::cmd_line(argv);
    }
    quote_words(argv, base.eq_ignore_ascii_case("fish"))
}

/// The answer for the terminal `st`, with which `code` came of it.
fn refused(code: &str, st: &Status) -> Value {
    refused_id(code, &pty_id(st))
}

/// The same for the terminal of the id `id`.
fn refused_id(code: &str, id: &str) -> Value {
    json!({ "error": code, "term": id })
}

/// What came of a `park` the run of `st` was sent; the error is the answer. One that would not, as its program works or asks,
/// says so as it is. One that an `end` reached first is `gone`: it ends, and as `ended`.
fn park_answer(got: Result<Value, Probe>, st: &Status) -> Result<(), Value> {
    match got {
        Ok(mut v) if v["error"] == code::BUSY => {
            // The state its program is in goes with it when the run gave one: a person is asked whether to put it away all the
            // same only then. A busy with none (the run is being put away already, or a holder that does not answer) has none.
            if let Some(o) = v.as_object_mut().filter(|o| o.get("state").is_some_and(Value::is_null)) {
                o.remove("state");
            }
            v["term"] = json!(pty_id(st));
            Err(v)
        }
        Ok(_) => Ok(()),
        Err(e) => Err(refused(&sent_code(e), st)),
    }
}

/// The code for what came of a text, or an end, sent to a run. With no answer, or half of one, it may have it all the same.
fn sent_code(p: Probe) -> String {
    match p {
        Probe::Gone => code::GONE.into(),
        Probe::Busy => code::UNSURE.into(),
        Probe::Unsent => code::BUSY.into(),
        Probe::Refused(e) => match e.as_str() {
            "ended" => code::GONE.into(),
            "bad reply" => code::UNSURE.into(),
            "unsupported" => code::OLD_WINDOW.into(),
            _ => e,
        },
    }
}

/// Why a name gave no live terminal.
enum Unnamed {
    /// For this, which is the answer.
    Told(Value),
    /// None that gave its status is called so. With `refused` there is one that gives none, and will not the next time either.
    Nobody { refused: bool },
}

/// The terminal `caller`, called `name` now.
fn by_of(caller: &Caller, name: &str) -> By {
    By { dev: caller.dev.clone(), term: caller.term.clone(), name: name.into() }
}

/// The terminal with the key `key`.
pub(super) fn id_of(key: &str) -> String {
    TermId { backend: PTY.into(), host: None, name: key.into() }.to_string()
}

/// A terminal as another device is told of it: its key, name, what it was opened for and its program; unless it is `live`, how
/// and when it ended and the state its program was in then. Never its directory, command, environments or conversation. What a
/// program or a person put there is cleaned as in [`ended_row`], and what it was opened for is masked once more
/// ([`mask::outward`]). What is empty is left out.
fn peer_row(s: &Snapshot, live: bool) -> Value {
    let mut v = json!({ "key": s.key });
    let end = s.end.as_ref().filter(|_| !live);
    for (k, x) in [
        ("name", Some(json!(super::plain(s.name.clone())))),
        ("first", s.first.as_ref().map(|f| json!(mask::outward(&super::plain(f.clone()))))),
        ("prog", s.prog.as_ref().map(|p| json!(super::plain(p.clone())))),
        ("how", (!live).then(|| json!(end.map_or("signal", |e| e.how.as_str())))),
        ("at", (!live).then(|| json!(end.map_or(s.saved, |e| e.at)))),
        ("state", end.and_then(|e| e.state.as_ref()).map(|st| json!(st))),
        ("archived", s.archived.then_some(json!(true))),
    ] {
        if let Some(x) = x.filter(|x| x != "") {
            v[k] = x;
        }
    }
    v
}

/// A line of a timeline as another device is given it: what the user said is masked once more ([`mask::outward`]), and an
/// open or a resume has no command or directory (a command it pre-types can have `CODEX_HOME=<目录>` in it).
fn peer_line(mut l: Value) -> Value {
    if l["t"] == "in" {
        if let Some(text) = l["text"].as_str() {
            l["text"] = json!(mask::outward(text));
        }
    }
    if l["t"] == "open" || l["t"] == "resume" {
        if let Some(o) = l.as_object_mut() {
            for k in PEER_LINE_HIDDEN {
                o.remove(*k);
            }
        }
    }
    l
}

/// What an open or a resume line never takes to another device ([`peer_line`]).
const PEER_LINE_HIDDEN: &[&str] = &["cmd", "cwd", "env", "venv", "dir"];

/// The longest answer to another device ([`Worker::ended_rows`], [`Worker::record_for_peer`]) without its newline: below the
/// longest line there is ([`MAX_LINE`](crate::proto::MAX_LINE)), with room for what a service puts around it.
const PEER_LINE: usize = 60_000;
/// What `next` takes of an answer at most.
const NEXT_ROOM: usize = r#","next":18446744073709551615"#.len();

/// Of `items`, each with where a page could begin at it, those that fit in an answer to another device that has `used` bytes
/// without them ([`PEER_LINE`]), and where the next page begins: at the first that did not fit. One that would not fit even
/// alone is left out.
fn fit_peer<T>(mut used: usize, items: impl IntoIterator<Item = (T, Value)>) -> (Vec<Value>, Option<T>) {
    let mut out = Vec::new();
    for (at, v) in items {
        let size = v.to_string().len() + usize::from(!out.is_empty());
        if used + size > PEER_LINE {
            if out.is_empty() {
                continue;
            }
            return (out, Some(at));
        }
        used += size;
        out.push(v);
    }
    (out, None)
}
/// The most of a timeline that [`Worker::record_for_peer`] reads at once.
const RECORD_PAGE: u64 = 48 << 10;

/// What [`read_record`] found.
struct Record {
    /// Whether the terminal lives.
    live: bool,
    /// Its snapshot, with the name a live one has now; one with only the key when there is none.
    snap: Snapshot,
    /// A page of its timeline, each line with the byte it begins at ([`hist::page_with_starts`]), and where the next page begins.
    lines: Vec<(u64, Value)>,
    next: Option<u64>,
}

/// Reads the record of `key`, whose holder is called `called` when it gave a status, with the page of its timeline of at most
/// `max` bytes that begins at the byte `from`. Waits for the disk: not on the thread that carries what is typed and shown.
fn read_record(dir: &std::path::Path, key: &str, boot: Option<u64>, called: Option<String>, from: u64, max: u64) -> Result<Record, &'static str> {
    let page = hist::page_with_starts(dir, key, from, max);
    let gone = matches!(&page, Err(e) if e.kind() == std::io::ErrorKind::NotFound);
    if gone && saved::load(dir, key) == Loaded::Missing && archive::has(dir, key) {
        return read_archived(dir, key, called, from, max);
    }
    let (lines, next) = match page {
        Ok(page) => page,
        // One from before there were timelines, or on Windows, which keeps none.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && from == 0 => Default::default(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(code::NOT_FOUND),
        Err(_) => return Err(code::UNREADABLE),
    };
    let snap = match saved::load(dir, key) {
        Loaded::Snap(s) => Some(*s),
        Loaded::Unreadable => return Err(code::UNREADABLE),
        Loaded::Missing | Loaded::Bad => None,
    };
    let live = called.is_some() || snap.as_ref().is_some_and(|s| saved::held(dir, s, boot));
    if snap.is_none() && !live && lines.is_empty() && next.is_none() && from == 0 {
        return Err(code::NOT_FOUND);
    }
    let mut snap = snap.unwrap_or_else(|| Snapshot { key: key.into(), ..Default::default() });
    // It may have been renamed since.
    if let Some(name) = called {
        snap.name = name;
    }
    Ok(Record { live, snap, lines, next })
}

/// [`read_record`] of one in the archive: its timeline is unpacked whole and paged as its file was. Slower, and that is all.
fn read_archived(dir: &std::path::Path, key: &str, called: Option<String>, from: u64, max: u64) -> Result<Record, &'static str> {
    let (mut snap, timeline) = archive::read(dir, key).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => code::NOT_FOUND,
        _ => code::UNREADABLE,
    })?;
    let (lines, next) = hist::page_in(&timeline, from, max);
    // Taken out of the archive and up again meanwhile.
    let live = called.is_some();
    if let Some(name) = called {
        snap.name = name;
    }
    Ok(Record { live, snap, lines, next })
}

/// The snapshot of the terminal `key`, which is not alive, where it is or in the archive.
fn load_ended(dir: &std::path::Path, key: &str) -> Loaded {
    match saved::load(dir, key) {
        Loaded::Missing => archive::head(dir, key),
        got => got,
    }
}

/// Where a page that holds about the last `tail` bytes of the timeline of `key` begins ([`hist::tail_from`]), in the archive
/// too; 0 when it has none.
fn tail_from(dir: &std::path::Path, key: &str, tail: u64) -> Result<u64, &'static str> {
    match hist::tail_from(dir, key, tail) {
        Ok(at) => Ok(at),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && archive::has(dir, key) => match archive::read(dir, key) {
            Ok((_, timeline)) => Ok((timeline.len() as u64).saturating_sub(tail)),
            Err(_) => Err(code::UNREADABLE),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(_) => Err(code::UNREADABLE),
    }
}

/// A terminal that is not alive, as `hist` tells it. What a program or a person put there may hold control or bidi characters:
/// they are left out.
fn ended_row(s: Snapshot) -> Value {
    let archived = s.archived;
    let mut v = json!({ "key": s.key, "name": super::plain(s.name), "started": s.started, "saved": s.saved });
    for (k, x) in [
        ("archived", archived.then_some(json!(true))),
        ("prog", s.prog.map(|p| json!(super::plain(p)))),
        ("first", s.first.map(|f| json!(super::plain(f)))),
        ("by", s.by.map(|b| json!(b))),
        ("end", s.end.map(|e| json!(e))),
    ] {
        if let Some(x) = x {
            v[k] = x;
        }
    }
    v
}

impl Worker {
    /// Every live terminal as `rapp term ls` shows it; `busy` when one more may be.
    pub(super) async fn told(&self) -> Value {
        let (live, busy) = self.sure_statuses().await;
        super::risk::look(&self.rounds, &live, !busy, pty_id);
        let terms: Vec<Value> = live
            .iter()
            .map(|s| {
                let mut v = json!({ "id": pty_id(s), "name": s.name });
                for (k, x) in [
                    ("ps", s.ps.as_ref().map(|x| json!(x))),
                    ("resume", s.resume().then_some(json!(true))),
                    ("st", s.st().map(|x| json!(x))),
                    ("fg", s.fg.as_ref().map(|x| json!(x))),
                    ("cwd", s.cwd.as_ref().map(|x| json!(x))),
                    ("by", s.by().map(|x| json!(x))),
                    ("host_agent", self.is_host(s).then_some(json!(true))),
                    ("keep", self.is_kept(&pty_id(s)).then_some(json!(true))),
                    ("adopted", self.is_adopted(&pty_id(s)).then_some(json!(true))),
                    ("restarted", self.restart.restarted(&pty_id(s), s.pid).map(|t| json!(t))),
                    ("restart_ran", self.restart.restarted(&pty_id(s), s.pid).and_then(|_| self.restart.ran(&pty_id(s), s.pid)).map(|r| json!(r))),
                    ("risk", self.is_risk(&pty_id(s)).then_some(json!(true))),
                    ("external_round", super::risk::in_round(&self.rounds, &pty_id(s)).then_some(json!(true))),
                    ("ai", s.ai.as_ref().map(|x| json!(x))),
                    ("need", s.need.as_ref().map(|x| json!(x))),
                    // What the program reported that was dropped, or questions ended otherwise: why, never what (fb-needs).
                    ("ps_lost", s.ps_lost.as_ref().map(|x| json!(x))),
                ] {
                    if let Some(x) = x {
                        v[k] = x;
                    }
                }
                self.gate.apply_json(&mut v);
                v
            })
            .collect();
        let mut v = json!({ "ok": true, "busy": busy, "terms": terms });
        // For the Host's patrol (adopt-term spec §2.1.1 C1, §2.4).
        if let Some(at) = *super::lock(&self.adopt_bad) {
            v["adopt_bad"] = json!(at);
        }
        let stopped = self.stopped_rows();
        if !stopped.is_empty() {
            v["stopped"] = json!(stopped);
        }
        v
    }

    /// Which terminal `term` is, and its state.
    pub(super) async fn find(&self, term: &str) -> Value {
        match self.resolve(term).await {
            Ok(st) => self.found(&st),
            Err(e) => e,
        }
    }

    /// What [`Worker::find`] says of the terminal `st`.
    fn found(&self, st: &Status) -> Value {
        let mut v = json!({ "ok": true, "term": pty_id(st), "name": st.name, "st": st.st() });
        // Another device's open asked by the Host is refused on this side (model tier spec §3).
        if self.is_host(st) {
            v["host_agent"] = json!(true);
        }
        v
    }

    /// [`Worker::find`] of the terminal a command for another device was run in, `term` (its `RAPP_TERM`): when that is no
    /// terminal here, the one the process `pid` that ran it runs in ([`Worker::run_in`]); `busy` when that one does not
    /// answer now. A program keeps the `RAPP_TERM` it was started with when it is taken up again in another terminal (host
    /// send spec §4.1).
    pub(super) async fn find_caller(&self, term: &str, pid: Option<u32>) -> Value {
        let v = self.find(term).await;
        let Some(pid) = pid.filter(|_| v["error"] == code::NOT_FOUND && is_term(term)) else { return v };
        match self.run_in(pid).await {
            Ok(Some(st)) => self.found(&st),
            Ok(None) => v,
            Err(e) => json!({ "error": e }),
        }
    }

    /// The terminal process `pid` runs in: the nearest of its ancestors that holds a terminal here (its socket or port file
    /// is there), whether that answers or not. None when it runs in none; [`code::BUSY`] when that one gives no status now,
    /// as a busy holder started inside another terminal may: the one further out is not the terminal it runs in.
    pub(super) async fn run_in(&self, pid: u32) -> Result<Option<Status>, &'static str> {
        let dir = &self.opts.pty_dir;
        let endpoint = |p: u32| local::endpoint_path(dir, p).ok().filter(|e| e.exists());
        let parent = |p: u32| crate::pty::fg::proc_of(p).map(|p| p.ppid);
        let token = local::token(dir).map_err(|_| code::BUSY)?;
        let mut below = pid;
        // Each time one further up; deeper than any real tree.
        for _ in 0..256 {
            let Some(holder) = crate::pty::window_card::holder_above(below, parent, |p| endpoint(p).is_some()) else { break };
            below = holder;
            let Some(path) = endpoint(holder) else { continue };
            match local::status(&path, &token).await {
                Ok(st) => return Ok(Some(st)),
                // A file left by a holder long gone, whose pid this ancestor has now: no holder.
                Err(Probe::Gone) => continue,
                Err(_) => return Err(code::BUSY),
            }
        }
        Ok(None)
    }

    /// The caller of a command that process `pid` ran (the service's IPC peer): the given one (its `RAPP_TERM`) while that
    /// is a terminal here, live or silent, or when the process runs in none; else the terminal it runs in
    /// ([`Worker::run_in`]). A program keeps the `RAPP_TERM` it was started with when it is taken up again in another
    /// terminal (host send spec §4.1); one with none is a person's, and stays so. Only a caller of this device (`here`, no
    /// `far`) is looked for; one that is known here, as it mostly is, costs no scan. The error is the answer: `busy` when the
    /// terminal the process runs in does not answer now.
    pub(super) async fn by_process(&self, here: &str, caller: Option<Caller>, far: Option<&Far>, pid: Option<u32>) -> Result<ByProcess, Value> {
        let kept = |caller| Ok(ByProcess { caller, moved: None });
        let (Some(given), Some(pid), None) = (&caller, pid, far) else { return kept(caller) };
        if given.dev != here || self.held_now(&given.term) {
            return kept(caller);
        }
        let st = match self.run_in(pid).await {
            Ok(Some(st)) => st,
            Ok(None) => return kept(caller),
            Err(e) => return Err(json!({ "error": e })),
        };
        let term = pty_id(&st);
        // One this worker has not seen yet may live all the same.
        if term == given.term || super::scan_told(&self.opts.pty_dir, &self.seen).await.live.iter().any(|s| pty_id(s) == given.term) {
            return kept(caller);
        }
        let dev = given.dev.clone();
        Ok(ByProcess { caller: Some(Caller { dev, term: term.clone() }), moved: Some(term) })
    }

    /// Whether the terminal `term` is held here as last seen: its holder still has its socket and lives. It may not answer
    /// just now.
    fn held_now(&self, term: &str) -> bool {
        let Some(id) = TermId::parse(term).ok().filter(|id| id.backend == PTY && id.host.is_none()) else { return false };
        let pid = super::lock(&self.seen).get(&id.name).copied();
        pid.is_some_and(|pid| local::endpoint_path(&self.opts.pty_dir, pid).is_ok_and(|p| p.exists()) && saved::pid_alive(pid))
    }

    /// A scan; with a holder that gave no answer, again up to three times. One that only closed the connection gave none
    /// either, and is among the `silent` here.
    async fn patient_scan(&self) -> local::Scan {
        let mut scan = super::scan_told(&self.opts.pty_dir, &self.seen).await;
        for _ in 0..3 {
            if scan.silent + scan.closed == 0 {
                break;
            }
            // A silent one has taken its time already.
            if scan.silent == 0 {
                tokio::time::sleep(CLOSED_AGAIN).await;
            }
            scan = super::scan_told(&self.opts.pty_dir, &self.seen).await;
        }
        scan.silent += std::mem::take(&mut scan.closed);
        scan
    }

    /// The live terminal `term`: its id, its key alone (a new one in either case, [`key::typed`]), or its name. Whose a name
    /// is can be told only once every holder has answered; one that is still silent may have it. A copy ([`Status::base`])
    /// makes the name ambiguous, and is never meant by it alone: the one that was may have ended just now. The error is the
    /// answer.
    async fn resolve(&self, term: &str) -> Result<Status, Value> {
        let none = |busy: bool| json!({ "error": if busy { code::BUSY } else { code::NOT_FOUND } });
        if let Some(key) = key::typed(term) {
            match self.by_id(&key).await {
                // A name can be written like a key.
                Err(false) if !is_term(term) => {}
                found => return found.map_err(none),
            }
        }
        if is_term(term) {
            let id = TermId::parse(term).ok().filter(|id| id.backend == PTY && id.host.is_none());
            return self.by_id(&id.ok_or_else(|| none(false))?.name).await.map_err(none);
        }
        self.by_name(term).await.map_err(|e| match e {
            Unnamed::Told(e) => e,
            Unnamed::Nobody { refused } => none(refused),
        })
    }

    /// The live terminal called `name`, as [`Worker::resolve`] says.
    async fn by_name(&self, name: &str) -> Result<Status, Unnamed> {
        let scan = self.patient_scan().await;
        if scan.silent > 0 {
            return Err(Unnamed::Told(json!({ "error": code::BUSY })));
        }
        if !scan.live.iter().any(|s| s.name == name) {
            return Err(Unnamed::Nobody { refused: scan.refused });
        }
        let mut called: Vec<Status> = scan.live.into_iter().filter(|s| s.name == name || s.base() == Some(name)).collect();
        match called.len() {
            1 => Ok(called.remove(0)),
            _ => Err(Unnamed::Told(json!({ "error": code::AMBIGUOUS, "ids": called.iter().map(pty_id).collect::<Vec<_>>() }))),
        }
    }

    /// The live session whose id ends in `name`; else whether it may live all the same.
    async fn by_id(&self, name: &str) -> Result<Status, bool> {
        match self.find_pty(name).await {
            Ok(st) => Ok(st),
            Err(e) if e == TERM_BUSY => Err(true),
            Err(_) => self.find_again(name).await,
        }
    }

    /// The session whose id ends in `name`, once [`Worker::find_pty`] did not find it; else whether it may live all the same,
    /// with a holder that hung up or refused. Its snapshot says which holder it has. Without one, only a holder that hung up
    /// may be its: one that refuses does so for good, and would stand for every id there is not.
    async fn find_again(&self, name: &str) -> Result<Status, bool> {
        let scan = self.patient_scan().await;
        if let Some(st) = scan.live.iter().find(|s| super::is_session(s, name)) {
            return Ok(st.clone());
        }
        if scan.silent == 0 && !scan.refused {
            return Err(false);
        }
        match saved::read(&self.opts.pty_dir, name).filter(|s| s.pid.is_some()) {
            Some(s) => Err(self.held(&s, &scan.live)),
            None => Err(scan.silent > 0),
        }
    }

    /// Whether the terminal that `s` is the snapshot of lives for sure, though it gave the scan that found `live` no status: the
    /// holder that keeps the snapshot still has its socket, which the scan would have removed.
    fn held(&self, s: &Snapshot, live: &[Status]) -> bool {
        !live.iter().any(|l| Some(l.pid) == s.pid) && saved::held(&self.opts.pty_dir, s, self.boot_time())
    }

    /// Whether the terminal `st` is `who`'s to end and to answer for ([`Worker::check_owner`]).
    async fn check_own(&self, st: &Status, who: Option<Asker<'_>>) -> Result<By, Value> {
        self.check_owner(st.by(), &pty_id(st), who).await
    }

    /// Whether the terminal `id`, which `by` opened, is `who`'s to end, to answer for and to take up again ([`by::owns`]): the one
    /// place this is checked. A terminal that does not answer is not gone. The caller as it is called now; the error is the answer.
    async fn check_owner(&self, by: Option<&By>, id: &str, who: Option<Asker<'_>>) -> Result<By, Value> {
        let Asker { caller, far } = who.ok_or_else(|| refused_id(code::NO_CALLER, id))?;
        if let Some(far) = far {
            let owns = |parent_gone| by::owns(by, caller, Some(&far.name), parent_gone);
            let parent = by.map(|b| b.term.as_str());
            if owns(false) || owns(far.gone.as_deref() == parent) {
                return Ok(by_of(caller, &far.name));
            }
            return Err(match parent {
                Some(p) if owns(true) => json!({ "error": code::PARENT, "term": id, "parent": p }),
                _ => refused_id(code::NOT_OWN, id),
            });
        }
        let (live, busy) = self.sure_statuses().await;
        let Some(me) = live.iter().find(|s| pty_id(s) == caller.term) else {
            return Err(refused_id(if busy { code::BUSY } else { code::NO_CALLER }, id));
        };
        let who = by_of(caller, &me.name);
        let owns = |parent_gone| by::owns(by, caller, Some(&me.name), parent_gone);
        if owns(false) {
            return Ok(who);
        }
        let parent_lives = by.is_some_and(|b| live.iter().any(|s| pty_id(s) == b.term));
        // Only a parent on the caller's device, which is this one, can be gone for sure.
        match owns(true) && !parent_lives {
            true if busy => Err(refused_id(code::BUSY, id)),
            true => Ok(who),
            false => Err(refused_id(code::NOT_OWN, id)),
        }
    }

    /// Send `t` to the terminal `term`, for the state it has now or, as an answer, for the one the caller saw. An answer
    /// takes the one who opened the terminal. When `gone` completes before it is sent (its asker gave up waiting),
    /// nothing is.
    pub(super) async fn say(
        &self,
        who: Option<Asker<'_>>,
        here: &str,
        term: &str,
        t: &Text,
        gone: impl Future<Output = ()>,
    ) -> Value {
        if t.text.len() > MAX_TEXT || t.keys.len() > MAX_KEYS {
            return json!({ "error": code::TOO_LONG });
        }
        if t.answer.is_some() && t.text.is_empty() && t.keys.is_empty() && !t.allow_once && !t.deny {
            if let Some(note) = &t.note {
                return self.note_only(who, here, term, t.answer, note).await;
            }
        }
        tokio::pin!(gone);
        let allowed = async {
            let st = self.resolve(term).await?;
            if t.answer.is_some() {
                // Only a person answers rapp's card (exec-permission spec §4.7).
                if self.opts.gates && self.gate.waiting(&pty_id(&st)).is_some() {
                    return Err(refused(super::gate::code::ONLY_PERSON, &st));
                }
                self.check_own(&st, who).await?;
            }
            Ok(st)
        };
        let st = tokio::select! {
            biased;
            _ = &mut gone => return json!({ "error": REPLY_ASKER_GONE }),
            st = allowed => match st {
                Ok(st) => st,
                Err(e) => return e,
            },
        };
        if t.external {
            // Before it goes in: whatever the terminal does on it is in the round.
            super::risk::begin(&self.rounds, &pty_id(&st), st.st().as_ref());
            self.rescan.send_modify(|g| *g += 1);
        }
        if t.answer.is_some() {
            if let Some(v) = self.answer_gated(who, here, &st, t).await {
                return v;
            }
        } else if let Err(v) = self.gate_send(who, here, &st, t, gone).await {
            return v;
        }
        if gated::start_no(&st, t) {
            return self.say_no(&st).await;
        }
        match self.say_to(&st, t).await {
            Ok(seq) => json!({ "ok": true, "term": pty_id(&st), "seq": seq }),
            Err(e) => refused(&e, &st),
        }
    }

    /// A `rapp term send` of a no to the startup question `st` is held up by: the holder types it as it would have while an open
    /// waited (term-commands spec §15.5), unless the question is gone by now or somebody typed in the last seconds (`changed`).
    async fn say_no(&self, st: &Status) -> Value {
        let (path, token) = match self.reach(st) {
            Ok(r) => r,
            Err(e) => return refused(e, st),
        };
        match local::skip_ask(&path, &token, true, Some(SEND_QUIET_MS)).await {
            Ok(v) if v["sent"] == true => {
                eprintln!("{}", json!({"ev": "start_ask_sent", "term": pty_id(st)}));
                json!({ "ok": true, "term": pty_id(st), "seq": null })
            }
            Ok(_) => refused(code::CHANGED, st),
            Err(Probe::Refused(e)) if e == code::UNSUPPORTED => refused(code::OLD_WINDOW, st),
            Err(e) => refused(&sent_code(e), st),
        }
    }

    /// [`Worker::say`] to the run `st` is of; the state's number as it went.
    async fn say_to(&self, st: &Status, t: &Text) -> Result<Value, String> {
        let now = st.st();
        // The run looks again, but for an old one.
        if t.answer.is_none() && now.as_ref().is_some_and(|s| s.state == "blocked") {
            return Err(code::ASKING.into());
        }
        let mut what = json!({ "text": t.text, "enter": t.enter, "keys": t.keys });
        // For any other state the run refuses the answer.
        let asks = now.as_ref().is_some_and(|s| s.state == "blocked" && t.answer == Some(s.seq));
        if asks && takes_a_key(st) && !t.text.is_empty() {
            if t.text.chars().nth(1).is_some() {
                return Err(code::NOT_A_KEY.into());
            }
            // The key is the whole answer: an Enter behind it could be one to the next question.
            let keys: Vec<&String> = std::iter::once(&t.text).chain(&t.keys).collect();
            what = json!({ "text": "", "enter": false, "keys": keys });
        }
        let seq = t.answer.or(t.seq).or(now.map(|s| s.seq));
        what["seq"] = json!(seq);
        if let Some(ms) = t.quiet_ms {
            what["quiet_ms"] = json!(ms);
        }
        let (path, token) = self.reach(st)?;
        if st.new_holder() {
            what["answer"] = json!(t.answer.is_some());
            return local::say(&path, &token, &what).await.map(|v| v["seq"].clone()).map_err(sent_code);
        }
        // An old run takes a `reply`, and checks its state only when there is one.
        if seq.is_none() {
            return Err(code::OLD_WINDOW.into());
        }
        match local::reply(&path, &token, &what).await {
            Ok(()) => Ok(json!(seq)),
            // Its request line is shorter: a text with much to escape does not fit.
            Err(Probe::Refused(e)) if e == "bad request" => Err(code::OLD_WINDOW.into()),
            Err(e) => Err(sent_code(e)),
        }
    }

    /// Where the run `st` is of listens, and the token for it.
    fn reach(&self, st: &Status) -> Result<(std::path::PathBuf, String), &'static str> {
        let path = local::endpoint_path(&self.opts.pty_dir, st.pid).map_err(|_| code::GONE)?;
        Ok((path, local::token(&self.opts.pty_dir).map_err(|_| code::BUSY)?))
    }

    /// The screen of the terminal `term` as text, with `lines` rows of history before it.
    pub(super) async fn read(&self, term: &str, lines: u32) -> Value {
        // The directories are for `paths` only: a screen goes to other devices, a directory does not.
        let mut v = self.page(term, lines).await.map(|(_, v)| v).unwrap_or_else(|e| e);
        if let Some(o) = v.as_object_mut() {
            o.remove("dirs");
        }
        v
    }

    /// What is written like a path on the screen of `term` (see [`crate::paths::written`]), with `lines` rows of history
    /// before it, only those of the last name `name` when it is given; the foreground program's directory (`cwd`), and with
    /// it the shell's and the one it opened in (`cwds`, in that order, each once). Errors are those of [`Self::read`].
    pub(super) async fn paths(&self, term: &str, lines: u32, name: Option<&str>) -> Value {
        let (st, v) = match self.page(term, lines).await {
            Ok(r) => r,
            Err(e) => return e,
        };
        let cols = v["cols"].as_u64().unwrap_or(0).min(u16::MAX as u64) as u16;
        let text = v["text"].as_str().unwrap_or("");
        let paths = match name {
            Some(name) => crate::paths::written_named(text, cols, cfg!(windows), name),
            None => crate::paths::written(text, cols, cfg!(windows)),
        };
        // Every directory a relative path may be written from, the program's first (SF-261213-30).
        let mut cwds: Vec<&str> = Vec::new();
        for d in [st.cwd.as_deref(), v["dirs"]["shell"].as_str(), v["dirs"]["opened"].as_str()].into_iter().flatten() {
            if !d.is_empty() && !cwds.contains(&d) {
                cwds.push(d);
            }
        }
        json!({ "ok": true, "term": pty_id(&st), "cwd": st.cwd, "cwds": cwds, "paths": paths })
    }

    /// The screen of `term` as the holder answers it, with the terminal's status; the error is the answer.
    async fn page(&self, term: &str, lines: u32) -> Result<(Status, Value), Value> {
        let st = self.resolve(term).await?;
        let (path, token) = self.reach(&st).map_err(|e| refused(e, &st))?;
        match local::read(&path, &token, lines).await {
            Ok(mut v) => {
                v["term"] = json!(pty_id(&st));
                Ok((st, v))
            }
            Err(Probe::Busy | Probe::Unsent) => Err(refused(code::BUSY, &st)),
            Err(Probe::Gone) => Err(refused(code::GONE, &st)),
            Err(Probe::Refused(e)) if e == "unsupported" => Err(refused(code::OLD_WINDOW, &st)),
            Err(Probe::Refused(e)) => Err(refused(&e, &st)),
        }
    }

    /// The terminals that are not alive, the last to end first, as the line to answer. Only snapshots are read, no timeline. There
    /// can be thousands: the line is made where they are read, not on the one thread that carries what is typed and shown.
    pub(super) async fn hist(&self) -> String {
        let live = self.pty_statuses().await;
        let line = |all: Vec<Snapshot>, dir: &std::path::Path| {
            let mut v = json!({ "ok": true });
            v["hist"] = all.into_iter().map(ended_row).collect();
            // Only once there is an archive: an answer without one is as it was.
            let shelf = archive::list(dir).unwrap_or_default();
            if !shelf.is_empty() {
                let (n, bytes) = archive::tally(&shelf);
                v["archive"] = json!({ "n": n, "bytes": bytes, "max": archive::MAX_BYTES });
            }
            v.to_string()
        };
        let line = self.with_records(&live, move |r, dir, live, boot| line(r.ended(dir, live, boot), dir)).await;
        line.unwrap_or_else(|_| json!({ "error": code::UNREADABLE }).to_string())
    }

    /// The record of the terminal `term`, alive or not, with the page of its timeline that begins at the byte `from`
    /// ([`hist::page`]), as the line to answer. Its lines go out as the JSON they are in the file, so an answer is hardly longer
    /// than a page. Neither the service nor the CLI limits the length of an answer.
    pub(super) async fn show(&self, term: &str, from: u64) -> String {
        self.find_record(term, from).await.unwrap_or_else(|e| e.to_string())
    }

    /// [`Worker::show`]; the error is the answer. An id or a key (an old one too) is looked up as it is, whoever else is silent. A
    /// name is that of a live terminal ([`Worker::by_name`]), and only when there is none that of one that ended. A holder that
    /// refuses for good may have the name too, but that would keep the one that ended from being shown for as long.
    async fn find_record(&self, term: &str, from: u64) -> Result<String, Value> {
        if let Some(key) = key::named(term) {
            let st = self.by_id(&key).await;
            match self.record(&key, st.as_ref().ok(), from).await {
                Err(code::NOT_FOUND) if matches!(st, Err(true)) => return Err(json!({ "error": code::BUSY })),
                // A name can be written like a key.
                Err(code::NOT_FOUND) if !is_term(term) => {}
                Err(code::NOT_FOUND) => return Err(json!({ "error": code::NOT_FOUND })),
                r => return r.map_err(|e| json!({ "error": e, "term": id_of(&key) })),
            }
        }
        let found = if is_term(term) { self.resolve(term).await.map_err(Unnamed::Told) } else { self.by_name(term).await };
        let (key, st) = match found {
            Ok(st) => (st.key.clone().ok_or_else(|| refused(code::OLD_WINDOW, &st))?, Some(st)),
            Err(Unnamed::Nobody { refused }) => (self.ended_called(term, refused).await?, None),
            Err(Unnamed::Told(e)) => return Err(e),
        };
        self.record(&key, st.as_ref(), from).await.map_err(|e| json!({ "error": e, "term": id_of(&key) }))
    }

    /// The key of the one terminal called `name` that is not alive, as it is or as `hist` tells it; the error is the answer. With
    /// `refused` a live one may have the name when none of these has.
    async fn ended_called(&self, name: &str, refused: bool) -> Result<String, Value> {
        let (live, name) = (self.pty_statuses().await, name.to_string());
        let called = move |all: Vec<Snapshot>| {
            let called = all.into_iter().filter(|s| s.name == name || super::plain(s.name.clone()) == name);
            called.map(|s| s.key).collect::<Vec<_>>()
        };
        let keys = self.with_records(&live, move |r, dir, live, boot| called(r.ended(dir, live, boot))).await;
        let mut keys = keys.map_err(|_| json!({ "error": code::UNREADABLE }))?;
        match keys.len() {
            0 => Err(json!({ "error": if refused { code::BUSY } else { code::NOT_FOUND } })),
            1 => Ok(keys.remove(0)),
            _ => Err(json!({ "error": code::AMBIGUOUS, "ids": keys.iter().map(|k| id_of(k)).collect::<Vec<_>>() })),
        }
    }

    /// The answer of [`Worker::show`] for `key`, whose holder gave the status `st`; none when it gave none.
    async fn record(&self, key: &str, st: Option<&Status>, from: u64) -> Result<String, &'static str> {
        let (dir, boot, key) = (self.opts.pty_dir.clone(), self.boot_time(), key.to_string());
        let called = st.map(|s| s.name.clone());
        let read = move || {
            let Record { live, snap, lines, next } = read_record(&dir, &key, boot, called, from, hist::PAGE)?;
            let archived = snap.archived;
            let mut v = json!({ "ok": true, "term": id_of(&key), "live": live, "snap": snap, "next": next });
            if archived {
                v["snap"]["archived"] = json!(true);
            }
            v["lines"] = lines.into_iter().map(|(_, l)| l).collect();
            Ok(v.to_string())
        };
        // Up to 2 MB, and the line of it: as in `hist`.
        tokio::task::spawn_blocking(read).await.unwrap_or(Err(code::UNREADABLE))
    }

    /// The terminals that are not alive as another device is told of them ([`peer_row`]), the last to end first: those put away
    /// to be taken up again (`parked`), or all the others. From the `from`th of them on, as many as fit in an answer of
    /// [`PEER_LINE`] bytes; `next` is the first that did not. One that would not fit even alone is left out.
    pub(super) async fn ended_rows(&self, parked: bool, from: u64) -> Value {
        let live = self.pty_statuses().await;
        let risks = super::lock(&self.risk).clone();
        let page = move |all: Vec<Snapshot>| {
            let is_parked = |s: &Snapshot| s.end.as_ref().is_some_and(|e| e.how == "parked");
            let from = usize::try_from(from).unwrap_or(usize::MAX);
            let used = json!({ "ok": true, "rows": [] }).to_string().len() + NEXT_ROOM;
            let rows = all.iter().filter(|s| is_parked(s) == parked).enumerate().skip(from).map(|(n, s)| {
                let mut row = peer_row(s, false);
                if risks.contains(&id_of(&s.key)) {
                    row["risk"] = json!(true);
                }
                (n, row)
            });
            let (rows, next) = fit_peer(used, rows);
            let mut v = json!({ "ok": true, "rows": rows });
            if let Some(n) = next {
                v["next"] = json!(n);
            }
            v
        };
        let rows = self.with_records(&live, move |r, dir, live, boot| page(r.ended(dir, live, boot))).await;
        rows.unwrap_or_else(|_| json!({ "error": code::UNREADABLE }))
    }

    /// The record of the terminal `term`, alive or not, as another device is told of it ([`peer_row`]), with the page of its
    /// timeline of at most [`RECORD_PAGE`] bytes that begins at the byte `from` ([`peer_line`]), less the lines at its end that
    /// do not fit in [`PEER_LINE`] once masked: the next page begins at the first of them. Only its key or its id names it, never
    /// a name. The error is the answer. With `tail`, the page holds about the last that many bytes of the timeline instead
    /// (chat: the latest turns), and the answer says `"tail":true` and the byte it begins at (`from`): an older one says neither.
    pub(super) async fn record_for_peer(&self, term: &str, from: u64, tail: Option<u64>) -> Value {
        let Some(key) = key::named(term) else { return json!({ "error": code::NOT_FOUND }) };
        let st = self.by_id(&key).await;
        let (dir, boot) = (self.opts.pty_dir.clone(), self.boot_time());
        let called = st.as_ref().ok().map(|s| s.name.clone());
        let id = id_of(&key);
        let answer = id.clone();
        let risk = self.is_risk(&id);
        let read = move || {
            let from = match tail {
                Some(n) => tail_from(&dir, &key, n.min(RECORD_PAGE))?,
                None => from,
            };
            let Record { live, snap, lines, next } = read_record(&dir, &key, boot, called, from, RECORD_PAGE)?;
            let mut v = json!({ "ok": true, "term": answer, "live": live, "row": peer_row(&snap, live) });
            if tail.is_some() {
                (v["tail"], v["from"]) = (json!(true), json!(from));
            }
            if risk {
                v["row"]["risk"] = json!(true);
            }
            let used = v.to_string().len() + r#","lines":[]"#.len() + NEXT_ROOM;
            let (lines, cut) = fit_peer(used, lines.into_iter().map(|(at, l)| (at, peer_line(l))));
            v["lines"] = Value::Array(lines);
            if let Some(n) = cut.or(next) {
                v["next"] = json!(n);
            }
            Ok(v)
        };
        match tokio::task::spawn_blocking(read).await.unwrap_or(Err(code::UNREADABLE)) {
            Ok(v) => v,
            Err(code::NOT_FOUND) if matches!(st, Err(true)) => json!({ "error": code::BUSY }),
            Err(code::NOT_FOUND) => json!({ "error": code::NOT_FOUND }),
            Err(e) => json!({ "error": e, "term": id }),
        }
    }

    /// End the terminal `term` for the one who opened it. `check`: only whether it would be ended, with the terminal's name
    /// (lesson-used spec §1); nothing is done.
    pub(super) async fn end_own(&self, who: Option<Asker<'_>>, term: &str, check: bool) -> Value {
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        let who = match self.check_own(&st, who).await {
            Ok(who) => who,
            Err(e) => return e,
        };
        if st.key.is_none() {
            return refused(code::OLD_WINDOW, &st);
        }
        if check {
            return json!({ "ok": true, "term": pty_id(&st), "name": st.name, "checked": true });
        }
        match self.end_run(&st, Some(&who)).await.map_err(sent_code) {
            Ok(()) => {
                self.sweep_later();
                json!({ "ok": true, "term": pty_id(&st) })
            }
            Err(e) => {
                // It may end yet.
                if e == code::UNSURE {
                    self.sweep_later();
                }
                refused(&e, &st)
            }
        }
    }

    /// Whether the terminal `id` was opened to stay.
    pub(super) fn is_kept(&self, id: &str) -> bool {
        super::lock(&self.kept).contains(id)
    }

    /// Mark the terminal `id` as one opened to stay, or not; written down at once, without the terminals that are gone for good
    /// (no record left). Every watch hears it now.
    fn set_kept(&self, id: &str, keep: bool) {
        let ids = {
            let mut kept = super::lock(&self.kept);
            let changed = if keep { kept.insert(id.to_string()) } else { kept.remove(id) };
            if !changed {
                return;
            }
            // What came of opening it again goes, unless it is opened again as handed to the Host (adopt-term spec §2.4).
            if !keep && !self.is_adopted(id) {
                self.restart.forget(id);
            }
            // Those gone for good with no record left go from both.
            kept.retain(|k| k == id || key::named(k).is_some_and(|k| saved::path(&self.opts.pty_dir, &k).exists()));
            kept.clone()
        };
        // By all that is opened again: never the count of a terminal handed to the Host (adopt-term spec §2.4, M2).
        self.restart_retain();
        let _ = super::kept::save(&self.opts.pty_dir, &ids);
        self.rescan.send_modify(|g| *g += 1);
    }

    /// Whether `who` is this device's Host Agent terminal, as [`Worker::asker`] tells it for the gates.
    fn asked_by_host(&self, who: Option<Asker<'_>>) -> bool {
        who.is_some_and(|w| w.far.is_none() && super::lock(&self.host).as_deref() == Some(w.caller.term.as_str()))
    }

    /// The kept terminals not opened again any more (kept-restart spec §5), for the list: their names from their records.
    pub(super) fn stopped_rows(&self) -> Vec<super::kept::StoppedRow> {
        // Those handed to the Host as well (adopt-term spec §2.4, M2).
        let mut set = super::lock(&self.kept).clone();
        set.extend(super::lock(&self.adopted).keys().cloned());
        self.restart
            .stopped(&set)
            .into_iter()
            .map(|(id, at, n)| {
                let name = key::named(&id).and_then(|k| saved::read(&self.opts.pty_dir, &k)).map(|s| s.name).unwrap_or_default();
                let adopted = self.is_adopted(&id);
                super::kept::StoppedRow { name: super::plain(name), id, at, n, adopted }
            })
            .collect()
    }

    /// Whether the terminal `id` is marked 外部风险.
    pub(super) fn is_risk(&self, id: &str) -> bool {
        super::lock(&self.risk).contains(id)
    }

    /// Mark the terminal `id` 外部风险, or not; written down at once, without the terminals that are gone for good (no record
    /// left), as [`Worker::set_kept`] does. Every watch hears it now.
    pub(super) fn set_risk(&self, id: &str, on: bool) {
        let ids = {
            let mut risks = super::lock(&self.risk);
            let changed = if on { risks.insert(id.to_string()) } else { risks.remove(id) };
            if !changed {
                return;
            }
            // Never one handed to the Host (adopt-term spec §2.6): given back to the owner.
            if on && self.set_adopted(id, false) {
                eprintln!("{{\"ev\":\"adopt_risk_returned\"}}");
            }
            risks.retain(|k| k == id || key::named(k).is_some_and(|k| saved::path(&self.opts.pty_dir, &k).exists()));
            risks.clone()
        };
        let _ = super::risk::save(&self.opts.pty_dir, &ids);
        self.rescan.send_modify(|g| *g += 1);
    }

    /// `risk` (external-risk card spec §3.2): marks the terminal `req.term` 外部风险 at once, for anyone; with `off` takes the mark
    /// off. Never for the marked terminal itself, nor for any other marked one: neither the caller it names nor the terminal the
    /// process that ran it runs in may be. At once for a person ([`RiskReq::person`]); else a card on the marked terminal waits
    /// for a person to allow it, and the answer is what came of it. A terminal not alive is taken off only by a person, by its id.
    pub(super) async fn risk_cmd(&self, req: &RiskReq, gone: impl Future<Output = ()>) -> Value {
        let st = match self.resolve(&req.term).await {
            Ok(st) => st,
            Err(e) => {
                // Put away, say: a person may still take its mark off.
                if req.off && req.person && e["error"] == code::NOT_FOUND && is_term(&req.term) && self.is_risk(&req.term) {
                    if let Some(v) = self.risk_refused(req, &req.term).await {
                        return v;
                    }
                    self.set_risk(&req.term, false);
                    return json!({ "ok": true, "term": req.term, "risk": false });
                }
                return e;
            }
        };
        let id = pty_id(&st);
        if !req.off {
            // What a person said to taking an earlier mark off is no answer for this one: told, it is not asked again.
            let decided_off = |c: &super::gate::Card| c.result.is_some() && c.ask.as_ref().is_some_and(|a| a.key == super::risk::OFF_KEY);
            if self.gate.card(&id).is_some_and(|c| decided_off(&c)) {
                self.gate.told(&id);
            }
            self.set_risk(&id, true);
            return json!({ "ok": true, "term": id, "risk": true });
        }
        if let Some(v) = self.risk_refused(req, &id).await {
            return v;
        }
        if !self.is_risk(&id) {
            return json!({ "ok": true, "term": id, "risk": false });
        }
        if req.person {
            self.set_risk(&id, false);
            return json!({ "ok": true, "term": id, "risk": false });
        }
        let here = req.here.clone().filter(|h| !h.is_empty()).or_else(|| super::lock(&self.here).clone()).unwrap_or_default();
        let who = Asker::new(&here, req.caller.as_ref(), req.far.as_ref());
        self.risk_off_card(who, &st, req.hold, gone).await
    }

    /// The answer when the mark on `id` may not be taken off for `req`: its caller (as named, or as the process that ran it shows)
    /// is a terminal marked 外部风险, that one or another. `busy` when the terminal the process runs in does not answer now.
    async fn risk_refused(&self, req: &RiskReq, id: &str) -> Option<Value> {
        let no = || Some(json!({ "error": super::risk::RISK_CARD, "msg": super::risk::RISK_CARD_MSG, "term": id }));
        // Only a caller of this device can be one of these terminals.
        if let Some(c) = req.caller.as_ref().filter(|_| req.far.is_none()) {
            if c.term == id || self.is_risk(&c.term) {
                return no();
            }
        }
        let pid = req.caller_pid?;
        match self.run_in(pid).await {
            Ok(Some(s)) if pty_id(&s) == id || self.is_risk(&pty_id(&s)) => no(),
            Ok(_) => None,
            Err(e) => Some(json!({ "error": e, "term": id })),
        }
    }

    /// `external_round` (external-risk card spec §6): the terminal `term` is in an external round from now until it rests again.
    pub(super) async fn external_round(&self, term: &str) -> Value {
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        let id = pty_id(&st);
        super::risk::begin(&self.rounds, &id, st.st().as_ref());
        self.rescan.send_modify(|g| *g += 1);
        json!({ "ok": true, "term": id })
    }

    /// Whether the command of `who` is the turn of a terminal of this device in an external round, as it is now: one that rests
    /// again (or is gone) is in none any more.
    pub(super) async fn in_external_round(&self, who: Option<Asker<'_>>) -> bool {
        let Some(term) = who.filter(|w| w.far.is_none()).map(|w| w.caller.term.as_str()) else { return false };
        if !super::risk::in_round(&self.rounds, term) {
            return false;
        }
        let Some(id) = TermId::parse(term).ok().filter(|id| id.backend == PTY && id.host.is_none()) else { return true };
        match self.find_pty(&id.name).await {
            Ok(st) => {
                if super::risk::look(&self.rounds, std::slice::from_ref(&st), false, pty_id) {
                    self.rescan.send_modify(|g| *g += 1);
                }
            }
            // Gone for sure: so is its round. Busy: it stays.
            Err(e) if e != TERM_BUSY => {
                super::lock(&self.rounds).remove(term);
                self.rescan.send_modify(|g| *g += 1);
            }
            Err(_) => {}
        }
        super::risk::in_round(&self.rounds, term)
    }

    /// Mark the terminal `term`, which the caller opened, as one opened to stay, or with `off` as one that is not; there is no
    /// cap on how many stay (slots-unlimited). Taking the mark off never ends a terminal: only the next open finds the caller
    /// has too many at work.
    pub(super) async fn keep_cmd(&self, who: Option<Asker<'_>>, term: &str, off: bool) -> Value {
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        if let Err(e) = self.check_own(&st, who).await {
            return e;
        }
        if st.key.is_none() {
            return refused(code::OLD_WINDOW, &st);
        }
        let id = pty_id(&st);
        // Not while an open counts.
        let _one = self.opening.lock().await;
        if !off {
            self.restart.marked(&id, self.asked_by_host(who));
        }
        self.set_kept(&id, !off);
        json!({ "ok": true, "term": id, "keep": !off })
    }

    /// Open a terminal in `cwd` for `who` (one that is gone opens it as nobody does) and run `argv` in it; just
    /// the shell for none, and the shell itself when `argv` is only the name or path of an installed one. A program that can
    /// be told which conversation to start gets an id of ours for it ([`resume::pin`]), unless `no_pin`. It leaves the
    /// front alone. The answer comes once the command is typed, or once the shell has a state for the next command to count
    /// from (or did not get one in [`STATE_WAIT`]). When `gone` completes before its turn, no window is opened; when it does
    /// while the window opens, the terminal is ended again.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn open_cmd(
        &self,
        who: Option<Asker<'_>>,
        name: Option<&str>,
        cwd: &str,
        argv: &[String],
        how: How,
        note: Option<&str>,
        gone: impl Future<Output = ()>,
    ) -> Value {
        let How { hold, keep, .. } = how;
        tokio::pin!(gone);
        // The Host names the model of each 小弟 it sends off (model tier spec §3); a person need not.
        let from_host = who.as_ref().is_some_and(|w| w.far.is_none() && super::lock(&self.host).as_deref() == Some(w.caller.term.as_str()));
        if from_host && crate::ai_start::crew_without_model(argv) {
            return json!({ "error": code::NO_MODEL });
        }
        let key = gated::open_key(name, cwd, argv);
        if let Some(card) = self.gate.same(who.map(|w| w.caller), None, None, Some(&key)) {
            return self.open_result(&card.target.id, card.wid, hold, gone.as_mut()).await;
        }
        let (st, line) = match self.open_for(who, name, cwd, argv, how, gone.as_mut()).await {
            Ok(x) => x,
            Err(e) => return json!({ "error": e }),
        };
        if let Some(line) = line.as_deref() {
            if let Some(v) = self.open_gated(who, &st, line, cwd, &key, hold, note, gone.as_mut()).await {
                return v;
            }
        }
        // `opening` is free again: the shell may take its time.
        if let Err(e) = self.run_first(&st, line.as_deref(), gone).await {
            if keep {
                self.set_kept(&pty_id(&st), false);
            }
            return e;
        }
        json!({ "ok": true, "term": pty_id(&st), "name": st.name })
    }

    /// The window of [`Worker::open_cmd`], and the line to type in it.
    async fn open_for(
        &self,
        who: Option<Asker<'_>>,
        name: Option<&str>,
        cwd: &str,
        argv: &[String],
        How { no_pin, keep, .. }: How,
        gone: Pin<&mut impl Future<Output = ()>>,
    ) -> Result<(Status, Option<String>), String> {
        // As for `open_named`: one that `run` would change is no good.
        if name.is_some_and(|n| crate::id::session_name(n).as_deref() != Some(n)) {
            return Err(code::INVALID_NAME.into());
        }
        let cwd = std::path::Path::new(cwd);
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err(code::NO_DIR.into());
        }
        let shells = self.shells();
        let asked = match argv {
            [one] => shells
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(one) || s.path.eq_ignore_ascii_case(one)),
            _ => None,
        };
        let shell = asked
            .or_else(|| if argv.is_empty() { shells.iter().find(|s| s.default) } else { preferred_hooked_shell(&shells) })
            .ok_or(NO_SHELL)?;
        let hex32 = &mut || local::random16() + &local::random16();
        let pinned = (!no_pin).then(|| resume::pin(argv, hex32)).flatten();
        let argv = pinned.as_ref().map_or(argv, |(argv, _)| argv.as_slice());
        let line = match asked.is_some() || argv.is_empty() {
            true => None,
            false => Some(quote_words_for(argv, &shell.path).ok_or(code::INVALID_COMMAND)?),
        };
        if line.as_ref().is_some_and(|l| l.len() > MAX_TEXT) {
            return Err(code::TOO_LONG.into());
        }
        let launchers = self.available_launchers().await;
        let _one = tokio::select! {
            biased;
            _ = gone => return Err(ASKER_GONE.into()),
            one = self.opening.lock() => one,
        };
        let opener = match who {
            Some(who) => self.opener(who, keep).await?,
            None => None,
        };
        let (by, opener) = opener.map_or((None, None), |(by, st)| (Some(by), st));
        let (app, tty) = self.beside(opener.as_ref(), &launchers)?;
        let new = NewTerm { name, by: by.as_ref(), background: true, never_late: true, ..NewTerm::default() };
        let st = self.start_named(&app, &shell.path, Some(cwd), None, tty.as_deref(), new).await?;
        // While `opening` is still held: the next open counts it as it should.
        if keep {
            self.restart.marked(&pty_id(&st), self.asked_by_host(who));
            self.set_kept(&pty_id(&st), true);
        }
        Ok((st, line))
    }

    /// The terminal app, and the tab, for a window beside the caller's: those of `opener`, its status, when it is here and its app
    /// is one this machine has (`launchers`); else this machine's first app.
    fn beside(&self, opener: Option<&Status>, launchers: &[String]) -> Result<(String, Option<String>), &'static str> {
        let app = match opener.and_then(|s| s.term_program.as_deref()) {
            Some("Apple_Terminal") => Some("Terminal"),
            Some("ghostty") => Some("Ghostty"),
            Some("iTerm.app") => Some("iTerm"),
            Some("Windows Terminal") => Some("Windows Terminal"),
            Some("控制台窗口") => Some("控制台窗口"),
            _ => None,
        };
        let app = app.filter(|a| self.app_ok(a, launchers).is_ok()).map(String::from);
        let app = app.or_else(|| self.first_app(launchers)).ok_or(NO_LAUNCHER)?;
        let tty = opener.and_then(|s| s.tty.clone()).filter(|t| !t.is_empty());
        Ok((app, tty))
    }

    /// Put the terminal `term` away for the one who opened it ([`local::park`]): not while its program works or asks, unless
    /// `force`.
    pub(super) async fn park_cmd(&self, who: Option<Asker<'_>>, term: &str, force: bool) -> Value {
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        let who = match self.check_own(&st, who).await {
            Ok(who) => who,
            Err(e) => return e,
        };
        if st.key.is_none() {
            return refused(code::OLD_WINDOW, &st);
        }
        self.park_as(&st, Some(&who), force).await
    }

    /// Put the terminal `term` away for a person, whoever opened it: as [`Worker::park_cmd`] does, and `end.by` says no one.
    pub(super) async fn park(&self, term: &str, force: bool) -> Value {
        let st = match self.resolve(term).await {
            Ok(st) => st,
            Err(e) => return e,
        };
        if st.key.is_none() {
            return refused(code::OLD_WINDOW, &st);
        }
        self.park_as(&st, None, force).await
    }

    /// Put the terminal `st` away ([`local::park`]) as `by` asked, a person when none; the answer once its holder is gone.
    async fn park_as(&self, st: &Status, by: Option<&By>, force: bool) -> Value {
        let (path, token) = match self.reach(st) {
            Ok(r) => r,
            Err(e) => return refused(e, st),
        };
        match park_answer(local::park(&path, &token, by, force).await, st) {
            Ok(()) => {
                self.rescan.send_modify(|g| *g += 1);
                self.sweep_later();
                // Not before its holder is gone: a `resume` right after would find it still there (`live`).
                let end = tokio::time::Instant::now() + PARK_GONE_WAIT;
                while path.exists() && saved::pid_alive(st.pid) && tokio::time::Instant::now() < end {
                    tokio::time::sleep(PARK_GONE_EVERY).await;
                }
                json!({ "ok": true, "term": pty_id(st) })
            }
            Err(e) => {
                // It may end yet.
                if e["error"] == code::UNSURE {
                    self.sweep_later();
                }
                e
            }
        }
    }

    /// Take the terminal `term`, which is not alive, up again for the one who opened it, in a window beside the caller's: in its
    /// directory, with its environments, and its program's command pre-typed; with `run`, run at once. `convo` in the answer is
    /// which way that takes the program's conversation up ([`Fill::how`](crate::pty::resume::Fill::how)). It counts among the caller's
    /// terminals as one `open_cmd` opens does.
    pub(super) async fn resume_cmd(&self, who: Option<Asker<'_>>, term: &str, run: bool) -> Value {
        let key = match self.ended_key(term).await {
            Ok(key) => key,
            Err(e) => return e,
        };
        let id = id_of(&key);
        let snap = match load_ended(&self.opts.pty_dir, &key) {
            Loaded::Snap(s) => *s,
            Loaded::Unreadable => return refused_id(code::UNREADABLE, &id),
            Loaded::Missing | Loaded::Bad => return json!({ "error": code::NOT_FOUND }),
        };
        let by = match self.check_owner(snap.by.as_ref(), &id, who).await {
            Ok(by) => by,
            Err(e) => return e,
        };
        // An AI agent the Host takes up again is typed, not run: a person's Enter starts it (SF-261213-31 ③).
        let cwd = std::path::PathBuf::from(snap.cwd.clone().unwrap_or_default());
        let held = run && self.host_starts_agent(who, snap.prog.as_deref(), snap.cmd.as_deref(), &cwd).await;
        let mut v = self.resume_key(&key, snap, Some(&by), run && !held, None, who, false).await;
        if held && v["ok"] == true {
            v["held"] = json!("agent");
        }
        v
    }

    /// Take the terminal `term`, which is not alive, up again for a person, whoever opened it: as [`Worker::resume_cmd`] does, but
    /// only by its key or its id, never a name; in a window of `app` when that is one this machine has, else of its first app; its
    /// command pre-typed, never run. Who opened it stays who did; it counts among no one's terminals.
    pub(super) async fn resume(&self, term: &str, app: Option<&str>) -> Value {
        let Some(key) = key::named(term) else { return json!({ "error": code::NOT_FOUND }) };
        // As an id, which is never looked up as a name.
        let key = match self.ended_key(&id_of(&key)).await {
            Ok(key) => key,
            Err(e) => return e,
        };
        let snap = match load_ended(&self.opts.pty_dir, &key) {
            Loaded::Snap(s) => *s,
            Loaded::Unreadable => return refused_id(code::UNREADABLE, &id_of(&key)),
            Loaded::Missing | Loaded::Bad => return json!({ "error": code::NOT_FOUND }),
        };
        self.resume_key(&key, snap, None, false, app, None, false).await
    }

    /// Take the terminal `key`, whose snapshot is `snap`, up again ([`Worker::resume_cmd`]) as `by` asked, a person when none. Its
    /// window is one of `app` when that is one this machine has; else beside the one of `who`, whose terminals it then counts
    /// among. With `bare` nothing is pre-typed (a clean undone, term-clean spec §6; not on Windows). The answer.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn resume_key(
        &self,
        key: &str,
        snap: Snapshot,
        by: Option<&By>,
        run: bool,
        app: Option<&str>,
        who: Option<Asker<'_>>,
        bare: bool,
    ) -> Value {
        let id = id_of(key);
        // Its shell when it is still installed, else the default one; its directory when it still is one.
        let shells = self.shells();
        let shell = shells.iter().find(|s| s.path == snap.shell).or_else(|| shells.iter().find(|s| s.default));
        let Some(shell) = shell.map(|s| s.path.clone()) else { return refused_id(NO_SHELL, &id) };
        let cwd = snap.cwd.map(std::path::PathBuf::from).filter(|p| p.is_dir());
        let launchers = self.available_launchers().await;
        let _one = self.opening.lock().await;
        // Taken up by another meanwhile.
        match self.by_id(key).await {
            Ok(st) => return refused(code::LIVE, &st),
            Err(true) => return refused_id(code::BUSY, &id),
            Err(false) => {}
        }
        // A restore (or another resume) of it is under way, or one of them timed out and its window may come yet: a window now
        // would be a second one.
        if super::starting(&mut super::lock(&self.restoring), std::time::Instant::now()).contains_key(key) {
            return refused_id(code::BUSY, &id);
        }
        let opener = match who {
            Some(who) => match self.opener(who, self.is_kept(&id)).await {
                Ok(o) => o.and_then(|(_, st)| st),
                Err(e) => return refused_id(e, &id),
            },
            None => None,
        };
        let placed = match app.filter(|a| self.app_ok(a, &launchers).is_ok()) {
            // Beside no one.
            Some(app) => Ok((app.to_string(), None)),
            None => self.beside(opener.as_ref(), &launchers),
        };
        let (app, tty) = match placed {
            Ok(b) => b,
            Err(e) => return refused_id(e, &id),
        };
        // As for a restore: who clears or deletes it meanwhile sees this.
        super::lock(&self.restoring).insert(key.to_string(), None);
        // Out of the archive only now: until it is restoring, the next look would put it back in.
        if snap.archived {
            let (dir, k) = (self.opts.pty_dir.clone(), key.to_string());
            let out = tokio::task::spawn_blocking(move || archive::take(&dir, &k)).await;
            if !matches!(out, Ok(Ok(_))) {
                super::lock(&self.restoring).remove(key);
                return refused_id(code::UNREADABLE, &id);
            }
        }
        let new = NewTerm { by, background: true, enter: run, bare, ..NewTerm::default() };
        let started = self.start_named(&app, &shell, cwd.as_deref(), Some(key), tty.as_deref(), new).await;
        if let Ok(st) = &started {
            super::lock(&self.seen).insert(st.key.clone().unwrap_or_else(|| st.name.clone()), st.pid);
        }
        match &started {
            Err(e) if super::may_come(e) => {
                let until = std::time::Instant::now() + super::LAUNCH_KEEP;
                super::lock(&self.restoring).insert(key.to_string(), Some(until))
            }
            _ => super::lock(&self.restoring).remove(key),
        };
        match started {
            Ok(st) if st.key.as_deref() == Some(key) => json!({ "ok": true, "term": pty_id(&st), "convo": st.filled() }),
            // The key came alive between the lookup and the window (a restore, say), which then started as a new terminal: not
            // the one asked for, so it is ended again.
            Ok(st) => match self.end_new(&st).await {
                true => refused_id(code::LIVE, &id),
                // Not ended: the caller is told of the window that was left.
                false => refused(code::LEFT_OPEN, &st),
            },
            Err(e) => refused_id(&e, &id),
        }
    }

    /// The key of the terminal `term` that is not alive, looked up as [`Worker::find_record`] does; the error is the answer, `live`
    /// for one that is alive.
    async fn ended_key(&self, term: &str) -> Result<String, Value> {
        if let Some(key) = key::named(term) {
            match self.by_id(&key).await {
                Ok(st) => return Err(refused(code::LIVE, &st)),
                Err(true) => return Err(json!({ "error": code::BUSY })),
                Err(false) if saved::path(&self.opts.pty_dir, &key).exists() || archive::has(&self.opts.pty_dir, &key) => return Ok(key),
                // A name can be written like a key.
                Err(false) if !is_term(term) => {}
                Err(false) => return Err(json!({ "error": code::NOT_FOUND })),
            }
        }
        let found = if is_term(term) { self.resolve(term).await.map_err(Unnamed::Told) } else { self.by_name(term).await };
        match found {
            Ok(st) => Err(refused(code::LIVE, &st)),
            Err(Unnamed::Nobody { refused }) => self.ended_called(term, refused).await,
            Err(Unnamed::Told(e)) => Err(e),
        }
    }

    /// The terminal `who` is, when it may open one more, and its status when it is here and answers; none when it is gone. A
    /// silent holder may be one more of the caller's, and counts as one. One opened to stay (`keep`) is not counted: there is
    /// no cap on those (slots-unlimited); any other counts among the caller's [`MAX_CHILDREN`].
    async fn opener(&self, Asker { caller, far }: Asker<'_>, keep: bool) -> Result<Option<(By, Option<Status>)>, &'static str> {
        let scan = self.patient_scan().await;
        let opened = |s: &&Status| s.by().is_some_and(|b| b.dev == caller.dev && b.term == caller.term);
        if !keep {
            let open = scan.live.iter().filter(opened).filter(|s| !self.is_kept(&pty_id(s))).count();
            if open >= MAX_CHILDREN {
                return Err(code::TOO_MANY);
            }
            if open + scan.silent >= MAX_CHILDREN {
                return Err(code::BUSY);
            }
        }
        let by = |name: &str| by_of(caller, name);
        // Not looked for among the terminals here: one of them may have its id.
        if let Some(far) = far {
            return Ok(Some((by(&far.name), None)));
        }
        if let Some(s) = scan.live.iter().find(|s| pty_id(s) == caller.term) {
            return Ok(Some((by(&s.name), Some(s.clone()))));
        }
        let id = TermId::parse(&caller.term).ok().filter(|id| id.backend == PTY && id.host.is_none());
        match id.and_then(|id| saved::read(&self.opts.pty_dir, &id.name)).filter(|s| self.held(s, &scan.live)) {
            Some(s) => Ok(Some((by(&s.name), None))),
            None if scan.silent > 0 => Err(code::BUSY),
            None => Ok(None),
        }
    }

    /// Type `line` in the new terminal `st` at its shell's first prompt; with none, only wait for its first state. When that
    /// cannot be done, or `gone` completes first (nobody would be told of the terminal), it is ended, not left with an idle
    /// shell; but not when the line may have gone. The error is the answer.
    async fn run_first(
        &self,
        st: &Status,
        line: Option<&str>,
        gone: Pin<&mut impl Future<Output = ()>>,
    ) -> Result<(), Value> {
        let mut skips = Skips::default();
        let done = match line {
            Some(line) => self.type_first(st, line, gone, &mut skips).await,
            None => self.first_state(st, gone, &mut skips).await,
        };
        match done {
            Ok(()) => Ok(()),
            Err(e) => Err(self.given_up(st, &e, &skips).await),
        }
    }

    /// The answer for the new terminal `st` whose first command could not be typed for `e`; it is ended, but when the command may
    /// have gone. A `no prompt` has the last rows of its screen, read before it is ended, and how many questions were said no to
    /// (term-commands spec §15.4).
    pub(super) async fn given_up(&self, st: &Status, e: &str, skips: &Skips) -> Value {
        let screen = if e == code::NO_PROMPT { self.screen_tail(st).await } else { vec![] };
        if e != code::UNSURE && !self.end_new(st).await {
            return refused(code::LEFT_OPEN, st);
        }
        let mut v = refused(e, st);
        if e == code::NO_PROMPT {
            v["screen"] = json!(screen);
            v["skipped"] = json!(skips.done);
        }
        v
    }

    /// The last rows of the screen of `st` that have something on them, each cut short; none when it cannot be read.
    async fn screen_tail(&self, st: &Status) -> Vec<String> {
        let Ok((path, token)) = self.reach(st) else { return vec![] };
        let Ok(page) = local::read(&path, &token, 0).await else { return vec![] };
        let rows: Vec<String> = page["text"]
            .as_str()
            .unwrap_or_default()
            .lines()
            .map(|r| r.trim_end().chars().filter(|c| !c.is_control()).take(SCREEN_COLS).collect::<String>())
            .filter(|r| !r.trim().is_empty())
            .collect();
        rows[rows.len().saturating_sub(SCREEN_ROWS)..].to_vec()
    }

    /// One look at the new terminal `st`, at `path`, for a yes-or-no question its startup files ask before the hook is up; said
    /// no to once it stood there [`ASK_SETTLE`] (term-commands spec §15.3). Logged without the question.
    pub(super) async fn skip_ask(&self, st: &Status, path: &std::path::Path, token: &str, s: &mut Skips) {
        if s.off || s.done >= MAX_SKIPS {
            return;
        }
        let go = s.since.is_some_and(|t| t.elapsed() >= ASK_SETTLE);
        match local::skip_ask(path, token, go, None).await {
            Ok(v) if v["sent"] == true => {
                s.done += 1;
                (s.since, s.sent_rev) = (None, v["rev"].as_u64());
                eprintln!("{}", json!({"ev": "start_ask_skipped", "term": pty_id(st), "n": s.done}));
            }
            Ok(v) if v["asks"] == true && (s.sent_rev.is_none() || v["rev"].as_u64() != s.sent_rev) => {
                s.since.get_or_insert_with(tokio::time::Instant::now);
            }
            Ok(_) => s.since = None,
            Err(Probe::Refused(e)) if e == code::UNSUPPORTED => s.off = true,
            Err(_) => {}
        }
    }

    /// End the new terminal `st` for the one whose command opened it, asking up to three times; whether it did.
    async fn end_new(&self, st: &Status) -> bool {
        let mut ended = false;
        for wait in [Duration::ZERO, END_AGAIN, END_AGAIN] {
            tokio::time::sleep(wait).await;
            ended = self.end_run(st, st.by()).await.map_or_else(|e| sent_code(e) == code::GONE, |()| true);
            if ended {
                break;
            }
        }
        self.sweep_later();
        ended
    }

    /// Wait until the new terminal `st` has a state. A shell without the hook never has: running out of time is no error.
    async fn first_state(&self, st: &Status, mut gone: Pin<&mut impl Future<Output = ()>>, skips: &mut Skips) -> Result<(), String> {
        let Ok((path, token)) = self.reach(st) else { return Ok(()) };
        let end = tokio::time::Instant::now() + STATE_WAIT.min(self.opts.prompt_wait);
        loop {
            let now = tokio::select! {
                biased;
                _ = &mut gone => return Err(ASKER_GONE.into()),
                now = local::status(&path, &token) => now,
            };
            match now {
                Ok(s) if s.st().is_some() => return Ok(()),
                Err(Probe::Gone) => return Err(code::GONE.into()),
                _ if tokio::time::Instant::now() >= end => return Ok(()),
                Ok(s) if s.unhooked => {
                    self.skip_ask(st, &path, &token, skips).await;
                    tokio::time::sleep(PROMPT_EVERY).await
                }
                _ => tokio::time::sleep(PROMPT_EVERY).await,
            }
        }
    }

    async fn type_first(
        &self,
        st: &Status,
        line: &str,
        mut gone: Pin<&mut impl Future<Output = ()>>,
        skips: &mut Skips,
    ) -> Result<(), String> {
        let (path, token) = self.reach(st)?;
        let end = tokio::time::Instant::now() + self.opts.prompt_wait;
        loop {
            let now = tokio::select! {
                biased;
                _ = &mut gone => return Err(ASKER_GONE.into()),
                now = local::status(&path, &token) => now,
            };
            match now {
                Ok(s) if s.prompt() == Some(true) => {
                    let seq = s.st().map(|s| s.seq);
                    let what = json!({ "seq": seq, "text": line, "enter": true, "when": When::Prompt });
                    match local::say(&path, &token, &what).await.map_err(sent_code) {
                        Ok(_) => return Ok(()),
                        // The prompt was not there yet after all (a start-up file that runs something, or the like), or the
                        // line did not leave.
                        Err(e) if [NOT_AT_PROMPT, code::CHANGED, code::ASKING, code::BUSY].contains(&e.as_str()) => {}
                        Err(e) => return Err(e),
                    }
                }
                Err(Probe::Gone) => return Err(code::GONE.into()),
                Ok(s) if s.unhooked => self.skip_ask(st, &path, &token, skips).await,
                _ => {}
            }
            if tokio::time::Instant::now() >= end {
                return Err(code::NO_PROMPT.into());
            }
            tokio::time::sleep(PROMPT_EVERY).await;
        }
    }
}

mod adopt;
mod gated;
mod restart;
pub(super) use restart::{Tries as RestartTries, EVERY as RESTART_EVERY};
pub use adopt::{AdoptReq, CANNOT as ADOPT_CANNOT, CREW as ADOPT_CREW, NO_HOST as ADOPT_NO_HOST};
pub(crate) use gated::{allow_keys, answers_permission, AskReq};

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[&str]) -> Vec<String> {
        w.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn plain_words_are_not_quoted() {
        let line = |w: &[&str]| quote_words(&words(w), false).unwrap();
        // So that an alias still is one.
        assert_eq!(line(&["ls", "-l", "a/b.c", "x=1", "me@host:22,+%_"]), "ls -l a/b.c x=1 me@host:22,+%_");
        assert_eq!(line(&["=ls", "~", "", "it's", "中"]), r"'=ls' '~' '' 'it'\''s' '中'");
        assert_eq!(quote_words(&words(&[r"a\b"]), true).unwrap(), r"'a\\b'");
        for bad in ["\x1b[201~", "a\rb", "\t", "\u{7f}", "\u{9b}"] {
            assert_eq!(quote_words(&words(&["echo", bad]), false), None, "{bad:?}");
        }
        assert_eq!(
            quote_words_for(&words(&["claude", "it's $x", "a b"]), r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe").unwrap(),
            format!("& {} 'it''s $x' 'a b'", crate::pty::win_words::ps_prog("claude"))
        );
        assert_eq!(
            quote_words_for(&words(&[r"C:\Program Files\tool.exe", "arg"]), "pwsh.exe").unwrap(),
            r"& 'C:\Program Files\tool.exe' 'arg'"
        );
        assert_eq!(
            quote_words_for(&words(&["echo", "hello world"]), "cmd.exe").unwrap(),
            r#"echo "hello world""#
        );
    }

    /// win-host-launch: a word with `"` (agy's `--settings` JSON) reaches the program as it is, in each Windows shell.
    #[test]
    fn windows_shells_hand_on_quotes() {
        use crate::pty::win_words::sim::{cmd_argv, ps_argv};
        let argv = words(&["agy", "--settings", r#"{"agentMode":"accept-edits","x":"b c"}"#, ""]);
        for (shell, pwsh) in [(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe", false), ("pwsh.exe", true)] {
            let line = quote_words_for(&argv, shell).unwrap();
            for cmd_file in [false, true] {
                assert_eq!(ps_argv(&line, pwsh, cmd_file), ("agy".into(), argv[1..].to_vec()), "{shell}: {line}");
            }
        }
        let line = quote_words_for(&argv, "cmd.exe").unwrap();
        assert_eq!(cmd_argv(&line), &argv[1..], "{line}");
        // npm's claude.ps1 comes first by name, and a Restricted policy refuses it: the .exe or .cmd is looked up.
        for shell in ["powershell.exe", "pwsh.exe"] {
            for argv in [words(&["claude"]), words(&["claude", "--resume", "u-1"])] {
                let line = quote_words_for(&argv, shell).unwrap();
                let call = crate::pty::win_words::sim::ps_parse(&line);
                assert_eq!((call.prog.as_str(), call.found), ("claude", true), "{shell}: {line}");
            }
        }
        // PowerShell takes `’` for a single quote too.
        let typo = words(&["claude", "it\u{2019}s"]);
        assert_eq!(ps_argv(&quote_words_for(&typo, "powershell.exe").unwrap(), false, false), ("claude".into(), typo[1..].to_vec()));
    }

    /// A record as another device sees it: never where it ran or what, nor how to take it up again.
    #[test]
    fn peer_rows_leave_out_dir_and_command() {
        let argv = ["claude", "--resume", "0b5c1d2e-3f4a-4b5c-8d6e-7f8091a2b3c4"].map(String::from).to_vec();
        let s = Snapshot {
            key: "0123456789abcdef".into(),
            name: "n\u{1b}1".into(),
            shell: "/bin/zsh".into(),
            cwd: Some("/secret/dir".into()),
            cmd: Some("vim /secret/notes.txt".into()),
            venv: Some("/secret/venv".into()),
            prog: Some("vim\u{202e}".into()),
            resume: saved::Resume::of(&argv, Some("/secret/dir"), 5),
            convo: Some(saved::Convo { prog: "claude".into(), how: "id".into(), value: "0b5c1d2e".into() }),
            first: Some("API_KEY=abc".into()),
            end: Some(saved::End { how: "parked".into(), at: 9, state: Some("idle".into()), by: None, ..Default::default() }),
            started: 1,
            saved: 8,
            ..Default::default()
        };
        assert!(s.resume.is_some());
        let keys = |v: &Value| v.as_object().unwrap().keys().cloned().collect::<std::collections::BTreeSet<_>>();
        let v = peer_row(&s, false);
        assert_eq!(keys(&v), ["key", "name", "first", "how", "at", "state", "prog"].map(String::from).into());
        assert_eq!(v, json!({"key": "0123456789abcdef", "name": "n1", "first": "API_KEY=‹密钥›", "how": "parked", "at": 9, "state": "idle", "prog": "vim"}));
        let text = v.to_string();
        assert!(!text.contains("/secret") && !text.contains("0b5c1d2e"), "{text}");
        assert_eq!(keys(&peer_row(&s, true)), ["key", "name", "first", "prog"].map(String::from).into());
        // One that could not say how it ended, with nothing else.
        let bare = Snapshot { key: "0123456789abcdef".into(), name: "t".into(), saved: 8, ..Default::default() };
        assert_eq!(peer_row(&bare, false), json!({"key": "0123456789abcdef", "name": "t", "how": "signal", "at": 8}));
        // A name that is nothing once cleaned is none.
        let nameless = Snapshot { name: "\u{1b}".into(), ..bare };
        assert_eq!(peer_row(&nameless, true), json!({"key": "0123456789abcdef"}));
    }

    /// Every shell here hands the words on as they were written.
    #[cfg(unix)]
    #[test]
    fn quoted_words_come_back() {
        let odd = [
            "a b", "it's", "'", "\"q\"", "$x", "$(id)", "`id`", "\\", "a\\", "\\'", "\\n", "*", "=ls", "a=b", "a=~", "~", "~root", "中文", "",
            "two\nlines", "\n", "!!", "#x", "{a,b}", "[a]", "a;b", "a&b", "<x", "%1", "^x", "-n", "?",
        ];
        let mut argv = words(&["/bin/sh", "-c", "printf '%s\\0' \"$@\"", "x"]);
        argv.extend(words(&odd));
        for shell in crate::shells::here().into_iter().filter(|s| ["sh", "bash", "zsh", "fish"].contains(&s.name.as_str())) {
            let line = quote_words(&argv, shell.name == "fish").unwrap();
            let out = std::process::Command::new(&shell.path).args(["-c", &line]).output().unwrap();
            let got = String::from_utf8(out.stdout).unwrap();
            assert_eq!(got.split_terminator('\0').collect::<Vec<_>>(), odd, "{}", shell.path);
        }
    }

    /// Without a connection nothing can have arrived. (Only macOS refuses one while somebody listens.)
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_text_that_never_left_is_not_unsure() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let mut opts = super::super::ServeOpts::new(d.path().join("term.json"));
        opts.launch_with = Some("/usr/bin/true".into());
        local::ensure_dirs(&opts.pty_dir).unwrap();
        let pid = std::process::id();
        let path = local::endpoint_path(&opts.pty_dir, pid).unwrap();
        let w = Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0);
        let _full = std::os::unix::net::UnixListener::bind(&path).unwrap();
        (0..5000).find_map(|_| std::os::unix::net::UnixStream::connect(&path).err()).expect("never full");
        let mut st: Status = serde_json::from_value(json!({"v": 2, "name": "n", "command": "zsh", "cols": 80, "rows": 24, "activity": 5,
            "viewers": 0, "pid": pid, "key": "0123456789abcdef", "reply": true, "st": {"state": "idle", "seq": 1}, "say": true}))
        .unwrap();
        let t: Text = serde_json::from_value(json!({"text": "x"})).unwrap();
        assert_eq!(w.say_to(&st, &t).await, Err(code::BUSY.into()));
        st.say = false;
        assert_eq!(w.say_to(&st, &t).await, Err(code::BUSY.into()));
    }

    /// Another device gets no command or directory of an open or a resume, and what was typed masked once more.
    #[test]
    fn a_peer_line_has_no_command_or_directory() {
        let resume = json!({"t": "resume", "at": 1, "convo": "id", "cmd": "CODEX_HOME=/Users/x/.codex codex resume", "cwd": "/Users/x"});
        assert_eq!(peer_line(resume), json!({"t": "resume", "at": 1, "convo": "id"}));
        let open = json!({"t": "open", "at": 1, "cwd": "/Users/x", "cmd": "XDG_CONFIG_HOME=/Users/x/c opencode"});
        assert_eq!(peer_line(open), json!({"t": "open", "at": 1}));
        let typed = json!({"t": "in", "at": 2, "src": "keys", "text": "API_KEY=abc"});
        assert_eq!(peer_line(typed)["text"], "API_KEY=‹密钥›");
        // Other lines are as they are.
        let stop = json!({"t": "stop", "at": 3, "state": "done", "seq": 1, "text": "cwd"});
        assert_eq!(peer_line(stop.clone()), stop);
    }

    /// What a park the run answered (or did not) comes to.
    #[test]
    fn what_came_of_a_park() {
        let st: Status = serde_json::from_value(json!({"v": 2, "name": "n", "command": "zsh", "cols": 80, "rows": 24, "activity": 5,
            "viewers": 0, "pid": 1, "key": "0123456789abcdef"}))
        .unwrap();
        let term = "term:pty:0123456789abcdef";
        assert_eq!(park_answer(Ok(json!({"ok": true})), &st), Ok(()));
        let busy = json!({"error": "busy", "state": "working"});
        assert_eq!(park_answer(Ok(busy), &st), Err(json!({"error": "busy", "state": "working", "term": term})));
        // Being put away already, its program's state unknown: a busy with no state.
        let busy = json!({"error": "busy", "state": null});
        assert_eq!(park_answer(Ok(busy), &st), Err(json!({"error": "busy", "term": term})));
        // An end reached it first: it is gone, as ended.
        for (refusal, error) in [("unsupported", code::OLD_WINDOW), ("ended", code::GONE)] {
            let got = park_answer(Err(Probe::Refused(refusal.into())), &st);
            assert_eq!(got, Err(json!({"error": error, "term": term})), "{refusal}");
        }
        assert_eq!(park_answer(Err(Probe::Busy), &st), Err(json!({"error": code::UNSURE, "term": term})));
        assert_eq!(park_answer(Err(Probe::Unsent), &st), Err(json!({"error": code::BUSY, "term": term})));
        assert_eq!(park_answer(Err(Probe::Gone), &st), Err(json!({"error": code::GONE, "term": term})));
    }

    /// A holder of this process that has the shell at its first prompt (its status changed by `more`), and for `say` the
    /// answer `says` (none: it never answers); asked to end it is silent the first `mute` times. What it is asked, its
    /// status left out, comes out of the channel.
    #[cfg(unix)]
    fn fake(
        w: &Worker,
        more: Value,
        says: Option<&'static str>,
        mut mute: usize,
    ) -> (Status, tokio::sync::mpsc::UnboundedReceiver<String>) {
        let pid = std::process::id();
        let dir = &w.opts.pty_dir;
        local::ensure_dirs(dir).unwrap();
        let token = local::token(dir).unwrap();
        let l = tokio::net::UnixListener::bind(local::endpoint_path(dir, pid).unwrap()).unwrap();
        let mut status = json!({"v": 2, "name": "n", "command": "zsh -l", "cols": 80, "rows": 24, "activity": 5, "viewers": 0,
            "pid": pid, "key": "0123456789abcdef", "reply": true, "prompt": true, "st": {"state": "idle", "seq": 1}, "say": true});
        status.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let st = serde_json::from_value(status.clone()).unwrap();
        let (tx, ops) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            let mut held = Vec::new();
            let mut revs = 0u64;
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let head = local::read_head(&mut tokio::io::BufReader::new(&mut s), &token).await.unwrap();
                let answer = match (head.op.as_str(), says) {
                    ("status", _) => status.to_string(),
                    ("say", None) => {
                        let _ = tx.send(head.op);
                        held.push(s);
                        continue;
                    }
                    ("end", _) if mute > 0 => {
                        mute -= 1;
                        let _ = tx.send(head.op);
                        held.push(s);
                        continue;
                    }
                    ("say", Some(a)) => a.to_string(),
                    // A startup question that comes again each time it is said no to (term-commands spec §15.3).
                    // Its output moves on each time, unless `x_rev` holds it still: a program that shows nothing of what it read.
                    ("skip_ask", _) if status["unhooked"] == true => {
                        let _ = tx.send(format!("skip_ask{}", if head.go { " go" } else { "" }));
                        revs += 1;
                        let rev = status.get("x_rev").cloned().unwrap_or(json!(revs));
                        let v = json!({"ok": true, "asks": true, "sent": head.go, "rev": rev});
                        let _ = tokio::io::AsyncWriteExt::write_all(&mut s, format!("{v}\n").as_bytes()).await;
                        continue;
                    }
                    ("read", _) if status["unhooked"] == true => {
                        json!({"ok": true, "text": format!("one\n\n{}\n\n", "x".repeat(300)) + &"Again? [Y/n] n\n".repeat(5)}).to_string()
                    }
                    _ => json!({ "ok": true }).to_string(),
                };
                if head.op != "status" {
                    let _ = tx.send(head.op);
                }
                let _ = tokio::io::AsyncWriteExt::write_all(&mut s, format!("{answer}\n").as_bytes()).await;
            }
        });
        (st, ops)
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_key_is_found_in_either_case_and_before_a_name() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let w = Worker::new("t".into(), super::super::ServeOpts::new(d.path().join("term.json")), tokio::sync::mpsc::unbounded_channel().0);
        let (st, _ops) = fake(&w, json!({"key": "1796734500T0A", "name": "1796734500t0b"}), None, 0);
        for t in ["1796734500T0A", "1796734500t0a", "term:pty:1796734500T0A", "term:pty:1796734500t0a"] {
            assert_eq!(w.resolve(t).await, Ok(st.clone()), "{t}");
        }
        // No terminal has the key, and one has the name.
        assert_eq!(w.resolve("1796734500t0b").await, Ok(st));
        for t in ["1796734500T0B", "term:pty:1796734500t0b", "1796734500t0c"] {
            assert_eq!(w.resolve(t).await, Err(json!({"error": code::NOT_FOUND})), "{t}");
        }
    }

    /// What `run_first` answers with such a holder, and what that was asked.
    #[cfg(unix)]
    async fn first(says: Option<&'static str>, gone: impl Future<Output = ()>) -> (Result<(), Value>, Vec<String>) {
        first_of(Some("hush-cmd"), says, 0, gone).await
    }

    #[cfg(unix)]
    async fn first_of(
        line: Option<&str>,
        says: Option<&'static str>,
        mute: usize,
        gone: impl Future<Output = ()>,
    ) -> (Result<(), Value>, Vec<String>) {
        first_with(json!({}), line, says, mute, gone).await
    }

    #[cfg(unix)]
    async fn first_with(
        more: Value,
        line: Option<&str>,
        says: Option<&'static str>,
        mute: usize,
        gone: impl Future<Output = ()>,
    ) -> (Result<(), Value>, Vec<String>) {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let mut opts = super::super::ServeOpts::new(d.path().join("term.json"));
        opts.launch_with = Some("/usr/bin/true".into());
        opts.prompt_wait = Duration::from_millis(400);
        let w = Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0);
        let (st, mut ops) = fake(&w, more, says, mute);
        tokio::pin!(gone);
        let r = w.run_first(&st, line, gone).await;
        (r, std::iter::from_fn(|| ops.try_recv().ok()).collect())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_first_command_not_sent_ends_the_terminal_and_one_perhaps_sent_does_not() {
        let term = "term:pty:0123456789abcdef";
        let never = std::future::pending::<()>;
        assert_eq!(first(Some(r#"{"ok":true,"seq":1}"#), never()).await, (Ok(()), words(&["say"])));
        // No answer, and an answer cut off: it may have gone.
        for says in [None, Some("")] {
            let (r, asked) = first(says, never()).await;
            assert_eq!((r, asked), (Err(json!({"error": code::UNSURE, "term": term})), words(&["say"])), "{says:?}");
        }
        // Never a prompt that stays: asked again until the time is up.
        for says in [r#"{"error":"not at an empty prompt"}"#, r#"{"error":"changed","seq":2}"#] {
            let (r, asked) = first(Some(says), never()).await;
            assert_eq!(r, Err(json!({"error": code::NO_PROMPT, "term": term, "screen": [], "skipped": 0})));
            assert!(asked.len() > 2 && asked[0] == "say" && asked[asked.len() - 1] == "end", "{asked:?}");
            // Its screen is read before it is ended; a holder that does not say its hook is not up is never asked to skip.
            assert_eq!(asked[asked.len() - 2], "read", "{asked:?}");
            assert!(!asked.iter().any(|a| a.starts_with("skip_ask")), "{asked:?}");
        }
        let (r, asked) = first(Some(r#"{"error":"unsupported"}"#), never()).await;
        assert_eq!((r, asked), (Err(json!({"error": code::OLD_WINDOW, "term": term})), words(&["say", "end"])));
        // Nobody would be told of it.
        let (r, asked) = first(Some(r#"{"ok":true,"seq":1}"#), std::future::ready(())).await;
        assert!(r.is_err());
        assert_eq!(asked, ["end"]);
    }

    /// A new terminal held up by a startup question (term-commands spec §15.3): it is looked at first, said no to only once it
    /// stood there a while, at most five times; given up, the answer has the last rows of the screen, cut short.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_startup_question_is_said_no_to_and_the_screen_told() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let mut opts = super::super::ServeOpts::new(d.path().join("term.json"));
        opts.launch_with = Some("/usr/bin/true".into());
        opts.prompt_wait = Duration::from_secs(5);
        let w = Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0);
        let (st, mut ops) = fake(&w, json!({"prompt": false, "unhooked": true, "st": null}), None, 0);
        let gone = std::future::pending::<()>();
        tokio::pin!(gone);
        let t = std::time::Instant::now();
        let r = w.run_first(&st, Some("hush-cmd"), gone).await.unwrap_err();
        let asked: Vec<String> = std::iter::from_fn(|| ops.try_recv().ok()).collect();
        let first_go = asked.iter().position(|a| a == "skip_ask go").unwrap();
        assert!(first_go >= 2 && asked[..first_go].iter().all(|a| a == "skip_ask"), "{asked:?}");
        assert_eq!(asked.iter().filter(|a| *a == "skip_ask go").count(), MAX_SKIPS as usize, "{asked:?}");
        assert!(t.elapsed() >= ASK_SETTLE * MAX_SKIPS, "{:?}", t.elapsed());
        assert_eq!(&asked[asked.len() - 2..], ["read", "end"]);
        let mut rows = vec!["x".repeat(SCREEN_COLS)];
        rows.extend(std::iter::repeat_n("Again? [Y/n] n".to_string(), SCREEN_ROWS - 1));
        assert_eq!(r, json!({"error": code::NO_PROMPT, "term": "term:pty:0123456789abcdef", "screen": rows, "skipped": MAX_SKIPS}));
    }

    /// A question still there with no output since its no went is the same one: not said no to again (a program that reads
    /// without showing it, then works on in silence).
    #[cfg(unix)]
    #[tokio::test]
    async fn a_question_answered_and_silent_is_not_answered_again() {
        let d = tempfile::Builder::new().prefix("rt").tempdir_in("/tmp").unwrap();
        let mut opts = super::super::ServeOpts::new(d.path().join("term.json"));
        opts.launch_with = Some("/usr/bin/true".into());
        opts.prompt_wait = Duration::from_secs(2);
        let w = Worker::new("t".into(), opts, tokio::sync::mpsc::unbounded_channel().0);
        let (st, mut ops) = fake(&w, json!({"prompt": false, "unhooked": true, "st": null, "x_rev": 7}), None, 0);
        let gone = std::future::pending::<()>();
        tokio::pin!(gone);
        let r = w.run_first(&st, Some("hush-cmd"), gone).await.unwrap_err();
        let asked: Vec<String> = std::iter::from_fn(|| ops.try_recv().ok()).collect();
        assert_eq!(r["skipped"], 1, "{asked:?}");
        assert_eq!(asked.iter().filter(|a| *a == "skip_ask go").count(), 1, "{asked:?}");
        // It is still looked at: once output comes, it may be a new question.
        assert!(asked.iter().filter(|a| *a == "skip_ask").count() > 5, "{asked:?}");
    }

    /// The same with nothing to run: nobody would know of the terminal.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_new_terminal_whose_asker_left_is_ended() {
        assert_eq!(first_of(None, None, 0, std::future::pending()).await, (Ok(()), words(&[])));
        let (r, asked) = first_of(None, None, 0, std::future::ready(())).await;
        assert!(r.is_err());
        assert_eq!(asked, ["end"]);
    }

    /// The first state of a shell that tells none is waited for, not insisted on; an asker that leaves meanwhile has left.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_new_terminal_need_not_have_a_state() {
        let t = std::time::Instant::now();
        let never = std::future::pending();
        assert_eq!(first_with(json!({"st": null}), None, None, 0, never).await, (Ok(()), words(&[])));
        assert!(t.elapsed() >= Duration::from_millis(400), "{:?}", t.elapsed());
        let leaves = tokio::time::sleep(Duration::from_millis(200));
        let (r, asked) = first_with(json!({"st": null}), None, None, 0, leaves).await;
        assert!(r.is_err());
        assert_eq!(asked, ["end"]);
    }

    /// That the terminal is gone again is said only when it is.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_new_terminal_that_does_not_end_is_said_to_be_open() {
        let says = Some(r#"{"error":"unsupported"}"#);
        for (mute, error) in [(1, code::OLD_WINDOW), (usize::MAX, code::LEFT_OPEN)] {
            let (r, asked) = first_of(Some("hush-cmd"), says, mute, std::future::pending()).await;
            assert_eq!(r, Err(json!({"error": error, "term": "term:pty:0123456789abcdef"})), "{asked:?}");
        }
    }
}
