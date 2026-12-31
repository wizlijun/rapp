//! Keeps the timeline of a terminal (`hist`): what the user sent, and the screen each time the program stopped.
//!
//! Whoever handles keys or output only puts a small note into a queue, and drops it when there is no place ([`Tap`]). A thread
//! takes the notes out, looks at the screen and writes the file; what is to be done and when is up to [`Recorder`]. So a slow
//! disk holds up nobody.

use super::hist::{self, Line, Log, Src};
use super::mask::unkept::{self, Unkept};
use super::ps::Ps;
use super::resume::{self, Asked};
use super::{convo, mask, saved, Shared};
use crate::config;
use std::future::Future;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

/// How many notes may wait for the thread, and how many lines for a stop.
const QUEUE: usize = 256;
/// The most that is kept of a sent text, in bytes.
const MAX_TEXT: usize = unkept::MAX_LINE;
/// The most that is kept of what the terminal was for, and of a program's name, in characters.
const MAX_WORDS: usize = 80;
/// The screen of a stop is taken once there was no output for so long.
const QUIET: Duration = Duration::from_millis(300);
/// ... or so long after the program stopped. Between two stops that are written is as much.
const MAX_WAIT: Duration = Duration::from_secs(1);
/// How often the thread looks whether the timeline is switched on.
const LOOK: Duration = Duration::from_secs(1);
/// How often it looks for output while a screen is to settle.
const PEEK: Duration = Duration::from_millis(50);
const THREAD: &str = "timeline";

type Shot = fn(Vec<(String, bool)>, usize, &Unkept) -> (String, bool);

/// Something that happened, and the Unix second it did.
#[derive(Debug, Clone, PartialEq)]
pub struct Note {
    pub at: u64,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    /// A text was sent; none when nothing of it can be kept. `cut`: that is not all of it.
    Text { text: Option<String>, cut: bool },
    /// So was this one, which may be a command for the shell, and hold a secret. `rest`: there is something before it in its line,
    /// so it cannot be looked at alone, and nothing of it is kept; `cut`: the same, as it is too long.
    Ahead { line: String, rest: bool, cut: bool },
    /// The shell runs this line, which may hold a secret. `before`: it did so before the status told last.
    Cmd { line: String, before: bool },
    /// Something was typed.
    Keys,
    /// This program is in front.
    Prog(String),
    /// The program has this status now.
    State(Option<State>),
    /// The program showed which conversation it is in.
    Convo(saved::Convo),
    /// A name rApp gave the conversation did not take (boot-resume spec §4.1): neither it nor the conversation is known, and one
    /// may be given again.
    Untag,
    /// A report of the program was dropped, or a part of it, or its question ended otherwise ([`super::ps::PsLost`]).
    PsLost { why: String, state: Option<String> },
}

/// What a stop needs of a [`Ps`].
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub state: String,
    pub kind: Option<String>,
    pub app: Option<String>,
    pub seq: u64,
    /// The `seq` its question began with.
    pub asked: u64,
}

impl State {
    fn of(p: &Ps) -> State {
        State { state: p.state.clone(), kind: p.kind.clone(), app: p.app.clone(), seq: p.seq, asked: p.asked.unwrap_or(p.seq) }
    }
}

/// Where what happens in a terminal is told. Nothing here waits, and all of it does nothing while the timeline is switched off.
pub struct Tap {
    on: AtomicBool,
    /// The terminal has ended.
    closed: AtomicBool,
    notes: mpsc::Sender<Note>,
    /// How many notes there was no place for.
    lost: Arc<AtomicU64>,
    /// Typing was told since the program last stopped.
    keyed: AtomicBool,
    /// Not through the queue, which may be full.
    ctl: mpsc::UnboundedSender<Ctl>,
}

/// What a [`Tap`] has the thread do beside the notes.
enum Ctl {
    End(End),
    /// Take all the notes that are in the queue, then say so.
    Sync(oneshot::Sender<()>),
}

/// The last line, and who waits for it.
struct End {
    line: Line,
    /// Comes, or is dropped, when the disk may be waited for.
    sync: oneshot::Receiver<()>,
    done: oneshot::Sender<()>,
}

/// The thread's side of a [`Tap`].
struct Inbox {
    notes: mpsc::Receiver<Note>,
    lost: Arc<AtomicU64>,
    ctl: mpsc::UnboundedReceiver<Ctl>,
}

impl Tap {
    fn new() -> (Tap, Inbox) {
        let (notes, notes_rx) = mpsc::channel(QUEUE);
        let (ctl, ctl_rx) = mpsc::unbounded_channel();
        let lost = Arc::new(AtomicU64::new(0));
        let tap = Tap { on: AtomicBool::new(true), closed: AtomicBool::new(false), notes, lost: lost.clone(), keyed: AtomicBool::new(false), ctl };
        (tap, Inbox { notes: notes_rx, lost, ctl: ctl_rx })
    }

