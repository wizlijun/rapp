//! OSC 7577, program resume: a program in the terminal reports the command that takes its session up again.
//!
//! The wire format, the order of the checks and the limits are those of §6 of
//! `docs/superpowers/specs/2026-12-08-rapp-osc-7501-7577-design.md`. A report is only an offer: nothing here runs it.
//!
//! Anything that can write to the terminal can send a report. One counts only with a `mac` made from this terminal's
//! [`Token`], which the programs started in it have in their environment. What is known of the processes comes through
//! [`Procs`], from `fg`; the only thing read from the system here is the token's random bytes.

use std::collections::BTreeMap;
use std::fmt;
#[cfg(unix)]
use std::io::Read;
use std::time::{Duration, Instant};

use base64::alphabet::STANDARD as BASE64_STANDARD_ALPHABET;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, URL_SAFE_NO_PAD};
use base64::engine::{DecodePaddingMode, Engine as _};
use sha2::{Digest, Sha256};

/// The variable a program finds its terminal's token in.
pub const TOKEN_ENV: &str = "OSC7577_TOKEN";

/// Longest accepted sequence, `ESC ]` and terminator included.
pub const MAX_SEQUENCE: usize = 8192;

const OSC_INTRO: usize = 2; // ESC ]
const BEL_LEN: usize = 1;
const ST_LEN: usize = 2; // ESC \
const MAX_BUFFER: usize = MAX_SEQUENCE - OSC_INTRO - BEL_LEN;
const P7577: &[u8] = b"7577;";

const MAC: &[u8] = b":mac=";
const MAC_LEN: usize = 64;
const MAX_ARGS: usize = 64;
/// How far a report's `time` may be from ours, in seconds.
const WINDOW: u64 = 60;
/// How many steps up from a process to the terminal's own.
const MAX_DEPTH: usize = 128;
const MAX_RECORDS: usize = 256;
/// How many processes' last times are kept; more than [`MAX_RECORDS`], as they outlive the records.
const MAX_TIMES: usize = 1024;
/// How long a process is gone before its record goes.
const GONE: Duration = Duration::from_secs(2);
/// A restored command that ends sooner than this after its report did not work.
const TOO_SOON: Duration = Duration::from_secs(10);

const BASE64: GeneralPurpose = GeneralPurpose::new(
    &BASE64_STANDARD_ALPHABET,
    GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// The secret of one terminal. It goes into the environment of the program started there, and nowhere else.
pub struct Token(String);

impl Token {
    /// 32 random bytes as 43 characters of `A-Z a-z 0-9 _ -`; none when the system gives no random bytes.
    pub fn new() -> Option<Token> {
        let mut raw = [0u8; 32];
        #[cfg(unix)]
        std::fs::File::open("/dev/urandom").ok()?.read_exact(&mut raw).ok()?;
        #[cfg(windows)]
        {
            use rand::RngCore;
            rand::rng().fill_bytes(&mut raw);
        }
        Some(Token(URL_SAFE_NO_PAD.encode(raw)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(..)")
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Ground,
    Esc,
    Osc,
    OscEsc,
}

/// Finds the reports in the output. An ESC starts anew wherever it comes, so nothing left unfinished hides a report,
/// and what is too long or not OSC 7577 is dropped by going back to `Ground`.
#[derive(Default)]
pub struct Scanner {
    state: Mode,
    /// What came after `ESC ]`: at most [`MAX_BUFFER`] bytes, all of OSC 7577 or of the start of it.
    buf: Vec<u8>,
}

impl Scanner {
    /// Calls `emit` with what is between `ESC ] 7577 ;` and the terminator of each whole sequence.
    pub fn feed(&mut self, bytes: &[u8], mut emit: impl FnMut(&[u8])) {
        for &c in bytes {
            self.step(c, &mut emit);
        }
    }

    fn step(&mut self, c: u8, emit: &mut impl FnMut(&[u8])) {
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
        }
    }

    fn escape(&mut self, c: u8) {
        self.state = match c {
            b']' => {
                self.buf.clear();
                Mode::Osc
            }
            0x1b => Mode::Esc,
            _ => Mode::Ground,
        };
    }

    fn osc_byte(&mut self, c: u8) {
        let n = self.buf.len();
        if n >= MAX_BUFFER || P7577.get(n).is_some_and(|p| *p != c) {
            self.state = Mode::Ground;
        } else {
            self.buf.push(c);
        }
    }

    fn finish(&mut self, term_len: usize, emit: &mut impl FnMut(&[u8])) {
        self.state = Mode::Ground;
        if OSC_INTRO + self.buf.len() + term_len > MAX_SEQUENCE {
            return;
        }
        // A bare `?` is reserved.
        if let Some(body) = self.buf.strip_prefix(P7577).filter(|b| *b != b"?") {
            emit(body);
        }
    }
}

/// What the system knows of a process. `start` is when it began, in any unit: with the pid it tells one process from a
/// later one of the same number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proc {
    pub uid: u32,
    pub ppid: u32,
    pub start: u64,
}

pub trait Procs {
    /// None when there is no such process, or we may not look at it.
    fn look(&self, pid: u32) -> Option<Proc>;
    fn cwd(&self, pid: u32) -> Option<String>;
}

/// The processes there are.
pub struct System;

impl Procs for System {
    fn look(&self, pid: u32) -> Option<Proc> {
        super::fg::proc_of(pid)
    }

    fn cwd(&self, pid: u32) -> Option<String> {
        super::fg::cwd(i32::try_from(pid).ok()?)?.into_os_string().into_string().ok()
    }
}

/// One process, also when its pid is used again.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Id {
    pid: u32,
    start: u64,
}

impl Id {
    fn alive(self, procs: &dyn Procs) -> bool {
        procs.look(self.pid).is_some_and(|p| p.start == self.start)
    }
}

/// How to take up one process's session. No `Debug`: a command must not get into a log.
pub struct Record {
    pub argv: Vec<String>,
    /// The directory the report named, else the one the process was in when it came.
    pub cwd: Option<String>,
    /// The Unix second the report came.
    pub at: u64,
    owner: Id,
    /// The owner's parent, and so on up to the terminal's own process, as they were when the report came.
    above: Vec<Id>,
    /// Goes up with each report taken.
    order: u64,
    /// Since when the owner is not there.
    gone: Option<Instant>,
}

/// What a well-formed report says.
struct Said {
    /// None to clear.
    argv: Option<Vec<String>>,
    cwd: Option<String>,
}

fn is_value_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b',' | b'+' | b'/' | b'=' | b'-')
}

