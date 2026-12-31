//! The local protocol between `rapp-term run`, which holds a pty in a terminal window, and `rapp-term serve`, which
//! reaches it over a unix socket `pty/<pid>.sock` (unix) or loopback TCP via `pty\<pid>.port` (Windows). A client
//! writes a request line `{"op":…,"v":2}` (`rename` adds `"name"`, `reply` `"reply"`, `say` `"say"`, `read` `"lines"`, `card` `"card"`) and
//! then a line holding the token. A run of version 1 answers `status` and `view` whatever version the request names,
//! and `rename` as an unsupported op, as any run does an op it does not know. The token only keeps other local users
//! out (the directory is 0700 / private ACL, the token 0600 / private ACL).

use crate::wire::{Got, Lines, MAX_IN_LINE};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncWriteExt, BufReader};

#[cfg(unix)]
#[path = "local_unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "local_win.rs"]
pub(crate) mod imp;

pub use imp::{
    connect, endpoint_path, endpoints, ensure_dirs, gone, listen, name_lock, name_lock_within, token, Listener, Stream,
};
#[cfg(unix)]
pub use imp::socket_path;
#[cfg(windows)]
pub use imp::write_port_file;

/// The version of this protocol.
pub const LOCAL_V: u32 = 2;
/// How long a client has to send its request line and token.
const HEAD_WAIT: Duration = Duration::from_secs(5);
/// The longest request line.
const MAX_HEAD: usize = 4096;
/// The longest one of a `say`: all of its text may be characters that JSON writes as six bytes.
const MAX_SAY_HEAD: usize = MAX_HEAD + 6 * super::reply::MAX_TEXT;
/// How long `status` waits for a reply before calling the endpoint busy.
#[cfg(unix)]
const STATUS_WAIT: Duration = Duration::from_millis(500);
/// How long `status` waits for a reply before calling the endpoint busy.
#[cfg(windows)]
const STATUS_WAIT: Duration = Duration::from_millis(2500);
/// How long `say` and `read` wait for the answer before calling the endpoint busy.
const PAGE_WAIT: Duration = Duration::from_secs(5);
/// How long a `park` may take: the run may first tag the conversation, and wait for the program to take that in.
const PARK_WAIT: Duration = Duration::from_secs(6);
/// The longest answer line to a `say` or `read`: a screen with `wire::MAX_HISTORY` rows before it.
const MAX_PAGE: usize = 8 * 1024 * 1024;
/// The length of a token: 16 random bytes in hex.
const TOKEN_LEN: usize = 32;
/// An empty or short token file this old was left by a crash between its creation and its write.
const TOKEN_BROKEN_AFTER: Duration = Duration::from_secs(1);

/// `$ROOT/local/term`.
pub fn default_dir() -> PathBuf {
    rapp_net::config::local(&rapp_net::config::home()).join("term")
}

/// The token file was last written long enough ago that nobody is writing it now.
fn broken_token(path: &Path) -> bool {
    let Ok(at) = std::fs::metadata(path).and_then(|m| m.modified()) else { return false };
    std::time::SystemTime::now().duration_since(at).is_ok_and(|age| age > TOKEN_BROKEN_AFTER)
}

/// What a `status` request answers.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Status {
    pub v: u32,
    pub name: String,
    pub command: String,
    pub cols: u16,
    pub rows: u16,
    /// The Unix second of the last output.
    pub activity: u64,
    pub viewers: u32,
    pub pid: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    /// The session's stable key ([`crate::key`]), given at start. A run of version 1 sends none. It can be guessed, and
    /// every list has it: it says which session is meant, and is never a credential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// What the program says about itself; none when it says nothing.
    #[serde(default, deserialize_with = "super::ps::lenient", skip_serializing_if = "Option::is_none")]
    pub ps: Option<super::ps::Ps>,
    /// The title the program set for itself; none when it set none or the session was named by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// The foreground program's name (argv[0]'s file name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fg: Option<String>,
    /// The foreground program's current directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Whether the program the holder started is the foreground one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shell: Option<bool>,
    /// The holder's window tty, like `/dev/ttys012`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tty: Option<String>,
    /// The holder's `TERM_PROGRAM` (`ghostty`, `Apple_Terminal`, …): the app its window is in; none when unset or empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term_program: Option<String>,
    /// The Unix second of the last input; absent when there was none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub input: u64,
    /// The Unix second a person last typed (not a program's `reply`/`say`), 0 for never. A new holder always says it;
    /// none is an old holder, which did not tell typing from a program's input (read `input` then).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typed: Option<u64>,
    /// Whether the run takes a `reply` with no view; a run without the field is an old one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reply: bool,
    /// Whether the terminal's own shell is in front, at a prompt with nothing typed (only a hooked shell is known to
    /// be). A run without the field is an old one: it would send a `reply` whatever its `when`. Read it with
    /// [`Status::prompt`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<bool>,
    /// The terminal's shell has no hook up: none was started with it, or it has not reported yet (its startup files still
    /// run). Whether its line is empty is not known then, though `prompt` is false. A run without the field never says.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unhooked: bool,
    /// With `unhooked`: the cursor stands behind a yes-or-no question, as of oh-my-zsh's update
    /// ([`start_ask`](super::start_ask)), which a no only skips (term-commands spec §15.5).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub start_ask: bool,
    /// The terminal that opened this one with a command; none when a person did. Read it with [`Status::by`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<crate::by::By>,
    /// The state the commands see; none when neither the program nor the shell says. Read it with [`Status::st`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub st: Option<super::st::St>,
    /// Whether the run keeps `by` and `st`; one without the field is an old one. Read it with [`Status::new_holder`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub say: bool,
    /// The name it was to have, when another had it and it got a number behind it; none after a rename. Read it with
    /// [`Status::base`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// Whether a program in it reported a command that takes its session up again (never the command). A run without
    /// the field has none. Read it with [`Status::resume`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resume: bool,
    /// What was typed in the window to the card shown there ([`card`]); kept until another card or none is shown. Read it
    /// with [`Status::answer`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<super::window_card::WindowAnswer>,
    /// The card the window shows now ([`super::window_card::WindowCard::seq`]). Read it with [`Status::shown`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<u64>,
    /// The holder runs under another one: its window never answers a card. Read it with [`Status::answerable`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nested: bool,
    /// Restored, how the command it pre-typed takes its program's conversation up (`reported`, `id`, `tag`, `latest`, `none`);
    /// none when it was not restored, or by a run without the field. Read it with [`Status::filled`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filled: Option<String>,
    /// What the terminal is for ([`first`](super::saved::Snapshot::first)); none while that is not known, or by a run without
    /// the field. Read it with [`Status::first`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    /// The Unix second it was opened; of a restored one, the first time. 0 from a run without the field. Read it with
    /// [`Status::started`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub started: u64,
    /// The AI CLI in front and the model and effort it runs on, as far as known; none for any other program, where that is
    /// not read, or from a run without the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai: Option<super::ai::Ai>,
    /// Why its shell waits for the person (the hook's `need`, model tier spec §3); none when it does not, or from a run
    /// without the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub need: Option<String>,
    /// What the window sent by itself in its first seconds, by kind (`super::first_in`), once they are over; for a while.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_in: Option<super::first_in::Told>,
    /// What the program reported that was dropped, and questions something other than the program ended (fb-needs,
    /// 2026-12-31): why and the state, never what it said. None while there was none, or from a run without the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ps_lost: Option<super::ps::LostTold>,
}