    pub fn switch(&self, on: bool) {
        // The stops while it was off were not told: the next key is of interest again.
        self.keyed.store(false, Ordering::Relaxed);
        self.on.store(on, Ordering::Release);
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire) && !self.closed.load(Ordering::Acquire)
    }

    fn put(&self, what: What) {
        if let Err(mpsc::error::TrySendError::Full(_)) = self.notes.try_send(Note { at: unix_now(), what }) {
            self.lost.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// `t` is sent to the program. Not for what it does not show ([`Shared::hides_input`]).
    pub fn text(&self, t: &str) {
        if self.is_on() {
            let kept = head(t);
            self.put(What::Text { text: kept.map(Into::into), cut: kept != Some(t) });
        }
    }

    /// [`Tap::text`] for what may be the shell's next command: of one that may hold a secret no words are kept. Nor of the `rest`
    /// of a line.
    pub fn ahead(&self, t: &str, rest: bool) {
        if self.is_on() {
            self.put(What::Ahead { line: unkept::short(t), rest, cut: !rest && t.len() > MAX_TEXT });
        }
    }

    /// The shell reports that it runs the line `raw`.
    pub fn cmd(&self, raw: &str) {
        self.ran(raw, false);
    }

    /// [`Tap::cmd`] for a run that was reported before the status that [`Tap::state`] told last.
    pub fn cmd_before(&self, raw: &str) {
        self.ran(raw, true);
    }

    fn ran(&self, raw: &str, before: bool) {
        if self.is_on() {
            self.put(What::Cmd { line: unkept::short(raw), before });
        }
    }

    /// Whether typing is of interest: only the first key after each stop is.
    pub fn wants_keys(&self) -> bool {
        self.is_on() && !self.keyed.load(Ordering::Relaxed)
    }

    /// Something is typed. As for [`Tap::text`], not what is not shown.
    pub fn keys(&self) {
        // Marked before it is put, and also when there is no place: the next key would only be lost as well.
        if self.is_on() && !self.keyed.swap(true, Ordering::AcqRel) {
            self.put(What::Keys);
        }
    }

    /// `p` is in front.
    pub fn prog(&self, p: Option<&str>) {
        if let Some(p) = p.filter(|_| self.is_on()) {
            self.put(What::Prog(p.chars().take(MAX_WORDS).collect()));
        }
    }

    /// The program shows that it is in the conversation `c`.
    pub fn convo(&self, c: saved::Convo) {
        if self.is_on() {
            self.put(What::Convo(c));
        }
    }

    /// What the program reported was lost, or its question ended otherwise ([`What::PsLost`]).
    pub fn ps_lost(&self, why: &str, state: Option<&str>) {
        if self.is_on() {
            self.put(What::PsLost { why: why.into(), state: state.map(Into::into) });
        }
    }

    /// The name rApp just sent the program for its conversation did not take ([`What::Untag`]).
    pub fn untag(&self) {
        if self.is_on() {
            self.put(What::Untag);
        }
    }

    /// The program's status is `ps` now.
    pub fn state(&self, ps: Option<&Ps>) {
        if !self.is_on() {
            return;
        }
        self.put(What::State(ps.map(State::of)));
        // Only now: a key told in between would be in the queue before the status, and the next one not be told. Each status
        // has its first key told, also `working`: typed then, it is no answer to a question any more.
        self.keyed.store(false, Ordering::Release);
    }

    /// The terminal ends: what was told before this call is written, then `end`, and nothing after it. The future has all that
    /// put on the disk, and waits for it up to `wait`. Not before it is awaited: while the disk is busy with that, others wait who
    /// only write, as for the snapshot.
    pub fn close(&self, end: Line, wait: Duration) -> impl Future<Output = ()> {
        let (go, sync) = oneshot::channel();
        let (done, synced) = oneshot::channel();
        let on = self.is_on();
        self.closed.store(true, Ordering::Release);
        let told = on && self.ctl.send(Ctl::End(End { line: end, sync, done })).is_ok();
        async move {
            let _ = go.send(());
            if told {
                let _ = tokio::time::timeout(wait, synced).await;
            }
        }
    }

    /// The future has the thread take all that was told before this call, and waits for that up to `wait`: what it found, as
    /// [`Shared::convo`], is then up to date. At once while it is switched off.
    pub fn sync(&self, wait: Duration) -> impl Future<Output = ()> {
        let (done, synced) = oneshot::channel();
        let told = self.is_on() && self.ctl.send(Ctl::Sync(done)).is_ok();
        async move {
            if told {
                let _ = tokio::time::timeout(wait, synced).await;
            }
        }
    }
}

/// Whether something in the command line `raw` is not kept: all of it, or what is set before the command. Not the handle of a
/// conversation, which is no secret: it would have all of the line be taken for one.
fn leaves_out(raw: &str) -> bool {
    let raw = resume::split_convo(raw).0;
    let raw = raw.as_str();
    match saved::clean_cmd(raw).0 {
        Some(kept) => raw.trim().strip_suffix(kept.as_str()).is_none_or(|before| before.contains('=')),
        None => true,
    }
}

/// What is kept of the command line `raw`: nothing if it may hold a secret.
fn clean(raw: &str) -> Option<String> {
    saved::clean_cmd(raw).0.map(|c| mask::mask(&c))
}

/// What is kept of the text `t`: a longer one up to its last blank in [`MAX_TEXT`], as half a word may be half a secret,
/// which could not be told any more. None when there is no blank.
fn head(t: &str) -> Option<&str> {
    if t.len() <= MAX_TEXT {
        return Some(t);
    }
    let mut end = MAX_TEXT;
    while !t.is_char_boundary(end) {
        end -= 1;
    }
    if !t[end..].starts_with(char::is_whitespace) {
        end = t[..end].rfind(char::is_whitespace)?;
    }
    Some(t[..end].trim_end()).filter(|t| !t.is_empty())
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// What the thread is to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    /// This command line, or the `rest` of one, is not kept ([`Unkept::add`]): nor is it to be in a screen that is written from
    /// now on.
    Unkept { line: String, rest: bool },
    /// Take the screen. It is the text of the next [`Line::Stop`], unless it is taken again before that.
    Shoot,
    Write(Line),
    /// The terminal is for this ([`Snapshot::first`](super::saved::Snapshot::first)).
    First(Option<String>),
    /// The handle of the conversation is this now ([`Shared::convo`]).
    Convo(convo::Now),
}

/// Makes the lines of a timeline from the notes. It knows no clock and no thread: `now` is the time since some start.
pub struct Recorder {
    prog: Option<String>,
    was: Option<State>,
    /// A stop whose screen is still to be taken, and when it was.
    stop: Option<(Line, Duration)>,
    /// The lines that come behind it, and did not hurry that.
    behind: Vec<Line>,
    /// The last output.
    output: Duration,
    /// A stop that waits to be written, as there may be a newer one, and the lines around it, in order.
    held: Vec<Line>,
    /// When `held` is written.
    until: Duration,
    /// The last stop was written.
    last: Option<Duration>,
    /// Typing was written since the last stop.
    keyed: bool,
    /// The next input says what the terminal is for.
    wants_first: bool,
    /// The line that was typed ahead last, as far as it is known.
    ahead: String,
    lost: u64,
    /// Which conversation the program is in, and what was said of that last.
    convo: convo::Track,
    told: convo::Now,
    /// Notes were lost, and some told before them may still come: what the lost ones said is not known until those are in.
    blind: bool,
}

impl Recorder {
    /// `wants_first`: it is not known yet what the terminal is for. `convo`: the conversation the program is in, as far as that
    /// is known at the start.
    pub fn new(wants_first: bool, convo: Option<saved::Convo>) -> Recorder {
        let convo = convo::Track::new(convo);
        Recorder {
            prog: None,
            was: None,
            stop: None,
            behind: Vec::new(),
            output: Duration::ZERO,
            held: Vec::new(),
            until: Duration::ZERO,
            last: None,
            keyed: false,
            wants_first,
            ahead: String::new(),
            lost: 0,
            told: convo.now(),
            convo,
            blind: false,
        }
    }

    pub fn on(&mut self, n: Note, now: Duration) -> Vec<Act> {
        let (mut acts, at) = (self.unkept(&n.what), n.at);
        self.follow(&n.what);
        match n.what {
            What::Text { text, cut } => {
                let text = text.map(|t| mask::mask(&t));
                if let Some(t) = &text {
                    if !self.starts_over(t, &mut acts) {
                        self.first(t, &mut acts);
                    }
                }
                self.line(Line::In { at, src: Src::Text, text, cut }, now, &mut acts);
            }
            What::Ahead { line, rest, cut } => {
                let line = if rest { "" } else { line.trim_end() };
                let text = if self.starts_over(line, &mut acts) { clean(line) } else { self.command(line, &mut acts) };
                self.line(Line::In { at, src: Src::Text, text, cut }, now, &mut acts);
            }
            What::Cmd { line, before } => {
                let text = self.command(&line, &mut acts);
                let l = Line::In { at, src: Src::Cmd, text, cut: false };
                if before {
                    self.next(l, &mut acts);
                } else {
                    self.line(l, now, &mut acts);
                }
            }
            What::Keys if self.keyed => {}
            What::Keys => {
                self.keyed = true;
                self.line(Line::In { at, src: Src::Keys, text: None, cut: false }, now, &mut acts);
            }
            What::Prog(p) if self.prog.as_ref() == Some(&p) => {}
            What::Prog(prog) => {
                self.prog = Some(prog.clone());
                let l = Line::Prog { at, prog };
                // It says nothing about the screen: the program that stopped may only have been noticed now.
                if self.stop.is_none() {
                    self.next(l, &mut acts);
                } else if self.has_place() {
                    self.behind.push(l);
                }
            }
            What::State(s) => self.state(at, s, now, &mut acts),
            What::PsLost { why, state } => {
                let l = Line::PsLost { at, why, state, prog: self.prog.clone() };
                // Nothing about the screen either.
                if self.stop.is_none() {
                    self.next(l, &mut acts);
                } else if self.has_place() {
                    self.behind.push(l);
                }
            }
            What::Convo(_) | What::Untag => {}
        }
        self.write_held(now, &mut acts);
        acts.append(&mut self.tell());
        acts
    }

    /// What `what` says of the conversation the program is in. From the text as it was sent: the words of a command are only
    /// looked at, not kept.
    fn follow(&mut self, what: &What) {
        match what {
            What::Text { text: Some(t), .. } => self.convo.text(t),
            // In a program that reads lines, that is how a text to it is told. What is behind something in its line is no command.
            What::Ahead { line, rest: false, .. } => self.convo.text(line),
            What::Cmd { line, .. } => self.convo.cmd(line),
            What::Keys => self.convo.keys(self.was.as_ref().map(|w| w.state.as_str())),
            What::Convo(c) => self.convo.seen(c.clone()),
            What::Untag => self.convo.untag(),
            _ => {}
        }
        // Lost notes are newer than all that were in the queue: none of those may give back what they may have voided.
        if self.blind {
            self.convo.blind();
        }
    }

    /// No note waits any more: those that were lost are behind all that came. What is known now is said, if that is news.
    pub fn caught_up(&mut self) -> Vec<Act> {
        self.blind = false;
        self.tell()
    }

    /// [`Act::Convo`] when the handle is not the one said last.
    fn tell(&mut self) -> Vec<Act> {
        let now = self.convo.now();
        if now == self.told {
            return Vec::new();
        }
        self.told = now.clone();
        vec![Act::Convo(now)]
    }

    /// What of `what` is in no line. Also to be called for a note that comes too late to be written: the screen may show it.
    pub fn unkept(&mut self, what: &What) -> Vec<Act> {
        match what {
            What::Cmd { line, .. } if leaves_out(line) => vec![Act::Unkept { line: line.clone(), rest: false }],
            What::Ahead { line, rest: false, .. } => {
                self.ahead = line.clone();
                let line = line.trim_end();
                if leaves_out(line) { vec![Act::Unkept { line: line.into(), rest: false }] } else { Vec::new() }
            }
            What::Ahead { line, rest: true, .. } => {
                // Behind a backslash the Enter did not end the line.
                let between = if self.ahead.ends_with('\\') { "\n" } else { "" };
                self.ahead = unkept::short(&format!("{}{between}{line}", self.ahead));
                // Alone as well: what it is behind may have been typed, and that is not told.
                vec![Act::Unkept { line: self.ahead.clone(), rest: false }, Act::Unkept { line: line.clone(), rest: true }]
            }
            _ => Vec::new(),
        }
    }

    /// There is new output. Only asked for while it [waits](Recorder::waits) for a screen to settle.
    pub fn output(&mut self, now: Duration) {
        self.output = now;
    }

    pub fn waits(&self) -> bool {
        self.stop.is_some()
    }

    /// `n` notes did not get here, or lines not into the file. Until [`Recorder::caught_up`] the handle is void after each note.
    pub fn lose(&mut self, n: u64) {
        self.lost += n;
        if n > 0 {
            self.blind = true;
            self.convo.blind();
        }
    }

    /// When [`Recorder::tick`] is to be called, if nothing happens before.
    pub fn due(&self) -> Option<Duration> {
        match &self.stop {
            Some((_, since)) => Some((self.output.max(*since) + QUIET).min(*since + MAX_WAIT)),
            None => (!self.held.is_empty()).then_some(self.until),
        }
    }

    pub fn tick(&mut self, now: Duration) -> Vec<Act> {
        let mut acts = Vec::new();
        if self.stop.is_some() && self.due().is_some_and(|d| d <= now) {
            self.shoot(&mut acts);
            // No newer one is in sight.
            self.until = self.last.map_or(now, |l| l + MAX_WAIT);
        }
        self.write_held(now, &mut acts);
        acts
    }

    /// Writes all that waits.
    pub fn flush(&mut self) -> Vec<Act> {
        let mut acts = Vec::new();
        self.shoot(&mut acts);
        for l in std::mem::take(&mut self.held) {
            self.write(l, &mut acts);
        }
        acts
    }

    /// It is switched on again, and the program has the status `now`. What happened in between is not told, and what the terminal
    /// is for stays. Which conversation the program is in is not known any more: that is said in any case, as the thread forgot
    /// it when it was switched off.
    pub fn again(&mut self, now: Option<State>) -> Vec<Act> {
        self.was = now;
        self.keyed = false;
        self.convo.blind();
        self.told = self.convo.now();
        vec![Act::Convo(self.told.clone())]
    }

    /// The terminal ends: all that waits is written, then `end`.
    pub fn finish(&mut self, end: Line) -> Vec<Act> {
        let mut acts = self.flush();
        self.write(end, &mut acts);
        acts
    }

    fn state(&mut self, at: u64, new: Option<State>, now: Duration, acts: &mut Vec<Act>) {
        let was = std::mem::replace(&mut self.was, new);
        let Some(new) = &self.was else { return self.shoot(acts) };
        let before = was.as_ref().map(|w| w.state.as_str());
        let again = before == Some(new.state.as_str());
        let stops = match new.state.as_str() {
            // Another number is another question, or another answer.
            "blocked" | "done" | "error" => !again || was.as_ref().is_some_and(|w| w.asked != new.asked),
            // OpenCode says no more when it has answered.
            "idle" => matches!(before, Some("working" | "blocked")),
            _ => false,
        };
        if again && !stops {
            return;
        }
        let stop = stops.then(|| Line::Stop {
            at,
            state: new.state.clone(),
            kind: new.kind.clone(),
            seq: new.seq,
            prog: new.app.clone().or_else(|| self.prog.clone()),
            text: String::new(),
            cut: false,
        });
        // The screen of the state that is over, before it is gone.
        self.shoot(acts);
        self.write_held(now, acts);
        if let Some(stop) = stop {
            self.keyed = false;
            self.stop = Some((stop, now));
        }
    }

    /// Takes the screen of the stop that waits for it. It takes the place of one that is not written yet.
    fn shoot(&mut self, acts: &mut Vec<Act>) {
        let Some((stop, since)) = self.stop.take() else { return };
        acts.push(Act::Shoot);
        if self.held.is_empty() {
            self.until = self.last.map_or(since, |l| l.max(since)) + MAX_WAIT;
        }
        self.held.retain(|l| !matches!(l, Line::Stop { .. }));
        self.held.push(stop);
        self.held.append(&mut self.behind);
    }

    /// `l` comes next. What it does to the screen is not to be in that of a stop before it.
    fn line(&mut self, l: Line, now: Duration, acts: &mut Vec<Act>) {
        self.shoot(acts);
        self.write_held(now, acts);
        self.next(l, acts);
    }

    /// `l` comes behind the lines that are held, and before a stop that waits for its screen.
    fn next(&mut self, l: Line, acts: &mut Vec<Act>) {
        if self.held.is_empty() {
            self.write(l, acts);
        } else if self.has_place() {
            self.held.push(l);
        }
    }

    /// Whether one more line may wait; if not, it is lost.
    fn has_place(&mut self) -> bool {
        let place = self.held.len() + self.behind.len() < QUEUE;
        self.lost += u64::from(!place);
        place
    }

    /// What is kept of the command line `raw`: nothing if it may hold a secret. It may say what the terminal is for.
    fn command(&mut self, raw: &str, acts: &mut Vec<Act>) -> Option<String> {
        let cmd = saved::clean_cmd(&resume::split_convo(raw).0).0?;
        match resume::asked(&cmd) {
            Asked::Other => self.first(&mask::mask(&cmd), acts),
            Asked::Program(prompt) => self.first(&mask::mask(&prompt.unwrap_or_default()), acts),
        }
        Some(mask::mask(&cmd))
    }

    fn write_held(&mut self, now: Duration, acts: &mut Vec<Act>) {
        // A stop that waits for its screen is newer, and may take the place of the one held.
        if self.held.is_empty() || self.stop.is_some() || now < self.until {
            return;
        }
        self.last = Some(now);
        for l in std::mem::take(&mut self.held) {
            self.write(l, acts);
        }
    }

    fn write(&mut self, l: Line, acts: &mut Vec<Act>) {
        if self.lost > 0 {
            acts.push(Act::Write(Line::Lost { at: l.at(), n: std::mem::take(&mut self.lost) }));
        }
        acts.push(Act::Write(l));
    }

    /// Whether `t` has the program begin a new conversation: what the terminal is for is then said by the next input.
    fn starts_over(&mut self, t: &str, acts: &mut Vec<Act>) -> bool {
        let new = matches!(t.split_whitespace().next(), Some("/clear" | "/new"));
        if new {
            self.wants_first = true;
            acts.push(Act::First(None));
        }
        new
    }

    /// `t`, already masked, is what the terminal is for if that is not known yet. One line of it, without what a terminal would
    /// act on.
    fn first(&mut self, t: &str, acts: &mut Vec<Act>) {
        let words: Vec<&str> = t.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
        if self.wants_first && !words.is_empty() {
            self.wants_first = false;
            acts.push(Act::First(Some(words.join(" ").chars().take(MAX_WORDS).collect())));
        }
    }
}

/// Starts to keep the timeline of `shared`, which is its own ([`Meta::timeline`](super::Meta::timeline)), with the line `start`.
/// `on`: whether it is switched on. If not, nothing is written until it is.
pub fn spawn(shared: Arc<Shared>, dir: PathBuf, start: Line, on: bool) {
    let (tap, inbox) = Tap::new();
    // Before anybody can tell it anything.
    tap.switch(on);
    if shared.tap.set(tap).is_err() {
        return;
    }
    // What a panic says would be shown in the user's window, and may have a piece of the text in it.
    let others = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if std::thread::current().name() != Some(THREAD) {
            others(p);
        }
    }));
    // Without the thread nobody takes the notes, and they are dropped.
    let _ = std::thread::Builder::new().name(THREAD.into()).spawn(move || {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_time().build() {
            rt.block_on(keep(&shared, &dir, start, inbox, hist::shot, on));
        }
    });
}