/// Compares all of both, so that the time it takes does not tell where they differ.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// The number `key` has, also in a report that is not well-formed; none when there are two.
fn number(pairs: &[u8], key: &[u8]) -> Option<u64> {
    let mut values = pairs.split(|b| *b == b':').filter_map(|p| p.strip_prefix(key)?.strip_prefix(b"="));
    let v = values.next().filter(|v| v.iter().all(u8::is_ascii_digit) && !v.starts_with(b"0"))?;
    if values.next().is_some() {
        return None;
    }
    std::str::from_utf8(v).ok()?.parse().ok()
}

/// One base64 text without control characters.
fn text(v: &[u8]) -> Option<String> {
    // The decoder takes `Yg=` too.
    if v.contains(&b'=') && !v.len().is_multiple_of(4) {
        return None;
    }
    let s = String::from_utf8(BASE64.decode(v).ok()?).ok()?;
    (!s.chars().any(char::is_control)).then_some(s)
}

fn is_abs(s: &str) -> bool {
    s.starts_with('/')
        || (cfg!(windows) && matches!(s.as_bytes(), [d, b':', b'\\' | b'/', ..] if d.is_ascii_alphabetic()))
}

/// Whether `s` can be the first word: a name, or an absolute path.
fn program(s: &str) -> bool {
    is_abs(s) || !(s.is_empty() || s.starts_with('-') || s.contains(['/', '\\']))
}

/// Parses what is before `:mac=`. `pid` and `time` are read by [`number`].
fn parse(signed: &[u8]) -> Option<Said> {
    let mut pairs: BTreeMap<&[u8], &[u8]> = BTreeMap::from([(&b"mac"[..], &b""[..])]);
    for pair in signed.split(|b| *b == b':') {
        let eq = pair.iter().position(|b| *b == b'=')?;
        let (key, value) = (&pair[..eq], &pair[eq + 1..]);
        if key.is_empty() || !key.iter().all(u8::is_ascii_lowercase) || !value.iter().all(|b| is_value_byte(*b)) {
            return None;
        }
        if pairs.insert(key, value).is_some() {
            return None;
        }
    }
    let get = |key: &[u8]| pairs.get(key).copied();
    if let Some(need) = get(b"need") {
        let known = |k: &[u8]| matches!(k, b"pid" | b"time" | b"argv" | b"cwd" | b"clear" | b"need" | b"mac");
        if !need.split(|b| *b == b',').all(known) {
            return None;
        }
    }
    let cwd = match get(b"cwd") {
        Some(v) => Some(text(v).filter(|d| is_abs(d))?),
        None => None,
    };
    let argv = match (get(b"argv"), get(b"clear")) {
        (Some(v), None) => {
            if v.split(|b| *b == b',').count() > MAX_ARGS {
                return None;
            }
            let argv = v.split(|b| *b == b',').map(text).collect::<Option<Vec<_>>>()?;
            if !argv.first().is_some_and(|p| program(p)) {
                return None;
            }
            Some(argv)
        }
        (None, Some(b"1")) => None,
        _ => return None,
    };
    Some(Said { argv, cwd })
}

/// What the programs of one terminal reported, one record for each process. No `Debug`, as for [`Record`].
pub struct Table {
    token: Token,
    uid: u32,
    records: BTreeMap<u32, Record>,
    /// The `time` of the last report for each pid whose mac and time were good, refused or not. Outlives the record: an
    /// old report sent again must not bring back what was taken away.
    times: BTreeMap<u32, u64>,
    order: u64,
    /// The next record is the first of a restored terminal.
    restored: bool,
    /// Who that first one was of, and when it came; none again once the process has lasted, or took its record back.
    first: Option<(Id, Instant)>,
}

impl Table {
    /// `uid`: whose processes may have a record.
    pub fn new(token: Token, uid: u32) -> Table {
        Table {
            token,
            uid,
            records: BTreeMap::new(),
            times: BTreeMap::new(),
            order: 0,
            restored: false,
            first: None,
        }
    }

