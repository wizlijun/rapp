pub mod ai;
pub mod archive;
pub mod ask;
pub mod autotag;
#[cfg(windows)]
pub mod conpty;
pub mod consent;
pub mod console;
pub mod convo;
pub mod fg;
mod front;
#[cfg(windows)]
mod fg_win;
pub mod first_in;
pub mod fit;
pub mod ghostty_size;
pub mod grid;
pub mod hist;
pub mod holder;
pub mod input_box;
pub mod launch;
pub mod launch_win;
pub mod local;
pub mod mask;
pub mod park;
pub mod saved;
pub mod clip;
pub mod pr;
pub mod ps;
pub mod record;
pub mod records;
pub mod reply;
pub mod reports;
pub mod resume;
pub mod shell;
pub mod st;
pub mod start_ask;
pub mod sweep;
pub mod sysdialog;
pub mod title;
pub mod view;
pub mod window_card;
pub mod wintitle;
pub mod win_words;

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, watch};

/// What a `run` is called and what it runs. Only the name changes, by a rename, and `base` with it.
pub struct Meta {
    /// The stable id of the session, made at start.
    pub key: String,
    /// Whether `hist/<key>.jsonl` is this terminal's to write: it claimed the key, or was restored with it (the file may
    /// then not be there yet). False when no key could be claimed: a file that is there all the same is not its own.
    pub timeline: bool,
    pub name: Mutex<String>,
    /// The name it was to have, when another had it and it got a number behind it (`w` of `w-2`). Locked after `name`.
    pub base: Mutex<Option<String>>,
    pub command: String,
    /// The shell a snapshot names.
    pub shell: String,
    /// The Unix second it was opened; of a restored one, the first time.
    pub started: u64,
    pub pid: u32,
    pub ticket: Option<String>,
    /// True once the name was given by hand (`run --name` or a rename): the program's title is then not reported.
    pub named: AtomicBool,
    /// The terminal that opened this one with a command; none when a person did.
    pub by: Option<crate::by::By>,
}

