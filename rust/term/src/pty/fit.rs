//! Which console's size the host window follows (spec §4.3).
//!
//! A pure, clock-injected state machine: no I/O. Viewers report what they want
//! and when they act; `take` says whether a resize request is due.

use std::collections::HashMap;
use std::io::Write;
use std::sync::Mutex;
use super::fg::Fg;
use super::wintitle::{compose, OscStrip};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub type Conn = u64;

pub const MIN_COLS: u16 = 20;
pub const MIN_ROWS: u16 = 5;
/// How long the actor must be idle before another console may take over.
pub const HANDOVER: Duration = Duration::from_secs(2);
/// The standard size a reset puts the window to first (SF-261211-03): a terminal's usual 80×24.
pub const STANDARD: (u16, u16) = (80, 24);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Want {
    fit: bool,
    cols: u16,
    rows: u16,
}

#[derive(Default)]
pub struct Fit {
    next: Conn,
    wants: HashMap<Conn, Want>,
    actor: Option<Conn>,
    last_op: Option<Instant>,
    pending: Option<(u16, u16)>,
    /// The last size handed to the actor's viewer for a window that ignores `ESC[8;r;ct` ([`Fit::hand_to_actor`]).
    asked: Option<Asked>,
    /// A reset asked for and not done yet ([`Fit::reset`]).
    reset: Option<Reset>,
}

/// A reset of the window (SF-261211-03): to the top left of its screen, to [`STANDARD`], then to `then`, the size of the
/// console that asked (none: a reset asked on the host itself). `by`: that console.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reset {
    pub by: Option<Conn>,
    pub then: Option<(u16, u16)>,
}

/// A size handed to viewer `conn` for its service to make the window ([`Fit::hand_to_actor`]); `seq` counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    pub conn: Conn,
    pub seq: u64,
    pub cols: u16,
    pub rows: u16,
    /// A reset: the window goes to the top left and [`STANDARD`] before it takes `cols`×`rows`.
    pub home: bool,
}

impl Fit {
    pub fn join(&mut self) -> Conn {
        self.next += 1;
        self.next
    }

    pub fn view(&mut self, c: Conn, fit: bool, cols: u16, rows: u16, now: Instant) {
        let new = Want { fit, cols, rows };
        let old = self.wants.insert(c, new);
        if old.is_some_and(|o| !o.fit) && fit {
            self.op(c, now);
            if self.actor == Some(c) {
                self.request();
            }
        } else if self.actor.is_none() && fit {
            self.actor = Some(c);
            self.last_op = None;
            self.request();
        } else if self.actor == Some(c) && fit && old != Some(new) {
            self.request();
        }
    }

    pub fn input(&mut self, c: Conn, now: Instant) {
        self.op(c, now);
    }

    pub fn leave(&mut self, c: Conn) {
        self.wants.remove(&c);
        if self.actor == Some(c) {
            self.actor = None;
            self.last_op = None;
        }
    }

    /// The size to ask the window for, `(cols, rows)`, already floored.
    pub fn take(&mut self) -> Option<(u16, u16)> {
        self.pending.take()
    }

    /// For a window that ignores `ESC[8;r;ct` (Ghostty): the size due goes to the actor's viewer, whose service
    /// resizes the window. True when one went.
    pub fn hand_to_actor(&mut self) -> bool {
        let pending = self.pending.take();
        let (Some(conn), Some((cols, rows))) = (self.actor, pending) else { return false };
        let seq = self.asked.map_or(1, |a| a.seq + 1);
        self.asked = Some(Asked { conn, seq, cols, rows, home: false });
        true
    }

    /// A console asked for the window to be reset (`by`; none: asked on the host itself). Whatever its `fit`, the size
    /// it views at is the one the window ends at; the console following the window is not changed.
    pub fn reset(&mut self, by: Option<Conn>) {
        let then = by.and_then(|c| self.wants.get(&c)).map(|w| (w.cols.max(MIN_COLS), w.rows.max(MIN_ROWS)));
        self.reset = Some(Reset { by, then });
    }

    /// The reset due, taken.
    pub fn take_reset(&mut self) -> Option<Reset> {
        self.reset.take()
    }