    /// One report, as [`Scanner`] gives it. `root` is the process the holder started, `now` the Unix second. Whether
    /// the command or the directory of [`Table::choice`] changed; the same report again is no change.
    pub fn report(&mut self, body: &[u8], root: u32, now: u64, at: Instant, procs: &dyn Procs) -> bool {
        // Without a good mac and time it may be from anybody: nothing is touched.
        let Some(signed) = self.signed(body) else { return false };
        // A pid_t is an i32; what is above must not turn negative in a system call.
        let pid = number(signed, b"pid").and_then(|p| i32::try_from(p).ok()).map(|p| p as u32);
        let (Some(pid), Some(time)) = (pid, number(signed, b"time")) else { return false };
        if time.abs_diff(now) > WINDOW || self.times.get(&pid).is_some_and(|last| time < *last) {
            return false;
        }
        // Before it can be refused: what was sent earlier must not bring back the record a refusal takes away.
        self.note(pid, time, now);
        // From here on the program itself spoke: what it had before does not hold any more.
        let told = parse(signed).and_then(|said| Some((said, self.lineage(pid, root, procs)?)));
        let Some((said, (owner, above))) = told else {
            return self.change(|t| {
                t.records.remove(&pid);
            });
        };
        if said.argv.is_some() && !self.records.contains_key(&pid) && self.records.len() >= MAX_RECORDS {
            return false;
        }
        self.change(|t| match said.argv {
            Some(argv) => {
                t.order += 1;
                let cwd = said.cwd.or_else(|| procs.cwd(pid));
                t.records.insert(pid, Record { argv, cwd, at: now, owner, above, order: t.order, gone: None });
                if std::mem::take(&mut t.restored) {
                    t.first = Some((owner, at));
                }
            }
            None => {
                t.records.remove(&pid);
                // It did start, so the command typed was a good one.
                if t.first.is_some_and(|(first, _)| first == owner) {
                    t.first = None;
                }
            }
        })
    }

    /// Once a second: drops the records of processes that are gone. Whether the choice changed, as for
    /// [`Table::report`].
    pub fn sweep(&mut self, at: Instant, procs: &dyn Procs) -> bool {
        self.change(|t| {
            if let Some((owner, since)) = t.first {
                if at.saturating_duration_since(since) >= TOO_SOON {
                    t.first = None;
                } else if !owner.alive(procs) {
                    // Or the same bad command would be typed next time again.
                    t.first = None;
                    t.records.clear();
                }
            }
            t.records.retain(|_, r| {
                if r.owner.alive(procs) {
                    r.gone = None;
                    return true;
                }
                at.saturating_duration_since(*r.gone.get_or_insert(at)) < GONE
            });
        })
    }

    /// The record to take the terminal up with: the last that came, of those without a record of a process above
    /// theirs. A program that runs others knows best how to start them.
    pub fn choice(&self) -> Option<&Record> {
        let has = |id: &Id| self.records.get(&id.pid).is_some_and(|r| r.owner == *id);
        self.records.values().filter(|r| !r.above.iter().any(has)).max_by_key(|r| r.order)
    }

    /// This terminal was restored, with a reported command typed into it. If the process of the first record ends
    /// within [`TOO_SOON`], and did not take its record back, all records go.
    pub fn restored(&mut self) {
        self.restored = true;
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Whether [`Table::sweep`] has anything to look after. Without a record there may still be a first one's process:
    /// found gone only later, it would take the records made since along.
    pub fn to_sweep(&self) -> bool {
        !self.records.is_empty() || self.first.is_some()
    }

    /// What is before `:mac=`, when the mac is the last pair and right.
    fn signed<'a>(&self, body: &'a [u8]) -> Option<&'a [u8]> {
        let (rest, mac) = body.split_at_checked(body.len().checked_sub(MAC_LEN)?)?;
        let signed = rest.strip_suffix(MAC)?;
        let sum = Sha256::new().chain_update(signed).chain_update(b":").chain_update(self.token.as_str()).finalize();
        same(format!("{sum:x}").as_bytes(), mac).then_some(signed)
    }

    /// The process and those above it, up to `root`; none when it is not there, not ours, or not of this terminal.
    fn lineage(&self, pid: u32, root: u32, procs: &dyn Procs) -> Option<(Id, Vec<Id>)> {
        let own = procs.look(pid).filter(|p| p.uid == self.uid)?;
        let mut above = Vec::new();
        let (mut cur, mut parent) = (pid, own.ppid);
        while cur != root {
            if above.len() == MAX_DEPTH {
                return None;
            }
            let p = procs.look(parent)?;
            above.push(Id { pid: parent, start: p.start });
            (cur, parent) = (parent, p.ppid);
        }
        Some((Id { pid, start: own.start }, above))
    }

    /// Notes the time of a report, and forgets those that no longer matter.
    fn note(&mut self, pid: u32, time: u64, now: u64) {
        self.times.insert(pid, time);
        // What is older than such a time is too old by the clock already.
        self.times.retain(|_, t| t.saturating_add(WINDOW) >= now);
        if self.times.len() > MAX_TIMES {
            // Not this one, which may get a record now, nor one that has a record to lose.
            let free = |p: &u32| *p != pid && !self.records.contains_key(p);
            let oldest = self.times.iter().filter(|(p, _)| free(p)).min_by_key(|(_, t)| **t);
            if let Some(p) = oldest.map(|(p, _)| *p) {
                self.times.remove(&p);
            }
        }
    }

    /// Does `f`; whether the command or the directory of the choice is another after it.
    fn change(&mut self, f: impl FnOnce(&mut Table)) -> bool {
        let what = |t: &Table| t.choice().map(|r| (r.argv.clone(), r.cwd.clone()));
        let before = what(self);
        f(self);
        before != what(self)
    }
}