impl Status {
    /// Whether the shell is at an empty prompt; none when an old run does not say.
    pub fn prompt(&self) -> Option<bool> {
        self.prompt
    }

    /// The terminal that opened this one with a command; none when a person did or an old run does not say.
    pub fn by(&self) -> Option<&crate::by::By> {
        self.by.as_ref()
    }

    /// The state the commands see. An old run that does not say has its program's.
    pub fn st(&self) -> Option<super::st::St> {
        if self.st.is_some() {
            return self.st.clone();
        }
        self.ps.as_ref().map(|p| super::st::St { state: p.state.clone(), seq: p.seq })
    }

    /// The name it was to have, when it got a number behind it because another had that; none when it has the name it was
    /// given, or an old run does not say.
    pub fn base(&self) -> Option<&str> {
        self.base.as_deref()
    }

    /// Whether it can be taken up again by a command a program reported; always false where no program reports one.
    pub fn resume(&self) -> bool {
        self.resume
    }

    /// What was typed in the window to the card shown there; none where no window answers.
    pub fn answer(&self) -> Option<super::window_card::WindowAnswer> {
        self.answer
    }

    /// Restored, how the command it pre-typed takes its program's conversation up; none where terminals are not taken up again.
    pub fn filled(&self) -> Option<&str> {
        self.filled.as_deref()
    }

    /// What the terminal is for; none while that is not known, or where no timeline is kept.
    pub fn first(&self) -> Option<&str> {
        self.first.as_deref()
    }

    /// The Unix second it was opened; 0 when an old run does not say, or where no timeline is kept.
    pub fn started(&self) -> u64 {
        self.started
    }

    /// The card the window shows now; none where no window shows one.
    pub fn shown(&self) -> Option<u64> {
        self.shown
    }

    /// Whether keys typed in the window may answer a card there, as the holder says: not where no window answers, nor in
    /// a holder run under another one.
    pub fn answerable(&self) -> bool {
        !self.nested
    }

    /// Whether the run keeps `by` and `st` (not one started by an older version).
    pub fn new_holder(&self) -> bool {
        self.say
    }
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// Why an endpoint gave no status.
#[derive(Debug, PartialEq)]
pub enum Probe {
    /// Nobody listens: a leftover endpoint file.
    Gone,
    /// No reply in time. To a `status`, also no connection though somebody listens.
    Busy,
    /// The same to a request: the connection was not made, so nothing was sent.
    Unsent,
    /// An error reply, or one that is no status.
    Refused(String),
}

/// What the failed connect `e` to `path` says of its holder: [`Probe::Gone`] only when that is sure.
pub fn unreached(path: &Path, e: &std::io::Error) -> Probe {
    #[cfg(unix)]
    let there = e.kind() == std::io::ErrorKind::ConnectionRefused && imp::listens(path);
    #[cfg(not(unix))]
    let there = {
        let _ = path;
        false
    };
    if gone(e) && !there {
        Probe::Gone
    } else {
        Probe::Busy
    }
}

async fn send_head(s: &mut Stream, op: &str, token: &str) -> std::io::Result<()> {
    send_head_with(s, serde_json::json!({ "op": op, "v": LOCAL_V }), token).await
}

async fn send_head_with(s: &mut Stream, req: serde_json::Value, token: &str) -> std::io::Result<()> {
    s.write_all(format!("{req}\n{token}\n").as_bytes()).await
}

/// 16 lowercase hex characters nobody could have guessed: a random hash seed mixed with the clock.
pub fn random16() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
    format!("{:016x}", h.finish())
}

/// What [`status`] makes of a connection that was closed with no reply at all.
const CLOSED: &str = "closed";

