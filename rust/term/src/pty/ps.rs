//! OSC 7501 program-status scanner.
//!
//! The state machine is ported from gascity `internal/runtime/programstatus/scanner.go`
//! (MIT, Copyright (c) 2026 Gas City Contributors, commit
//! 0997336456fe67f0315d9e41dabc7167e74c2fa9), without the tmux passthrough
//! unwrapping: any DCS is skipped whole, up to its `ESC \`.
//!
//! `parse` and `Records` are ported from zellij
//! `zellij-server/src/attention/program_status.rs` (MIT, Copyright (c) 2020
//! Zellij contributors, commit d73e7d5bf0ae58a13cee11ede9bab0fa141de7b6) and
//! gascity `internal/runtime/programstatus/parse.go`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use base64::alphabet::STANDARD as BASE64_STANDARD_ALPHABET;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
use base64::engine::{DecodePaddingMode, Engine as _};

/// Longest accepted sequence, `ESC ]` and terminator included.
pub const MAX_SEQUENCE: usize = 4096;
/// Longest accepted OSC 7501 report, `ESC ]` and terminator included. More than [`MAX_SEQUENCE`]: a report whose message is
/// too long to keep still says the state (agy puts the whole pending command there), and what is too long is dropped by
/// [`parse`] alone. One longer than this is dropped whole ([`Event::Overlong`]).
pub const MAX_REPORT: usize = 16 << 10;

const OSC_INTRO: usize = 2; // ESC ]
const BEL_LEN: usize = 1;
const ST_LEN: usize = 2; // ESC \
const MAX_BUFFER: usize = MAX_SEQUENCE - OSC_INTRO - BEL_LEN;
const MAX_REPORT_BUFFER: usize = MAX_REPORT - OSC_INTRO - BEL_LEN;
const P7501: &[u8] = b"7501;";
const P7502: &[u8] = b"7502;";
const P133A: &[u8] = b"133;A";
/// The mark of rApp's own shell hook. Its parameter means nothing to a terminal, nor to an older rapp-term.
const P133A_OWN: &[u8] = b"133;A;rapp=1";
const P99: &[u8] = b"9;9;";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// `ESC ] 7501 ; ?`
    Probe,
    /// Text between `ESC ] 7501 ;` and the terminator.
    Report(String),
    /// An OSC 7501 report longer than [`MAX_REPORT`]: dropped, and nothing of it is kept.
    Overlong,
    /// `OSC 133;A`, a shell prompt start. `own`: rApp's hook sent it (`133;A;rapp=1`), which it does once for each
    /// new command line that starts empty; any other may be a prompt drawn again.
    Prompt { own: bool },
    /// `OSC 0|1|2 ; text`: slot is the OSC number.
    Title { slot: u8, text: String },
    /// `OSC 7502`: a shell hook's report.
    Shell(super::shell::Report),
    /// `OSC 9;9;<dir>`: Windows Terminal current working directory convention.
    Cwd(String),
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
    Dcs,
    DcsEsc,
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Kind {
    #[default]
    Pending,
    Is7501,
    Is7502,
    Is99,
    Prompt,
    Title(u8),
    Skip,
    /// A 7501 report past [`MAX_REPORT`]: skipped, and said so at its end.
    Overlong,
}

#[derive(Default)]
pub struct Scanner {
    state: Mode,
    kind: Kind,
    buf: Vec<u8>,
}

impl Scanner {
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(Event)) {
        for &c in bytes {
            self.step(c, &mut emit);
        }
    }

    fn step(&mut self, c: u8, emit: &mut impl FnMut(Event)) {
        match self.state {
            Mode::Ground => {
                if c == 0x1b {
                    self.state = Mode::Esc;
                }
            }
            Mode::Esc => self.escape(c),
            Mode::Osc => match c {
                0x07 => self.finish(BEL_LEN, emit),
                0x1b => self.state = Mode::OscEsc,
                0x18 | 0x1a => self.state = Mode::Ground,
                _ => self.osc_byte(c),
            },
            Mode::OscEsc => {
                if c == b'\\' {
                    self.finish(ST_LEN, emit);
                } else {
                    self.escape(c); // the interrupting escape starts anew
                }
            }
            Mode::Dcs => {
                if c == 0x1b {
                    self.state = Mode::DcsEsc;
                }
            }
            Mode::DcsEsc => {
                self.state = if c == b'\\' { Mode::Ground } else { Mode::Dcs };
            }
        }
    }

    fn escape(&mut self, c: u8) {
        match c {
            b']' => {
                self.state = Mode::Osc;
                self.kind = Kind::Pending;
                self.buf.clear();
            }
            b'P' => self.state = Mode::Dcs,
            0x1b => self.state = Mode::Esc,
            _ => self.state = Mode::Ground,
        }
    }

    fn osc_byte(&mut self, c: u8) {
        match self.kind {
            Kind::Skip | Kind::Overlong => return,
            Kind::Prompt => {
                // Only as much as tells the own mark from another.
                if self.buf.len() <= P133A_OWN.len() {
                    self.buf.push(c);
                }
                return;
            }
            Kind::Is7501 | Kind::Is7502 | Kind::Is99 | Kind::Title(_) => {
                let max = if self.kind == Kind::Is7501 { MAX_REPORT_BUFFER } else { MAX_BUFFER };
                if self.buf.len() >= max {
                    self.kind = if self.kind == Kind::Is7501 { Kind::Overlong } else { Kind::Skip };
                    self.buf.clear();
                } else {
                    self.buf.push(c);
                }
                return;
            }
            Kind::Pending => {}
        }
        self.buf.push(c);
        let b = self.buf.as_slice();
        if b == P7501 {
            self.kind = Kind::Is7501;
        } else if b == P7502 {
            self.kind = Kind::Is7502;
        } else if b == P99 {
            self.kind = Kind::Is99;
            self.buf.clear();
        } else if b == b"133;A;" {
            self.kind = Kind::Prompt;
        } else if matches!(b, b"0;" | b"1;" | b"2;") {
            self.kind = Kind::Title(b[0] - b'0');
            self.buf.clear();
        } else if !(matches!(b, b"0" | b"1" | b"2")
            || P7501.starts_with(b)
            || P7502.starts_with(b)
            || P99.starts_with(b)
            || P133A.starts_with(b))
        {
            self.kind = Kind::Skip;
        }
    }

    fn finish(&mut self, term_len: usize, emit: &mut impl FnMut(Event)) {
        self.state = Mode::Ground;
        match self.kind {
            Kind::Prompt => emit(Event::Prompt { own: self.buf == P133A_OWN }),
            Kind::Pending if self.buf == P133A => emit(Event::Prompt { own: false }),
            Kind::Overlong => emit(Event::Overlong),
            Kind::Is7501 => {
                if OSC_INTRO + self.buf.len() + term_len > MAX_REPORT {
                    return emit(Event::Overlong);
                }
                let body = &self.buf[P7501.len()..];
                if body == b"?" {
                    emit(Event::Probe);
                } else {
                    emit(Event::Report(String::from_utf8_lossy(body).into_owned()));
                }
            }
            Kind::Is7502 => {
                if OSC_INTRO + self.buf.len() + term_len > MAX_SEQUENCE {
                    return;
                }
                if let Some(r) = super::shell::parse_report(&self.buf[P7502.len()..]) {
                    emit(Event::Shell(r));
                }
            }
            Kind::Title(slot) => emit(Event::Title {
                slot,
                text: String::from_utf8_lossy(&self.buf).into_owned(),
            }),
            Kind::Is99 => emit(Event::Cwd(String::from_utf8_lossy(&self.buf).into_owned())),
            _ => {}
        }
    }
}

const MAX_KEY: usize = 16;
const MAX_APP: usize = 32;
const MAX_ID: usize = 128;
const MAX_ID_SEGMENT: usize = 32;
const MAX_ID_DEPTH: usize = 8;
const MAX_MSG_ENCODED: usize = 2732;
const MAX_MSG_DECODED: usize = 2048;
const MAX_TITLE_ENCODED: usize = 256;
const MAX_TITLE_DECODED: usize = 192;
const MAX_RECORDS: usize = 256;
/// The key of the question a program's status line told of ([`Tracker::statusline_asks`]): no id a report can have.
const SIDE: &str = "\u{0}statusline";

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &BASE64_STANDARD_ALPHABET,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Working,
    Done,
    Blocked,
    Error,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Working => "working",
            State::Done => "done",
            State::Blocked => "blocked",
            State::Error => "error",
        }
    }

    pub fn is_transient(self) -> bool {
        matches!(self, State::Idle | State::Working | State::Blocked)
    }

    fn parse(s: &str) -> Option<State> {
        Some(match s {
            "idle" => State::Idle,
            "working" => State::Working,
            "done" => State::Done,
            "blocked" => State::Blocked,
            "error" => State::Error,
            _ => return None,
        })
    }

    fn rank(self) -> u8 {
        match self {
            State::Idle => 0,
            State::Working => 1,
            State::Done => 2,
            State::Error => 3,
            State::Blocked => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub id: Option<String>,
    pub state: State,
    /// permission | question | auth, only on `Blocked`.
    pub kind: Option<String>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub msg: Option<String>,
    pub progress: Option<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Set(Record),
    Clear { id: Option<String> },
}

fn is_value_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b',' | b'+' | b'/' | b'=' | b'-')
}

fn is_app_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-')
}

fn valid_id(id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_ID {
        return false;
    }
    let segments: Vec<&str> = id.split('/').collect();
    segments.len() <= MAX_ID_DEPTH
        && segments
            .iter()
            .all(|s| !s.is_empty() && s.len() <= MAX_ID_SEGMENT && s.bytes().all(is_app_byte))
}

pub(crate) fn invisible(c: char) -> bool {
    let n = c as u32;
    n == 0x061c
        || (0x200b..=0x200f).contains(&n)
        || (0x202a..=0x202e).contains(&n)
        || (0x2060..=0x2069).contains(&n)
        || n == 0xfeff
}

/// Decode a base64 text field. `Err`: the field cannot be kept ([`parse_why`] drops it, not the report).
fn decode_text(value: &str, max_encoded: usize, max_decoded: usize) -> Result<Option<String>, ()> {
    if value.len() > max_encoded {
        return Err(());
    }
    if value.is_empty() {
        return Ok(None);
    }
    let bytes = BASE64.decode(value.as_bytes()).map_err(|_| ())?;
    if bytes.len() > max_decoded {
        return Err(());
    }
    let text = String::from_utf8(bytes).map_err(|_| ())?;
    if text.chars().any(|c| {
        let n = c as u32;
        n < 0x20 || (0x7f..=0x9f).contains(&n)
    }) {
        return Err(());
    }
    let text: String = text.chars().filter(|&c| !invisible(c)).collect();
    Ok(if text.is_empty() { None } else { Some(text) })
}

/// Parse one OSC 7501 report body (the text after `7501;`). `None` drops it.
pub fn parse(body: &str) -> Option<Message> {
    parse_why(body).ok().map(|(m, _)| m)
}

