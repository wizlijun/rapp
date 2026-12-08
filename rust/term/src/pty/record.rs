//! Keeps the timeline of a terminal (`hist`): what the user sent, and the screen each time the program stopped.
//!
//! Whoever handles keys or output only puts a small note into a queue, and drops it when there is no place ([`Tap`]). A thread
//! takes the notes out, looks at the screen and writes the file; what is to be done and when is up to [`Recorder`]. So a slow
//! disk holds up nobody.

use super::hist::{self, Line, Log, Src};
use super::ps::Ps;
use super::resume::{self, Asked};
use super::{mask, saved, Shared};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

/// How many notes may wait for the thread, and how many lines for a stop.
const QUEUE: usize = 256;
/// The most that is kept of a sent text, and the longest command that is looked at, in bytes.
const MAX_TEXT: usize = 8 << 10;
/// The most that is kept of what the terminal was for, and of a program's name, in characters.
const MAX_WORDS: usize = 80;
/// The screen of a stop is taken once there was no output for so long.
const QUIET: Duration = Duration::from_millis(300);
/// ... or so long after the program stopped. Between two stops that are written is as much.
const MAX_WAIT: Duration = Duration::from_secs(1);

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
    /// The shell runs this line, which may hold a secret.
    Cmd(String),
    /// Something was typed.
    Keys,
    /// This program is in front.
    Prog(String),
    /// The program has this status now.
    State(Option<State>),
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

/// Where what happens in a terminal is told. Nothing here waits, and all of it does nothing while the timeline is switched off.
pub struct Tap {
    on: AtomicBool,
    notes: mpsc::Sender<Note>,
    /// How many notes there was no place for.
    lost: Arc<AtomicU64>,
    /// Typing was told since the program last stopped.
    keyed: AtomicBool,
    /// Not through the queue, which may be full.
    end: mpsc::UnboundedSender<(Line, oneshot::Sender<()>)>,
}

/// The thread's side of a [`Tap`].
struct Inbox {
    notes: mpsc::Receiver<Note>,
    lost: Arc<AtomicU64>,
    end: mpsc::UnboundedReceiver<(Line, oneshot::Sender<()>)>,
}

impl Tap {
    fn new() -> (Tap, Inbox) {
        let (notes, notes_rx) = mpsc::channel(QUEUE);
        let (end, end_rx) = mpsc::unbounded_channel();
        let lost = Arc::new(AtomicU64::new(0));
        let tap = Tap { on: AtomicBool::new(true), notes, lost: lost.clone(), keyed: AtomicBool::new(false), end };
        (tap, Inbox { notes: notes_rx, lost, end: end_rx })
    }