/// Asks the endpoint at `path` for its status.
pub async fn status(path: &Path, token: &str) -> Result<Status, Probe> {
    let ask = async {
        let mut s = imp::dial(path).await.map_err(|e| unreached(path, &e))?;
        send_head(&mut s, "status", token).await.map_err(|_| Probe::Busy)?;
        let line = match Lines::new(BufReader::new(s), MAX_IN_LINE).next().await {
            Ok(Got::Line(line)) => line,
            Ok(Got::TooLong) => return Err(Probe::Refused("bad status".into())),
            Ok(Got::Eof) | Err(_) => return Err(Probe::Refused(CLOSED.into())),
        };
        let v: serde_json::Value = serde_json::from_slice(&line).map_err(|_| Probe::Refused("bad status".into()))?;
        if let Some(e) = v.get("error") {
            return Err(Probe::Refused(e.as_str().unwrap_or("error").to_string()));
        }
        serde_json::from_value(v).map_err(|_| Probe::Refused("bad status".into()))
    };
    tokio::time::timeout(STATUS_WAIT, ask).await.unwrap_or(Err(Probe::Busy))
}

/// [`ask`] for an answer that only says whether it was done.
async fn ask_ok(path: &Path, token: &str, req: serde_json::Value) -> Result<(), Probe> {
    ask(path, token, req, STATUS_WAIT, MAX_IN_LINE).await.map(|_| ())
}

/// Sends `req` with the token and reads one line of at most `limit` bytes, `{"ok":true,…}` or `{"error":…}`, within
/// `wait`; the error is the run's reason.
async fn ask(path: &Path, token: &str, req: serde_json::Value, wait: Duration, limit: usize) -> Result<serde_json::Value, Probe> {
    answer(path, token, req, wait, limit).await.and_then(judge)
}

/// `Ok` for `{"ok":true,…}`; the reason of `{"error":…}`.
fn judge(v: serde_json::Value) -> Result<serde_json::Value, Probe> {
    match (v.get("ok"), v.get("error")) {
        (Some(serde_json::Value::Bool(true)), _) => Ok(v),
        (_, Some(e)) => Err(Probe::Refused(e.as_str().unwrap_or("error").to_string())),
        _ => Err(Probe::Refused("bad reply".into())),
    }
}

/// [`ask`] that gives the answer as it is, whatever it says.
async fn answer(path: &Path, token: &str, req: serde_json::Value, wait: Duration, limit: usize) -> Result<serde_json::Value, Probe> {
    let end = tokio::time::Instant::now() + wait;
    // Linux lets a caller wait while the backlog is full.
    let dialed = tokio::time::timeout_at(end, imp::dial(path)).await.map_err(|_| Probe::Unsent)?;
    let mut s = dialed.map_err(|e| match unreached(path, &e) {
        Probe::Busy => Probe::Unsent,
        p => p,
    })?;
    let ask = async {
        send_head_with(&mut s, req, token).await.map_err(|_| Probe::Busy)?;
        let got = Lines::new(BufReader::new(s), limit).next().await;
        let Ok(Got::Line(line)) = got else {
            return Err(Probe::Refused("bad reply".into()));
        };
        serde_json::from_slice(&line).map_err(|_| Probe::Refused("bad reply".into()))
    };
    tokio::time::timeout_at(end, ask).await.unwrap_or(Err(Probe::Busy))
}

/// Asks the run at `path` to be called `name`. A run of version 1 refuses with `unsupported`.
pub async fn rename(path: &Path, token: &str, name: &str) -> Result<(), Probe> {
    ask_ok(path, token, serde_json::json!({ "op": "rename", "v": LOCAL_V, "name": name })).await
}

/// Asks the run at `path` to end: it answers first, then ends as if its window were closed. `by` is the terminal whose
/// command does; none for a person. An old run refuses with `unsupported`.
pub async fn end(path: &Path, token: &str, by: Option<&crate::by::By>) -> Result<(), Probe> {
    ask_ok(path, token, serde_json::json!({ "op": "end", "v": LOCAL_V, "by": by })).await
}

/// Asks the run at `path` to be put away, to be taken up again later: it may first tag its program's conversation, then answers
/// and ends. `by` is as for [`end`]. `Ok` is the answer: `{"ok":true}`, or `{"error":"busy","state":…}` when it would not, as its
/// program works or asks (unless `force`). An old run refuses with `unsupported`, as does one on Windows; one that an `end` reached
/// while it waited refuses with `ended`, and ends as that.
pub async fn park(path: &Path, token: &str, by: Option<&crate::by::By>, force: bool) -> Result<serde_json::Value, Probe> {
    let req = serde_json::json!({ "op": "park", "v": LOCAL_V, "by": by, "force": force });
    let v = answer(path, token, req, PARK_WAIT, MAX_IN_LINE).await?;
    match v.get("error").and_then(|e| e.as_str()) {
        Some("busy") => Ok(v),
        _ => judge(v),
    }
}

/// Sends `r` (a `pty::reply::Reply` as JSON) to the run at `path` with no view. The refusal is the run's reason
/// (`changed`, `typed`, `empty`…); a run without the op refuses with `unsupported`.
pub async fn reply(path: &Path, token: &str, r: &serde_json::Value) -> Result<(), Probe> {
    ask_ok(path, token, serde_json::json!({ "op": "reply", "v": LOCAL_V, "reply": r })).await
}

/// Sends `s` (a `pty::reply::Say` as JSON) to the run at `path` with no view; `seq` of the answer is the state's number
/// as it went. The refusal is the run's reason (`asking`, `changed`, `typed`…); an old run refuses with `unsupported`.
pub async fn say(path: &Path, token: &str, s: &serde_json::Value) -> Result<serde_json::Value, Probe> {
    ask(path, token, serde_json::json!({ "op": "say", "v": LOCAL_V, "say": s }), PAGE_WAIT, MAX_PAGE).await
}