/// What `run`'s tasks share: the emulator, how to reach the program, and who is watching.
pub struct Shared {
    /// Never held across an `.await`.
    pub emu: Mutex<grid::Emu>,
    /// Bumped on new output or a size change.
    pub rev: watch::Sender<u64>,
    /// Bytes for the pty. Whoever sends some holds [`Shared::fill_line`]'s guard (or `shell`) while it does.
    pub input: mpsc::UnboundedSender<Vec<u8>>,
    pub meta: Meta,
    pub viewers: AtomicU32,
    /// Becomes true when the program has ended.
    pub ended: watch::Sender<bool>,
    /// The Unix second of the last output.
    pub activity: AtomicU64,
    /// Which viewer's size the host window follows.
    pub fit: Mutex<fit::Fit>,
    /// The program's own status, kept by the output pump; the main loop takes away what a killed program left.
    pub ps: Mutex<Option<ps::Ps>>,
    /// What `ps` is made from; none when the program's status is off, or failed. Locked after `ps`, before `shell`.
    pub tracker: Mutex<Option<ps::Tracker>>,
    /// The title the program set (OSC 0/1/2), cleaned; kept by the output pump.
    pub title: Mutex<Option<String>>,
    /// The foreground program and its directory, probed once a second by the holder.
    pub fg: Mutex<fg::Fg>,
    /// Bumped whenever `fg` changed. The title composer (a later task) subscribes with `fg_rev.subscribe()`.
    pub fg_rev: watch::Sender<u64>,
    /// Which model the AI CLI in front runs on: what it was started with, read when it came to the front, and the status
    /// line's record of this terminal.
    pub ai: Mutex<ai::Watch>,
    /// What the shell hook reported; kept by the output pump.
    pub shell: Mutex<shell::ShellState>,
    /// How the programs say their sessions are taken up again (OSC 7577); none when that is off, or failed. No other
    /// lock is taken while it is held.
    pub resumes: Mutex<Option<pr::Table>>,
    /// The Unix second of the last input (keyboard or viewer); 0 for never.
    pub input_at: AtomicU64,
    /// The Unix millisecond of the last input, for `reply`'s typed check (`input_at` is whole seconds).
    pub input_ms: AtomicU64,
    /// The Unix second a person last typed (the window's keyboard or a viewer, not a program's `reply`/`say`); 0 for never.
    /// The Host's maze tells the owner by it.
    pub typed_at: AtomicU64,
    /// The Unix millisecond at which the current `ps.seq` was set; 0 when there is no status.
    pub seq_ms: AtomicU64,
    /// The Unix millisecond at which the program last went to `working`, after the last input before that; 0 for never.
    pub working_ms: AtomicU64,
    /// The rest of a reply that takes more than one step. Locked after `ps` and `shell`.
    pub next: Mutex<Option<reply::Step>>,
    /// How often `ps` changed (`ps.seq`), its going away counted: the program's part of [`st::St::seq`]. Set under `ps`.
    pub ps_seq: AtomicU64,
    /// The shell's hook spoke after the program's last report ([`ps::Tracker::shell_last`]). Set under `ps`.
    pub shell_last: AtomicBool,
    /// Bumped whenever anything a snapshot holds changes: shell state, name, foreground program or directory.
    pub dirty: watch::Sender<u64>,
    /// The last text a program set the clipboard to (OSC 52); a viewer is told of the ones set while it watches.
    pub clip: watch::Sender<std::sync::Arc<str>>,
    /// The holder's own window tty (`ttyname(0)`, read once at start); none when not a tty.
    pub tty: Option<String>,
    /// The holder's `TERM_PROGRAM` (read once at start); none when unset or empty.
    pub term_program: Option<String>,
    /// The pty's master and the pid of the program the holder started in it: who is in front is looked up there.
    #[cfg(unix)]
    pub pty: std::sync::OnceLock<(std::os::fd::OwnedFd, u32)>,
    /// The pid of the program the holder started inside ConPTY on Windows (root of OSC 7577 ancestry checks).
    #[cfg(windows)]
    pub child_pid: std::sync::OnceLock<u32>,
    /// What the snapshot has as [`first`](saved::Snapshot::first).
    pub first: Mutex<Option<String>>,
    /// Notified by the `end` op; the run loop then ends like a closed window.
    pub end: tokio::sync::Notify,
    /// Whose command the first `end` op came from; none in it for a person's.
    pub end_by: std::sync::OnceLock<Option<crate::by::By>>,
    /// A `park` is under way (it may tag the conversation and wait for that): a second one is refused.
    pub parking: AtomicBool,
    /// The conversation is being given a tag on its own ([`autotag`]): one at a time.
    pub tagging: AtomicBool,
    /// How many times the program in front was tried ([`autotag::TRIES`]).
    pub tag_tries: std::sync::atomic::AtomicU8,
    /// That program, and since when (Unix ms) it is the one.
    pub tag_prog: Mutex<autotag::Seen>,
    /// rApp's `local/` directory, where `host-now.json` says which terminal is the Host's: never tagged by [`autotag`], as the
    /// Host component types into it.
    pub local: Option<std::path::PathBuf>,
    /// The run ends as it was put away (`park`), to be taken up again: told as `parked` rather than `ended`. Set only once the
    /// `park` is done and answers, and only when no `end` came first.
    pub parked: AtomicBool,
    /// How a restored terminal's pre-typed command takes its program's conversation up ([`resume::Fill::how`]), `none` when it
    /// pre-types none; set once, before the first status. Empty for a terminal that was not restored.
    pub filled: std::sync::OnceLock<&'static str>,
    /// Notified at each shell prompt (`OSC 133;A`); a restored terminal pre-types its command after the first.
    pub prompted: tokio::sync::Notify,
    /// The line the cursor is in ends as a question for a secret does ([`grid::asks`]). Set whenever `emu` changed, so that
    /// nobody who types has to wait for that.
    pub secret_asked: AtomicBool,
    /// Where what happens is told for the timeline; empty when this terminal has none.
    pub tap: std::sync::OnceLock<record::Tap>,
    /// The rApp card shown in the window; none when none waits there. Locked before `window_answer`.
    pub window_card: Mutex<Option<window_card::Up>>,
    /// What the window's own keyboard answered to a card, until another card or none is shown.
    pub window_answer: Mutex<Option<window_card::WindowAnswer>>,
    /// The card typing in the window put off there ([`window_card::puts_off`]): it is not shown again; 0 for none.
    pub window_off: AtomicU64,
    /// This holder runs under another one ([`window_card::under_holder`]): its window never shows or answers a card.
    pub nested: bool,
    /// The directory it was opened in, once it is known: a path on its screen may be written from there.
    pub start_dir: std::sync::OnceLock<std::path::PathBuf>,
    /// Which conversation the program is in, as the timeline's thread found it, and as `park` tagged it (also without a timeline).
    /// Otherwise empty without a timeline, or while it is switched off.
    pub convo: Mutex<convo::Now>,
    /// What the window sent by itself in its first seconds, by kind ([`first_in`]); for a while.
    pub first_in: Mutex<first_in::FirstIn>,
}