#[cfg(test)]
pub(in crate::pty) mod tests {
    use super::*;
    use std::collections::HashMap;

    const TOKEN: &str = "dummy-token-replace-me";
    const NOW: u64 = 1795543200;
    const UID: u32 = 501;
    const ROOT: u32 = 2;

    /// Processes by pid. Each is in `/of/<pid>`.
    struct Fake(HashMap<u32, Proc>);

    impl Procs for Fake {
        fn look(&self, pid: u32) -> Option<Proc> {
            self.0.get(&pid).copied()
        }
        fn cwd(&self, pid: u32) -> Option<String> {
            self.0.get(&pid).map(|_| format!("/of/{pid}"))
        }
    }

    impl Fake {
        fn add(&mut self, pid: u32, ppid: u32) {
            self.0.insert(pid, Proc { uid: UID, ppid, start: 1000 + pid as u64 });
        }
    }

    /// `ROOT`, and `pids` right below it.
    fn below_root(pids: impl IntoIterator<Item = u32>) -> Fake {
        let mut f = Fake(HashMap::new());
        f.add(ROOT, 1);
        for p in pids {
            f.add(p, ROOT);
        }
        f
    }

    fn table() -> Table {
        Table::new(Token(TOKEN.into()), UID)
    }

    /// `body` with its mac.
    pub(in crate::pty) fn signed(body: &str, token: &str) -> String {
        format!("{body}:mac={:x}", Sha256::digest(format!("{body}:{token}")))
    }

    fn b64(s: &str) -> String {
        base64::engine::general_purpose::STANDARD.encode(s)
    }

    /// A report of `pid` at `time`, by a clock that says `NOW`.
    fn say_at(t: &mut Table, f: &Fake, pid: u32, time: u64, rest: &str) -> bool {
        let body = signed(&format!("pid={pid}:time={time}:{rest}"), TOKEN);
        t.report(body.as_bytes(), ROOT, NOW, Instant::now(), f)
    }

    fn say(t: &mut Table, f: &Fake, pid: u32, rest: &str) -> bool {
        say_at(t, f, pid, NOW, rest)
    }

    /// `pid` reports the command `word`.
    fn run(t: &mut Table, f: &Fake, pid: u32, word: &str) -> bool {
        say(t, f, pid, &format!("argv={}", b64(word)))
    }

    fn argv(t: &Table) -> Vec<&str> {
        t.choice().map(|r| r.argv.iter().map(String::as_str).collect()).unwrap_or_default()
    }

    fn scan(sc: &mut Scanner, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut got = Vec::new();
        sc.feed(bytes, |b| got.push(b.to_vec()));
        got
    }

    const CLEAR: &str =
        "pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93";