/// What [`parse_why`] gives: the message and the fields of it that were dropped, or why all of it was and the state it gave.
pub type Parsed = Result<(Message, Vec<&'static str>), (&'static str, Option<&'static str>)>;

/// [`parse`], and why: the message and the fields of it that were dropped (`title`, `msg`), or why all of it was, with
/// the state it gave when that was read (`clear` for a clear).
///
/// A title or message that cannot be kept (too long, not base64, not UTF-8, with control characters) is dropped alone,
/// not with the report: gascity and zellij drop the report, and with it the state, which is what the person needs. agy
/// puts the whole pending command in `msg`, also one of several lines, and its conversation's title in every report. A
/// question with no message is never answered from afar: nothing says what it is.
pub fn parse_why(body: &str) -> Parsed {
    let mut pairs: BTreeMap<&str, &str> = BTreeMap::new();
    let mut long_key = false;
    for pair in body.split(':') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key.is_empty() || !key.bytes().all(|b| b.is_ascii_lowercase()) {
            continue;
        }
        if key.len() > MAX_KEY {
            long_key = true;
            continue;
        }
        if !value.bytes().all(is_value_byte) {
            continue;
        }
        pairs.insert(key, value);
    }
    let Some(&state_value) = pairs.get("state") else { return Err(("no_state", None)) };
    let state = if state_value == "clear" { None } else { Some(State::parse(state_value).ok_or(("state", None))?) };
    let said = Some(state.map_or("clear", State::as_str));
    if long_key {
        return Err(("key", said));
    }
    let id = match pairs.get("id") {
        Some(id) if valid_id(id) => Some((*id).to_owned()),
        Some(_) => return Err(("id", said)),
        None => None,
    };
    let app = match pairs.get("app") {
        Some(app) if app.len() > MAX_APP => return Err(("app", said)),
        Some(app) if !app.is_empty() && app.bytes().all(is_app_byte) => Some((*app).to_owned()),
        _ => None,
    };
    let mut dropped = Vec::new();
    let mut text = |key: &'static str, max_encoded: usize, max_decoded: usize| {
        let v = pairs.get(key)?;
        decode_text(v, max_encoded, max_decoded).unwrap_or_else(|()| {
            dropped.push(key);
            None
        })
    };
    let title = text("title", MAX_TITLE_ENCODED, MAX_TITLE_DECODED);
    let msg = text("msg", MAX_MSG_ENCODED, MAX_MSG_DECODED);
    let Some(state) = state else {
        return Ok((Message::Clear { id }, dropped));
    };
    let kind = if state == State::Blocked {
        pairs
            .get("kind")
            .filter(|k| matches!(**k, "permission" | "question" | "auth"))
            .map(|k| (*k).to_owned())
    } else {
        None
    };
    let progress = if matches!(state, State::Working | State::Blocked) {
        pairs
            .get("progress")
            .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            .filter(|p| p.len() == 1 || !p.starts_with('0'))
            .and_then(|p| p.parse::<u32>().ok())
            .filter(|p| *p <= 100)
            .map(|p| p as u8)
    } else {
        None
    };
    Ok((Message::Set(Record { id, state, kind, app, title, msg, progress }), dropped))
}

#[derive(Default)]
pub struct Records {
    records: BTreeMap<String, (u64, Record)>,
    sequence: u64,
}

impl Records {
    /// Returns true when the table changed.
    pub fn apply(&mut self, m: Message) -> bool {
        match m {
            Message::Clear { id: None } => {
                let changed = !self.records.is_empty();
                self.records.clear();
                changed
            }
            Message::Clear { id: Some(id) } => {
                let prefix = format!("{id}/");
                let before = self.records.len();
                self.records.retain(|k, _| k != &id && !k.starts_with(&prefix));
                before != self.records.len()
            }
            Message::Set(record) => {
                let key = record.id.clone().unwrap_or_default();
                if !self.records.contains_key(&key) && self.records.len() >= MAX_RECORDS {
                    if let Some(oldest) =
                        self.records.iter().min_by_key(|(_, (seq, _))| *seq).map(|(k, _)| k.clone())
                    {
                        self.records.remove(&oldest);
                    }
                }
                self.sequence += 1;
                let changed = self.records.get(&key).map(|(_, old)| old != &record).unwrap_or(true);
                self.records.insert(key, (self.sequence, record));
                changed
            }
        }
    }

    /// Drop idle, working and blocked records; done and error stay.
    pub fn drop_transient(&mut self) -> bool {
        let before = self.records.len();
        self.records.retain(|_, (_, r)| !r.state.is_transient());
        before != self.records.len()
    }

    /// Drop idle and working records; a question, done and error stay. For a prompt mark that is not rApp's own: it may
    /// be another shell integration's, or come from a program's own output, while the program still waits for the person.
    pub fn drop_unasked(&mut self) -> bool {
        let before = self.records.len();
        self.records.retain(|_, (_, r)| !matches!(r.state, State::Idle | State::Working));
        before != self.records.len()
    }

    /// Whether `drop_transient` would drop any.
    pub fn has_transient(&self) -> bool {
        self.records.values().any(|(_, r)| r.state.is_transient())
    }

    /// The root record, raised by a blocked or error child; `app` is inherited
    /// from the nearest ancestor when empty.
    pub fn deciding(&self) -> Option<Record> {
        let mut best = self.records.get("").map(|(_, r)| r.clone());
        for (key, (_, r)) in &self.records {
            if key.is_empty() || !matches!(r.state, State::Blocked | State::Error) {
                continue;
            }
            if best.as_ref().is_none_or(|b| r.state.rank() > b.state.rank()) {
                best = Some(r.clone());
            }
        }
        best.map(|mut r| {
            // What a status line told is not the program's report: no keys of the program's answer it from afar.
            if r.app.is_none() && r.id.as_deref() != Some(SIDE) {
                r.app = self.inherited_app(r.id.as_deref());
            }
            r
        })
    }

    /// Number of records with an id.
    pub fn children(&self) -> usize {
        self.records.keys().filter(|k| !k.is_empty() && *k != SIDE).count()
    }

    /// The first `CHILDREN` records that have an id, by id, and how many more there are.
    pub fn listed(&self) -> (Vec<Child>, u32) {
        let mut all = self.records.iter().filter(|(k, _)| !k.is_empty() && *k != SIDE);
        let list = all
            .by_ref()
            .take(CHILDREN)
            .map(|(k, (_, r))| Child {
                id: k.clone(),
                title: r.title.clone().map(|t| cut(t, CHILD_TITLE_CHARS)),
                state: r.state.as_str().to_string(),
            })
            .collect();
        (list, all.count() as u32)
    }

    fn inherited_app(&self, id: Option<&str>) -> Option<String> {
        let mut cur = id?;
        loop {
            let parent = cur.rsplit_once('/').map(|(p, _)| p).unwrap_or("");
            if let Some((_, r)) = self.records.get(parent) {
                if r.app.is_some() {
                    return r.app.clone();
                }
            }
            if parent.is_empty() {
                return None;
            }
            cur = parent;
        }
    }

    #[cfg(test)]
    fn get(&self, id: &str) -> Option<&Record> {
        self.records.get(id).map(|(_, r)| r)
    }
}

#[cfg(test)]
pub(crate) fn capture(name: &str) -> (Vec<u8>, Vec<usize>) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/ps");
    let data = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
    let reads: Vec<usize> = std::fs::read_to_string(dir.join(format!("{name}.reads")))
        .unwrap()
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(reads.iter().sum::<usize>(), data.len(), "{name}");
    (data, reads)
}

#[cfg(test)]
pub(crate) fn chunks(name: &str) -> Vec<Vec<u8>> {
    let (data, reads) = capture(name);
    let mut at = 0;
    reads
        .iter()
        .map(|&n| {
            at += n;
            data[at - n..at].to_vec()
        })
        .collect()
}

/// What the program is told when it probes: a fixed answer, never anything from a report.
pub const PROBE_REPLY: &[u8] = b"\x1b]7501;?\x1b\\";
/// Most answers sent for one chunk of output.
pub const MAX_REPLIES: usize = 64;

/// At most this many chars of `msg` go into a snapshot; a longer one is cut and gets `…`.
pub const MSG_CHARS: usize = 200;
/// A snapshot lists this many children; the rest are only counted.
pub const CHILDREN: usize = 8;
/// A child's `title` is cut to this many chars, with `…`.
pub const CHILD_TITLE_CHARS: usize = 60;

/// The program's status as the session list shows it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Ps {
    /// idle | working | done | blocked | error
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub msg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<u8>,
    /// The Unix second this `state` began.
    #[serde(default)]
    pub since: u64,
    /// The Unix second the program last stopped (working or blocked to done, error or idle); 0 if never.
    #[serde(default)]
    pub stopped: u64,
    /// Goes up by one whenever the snapshot changes, and for a new question that looks like the last. Not when only
    /// `children` or `children_more` do.
    #[serde(default)]
    pub seq: u64,
    /// The `seq` the question began with, when only what its box shows changed since: OpenCode shows what "Always allow"
    /// would allow in the place of the command. None when it is `seq`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<u64>,
    /// What a program that only reports that it asks (OpenCode) has on its screen; none until that was read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<super::ask::Ask>,
    /// The first records that have an id, by id; at most `CHILDREN`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Child>,
    /// How many more there are than `children` lists.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub children_more: u32,
}

/// One sub-agent or task the program reports under its own id.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Child {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// idle | working | done | blocked | error
    pub state: String,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Ps {
    /// Whether what is asked is only on the screen.
    pub fn reads_screen(&self) -> bool {
        self.state == State::Blocked.as_str() && matches!(self.app.as_deref(), Some("opencode" | "codex" | DSH | GEMINI))
    }

    /// dsh-tui's box as it reports it: every one, a request to run something too, says `kind=question`.
    fn dsh_asks(&self) -> bool {
        self.app.as_deref() == Some(DSH) && self.state == State::Blocked.as_str() && self.kind.as_deref() == Some(QUESTION)
    }
}

/// dsh-tui's `app`. Its reports cannot tell a question from a request to run something
/// (`docs/superpowers/specs/2026-12-18-rapp-dsh-tui-design.md` §3.1): what it asks is taken for a permission, which only a
/// person answers, until its screen shows a question.
const DSH: &str = "dsh";
const QUESTION: &str = "question";
const PERMISSION: &str = "permission";

/// Gemini CLI's `app`. It reports no OSC 7501: what it does is in the window title it keeps
/// (`docs/superpowers/specs/2026-12-27-rapp-gemini-cli-design.md` §2), read here as its report.
pub const GEMINI: &str = "gemini";
/// How the titles Gemini CLI (0.74.1, `packages/cli/src/utils/windowTitle.ts`) writes begin, and what each says. What it
/// asks is taken for a permission, which only a person answers: a title cannot tell a question from a request.
const GEMINI_TITLES: [(&str, State); 4] = [
    ("\u{25c7}  Ready", State::Idle),
    ("\u{2726}  ", State::Working),
    ("\u{23f2}  Working\u{2026}", State::Working),
    ("\u{270b}  Action Required", State::Blocked),
];
/// It pads every title to this many UTF-16 units; one of another length is not its own.
const GEMINI_TITLE_UNITS: usize = 80;