    pub fn switch(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Whether it was taken.
    fn put(&self, what: What) -> bool {
        match self.notes.try_send(Note { at: unix_now(), what }) {
            Ok(()) => true,
            Err(e) => {
                if let mpsc::error::TrySendError::Full(_) = e {
                    self.lost.fetch_add(1, Ordering::Relaxed);
                }
                false
            }
        }
    }

    /// `t` is sent to the program. Not for what it does not show ([`Shared::hides_input`]).
    pub fn text(&self, t: &str) {
        if self.is_on() {
            let kept = head(t);
            self.put(What::Text { text: kept.map(Into::into), cut: kept != Some(t) });
        }
    }

    /// The shell reports that it runs the line `raw`.
    pub fn cmd(&self, raw: &str) {
        if self.is_on() {
            // A longer one would not be kept anyway.
            self.put(What::Cmd(if raw.len() > MAX_TEXT { String::new() } else { raw.into() }));
        }
    }

    /// Whether typing is of interest: only the first key after each stop is.
    pub fn wants_keys(&self) -> bool {
        self.is_on() && !self.keyed.load(Ordering::Relaxed)
    }

    /// Something is typed. As for [`Tap::text`], not what is not shown.
    pub fn keys(&self) {
        if self.wants_keys() && self.put(What::Keys) {
            self.keyed.store(true, Ordering::Relaxed);
        }
    }

    /// `p` is in front.
    pub fn prog(&self, p: Option<&str>) {
        if let Some(p) = p.filter(|_| self.is_on()) {
            self.put(What::Prog(p.chars().take(MAX_WORDS).collect()));
        }
    }

    /// The program's status is `ps` now.
    pub fn state(&self, ps: Option<&Ps>) {
        if !self.is_on() {
            return;
        }
        if ps.is_some_and(|p| p.state != "working") {
            self.keyed.store(false, Ordering::Relaxed);
        }
        self.put(What::State(ps.map(|p| State {
            state: p.state.clone(),
            kind: p.kind.clone(),
            app: p.app.clone(),
            seq: p.seq,
            asked: p.asked.unwrap_or(p.seq),
        })));
    }

    /// The terminal ends: what was told before this call is written, then `end`, and nothing after it. The future is done
    /// once all that is on the disk, or `wait` after the call.
    pub fn close(&self, end: Line, wait: Duration) -> impl Future<Output = ()> {
        let until = Instant::now() + wait;
        let (done, written) = oneshot::channel();
        let told = self.is_on() && self.end.send((end, done)).is_ok();
        async move {
            if told {
                let _ = tokio::time::timeout_at(until, written).await;
            }
        }
    }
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
    /// Take the screen. It is the text of the next [`Line::Stop`], unless it is taken again before that.
    Shoot,
    Write(Line),
    /// The terminal is for this ([`Snapshot::first`](super::saved::Snapshot::first)).
    First(Option<String>),
}

/// Makes the lines of a timeline from the notes. It knows no clock and no thread: `now` is the time since some start.
pub struct Recorder {
    prog: Option<String>,
    was: Option<State>,
    /// A stop whose screen is still to be taken, and when it was.
    stop: Option<(Line, Duration)>,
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
    lost: u64,
}

impl Recorder {
    /// `wants_first`: it is not known yet what the terminal is for.
    pub fn new(wants_first: bool) -> Recorder {
        Recorder {
            prog: None,
            was: None,
            stop: None,
            output: Duration::ZERO,
            held: Vec::new(),
            until: Duration::ZERO,
            last: None,
            keyed: false,
            wants_first,
            lost: 0,
        }
    }

    pub fn on(&mut self, n: Note, now: Duration) -> Vec<Act> {
        let (mut acts, at) = (Vec::new(), n.at);
        match n.what {
            What::Text { text, cut } => {
                let text = text.map(|t| mask::mask(&t));
                if let Some(t) = &text {
                    if matches!(t.split_whitespace().next(), Some("/clear" | "/new")) {
                        self.wants_first = true;
                        acts.push(Act::First(None));
                    } else {
                        self.first(t, &mut acts);
                    }
                }
                self.line(Line::In { at, src: Src::Text, text, cut }, now, &mut acts);
            }
            What::Cmd(raw) => {
                let cmd = saved::clean_cmd(&raw).0;
                if let Some(c) = &cmd {
                    match resume::asked(c) {
                        Asked::Other => self.first(&mask::mask(c), &mut acts),
                        Asked::Program(prompt) => self.first(&mask::mask(&prompt.unwrap_or_default()), &mut acts),
                    }
                }
                let text = cmd.map(|c| mask::mask(&c));
                self.line(Line::In { at, src: Src::Cmd, text, cut: false }, now, &mut acts);
            }
            What::Keys if self.keyed => {}
            What::Keys => {
                self.keyed = true;
                self.line(Line::In { at, src: Src::Keys, text: None, cut: false }, now, &mut acts);
            }
            What::Prog(p) if self.prog.as_ref() == Some(&p) => {}
            What::Prog(prog) => {
                self.prog = Some(prog.clone());
                self.line(Line::Prog { at, prog }, now, &mut acts);
            }
            What::State(s) => self.state(at, s, now, &mut acts),
        }
        self.write_held(now, &mut acts);
        acts
    }

    /// There is new output. Only asked for while it [waits](Recorder::waits) for a screen to settle.
    pub fn output(&mut self, now: Duration) {
        self.output = now;
    }

    pub fn waits(&self) -> bool {
        self.stop.is_some()
    }