/// The switch in `term.json`, as the thread saw it last.
struct Switch {
    config: PathBuf,
    on: bool,
    /// When it looked; none before the first time.
    looked: Option<Instant>,
    /// When it last began a look that found it on, and the Unix second of that.
    seen: Option<(Instant, u64)>,
}

impl Switch {
    fn due(&self) -> bool {
        self.looked.is_none_or(|t| t.elapsed() >= LOOK)
    }

    /// A file that cannot be read leaves it as it was.
    fn look(&mut self) {
        let now = (Instant::now(), unix_now());
        self.on = config::load(&self.config).map_or(self.on, |c| c.history);
        self.looked = Some(Instant::now());
        if self.on {
            self.seen = Some(now);
        }
    }

    /// Whether what was told at the Unix second `at` may be written: if it is off now, only up to a second after it was seen on.
    /// When in between it was switched is not known, and the thread may have been held up for long.
    fn covers(&self, at: u64) -> bool {
        self.on || self.seen.is_some_and(|(_, on)| at <= on + LOOK.as_secs())
    }

    /// The same for the screen as it is now; a bit more, as the look that finds it off comes a second later at best.
    fn shows(&self) -> bool {
        self.on || self.seen.is_some_and(|(on, _)| on.elapsed() <= LOOK * 3 / 2)
    }
}

/// `shot` is [`hist::shot`]. `on`: as the [`Tap`] is switched.
async fn keep(shared: &Shared, dir: &Path, start: Line, mut inbox: Inbox, shot: Shot, on: bool) {
    let convo = shared.convo.lock().unwrap_or_else(|e| e.into_inner()).known.clone();
    let mut rec = Recorder::new(shared.first.lock().unwrap_or_else(|e| e.into_inner()).is_none(), convo);
    let mut out = Out { shared, dir, log: None, screen: None, shot, unkept: Unkept::default(), shows: true, lost: inbox.lost.clone() };
    let mut rev = shared.rev.subscribe();
    let t0 = Instant::now();
    let mut switch = Switch { config: config::beside(dir), on, looked: None, seen: None };
    let mut start = Some(start);
    // What the thread woke up for.
    let (mut note, mut tick) = (None, false);
    loop {
        // Before anything is done with that: it may have slept, or waited for the disk, for longer than it was to.
        if switch.due() {
            let was = switch.on;
            switch.look();
            match shared.tap.get().filter(|_| switch.on != was) {
                Some(tap) if switch.on => {
                    let acts = {
                        // Locked, so that the next status is either in here or told.
                        let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
                        tap.switch(true);
                        rec.again(ps.as_ref().map(State::of))
                    };
                    out.all(|| acts);
                    let prog = shared.fg.lock().unwrap_or_else(|e| e.into_inner()).prog.clone();
                    tap.prog(prog.as_deref());
                }
                Some(tap) => {
                    tap.switch(false);
                    // What was told in time is written at once, and nothing later.
                    drain(note.take(), &mut inbox, &mut rec, &mut out, &mut switch, t0);
                    // What comes now is not seen.
                    out.all(|| vec![Act::Convo(convo::Now::default())]);
                }
                None => {}
            }
        }
        if switch.on {
            // Also when it is switched on only later: a timeline has its beginning.
            if let Some(l) = start.take() {
                out.all(|| vec![Act::Write(l)]);
            }
            if let Some(n) = note.take() {
                take(n, &inbox, &mut rec, &mut out, &mut rev, t0);
            }
            if tick {
                if rec.waits() && rev.has_changed().unwrap_or(false) {
                    rev.mark_unchanged();
                    rec.output(t0.elapsed());
                }
                out.all(|| rec.tick(t0.elapsed()));
            }
        }
        // One that was on its way when it was switched off.
        (note, tick) = (None, false);
        // The output does not wake this thread: the pump would have to do that for each piece, and be slower for it.
        let due = rec.due().map(|d| if rec.waits() { d.min(t0.elapsed() + PEEK) } else { d });
        let look = switch.looked.unwrap_or(t0) + LOOK;
        rec.lose(inbox.lost.swap(0, Ordering::Relaxed));
        // Lost while nothing more comes: it is said all the same.
        if switch.on && inbox.notes.is_empty() {
            out.all(|| rec.caught_up());
        }
        tokio::select! {
            biased;
            ctl = inbox.ctl.recv() => {
                let end = match ctl {
                    None => return,
                    Some(Ctl::Sync(done)) => {
                        if switch.on {
                            rec.lose(inbox.lost.swap(0, Ordering::Relaxed));
                            while let Ok(n) = inbox.notes.try_recv() {
                                take(n, &inbox, &mut rec, &mut out, &mut rev, t0);
                            }
                            out.all(|| rec.caught_up());
                        }
                        let _ = done.send(());
                        continue;
                    }
                    Some(Ctl::End(end)) => end,
                };
                // If not, all that was told in time is written already.
                if switch.on {
                    drain(None, &mut inbox, &mut rec, &mut out, &mut switch, t0);
                    rec.lose(inbox.lost.swap(0, Ordering::Relaxed));
                    out.all(|| rec.caught_up());
                    if switch.covers(end.line.at()) {
                        out.all(|| rec.finish(end.line));
                    }
                }
                let _ = end.sync.await;
                out.sync();
                let _ = end.done.send(());
                return;
            }
            Some(n) = inbox.notes.recv() => note = Some(n),
            _ = tokio::time::sleep_until(t0 + due.unwrap_or_default()), if due.is_some() => tick = true,
            _ = tokio::time::sleep_until(look) => {}
        }
    }
}