/// What the window title `text` says of Gemini CLI: its status, a clear for the empty title it leaves when it quits, or
/// none for a title that is not one of its own.
fn gemini_title(text: &str) -> Option<Message> {
    if text.is_empty() {
        return Some(Message::Clear { id: None });
    }
    if text.encode_utf16().count() != GEMINI_TITLE_UNITS || text.trim_end() == text {
        return None;
    }
    // A whole word: the name of its directory follows after a space.
    let whole = |head: &str| text.strip_prefix(head).is_some_and(|rest| head.ends_with(' ') || rest.starts_with(' '));
    let state = GEMINI_TITLES.iter().find(|(head, _)| whole(head))?.1;
    let kind = (state == State::Blocked).then(|| PERMISSION.to_string());
    Some(Message::Set(Record { id: None, state, kind, app: Some(GEMINI.into()), title: None, msg: None, progress: None }))
}

/// For `Status.ps`: a snapshot this build cannot read (a newer `run`) is no status, not a failed `Status`.
pub fn lenient<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Ps>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(v).ok().flatten())
}

/// How many of the last reports dropped, and questions ended, a [`Tracker`] keeps ([`Tracker::lost`]).
pub const LOST_KEPT: usize = 8;

/// A report of the program that was dropped, or a part of it, or a question that something other than the program ended:
/// when, why, and the state it was about. Never what the program said.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PsLost {
    /// The Unix second of the last of them.
    pub at: u64,
    /// `no_state`, `state`, `key`, `id`, `app`, `too_long`: the report was dropped. `title`, `msg`: only that part of
    /// it. `prompt` (rApp's own mark of a new line), `shell_back` (the shell back in front), `clear` (the program's
    /// clear): a question ended that way.
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// How many came one after the other, alike.
    pub n: u64,
}

/// What a terminal's status says of what was lost: how many in all, and the last few.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct LostTold {
    pub n: u64,
    pub last: Vec<PsLost>,
}

/// What one `Tracker::feed` saw.
pub struct Fed {
    pub probes: usize,
    pub changed: bool,
    /// `Tracker::shell_last` is not what it was.
    pub turned: bool,
}

#[derive(Default)]
pub struct Tracker {
    scanner: Scanner,
    records: Records,
    ps: Option<Ps>,
    seq: u64,
    stopped: u64,
    shell_last: bool,
    /// The width `ps.ask` was read at.
    ask_cols: u16,
    /// What was read last that is no scope, since `ps.ask` was none, and at which width.
    read: Option<(super::ask::Ask, u16)>,
    /// The Unix second of the program's last report.
    reported: u64,
    /// The last [`LOST_KEPT`] of what was lost, and how many in all.
    lost: Vec<PsLost>,
    lost_n: u64,
    /// How many entries of `lost` were begun in all (one like the one before only counts there).
    pushed: u64,
}

fn cut(msg: String, chars: usize) -> String {
    match msg.char_indices().nth(chars) {
        Some((i, _)) => format!("{}…", &msg[..i]),
        None => msg,
    }
}

impl Tracker {
    pub fn feed(&mut self, bytes: &[u8], now: u64) -> Fed {
        let mut events = Vec::new();
        self.scanner.feed(bytes, |e| events.push(e));
        if events.is_empty() {
            return Fed { probes: 0, changed: false, turned: false };
        }
        let mut probes = 0;
        let mut stopped_changed = false;
        // A question began in this chunk; it may look just like the one before.
        let mut asked = false;
        let shell_was_last = self.shell_last;
        let mut prev = self.records.deciding().map(|r| r.state);
        for e in events {
            match e {
                Event::Probe => probes += 1,
                Event::Report(body) => match parse_why(&body) {
                    Ok((m, dropped)) => {
                        let said = match &m {
                            Message::Set(r) => r.state.as_str(),
                            Message::Clear { .. } => "clear",
                        };
                        for why in dropped {
                            self.note_lost(now, why, Some(said));
                        }
                        let clear = matches!(m, Message::Clear { .. });
                        // The program spoke last: what its status line told is over.
                        self.records.records.remove(SIDE);
                        self.records.apply(m);
                        self.reported = now;
                        if clear && prev == Some(State::Blocked) && self.asks() != Some(true) {
                            self.note_lost(now, "clear", Some("blocked"));
                        }
                        self.shell_last = false;
                    }
                    Err((why, said)) => self.note_lost(now, why, said),
                },
                Event::Overlong => self.note_lost(now, "too_long", None),
                Event::Prompt { own: true } => {
                    self.records.drop_transient();
                    if prev == Some(State::Blocked) && self.asks() != Some(true) {
                        self.note_lost(now, "prompt", Some("blocked"));
                    }
                    self.shell_last = true;
                }
                Event::Prompt { own: false } => {
                    self.records.drop_unasked();
                }
                Event::Shell(super::shell::Report::Run(_)) => self.shell_last = true,
                // Gemini CLI's window title (OSC 0 or 2), as its report. Its empty one clears only its own.
                Event::Title { slot: 0 | 2, text } => {
                    let own = self.records.deciding().is_some_and(|r| r.app.as_deref() == Some(GEMINI));
                    if let Some(m) = gemini_title(&text).filter(|m| own || matches!(m, Message::Set(_))) {
                        self.records.apply(m);
                        self.shell_last = false;
                    }
                }
                Event::Title { .. } | Event::Shell(_) | Event::Cwd(_) => {}
            }
            let cur = self.records.deciding().map(|r| r.state);
            stopped_changed |= self.note_stop(prev, cur, now);
            asked |= cur == Some(State::Blocked) && prev != cur;
            prev = cur;
        }
        let changed = self.snapshot(now, stopped_changed, asked);
        Fed { probes, changed, turned: self.shell_last != shell_was_last }
    }

    /// Whether any record is of a program that must still be there: idle, working or blocked.
    pub fn has_transient(&self) -> bool {
        self.records.has_transient()
    }

    /// The program is gone and the shell is back, seen without a prompt mark: drops what a mark would, but does not
    /// count as the hook's word. Whether the snapshot changed.
    pub fn shell_is_back(&mut self, now: u64) -> bool {
        let prev = self.records.deciding().map(|r| r.state);
        self.records.drop_transient();
        if prev == Some(State::Blocked) && self.asks() != Some(true) {
            self.note_lost(now, "shell_back", Some("blocked"));
        }
        let cur = self.records.deciding().map(|r| r.state);
        let stopped_changed = self.note_stop(prev, cur, now);
        self.snapshot(now, stopped_changed, false)
    }

    /// Notes when the deciding state went from `prev` to `cur` by the program stopping; whether it did.
    fn note_stop(&mut self, prev: Option<State>, cur: Option<State>, now: u64) -> bool {
        let stopped = matches!(prev, Some(State::Working | State::Blocked))
            && matches!(cur, Some(State::Done | State::Error | State::Idle));
        if stopped {
            self.stopped = now;
        }
        stopped
    }

    /// Makes `ps` anew from the records; whether it changed. `stopped_changed`: `stopped` was just set. `asked`: a
    /// question began.
    fn snapshot(&mut self, now: u64, stopped_changed: bool, asked: bool) -> bool {
        let (children, children_more) = self.records.listed();
        let next = self.records.deciding().map(|r| Ps {
            state: r.state.as_str().to_string(),
            kind: r.kind,
            app: r.app,
            msg: r.msg.map(|m| cut(m, MSG_CHARS)),
            progress: r.progress,
            since: now,
            stopped: self.stopped,
            seq: self.seq,
            asked: None,
            ask: None,
            children,
            children_more,
        });
        let mut changed = false;
        let next = match (next, self.ps.take()) {
            (None, old) => {
                if old.is_some() {
                    self.seq += 1;
                    changed = true;
                }
                None
            }
            (Some(mut n), None) => {
                if n.dsh_asks() {
                    n.kind = Some(PERMISSION.into());
                }
                self.seq += 1;
                n.seq = self.seq;
                changed = true;
                Some(n)
            }
            (Some(mut n), Some(old)) => {
                let new_question = asked && n.state == State::Blocked.as_str();
                if n.dsh_asks() {
                    // Still the question its screen showed: one.
                    let read = !new_question && old.app == n.app && old.state == n.state && old.kind.as_deref() == Some(QUESTION);
                    n.kind = Some(if read { QUESTION } else { PERMISSION }.into());
                }
                if n.state == old.state && !new_question {
                    n.since = old.since;
                }
                let same = n.state == old.state
                    && n.kind == old.kind
                    && n.app == old.app
                    && n.msg == old.msg
                    && n.progress == old.progress;
                if !same || stopped_changed || new_question {
                    self.seq += 1;
                    changed = true;
                } else {
                    // `seq` says that the program's own state moved, which a child's change alone does not. The GUI takes
                    // it for the question asked. A reply, and the Host component's patrol, take what was typed before it
                    // moved for gone, and would type onto half a line. `rapp term wait --after` waits for it.
                    changed = n.children != old.children || n.children_more != old.children_more;
                }
                if same && !new_question {
                    n.ask = old.ask;
                    n.asked = old.asked;
                }
                n.seq = self.seq;
                Some(n)
            }
        };
        self.ps = next;
        changed
    }

    /// What the program has on its screen while it waits; whether the snapshot changed.
    ///
    /// The first box after a report is the one it was about. Another box is another question, with a `seq` of its own:
    /// OpenCode shows the next of several without a report. A box the window's new width wrapped or cut is the same.
    /// Two requests alike, one after the other, are one here: OpenCode does not even draw the box again.
    ///
    /// A scope is another `seq` and the same question (`asked`), and so is its command when it is back. The scope is
    /// whole only when that command was: who confirms it runs the command, too.
    pub fn saw(&mut self, mut ask: super::ask::Ask, cols: u16) -> bool {
        let Some(ps) = self.ps.as_mut().filter(|p| p.reads_screen()) else { return false };
        let was = std::mem::replace(&mut self.ask_cols, cols);
        if ps.ask.is_none() {
            self.read = None;
        }
        let scope = ps.ask.as_ref().filter(|a| a.is_scope());
        let goes_on = if ask.is_scope() {
            let other = scope.is_some_and(|s| was == cols && s.text != ask.text);
            // One that cannot be about the command is of the next request, which was not seen.
            if other || self.read.as_ref().is_some_and(|(a, _)| a.whole && !a.covered_by(&ask)) {
                self.read = None;
                ask.whole = false;
                scope.is_some_and(|s| s.text == ask.text)
            } else {
                let of = self.read.as_ref().map(|(a, _)| a);
                ask.whole &= of.is_some_and(|a| a.whole);
                ask.of = of.map(|a| a.text.clone());
                true
            }
        } else {
            match (scope, &self.read) {
                (Some(_), Some((a, at))) => a.may_be(*at, &ask, cols),
                (Some(s), None) => ask.covered_by(s),
                (None, _) => false,
            }
        };
        match &ps.ask {
            Some(old) if *old == ask => return false,
            Some(old) if old.may_be(was, &ask, cols) => {
                if old.whole && !ask.whole && !ask.is_scope() {
                    self.ask_cols = was;
                    return false;
                }
            }
            Some(_) => {
                ps.asked = goes_on.then(|| ps.asked.unwrap_or(ps.seq));
                self.seq += 1;
                ps.seq = self.seq;
            }
            None => {}
        }
        if !ask.is_scope() {
            self.read = Some((ask.clone(), cols));
        }
        if ps.app.as_deref() == Some(DSH) {
            ps.kind = Some(if ask.kind == QUESTION { QUESTION } else { PERMISSION }.into());
        }
        ps.ask = Some(ask);
        true
    }