/// Shows `card` in the window of the run at `path`, over its last row, or takes the one there away (none). The answer
/// typed there is in the status ([`Status::answer`]) until another card or none is shown. An old run refuses with
/// `unsupported`.
pub async fn card(path: &Path, token: &str, card: Option<&super::window_card::WindowCard>) -> Result<(), Probe> {
    ask_ok(path, token, serde_json::json!({ "op": "card", "v": LOCAL_V, "card": card })).await
}

/// The screen of the run at `path` as plain text (a `pty::grid::Page`, and `st`), with `lines` rows of history before
/// it. Nobody counts as watching, and no size changes. An old run refuses with `unsupported`.
pub async fn read(path: &Path, token: &str, lines: u32) -> Result<serde_json::Value, Probe> {
    ask(path, token, serde_json::json!({ "op": "read", "v": LOCAL_V, "lines": lines }), PAGE_WAIT, MAX_PAGE).await
}

/// Asks the run at `path` whether its screen shows a yes-or-no question of the shell's startup files, before the hook is up;
/// with `go` it says no to it (term-commands spec §15.3); `quiet_ms` as in [`Head::quiet_ms`]. The answer has `asks`, `sent` once
/// the no went, and `rev`, how many bytes of output had come then. An old run refuses with `unsupported`.
pub async fn skip_ask(path: &Path, token: &str, go: bool, quiet_ms: Option<u64>) -> Result<serde_json::Value, Probe> {
    let req = serde_json::json!({ "op": "skip_ask", "v": LOCAL_V, "go": go, "quiet_ms": quiet_ms });
    ask(path, token, req, STATUS_WAIT, MAX_IN_LINE).await
}

/// The statuses of the live endpoints in `pty/`, by name. A leftover endpoint file is removed; a busy or refusing
/// endpoint is skipped.
pub async fn scan(term_dir: &Path, token: &str) -> Vec<Status> {
    scan_all(term_dir, token).await.0
}

/// [`scan`], and whether some endpoint was there but gave no status in time (busy, or not reachable just now): a
/// session missing from the statuses may be that one.
pub async fn scan_all(term_dir: &Path, token: &str) -> (Vec<Status>, bool) {
    let s = scan_told(term_dir, token).await;
    (s.live, s.silent > 0)
}

/// The statuses of the endpoints in `term_dir` that are not among `known` (SF-261213-33): a new terminal is looked for
/// among the new ones only, so that a busy one of the many already there does not hold it up.
pub async fn scan_new(term_dir: &Path, token: &str, known: &[PathBuf]) -> Vec<Status> {
    let mut probes = tokio::task::JoinSet::new();
    for path in endpoints(term_dir).into_iter().filter(|p| !known.contains(p)) {
        let token = token.to_string();
        probes.spawn(async move { status(&path, &token).await });
    }
    let mut live = Vec::new();
    while let Some(Ok(probe)) = probes.join_next().await {
        if let Ok(s) = probe {
            live.push(s);
        }
    }
    live
}

/// What a scan of `pty/` found.
#[derive(Debug, Default)]
pub struct Scan {
    /// The statuses, by name.
    pub live: Vec<Status>,
    /// How many endpoints gave no status in time.
    pub silent: usize,
    /// Some endpoint answered, but with no status (another token, a version not understood here, a closed connection).
    pub refused: bool,
    /// How many of those only closed the connection, as one out of file descriptors does: it may answer the next time.
    pub closed: usize,
}

/// [`scan_all`], and whether some endpoint refused: whoever must not miss a session counts that one too.
pub async fn scan_told(term_dir: &Path, token: &str) -> Scan {
    let mut probes = tokio::task::JoinSet::new();
    for path in endpoints(term_dir) {
        let token = token.to_string();
        probes.spawn(async move { (status(&path, &token).await, path) });
    }
    let mut scan = Scan::default();
    while let Some(Ok((probe, path))) = probes.join_next().await {
        match probe {
            Ok(s) => scan.live.push(s),
            Err(Probe::Gone) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(Probe::Busy | Probe::Unsent) => scan.silent += 1,
            Err(Probe::Refused(e)) => {
                scan.refused = true;
                scan.closed += usize::from(e == CLOSED);
            }
        }
    }
    scan.live.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.key.cmp(&b.key)).then(a.pid.cmp(&b.pid)));
    scan
}

/// A request head.
#[derive(Debug, PartialEq)]
pub struct Head {
    pub op: String,
    pub v: u32,
    /// The new name of a `rename`.
    pub name: Option<String>,
    /// What a `reply` sends.
    pub reply: Option<super::reply::Reply>,
    /// What a `say` sends.
    pub say: Option<super::reply::Say>,
    /// The rows of history a `read` wants before the screen.
    pub lines: u32,
    /// The terminal whose command an `end` or a `park` is; none for a person's.
    pub by: Option<crate::by::By>,
    /// The card a `card` shows; none takes it away.
    pub card: Option<super::window_card::WindowCard>,
    /// A `park` goes on though the program works or asks.
    pub force: bool,
    /// A `skip_ask` types its no, not only looks.
    pub go: bool,
    /// A `skip_ask` for a `rapp term send`: stopped only by a person who typed less than this many milliseconds ago, not by
    /// one who ever did.
    pub quiet_ms: Option<u64>,
}

#[derive(Deserialize)]
struct Request {
    op: String,
    v: u32,
    name: Option<String>,
    #[serde(default)]
    reply: Option<super::reply::Reply>,
    #[serde(default)]
    say: Option<super::reply::Say>,
    #[serde(default)]
    lines: u32,
    #[serde(default)]
    by: Option<crate::by::By>,
    #[serde(default)]
    card: Option<super::window_card::WindowCard>,
    #[serde(default)]
    force: bool,
    #[serde(default)]
    go: bool,
    #[serde(default)]
    quiet_ms: Option<u64>,
}