    #[test]
    fn the_published_samples() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/pr/spec.txt");
        let samples = std::fs::read_to_string(path).unwrap();
        let samples: Vec<&str> = samples.lines().collect();
        let f = below_root([74877, 90412]);
        let mut t = table();
        let mut take = |body: &str| {
            let changed = t.report(body.as_bytes(), ROOT, NOW, Instant::now(), &f);
            (changed, t.choice().map(|r| (r.argv.clone(), r.cwd.clone(), r.at)))
        };
        let is = |argv: &[&str], cwd: &str| {
            (true, Some((argv.iter().map(|a| a.to_string()).collect::<Vec<_>>(), Some(cwd.to_string()), NOW)))
        };
        assert_eq!(samples.len(), 4);
        let session = "/home/user/.local/state/nvim/sessions/8f2c1d.vim";
        assert_eq!(take(samples[0]), is(&["nvim", "-S", session], "/of/74877"));
        assert_eq!(take(samples[1]), is(&["lazygit"], "/home/user/src/project"));
        assert_eq!(take(samples[2]), is(&["resume-wrap", "ssh", "devbox"], "/of/90412"));
        assert_eq!(samples[3], CLEAR);
        // It clears its own pid's, not the last.
        assert_eq!(take(samples[3]), (false, is(&["resume-wrap", "ssh", "devbox"], "/of/90412").1));
        assert_eq!(t.records.keys().copied().collect::<Vec<_>>(), [90412]);
    }

    #[test]
    fn a_clear_takes_the_record_away() {
        let f = below_root([74877]);
        let mut t = table();
        assert!(run(&mut t, &f, 74877, "a"));
        assert!(t.report(CLEAR.as_bytes(), ROOT, NOW, Instant::now(), &f));
        assert!(t.choice().is_none() && t.is_empty());
    }

    #[test]
    fn the_same_report_again_is_no_change() {
        let f = below_root([5]);
        let mut t = table();
        assert!(run(&mut t, &f, 5, "a"));
        assert!(!run(&mut t, &f, 5, "a"));
        assert!(say(&mut t, &f, 5, &format!("argv={}:cwd={}", b64("a"), b64("/x"))));
        assert_eq!(t.choice().unwrap().cwd.as_deref(), Some("/x"));
    }

    #[test]
    fn sixty_seconds_off_is_fine_and_sixty_one_is_not() {
        let f = below_root([5]);
        for (time, taken) in [
            (NOW - 60, true),
            (NOW + 60, true),
            (NOW - 61, false),
            (NOW + 61, false),
            (u64::MAX, false),
            (1, false),
        ] {
            let mut t = table();
            assert_eq!(say_at(&mut t, &f, 5, time, "argv=Yg=="), taken, "{time}");
            assert_eq!(t.is_empty(), !taken);
            // Nor does one that is off take anything away.
            let mut t = table();
            say_at(&mut t, &f, 5, NOW - 60, "argv=YQ==");
            assert_eq!(say_at(&mut t, &f, 5, time, "clear=1"), taken, "{time}");
            assert_eq!(t.is_empty(), taken);
        }
    }

    #[test]
    fn another_token_makes_nothing() {
        let f = below_root([5]);
        let mut t = table();
        run(&mut t, &f, 5, "kept");
        for rest in ["argv=Yg==", "clear=1", "argv="] {
            let body = signed(&format!("pid=5:time={NOW}:{rest}"), "dummy-token-replace-mf");
            assert!(!t.report(body.as_bytes(), ROOT, NOW, Instant::now(), &f));
            assert_eq!(argv(&t), ["kept"]);
        }
    }

    #[test]
    fn no_token_makes_nothing() {
        let f = below_root([5]);
        let mut t = table();
        run(&mut t, &f, 5, "kept");
        let body = format!("pid=5:time={NOW}:clear=1");
        let good = signed(&body, TOKEN);
        let (_, mac) = good.split_once(":mac=").unwrap();
        for bad in [
            body.clone(),
            format!("{body}:mac="),
            format!("{body}:mac={}", "0".repeat(64)),
            format!("{body}:mac={}", mac.to_uppercase()),
            format!("{body}:mac={}", &mac[1..]),
            format!("{body}:mac={mac}0"),
            format!("{body}:mac={mac}:unused=x"),
            format!("mac={mac}:{body}"),
            format!("mac={mac}"),
            mac.to_string(),
            "?".to_string(),
            String::new(),
        ] {
            assert!(!t.report(bad.as_bytes(), ROOT, NOW, Instant::now(), &f), "{bad}");
            assert_eq!(argv(&t), ["kept"], "{bad}");
        }
        assert!(t.report(good.as_bytes(), ROOT, NOW, Instant::now(), &f));
    }

    #[test]
    fn without_one_readable_pid_and_time_nothing_is_touched() {
        let f = below_root([5]);
        let mut t = table();
        run(&mut t, &f, 5, "kept");
        for head in [
            format!("time={NOW}"),
            "pid=5".to_string(),
            format!("pid=05:time={NOW}"),
            format!("pid=:time={NOW}"),
            format!("pid=+5:time={NOW}"),
            format!("pid=5x:time={NOW}"),
            format!("pid=4294967301:time={NOW}"), // 5 in 32 bits
            format!("pid=2147483648:time={NOW}"),
            format!("pid=99999999999999999999999:time={NOW}"),
            format!("pid=5:pid=5:time={NOW}"),
            format!("pid=5:time=0{NOW}"),
            format!("pid=5:time={NOW}:time={NOW}"),
            "pid=5:time=99999999999999999999999".to_string(),
        ] {
            let body = signed(&format!("{head}:clear=1"), TOKEN);
            assert!(!t.report(body.as_bytes(), ROOT, NOW, Instant::now(), &f), "{head}");
            assert_eq!(argv(&t), ["kept"], "{head}");
        }
    }

    #[test]
    fn what_is_refused_takes_the_record_away() {
        let many = format!("argv={}", ["Yg=="; 65].join(","));
        let f = below_root([5]);
        for bad in [
            // The seventeen of the spec.
            "argv=Yg==:argv=Yg==",
            "argv=Yg==:clear=1",
            "argv=Yg==:need=later",
            "argv=Yg==:Tag=x",
            "argv=Yg==:unknown=!",
            "argv=Yg==:need=",
            "argv=Yg=",
            "argv=Yh==",
            "argv=Yg===",
            "argv=Yg==,wqA=,AA==",
            "argv=Yg==,woA=",
            "argv=Yg==,f4A=",
            "argv=",
            "argv=Li9h",
            "argv=LWE=",
            "argv=Yg==:cwd=cmVs",
            "clear=0",
            // And more of the same rules.
            &many,
            "unused=x",
            "argv=Yg==:unused",
            "argv=Yg==:",
            "argv=Yg==:=x",
            "argv=Yg==:mac=x",
            "argv=Yg==:unused=x:unused=x",
            "argv=Yg==:need=argv,",
            "argv=Yg==:unused=é",
            "argv=,Yg==",
            "argv=YVxi", // a\b
            "argv=Yg==,fw==",
            "argv=Yg==,Cg==",
            "argv=Y===",
            "argv=YWJj====",
            "argv=Yg==Yg==",
            "argv=Yg==:cwd=",
            "argv=Yg==:cwd=L2EKYg==", // /a, a line break, b
            "argv=Yg==:cwd=L2E=,L2E=",
        ] {
            let mut t = table();
            assert!(run(&mut t, &f, 5, "good"));
            assert!(say(&mut t, &f, 5, bad), "{bad}");
            assert!(t.choice().is_none(), "{bad}");
        }
    }

    #[test]
    fn what_must_be_taken() {
        let most = format!("argv={}", ["Yg=="; 64].join(","));
        let f = below_root([5]);
        for (good, want) in [
            ("argv=Yg,LA==,:unused=abc", vec!["b", ",", ""]),
            (&most, vec!["b"; 64]),
            ("argv=Yg==,wqA=", vec!["b", "\u{a0}"]),
            ("argv=L2EvYg==", vec!["/a/b"]),
            ("argv=Yg==,LWE=,Li9h", vec!["b", "-a", "./a"]),
            ("argv=Yg==:need=argv,cwd:unused=", vec!["b"]),
        ] {
            let mut t = table();
            assert!(say(&mut t, &f, 5, good), "{good}");
            assert_eq!(argv(&t), want, "{good}");
        }
    }

    #[test]
    fn a_report_cut_anywhere_is_the_same() {
        for end in ["\x07", "\x1b\\"] {
            let whole = format!("\x1b]7577;{CLEAR}{end}").into_bytes();
            for i in 0..=whole.len() {
                let mut sc = Scanner::default();
                let mut got = scan(&mut sc, &whole[..i]);
                got.extend(scan(&mut sc, &whole[i..]));
                assert_eq!(got, [CLEAR.as_bytes()], "cut at {i}");
            }
        }
    }

    #[test]
    fn an_unfinished_sequence_before_it_does_not_hide_it() {
        for before in [
            "\x1b",
            "\x1b]",
            "\x1b]0;a title",
            "\x1b]0;t\x1b",
            "\x1b]75",
            "\x1b]7577;pid=5:ti",
            "\x1b[3",
            "\x1bPq",
        ] {
            let mut sc = Scanner::default();
            let bytes = format!("{before}\x1b]7577;{CLEAR}\x07");
            assert_eq!(scan(&mut sc, bytes.as_bytes()), [CLEAR.as_bytes()], "{before:?}");
        }
    }

    #[test]
    fn cancelled_ones_are_dropped_and_the_next_is_seen() {
        for cancel in ["\x18", "\x1a", "\x1b", "\x1b[m"] {
            let mut sc = Scanner::default();
            assert!(scan(&mut sc, format!("\x1b]7577;a{cancel}b\x07").as_bytes()).is_empty(), "{cancel:?}");
            assert_eq!(scan(&mut sc, b"\x1b]7577;c\x1b\\"), [b"c"], "{cancel:?}");
        }
    }

    #[test]
    fn only_7577_is_seen() {
        for other in ["\x1b]7501;a", "\x1b]7577", "\x1b]75770;a", "\x1b]17577;a", "]7577;a", "\x1b]"] {
            assert!(scan(&mut Scanner::default(), format!("{other}\x07").as_bytes()).is_empty(), "{other:?}");
        }
    }

    #[test]
    fn eight_kilobytes_and_not_one_more() {
        for end in ["\x07", "\x1b\\"] {
            let fits = MAX_SEQUENCE - "\x1b]7577;".len() - end.len();
            let mut sc = Scanner::default();
            let seq = |n: usize| format!("\x1b]7577;{}{end}", "a".repeat(n)).into_bytes();
            assert_eq!(seq(fits).len(), 8192);
            assert!(scan(&mut sc, &seq(fits)) == [vec![b'a'; fits]]);
            assert!(scan(&mut sc, &seq(fits + 1)).is_empty());
            assert_eq!(scan(&mut sc, &seq(1)), [b"a"]);
        }
    }

    #[test]
    fn one_that_never_ends_is_not_kept() {
        let mut sc = Scanner::default();
        scan(&mut sc, b"\x1b]7577;");
        for _ in 0..100 {
            scan(&mut sc, &[b'a'; 1000]);
        }
        assert!(sc.buf.capacity() <= 2 * MAX_SEQUENCE);
    }

    #[test]
    fn a_question_mark_is_passed_over() {
        let mut sc = Scanner::default();
        assert!(scan(&mut sc, b"\x1b]7577;?\x07\x1b]7577;?\x1b\\").is_empty());
    }

    #[test]
    fn any_bytes_are_survived() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let f = below_root([5]);
        let (mut sc, mut t) = (Scanner::default(), table());
        let (mut fed, mut seen) = (0, 0);
        while fed < 1 << 20 {
            let mut chunk: Vec<u8> = (0..next() % 600).map(|_| next() as u8).collect();
            chunk.extend(b"\x1b]7577;");
            fed += chunk.len();
            sc.feed(&chunk, |b| {
                seen += 1;
                t.report(b, ROOT, NOW, Instant::now(), &f);
            });
        }
        assert!(seen > 100);
        assert!(t.is_empty());
        // With a good mac, so that the pairs are looked at too.
        let some = b"pidtmeargvcwdlnYg=,:=,:=/+-0159\x00\xff";
        for _ in 0..5000 {
            let mut body = format!("pid=5:time={NOW}:").into_bytes();
            body.extend((0..next() % 40).map(|_| some[next() as usize % some.len()]));
            let mac = Sha256::new().chain_update(&body).chain_update(format!(":{TOKEN}")).finalize();
            body.extend(format!(":mac={mac:x}").bytes());
            t.report(&body, ROOT, NOW, Instant::now(), &f);
        }
    }

    #[test]
    fn the_ancestor_is_chosen() {
        let mut f = below_root([10]);
        f.add(11, 10);
        f.add(12, 11);
        let mut t = table();
        assert!(run(&mut t, &f, 12, "inner"));
        assert!(run(&mut t, &f, 10, "outer"));
        assert!(!run(&mut t, &f, 12, "later"));
        assert_eq!(argv(&t), ["outer"]);
        // The terminal's own process is above them all.
        assert!(run(&mut t, &f, ROOT, "root"));
        assert!(!run(&mut t, &f, 10, "again"));
        assert_eq!(argv(&t), ["root"]);
        assert!(say(&mut t, &f, ROOT, "clear=1"));
        assert_eq!(argv(&t), ["again"]);
    }

    #[test]
    fn without_one_the_last_is() {
        let f = below_root([10, 11]);
        let mut t = table();
        assert!(run(&mut t, &f, 11, "a"));
        assert!(run(&mut t, &f, 10, "b"));
        assert_eq!(argv(&t), ["b"]);
        assert!(run(&mut t, &f, 11, "c"));
        assert_eq!(argv(&t), ["c"]);
        assert!(say(&mut t, &f, 11, "clear=1"));
        assert_eq!(argv(&t), ["b"]);
    }

    #[test]
    fn an_older_time_is_not_taken() {
        let f = below_root([5, 6]);
        let mut t = table();
        assert!(say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="));
        assert!(!say_at(&mut t, &f, 5, NOW - 11, "argv=Yg=="));
        assert!(!say_at(&mut t, &f, 5, NOW - 11, "clear=1"));
        assert_eq!(argv(&t), ["a"]);
        // The same second is fine, and so is an older one of another process.
        assert!(say_at(&mut t, &f, 5, NOW - 10, "argv=Yg=="));
        assert!(say_at(&mut t, &f, 6, NOW - 20, "argv=Yw=="));
        assert_eq!(argv(&t), ["c"]);
    }

    #[test]
    fn a_replay_after_the_clear_is_not_taken() {
        let f = below_root([5]);
        let mut t = table();
        assert!(say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="));
        assert!(say_at(&mut t, &f, 5, NOW - 5, "clear=1"));
        assert!(!say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="));
        assert!(t.is_empty());
        assert!(say_at(&mut t, &f, 5, NOW - 5, "argv=Yg=="));
    }

    #[test]
    fn a_replay_after_a_refusal_is_not_taken() {
        let f = below_root([5]);
        let mut others = below_root([5]);
        others.0.get_mut(&5).unwrap().uid = 0;
        // Refused for its form, and for whose process it is.
        for (then, rest) in [(&f, "argv=Yg==:need=later"), (&others, "argv=Yg==")] {
            let mut t = table();
            assert!(say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="));
            assert!(say_at(&mut t, then, 5, NOW - 5, rest));
            assert!(!say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="), "{rest}");
            assert!(t.is_empty(), "{rest}");
            assert!(say_at(&mut t, &f, 5, NOW - 5, "argv=Yg=="), "{rest}");
        }
    }

    #[test]
    fn a_bad_report_of_another_time_leaves_the_record() {
        let f = below_root([5]);
        let nobody = below_root([]);
        for (then, rest) in [(&f, "argv="), (&nobody, "argv=Yg==")] {
            let mut t = table();
            assert!(say_at(&mut t, &f, 5, NOW - 10, "argv=YQ=="));
            for time in [NOW - 61, NOW + 61, NOW - 11] {
                assert!(!say_at(&mut t, then, 5, time, rest), "{rest} {time}");
                assert_eq!(argv(&t), ["a"], "{rest} {time}");
            }
            assert_eq!(t.times, BTreeMap::from([(5, NOW - 10)]));
        }
    }

    #[test]
    fn times_do_not_pile_up() {
        // Most of the pids are not there: their reports are refused, and their times noted.
        let f = below_root([10, 11]);
        let mut t = table();
        assert!(say_at(&mut t, &f, 10, NOW - 1, "argv=YQ=="));
        for pid in 11..2010 {
            say(&mut t, &f, pid, "clear=1");
        }
        assert_eq!(t.times.len(), MAX_TIMES);
        // The oldest go first, but not that of a record, nor the one just noted.
        assert_eq!(t.times.get(&10), Some(&(NOW - 1)));
        say_at(&mut t, &f, 3000, NOW - 2, "clear=1");
        assert_eq!((t.times.len(), t.times.get(&3000)), (MAX_TIMES, Some(&(NOW - 2))));
        let later = NOW + WINDOW + 1;
        let body = signed(&format!("pid=11:time={later}:clear=1"), TOKEN);
        t.report(body.as_bytes(), ROOT, later, Instant::now(), &f);
        assert_eq!(t.times, BTreeMap::from([(11, later)]));
    }

    #[test]
    fn a_reused_pid_is_another_process() {
        let mut f = below_root([10]);
        let t0 = Instant::now();
        let mut t = table();
        assert!(run(&mut t, &f, 10, "old"));
        // 10 is now another process: the record is not of the one above 11.
        f.0.get_mut(&10).unwrap().start += 1;
        f.add(11, 10);
        assert!(run(&mut t, &f, 11, "inner"));
        assert_eq!(argv(&t), ["inner"]);
        // Nor does the new one keep it.
        t.sweep(t0, &f);
        assert!(t.records.contains_key(&10));
        t.sweep(t0 + GONE, &f);
        assert!(!t.records.contains_key(&10));
        // A record of its own does count.
        assert!(run(&mut t, &f, 10, "new"));
        assert!(!run(&mut t, &f, 11, "again"));
        assert_eq!(argv(&t), ["new"]);
    }

    #[test]
    fn another_users_process_is_refused() {
        let mut f = below_root([5]);
        let mut t = table();
        assert!(run(&mut t, &f, 5, "a"));
        f.0.get_mut(&5).unwrap().uid = 0;
        assert!(run(&mut t, &f, 5, "b"));
        assert!(t.is_empty());
    }

    #[test]
    fn a_process_outside_the_terminal_is_refused() {
        let mut f = below_root([]);
        f.add(1, 0);
        f.add(5, 1);
        f.add(6, 7); // its parent may not be looked at
        f.add(8, 9);
        f.add(9, 8);
        let mut t = table();
        for pid in [1, 5, 6, 8, 99] {
            assert!(!run(&mut t, &f, pid, "a"), "{pid}");
        }
        assert!(t.is_empty());
    }

    #[test]
    fn a_chain_too_long_is_refused() {
        // 100 is one step from the root, 227 is 128 steps.
        let mut f = below_root([100]);
        for pid in 101..=228 {
            f.add(pid, pid - 1);
        }
        let mut t = table();
        assert!(!run(&mut t, &f, 228, "a"));
        assert!(t.is_empty());
        assert!(run(&mut t, &f, 227, "a"));
    }

    #[test]
    fn the_257th_is_not_taken() {
        let f = below_root(10..300);
        let mut t = table();
        for pid in 10..266 {
            assert!(run(&mut t, &f, pid, &format!("p{pid}")));
        }
        assert!(!run(&mut t, &f, 266, "more"));
        assert_eq!((t.records.len(), argv(&t)), (256, vec!["p265"]));
        // Those that have one go on, and a place that is free again is given.
        assert!(run(&mut t, &f, 10, "new"));
        assert!(say(&mut t, &f, 10, "clear=1"));
        assert!(run(&mut t, &f, 266, "more"));
        assert_eq!(argv(&t), ["more"]);
    }

    #[test]
    fn gone_for_two_seconds() {
        let f = below_root([5]);
        let nobody = below_root([]);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut t = table();
        run(&mut t, &f, 5, "a");
        assert!(!t.sweep(ms(0), &nobody));
        assert!(!t.sweep(ms(1900), &nobody));
        // Back in between: counted anew.
        assert!(!t.sweep(ms(1950), &f));
        assert!(!t.sweep(ms(2100), &nobody));
        assert!(!t.sweep(ms(4000), &nobody));
        assert_eq!(argv(&t), ["a"]);
        assert!(t.sweep(ms(4100), &nobody));
        assert!(t.is_empty());
    }

    #[test]
    fn a_restored_command_that_dies_at_once_clears_all() {
        let both = below_root([5, 6]);
        let second = below_root([6]);
        // When the first is found gone, whether the terminal was restored, and whether all go at once.
        for (secs, restored, all) in [(1, true, true), (9, true, true), (10, true, false), (1, false, false)] {
            let t0 = Instant::now();
            let mut t = table();
            if restored {
                t.restored();
            }
            for pid in [5, 6] {
                let body = signed(&format!("pid={pid}:time={NOW}:argv=Yg=="), TOKEN);
                t.report(body.as_bytes(), ROOT, NOW, t0, &both);
            }
            assert!(!t.sweep(t0, &both));
            assert_eq!(t.sweep(t0 + Duration::from_secs(secs), &second), all, "{secs} {restored}");
            assert_eq!(t.is_empty(), all, "{secs} {restored}");
        }
    }

    #[test]
    fn only_the_first_of_a_restored_terminal_counts() {
        let both = below_root([5, 6]);
        let first = below_root([5]);
        let t0 = Instant::now();
        let mut t = table();
        t.restored();
        for pid in [5, 6] {
            run(&mut t, &both, pid, &format!("p{pid}"));
        }
        assert!(!t.sweep(t0 + Duration::from_secs(1), &first));
        assert!(t.sweep(t0 + Duration::from_secs(3), &first));
        assert_eq!(argv(&t), ["p5"]);
    }

    #[test]
    fn a_first_that_took_its_record_back_takes_no_other_along() {
        let all = below_root([5, 6, 7]);
        let last = below_root([7]);
        // Who takes the record back before 5 and 6 end, and whether that of 7 is left.
        for (pid, left) in [(5, true), (6, false)] {
            let t0 = Instant::now();
            let mut t = table();
            t.restored();
            run(&mut t, &all, 5, "first");
            run(&mut t, &all, 6, "second");
            say(&mut t, &all, pid, "clear=1");
            run(&mut t, &all, 7, "last");
            t.sweep(t0 + Duration::from_secs(1), &last);
            assert_eq!(t.choice().is_some(), left, "{pid}");
        }
    }

    #[test]
    fn a_first_that_was_refused_is_still_looked_after() {
        let both = below_root([5, 6]);
        let second = below_root([6]);
        let t0 = Instant::now();
        let mut t = table();
        assert!(!t.to_sweep());
        t.restored();
        run(&mut t, &both, 5, "first");
        say(&mut t, &both, 5, "argv=");
        assert!(t.is_empty() && t.to_sweep());
        t.sweep(t0 + Duration::from_secs(1), &second);
        assert!(!t.to_sweep());
        run(&mut t, &both, 6, "next");
        t.sweep(t0 + Duration::from_secs(2), &second);
        assert_eq!(argv(&t), ["next"]);
    }

    #[test]
    fn a_token_is_never_printed() {
        let (a, b) = (Token::new().unwrap(), Token::new().unwrap());
        assert_eq!(format!("{a:?}"), "Token(..)");
        assert_ne!(a.as_str(), b.as_str());
        assert_eq!(a.as_str().len(), 43);
        assert!(a.as_str().bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')));
    }
}