    /// The box on the screen is one that cannot be read; whether the snapshot changed.
    ///
    /// Only a scope is taken away: it was about that box, and the focus has left "Always allow".
    pub fn unread(&mut self) -> bool {
        let Some(ps) = self.ps.as_mut().filter(|p| p.ask.as_ref().is_some_and(|a| a.is_scope())) else { return false };
        ps.asked = ps.asked.or(Some(ps.seq));
        self.seq += 1;
        ps.seq = self.seq;
        ps.ask = None;
        true
    }

    /// Whether the shell's hook spoke last (a run, or its own mark of a new line), not the program with a report.
    pub fn shell_last(&self) -> bool {
        self.shell_last
    }

    pub fn ps(&self) -> Option<&Ps> {
        self.ps.as_ref()
    }

    /// The program's status line says an approval waits, as of the Unix second `at` (none: it does not), at `now`: agy's
    /// `tool_confirmation_pending`, a subagent's approval too, which its OSC 7501 status may tell as `working`. A question
    /// then, with no message, unless a report came in that second or later: the program spoke last, and decides. Whether the
    /// snapshot changed.
    pub fn statusline_asks(&mut self, at: Option<u64>, now: u64) -> bool {
        let want = at.is_some_and(|a| a > self.reported);
        if want == self.records.records.contains_key(SIDE) {
            return false;
        }
        let prev = self.records.deciding().map(|r| r.state);
        if want {
            let r = Record { id: Some(SIDE.into()), state: State::Blocked, kind: Some(PERMISSION.into()), app: None, title: None, msg: None, progress: None };
            self.records.apply(Message::Set(r));
        } else {
            self.records.records.remove(SIDE);
        }
        let cur = self.records.deciding().map(|r| r.state);
        let stopped_changed = self.note_stop(prev, cur, now);
        self.snapshot(now, stopped_changed, cur == Some(State::Blocked) && prev != cur)
    }

    /// Whether the deciding record is a question; none when there is none.
    fn asks(&self) -> Option<bool> {
        self.records.deciding().map(|r| r.state == State::Blocked)
    }

    /// Notes one lost: with the one before when it is alike.
    fn note_lost(&mut self, at: u64, why: &str, state: Option<&str>) {
        self.lost_n += 1;
        if let Some(last) = self.lost.last_mut().filter(|l| l.why == why && l.state.as_deref() == state) {
            last.at = at;
            last.n += 1;
            return;
        }
        if self.lost.len() >= LOST_KEPT {
            self.lost.remove(0);
        }
        self.pushed += 1;
        self.lost.push(PsLost { at, why: why.into(), state: state.map(Into::into), n: 1 });
    }

    /// The last of what was lost, oldest first.
    pub fn lost(&self) -> &[PsLost] {
        &self.lost
    }

    /// How many were lost since the terminal began.
    pub fn lost_n(&self) -> u64 {
        self.lost_n
    }

    /// How many entries of [`Tracker::lost`] were begun so far: [`Tracker::lost_after`] takes it.
    pub fn pushed(&self) -> u64 {
        self.pushed
    }

    /// The entries begun since [`Tracker::pushed`] said `before`, as far as they are kept.
    pub fn lost_after(&self, before: u64) -> &[PsLost] {
        let new = usize::try_from(self.pushed.saturating_sub(before)).unwrap_or(usize::MAX).min(self.lost.len());
        &self.lost[self.lost.len() - new..]
    }

    /// What [`Status::ps_lost`](super::local::Status::ps_lost) says; none while nothing was lost.
    pub fn lost_told(&self) -> Option<LostTold> {
        (self.lost_n > 0).then(|| LostTold { n: self.lost_n, last: self.lost.clone() })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn report_split_across_chunks() {
        use super::super::shell::Report;
        let mut sc = Scanner::default();
        let mut got = Vec::new();
        sc.feed(b"\x1b]7502;run;Y2xh", |e| got.push(e));
        sc.feed(b"dWRl\x07", |e| got.push(e));
        assert_eq!(got, [Event::Shell(Report::Run("claude".into()))]);
    }

    #[test]
    fn overlong_report_is_skipped() {
        let mut sc = Scanner::default();
        let mut got = Vec::new();
        let mut big = b"\x1b]7502;run;".to_vec();
        big.extend(std::iter::repeat_n(b'A', MAX_SEQUENCE + 10));
        big.push(0x07);
        sc.feed(&big, |e| got.push(e));
        assert!(got.is_empty());
        sc.feed(b"\x1b]133;A\x07", |e| got.push(e));
        assert_eq!(got, [Event::Prompt { own: false }]);
    }

    use super::*;

    fn b64(s: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(s)
    }
    fn rep(body: &str) -> Vec<u8> {
        format!("\x1b]7501;{body}\x07").into_bytes()
    }

    fn cmd(text: &str) -> crate::pty::ask::Ask {
        crate::pty::ask::Ask { kind: "command".into(), text: text.into(), options: vec![], whole: true, buttons: vec![], of: None }
    }

    /// agy 1.6.6's report: `app=antigravity`, the conversation's title on every state (its changelog, 1.6.1), what it waits
    /// for in `msg` as `Approve <Tool>: …` (the messages `gate/prompt.rs` was measured with).
    fn agy(state: &str, title: &str, msg: Option<&str>) -> Vec<u8> {
        let mut body = format!("state={state}:app=antigravity:title={}", b64(title));
        if state == "blocked" {
            body.push_str(":kind=permission");
        }
        if let Some(m) = msg {
            body.push_str(&format!(":msg={}", b64(m)));
        }
        rep(&body)
    }

    fn state_kind_msg(t: &Tracker) -> Option<(String, Option<String>, Option<String>)> {
        t.ps().map(|p| (p.state.clone(), p.kind.clone(), p.msg.clone()))
    }

    fn blocked(msg: Option<&str>) -> Option<(String, Option<String>, Option<String>)> {
        Some(("blocked".into(), Some("permission".into()), msg.map(Into::into)))
    }

    #[test]
    fn agy_asks_about_a_command_of_two_lines() {
        let mut t = Tracker::default();
        t.feed(&agy("working", "修一下构建", None), 10);
        t.feed(&agy("blocked", "修一下构建", Some("Approve Bash: printf 'x\\ny\\n' > b.txt\ncat b.txt")), 11);
        // Its words cannot be shown as they are, nor answered from afar: it waits all the same.
        assert_eq!(state_kind_msg(&t), blocked(None));
        assert_eq!(t.lost().iter().map(|l| (l.why.as_str(), l.state.as_deref())).collect::<Vec<_>>(), [("msg", Some("blocked"))]);
    }

    #[test]
    fn agy_asks_about_a_long_command() {
        // Past what a message may be, the report itself still fits.
        let mut t = Tracker::default();
        t.feed(&agy("working", "写数据", None), 10);
        t.feed(&agy("blocked", "写数据", Some(&format!("Approve Bash: echo {}", "a".repeat(2100)))), 11);
        assert_eq!(state_kind_msg(&t), blocked(None));
        // Longer than a sequence used to be.
        let mut t = Tracker::default();
        t.feed(&agy("working", "写数据", None), 10);
        t.feed(&agy("blocked", "写数据", Some(&format!("Approve Bash: echo {}", "a".repeat(4000)))), 11);
        assert_eq!(state_kind_msg(&t), blocked(None));
        // One no terminal would keep: dropped, and said why.
        let mut t = Tracker::default();
        t.feed(&agy("working", "写数据", None), 10);
        t.feed(&agy("blocked", "写数据", Some(&format!("Approve Bash: echo {}", "a".repeat(20_000)))), 11);
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("working"));
        assert_eq!(t.lost().last().map(|l| l.why.as_str()), Some("too_long"));
    }

    #[test]
    fn agy_asks_in_a_conversation_with_a_long_title() {
        let title = "把首页的中英文切换和移动端适配一起改掉".repeat(4);
        assert!(title.len() > MAX_TITLE_DECODED);
        let mut t = Tracker::default();
        t.feed(&agy("working", &title, None), 10);
        t.feed(&agy("blocked", &title, Some("Approve Bash: ls -la")), 11);
        assert_eq!(state_kind_msg(&t), blocked(Some("Approve Bash: ls -la")));
        assert_eq!(t.lost().last().map(|l| l.why.as_str()), Some("title"));
    }

    #[test]
    fn a_prompt_mark_of_someone_else_leaves_a_question_alone() {
        // Another shell integration, or a program's own output, marks a prompt while agy waits.
        let mut t = Tracker::default();
        t.feed(&agy("blocked", "x", Some("Approve Bash: ls")), 10);
        t.feed(b"\x1b]133;A\x07", 11);
        assert_eq!(state_kind_msg(&t), blocked(Some("Approve Bash: ls")));
        // What was only idle or working goes as before.
        let mut w = Tracker::default();
        w.feed(&agy("working", "x", None), 10);
        w.feed(b"\x1b]133;A\x07", 11);
        assert_eq!(w.ps(), None);
        // rApp's own hook marks a new line only once the program is gone: that ends the question, and says so.
        t.feed(b"\x1b]133;A;rapp=1\x07", 12);
        assert_eq!(t.ps(), None);
        assert_eq!(t.lost().last().map(|l| (l.why.as_str(), l.state.as_deref())), Some(("prompt", Some("blocked"))));
    }

    #[test]
    fn a_dropped_report_says_why_and_nothing_of_what_it_said() {
        let mut t = Tracker::default();
        t.feed(&rep(&format!("state=asking:app=antigravity:msg={}", b64("secret words"))), 10);
        t.feed(&rep(&format!("state=blocked:id={}", "a".repeat(40))), 11);
        t.feed(&rep(&format!("state=working:app={}", "a".repeat(40))), 12);
        let lost: Vec<_> = t.lost().iter().map(|l| (l.at, l.why.as_str(), l.state.as_deref())).collect();
        assert_eq!(lost, [(10, "state", None), (11, "id", Some("blocked")), (12, "app", Some("working"))]);
        assert!(!format!("{:?}", t.lost()).contains("secret"));
        // The same again and again is one, counted.
        for i in 0..20 {
            t.feed(&rep("state=nope"), 100 + i);
        }
        assert_eq!((t.lost().len(), t.lost_n()), (4, 23));
        assert_eq!((t.lost()[3].at, t.lost()[3].n), (119, 20));
        // The newest few.
        for i in 0..10 {
            t.feed(&rep("state=nope"), 200 + 2 * i);
            t.feed(&rep(&format!("state=blocked:id={}", "a".repeat(40))), 201 + 2 * i);
        }
        assert_eq!((t.lost().len(), t.lost_n()), (LOST_KEPT, 43));
        assert_eq!(t.lost().last().map(|l| (l.at, l.why.as_str())), Some((219, "id")));
    }