/// Reads the request line and the token line, both within `HEAD_WAIT`. The error is what to tell the client.
pub async fn read_head<R: AsyncBufRead + Unpin>(r: &mut R, token: &str) -> Result<Head, &'static str> {
    let both = async {
        let mut lines = Lines::new(&mut *r, MAX_SAY_HEAD);
        let line = next_line(&mut lines).await?;
        let sent = next_line(&mut lines).await?;
        let req: Request = serde_json::from_slice(&line).map_err(|_| "bad request")?;
        if line.len() > MAX_HEAD && req.op != "say" {
            return Err("bad request");
        }
        if sent.strip_suffix(b"\r").unwrap_or(&sent) != token.as_bytes() {
            return Err("bad token");
        }
        Ok(Head { op: req.op, v: req.v, name: req.name, reply: req.reply, say: req.say, lines: req.lines, by: req.by, card: req.card, force: req.force, go: req.go, quiet_ms: req.quiet_ms })
    };
    tokio::time::timeout(HEAD_WAIT, both).await.unwrap_or(Err("timeout"))
}

async fn next_line<R: AsyncBufRead + Unpin>(lines: &mut Lines<R>) -> Result<Vec<u8>, &'static str> {
    match lines.next().await {
        Ok(Got::Line(l)) => Ok(l),
        Ok(Got::TooLong) => Err("bad request"),
        Ok(Got::Eof) | Err(_) => Err("closed"),
    }
}