    /// `n` notes did not get here, or lines not into the file.
    pub fn lose(&mut self, n: u64) {
        self.lost += n;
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

    /// The terminal ends: all that waits is written, then `end`.
    pub fn finish(&mut self, end: Line) -> Vec<Act> {
        let mut acts = Vec::new();
        self.shoot(&mut acts);
        for l in std::mem::take(&mut self.held).into_iter().chain([end]) {
            self.write(l, &mut acts);
        }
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
    }

    /// `l` comes next, behind a stop that waits.
    fn line(&mut self, l: Line, now: Duration, acts: &mut Vec<Act>) {
        self.shoot(acts);
        self.write_held(now, acts);
        if self.held.is_empty() {
            self.write(l, acts);
        } else if self.held.len() < QUEUE {
            self.held.push(l);
        } else {
            self.lost += 1;
        }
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
pub fn spawn(shared: Arc<Shared>, dir: PathBuf, start: Line) {
    let (tap, inbox) = Tap::new();
    if shared.tap.set(tap).is_err() {
        return;
    }
    // Without the thread nobody takes the notes, and they are dropped.
    let _ = std::thread::Builder::new().name("timeline".into()).spawn(move || {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_time().build() {
            rt.block_on(keep(&shared, &dir, start, inbox));
        }
    });
}

async fn keep(shared: &Shared, dir: &Path, start: Line, mut inbox: Inbox) {
    let mut rec = Recorder::new(shared.first.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    let mut out = Out { shared, dir, log: None, screen: None, lost: inbox.lost.clone() };
    let mut rev = shared.rev.subscribe();
    let t0 = Instant::now();
    out.act(Act::Write(start));
    loop {
        let due = rec.due();
        rec.lose(inbox.lost.swap(0, Ordering::Relaxed));
        let acts = tokio::select! {
            biased;
            end = inbox.end.recv() => {
                let Some((end, done)) = end else { return };
                while let Ok(n) = inbox.notes.try_recv() {
                    rec.on(n, t0.elapsed()).into_iter().for_each(|a| out.act(a));
                }
                rec.lose(inbox.lost.swap(0, Ordering::Relaxed));
                rec.finish(end).into_iter().for_each(|a| out.act(a));
                out.sync();
                let _ = done.send(());
                return;
            }
            Some(n) = inbox.notes.recv() => {
                if !rec.waits() {
                    rev.mark_unchanged();
                }
                rec.on(n, t0.elapsed())
            }
            _ = tokio::time::sleep_until(t0 + due.unwrap_or_default()), if due.is_some() => rec.tick(t0.elapsed()),
            // Behind the time, which a program that never stops its output must not hold up. And only while a screen is to
            // settle: the output is not to wake this thread for nothing.
            Ok(()) = rev.changed(), if rec.waits() => {
                rec.output(t0.elapsed());
                continue;
            }
        };
        acts.into_iter().for_each(|a| out.act(a));
    }
}

/// Does what the [`Recorder`] says.
struct Out<'a> {
    shared: &'a Shared,
    dir: &'a Path,
    /// None until it could be opened.
    log: Option<Log>,
    /// The screen taken last, as [`hist::shot`] takes it.
    screen: Option<(Vec<(String, bool)>, usize)>,
    lost: Arc<AtomicU64>,
}

impl Out<'_> {
    fn act(&mut self, a: Act) {
        match a {
            Act::Shoot => {
                // All that is done with the emulator locked.
                let screen = self.shared.emu.lock().unwrap_or_else(|e| e.into_inner()).plain();
                self.screen = Some(screen);
            }
            Act::First(f) => {
                *self.shared.first.lock().unwrap_or_else(|e| e.into_inner()) = f;
                self.shared.touch();
            }
            Act::Write(mut l) => {
                if let Line::Stop { text, cut, .. } = &mut l {
                    (*text, *cut) = self.screen.take().map(|(rows, above)| hist::shot(rows, above)).unwrap_or_default();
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
        log.add(l)
    }

    fn sync(&mut self) {
        if let Some(log) = &mut self.log {
            let _ = log.sync();
        }
    }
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
        Is(What::Cmd(c.into()))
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
        play(&mut Recorder::new(false), events)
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
        let done = play(&mut Recorder::new(true), events.into_iter().enumerate().map(|(i, e)| (i as u64 * 10, e)));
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
        let prog = || Is(What::Prog("zsh".into()));
        let of = |app: Option<&str>| {
            let s = State { state: "blocked".into(), kind: Some("permission".into()), app: app.map(Into::into), seq: 2, asked: 2 };
            played([(0, prog()), (1500, Is(What::State(Some(s))))]).pop().unwrap().1
        };
        let want = |prog: &str| {
            let (state, kind, prog) = ("blocked".into(), Some("permission".into()), Some(prog.into()));
            Act::Write(Line::Stop { at: 1001, state, kind, seq: 2, prog, text: String::new(), cut: false })
        };
        assert_eq!((of(None), of(Some("claude"))), (want("zsh"), want("claude")));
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
        let prog = |p: &str| Is(What::Prog(p.into()));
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
        let mut rec = Recorder::new(false);
        rec.lose(3);
        rec.lose(4);
        assert_eq!(said(&play(&mut rec, [(0, text("x")), (1, text("y"))])), ["lost 7", "Text x", "Text y"]);
    }

    #[test]
    fn the_end_comes_last() {
        let end = || Line::End { at: 9, how: "exited".into(), by: None };
        let mut rec = Recorder::new(false);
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
    fn a_full_queue_drops_and_counts() {
        let (tap, mut inbox) = Tap::new();
        (0..QUEUE + 7).for_each(|_| tap.text("x"));
        assert_eq!((got(&mut inbox).len(), inbox.lost.load(Ordering::Relaxed)), (QUEUE, 7));
        // Nobody reads any more.
        drop(inbox);
        tap.text("x");
        assert_eq!(tap.lost.load(Ordering::Relaxed), 7);
    }

    #[test]
    fn keys_are_of_interest_once_after_each_stop() {
        let (tap, mut inbox) = Tap::new();
        let ps = |state: &str| serde_json::from_value::<Ps>(serde_json::json!({ "state": state, "seq": 1 })).unwrap();
        let mut keys = || {
            (0..3).for_each(|_| tap.keys());
            got(&mut inbox).into_iter().filter(|w| *w == What::Keys).count()
        };
        assert_eq!((keys(), tap.wants_keys(), keys()), (1, false, 0));
        tap.state(Some(&ps("working")));
        assert_eq!(keys(), 0);
        tap.state(Some(&ps("blocked")));
        assert_eq!(keys(), 1);
    }

    #[tokio::test]
    async fn switched_off_nothing_is_told() {
        let (tap, mut inbox) = Tap::new();
        tap.switch(false);
        tap.text("x");
        tap.cmd("x");
        tap.keys();
        tap.prog(Some("x"));
        tap.state(None);
        let t = std::time::Instant::now();
        tap.close(Line::Full { at: 1 }, Duration::from_secs(5)).await;
        assert!(t.elapsed() < Duration::from_secs(1));
        assert_eq!((got(&mut inbox), inbox.end.try_recv().is_err(), tap.wants_keys()), (vec![], true, false));
        tap.switch(true);
        tap.keys();
        assert_eq!(got(&mut inbox), [What::Keys]);
    }

    #[tokio::test(start_paused = true)]
    async fn the_end_goes_past_a_full_queue_and_is_not_waited_for_long() {
        let (tap, mut inbox) = Tap::new();
        (0..QUEUE + 1).for_each(|_| tap.text("x"));
        let t = Instant::now();
        let closing = tap.close(Line::Full { at: 1 }, ms(500));
        // Told with the call, and the time runs from there. It is never answered.
        let (line, _unanswered) = inbox.end.try_recv().unwrap();
        assert_eq!(line, Line::Full { at: 1 });
        tokio::time::sleep(ms(200)).await;
        closing.await;
        assert!((ms(500)..=ms(502)).contains(&t.elapsed()), "{:?}", t.elapsed());
    }
}