/// What is sent to the program, for the timeline.
pub enum Heard<'a> {
    /// A text in one piece; an empty one has only keys with it.
    Text(&'a str),
    /// Single keys. Which, is not told.
    Keys,
    /// A text, part of which came while the program hid its input.
    Hidden,
}

impl Meta {
    pub fn name(&self) -> String {
        self.name.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The name and `base`, of one moment.
    pub fn names(&self) -> (String, Option<String>) {
        let name = self.name.lock().unwrap_or_else(|e| e.into_inner());
        (name.clone(), self.base.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    /// Somebody calls it `name`.
    pub fn rename(&self, name: String) {
        let mut held = self.name.lock().unwrap_or_else(|e| e.into_inner());
        *self.base.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *held = name;
        self.named.store(true, Ordering::Relaxed);
    }
}

impl Shared {
    /// Notes that input just went to the program.
    pub fn note_input(&self) {
        let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        self.input_at.store(d.as_secs(), Ordering::Relaxed);
        self.input_ms.store(d.as_millis() as u64, Ordering::Relaxed);
    }

    /// Notes that a person just typed: input, and `typed_at`.
    pub fn note_typed(&self) {
        self.note_input();
        self.typed_at.store(self.input_at.load(Ordering::Relaxed), Ordering::Relaxed);
    }

    /// Tells the timeline what is about to be sent to `input`; `line` is what `shell` holds, for a text before that is noted there
    /// ([`Shared::typed`]). Not after it was sent: a program that has its password may show its input again at once.
    pub fn hear(&self, line: &shell::ShellState, what: Heard) {
        if let Some(tap) = self.tap.get() {
            match what {
                Heard::Text(t) if !t.is_empty() => {
                    if !self.may_tell() {
                        return;
                    }
                    let in_front = self.shell_in_front();
                    // At its prompt the shell reports the command itself, and what may hold a secret is left out of that. What it
                    // reports is not enough to know: bash leaves runs out, and the text is then for the program.
                    if line.hooked && line.marked && !line.ran && !line.norun && in_front {
                        return;
                    }
                    // Typed ahead, the next command looks like an answer to the one that runs. So does one at a prompt that the
                    // hook did not mark as a new line.
                    let (edits, collects) = (in_front && line.running.is_none(), self.collects_lines());
                    if (line.hooked || line.hook) && (collects || edits) {
                        // Behind what is in the line already, half a command does not look like one with a secret. Where the
                        // hook marks no line, it is not known whether there is anything.
                        let goes_on = if collects { line.half } else { line.marked && !line.empty };
                        tap.ahead(t, goes_on);
                    } else {
                        tap.text(t);
                    }
                }
                Heard::Text(_) | Heard::Keys => {
                    if tap.wants_keys() && !self.hides_input() {
                        tap.keys();
                    }
                }
                Heard::Hidden => {}
            }
        }
    }

    /// Whether a text that comes now may go into a timeline, and there is one.
    pub fn may_tell(&self) -> bool {
        self.tap.get().is_some_and(|t| t.is_on()) && !self.hides_input()
    }

    /// Whether the process group in front is that of the terminal's own shell, now. Processes are not looked at on Unix,
    /// unlike for `fg`: that is too slow for who types, and too old in between.
    fn shell_in_front(&self) -> bool {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            self.pty.get().is_some_and(|(fd, shell)| {
                // SAFETY: the descriptor is open as long as `self`.
                let g = unsafe { libc::tcgetpgrp(fd.as_raw_fd()) };
                g > 0 && g as u32 == *shell
            })
        }
        #[cfg(not(unix))]
        {
            let fg = self.fg.lock().unwrap_or_else(|e| e.into_inner());
            fg.probed && fg.shell
        }
    }

    /// Whether what is typed now may be a password: the terminal driver collects a line and does not show it; or it hands on key
    /// by key and shows none, as for every full-screen program and every prompt, and the program asks for something. That is how
    /// a question on the other side of `ssh` looks, and one that shows stars. Also when it cannot be told on Unix.
    pub fn hides_input(&self) -> bool {
        #[cfg(unix)]
        return self.termios().is_none_or(|t| {
            let on = |flag| t.c_lflag & flag != 0;
            !on(libc::ECHO) && (on(libc::ICANON) || self.secret_asked.load(Ordering::Relaxed))
        });
        #[cfg(not(unix))]
        self.secret_asked.load(Ordering::Relaxed)
    }

    /// The command line as the shell hook keeps it, locked: whoever sends bytes that are not typing (the window's own
    /// reports) holds it as [`Shared::fill_line`]'s guard is held, but leaves the line as it is.
    pub fn line(&self) -> MutexGuard<'_, shell::ShellState> {
        self.shell.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Notes that `bytes` are about to be sent to `input`: the command line is not empty any more. Hold the guard
    /// until they are, so that `reply` cannot find the line empty with these bytes already on their way.
    pub fn fill_line(&self, bytes: &[u8]) -> MutexGuard<'_, shell::ShellState> {
        let mut line = self.shell.lock().unwrap_or_else(|e| e.into_inner());
        self.typed(&mut line, bytes);
        line
    }

    /// [`Shared::fill_line`] for who has `shell` locked already.
    pub fn typed(&self, line: &mut shell::ShellState, bytes: &[u8]) {
        // Only bash: what Ctrl-O puts in the line of another shell is there before its hook looks.
        let to_bash = bytes.contains(&shell::CTRL_O) && {
            // Now: a program may have started since the last look. What bash reports does not tell, it leaves runs out.
            #[cfg(unix)]
            holder::fresh_fg(self);
            let fg = self.fg.lock().unwrap_or_else(|e| e.into_inner());
            holder::own_shell(&fg) && fg.prog.as_deref() == Some("bash") && !self.driver_takes_ctrl_o()
        };
        line.typed(bytes, to_bash, self.ahead(bytes));
    }

    /// From where on `bytes` are typed ahead of a prompt. All of them while the driver collects lines, as it does
    /// between a shell's prompts; a shell at its prompt and programs like Claude Code read key by key. At the prompt,
    /// those behind an Enter. The window's own reports are no text, and must not keep a prompt from being empty: some
    /// come just after the program that asked for them has ended.
    fn ahead(&self, bytes: &[u8]) -> usize {
        #[cfg(unix)]
        if !reports::only_reports(bytes) {
            if self.collects_lines() {
                return 0;
            }
            let ran = bytes.iter().position(|b| matches!(b, b'\r' | b'\n')).map_or(bytes.len(), |i| i + 1);
            if ran < bytes.len() {
                holder::fresh_fg(self);
                if holder::own_shell(&self.fg.lock().unwrap_or_else(|e| e.into_inner())) {
                    return ran;
                }
            }
        }
        bytes.len()
    }

    /// Whether the terminal driver collects whole lines now, rather than hand on key by key. Not known on Windows.
    fn collects_lines(&self) -> bool {
        #[cfg(unix)]
        return self.termios().is_some_and(|t| t.c_lflag & libc::ICANON != 0);
        #[cfg(not(unix))]
        false
    }

    /// The terminal driver's settings now; none before the pty is there.
    #[cfg(unix)]
    fn termios(&self) -> Option<libc::termios> {
        use std::os::fd::AsRawFd;
        let (fd, _) = self.pty.get()?;
        // SAFETY: a termios is plain numbers; tcgetattr fills it in.
        let mut t: libc::termios = unsafe { std::mem::zeroed() };
        (unsafe { libc::tcgetattr(fd.as_raw_fd(), &mut t) } == 0).then_some(t)
    }

    /// Whether the terminal driver keeps Ctrl-O for itself (macOS, unless `stty discard undef`).
    fn driver_takes_ctrl_o(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self
            .termios()
            .is_some_and(|t| t.c_lflag & libc::IEXTEN != 0 && t.c_cc[libc::VDISCARD] == shell::CTRL_O);
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// Whether the terminal's own shell is in front, at a prompt with nothing typed; `line` is what `shell` holds.
    pub fn at_empty_prompt(&self, line: &shell::ShellState) -> bool {
        line.empty && !line.prefill && holder::own_shell(&self.fg.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// [`Shared::put_ps`] for a test that has not `ps` locked, as for a status the program just reported.
    #[cfg(test)]
    pub fn set_ps(&self, new: Option<ps::Ps>) {
        self.put_ps(&mut self.ps.lock().unwrap_or_else(|e| e.into_inner()), new, false);
    }

    /// Replaces the program's status (`ps` is what `self.ps` holds; none when it has none, or can no longer be
    /// followed), and whether the shell spoke after it; when its `seq` moved, notes the millisecond the new question
    /// began.
    pub fn put_ps(&self, ps: &mut Option<ps::Ps>, new: Option<ps::Ps>, shell_last: bool) {
        self.shell_last.store(shell_last, Ordering::Relaxed);
        if let Some(tap) = self.tap.get() {
            // While it works the number moves with its progress, which is of no interest. No status has the number 0.
            let turn = |p: &Option<ps::Ps>| p.as_ref().map(|p| if p.state == "working" { 0 } else { p.seq });
            if turn(&new) != turn(ps) {
                tap.state(new.as_ref());
            }
        }
        match (&new, ps.as_ref()) {
            (Some(n), _) => self.ps_seq.store(n.seq, Ordering::Relaxed),
            // The tracker counts its going away too: the next one's is higher still.
            (None, Some(o)) => self.ps_seq.store(o.seq + 1, Ordering::Relaxed),
            (None, None) => {}
        }
        // Never at or before the last input: that input came earlier, so it must not count as typed over this question (or
        // while it works) even when both land in one millisecond.
        let after_input = || {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            now.max(self.input_ms.load(Ordering::Relaxed) + 1)
        };
        let ms = match &new {
            None => 0,
            Some(n) if ps.as_ref().is_some_and(|o| o.seq == n.seq) => self.seq_ms.load(Ordering::Relaxed),
            Some(_) => after_input(),
        };
        self.seq_ms.store(ms, Ordering::Relaxed);
        let works = |p: Option<&ps::Ps>| p.is_some_and(|p| p.state == "working");
        if works(new.as_ref()) && !works(ps.as_ref()) {
            self.working_ms.store(after_input(), Ordering::Relaxed);
        }
        *ps = new;
    }

    /// What the box on the screen of OpenCode, Codex, dsh-tui or Gemini CLI asks.
    pub fn asks(&self, app: Option<&str>) -> Option<ask::Seen> {
        self.on_screen(|s| match app {
            Some("opencode") => ask::opencode(&s.lines, s.cols),
            Some("codex") => ask::codex(&s.lines, s.cols),
            Some("dsh") => ask::dsh(&s.lines, s.cols),
            Some(ps::GEMINI) => ask::gemini(&s.lines, s.cols),
            _ => None,
        })
        .flatten()
    }

    /// `f` of the screen; none while a redraw is under way. `emu` is locked after `ps` and `shell`.
    pub fn on_screen<T>(&self, f: impl FnOnce(&crate::screen::Screen) -> T) -> Option<T> {
        self.settled(grid::Emu::screen, f)
    }

    /// [`Shared::on_screen`] for the screen as plain text, with the cursor ([`grid::Emu::page`] with no history).
    pub fn on_page<T>(&self, f: impl FnOnce(&grid::Page) -> T) -> Option<T> {
        self.settled(|e| e.page(0), f)
    }

    /// `f` of what `take` takes of the emulator, unless a redraw is under way; none as well when either panics.
    fn settled<S, T>(&self, take: impl FnOnce(&grid::Emu) -> S, f: impl FnOnce(&S) -> T) -> Option<T> {
        // Nothing the program draws may end the output pump.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let s = {
                let emu = self.emu.lock().unwrap_or_else(|e| e.into_inner());
                (!emu.sync_pending()).then(|| take(&emu))
            };
            s.map(|s| f(&s))
        }))
        .ok()
        .flatten()
    }