/// `base`, else `base-2`, `base-3`…: the first not in `taken`.
pub fn pick_name(base: &str, taken: &[String]) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base}-{n}")))
        .find(|c| !taken.contains(c))
        .expect("the counter never runs out")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use tokio::io::BufReader;
    #[cfg(unix)]
    use tokio::io::AsyncWriteExt;
    #[cfg(unix)]
    use tokio::net::UnixListener;

    #[cfg(unix)]
    #[test]
    fn a_status_without_resume_has_none_and_a_false_one_is_left_out() {
        let base = |more: &str| format!(r#"{{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7{more}}}"#);
        let old: Status = serde_json::from_str(&base("")).unwrap();
        assert!(!old.resume());
        assert!(!serde_json::to_string(&old).unwrap().contains("resume"));
        let new: Status = serde_json::from_str(&base(r#","resume":true"#)).unwrap();
        assert!(new.resume());
        assert_eq!(serde_json::to_value(&new).unwrap()["resume"], true);
    }

    #[cfg(unix)]
    #[test]
    fn status_says_first_and_started() {
        let base = |more: &str| format!(r#"{{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7{more}}}"#);
        let new: Status = serde_json::from_str(&base(r#","first":"修崩溃","started":100"#)).unwrap();
        assert_eq!((new.first(), new.started()), (Some("修崩溃"), 100));
        let old: Status = serde_json::from_str(&base("")).unwrap();
        assert_eq!((old.first(), old.started()), (None, 0));
        let j = serde_json::to_value(&old).unwrap();
        assert!(j.get("first").is_none() && j.get("started").is_none(), "{j}");
    }

    #[test]
    fn a_ps_this_build_cannot_read_is_no_ps_not_no_status() {
        let base = |ps: &str| format!(r#"{{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7,"ps":{ps}}}"#);
        for bad in [r#"{"state":"working","progress":999}"#, r#""x""#, r#"{"seq":1}"#, "null"] {
            let s = serde_json::from_str::<Status>(&base(bad)).unwrap();
            assert_eq!((s.ps, s.name.as_str(), s.pid), (None, "a", 7), "{bad}");
        }
        let s = serde_json::from_str::<Status>(&base(r#"{"state":"working"}"#)).unwrap();
        assert_eq!(s.ps.unwrap().state, "working");
    }

    #[test]
    fn status_without_ps_reads_and_unknown_fields_are_ignored() {
        let old = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7}"#;
        assert_eq!(serde_json::from_str::<Status>(old).unwrap().ps, None);
        let newer = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7,"ps":{"state":"done","since":1,"stopped":1,"seq":1},"later":true}"#;
        assert_eq!(serde_json::from_str::<Status>(newer).unwrap().ps.unwrap().state, "done");
    }

    #[test]
    fn a_status_title_is_optional() {
        let base = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7"#;
        let none: Status = serde_json::from_str(&format!("{base}}}")).unwrap();
        assert_eq!(none.title, None);
        assert!(!serde_json::to_string(&none).unwrap().contains("title"));
        let some: Status = serde_json::from_str(&format!(r#"{base},"title":"x"}}"#)).unwrap();
        assert_eq!(some.title.as_deref(), Some("x"));
    }

    #[test]
    fn a_status_term_program_is_optional() {
        let base = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7"#;
        let old: Status = serde_json::from_str(&format!("{base}}}")).unwrap();
        assert_eq!(old.term_program, None);
        assert!(!serde_json::to_string(&old).unwrap().contains("term_program"));
        let some: Status = serde_json::from_str(&format!(r#"{base},"term_program":"ghostty"}}"#)).unwrap();
        assert_eq!(some.term_program.as_deref(), Some("ghostty"));
        assert_eq!(serde_json::from_str::<Status>(&serde_json::to_string(&some).unwrap()).unwrap(), some);
    }

    #[cfg(unix)]
    #[test]
    fn a_status_prompt_is_optional() {
        let base = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7"#;
        let old: Status = serde_json::from_str(&format!("{base}}}")).unwrap();
        assert_eq!(old.prompt(), None);
        assert!(!serde_json::to_string(&old).unwrap().contains("prompt"));
        let new: Status = serde_json::from_str(&format!(r#"{base},"prompt":false}}"#)).unwrap();
        assert_eq!(new.prompt(), Some(false));
        assert!(serde_json::to_string(&new).unwrap().contains(r#""prompt":false"#));
    }

    #[cfg(unix)]
    #[test]
    fn a_status_by_and_st_are_optional() {
        use crate::pty::st::St;
        let base = r#"{"v":2,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":7"#;
        let old: Status = serde_json::from_str(&format!("{base}}}")).unwrap();
        assert_eq!((old.by(), old.st(), old.new_holder()), (None, None, false));
        assert_eq!(serde_json::to_string(&old).unwrap(), format!("{base}}}"));
        // An old run's program still has a state of its own.
        let ps = r#""ps":{"state":"blocked","since":1,"stopped":0,"seq":4}"#;
        let old: Status = serde_json::from_str(&format!("{base},{ps}}}")).unwrap();
        assert_eq!((old.st(), old.new_holder()), (Some(St { state: "blocked".into(), seq: 4 }), false));
        let new = r#""by":{"dev":"d1","term":"term:pty:ab","name":"boss"},"st":{"state":"blocked","seq":9},"say":true"#;
        let new: Status = serde_json::from_str(&format!("{base},{ps},{new}}}")).unwrap();
        let by = new.by().unwrap();
        assert_eq!((by.dev.as_str(), by.term.as_str(), by.name.as_str()), ("d1", "term:pty:ab", "boss"));
        assert_eq!((new.st(), new.new_holder()), (Some(St { state: "blocked".into(), seq: 9 }), true));
        assert_eq!(serde_json::from_str::<Status>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
    }

    #[cfg(unix)]
    fn mode(p: &Path) -> u32 {
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn names_count_up_from_two() {
        assert_eq!(pick_name("claude", &[]), "claude");
        assert_eq!(pick_name("claude", &["claude".into(), "claude-2".into()]), "claude-3");
    }

    #[test]
    fn the_token_is_made_once_and_kept() {
        let d = tempfile::tempdir().unwrap();
        ensure_dirs(d.path()).unwrap();
        let a = token(d.path()).unwrap();
        assert_eq!((a.len(), token(d.path()).unwrap()), (32, a.clone()));
        #[cfg(unix)]
        {
            assert_eq!(mode(&d.path().join("pty.token")), 0o600);
            assert_eq!(mode(&d.path().join("pty")), 0o700);
            assert_eq!(mode(&d.path().join("launch")), 0o700);
            assert_eq!((mode(&d.path().join("saved")), mode(&d.path().join("shell"))), (0o700, 0o700));
        }
        #[cfg(windows)]
        {
            let want = rapp_net::private::private_acl().unwrap();
            assert_eq!(rapp_net::private::acl(&d.path().join("pty.token")).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&d.path().join("pty")).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&d.path().join("launch")).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&d.path().join("saved")).unwrap(), want);
            assert_eq!(rapp_net::private::acl(&d.path().join("shell")).unwrap(), want);
        }
    }

    #[test]
    fn an_old_empty_token_file_is_made_again_at_once() {
        let d = tempfile::tempdir().unwrap();
        ensure_dirs(d.path()).unwrap();
        let path = d.path().join("pty.token");
        let f = std::fs::File::create(&path).unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(5)).unwrap();
        drop(f);
        let started = std::time::Instant::now();
        let t = token(d.path()).unwrap();
        assert!(started.elapsed() < Duration::from_millis(200), "{:?}", started.elapsed());
        assert!(t.len() == 32 && t.bytes().all(|b| b.is_ascii_hexdigit()), "{t}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), t);
        #[cfg(unix)]
        assert_eq!(mode(&path), 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn a_long_socket_path_is_an_error() {
        let long = Path::new("/tmp").join("x".repeat(100));
        assert!(socket_path(&long, 1).unwrap_err().to_string().contains("too long"));
        assert!(socket_path(Path::new("/tmp/t"), 7).unwrap().ends_with("pty/7.sock"));
    }

    #[cfg(unix)]
    #[test]
    fn the_name_lock_excludes_a_second_holder() {
        let d = tempfile::tempdir().unwrap();
        ensure_dirs(d.path()).unwrap();
        let a = name_lock(d.path()).unwrap();
        let b = std::fs::File::options().write(true).open(d.path().join("pty/.lock")).unwrap();
        assert!(b.try_lock().is_err());
        drop(a);
        assert!(b.try_lock().is_ok());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_dead_socket_is_removed_and_skipped() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let dir = d.path();
        ensure_dirs(dir).unwrap();
        let tok = token(dir).unwrap();
        // 1: bound then dropped, so it refuses.
        drop(std::os::unix::net::UnixListener::bind(dir.join("pty/1.sock")).unwrap());
        // 2: a live fake answering a status for "b".
        let live = UnixListener::bind(dir.join("pty/2.sock")).unwrap();
        let t = tok.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = live.accept().await.unwrap();
                let (r, mut w) = s.split();
                let mut r = BufReader::new(r);
                let head = read_head(&mut r, &t).await.unwrap();
                assert_eq!(head.op, "status");
                let st = Status {
                    v: 1,
                    name: "b".into(),
                    command: "sh".into(),
                    cols: 80,
                    rows: 24,
                    activity: 5,
                    viewers: 0,
                    pid: 2,
                    ticket: None,
                    key: None,
                    ps: None,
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
                };
                w.write_all(format!("{}\n", serde_json::to_string(&st).unwrap()).as_bytes()).await.unwrap();
            }
        });
        // 3: accepts and never answers.
        let busy = UnixListener::bind(dir.join("pty/3.sock")).unwrap();
        tokio::spawn(async move {
            let mut held = Vec::new();
            loop {
                held.push(busy.accept().await.unwrap());
            }
        });
        let got = scan(dir, &tok).await;
        assert_eq!(got.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["b"]);
        assert!(!dir.join("pty/1.sock").exists() && dir.join("pty/3.sock").exists());
        assert_eq!(status(&dir.join("pty/3.sock"), &tok).await.unwrap_err(), Probe::Busy);
        assert_eq!(status(&dir.join("pty/1.sock"), &tok).await.unwrap_err(), Probe::Gone);
    }

    /// On macOS a socket with too many callers waiting refuses as well: its holder is stuck, not gone.
    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_full_socket_is_busy_and_stays() {
        let fill = |p: &Path| (0..5000).find_map(|_| std::os::unix::net::UnixStream::connect(p).err()).expect("never full");
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d.path()).unwrap();
        let tok = token(d.path()).unwrap();
        let (l, path) = listen(d.path(), std::process::id()).await.unwrap();
        assert_eq!(fill(&path).kind(), std::io::ErrorKind::ConnectionRefused);
        assert_eq!(status(&path, &tok).await.unwrap_err(), Probe::Busy);
        assert_eq!(end(&path, &tok, None).await.unwrap_err(), Probe::Unsent);
        assert!(scan_all(d.path(), &tok).await.1 && path.exists());
        // However the directory is written.
        let real = std::fs::canonicalize(d.path()).unwrap();
        assert_ne!(real, d.path());
        assert!(scan_all(&real, &tok).await.1 && path.exists());
        // This process goes on, but listens there no more. That it does elsewhere is another terminal's matter.
        let d2 = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d2.path()).unwrap();
        let _elsewhere = listen(d2.path(), std::process::id()).await.unwrap();
        // Nor does one who was let in count as listening.
        let (_let_in, _) = l.accept().await.unwrap();
        fill(&path);
        drop(l);
        assert_eq!(status(&path, &tok).await.unwrap_err(), Probe::Gone);
        assert!(!scan_all(d.path(), &tok).await.1 && !path.exists());
        // One from before sockets were put in place under another name.
        let _old = tokio::net::UnixListener::bind(&path).unwrap();
        fill(&path);
        assert!(scan_all(d.path(), &tok).await.1 && path.exists());
    }

    /// Left by a holder that was killed: its pid is nobody's, or has gone to another process since.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_leftover_socket_goes_whoever_has_its_pid_now() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d.path()).unwrap();
        let tok = token(d.path()).unwrap();
        let mut dead = std::process::Command::new("/usr/bin/true").spawn().unwrap();
        dead.wait().unwrap();
        let other = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        // One with no file open at all; its output ends when the last of them is closed.
        let mut bare = std::process::Command::new("/bin/sh")
            .args(["-c", "exec /bin/sleep 30 <&- 2>&- >&-"])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Read::read_to_end(&mut bare.stdout.take().unwrap(), &mut Vec::new()).unwrap();
        // The last is root's.
        let left = [dead.id(), other.id(), bare.id(), 1].map(|pid| socket_path(d.path(), pid).unwrap());
        for p in &left {
            drop(std::os::unix::net::UnixListener::bind(p).unwrap());
            // A process another test starts just then has the socket too, until it runs its program.
            let end = std::time::Instant::now() + Duration::from_secs(10);
            while std::os::unix::net::UnixStream::connect(p).is_ok() {
                assert!(std::time::Instant::now() < end, "somebody listens on {p:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let (live, busy) = scan_all(d.path(), &tok).await;
        for mut c in [other, bare] {
            let _ = c.kill();
            let _ = c.wait();
        }
        assert!(live.is_empty() && !busy);
        assert!(left.iter().all(|p| !p.exists()));
    }

    #[cfg(unix)]
    #[test]
    fn only_a_refused_or_missing_socket_is_gone() {
        use std::io::{Error, ErrorKind};
        assert!(gone(&Error::from(ErrorKind::ConnectionRefused)));
        assert!(gone(&Error::from(ErrorKind::NotFound)));
        for k in [ErrorKind::PermissionDenied, ErrorKind::WouldBlock, ErrorKind::Other] {
            assert!(!gone(&Error::from(k)));
        }
        assert!(!gone(&Error::from_raw_os_error(libc::EMFILE)));
        assert!(!gone(&Error::from_raw_os_error(libc::EACCES)));
    }

    /// A scan takes a socket that refuses for a dead holder's and removes it: one must not be there before it listens.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_socket_listens_from_the_moment_it_is_there() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d.path()).unwrap();
        let path = socket_path(d.path(), 5).unwrap();
        let shared = std::sync::Arc::new((AtomicBool::new(false), AtomicU32::new(0)));
        let theirs = shared.clone();
        let caller = std::thread::spawn(move || {
            use std::os::unix::fs::MetadataExt;
            let file = || std::fs::symlink_metadata(&path).map(|m| m.ino()).ok();
            let (stop, met) = &*theirs;
            let mut refused = 0;
            while !stop.load(Ordering::Relaxed) {
                match std::os::unix::net::UnixStream::connect(&path) {
                    // Once each: nobody accepts here, and on macOS a full backlog refuses as well.
                    Ok(_) => {
                        met.fetch_add(1, Ordering::Relaxed);
                        let this = file();
                        while this.is_some() && file() == this && !stop.load(Ordering::Relaxed) {}
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => refused += 1,
                    Err(_) => {}
                }
            }
            refused
        });
        let (done, met) = &*shared;
        // All go on listening after their file is gone: a refusal is only ever from before one began.
        let mut all = Vec::new();
        let end = std::time::Instant::now() + Duration::from_secs(30);
        for n in 0..100 {
            let (l, p) = listen(d.path(), 5).await.unwrap();
            // Time for the caller to come by; the first stays until it did.
            std::thread::sleep(Duration::from_micros(200));
            while n == 0 && met.load(Ordering::Relaxed) == 0 && std::time::Instant::now() < end {
                std::thread::sleep(Duration::from_millis(1));
            }
            std::fs::remove_file(p).unwrap();
            all.push(l);
        }
        done.store(true, Ordering::Relaxed);
        let refused = caller.join().unwrap();
        assert!(met.load(Ordering::Relaxed) > 0, "never met");
        assert_eq!(refused, 0);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn listening_leaves_one_private_socket_and_nothing_else() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d.path()).unwrap();
        // Left by holders killed before they listened, and by one that had the same pid.
        for f in ["5.new", "77.new", "5.sock"] {
            drop(std::os::unix::net::UnixListener::bind(d.path().join("pty").join(f)).unwrap());
        }
        let (l, p) = listen(d.path(), 5).await.unwrap();
        assert_eq!(p, socket_path(d.path(), 5).unwrap());
        let all: Vec<_> = std::fs::read_dir(d.path().join("pty")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(all, ["5.sock"]);
        assert_eq!(mode(&p), 0o600);
        let (c, a) = tokio::join!(tokio::net::UnixStream::connect(&p), l.accept());
        assert!(c.is_ok() && a.is_ok());
        // The longest path that fits still does on the way there.
        let long = "x".repeat(103 - d.path().as_os_str().len() - "//pty/5.sock".len());
        let deep = d.path().join(long);
        ensure_dirs(&deep).unwrap();
        let (_l, p) = listen(&deep, 5).await.unwrap();
        assert_eq!(p.as_os_str().len(), 103);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn an_unreadable_socket_is_not_removed() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        ensure_dirs(d.path()).unwrap();
        let tok = token(d.path()).unwrap();
        let p = d.path().join("pty/4.sock");
        drop(std::os::unix::net::UnixListener::bind(&p).unwrap());
        // No access to the socket: EACCES, not a refusal.
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o000)).unwrap();
        let r = status(&p, &tok).await;
        let uid_is_root = unsafe { libc::geteuid() } == 0;
        if !uid_is_root {
            assert_eq!(r.unwrap_err(), Probe::Busy);
            assert!(scan(d.path(), &tok).await.is_empty());
            assert!(p.exists());
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_wrong_token_gets_the_error_reply() {
        let d = tempfile::Builder::new().tempdir_in("/tmp").unwrap();
        let p = d.path().join("s.sock");
        let l = UnixListener::bind(&p).unwrap();
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let (r, mut w) = s.split();
            let e = read_head(&mut BufReader::new(r), "good").await.unwrap_err();
            w.write_all(format!("{{\"error\":\"{e}\"}}\n").as_bytes()).await.unwrap();
        });
        assert_eq!(status(&p, "nope").await.unwrap_err(), Probe::Refused("bad token".into()));
    }

    #[tokio::test]
    async fn a_bad_token_is_refused() {
        let mut r = BufReader::new(&b"{\"op\":\"status\",\"v\":1}\nnope\n"[..]);
        assert_eq!(read_head(&mut r, "good").await.unwrap_err(), "bad token");
    }

    #[tokio::test]
    async fn a_good_head_is_read_and_junk_is_not() {
        let mut r = BufReader::new(&b"{\"op\":\"view\",\"v\":1,\"x\":2}\ngood\r\nrest"[..]);
        let h = read_head(&mut r, "good").await.unwrap();
        assert_eq!((h.op.as_str(), h.v), ("view", 1));
        let mut r = BufReader::new(&b"nonsense\ngood\n"[..]);
        assert_eq!(read_head(&mut r, "good").await.unwrap_err(), "bad request");
        let mut r = BufReader::new(&b"{\"op\":\"view\",\"v\":1}\n"[..]);
        assert_eq!(read_head(&mut r, "good").await.unwrap_err(), "closed");
        let long = vec![b'a'; 100_000];
        let mut r = BufReader::new(&long[..]);
        assert_eq!(read_head(&mut r, "good").await.unwrap_err(), "bad request");
    }

    #[test]
    fn unknown_status_fields_are_ignored() {
        let s: Status = serde_json::from_str(
            r#"{"v":1,"name":"a","command":"","cols":1,"rows":1,"activity":0,"viewers":0,"pid":9,"new":1}"#,
        )
        .unwrap();
        assert_eq!(s.name, "a");
        assert!(!serde_json::to_string(&s).unwrap().contains("ticket"));
        // A run of version 1 sends no key, and none is sent back.
        assert_eq!(s.key, None);
        assert!(!serde_json::to_string(&s).unwrap().contains("key"));
    }

    #[tokio::test]
    async fn a_rename_head_carries_the_name() {
        let mut r = BufReader::new(&b"{\"op\":\"rename\",\"v\":2,\"name\":\"\xe5\x90\x8e\xe7\xab\xaf\"}\ngood\n"[..]);
        let h = read_head(&mut r, "good").await.unwrap();
        assert_eq!((h.op.as_str(), h.v, h.name.as_deref()), ("rename", 2, Some("后端")));
    }

    #[tokio::test]
    async fn a_say_of_3000_bytes_fits_however_it_is_escaped() {
        let head = |op: &str, text: &str| format!("{}\ngood\n", serde_json::json!({ "op": op, "v": 2, op: { "text": text } }));
        for c in ["\"", "\n", "\x1b"] {
            let text = c.repeat(crate::pty::reply::MAX_TEXT);
            let h = read_head(&mut head("say", &text).as_bytes(), "good").await.unwrap();
            assert!(h.say.unwrap().text.unwrap() == text, "{c:?}");
            // Any other op keeps its limit.
            assert_eq!(read_head(&mut head("reply", &text).as_bytes(), "good").await.unwrap_err(), "bad request");
        }
    }
}