    /// [`Fit::hand_to_actor`] for a reset: it goes to the console that asked, whole. True when one went; a reset asked
    /// on the host itself is never handed (whoever asked there makes the window).
    pub fn hand_reset(&mut self) -> bool {
        let Some(Reset { by: Some(conn), then }) = self.reset.take() else { return false };
        let (cols, rows) = then.unwrap_or(STANDARD);
        let seq = self.asked.map_or(1, |a| a.seq + 1);
        self.asked = Some(Asked { conn, seq, cols, rows, home: true });
        true
    }

    /// The size handed to `c` after the one numbered `seen`, if any.
    pub fn asked_of(&self, c: Conn, seen: u64) -> Option<Asked> {
        self.asked.filter(|a| a.conn == c && a.seq > seen)
    }

    fn op(&mut self, c: Conn, now: Instant) {
        if self.actor == Some(c) {
            self.last_op = Some(now);
            return;
        }
        let free = match (self.actor, self.last_op) {
            (None, _) | (Some(_), None) => true,
            (Some(_), Some(t)) => now.saturating_duration_since(t) >= HANDOVER,
        };
        if free {
            self.actor = Some(c);
            self.last_op = Some(now);
            self.request();
        }
    }

    fn request(&mut self) {
        let want = self.actor.and_then(|a| self.wants.get(&a));
        if let Some(w) = want.filter(|w| w.fit) {
            self.pending = Some((w.cols.max(MIN_COLS), w.rows.max(MIN_ROWS)));
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Seq {
    #[default]
    Ground,
    Utf8(u8),
    Esc,
    Csi,
    Str,
    StrEsc,
}

/// Follows the program's output byte stream and says whether it is between
/// escape sequences and UTF-8 characters, i.e. safe to insert bytes.
#[derive(Default)]
pub struct SeqTracker {
    state: Seq,
}

impl SeqTracker {
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state = Self::step(self.state, b);
        }
    }

    pub fn ground(&self) -> bool {
        self.state == Seq::Ground
    }

    fn step(state: Seq, b: u8) -> Seq {
        if b == 0x18 || b == 0x1A {
            return Seq::Ground;
        }
        // ESC restarts a sequence from every state except inside a string,
        // where it may begin the terminator.
        if b == 0x1B && !matches!(state, Seq::Str | Seq::StrEsc) {
            return Seq::Esc;
        }
        match state {
            Seq::Ground => Self::from_ground(b),
            Seq::Utf8(n) => {
                if (0x80..=0xBF).contains(&b) {
                    if n <= 1 {
                        Seq::Ground
                    } else {
                        Seq::Utf8(n - 1)
                    }
                } else {
                    Self::from_ground(b)
                }
            }
            Seq::Esc => match b {
                b'[' => Seq::Csi,
                b']' | b'P' | b'X' | b'^' | b'_' => Seq::Str,
                0x20..=0x2F => Seq::Esc,
                _ => Seq::Ground,
            },
            Seq::Csi => {
                if (0x40..=0x7E).contains(&b) {
                    Seq::Ground
                } else {
                    Seq::Csi
                }
            }
            // Known limit: an unterminated string holds resizes until BEL, ST,
            // CAN or SUB (not capped, so long OSC 52 payloads stay intact).
            Seq::Str => match b {
                0x07 => Seq::Ground,
                0x1B => Seq::StrEsc,
                _ => Seq::Str,
            },
            Seq::StrEsc => {
                if b == b'\\' {
                    Seq::Ground
                } else {
                    Self::step(Seq::Esc, b)
                }
            }
        }
    }

    fn from_ground(b: u8) -> Seq {
        match b {
            0x1B => Seq::Esc,
            0xC0..=0xDF => Seq::Utf8(1),
            0xE0..=0xEF => Seq::Utf8(2),
            0xF0..=0xF7 => Seq::Utf8(3),
            _ => Seq::Ground,
        }
    }
}

/// The host window's stdout: program output passes through, and a resize
/// request is only inserted between escape sequences.
pub struct Window<W: Write> {
    out: W,
    seq: SeqTracker,
    /// False when the output is not a terminal: a resize request would only land in a file or pipe.
    tty: bool,
    /// Present when the window's title is ours (spec §4.2): the program's own OSC 0/1/2 are taken out.
    titles: Option<Titles>,
    /// A title of our own is up ([`Window::hold_title`]): no other is written until it is let go.
    title_held: Option<String>,
    /// The program set a title in the window since ours went up ([`Window::title_seen`]).
    title_due: bool,
    /// What of a rApp card is in the window.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub card: super::window_card::Drawn,
    /// The window is a tmux pane (headless design §3): tmux takes no `ESC[8;…t`, so a size goes to
    /// `tmux resize-window` instead.
    tmux: Option<Tmux>,
}

/// The tmux pane a window is, and the sizes asked of it.
struct Tmux {
    pane: String,
    /// False in tests: the sizes are only remembered.
    run: bool,
    asked: Vec<(u16, u16)>,
}

/// The pane this process runs in, when it runs in tmux (Linux only: a Mac's terminals are windows of their own).
pub fn tmux_pane() -> Option<String> {
    if !cfg!(target_os = "linux") || std::env::var_os("TMUX").is_none_or(|v| v.is_empty()) {
        return None;
    }
    std::env::var("TMUX_PANE").ok().filter(|p| !p.is_empty())
}

/// The title writer of a window.
struct Titles {
    strip: OscStrip,
    home: PathBuf,
    /// The program's own title, as last seen.
    prog: Option<String>,
    /// The foreground program the title belongs to; set at the first refresh after the title arrived.
    owner: Option<String>,
    /// A title arrived that no refresh has looked at yet.
    fresh: bool,
    written: Option<String>,
    at: Option<Instant>,
}

/// At most one title write per this long.
const TITLE_EVERY: Duration = Duration::from_secs(1);

impl<W: Write> Window<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            seq: SeqTracker::default(),
            tty: true,
            titles: None,
            title_held: None,
            title_due: false,
            card: Default::default(),
            tmux: None,
        }
    }

    /// The window is the tmux pane `pane` (see [`tmux_pane`]); None leaves it a terminal window.
    pub fn tmux(mut self, pane: Option<String>) -> Self {
        self.tmux = pane.map(|pane| Tmux { pane, run: true, asked: Vec::new() });
        self
    }

    /// The sizes asked of the tmux pane so far (tests).
    #[cfg(test)]
    fn tmux_asked(&self) -> Vec<(u16, u16)> {
        self.tmux.as_ref().map(|t| t.asked.clone()).unwrap_or_default()
    }

    /// The window's title becomes `<dir> · <program>`; the program's own title is taken out of what it sees.
    pub fn titles(mut self, home: PathBuf) -> Self {
        self.titles = Some(Titles { strip: OscStrip::default(), home, prog: None, owner: None, fresh: false, written: None, at: None });
        self
    }

    /// A window whose output is not a terminal never gets resize requests.
    pub fn tty(mut self, tty: bool) -> Self {
        self.tty = tty;
        self
    }

    pub fn output(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        let mut kept = Vec::with_capacity(bytes.len());
        let bytes = match self.titles.as_mut() {
            Some(t) => {
                if let Some(p) = t.strip.feed(bytes, &mut kept) {
                    t.prog = Some(p);
                    t.fresh = true;
                }
                &kept[..]
            }
            None => bytes,
        };
        self.out.write_all(bytes)?;
        self.out.flush()?;
        self.seq.feed(bytes);
        Ok(())
    }

    /// Whether the output is a terminal.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn is_tty(&self) -> bool {
        self.tty
    }

    /// Writes bytes of our own, whole sequences only, past the title filter. Only while [`Window::at_rest`].
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn own(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.out.write_all(bytes)?;
        self.out.flush()
    }

    /// Writes `title` and keeps every other title out until [`Window::release_title`]. Only while [`Window::at_rest`].
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn hold_title(&mut self, title: &str) -> std::io::Result<()> {
        (self.title_held, self.title_due) = (Some(title.to_string()), false);
        self.own(&super::window_card::title(title))
    }

    /// The program's output that just went by set a title. Where the program's titles reach the window (it is not ours),
    /// that one has replaced the title held.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn title_seen(&mut self) {
        self.title_due |= self.title_held.is_some() && self.titles.is_none();
    }

    /// Writes the held title again if the program wrote over it. Only while [`Window::at_rest`].
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn title_again(&mut self) -> std::io::Result<()> {
        match self.title_held.clone().filter(|_| std::mem::take(&mut self.title_due)) {
            Some(t) => self.own(&super::window_card::title(&t)),
            None => Ok(()),
        }
    }

    /// Lets the held title go: the window's own comes back at once, when it is ours; else the program's `own` title.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn release_title(&mut self, fg: &Fg, own: Option<&str>, now: Instant) -> std::io::Result<()> {
        self.title_due = false;
        if self.title_held.take().is_none() {
            return Ok(());
        }
        if let Some(t) = self.titles.as_mut() {
            (t.written, t.at) = (None, None);
            self.refresh_title(fg, now)?;
            if self.titles.as_ref().is_some_and(|t| t.written.is_some()) {
                return Ok(());
            }
        }
        let own = own.or_else(|| self.titles.as_ref().and_then(|t| t.prog.as_deref())).unwrap_or("").to_string();
        self.own(&super::window_card::title(&own))
    }

    /// True when the stream is between sequences, where bytes of our own can go in.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub fn at_rest(&self) -> bool {
        self.seq.ground()
    }

    /// True when the program set a title that `refresh_title` has not looked at yet.
    pub fn title_fresh(&self) -> bool {
        self.titles.as_ref().is_some_and(|t| t.fresh)
    }

    /// Writes the title for `fg` if it changed, a second has passed since the last write and the stream is between
    /// sequences; otherwise a later call does it.
    pub fn refresh_title(&mut self, fg: &Fg, now: Instant) -> std::io::Result<()> {
        let Some(t) = self.titles.as_mut() else { return Ok(()) };
        if self.title_held.is_some() {
            return Ok(());
        }
        if t.fresh {
            t.owner = fg.prog.clone();
            t.fresh = false;
        } else if t.prog.is_some() && (fg.shell || fg.prog != t.owner) {
            t.prog = None;
        }
        let Some(title) = compose(&t.home, fg, t.prog.as_deref()) else { return Ok(()) };
        let title: String = title.chars().filter(|c| !c.is_control()).collect();
        if t.written.as_deref() == Some(&title) || !self.seq.ground() {
            return Ok(());
        }
        if t.at.is_some_and(|at| now.saturating_duration_since(at) < TITLE_EVERY) {
            return Ok(());
        }
        t.written = Some(title.clone());
        t.at = Some(now);
        self.out.write_all(format!("\x1b]0;{title}\x07").as_bytes())?;
        self.out.flush()
    }

    /// Writes `ESC[8;rows;colst` if the stream is idle and a size is pending.
    pub fn resize_if_idle(&mut self, fit: &Mutex<Fit>) -> std::io::Result<bool> {
        if !self.tty || !self.seq.ground() {
            return Ok(false);
        }
        let (reset, size) = {
            let mut f = fit.lock().unwrap_or_else(|e| e.into_inner());
            (f.take_reset(), f.take())
        };
        if let Some(t) = self.tmux.as_mut() {
            // The last size asked is the one that stays: the reset's standard size, then the asker's.
            let last = size.or(reset.map(|r| r.then.unwrap_or((STANDARD.0, STANDARD.1))));
            let Some((cols, rows)) = last else { return Ok(false) };
            t.asked.push((cols, rows));
            if t.run {
                let _ = std::process::Command::new("tmux")
                    .args(["resize-window", "-t", &t.pane, "-x", &cols.to_string(), "-y", &rows.to_string()])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
            return Ok(true);
        }
        let mut out = String::new();
        if let Some(r) = reset {
            // To the top left, the standard size, then the asker's (SF-261211-03).
            out.push_str(&format!("\x1b[3;0;0t\x1b[8;{};{}t", STANDARD.1, STANDARD.0));
            if let Some((cols, rows)) = r.then {
                out.push_str(&format!("\x1b[8;{rows};{cols}t"));
            }
        }
        if let Some((cols, rows)) = size {
            out.push_str(&format!("\x1b[8;{rows};{cols}t"));
        }
        if out.is_empty() {
            return Ok(false);
        }
        self.out.write_all(out.as_bytes())?;
        self.out.flush()?;
        Ok(true)
    }

    #[cfg(test)]
    pub fn get_ref(&self) -> &W {
        &self.out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // `hook_cwd` is only on Windows: the update fills it there.
    #[cfg_attr(not(windows), allow(clippy::needless_update))]
    fn fgd(prog: &str, shell: bool) -> Fg {
        Fg { prog: Some(prog.into()), cwd: Some("/h/x".into()), shell, probed: true, pgrp: None, ..Default::default() }
    }

    fn titled() -> Window<Vec<u8>> {
        Window::new(Vec::new()).titles("/h".into())
    }

    #[test]
    fn the_program_s_title_is_replaced_by_ours() {
        let t0 = Instant::now();
        let mut w = titled();
        w.output(b"a\x1b]0;Fix bug\x07b").unwrap();
        w.refresh_title(&fgd("claude", false), t0).unwrap();
        assert_eq!(w.get_ref().as_slice(), "ab\x1b]0;~/x · claude — Fix bug\x07".as_bytes());
    }

    #[test]
    fn a_program_title_goes_when_its_program_does() {
        let t0 = Instant::now();
        let mut w = titled();
        w.output(b"\x1b]0;Fix bug\x07").unwrap();
        assert!(w.title_fresh());
        w.refresh_title(&fgd("claude", false), t0).unwrap();
        assert!(!w.title_fresh());
        assert!(w.get_ref().ends_with("claude — Fix bug\x07".as_bytes()));
        w.refresh_title(&fgd("vim", false), ms(t0, 2000)).unwrap();
        assert!(w.get_ref().ends_with("~/x · vim\x07".as_bytes()));
        w.refresh_title(&fgd("zsh", true), ms(t0, 4000)).unwrap();
        w.refresh_title(&fgd("claude", false), ms(t0, 6000)).unwrap();
        assert!(w.get_ref().ends_with("~/x · claude\x07".as_bytes()));
    }

    #[test]
    fn nothing_is_written_until_something_is_known() {
        let mut w = titled();
        w.refresh_title(&Fg::default(), Instant::now()).unwrap();
        assert!(w.get_ref().is_empty());
    }

    #[test]
    fn a_window_without_titles_is_unchanged() {
        let mut w = Window::new(Vec::new());
        w.output(b"\x1b]0;vim\x07").unwrap();
        w.refresh_title(&fgd("vim", false), Instant::now()).unwrap();
        assert_eq!(w.get_ref().as_slice(), b"\x1b]0;vim\x07");
    }

    #[test]
    fn titles_are_written_once_and_at_most_each_second() {
        let t0 = Instant::now();
        let mut w = titled();
        let a = fgd("zsh", true);
        w.refresh_title(&a, t0).unwrap();
        w.refresh_title(&a, ms(t0, 2000)).unwrap(); // same text: not again
        let one = w.get_ref().len();
        assert_eq!(w.get_ref().as_slice(), "\x1b]0;~/x · zsh\x07".as_bytes());
        let b = fgd("vim", false);
        w.refresh_title(&b, ms(t0, 2500)).unwrap(); // too soon after the first write? no: 2.5 s later
        let two = w.get_ref().len();
        assert!(two > one);
        let c = fgd("less", false);
        w.refresh_title(&c, ms(t0, 3000)).unwrap(); // 0.5 s after: held
        assert_eq!(w.get_ref().len(), two);
        w.refresh_title(&c, ms(t0, 3600)).unwrap(); // the next opportunity
        assert!(w.get_ref().len() > two);
    }

    #[test]
    fn a_title_waits_for_the_end_of_a_sequence() {
        let t0 = Instant::now();
        let mut w = titled();
        w.output(b"\x1b[3").unwrap();
        w.refresh_title(&fgd("zsh", true), t0).unwrap();
        assert_eq!(w.get_ref().as_slice(), b"\x1b[3");
        w.output(b"1m").unwrap();
        w.refresh_title(&fgd("zsh", true), t0).unwrap();
        assert!(w.get_ref().ends_with("\x07".as_bytes()));
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn the_first_fit_view_takes_over() {
        let mut f = Fit::default();
        let a = f.join();
        f.view(a, true, 100, 30, Instant::now());
        assert_eq!(f.take(), Some((100, 30)));
        assert_eq!(f.take(), None);
    }

    #[test]
    fn a_fit_false_view_never_requests() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let a = f.join();
        f.view(a, false, 100, 30, t0);
        f.input(a, t0);
        assert_eq!(f.take(), None);
    }

    #[test]
    fn a_second_viewer_opening_does_not_take_over() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        f.view(a, true, 100, 30, t0);
        f.take();
        f.view(b, true, 80, 20, t0);
        assert_eq!(f.take(), None);
    }

    #[test]
    fn handover_waits_for_two_idle_seconds() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        f.view(a, true, 100, 30, t0);
        f.take();
        f.view(b, true, 80, 20, t0);
        f.input(a, t0);
        f.input(b, ms(t0, 500));
        assert_eq!(f.take(), None);
        f.input(b, ms(t0, 2000));
        assert_eq!(f.take(), Some((80, 20)));
        f.input(b, ms(t0, 2100));
        assert_eq!(f.take(), None);
    }

    #[test]
    fn typing_by_the_actor_does_not_rewrite() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let a = f.join();
        f.view(a, true, 100, 30, t0);
        f.take();
        for n in 1..=3 {
            f.input(a, ms(t0, n * 100));
            assert_eq!(f.take(), None);
        }
    }

    /// Headless design §3: in a tmux pane a size goes to `tmux resize-window`, never into the output.
    #[test]
    fn a_tmux_pane_is_resized_by_tmux_not_by_escape() {
        let t0 = Instant::now();
        let fit = Mutex::new(Fit::default());
        let a = fit.lock().unwrap().join();
        fit.lock().unwrap().view(a, true, 100, 30, t0);
        let mut w = Window::new(Vec::new());
        w.tmux = Some(Tmux { pane: "%1".into(), run: false, asked: Vec::new() });
        assert!(w.resize_if_idle(&fit).unwrap());
        assert!(w.get_ref().is_empty(), "nothing written into the pane");
        assert_eq!(w.tmux_asked(), [(100, 30)]);
        assert!(!w.resize_if_idle(&fit).unwrap(), "nothing pending");
        fit.lock().unwrap().reset(None);
        assert!(w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.tmux_asked(), [(100, 30), STANDARD]);
        // Without tmux the window still gets the escape, as before.
        let mut plain = Window::new(Vec::new()).tmux(None);
        fit.lock().unwrap().view(a, true, 90, 20, ms(t0, 10));
        assert!(plain.resize_if_idle(&fit).unwrap());
        assert_eq!(String::from_utf8_lossy(plain.get_ref()), "\x1b[8;20;90t");
    }

    #[test]
    fn the_actor_s_new_size_applies_but_a_bystander_s_does_not() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        f.view(a, true, 100, 30, t0);
        f.take();
        f.view(b, true, 90, 25, ms(t0, 10));
        assert_eq!(f.take(), None);
        f.view(a, true, 110, 35, ms(t0, 20));
        assert_eq!(f.take(), Some((110, 35)));
    }

    #[test]
    fn turning_fit_on_is_an_operation() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        f.view(a, true, 100, 30, t0);
        f.take();
        f.view(b, false, 80, 20, ms(t0, 10));
        f.view(b, true, 80, 20, ms(t0, 3000));
        assert_eq!(f.take(), Some((80, 20)));
    }

    #[test]
    fn the_actor_leaving_frees_the_seat() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        f.view(a, true, 100, 30, t0);
        f.view(b, true, 70, 20, t0);
        f.take();
        f.leave(a);
        assert_eq!(f.take(), None);
        f.view(b, true, 70, 20, ms(t0, 10));
        assert_eq!(f.take(), Some((70, 20)));
    }

    #[test]
    fn a_window_that_ignores_resizes_hands_the_size_to_the_actor() {
        let t0 = Instant::now();
        let mut f = Fit::default();
        let (a, b) = (f.join(), f.join());
        assert!(!f.hand_to_actor(), "nothing due");
        f.view(a, true, 100, 30, t0);
        f.view(b, true, 80, 20, t0);
        assert!(f.hand_to_actor());
        assert_eq!(f.take(), None, "handed, not left for the window");
        let got = f.asked_of(a, 0).unwrap();
        assert_eq!((got.cols, got.rows), (100, 30));
        assert_eq!(f.asked_of(b, 0), None, "only the actor's viewer");
        assert_eq!(f.asked_of(a, got.seq), None, "once");
        f.view(a, true, 120, 40, t0);
        assert!(f.hand_to_actor());
        assert_eq!(f.asked_of(a, got.seq).map(|n| (n.cols, n.rows)), Some((120, 40)));
    }

    #[test]
    fn sizes_are_floored() {
        let mut f = Fit::default();
        let a = f.join();
        f.view(a, true, 10, 3, Instant::now());
        assert_eq!(f.take(), Some((20, 5)));
    }

    fn pending(c: u16, r: u16) -> Mutex<Fit> {
        let mut f = Fit::default();
        let a = f.join();
        f.view(a, true, c, r, Instant::now());
        Mutex::new(f)
    }

    #[test]
    fn resize_is_written_at_once_when_idle() {
        let fit = pending(100, 30);
        let mut w = Window::new(Vec::new());
        w.output(b"hi").unwrap();
        assert!(w.resize_if_idle(&fit).unwrap());
        assert!(w.get_ref().ends_with(b"\x1b[8;30;100t"));
    }

    #[test]
    fn resize_is_not_written_when_the_output_is_not_a_terminal() {
        let fit = pending(100, 30);
        let mut w = Window::new(Vec::new()).tty(false);
        w.output(b"hi").unwrap();
        assert!(!w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.get_ref().as_slice(), b"hi");
    }

    #[test]
    fn resize_waits_for_an_open_sequence() {
        let fit = pending(100, 30);
        let mut w = Window::new(Vec::new());
        w.output(b"a\x1b[3").unwrap();
        assert!(!w.resize_if_idle(&fit).unwrap());
        assert!(!w.get_ref().windows(2).any(|x| x == b"8;"));
        w.output(b"1mX").unwrap();
        assert!(w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.get_ref().as_slice(), b"a\x1b[31mX\x1b[8;30;100t");
    }

    #[test]
    fn resize_waits_for_a_split_utf8_char() {
        let fit = pending(100, 30);
        let mut w = Window::new(Vec::new());
        w.output(&[0xE4, 0xB8]).unwrap();
        assert!(!w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.get_ref().as_slice(), &[0xE4, 0xB8]);
        w.output(&[0xAD]).unwrap();
        assert!(w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.get_ref().as_slice(), b"\xE4\xB8\xAD\x1b[8;30;100t");
    }

    #[test]
    fn an_osc_title_holds_the_resize_until_bel_or_st() {
        for end in [&b"\x07"[..], &b"\x1b\\"[..]] {
            let fit = pending(100, 30);
            let mut w = Window::new(Vec::new());
            w.output(b"\x1b]0;t").unwrap();
            assert!(!w.resize_if_idle(&fit).unwrap());
            w.output(end).unwrap();
            assert!(w.resize_if_idle(&fit).unwrap());
            let mut want = b"\x1b]0;t".to_vec();
            want.extend_from_slice(end);
            want.extend_from_slice(b"\x1b[8;30;100t");
            assert_eq!(w.get_ref().as_slice(), want.as_slice());
        }
    }

    #[test]
    fn the_tracker_follows_real_terminal_parsing() {
        let cases: &[(&[u8], bool)] = &[
            (b"\x1b\x1b", false),
            (b"\x1b\x1b[", false),
            (b"\x1b[3\x1b[", false),
            (b"\x1b[3\x1b[m", true),
            (b"\x1b[3\x1b]0;title", false),
            (b"\x1b[3\x1b]0;title\x07", true),
            (b"\x1b]0;t\x1b[0", false),
            (b"\x1b]0;t\x1b[0m", true),
            (b"\x1b]0;t\x1b[", false),
            (b"\x1b]0;t\x1b\\", true),
            (b"\x1b[3\x18", true),
            (b"\x1b[3\x1a", true),
            (b"\x1b]0;t\x18", true),
            (b"\x1b]0;t\x1a", true),
            (&[0xE4, 0x18], true),
            (&[0xE4, 0x1A], true),
            (b"\x1b(", false),
            (b"\x1b(B", true),
            (b"\x1bPq\x1b", false),
            (b"\x1bPq\x1b\\", true),
            (&[0xE4, 0x1B], false),
            (&[0xE4, 0x1B, b'c'], true),
            (b"abc\x1b", false),
        ];
        for (bytes, ground) in cases {
            let mut t = SeqTracker::default();
            t.feed(bytes);
            assert_eq!(t.ground(), *ground, "{bytes:?}");
        }
    }

    #[test]
    fn nothing_pending_writes_nothing() {
        let fit = Mutex::new(Fit::default());
        let mut w = Window::new(Vec::new());
        w.output(b"x").unwrap();
        assert!(!w.resize_if_idle(&fit).unwrap());
        assert_eq!(w.get_ref().as_slice(), b"x");
    }
}