/// Has `rec` take the note `n` in; with that, all that was lost before is behind once nothing else waits.
fn take(n: Note, inbox: &Inbox, rec: &mut Recorder, out: &mut Out, rev: &mut tokio::sync::watch::Receiver<u64>, t0: Instant) {
    if !rec.waits() {
        rev.mark_unchanged();
    }
    out.all(|| rec.on(n, t0.elapsed()));
    if inbox.notes.is_empty() {
        out.all(|| rec.caught_up());
    }
}

/// Writes `first`, what else was told until now, and all that waits. While the `switch` is on it is looked at again in between:
/// each line may have to wait for the disk.
fn drain(first: Option<Note>, inbox: &mut Inbox, rec: &mut Recorder, out: &mut Out, switch: &mut Switch, t0: Instant) {
    let mut next = first;
    loop {
        if switch.on && switch.due() {
            switch.look();
        }
        out.shows = switch.shows();
        let Some(n) = next.take().or_else(|| inbox.notes.try_recv().ok()) else { break };
        match switch.covers(n.at) {
            true => out.all(|| rec.on(n, t0.elapsed())),
            false => out.all(|| rec.unkept(&n.what)),
        }
    }
    out.all(|| rec.flush());
    out.shows = true;
}

/// Does what the [`Recorder`] says.
struct Out<'a> {
    shared: &'a Shared,
    dir: &'a Path,
    /// None until it could be opened.
    log: Option<Log>,
    /// The screen taken last, as [`hist::shot`] takes it.
    screen: Option<(Vec<(String, bool)>, usize)>,
    shot: Shot,
    unkept: Unkept,
    /// The screen may be taken; if not, a stop is written without it.
    shows: bool,
    lost: Arc<AtomicU64>,
}

impl Out<'_> {
    /// Does what `acts` gives. Where that panics, on a text nobody thought of, one line is lost, and not the rest of the timeline.
    fn all(&mut self, acts: impl FnOnce() -> Vec<Act>) {
        let lost = self.lost.clone();
        let failed = |_| {
            lost.fetch_add(1, Ordering::Relaxed);
        };
        for a in catch_unwind(AssertUnwindSafe(acts)).map_err(failed).unwrap_or_default() {
            let _ = catch_unwind(AssertUnwindSafe(|| self.act(a))).map_err(failed);
        }
    }

    fn act(&mut self, a: Act) {
        match a {
            Act::Unkept { line, rest } => self.unkept.add(&line, rest),
            Act::Shoot => {
                // All that is done with the emulator locked.
                let shared = self.shared;
                self.screen = self.shows.then(|| shared.emu.lock().unwrap_or_else(|e| e.into_inner()).plain());
            }
            Act::First(f) => {
                *self.shared.first.lock().unwrap_or_else(|e| e.into_inner()) = f;
                self.shared.touch();
            }
            Act::Convo(c) => {
                *self.shared.convo.lock().unwrap_or_else(|e| e.into_inner()) = c;
                self.shared.touch();
            }
            Act::Write(mut l) => {
                if let Line::Stop { text, cut, .. } = &mut l {
                    (*text, *cut) = self.screen.take().map(|(rows, above)| (self.shot)(rows, above, &self.unkept)).unwrap_or_default();
                }
                if self.add(&l).is_err() {
                    // A later line tells, if one can be written.
                    self.lost.fetch_add(if let Line::Lost { n, .. } = l { n } else { 1 }, Ordering::Relaxed);
                }
            }
        }
    }

    fn add(&mut self, l: &Line) -> std::io::Result<()> {
        let log = match &mut self.log {
            Some(log) => log,
            none => none.insert(Log::open(self.dir, &self.shared.meta.key)?),
        };
        #[cfg(feature = "slow-hist")]
        stall();
        log.add(l)
    }

    fn sync(&mut self) {
        if let Some(log) = &mut self.log {
            let _ = log.sync();
        }
    }
}