    #[test]
    fn agy_waits_for_a_subagent_s_approval_its_status_line_tells() {
        let mut t = Tracker::default();
        t.feed(&agy("working", "x", None), 100);
        // Its status line says an approval waits, after its last report: a question, of its own number.
        let seq = t.ps().unwrap().seq;
        assert!(t.statusline_asks(Some(103), 104));
        let p = t.ps().unwrap().clone();
        // Of no app: nothing answers it from afar, as what it asks and where on the screen are not known.
        assert_eq!((p.state.as_str(), p.kind.as_deref(), p.app.as_deref(), p.msg.as_deref()), ("blocked", Some("permission"), None, None));
        assert!(p.seq > seq);
        assert!(p.children.is_empty(), "not a child of the program's own");
        assert!(!t.statusline_asks(Some(103), 105), "the same again is no news");
        // A report after it decides; so does one in the same second.
        t.feed(&agy("working", "x", None), 106);
        assert!(!t.statusline_asks(Some(103), 106));
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("working"));
        assert!(!t.statusline_asks(Some(106), 107));
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("working"));
        // Asked again later, and then not any more.
        assert!(t.statusline_asks(Some(108), 108));
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("blocked"));
        assert!(t.statusline_asks(None, 109));
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("working"));
        // The program's own question stays the program's.
        t.feed(&agy("blocked", "x", Some("Approve Bash: ls")), 110);
        let own = t.ps().unwrap().clone();
        t.statusline_asks(Some(111), 111);
        assert_eq!((t.ps().unwrap().msg.as_deref(), t.ps().unwrap().seq), (Some("Approve Bash: ls"), own.seq));
        // rApp's own mark of a new line: the program is gone.
        t.feed(b"\x1b]133;A;rapp=1\x07", 112);
        assert_eq!(t.ps(), None);
    }

    #[test]
    fn what_was_lost_since_is_what_was_begun_since() {
        let mut t = Tracker::default();
        let before = t.pushed();
        t.feed(&rep("state=nope"), 1);
        t.feed(&rep("state=nope"), 2);
        assert_eq!(t.lost_after(before).iter().map(|l| (l.at, l.n)).collect::<Vec<_>>(), [(2, 2)]);
        let before = t.pushed();
        t.feed(&rep("state=nope"), 3);
        assert!(t.lost_after(before).is_empty(), "the same again is not news");
        for i in 0..12 {
            t.feed(&rep("x=1"), 10 + i);
            t.feed(&rep("state=nope"), 10 + i);
        }
        assert_eq!(t.lost_after(before).len(), LOST_KEPT);
        assert_eq!(t.lost_told().map(|l| (l.n, l.last.len())), Some((t.lost_n(), LOST_KEPT)));
        assert_eq!(Tracker::default().lost_told(), None);
    }

    #[test]
    fn a_question_the_shell_coming_back_ends_says_so() {
        let mut t = Tracker::default();
        t.feed(&agy("blocked", "x", Some("Approve Bash: ls")), 10);
        t.shell_is_back(12);
        assert_eq!(t.lost().last().map(|l| (l.why.as_str(), l.state.as_deref())), Some(("shell_back", Some("blocked"))));
        // A working one going that way is no news.
        let mut w = Tracker::default();
        w.feed(&agy("working", "x", None), 10);
        w.shell_is_back(12);
        assert!(w.lost().is_empty());
    }

    const OC_ASKS: &str = "state=blocked:kind=permission:app=opencode";

    const DSH_ASKS: &str = "state=blocked:app=dsh:kind=question:msg=V2FpdGluZyBmb3IgeW91ciBpbnB1dOKApg==";

    fn q(text: &str) -> crate::pty::ask::Ask {
        crate::pty::ask::Ask { kind: "question".into(), options: vec!["Red".into(), "Blue".into()], ..cmd(text) }
    }

    #[test]
    fn a_dsh_question_is_a_permission_until_its_screen_shows_a_question() {
        let kind = |t: &Tracker| t.ps().and_then(|p| p.kind.clone());
        let mut t = Tracker::default();
        t.feed(&rep(DSH_ASKS), 10);
        assert_eq!(kind(&t).as_deref(), Some("permission"));
        // A request to run something stays one.
        assert!(t.saw(cmd("echo approval-probe"), 120));
        assert_eq!(kind(&t).as_deref(), Some("permission"));
        // The next box: a permission again until it is read, then a question, with the seq it was asked at.
        t.feed(&rep("state=working:app=dsh"), 11);
        t.feed(&rep(DSH_ASKS), 12);
        let seq = t.ps().unwrap().seq;
        assert_eq!((kind(&t).as_deref(), t.ps().unwrap().ask.clone()), (Some("permission"), None));
        assert!(t.saw(q("Which color do you want?"), 120));
        assert_eq!((kind(&t).as_deref(), t.ps().unwrap().seq), (Some("question"), seq));
        // Something else the program reports keeps what was read.
        t.feed(&rep("state=working:id=sub:app=dsh"), 13);
        assert_eq!((kind(&t).as_deref(), t.ps().unwrap().ask.clone()), (Some("question"), Some(q("Which color do you want?"))));
        // Another box in its place, with no report: a new seq, and no question.
        assert!(t.saw(crate::pty::ask::Ask { kind: "plan".into(), ..cmd("Ship it?") }, 120));
        assert_eq!(kind(&t).as_deref(), Some("permission"));
        assert!(t.ps().unwrap().seq > seq);
        // Its next report of a box begins as a permission again.
        assert!(t.saw(q("Which color do you want?"), 120));
        t.feed(&rep("state=working:app=dsh"), 14);
        t.feed(&rep(DSH_ASKS), 15);
        assert_eq!(kind(&t).as_deref(), Some("permission"));
        // Others say what they ask themselves.
        let mut o = Tracker::default();
        o.feed(&rep("state=blocked:app=claude-code:kind=question"), 1);
        assert_eq!(kind(&o).as_deref(), Some("question"));
    }

    #[test]
    fn what_the_screen_asks_joins_the_question_and_another_is_a_new_one() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        let seq = t.ps().unwrap().seq;
        assert!(t.saw(cmd("git commit -m 'a b'"), 80));
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().ask.clone()), (seq, Some(cmd("git commit -m 'a b'"))));
        // Seen again: nothing new. Wrapped for another width: the same question, as it is now.
        assert!(!t.saw(cmd("git commit -m 'a b'"), 80));
        assert!(t.saw(cmd("git commit -m\n'a b'"), 40));
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().ask.clone()), (seq, Some(cmd("git commit -m\n'a b'"))));
        // The next box comes without a report.
        assert!(t.saw(cmd("rm -rf x"), 40));
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().ask.clone()), (seq + 1, Some(cmd("rm -rf x"))));
        // The same report again keeps it.
        assert!(!t.feed(&rep(OC_ASKS), 11).changed);
        assert_eq!(t.ps().unwrap().ask, Some(cmd("rm -rf x")));
        t.feed(&rep("state=working:app=opencode"), 12);
        assert_eq!(t.ps().unwrap().ask, None);
        t.feed(&rep(OC_ASKS), 13);
        assert_eq!(t.ps().unwrap().ask, None);
    }

    #[test]
    fn a_question_seen_whole_later_becomes_whole() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        let seq = t.ps().unwrap().seq;
        t.saw(crate::pty::ask::Ask { whole: false, ..cmd("ls") }, 80);
        assert!(t.saw(cmd("ls"), 80));
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().ask.as_ref().unwrap().whole), (seq, true));
    }

    #[test]
    fn a_narrower_window_that_cuts_the_command_asks_nothing_new() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        let seq = t.ps().unwrap().seq;
        t.saw(cmd("one two three four"), 80);
        for _ in 0..2 {
            assert!(!t.saw(crate::pty::ask::Ask { whole: false, ..cmd("one\ntwo\nthr") }, 40));
        }
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().ask.clone()), (seq, Some(cmd("one two three four"))));
        // A whole command that begins the same is another.
        assert!(t.saw(cmd("one two"), 40));
        assert_eq!(t.ps().unwrap().seq, seq + 1);
        // So is one that differs in a space, at the same width.
        assert!(t.saw(cmd("onetwo"), 40));
        assert_eq!(t.ps().unwrap().seq, seq + 2);
    }

    fn scope(text: &str) -> crate::pty::ask::Ask {
        crate::pty::ask::Ask { kind: "scope".into(), ..cmd(text) }
    }

    /// `seq`, `asked`, whether what is shown is whole, and the command a scope is about.
    fn looks(t: &Tracker) -> (u64, Option<u64>, bool, Option<&str>) {
        let p = t.ps().unwrap();
        let a = p.ask.as_ref().unwrap();
        (p.seq, p.asked, a.whole, a.of.as_deref())
    }

    #[test]
    fn looking_at_always_allow_and_back_is_one_question() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        let q = t.ps().unwrap().seq;
        t.saw(cmd("touch a && git push -f"), 80);
        assert_eq!(looks(&t), (q, None, true, None));
        assert!(t.saw(scope("touch *\ngit push *"), 80));
        assert_eq!(looks(&t), (q + 1, Some(q), true, Some("touch a && git push -f")));
        assert!(!t.saw(scope("touch *\ngit push *"), 80));
        // Squeezed by a narrower window, and the command wrapped inside a word there.
        t.saw(crate::pty::ask::Ask { whole: false, ..scope("git push *") }, 40);
        assert_eq!(t.ps().unwrap().asked, Some(q));
        assert!(t.saw(cmd("touch a && git pu\nsh -f"), 40));
        assert_eq!((t.ps().unwrap().asked, t.ps().unwrap().ask.as_ref().unwrap().kind.as_str()), (Some(q), "command"));
        // Another one, and its own scope.
        let seq = t.ps().unwrap().seq;
        assert!(t.saw(cmd("rm x"), 40));
        assert_eq!(looks(&t), (seq + 1, None, true, None));
        assert!(t.saw(scope("rm *"), 40));
        assert_eq!(looks(&t), (seq + 2, Some(seq + 1), true, Some("rm x")));
        // The program asks again: whatever it asks is new.
        t.feed(&rep("state=working:app=opencode"), 12);
        t.feed(&rep(OC_ASKS), 13);
        assert_eq!((t.ps().unwrap().asked, t.ps().unwrap().ask.clone()), (None, None));
        t.saw(scope("rm *"), 40);
        assert_eq!((t.ps().unwrap().asked, looks(&t).2, looks(&t).3), (None, false, None));
    }

    #[test]
    fn a_scope_is_whole_only_after_its_command_was() {
        let begin = |first: Option<crate::pty::ask::Ask>| {
            let mut t = Tracker::default();
            t.feed(&rep(OC_ASKS), 10);
            first.map(|a| t.saw(a, 80));
            t
        };
        let mut unread = begin(None);
        unread.saw(scope("touch *"), 80);
        assert_eq!((looks(&unread).2, looks(&unread).3), (false, None));
        // Then its command is there: still the one question.
        let q = unread.ps().unwrap().seq;
        unread.saw(cmd("touch a"), 80);
        assert_eq!(looks(&unread), (q + 1, Some(q), true, None));

        let mut cut = begin(Some(crate::pty::ask::Ask { whole: false, ..cmd("cat > a <<E\n1") }));
        cut.saw(scope("cat *"), 80);
        assert_eq!((looks(&cut).2, looks(&cut).3), (false, Some("cat > a <<E\n1")));
        assert!(looks(&cut).1.is_some());

        // The scope of a request that took the place of this one unseen.
        for other in ["rm *", "*", "touch *\nrm *"] {
            let mut t = begin(Some(cmd("touch firmware")));
            t.saw(scope(other), 80);
            assert_eq!((looks(&t).1, looks(&t).2, looks(&t).3), (None, false, None), "{other}");
        }
        // One scope after the other, at one width: the second is of a request that was never shown.
        let mut t = begin(Some(cmd("touch a; mkdir b")));
        t.saw(scope("touch *\nmkdir *"), 80);
        t.saw(scope("mkdir *"), 80);
        assert_eq!((looks(&t).1, looks(&t).2, looks(&t).3), (None, false, None));
    }

    #[test]
    fn a_box_that_cannot_be_read_takes_the_scope_away() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        let q = t.ps().unwrap().seq;
        assert!(!t.unread(), "nothing was read");
        t.saw(scope("touch *"), 80);
        assert!(t.unread());
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().asked, t.ps().unwrap().ask.clone()), (q + 1, Some(q), None));
        t.saw(cmd("ls"), 80);
        assert!(!t.unread(), "only a scope");
    }

    #[test]
    fn the_screen_says_nothing_about_other_programs_or_states() {
        for r in ["state=blocked:kind=permission:app=claude-code", "state=working:app=opencode"] {
            let mut t = Tracker::default();
            t.feed(&rep(r), 10);
            assert!(!t.saw(cmd("ls"), 80), "{r}");
            assert_eq!(t.ps().unwrap().ask, None, "{r}");
        }
        assert!(!Tracker::default().saw(cmd("ls"), 80));
    }

    #[test]
    fn tracker_chunk_without_events_changes_nothing() {
        let mut t = Tracker::default();
        t.feed(&rep("state=working"), 10);
        let f = t.feed(b"plain output", 99);
        assert_eq!((f.probes, f.changed), (0, false));
        assert_eq!(t.ps().map(|p| (p.since, p.seq)), Some((10, 1)));
    }
    #[test]
    fn tracker_snapshot_since_stopped_seq() {
        let mut t = Tracker::default();
        assert!(!t.feed(b"plain text", 100).changed);
        assert!(t.ps().is_none());
        let f = t.feed(&rep("state=working:app=codex"), 100);
        assert!(f.changed);
        assert_eq!(t.ps().map(|p| (p.state.as_str(), p.since, p.stopped, p.seq)), Some(("working", 100, 0, 1)));
        assert!(!t.feed(&rep("state=working:app=codex"), 105).changed);
        t.feed(&rep("state=blocked:kind=permission:app=codex"), 110);
        assert_eq!(t.ps().map(|p| (p.kind.as_deref(), p.since, p.seq)), Some((Some("permission"), 110, 2)));
        t.feed(&rep("state=done:app=codex"), 120);
        assert_eq!(t.ps().map(|p| (p.since, p.stopped, p.seq)), Some((120, 120, 3)));
    }
    #[test]
    fn tracker_one_chunk_working_then_done_still_stops() {
        let mut t = Tracker::default();
        let mut b = rep("state=working");
        b.extend(rep("state=done"));
        t.feed(&b, 50);
        assert_eq!(t.ps().map(|p| (p.state.as_str(), p.stopped, p.seq)), Some(("done", 50, 1)));
    }
    /// As in two reads, where the new question has a number and a time of its own.
    #[test]
    fn tracker_one_chunk_with_the_next_question_is_a_change() {
        let mut t = Tracker::default();
        let ask = rep("state=blocked:kind=permission");
        t.feed(&ask, 10);
        assert!(!t.feed(&ask, 20).changed, "the same question");
        assert!(t.feed(&[rep("state=working"), ask.clone()].concat(), 30).changed);
        assert_eq!(t.ps().map(|p| (p.state.as_str(), p.since, p.seq)), Some(("blocked", 30, 2)));
        // Answered twice over in one read: still one step, as only the last can be seen.
        assert!(t.feed(&[rep("state=working"), ask.clone(), rep("state=working"), ask].concat(), 40).changed);
        assert_eq!(t.ps().map(|p| (p.since, p.seq)), Some((40, 3)));
    }
    #[test]
    fn tracker_idle_at_start_is_not_a_stop() {
        let mut t = Tracker::default();
        t.feed(&rep("state=idle"), 10);
        assert_eq!(t.ps().unwrap().stopped, 0);
    }
    #[test]
    fn tracker_counts_probes_and_clear_empties() {
        let mut t = Tracker::default();
        assert_eq!(t.feed(b"\x1b]7501;?\x07\x1b]7501;?\x1b\\", 1).probes, 2);
        t.feed(&rep("state=working"), 2);
        t.feed(&rep("state=clear"), 3);
        assert!(t.ps().is_none());
        t.feed(&rep("state=working"), 4);
        assert_eq!(t.ps().unwrap().seq, 3);
    }
    #[test]
    fn tracker_prompt_drops_blocked() {
        let mut t = Tracker::default();
        t.feed(&rep("state=blocked:kind=question"), 1);
        // Only rApp's own mark of a new line: another may come while the program still asks.
        t.feed(b"\x1b]133;A\x07", 2);
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("blocked"));
        t.feed(b"\x1b]133;A;rapp=1\x07", 3);
        assert!(t.ps().is_none());
    }
    #[test]
    fn msg_of_exactly_200_chars_is_not_cut() {
        for (n, cut) in [(200, false), (201, true)] {
            let mut t = Tracker::default();
            t.feed(&rep(&format!("state=done:msg={}", b64(&"问".repeat(n)))), 1);
            let m = t.ps().unwrap().msg.clone().unwrap();
            assert_eq!((m.chars().count(), m.ends_with('…')), (if cut { 201 } else { 200 }, cut));
        }
    }
    #[test]
    fn stopping_with_nothing_to_show_is_not_a_change() {
        let mut t = Tracker::default();
        // Working, done and clear inside one chunk: the snapshot was None and is None.
        let mut b = rep("state=working");
        b.extend(rep("state=done"));
        b.extend(rep("state=clear"));
        assert!(!t.feed(&b, 5).changed);
        assert!(t.ps().is_none());
    }
    #[test]
    fn msg_is_cut_to_200_chars() {
        let mut t = Tracker::default();
        let long = "问".repeat(150) + &"😀".repeat(150);
        t.feed(&rep(&format!("state=done:msg={}", b64(&long))), 1);
        let m = t.ps().unwrap().msg.clone().unwrap();
        assert_eq!(m.chars().count(), 201);
        assert!(m.ends_with('…') && m.starts_with(&"问".repeat(150)));
    }

    fn events(chunks: &[&[u8]]) -> Vec<String> {
        let mut s = Scanner::default();
        let mut out = Vec::new();
        for c in chunks {
            s.feed(c, |e| {
                out.push(match e {
                    Event::Probe => "probe".to_string(),
                    Event::Prompt { own } => if own { "own prompt" } else { "prompt" }.to_string(),
                    Event::Report(b) => format!("report:{b}"),
                    Event::Title { slot, text } => format!("title{slot}:{text}"),
                    Event::Shell(_) => "shell".to_string(),
                    Event::Cwd(d) => format!("cwd:{d}"),
                    Event::Overlong => "overlong".to_string(),
                })
            });
        }
        out
    }

    #[test]
    fn probe_with_bel_or_st() {
        assert_eq!(events(&[b"\x1b]7501;?\x07"]), ["probe"]);
        assert_eq!(events(&[b"\x1b]7501;?\x1b\\"]), ["probe"]);
    }

    #[test]
    fn report_body_and_prompt() {
        assert_eq!(
            events(&[b"a\x1b]7501;state=working\x07b\x1b]133;A\x07"]),
            ["report:state=working", "prompt"]
        );
        assert_eq!(events(&[b"\x1b]133;A;k=v\x1b\\"]), ["prompt"]);
    }

    #[test]
    fn only_the_hooks_own_mark_is_own() {
        assert_eq!(events(&[b"\x1b]133;A;rapp=1\x07"]), ["own prompt"]);
        assert_eq!(events(&[b"\x1b]133;A;ra", b"pp=1\x1b", b"\\"]), ["own prompt"]);
        for other in ["", ";", ";rapp", ";rapp=", ";rapp=12", ";rapp=1;k=v", ";k=v;rapp=1", ";cl=m;aid=123456789012345"] {
            assert_eq!(events(&[format!("\x1b]133;A{other}\x07").as_bytes()]), ["prompt"], "{other}");
        }
    }

    #[test]
    fn every_split_gives_the_same_events() {
        let whole = b"x\x1b]7501;state=blocked:kind=question:msg=QWxsb3c=\x1b\\y\x1b]7501;?\x07";
        let want = events(&[whole]);
        assert_eq!(want.len(), 2);
        for i in 0..=whole.len() {
            assert_eq!(events(&[&whole[..i], &whole[i..]]), want, "split at {i}");
        }
        let bytes: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(events(&bytes), want);
    }

    #[test]
    fn esc_can_sub_abandon_a_sequence() {
        assert_eq!(events(&[b"\x1b]7501;state=working\x1b[0m\x1b]7501;?\x07"]), ["probe"]);
        assert_eq!(events(&[b"\x1b]7501;state=working\x18\x1b]7501;?\x07"]), ["probe"]);
        assert_eq!(events(&[b"\x1b]7501;state=working\x1a"]), Vec::<String>::new());
    }

    #[test]
    fn dcs_is_skipped_whole() {
        assert_eq!(
            events(&[b"\x1bPtmux;\x1b\x1b]7501;?\x07\x1b\\\x1b]7501;?\x07"]),
            ["probe"]
        );
    }

    #[test]
    fn osc_0_1_2_are_titles_and_other_osc_is_ignored() {
        assert_eq!(events(&[b"\x1b]0;a\x07\x1b]1;b\x1b\\\x1b]2;c\x07\x1b]75010;x\x07\x1b]1337;?\x07\x1b]10;?\x07"]),
            ["title0:a", "title1:b", "title2:c"]);
        assert_eq!(events(&[b"\x1b]0;ti", b"tle\x07"]), ["title0:title"]);
    }

    #[test]
    fn a_report_over_max_report_is_dropped_and_said_so() {
        let ok = format!("\x1b]7501;state=idle:x={}\x07", "a".repeat(MAX_REPORT - 21));
        assert_eq!(ok.len(), MAX_REPORT);
        assert_eq!(events(&[ok.as_bytes()]).len(), 1);
        assert!(events(&[ok.as_bytes()])[0].starts_with("report:"));
        let long = format!("\x1b]7501;state=idle:x={}\x07", "a".repeat(MAX_REPORT - 20));
        assert_eq!(events(&[long.as_bytes()]), ["overlong"]);
        assert_eq!(events(&[long.as_bytes(), b"\x1b]7501;?\x07"]), ["overlong", "probe"]);
        // an ST terminator is one byte longer: the payload is the same as the accepted case, but the total sequence is
        // one byte too long
        let st = format!("\x1b]7501;state=idle:x={}\x1b\\", "a".repeat(MAX_REPORT - 21));
        assert_eq!(events(&[st.as_bytes()]), ["overlong"]);
        // Other sequences keep their limit, and go without a word.
        let title = format!("\x1b]0;{}\x07", "a".repeat(MAX_SEQUENCE));
        assert!(events(&[title.as_bytes()]).is_empty());
    }

    #[test]
    fn recordings_split_as_recorded_match_whole() {
        for name in ["claude-turns", "claude-children", "claude-error", "codex-turns", "synthetic-split", "opencode-turns"] {
            let (data, _) = capture(name);
            let split = chunks(name);
            let split: Vec<&[u8]> = split.iter().map(|c| c.as_slice()).collect();
            let whole = events(&[&data]);
            assert!(whole.iter().any(|e| e.starts_with("report:")), "{name}: no report");
            assert_eq!(events(&split), whole, "{name}");
        }
    }

    #[test]
    fn recordings_probe_counts() {
        let probes = |n| events(&[&capture(n).0]).iter().filter(|e| *e == "probe").count();
        assert_eq!((probes("claude-turns"), probes("claude-error"), probes("codex-turns")), (1, 1, 0));
        assert_eq!((probes("claude-children"), probes("synthetic-split")), (1, 2));
        assert_eq!(probes("opencode-turns"), 1);
    }

    fn set(body: &str) -> Message {
        parse(body).unwrap_or_else(|| panic!("{body}"))
    }
    fn rec(m: Option<Message>) -> Record {
        match m {
            Some(Message::Set(r)) => r,
            other => panic!("{other:?}"),
        }
    }
    fn st(m: Option<Message>) -> State {
        rec(m).state
    }
    fn msg(m: Option<Message>) -> Option<String> {
        rec(m).msg
    }
    fn kind(m: Option<Message>) -> Option<String> {
        rec(m).kind
    }
    fn progress(m: Option<Message>) -> Option<u8> {
        rec(m).progress
    }
    fn app(m: Option<Message>) -> Option<String> {
        rec(m).app
    }

    #[test]
    fn parse_basic() {
        let Some(Message::Set(r)) = parse("state=blocked:kind=permission:app=claude-code:msg=aGk=") else { panic!() };
        assert_eq!((r.state, r.kind.as_deref(), r.app.as_deref(), r.msg.as_deref()), (State::Blocked, Some("permission"), Some("claude-code"), Some("hi")));
        assert_eq!(parse("state=clear"), Some(Message::Clear { id: None }));
        assert_eq!(parse("state=clear:id=a/b"), Some(Message::Clear { id: Some("a/b".into()) }));
    }

    #[test]
    fn parse_tolerates() {
        assert_eq!(st(parse("zz=1:state=idle:state=done:junk")), State::Done);
        assert_eq!(msg(parse("state=done:msg=aGk")), Some("hi".into()));
        assert_eq!(kind(parse("state=working:kind=permission")), None);
        assert_eq!(kind(parse("state=blocked:kind=weird")), None);
        assert_eq!(progress(parse("state=working:progress=42")), Some(42));
        for p in ["101", "042", "-1", "x"] {
            assert_eq!(progress(parse(&format!("state=working:progress={p}"))), None);
        }
        assert_eq!(progress(parse("state=done:progress=42")), None);
        assert_eq!(app(parse("state=idle:app=a*b")), None);
    }

    #[test]
    fn parse_drops_whole() {
        for body in [
            "kind=permission",
            "state=sleeping",
            "state=idle:id=",
            "state=idle:id=a//b",
            "state=idle:id=a,b", // not "a*b": a value byte outside the charset skips the pair (gascity parse_test.go:149)
            &format!("state=idle:id={}", "a".repeat(33)),
            &format!("state=idle:id={}", ["a"; 9].join("/")),
            &format!("state=idle:id={}", vec!["a".repeat(31); 5].join("/")),
            &format!("state=idle:app={}", "a".repeat(33)),
            &format!("state=idle:{}=1", "a".repeat(17)),
        ] {
            assert_eq!(parse(body), None, "{body}");
        }
    }

    #[test]
    fn parse_drops_a_message_or_title_it_cannot_keep_and_keeps_the_rest() {
        let long = |n: usize| b64(&"a".repeat(n));
        for (field, value) in [
            ("msg", "a".to_string()),
            ("msg", "Cg==".to_string()),
            ("msg", "wp8=".to_string()),
            ("msg", "/w==".to_string()),
            ("msg", long(MAX_MSG_DECODED + 1)),
            ("title", long(MAX_TITLE_DECODED + 1)),
            ("title", b64("a\tb")),
        ] {
            let body = format!("state=blocked:kind=question:app=x:{field}={value}");
            let (m, dropped) = parse_why(&body).unwrap();
            assert_eq!(dropped, [field], "{body}");
            assert_eq!((st(Some(m.clone())), kind(Some(m.clone())), msg(Some(m))), (State::Blocked, Some("question".into()), None), "{body}");
        }
        let (_, dropped) = parse_why(&format!("state=clear:title={}", long(300))).unwrap();
        assert_eq!(dropped, ["title"]);
        assert_eq!(parse_why("state=done:msg=aGk").unwrap().1, Vec::<&str>::new());
    }

    #[test]
    fn parse_strips_invisible() {
        assert_eq!(msg(parse("state=done:msg=YeKAi2LigK5j77u/")), Some("abc".into()));
    }

    #[test]
    fn records_rules() {
        let mut r = Records::default();
        r.apply(set("state=working:app=claude-code"));
        r.apply(set("state=working:id=a:title=dA=="));
        r.apply(set("state=blocked:id=a/b:kind=question"));
        let d = r.deciding().unwrap();
        assert_eq!((d.state, d.id.as_deref(), d.app.as_deref()), (State::Blocked, Some("a/b"), Some("claude-code")));
        r.apply(Message::Clear { id: Some("a".into()) });
        assert_eq!((r.children(), r.deciding().unwrap().state), (0, State::Working));
        r.apply(set("state=error:id=x"));
        r.apply(set("state=done"));
        assert_eq!(r.deciding().unwrap().state, State::Error);
        r.apply(set("state=working"));
        r.drop_transient();
        assert_eq!((r.deciding().unwrap().state, r.children()), (State::Error, 1));
        r.apply(Message::Clear { id: None });
        assert!(r.deciding().is_none());
    }

    #[test]
    fn records_cap_drops_least_recently_updated() {
        let mut r = Records::default();
        for i in 0..256 {
            r.apply(set(&format!("state=idle:id=c{i}")));
        }
        r.apply(set("state=idle:id=c0"));
        r.apply(set("state=idle:id=new"));
        assert_eq!(r.children(), 256);
        assert!(r.get("c1").is_none() && r.get("c0").is_some() && r.get("new").is_some());
    }

    fn trace(name: &str) -> Vec<String> {
        let mut sc = Scanner::default();
        let mut recs = Records::default();
        let mut out = Vec::new();
        for c in chunks(name) {
            sc.feed(&c, |e| match e {
                Event::Probe => out.push("probe".to_string()),
                Event::Title { .. } | Event::Shell(_) | Event::Cwd(_) | Event::Overlong => {}
                Event::Prompt { .. } => {
                    recs.drop_transient();
                    out.push("prompt".to_string());
                }
                Event::Report(b) => match parse(&b) {
                    None => out.push("dropped".to_string()),
                    Some(m) => {
                        recs.apply(m);
                        out.push(match recs.deciding() {
                            None => "-".to_string(),
                            Some(r) => match r.kind {
                                Some(k) => format!("{}:{k}", r.state.as_str()),
                                None => r.state.as_str().to_string(),
                            },
                        });
                    }
                },
            });
        }
        out
    }

    /// Replay, calling `f` with each parsed message and the table after it.
    fn replay(name: &str, mut f: impl FnMut(&Message, &Records)) -> Records {
        let mut sc = Scanner::default();
        let mut recs = Records::default();
        for c in chunks(name) {
            sc.feed(&c, |e| match e {
                Event::Prompt { .. } => {
                    recs.drop_transient();
                }
                Event::Report(b) => {
                    let m = parse(&b).unwrap_or_else(|| panic!("dropped {b}"));
                    recs.apply(m.clone());
                    f(&m, &recs);
                }
                Event::Probe | Event::Title { .. } | Event::Shell(_) | Event::Cwd(_) | Event::Overlong => {}
            });
        }
        recs
    }

    fn msgs_of(name: &str, state: State) -> Vec<(Option<String>, Option<String>)> {
        let mut out = Vec::new();
        replay(name, |m, _| {
            if let Message::Set(r) = m {
                if r.state == state {
                    out.push((r.kind.clone(), r.msg.clone()));
                }
            }
        });
        out
    }

    fn blocked_msgs(name: &str) -> Vec<String> {
        msgs_of(name, State::Blocked)
            .into_iter()
            .map(|(k, m)| format!("{}|{}", k.unwrap(), m.unwrap()))
            .collect()
    }

    #[test]
    fn golden_claude_turns() {
        assert_eq!(trace("claude-turns"), ["probe","idle","working","blocked:permission","working","blocked:question","working",
            "done","working","done","working","idle","-","-","-"]);
    }

    #[test]
    fn golden_claude_msgs() {
        assert_eq!(blocked_msgs("claude-turns"), ["permission|approve Bash: touch /tmp/osc7501x-work/claude-approved-marker",
            "question|answer: Which color do you prefer? (Red · Blue)"]);
    }

    #[test]
    fn golden_codex_turns() {
        assert_eq!(trace("codex-turns"), ["idle","working","blocked:permission","working","done","idle","-"]);
    }

    #[test]
    fn golden_opencode_turns() {
        let mut t = trace("opencode-turns");
        t.dedup();
        assert_eq!(t, ["probe","idle","working","blocked:permission","working","idle","working","blocked:question","working",
            "idle","-"]);
        let mut m = blocked_msgs("opencode-turns");
        m.dedup();
        assert_eq!(m, ["permission|Permission needs input", "question|Input needs response"]);
    }

    /// What a [`Tracker`] fed `name` read by read shows each time its snapshot changes: `state[:kind]`, `-` for none;
    /// and how many times it saw the program stop.
    fn tracked(name: &str) -> (Vec<String>, usize) {
        let mut t = Tracker::default();
        let (mut out, mut stops, mut last_stop) = (Vec::new(), 0, 0);
        for (i, c) in chunks(name).iter().enumerate() {
            if t.feed(c, 1000 + i as u64).changed {
                out.push(match t.ps() {
                    Some(p) => p.kind.as_ref().map_or(p.state.clone(), |k| format!("{}:{k}", p.state)),
                    None => "-".into(),
                });
            }
            if let Some(p) = t.ps().filter(|p| p.stopped != last_stop) {
                (stops, last_stop) = (stops + 1, p.stopped);
            }
        }
        (out, stops)
    }

    #[test]
    fn golden_gemini_turns() {
        // Gemini CLI 0.74.1 reports no OSC 7501: what it does is in its window title. A greeting; a command allowed; one
        // refused; a file written; a question answered; then it quits.
        let (states, stops) = tracked("gemini-turns");
        assert_eq!(states, ["idle", "working", "idle", "working", "blocked:permission", "working", "idle", "working", "blocked:permission",
            "idle", "working", "blocked:permission", "working", "idle", "working", "blocked:permission", "working", "idle", "-"]);
        assert_eq!(stops, 5, "each turn's end");
        let mut t = Tracker::default();
        for c in chunks("gemini-turns").iter().take_while(|c| !c.windows(3).any(|w| w == "\u{270b}".as_bytes())) {
            t.feed(c, 1);
        }
        let mut t2 = Tracker::default();
        for c in chunks("gemini-turns") {
            t2.feed(&c, 1);
            if t2.ps().is_some_and(|p| p.state == "blocked") {
                break;
            }
        }
        let p = t2.ps().unwrap();
        assert_eq!((p.app.as_deref(), p.msg.as_deref(), p.kind.as_deref()), (Some(GEMINI), None, Some("permission")));
        assert!(p.reads_screen(), "what it asks is only on its screen");
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("working"));
    }

    /// A title as Gemini CLI writes it: padded with spaces to 80 UTF-16 units.
    fn gemini(title: &str) -> String {
        let pad = 80usize.saturating_sub(title.encode_utf16().count());
        format!("{title}{}", " ".repeat(pad))
    }

    #[test]
    fn only_gemini_clis_own_titles_are_its_status() {
        let state = |t: &str| match gemini_title(t) {
            Some(Message::Set(r)) => Some(r.kind.map_or(r.state.as_str().to_string(), |k| format!("{}:{k}", r.state.as_str()))),
            Some(Message::Clear { .. }) => Some("clear".into()),
            None => None,
        };
        for (t, want) in [
            ("\u{25c7}  Ready (ws)", "idle"),
            ("\u{2726}  Working\u{2026} (ws)", "working"),
            ("\u{2726}  Reading the build files (my-project)", "working"),
            ("\u{23f2}  Working\u{2026} (ws)", "working"),
            ("\u{270b}  Action Required (ws)", "blocked:permission"),
            // A folder name with a character of two UTF-16 units: still 80 of them.
            ("\u{25c7}  Ready (\u{1f4c1} notes)", "idle"),
        ] {
            assert_eq!(state(&gemini(t)).as_deref(), Some(want), "{t}");
        }
        assert_eq!(state(""), Some("clear".into()), "it leaves an empty title when it quits");
        for t in [
            gemini("\u{25c7} Ready (ws)"),
            gemini("Gemini CLI (ws)"),
            gemini("\u{25c7}  Readyish"),
            gemini("x\u{25c7}  Ready (ws)"),
            "\u{25c7}  Ready (ws)".into(),
            format!("{} ", gemini("\u{25c7}  Ready (ws)")),
            gemini("zsh"),
            "   ".into(),
        ] {
            assert_eq!(state(&t), None, "{t:?}");
        }
    }

    #[test]
    fn an_empty_title_clears_only_gemini_clis_status() {
        let title = |t: &str| format!("\x1b]0;{t}\x07").into_bytes();
        let mut t = Tracker::default();
        put(&mut t, "state=working:app=claude-code");
        t.feed(&title(""), 101);
        assert_eq!(t.ps().map(|p| p.app.as_deref()), Some(Some("claude-code")), "another program's");
        let mut t = Tracker::default();
        t.feed(&title(&gemini("\u{2726}  Working\u{2026} (ws)")), 100);
        assert_eq!(t.ps().map(|p| (p.state.as_str(), p.app.as_deref())), Some(("working", Some(GEMINI))));
        assert!(t.feed(&title(""), 101).changed);
        assert_eq!(t.ps(), None);
        // In OSC 2 as well; OSC 1 is the icon's name.
        assert!(t.feed(format!("\x1b]2;{}\x07", gemini("\u{25c7}  Ready (ws)")).as_bytes(), 102).changed);
        assert!(!t.feed(format!("\x1b]1;{}\x07", gemini("\u{2726}  Working\u{2026} (ws)")).as_bytes(), 103).changed);
        assert_eq!(t.ps().map(|p| p.state.as_str()), Some("idle"));
        // Back at the shell's prompt it is gone, as any program's status is.
        assert!(t.feed(b"\x1b]133;A\x07", 104).changed);
        assert_eq!(t.ps(), None);
    }

    #[test]
    fn golden_claude_error() {
        assert_eq!(trace("claude-error"), ["probe","idle","working","error","-","-","-"]);
        let errs = msgs_of("claude-error", State::Error);
        assert_eq!(errs.last().unwrap().1.as_deref(), Some("API Error: 400 mock invalid_request_error"));
    }

    #[test]
    fn golden_claude_children() {
        let mut peak = 0;
        let recs = replay("claude-children", |_, r| peak = peak.max(r.children()));
        assert_eq!(peak, 2);
        assert_eq!(recs.children(), 0);
        assert!(recs.deciding().is_none());
    }

    #[test]
    fn golden_synthetic_split() {
        let q = msgs_of("synthetic-split", State::Blocked);
        assert!(q.iter().any(|(k, m)| k.as_deref() == Some("question") && m.as_deref() == Some("Allow `rm -rf build`?")), "{q:?}");
        let recs = replay("synthetic-split", |_, _| {});
        assert!(recs.deciding().is_none());
    }
    fn put(t: &mut Tracker, body: &str) -> Fed {
        t.feed(&rep(body), 100)
    }
    fn ids(ps: &Ps) -> Vec<&str> {
        ps.children.iter().map(|c| c.id.as_str()).collect()
    }

    #[test]
    fn nine_children_give_eight_and_one_more() {
        let mut t = Tracker::default();
        put(&mut t, "state=working");
        for i in (1..=9).rev() {
            put(&mut t, &format!("state=working:id=c{i}"));
        }
        let ps = t.ps().unwrap();
        assert_eq!(ids(ps), ["c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8"]);
        assert_eq!(ps.children_more, 1);
        assert!(ps.children.iter().all(|c| c.state == "working" && c.title.is_none()));
    }

    #[test]
    fn a_child_that_changes_leaves_the_number() {
        for state in ["idle", "working", "done", "blocked", "error"] {
            let mut t = Tracker::default();
            // Stopped once, to see that this stays too.
            t.feed(&rep("state=working"), 80);
            t.feed(&rep("state=done"), 90);
            put(&mut t, &format!("state={state}"));
            let root = t.ps().unwrap().clone();
            assert_eq!(root.stopped, 90);
            assert!(t.feed(&rep("state=working:id=a"), 150).changed, "{state}");
            assert_eq!(ids(t.ps().unwrap()), ["a"]);
            assert_eq!(Ps { children: vec![], ..t.ps().unwrap().clone() }, root);
            assert!(t.feed(&rep("state=done:id=a"), 160).changed, "{state}");
            assert_eq!(t.ps().unwrap().children[0].state, "done");
            assert_eq!(Ps { children: vec![], ..t.ps().unwrap().clone() }, root);
            assert!(t.feed(&rep("state=clear:id=a"), 170).changed, "{state}");
            assert_eq!(*t.ps().unwrap(), root);
            // The same report again changes nothing.
            assert!(!t.feed(&rep("state=clear:id=a"), 180).changed, "{state}");
            // The program's own next state gets the next number.
            t.feed(&rep("state=working:app=x"), 190);
            assert_eq!(t.ps().unwrap().seq, root.seq + 1, "{state}");
        }
    }

    #[test]
    fn a_child_that_changes_is_no_new_question() {
        let mut t = Tracker::default();
        t.feed(&rep(OC_ASKS), 10);
        t.saw(cmd("ls"), 80);
        let (seq, since) = (t.ps().unwrap().seq, t.ps().unwrap().since);
        let f = t.feed(&rep("state=working:id=a"), 20);
        let ps = t.ps().unwrap();
        assert!(f.changed);
        assert_eq!((ps.seq, ps.since, ids(ps)), (seq, since, vec!["a"]));
        assert_eq!(ps.ask, Some(cmd("ls")));
        let f = t.feed(&rep("state=done:id=a"), 30);
        assert!(f.changed);
        assert_eq!((t.ps().unwrap().seq, t.ps().unwrap().children[0].state.as_str()), (seq, "done"));
        assert_eq!(t.ps().unwrap().ask, Some(cmd("ls")));
        // The next real question gets the next number.
        t.feed(&rep("state=working:app=opencode"), 40);
        t.feed(&rep(OC_ASKS), 50);
        assert_eq!(t.ps().unwrap().seq, seq + 2);
    }

    #[test]
    fn a_long_child_title_is_cut() {
        let mut t = Tracker::default();
        put(&mut t, "state=working");
        let long = "x".repeat(CHILD_TITLE_CHARS + 1);
        put(&mut t, &format!("state=working:id=a:title={}", b64(&long)));
        put(&mut t, &format!("state=working:id=b:title={}", b64(&long[1..])));
        let ps = t.ps().unwrap();
        assert_eq!(ps.children[0].title.as_deref(), Some(format!("{}…", "x".repeat(CHILD_TITLE_CHARS)).as_str()));
        assert_eq!(ps.children[1].title.as_deref(), Some("x".repeat(CHILD_TITLE_CHARS).as_str()));
    }

    #[test]
    fn golden_claude_children_are_listed() {
        let mut t = Tracker::default();
        let mut listed = false;
        for chunk in chunks("claude-children") {
            t.feed(&chunk, 100);
            if let Some(ps) = t.ps() {
                listed |= !ps.children.is_empty();
                assert!(ps.children.iter().all(|c| !c.state.is_empty()));
            }
        }
        assert!(listed);
        assert!(t.ps().is_none_or(|p| p.children.is_empty()));
    }

    #[test]
    fn a_kind_never_heard_of_keeps_the_state() {
        let Some(Message::Set(r)) = parse("state=blocked:kind=later") else { panic!() };
        assert_eq!((r.state, r.kind), (State::Blocked, None));
        assert_eq!(parse("state=later"), None);
    }

    #[test]
    fn no_children_write_no_fields() {
        let mut t = Tracker::default();
        put(&mut t, "state=working");
        let json = serde_json::to_string(t.ps().unwrap()).unwrap();
        assert!(!json.contains("children"), "{json}");
        let ps: Ps = serde_json::from_str(&json).unwrap();
        assert_eq!((ps.children.len(), ps.children_more), (0, 0));
        put(&mut t, "state=working:id=a");
        let json = serde_json::to_string(t.ps().unwrap()).unwrap();
        assert!(json.contains(r#""children":[{"id":"a","state":"working"}]"#) && !json.contains("children_more"), "{json}");
    }
}