    /// How to take this terminal up again, as its programs reported it: for the snapshot and the status. None when that
    /// may not be stored. With no report, the one it was restored with, while that still waits for the user.
    pub fn resume(&self) -> Option<saved::Resume> {
        // Before the records: it goes only after the first of them is in, so one of the two is always seen.
        let waiting = self.shell.lock().unwrap_or_else(|e| e.into_inner()).pending_resume.clone();
        let resumes = self.resumes.lock().unwrap_or_else(|e| e.into_inner());
        match resumes.as_ref().and_then(|t| t.choice()) {
            Some(r) => saved::Resume::of(&r.argv, r.cwd.as_deref(), r.at),
            None => waiting,
        }
    }

    /// Tells snapshot writers something changed.
    pub fn touch(&self) {
        self.dirty.send_modify(|v| *v += 1);
    }

    pub fn status(&self) -> local::Status {
        // Before any lock below: it takes `shell` and `resumes` itself.
        let resume = self.resume().is_some();
        let first = self.first.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let fg = self.fg.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let ai = self.ai.lock().unwrap_or_else(|e| e.into_inner()).now(fg.prog.as_deref(), fg.pgrp);
        let s = self.emu.lock().unwrap_or_else(|e| e.into_inner()).screen();
        let held = self.ps.lock().unwrap_or_else(|e| e.into_inner());
        // Under both locks, so that `ps`, `prompt` and `st` are of one moment: the pump holds `ps` until a read is in both.
        let (prompt, st, need, unhooked) = {
            let line = self.shell.lock().unwrap_or_else(|e| e.into_inner());
            (self.at_empty_prompt(&line), self.st_with(&held, &line), line.need.clone(), !line.hooked)
        };
        // Only while the shell is in front: a program there has taken over.
        let need = need.filter(|_| !(fg.probed && !fg.shell));
        let ps = held.clone();
        drop(held);
        let (name, base) = self.meta.names();
        local::Status {
            v: local::LOCAL_V,
            name,
            command: self.meta.command.clone(),
            cols: s.cols,
            rows: s.rows,
            activity: self.activity.load(Ordering::Relaxed),
            viewers: self.viewers.load(Ordering::Relaxed),
            pid: self.meta.pid,
            ticket: self.meta.ticket.clone(),
            key: Some(self.meta.key.clone()),
            ps,
            title: if self.meta.named.load(Ordering::Relaxed) { None } else { self.title.lock().unwrap_or_else(|e| e.into_inner()).clone() },
            fg: fg.prog.clone(),
            cwd: fg.cwd.as_ref().map(|p| p.to_string_lossy().into_owned()),
            shell: fg.probed.then_some(fg.shell),
            tty: self.tty.clone(),
            term_program: self.term_program.clone(),
            input: self.input_at.load(Ordering::Relaxed),
            typed: Some(self.typed_at.load(Ordering::Relaxed)),
            reply: true,
            prompt: Some(prompt),
            unhooked,
            // Not under the locks above: the screen is looked at on its own, as `skip` does.
            start_ask: unhooked && start_ask::asks(self),
            by: self.meta.by.clone(),
            st,
            say: true,
            base,
            resume,
            shown: self.window_card.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|u| u.card.seq),
            answer: *self.window_answer.lock().unwrap_or_else(|e| e.into_inner()),
            nested: self.nested,
            filled: self.filled.get().map(|f| f.to_string()),
            first,
            started: self.meta.started,
            ai,
            need,
            first_in: self.first_in.lock().unwrap_or_else(|e| e.into_inner()).told(first_in_now()),
            ps_lost: self.tracker.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(ps::Tracker::lost_told),
        }
    }
}

/// The Unix millisecond, for [`first_in`].
fn first_in_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}