/// Waits `RAPP_HIST_SLOW_MS` milliseconds, as for a disk that is slow (F4 in `tests/perf.rs`).
#[cfg(feature = "slow-hist")]
fn stall() {
    let ms = std::env::var("RAPP_HIST_SLOW_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    std::thread::sleep(Duration::from_millis(ms));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What happens in a test.
    enum Ev {
        Is(What),
        Output,
    }
    use Ev::{Is, Output};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn state(state: &str, seq: u64) -> Ev {
        Is(What::State(Some(State { state: state.into(), kind: None, app: None, seq, asked: seq })))
    }

    fn text(t: &str) -> Ev {
        Is(What::Text { text: Some(t.into()), cut: false })
    }

    fn cmd(c: &str) -> Ev {
        Is(What::Cmd { line: c.into(), before: false })
    }

    fn prog(p: &str) -> Ev {
        Is(What::Prog(p.into()))
    }

    /// What `rec` does, and at which millisecond, when `events` happen at theirs, and for 5 seconds after that.
    fn play(rec: &mut Recorder, events: impl IntoIterator<Item = (u64, Ev)>) -> Vec<(u64, Act)> {
        let mut done = Vec::new();
        let ticks = |rec: &mut Recorder, to: Duration, done: &mut Vec<(u64, Act)>| {
            while let Some(d) = rec.due().filter(|d| *d <= to) {
                let acts = rec.tick(d);
                assert_ne!(rec.due(), Some(d), "it would be called for ever");
                done.extend(acts.into_iter().map(|a| (d.as_millis() as u64, a)));
            }
        };
        let mut end = 0;
        for (t, e) in events {
            // What happens at the very moment goes first, as the notes do.
            ticks(rec, ms(t).saturating_sub(Duration::from_nanos(1)), &mut done);
            match e {
                Is(what) => done.extend(rec.on(Note { at: 1000 + t / 1000, what }, ms(t)).into_iter().map(|a| (t, a))),
                Output => rec.output(ms(t)),
            }
            end = t;
        }
        ticks(rec, ms(end + 5000), &mut done);
        done
    }

    fn played(events: impl IntoIterator<Item = (u64, Ev)>) -> Vec<(u64, Act)> {
        play(&mut Recorder::new(false, None), events)
    }

    /// When the screen was taken.
    fn shots(done: &[(u64, Act)]) -> Vec<u64> {
        done.iter().filter(|(_, a)| *a == Act::Shoot).map(|(t, _)| *t).collect()
    }

    /// The lines in short, with when they were written.
    fn lines(done: &[(u64, Act)]) -> Vec<(u64, String)> {
        let short = |l: &Line| match l {
            Line::Stop { state, seq, .. } => format!("{state} {seq}"),
            Line::In { src, text, .. } => format!("{src:?} {}", text.as_deref().unwrap_or("-")),
            Line::Prog { prog, .. } => format!("prog {prog}"),
            Line::Lost { n, .. } => format!("lost {n}"),
            l => format!("{l:?}"),
        };
        done.iter().filter_map(|(t, a)| if let Act::Write(l) = a { Some((*t, short(l))) } else { None }).collect()
    }

    /// The lines alone.
    fn said(done: &[(u64, Act)]) -> Vec<String> {
        lines(done).into_iter().map(|(_, l)| l).collect()
    }

    /// What the terminal was said to be for.
    fn firsts(events: impl IntoIterator<Item = Ev>) -> Vec<Option<String>> {
        let done = play(&mut Recorder::new(true, None), events.into_iter().enumerate().map(|(i, e)| (i as u64 * 10, e)));
        done.into_iter().filter_map(|(_, a)| if let Act::First(f) = a { Some(f) } else { None }).collect()
    }

    #[test]
    fn a_screen_is_taken_when_the_output_has_settled() {
        let done = played([(0, state("working", 1)), (1000, state("done", 2))]);
        assert_eq!((shots(&done), lines(&done)), (vec![1300], vec![(1300, "done 2".into())]));
        let done = played([(0, state("working", 1)), (1000, state("done", 2)), (1100, Output), (1350, Output)]);
        assert_eq!((shots(&done), lines(&done)), (vec![1650], vec![(1650, "done 2".into())]));
    }

    #[test]
    fn output_without_end_is_waited_for_a_second() {
        let busy = (1..60).map(|i| (i * 50, Output));
        let done = played([(0, state("done", 2))].into_iter().chain(busy));
        assert_eq!((shots(&done), lines(&done)), (vec![1000], vec![(1000, "done 2".into())]));
    }

    #[test]
    fn a_new_state_takes_the_screen_of_the_old_one_at_once() {
        for next in [state("working", 3), Is(What::State(None))] {
            let done = played([(0, state("blocked", 2)), (120, next)]);
            assert_eq!((shots(&done), said(&done)), (vec![120], vec!["blocked 2".to_string()]));
        }
    }

    #[test]
    fn what_counts_as_a_stop() {
        let stops = |states: &[&str]| {
            let events = states.iter().enumerate().map(|(i, s)| (i as u64 * 3000, state(s, i as u64 + 1)));
            said(&played(events))
        };
        assert_eq!(stops(&["working", "done"]), ["done 2"]);
        assert_eq!(stops(&["working", "blocked", "working", "error"]), ["blocked 2", "error 4"]);
        assert_eq!(stops(&["working", "idle"]), ["idle 2"]);
        assert_eq!(stops(&["blocked", "idle"]), ["blocked 1", "idle 2"]);
        // Two questions one after the other.
        assert_eq!(stops(&["blocked", "blocked"]), ["blocked 1", "blocked 2"]);
        for none in [&["idle"][..], &["working"], &["working", "working"], &["idle", "working"]] {
            assert_eq!(stops(none), [""; 0], "{none:?}");
        }
        assert_eq!(stops(&["done", "idle"]), ["done 1"]);
        assert_eq!(stops(&["error", "idle", "idle"]), ["error 1"]);
    }

    #[test]
    fn one_number_is_one_stop() {
        assert_eq!(said(&played([(0, state("done", 2)), (100, state("done", 2)), (2000, state("done", 2))])), ["done 2"]);
        // What OpenCode's "Always allow" would allow has a number of its own, and is the same question.
        let scope = State { state: "blocked".into(), kind: None, app: None, seq: 3, asked: 2 };
        let done = played([(0, state("blocked", 2)), (100, Is(What::State(Some(scope))))]);
        assert_eq!((shots(&done), said(&done)), (vec![300], vec!["blocked 2".to_string()]));
    }

    #[test]
    fn a_stop_says_what_stopped() {
        let of = |app: Option<&str>| {
            let s = State { state: "blocked".into(), kind: Some("permission".into()), app: app.map(Into::into), seq: 2, asked: 2 };
            played([(0, prog("zsh")), (1500, Is(What::State(Some(s))))]).pop().unwrap().1
        };
        let want = |prog: &str| {
            let (state, kind, prog) = ("blocked".into(), Some("permission".into()), Some(prog.into()));
            Act::Write(Line::Stop { at: 1001, state, kind, seq: 2, prog, text: String::new(), cut: false })
        };
        assert_eq!((of(None), of(Some("claude"))), (want("zsh"), want("claude")));
    }

    #[test]
    fn what_was_lost_is_a_line_of_its_own() {
        let lost = Is(What::PsLost { why: "msg".into(), state: Some("blocked".into()) });
        let acts = played([(0, prog("agy")), (1500, lost)]);
        let want = Act::Write(Line::PsLost { at: 1001, why: "msg".into(), state: Some("blocked".into()), prog: Some("agy".into()) });
        assert!(acts.iter().any(|(_, a)| *a == want), "{acts:?}");
    }

    #[test]
    fn a_state_that_jumps_fills_no_timeline() {
        for states in [["working", "done"], ["blocked", "done"], ["working", "idle"]] {
            let events = (0..1000).map(|i| (i * 10, state(states[i as usize % 2], i + 1)));
            let done = lines(&played(events));
            assert!((1..=10).contains(&done.len()), "{done:?}");
            assert_eq!(done.last().unwrap().1, format!("{} 1000", states[1]));
            assert!(done.windows(2).all(|w| w[1].0 - w[0].0 >= 1000), "{done:?}");
        }
    }

    #[test]
    fn of_two_stops_in_a_second_the_newer_stays() {
        // Each had time to settle.
        let done = played([(0, state("blocked", 1)), (400, state("working", 2)), (500, state("done", 3))]);
        assert_eq!(lines(&done), [(300, "blocked 1".into()), (1300, "done 3".into())]);
        assert_eq!(shots(&done), [300, 800]);
        let done = played([(0, state("blocked", 1)), (100, state("working", 2)), (200, state("done", 3))]);
        assert_eq!(said(&done), ["done 3"]);
    }

    #[test]
    fn input_comes_behind_the_stop_it_answers() {
        // The screen has not settled, and is taken before the answer changes it.
        let done = played([(0, state("blocked", 1)), (100, text("yes")), (110, state("working", 2))]);
        assert_eq!((shots(&done), said(&done)), (vec![100], vec!["blocked 1".to_string(), "Text yes".into()]));
        // A stop that has to wait for its turn.
        let done = played([(0, state("blocked", 1)), (400, text("a")), (450, state("blocked", 2)), (800, text("b"))]);
        assert_eq!(said(&done), ["blocked 1", "Text a", "blocked 2", "Text b"]);
    }

    #[test]
    fn another_program_in_front_leaves_the_screen_its_time() {
        let done = played([(0, state("blocked", 1)), (50, prog("sh")), (100, Output), (200, prog("claude"))]);
        assert_eq!(shots(&done), [400]);
        assert_eq!(lines(&done), [(400, "blocked 1".into()), (400, "prog sh".into()), (400, "prog claude".into())]);
        // Input still takes it at once, and all are in order.
        let done = played([(0, state("blocked", 1)), (50, prog("sh")), (100, text("yes"))]);
        assert_eq!((shots(&done), said(&done)), (vec![100], vec!["blocked 1".to_string(), "prog sh".into(), "Text yes".into()]));
        // With one that is held already.
        let done = played([(0, state("blocked", 1)), (100, state("working", 2)), (150, prog("a")), (200, state("done", 3)), (250, prog("b"))]);
        assert_eq!(said(&done), ["prog a", "done 3", "prog b"]);
        let mut rec = Recorder::new(false, None);
        let Is(blocked) = state("blocked", 1) else { unreachable!() };
        rec.on(Note { at: 1, what: blocked }, ms(0));
        rec.on(Note { at: 1, what: What::Prog("sh".into()) }, ms(1));
        let acts: Vec<(u64, Act)> = rec.finish(Line::Full { at: 2 }).into_iter().map(|a| (0, a)).collect();
        assert_eq!(said(&acts)[..2], ["blocked 1", "prog sh"]);
    }

    #[test]
    fn a_run_from_before_the_status_comes_before_the_stop() {
        let before = |c: &str| Is(What::Cmd { line: c.into(), before: true });
        let done = played([(0, state("done", 1)), (0, before("a")), (100, Output)]);
        assert_eq!((shots(&done), lines(&done)), (vec![400], vec![(0, "Cmd a".into()), (400, "done 1".into())]));
        // Behind a stop from before that.
        let done = played([(0, state("blocked", 1)), (2000, state("blocked", 2)), (2100, state("done", 3)), (2100, before("a"))]);
        assert_eq!(said(&done), ["blocked 1", "Cmd a", "done 3"]);
        // A run that comes later clears the screen.
        let done = played([(0, state("done", 1)), (100, cmd("clear"))]);
        assert_eq!((shots(&done), said(&done)), (vec![100], vec!["done 1".to_string(), "Cmd clear".into()]));
    }

    #[test]
    fn lines_that_wait_are_not_without_number() {
        let many = (0..400).map(|i| (101, text(&i.to_string())));
        let done = said(&played([(0, state("blocked", 1))].into_iter().chain(many).chain([(3000, text("z"))])));
        assert_eq!((done.len(), done[0].as_str()), (1 + (QUEUE - 1) + 2, "lost 145"));
    }

    #[test]
    fn typing_is_told_once_between_two_stops() {
        let keys = |from: u64| (0..51).map(move |i| (from + i, Is(What::Keys)));
        let events = keys(0)
            .chain([(1000, state("working", 1)), (1100, state("done", 2))])
            .chain(keys(3000))
            .chain([(4000, state("working", 3)), (5000, state("idle", 4))])
            .chain(keys(7000));
        assert_eq!(said(&played(events)), ["Keys -", "done 2", "Keys -", "idle 4", "Keys -"]);
    }

    #[test]
    fn a_program_is_told_once() {
        assert_eq!(said(&played([(0, prog("zsh")), (1, prog("zsh")), (2, prog("vim"))])), ["prog zsh", "prog vim"]);
    }

    #[test]
    fn secrets_are_taken_out_of_input() {
        let key = "sk-ant-REDACTED";
        let done = said(&played([
            (0, text(&format!("use {key} now"))),
            (1, cmd("cargo test")),
            (2, cmd("A=1 cargo test")),
            (3, cmd("mysql -phunter2")),
            (4, cmd("")),
        ]));
        assert_eq!(done, ["Text use ‹密钥› now", "Cmd cargo test", "Cmd cargo test", "Cmd -", "Cmd -"]);
    }

    #[test]
    fn what_may_be_the_next_command_is_looked_at_like_one() {
        let ahead = |t: &str| Is(What::Ahead { line: t.into(), rest: false, cut: false });
        let of = |t: &str| said(&played([(0, ahead(t))])).remove(0);
        assert_eq!(of("yes\n"), "Text yes");
        assert_eq!(of("K=hunter2 cargo test"), "Text cargo test");
        for t in ["mysql -phunter2", "mysql -phunter2\n", "ls\nmysql -phunter2", "K=hunter2", ""] {
            assert_eq!(of(t), "Text -", "{t}");
        }
        assert_eq!(firsts([ahead("mysql -phunter2"), ahead("claude"), ahead("修崩溃")]), [Some("修崩溃".to_string())]);
        for new in ["/clear", "/new\n", " /clear \n"] {
            let some = |s: &str| Some(s.to_string());
            assert_eq!(firsts([ahead("a"), ahead("b"), ahead(new), ahead("c"), ahead("d")]), [some("a"), None, some("c")], "{new}");
            assert_eq!(of(new), format!("Text {}", new.trim()));
        }
    }

    /// The command lines that are to be in no screen; `…` before the rest of one.
    fn unkept(events: impl IntoIterator<Item = Ev>) -> Vec<String> {
        let done = played(events.into_iter().map(|e| (0, e)));
        let line = |a| if let Act::Unkept { line, rest } = a { Some(if rest { format!("…{line}") } else { line }) } else { None };
        done.into_iter().filter_map(|(_, a)| line(a)).collect()
    }

    #[test]
    fn what_is_not_kept_of_a_command_is_to_be_in_no_screen() {
        let ahead = |t: &str, rest: bool| Is(What::Ahead { line: t.into(), rest, cut: false });
        assert_eq!(unkept([cmd("ls"), cmd(" ls -l "), text("mysql -phunter2"), ahead("yes\n", false)]), [""; 0]);
        for c in ["mysql -phunter2", "K=hunter2", "K=hunter2 ls", "ls\nls"] {
            assert_eq!((unkept([cmd(c)]), unkept([ahead(c, false)])), (vec![c.to_string()], vec![c.to_string()]));
        }
        // In pieces, and behind something that was typed after another line.
        let pieces = [ahead("mysql -p", false), ahead("hunter2", true), ahead(" shop", true)];
        assert_eq!(unkept(pieces)[1..], ["mysql -phunter2", "…hunter2", "mysql -phunter2 shop", "… shop"]);
        assert_eq!(unkept([ahead("a \\", false), ahead("b", true)]), ["a \\\nb", "…b"]);
        // It is known before the screen is written that may show it.
        let done = played([(0, state("done", 1)), (100, cmd("mysql -phunter2"))]);
        let at = |f: fn(&Act) -> bool| done.iter().position(|(_, a)| f(a)).unwrap();
        assert!(at(|a| matches!(a, Act::Unkept { .. })) < at(|a| matches!(a, Act::Write(_))));
    }

    #[test]
    fn the_first_input_says_what_the_terminal_is_for() {
        let some = |s: &str| Some(s.to_string());
        assert_eq!(firsts([cmd("claude"), text("修崩溃"), text("再来")]), [some("修崩溃")]);
        assert_eq!(firsts([cmd("claude '修崩溃'"), text("再来")]), [some("修崩溃")]);
        assert_eq!(firsts([cmd("cargo test"), text("x")]), [some("cargo test")]);
        assert_eq!(firsts([cmd("mysql -phunter2"), Is(What::Keys), text(" \n"), text("x")]), [some("x")]);
        assert_eq!(firsts([Is(What::Text { text: None, cut: true }), text("x")]), [some("x")]);
        for new in ["/clear", "/new", " /clear \n"] {
            assert_eq!(firsts([text("a"), text("b"), text(new), text("c"), text("d")]), [some("a"), None, some("c")], "{new}");
        }
        // It was known from before.
        assert!(!played([(0, text("x"))]).iter().any(|(_, a)| matches!(a, Act::First(_))));
    }

    #[test]
    fn what_it_is_for_is_short_and_without_secrets() {
        let first = |t: &str| firsts([text(t)]).remove(0).unwrap();
        assert_eq!(first(&"修".repeat(100)), "修".repeat(80));
        // The key goes over the 80th character: masked before it is cut.
        let t = format!("{} sk-ant-REDACTED", "x".repeat(70));
        assert_eq!(first(&t), format!("{} ‹密钥›", "x".repeat(70)));
        assert_eq!(first("  one\n\ttwo\x1b[31m  three"), "one two [31m three");
    }

    #[test]
    fn what_was_lost_is_told_before_the_next_line() {
        let mut rec = Recorder::new(false, None);
        rec.lose(3);
        rec.lose(4);
        assert_eq!(said(&play(&mut rec, [(0, text("x")), (1, text("y"))])), ["lost 7", "Text x", "Text y"]);
    }

    #[test]
    fn the_end_comes_last() {
        let end = || Line::End { at: 9, how: "exited".into(), by: None };
        let mut rec = Recorder::new(false, None);
        assert_eq!(rec.finish(end()), [Act::Write(end())]);
        let note = |what| Note { at: 1, what };
        let Is(done) = state("done", 2) else { unreachable!() };
        assert_eq!(rec.on(note(done), ms(0)), []);
        rec.lose(1);
        let acts: Vec<(u64, Act)> = rec.finish(end()).into_iter().map(|a| (0, a)).collect();
        assert_eq!(acts[0].1, Act::Shoot);
        assert_eq!(said(&acts), ["lost 1".to_string(), "done 2".into(), format!("{:?}", end())]);
    }

    fn got(inbox: &mut Inbox) -> Vec<What> {
        std::iter::from_fn(|| inbox.notes.try_recv().ok()).map(|n| n.what).collect()
    }

    #[test]
    fn a_long_text_is_cut_at_a_blank() {
        let (tap, mut inbox) = Tap::new();
        let mut sent = |t: &str| {
            tap.text(t);
            match got(&mut inbox).remove(0) {
                What::Text { text, cut } => (text, cut),
                w => panic!("{w:?}"),
            }
        };
        let fits = "x".repeat(MAX_TEXT);
        assert_eq!(sent(&fits), (Some(fits.clone()), false));
        // The word that ends just there is whole.
        assert_eq!(sent(&format!("{fits} y")), (Some(fits.clone()), true));
        assert_eq!(sent(&format!("{fits}y")), (None, true));
        assert_eq!(sent(&format!(" {fits}")), (None, true));
        // The first half of the URL would not be known for one with a password.
        let t = format!("{} https://me:hunter2@host/", "a ".repeat(MAX_TEXT / 2 - 10));
        assert_eq!(sent(&t), (Some(t[..t.len() - 25].trim_end().into()), true));
        // Within a character.
        assert_eq!(sent(&format!("a\n{}", "修".repeat(MAX_TEXT))), (Some("a".into()), true));
    }

    #[test]
    fn a_long_one_that_may_be_the_next_command_is_cut_as_well() {
        let (tap, mut inbox) = Tap::new();
        let mut kept = |t: &str| {
            tap.ahead(t, false);
            let what = got(&mut inbox).remove(0);
            match Recorder::new(false, None).on(Note { at: 1, what }, ms(0)).pop() {
                Some(Act::Write(Line::In { text, cut, .. })) => (text, cut),
                a => panic!("{a:?}"),
            }
        };
        assert_eq!(kept(&"x ".repeat(MAX_TEXT)), (None, true));
        assert_eq!(kept("mysql -phunter2"), (None, false));
        assert_eq!(kept("ls"), (Some("ls".into()), false));
    }

    #[test]
    fn a_full_queue_drops_and_counts() {
        let (tap, mut inbox) = Tap::new();
        (0..QUEUE + 7).for_each(|_| tap.text("x"));
        // Of typing only the first that finds no place counts: no more are told.
        (0..5).for_each(|_| tap.keys());
        assert_eq!((got(&mut inbox).len(), inbox.lost.load(Ordering::Relaxed)), (QUEUE, 8));
        // Nobody reads any more.
        drop(inbox);
        tap.text("x");
        assert_eq!(tap.lost.load(Ordering::Relaxed), 8);
    }

    #[test]
    fn keys_are_of_interest_once_after_each_status() {
        let (tap, mut inbox) = Tap::new();
        let ps = |state: &str| serde_json::from_value::<Ps>(serde_json::json!({ "state": state, "seq": 1 })).unwrap();
        let mut keys = || {
            (0..3).for_each(|_| tap.keys());
            got(&mut inbox).into_iter().filter(|w| *w == What::Keys).count()
        };
        assert_eq!((keys(), tap.wants_keys(), keys()), (1, false, 0));
        tap.state(Some(&ps("working")));
        assert_eq!(keys(), 1);
        tap.state(Some(&ps("blocked")));
        assert_eq!(keys(), 1);
        tap.state(None);
        assert_eq!(keys(), 1);
    }

    #[tokio::test]
    async fn switched_off_nothing_is_told() {
        let (tap, mut inbox) = Tap::new();
        tap.switch(false);
        tap.text("x");
        tap.ahead("x", false);
        tap.cmd("x");
        tap.cmd_before("x");
        tap.keys();
        tap.prog(Some("x"));
        tap.state(None);
        assert_eq!((got(&mut inbox), tap.wants_keys()), (vec![], false));
        tap.switch(true);
        tap.keys();
        assert_eq!(got(&mut inbox), [What::Keys]);
        tap.switch(false);
        let t = std::time::Instant::now();
        tap.close(Line::Full { at: 1 }, Duration::from_secs(5)).await;
        assert!(t.elapsed() < Duration::from_secs(1) && inbox.ctl.try_recv().is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_goes_past_a_full_queue_and_is_not_waited_for_long() {
        let (tap, mut inbox) = Tap::new();
        (0..QUEUE + 1).for_each(|_| tap.text("x"));
        let closing = tap.close(Line::Full { at: 1 }, ms(500));
        // Told with the call; the disk is for later. It is never answered.
        let Ok(Ctl::End(mut end)) = inbox.ctl.try_recv() else { panic!("not told") };
        assert_eq!(end.line, Line::Full { at: 1 });
        tokio::time::sleep(ms(200)).await;
        assert_eq!(end.sync.try_recv(), Err(oneshot::error::TryRecvError::Empty));
        let t = Instant::now();
        closing.await;
        assert_eq!(end.sync.try_recv(), Ok(()));
        assert!((ms(500)..=ms(502)).contains(&t.elapsed()), "{:?}", t.elapsed());
    }

    #[tokio::test]
    async fn nothing_is_told_after_the_end() {
        let (tap, mut inbox) = Tap::new();
        tap.text("before");
        let _closing = tap.close(Line::Full { at: 1 }, ms(0));
        // Also when it is switched on again, as who looks at the settings may do.
        tap.switch(true);
        tap.text("after");
        tap.keys();
        tap.state(None);
        assert_eq!(got(&mut inbox), [What::Text { text: Some("before".into()), cut: false }]);
        let _again = tap.close(Line::Full { at: 2 }, ms(0));
        assert!(inbox.ctl.try_recv().is_ok() && inbox.ctl.try_recv().is_err());
    }

    #[tokio::test]
    async fn a_screen_that_nobody_thought_of_costs_one_line() {
        let d = tempfile::tempdir().unwrap();
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        let ps = serde_json::from_value::<Ps>(serde_json::json!({ "state": "done", "seq": 1 })).unwrap();
        tap.state(Some(&ps));
        tap.text("x");
        let closing = tap.close(Line::End { at: 1, how: "exited".into(), by: None }, Duration::from_secs(5));
        let shot: Shot = |_, _, _| panic!("a test");
        tokio::join!(keep(&sh, d.path(), Line::Open { at: 1, by: None }, inbox, shot, true), closing);
        let lines = hist::page(d.path(), &sh.meta.key, 0).unwrap().0;
        assert_eq!(lines.iter().map(|l| l["t"].as_str().unwrap()).collect::<Vec<_>>(), ["open", "in", "lost", "end"]);
    }

    #[tokio::test(start_paused = true)]
    async fn what_happens_while_it_is_switched_off_is_not_told() {
        let d = tempfile::tempdir().unwrap();
        let (dir, config) = (d.path().join("t"), d.path().join("term.json"));
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        std::fs::write(hist::path(&dir, &sh.meta.key), "").unwrap();
        let (tap, inbox) = Tap::new();
        tap.switch(false);
        assert!(sh.tap.set(tap).is_ok());
        let (sh, dir, tap) = (&sh, &dir, sh.tap.get().unwrap());
        let ps = |state: &str, seq: u64| sh.set_ps(serde_json::from_value(serde_json::json!({ "state": state, "seq": seq })).unwrap());
        let switch = |on: bool| {
            std::fs::write(&config, format!(r#"{{"history":{on}}}"#)).unwrap();
            // A bit more than until the next look.
            tokio::time::sleep(ms(1010))
        };
        let lines = || {
            let word = |l: &serde_json::Value| ["t", "state", "src", "prog"].iter().filter_map(|k| l[k].as_str()).collect::<Vec<_>>().join(" ");
            hist::page(dir, &sh.meta.key, 0).unwrap().0.iter().map(word).collect::<Vec<_>>()
        };
        // There before the thread looks for the first time.
        let off = switch(false);
        let steps = async {
            off.await;
            sh.fg.lock().unwrap().prog = Some("opencode".into());
            ps("working", 1);
            tap.text("not this");
            tokio::time::sleep(ms(5000)).await;
            assert_eq!((lines().len(), sh.first.lock().unwrap().clone()), (0, None), "not even that it was opened");
            switch(true).await;
            // It was at work before, so this is its answer.
            ps("idle", 2);
            tokio::time::sleep(ms(400)).await;
            tap.keys();
            tap.text("why");
            tokio::time::sleep(ms(400)).await;
            // It has its beginning all the same.
            let mut want = vec!["open", "prog opencode", "stop idle opencode", "in keys", "in text"];
            assert_eq!((lines(), sh.first.lock().unwrap().as_deref()), (want.iter().map(|l| l.to_string()).collect(), Some("why")));
            // Told just before: in the file once it is off, and nothing comes later.
            tokio::time::sleep(ms(3000)).await;
            std::fs::write(&config, r#"{"history":false}"#).unwrap();
            ps("blocked", 3);
            tap.keys();
            while tap.is_on() {
                tokio::time::sleep(ms(10)).await;
            }
            want.extend(["stop blocked opencode", "in keys"]);
            assert_eq!(lines(), want);
            ps("working", 4);
            ps("done", 5);
            tap.text("/clear");
            tokio::time::sleep(ms(5000)).await;
            assert_eq!(lines(), want);
            // A stop from before is not one of now, and the key after it is told again.
            switch(true).await;
            tap.keys();
            tokio::time::sleep(ms(5000)).await;
            want.push("in keys");
            assert_eq!(lines(), want);
            assert_eq!(sh.first.lock().unwrap().as_deref(), Some("why"));
            switch(false).await;
            tap.close(Line::End { at: 1, how: "exited".into(), by: None }, ms(500)).await;
            assert_eq!(lines(), want);
        };
        tokio::select! {
            _ = keep(sh, dir, Line::Open { at: 1, by: None }, inbox, hist::shot, false) => panic!("it ended"),
            _ = steps => {}
        }
    }

    /// While a screen is to settle. To be woken for each piece of output would cost the pump as much as a good part of its work.
    #[tokio::test(start_paused = true)]
    async fn output_does_not_wake_the_thread() {
        let d = tempfile::tempdir().unwrap();
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        assert!(sh.tap.set(tap).is_ok());
        let (sh, woken) = (std::rc::Rc::new(sh), std::rc::Rc::new(std::cell::Cell::new(0)));
        let (thread, n, dir) = (sh.clone(), woken.clone(), d.path().join("t"));
        let written = {
            let (dir, key) = (dir.clone(), sh.meta.key.clone());
            move || hist::page(&dir, &key, 0).unwrap().0.iter().filter(|l| l["t"] == "stop").count()
        };
        let steps = async {
            tokio::task::spawn_local(async move {
                let mut keep = std::pin::pin!(keep(&thread, &dir, Line::Open { at: 1, by: None }, inbox, hist::shot, true));
                std::future::poll_fn(|cx| {
                    n.set(n.get() + 1);
                    keep.as_mut().poll(cx)
                })
                .await
            });
            let ps = |state: &str, seq: u64| sh.set_ps(serde_json::from_value(serde_json::json!({ "state": state, "seq": seq })).unwrap());
            // Until it is quiet, or a second long.
            for (seq, output, stop) in [(1, 400, 700), (3, 2000, 1000)] {
                tokio::time::sleep(ms(3000)).await;
                let (before, stops) = (woken.get(), written());
                ps("blocked", seq);
                let mut at = None;
                for t in 0..2000 {
                    if t < output {
                        sh.rev.send_modify(|v| *v += 1);
                    }
                    tokio::time::sleep(ms(1)).await;
                    at = at.or((written() > stops).then_some(t));
                }
                assert!(at.is_some_and(|t| (stop - 10..stop + 70).contains(&t)), "written after {at:?} ms");
                assert!(woken.get() - before < 40, "woken {} times", woken.get() - before);
                ps("working", seq + 1);
            }
        };
        tokio::task::LocalSet::new().run_until(steps).await;
    }

    /// What is in the timeline, a stop with its screen, when the thread was held up for 5 seconds, after which the file says `history`.
    /// A text was sent at the start of them and one at their end; `end`: the terminal ended so many seconds after their start.
    async fn held_up(history: bool, end: Option<u64>) -> (Vec<String>, Option<String>) {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("t");
        std::fs::create_dir_all(dir.join("hist")).unwrap();
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        assert!(sh.tap.set(tap).is_ok());
        let tap = sh.tap.get().unwrap();
        let steps = async {
            tokio::time::sleep(ms(10)).await;
            sh.emu.lock().unwrap().feed(b"then");
            sh.set_ps(serde_json::from_value(serde_json::json!({ "state": "done", "seq": 1 })).unwrap());
            tokio::time::sleep(ms(10)).await;
            // The thread does not run from here to the next await.
            std::fs::write(d.path().join("term.json"), format!(r#"{{"history":{history}}}"#)).unwrap();
            sh.emu.lock().unwrap().feed(b" and later");
            let now = unix_now();
            for (at, t) in [(now, "soon"), (now + 5, "late")] {
                tap.notes.try_send(Note { at, what: What::Text { text: Some(t.into()), cut: false } }).unwrap();
            }
            let closing = end.map(|s| tap.close(Line::End { at: now + s, how: "exited".into(), by: None }, Duration::from_secs(9)));
            tokio::time::advance(ms(5000)).await;
            match closing {
                Some(c) => c.await,
                None => tokio::time::sleep(ms(5000)).await,
            }
        };
        tokio::select! {
            _ = keep(&sh, &dir, Line::Open { at: 1, by: None }, inbox, hist::shot, true) => {}
            _ = steps => {}
        }
        let word = |l: &serde_json::Value| format!("{} {}", l["t"].as_str().unwrap(), l["text"].as_str().unwrap_or("-"));
        let lines = hist::page(&dir, &sh.meta.key, 0).unwrap().0.iter().map(word).collect();
        let first = sh.first.lock().unwrap().clone();
        (lines, first)
    }

    #[tokio::test(start_paused = true)]
    async fn a_thread_that_was_held_up_writes_nothing_from_long_after_the_switch() {
        // The screen is from 5 seconds later as well.
        for end in [None, Some(5)] {
            assert_eq!(held_up(false, end).await.0, ["open -", "stop ", "in soon"], "{end:?}");
        }
        assert_eq!(held_up(false, Some(0)).await.0, ["open -", "stop ", "in soon", "end -"]);
        // Still on: all of it is there.
        let all = ["open -", "stop then and later", "in soon", "in late", "end -"];
        assert_eq!(held_up(true, None).await, (all[..4].iter().map(|l| l.to_string()).collect(), Some("soon".into())));
        assert_eq!(held_up(true, Some(5)).await.0, all);
    }

    #[test]
    fn convo_follows_the_notes() {
        const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";
        let id = convo::Now { known: Some(saved::Convo { prog: "claude".into(), how: "id".into(), value: U.into() }), no_tag: false };
        let none = convo::Now::default();
        // What is said of the conversation: once at most.
        let convos = |acts: &[Act]| {
            let all: Vec<_> = acts.iter().filter_map(|a| if let Act::Convo(n) = a { Some(n.clone()) } else { None }).collect();
            assert!(all.len() < 2, "{all:?}");
            all.into_iter().next()
        };
        let note = |what: What| Note { at: 1, what };
        let started = note(What::Cmd { line: format!("claude --model haiku --session-id {U}"), before: false });
        let mut rec = Recorder::new(false, None);
        let acts = rec.on(started.clone(), ms(0));
        assert_eq!(convos(&acts), Some(id.clone()));
        // What is kept of the command is all but the id, and that is all there is to it.
        let kept = Act::Write(Line::In { at: 1, src: Src::Cmd, text: Some("claude --model haiku".into()), cut: false });
        assert_eq!(acts, [kept, Act::Convo(id.clone())]);
        assert_eq!(convos(&rec.on(started.clone(), ms(10))), None);
        assert_eq!(convos(&rec.on(note(What::Text { text: Some("/clear".into()), cut: false }), ms(20))), Some(none.clone()));
        // Notes that did not come may have said anything. They are newer than all that still come: what came before them gives
        // the handle not back, until all of that is in.
        assert_eq!(convos(&rec.on(started.clone(), ms(30))), Some(id.clone()));
        rec.lose(2);
        assert_eq!(convos(&rec.on(started.clone(), ms(40))), Some(none.clone()));
        rec.lose(0);
        assert_eq!(convos(&rec.on(note(What::Text { text: Some("hi".into()), cut: false }), ms(50))), None);
        assert_eq!(convos(&rec.caught_up()), None);
        assert_eq!(convos(&rec.on(started.clone(), ms(55))), Some(id.clone()));
        // Lost when nothing more comes.
        rec.lose(1);
        assert_eq!(convos(&rec.caught_up()), Some(none.clone()));
        // So may what happened while it was switched off.
        assert_eq!(convos(&rec.on(started.clone(), ms(60))), Some(id.clone()));
        assert_eq!(convos(&rec.again(None)), Some(none.clone()));
        // Typed while the program asks: an answer. Not so once it is done.
        assert_eq!(convos(&rec.on(started.clone(), ms(70))), Some(id.clone()));
        let state = |s: &str, seq| note(What::State(Some(State { state: s.into(), kind: None, app: None, seq, asked: seq })));
        rec.on(state("blocked", 1), ms(80));
        assert_eq!(convos(&rec.on(note(What::Keys), ms(90))), None);
        rec.on(state("done", 2), ms(100));
        assert_eq!(convos(&rec.on(note(What::Keys), ms(110))), Some(none.clone()));
        // Typed ahead in a program that reads lines.
        assert_eq!(convos(&rec.on(started.clone(), ms(120))), Some(id.clone()));
        assert_eq!(convos(&rec.on(note(What::Ahead { line: "/clear".into(), rest: false, cut: false }), ms(130))), Some(none));
    }

    /// A thread that runs `steps` beside the keeping of `sh`'s timeline, from `inbox` on.
    async fn beside(sh: &Shared, inbox: Inbox, steps: impl Future<Output = ()>) {
        let d = tempfile::tempdir().unwrap();
        tokio::select! {
            _ = keep(sh, d.path(), Line::Open { at: 1, by: None }, inbox, hist::shot, true) => panic!("it ended"),
            _ = steps => {}
        }
    }

    fn known(sh: &Shared) -> Option<String> {
        sh.convo.lock().unwrap().known.as_ref().map(|c| c.value.clone())
    }

    /// The queue was full, and `/clear` found no place: the command before it, still in the queue, gives the id not back.
    #[tokio::test]
    async fn what_came_before_a_lost_note_gives_no_handle_back() {
        const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        assert!(sh.tap.set(tap).is_ok());
        let tap = sh.tap.get().unwrap();
        tap.cmd(&format!("claude --session-id {U}"));
        (1..QUEUE).for_each(|_| tap.text("x"));
        tap.text("/clear");
        assert_eq!(tap.lost.load(Ordering::Relaxed), 1);
        beside(&sh, inbox, async {
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(*sh.convo.lock().unwrap(), convo::Now::default());
            // All of those are in: what comes now counts again.
            tap.cmd(&format!("claude --session-id {U}"));
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(known(&sh).as_deref(), Some(U));
        })
        .await;
    }

    /// The first key of each status is told: typed while the program works, it is no answer to its question any more.
    #[tokio::test]
    async fn keys_while_it_works_void_the_handle() {
        const U: &str = "22c8464d-35c8-454b-9bfe-739267c093a4";
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        assert!(sh.tap.set(tap).is_ok());
        let tap = sh.tap.get().unwrap();
        let ps = |state: &str, seq: u64| serde_json::from_value::<Ps>(serde_json::json!({ "state": state, "seq": seq })).unwrap();
        beside(&sh, inbox, async {
            tap.cmd(&format!("claude --session-id {U}"));
            tap.state(Some(&ps("blocked", 1)));
            tap.keys();
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(known(&sh).as_deref(), Some(U), "an answer");
            tap.state(Some(&ps("working", 2)));
            tap.keys();
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(known(&sh), None);
        })
        .await;
    }

    #[tokio::test]
    async fn sync_waits_for_what_is_in_the_queue() {
        let d = tempfile::tempdir().unwrap();
        let (mut sh, _rx) = crate::pty::reply::tests::shared();
        sh.meta.key = "0123456789abcdef".into();
        let (tap, inbox) = Tap::new();
        assert!(sh.tap.set(tap).is_ok());
        let tap = sh.tap.get().unwrap();
        let steps = async {
            tap.cmd("claude --session-id 22c8464d-35c8-454b-9bfe-739267c093a4");
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(sh.convo.lock().unwrap().known.as_ref().map(|c| c.value.as_str()), Some("22c8464d-35c8-454b-9bfe-739267c093a4"));
            tap.text("/clear");
            tap.sync(Duration::from_secs(5)).await;
            assert_eq!(*sh.convo.lock().unwrap(), convo::Now::default());
        };
        tokio::select! {
            _ = keep(&sh, d.path(), Line::Open { at: 1, by: None }, inbox, hist::shot, true) => panic!("it ended"),
            _ = steps => {}
        }
        // Once it is closed nobody waits.
        let _closing = tap.close(Line::Full { at: 1 }, ms(0));
        tokio::time::timeout(ms(100), tap.sync(Duration::from_secs(5))).await.unwrap();
    }

    /// The output pump tells the status of a chunk first, wherever in it that was reported.
    #[test]
    fn a_run_and_a_status_in_one_read_keep_their_order() {
        const RUN: &str = "\x1b]7502;run;bHM=\x07";
        const DONE: &str = "\x1b]7501;state=done\x07";
        let told = |read: String| {
            let (sh, _rx) = crate::pty::reply::tests::shared();
            let (tap, mut inbox) = Tap::new();
            assert!(sh.tap.set(tap).is_ok());
            let (drained, _d) = oneshot::channel();
            let window = std::sync::Mutex::new(crate::pty::fit::Window::new(Vec::new()));
            // How many were told when the emulator got the chunk.
            let first = std::cell::Cell::new(0);
            let feed = |_: &mut crate::pty::grid::Emu, _: &[u8]| first.set(QUEUE - sh.tap.get().unwrap().notes.capacity());
            let tracker = Some(crate::pty::ps::Tracker::default());
            crate::pty::holder::pump_output(read.as_bytes(), &window, &sh, drained, feed, tracker, |_: &Shared| {});
            let word = |w| match w {
                What::State(s) => s.unwrap().state,
                What::Cmd { line, before } => format!("{line} {before}"),
                w => panic!("{w:?}"),
            };
            (first.get(), got(&mut inbox).into_iter().map(word).collect::<Vec<_>>())
        };
        assert_eq!(told(format!("{RUN}{DONE}")), (1, vec!["done".to_string(), "ls true".into()]));
        assert_eq!(told(format!("{DONE}{RUN}")), (1, vec!["done".to_string(), "ls false".into()]));
        // With no status it is told before its output is on the screen.
        assert_eq!(told(RUN.into()), (1, vec!["ls false".to_string()]));
    }
}
