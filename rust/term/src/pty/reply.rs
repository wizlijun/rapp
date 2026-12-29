//! A reply to a session with no view open.
//!
//! The bytes go straight into `shared.input`, like the local keyboard: no `view`, no `fit`, no viewer count, so the
//! host window keeps its size and whoever it follows. With a `seq` the reply is for one status snapshot: it is
//! refused when the snapshot moved on, or when somebody typed into the session since that state began. With
//! `when: "prompt"` it is a command for the shell: refused unless the shell is at an empty prompt. The `rapp term`
//! commands send a [`Say`] instead, always for one state as they see it ([`super::st`]).

use super::ask;
use super::grid::Modes;
use super::shell::ShellState;
use super::{Heard, Shared};
use crate::keys;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most text one reply carries, in UTF-8 bytes. More is refused, never cut short.
pub const MAX_TEXT: usize = 3000;
/// The most keys one [`Say`] carries.
pub const MAX_KEYS: usize = 100;
/// The refusal of what was only for an empty prompt.
pub const NOT_AT_PROMPT: &str = "not at an empty prompt";

/// The one key of a reply that allows, once, what OpenCode asks (`ps.ask`). No key of any keyboard, so a `rapp-term`
/// that does not know it refuses it.
pub const ALLOW_ONCE: &str = "Opencode-Allow-Once";
/// The start of the one key of a reply that presses the button named behind it.
pub const PRESS: &str = "Opencode-Press:";
/// The one key of a reply that goes back from what "Always allow" would allow to the first button.
pub const BACK: &str = "Opencode-Back";
/// The one key of a reply that refuses it: Esc, and Enter where OpenCode then asks what to do instead.
pub const REJECT: &str = "Opencode-Reject";
/// How long the second step of a reply may take to become possible, in milliseconds.
const STEP_MS: u64 = 3000;

/// What must hold, at the moment the bytes go, for a reply to be sent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// The terminal's own shell is in front, at a prompt with nothing typed.
    Prompt,
}

/// What a reply asks for. Text goes first (bracketed when the program asked for it), then `enter`, then `keys`.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct Reply {
    /// The `ps.seq` the sender saw; none sends whatever the state.
    #[serde(default)]
    pub seq: Option<u64>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub enter: bool,
    #[serde(default)]
    pub keys: Vec<String>,
    #[serde(default)]
    pub when: Option<When>,
}

/// Checks and sends `r`. The error is the answer line for the client.
pub fn apply(shared: &Shared, r: &Reply) -> Result<(), Value> {
    let modes = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).modes();
    let alone = |key: &str| r.seq.is_some() && r.text.is_none() && !r.enter && r.keys == [key];
    let button = r.keys.first().filter(|k| alone(k)).and_then(|k| match k.as_str() {
        ALLOW_ONCE => Some(Button::Press(ask::ALLOW_ONCE)),
        REJECT => Some(Button::Refuse),
        BACK => Some(Button::Back),
        k => k.strip_prefix(PRESS).map(|b| if b == ask::REJECT { Button::Refuse } else { Button::Press(b) }),
    });
    let mut b = match button {
        Some(_) => vec![],
        None => bytes(r.text.as_deref(), r.enter, &r.keys, modes)?,
    };
    let mut next = None;
    // Held while the bytes are queued, so the output pump cannot move the snapshot between the check and the send.
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    // So is the command line, which all other input is queued under: none can come between the checks and the send.
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    if r.when == Some(When::Prompt) && !shared.at_empty_prompt(&line) {
        return Err(json!({ "error": NOT_AT_PROMPT }));
    }
    if let Some(want) = r.seq {
        let Some(p) = ps.as_ref() else {
            return Err(json!({ "error": "changed", "seq": null }));
        };
        if p.seq != want {
            return Err(json!({ "error": "changed", "seq": p.seq, "state": p.state }));
        }
        if typed_since(shared) {
            return Err(json!({ "error": "typed", "seq": p.seq }));
        }
        if let Some(button) = button {
            // Not "changed": the phone would offer the button again at once.
            let (keys, then) = push(shared, p, button).ok_or_else(|| json!({ "error": "other screen", "seq": p.seq }))?;
            b = bytes(None, false, &keys, modes)?;
            next = then;
        }
    }
    shared.hear(&line, Heard::Text(r.text.as_deref().unwrap_or_default()));
    send(shared, &mut line, b)?;
    let at = shared.input_ms.load(Ordering::Relaxed);
    *shared.next.lock().unwrap_or_else(|e| e.into_inner()) = next.map(|what| Step { at, what });
    Ok(())
}

/// What a reply does with OpenCode's box.
enum Button<'a> {
    Press(&'a str),
    Back,
    Refuse,
}

/// The keys for `button`, and what is to be done once the screen shows what they did. None when the box on the screen
/// is not the one `ps` shows, or it is not to be pressed there: the mouse moves OpenCode's focus with no typing and no
/// report, so only the screen can tell what Enter would do.
fn push(shared: &Shared, ps: &super::ps::Ps, button: Button) -> Option<(Vec<String>, Option<What>)> {
    if !ps.reads_screen() {
        return None;
    }
    if let Button::Refuse = button {
        return Some((vec!["Esc".into()], Some(What::Refuse)));
    }
    let (now, shown) = (shared.asks(ps.app.as_deref())?, ps.ask.as_ref()?);
    let (mut ask, focus) = (now.ask, now.focus?);
    if ask.is_scope() {
        // What the snapshot knows beyond the screen: the command, and whether that was shown whole.
        ask.of.clone_from(&shown.of);
        ask.whole &= shown.whole;
        if (&ask.kind, &ask.text, &ask.buttons) != (&shown.kind, &shown.text, &shown.buttons) {
            return None;
        }
    } else if ask != *shown {
        return None;
    }
    let enter = || Some((vec!["Enter".into()], None));
    match (button, ask.kind.as_str()) {
        (Button::Back, "scope") => Some((moves(focus, 0, ask.buttons.len()), None)),
        // The card shows what this button allows, and offers no other.
        (Button::Press(b), "scope") if ask.whole && ask.buttons[focus] == b => enter(),
        (Button::Press(b), "command") if ask.whole => {
            let to = ask.buttons.iter().position(|have| have == b)?;
            match (b == ask::ALWAYS_ALLOW, to == focus) {
                // Never pressed from here: what it would allow is shown first, as another question.
                (true, true) => None,
                (true, false) => Some((moves(focus, to, ask.buttons.len()), None)),
                (false, true) => enter(),
                (false, false) => Some((moves(focus, to, ask.buttons.len()), Some(What::Press { seq: ps.seq, ask, to }))),
            }
        }
        _ => None,
    }
}

/// The arrow keys from one button to another of `n`, the shorter way: the focus goes round at both ends.
fn moves(from: usize, to: usize, n: usize) -> Vec<String> {
    let (right, left) = ((to + n - from) % n, (from + n - to) % n);
    let (key, times) = if right <= left { ("Right", right) } else { ("Left", left) };
    vec![key.into(); times]
}

/// What is still to be done of a reply, once the screen shows that it can be.
pub struct Step {
    /// The `input_ms` of its first key.
    pub at: u64,
    what: What,
}

enum What {
    /// Enter, where OpenCode asks what to do instead: a subagent's request is not refused by Esc alone.
    Refuse,
    /// Enter, when the focus is on button `to` and all else is as it was.
    Press { seq: u64, ask: ask::Ask, to: usize },
}

/// The next step of a reply, if the screen is ready for it. Not when anybody typed since.
pub fn finish(shared: &Shared) {
    if shared.next.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        return;
    }
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    let mut next = shared.next.lock().unwrap_or_else(|e| e.into_inner());
    let Some(step) = next.as_ref() else { return };
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let mut over = now > step.at + STEP_MS || shared.input_ms.load(Ordering::Relaxed) != step.at || !ps.as_ref().is_some_and(|p| p.reads_screen());
    let there = !over
        && match &step.what {
            What::Refuse => shared.on_screen(|s| ask::confirms_rejection(&s.lines)) == Some(true),
            What::Press { seq, ask, to } => {
                let seen = shared.asks(ps.as_ref().and_then(|p| p.app.as_deref()));
                over = ps.as_ref().is_none_or(|p| p.seq != *seq) || seen.as_ref().is_some_and(|s| s.ask != *ask);
                !over && seen.is_some_and(|s| s.focus == Some(*to))
            }
        };
    if over || there {
        *next = None;
    }
    if there {
        let _ = send(shared, &mut line, b"\r".to_vec());
    }
}

/// The bytes of one reply, in their order. The error is the answer line for the client.
pub(super) fn bytes(text: Option<&str>, enter: bool, keys: &[String], modes: Modes) -> Result<Vec<u8>, Value> {
    if text.is_some_and(|t| t.len() > MAX_TEXT) {
        return Err(json!({ "error": "too long" }));
    }
    let mut b = Vec::new();
    if let Some(t) = text.filter(|t| !t.is_empty()) {
        if modes.bracketed_paste {
            b.extend_from_slice(b"\x1b[200~");
        }
        b.extend_from_slice(t.as_bytes());
        if modes.bracketed_paste {
            b.extend_from_slice(b"\x1b[201~");
        }
    }
    if enter {
        b.push(b'\r');
    }
    for k in keys {
        match keys::to_bytes(k, modes) {
            Some(k) => b.extend(k),
            None => return Err(json!({ "error": "unknown key" })),
        }
    }
    if b.is_empty() {
        return Err(json!({ "error": "empty" }));
    }
    Ok(b)
}

/// Whether somebody typed since this very question began (`since` outlives a same-state question).
pub(super) fn typed_since(shared: &Shared) -> bool {
    shared.input_ms.load(Ordering::Relaxed) >= shared.seq_ms.load(Ordering::Relaxed)
}

/// Queues `b` for who has `ps` locked, and `shell` (`line`), since its checks.
pub(super) fn send(shared: &Shared, line: &mut ShellState, b: Vec<u8>) -> Result<(), Value> {
    // Noted before the bytes go, still under the lock: a program that asks again at once cannot set its new
    // question's time before this reply's.
    shared.note_input();
    shared.typed(line, &b);
    shared.input.send(b).map_err(|_| json!({ "error": "ended" }))
}

/// Text for who saw the state `seq`, from a `rapp term` command.
#[derive(Debug, Default, Clone, PartialEq, Deserialize)]
pub struct Say {
    /// The [`St::seq`](super::st::St) the sender saw; none when it saw no state.
    #[serde(default)]
    pub seq: Option<u64>,
    /// It is meant as the answer to the question the program asks.
    #[serde(default)]
    pub answer: bool,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub enter: bool,
    #[serde(default)]
    pub keys: Vec<String>,
    /// For the command a new terminal is opened with.
    #[serde(default)]
    pub when: Option<When>,
    /// Not sent when anything was typed into the terminal less than this many milliseconds ago (`rapp host send`: not
    /// while somebody is typing). Checked under the same locks as the send.
    #[serde(default)]
    pub quiet_ms: Option<u64>,
}

/// Whether something was typed into the terminal less than `ms` milliseconds ago.
fn typed_within(shared: &Shared, ms: u64) -> bool {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let at = shared.input_ms.load(Ordering::Relaxed);
    at != 0 && now.saturating_sub(at) < ms
}

/// Checks and sends `s`; returns the state's number at that moment (whatever `s` starts gets a higher one). The error is
/// the answer line for the client. Unlike a reply it must name the state, and a question takes only an answer. Typing
/// since the question began refuses an answer alone: other text may go twice in one state.
pub fn say(shared: &Shared, s: &Say) -> Result<Option<u64>, Value> {
    if s.keys.len() > MAX_KEYS {
        return Err(json!({ "error": "too long" }));
    }
    let modes = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).modes();
    let b = bytes(s.text.as_deref(), s.enter, &s.keys, modes)?;
    // Both held until the bytes are queued, as in `apply`.
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    let st = shared.st_told(&ps, &line);
    if !s.answer && st.as_ref().is_some_and(|st| st.state == "blocked") {
        return Err(json!({ "error": "asking" }));
    }
    let seq = st.as_ref().map(|st| st.seq);
    if seq != s.seq {
        return Err(match st {
            Some(st) => json!({ "error": "changed", "seq": st.seq, "state": st.state }),
            None => json!({ "error": "changed", "seq": null }),
        });
    }
    // A long line typed before the shell reads it key by key would be cut short by the terminal driver.
    if s.when == Some(When::Prompt) && !(shared.at_empty_prompt(&line) && !shared.collects_lines()) {
        return Err(json!({ "error": NOT_AT_PROMPT }));
    }
    if s.answer && typed_since(shared) {
        return Err(json!({ "error": "typed", "seq": seq }));
    }
    if s.quiet_ms.is_some_and(|ms| typed_within(shared, ms)) {
        return Err(json!({ "error": "typed", "seq": seq }));
    }
    shared.hear(&line, Heard::Text(s.text.as_deref().unwrap_or_default()));
    send(shared, &mut line, b)?;
    Ok(seq)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::pty::fg::Fg;
    use crate::pty::grid::Emu;
    use crate::pty::ps::Ps;
    use crate::pty::Meta;
    use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
    use std::sync::Mutex;
    use tokio::sync::{mpsc, watch};

    pub(in crate::pty) fn shared() -> (Shared, mpsc::UnboundedReceiver<Vec<u8>>) {
        let (input, rx) = mpsc::unbounded_channel();
        let sh = Shared {
            emu: Mutex::new(Emu::new(100, 30)),
            rev: watch::channel(0).0,
            input,
            meta: Meta {
                key: "k".into(),
                timeline: false,
                name: Mutex::new("t".into()),
                base: Mutex::default(),
                command: "cat".into(),
                shell: "/bin/zsh".into(),
                started: 10,
                pid: 1,
                ticket: None,
                named: AtomicBool::new(false),
                by: None,
            },
            viewers: AtomicU32::new(0),
            ended: watch::channel(false).0,
            activity: AtomicU64::new(0),
            fit: Mutex::default(),
            ps: Mutex::new(None),
            tracker: Mutex::new(None),
            title: Mutex::new(None),
            fg: Mutex::default(),
            fg_rev: watch::channel(0).0,
            ai: Mutex::default(),
            shell: Mutex::default(),
            resumes: Mutex::default(),
            input_at: AtomicU64::new(0),
            typed_at: AtomicU64::new(0),
            input_ms: AtomicU64::new(0),
            seq_ms: AtomicU64::new(0),
            working_ms: AtomicU64::new(0),
            next: Mutex::new(None),
            ps_seq: AtomicU64::new(0),
            shell_last: AtomicBool::new(false),
            dirty: watch::channel(0).0,
            clip: watch::channel("".into()).0,
            tty: None,
            term_program: None,
            #[cfg(unix)]
            pty: std::sync::OnceLock::new(),
            #[cfg(windows)]
            child_pid: std::sync::OnceLock::new(),
            first: Mutex::default(),
            end: tokio::sync::Notify::new(),
            end_by: Default::default(),
            parking: AtomicBool::new(false),
        tagging: AtomicBool::new(false),
        tag_tries: Default::default(),
        tag_prog: Default::default(),
        local: None,
            parked: AtomicBool::new(false),
            filled: Default::default(),
            prompted: tokio::sync::Notify::new(),
            secret_asked: AtomicBool::new(false),
            tap: std::sync::OnceLock::new(),
            window_card: Mutex::new(None),
            window_off: AtomicU64::new(0),
            nested: false,
            start_dir: Default::default(),
            window_answer: Mutex::new(None),
            convo: Mutex::default(),
            first_in: Mutex::default(),
        };
        (sh, rx)
    }

    fn blocked(seq: u64, since: u64) -> Ps {
        Ps {
            state: "blocked".into(),
            kind: Some("permission".into()),
            app: None,
            msg: None,
            progress: None,
            since,
            stopped: 0,
            seq,
            asked: None,
            ask: None,
            children: vec![],
            children_more: 0,
        }
    }

    #[test]
    fn text_enter_and_keys_go_in_order() {
        let (sh, mut rx) = shared();
        let r = Reply { text: Some("yes".into()), enter: true, keys: vec!["Esc".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"yes\r\x1b");
        assert_ne!(sh.input_at.load(Ordering::Relaxed), 0);
        // What a program sent is input, but nobody typed it (the maze tells the owner by `typed_at`).
        assert_eq!(sh.typed_at.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_reply_never_touches_fit_or_viewers() {
        let (sh, _rx) = shared();
        let t0 = std::time::Instant::now();
        let a = {
            let mut f = sh.fit.lock().unwrap();
            let a = f.join();
            f.view(a, true, 90, 20, t0);
            assert_eq!(f.take(), Some((90, 20)));
            a
        };
        assert_eq!(apply(&sh, &Reply { keys: vec!["Enter".into()], ..Default::default() }), Ok(()));
        let mut f = sh.fit.lock().unwrap();
        assert_eq!(f.take(), None);
        // A still holds the seat: its next size is followed at once.
        f.view(a, true, 80, 18, std::time::Instant::now());
        assert_eq!(f.take(), Some((80, 18)));
        assert_eq!(sh.viewers.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn a_stale_seq_is_refused_with_the_current_one() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(blocked(4, 100)));
        let r = Reply { seq: Some(3), keys: vec!["Enter".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r), Err(json!({ "error": "changed", "seq": 4, "state": "blocked" })));
        assert!(rx.try_recv().is_err());
        let r = Reply { seq: Some(4), ..r };
        assert_eq!(apply(&sh, &r), Ok(()));
    }

    #[test]
    fn a_seq_without_status_is_refused() {
        let (sh, mut rx) = shared();
        let r = Reply { seq: Some(1), keys: vec!["Enter".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r).unwrap_err()["error"], "changed");
        assert!(rx.try_recv().is_err());
    }

    fn tick() {
        std::thread::sleep(std::time::Duration::from_millis(3));
    }

    #[test]
    fn typing_since_the_question_refuses_a_seq_reply() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(blocked(2, 100)));
        tick();
        sh.note_input();
        let r = Reply { seq: Some(2), keys: vec!["Enter".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r), Err(json!({ "error": "typed", "seq": 2 })));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typing_before_the_question_does_not_count_and_the_reply_counts_as_typing() {
        let (sh, _rx) = shared();
        sh.note_input();
        tick();
        sh.set_ps(Some(blocked(2, 100)));
        tick();
        let r = Reply { seq: Some(2), keys: vec!["Enter".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r), Ok(()));
        // A second click on the same question is refused.
        assert_eq!(apply(&sh, &r).unwrap_err()["error"], "typed");
    }

    #[test]
    fn a_second_blocked_question_after_a_reply_takes_a_reply() {
        let (sh, _rx) = shared();
        sh.set_ps(Some(blocked(1, 100)));
        tick();
        assert_eq!(apply(&sh, &Reply { seq: Some(1), keys: vec!["Enter".into()], ..Default::default() }), Ok(()));
        tick();
        // blocked -> blocked with a new message: a new seq, the same `since`.
        let mut next = blocked(2, 100);
        next.msg = Some("another".into());
        sh.set_ps(Some(next));
        tick();
        assert_eq!(apply(&sh, &Reply { seq: Some(2), keys: vec!["Enter".into()], ..Default::default() }), Ok(()));
        // The same seq set again (an update that kept the question) does not move the question's start.
        let again = blocked(2, 100);
        sh.set_ps(Some(again));
        assert_eq!(apply(&sh, &Reply { seq: Some(2), keys: vec!["y".into()], ..Default::default() }).unwrap_err()["error"], "typed");
    }

    /// The terminal's own shell in front, its hook in place, at a new prompt.
    fn at_prompt(sh: &Shared) {
        *sh.fg.lock().unwrap() = Fg { prog: Some("zsh".into()), shell: true, probed: true, ..Default::default() };
        let mut line = sh.shell.lock().unwrap();
        line.hooked = true;
        line.prompt(true);
    }

    fn empty(sh: &Shared) -> bool {
        sh.at_empty_prompt(&sh.shell.lock().unwrap())
    }

    fn start() -> Reply {
        serde_json::from_value(json!({ "text": "claude", "enter": true, "when": "prompt" })).unwrap()
    }

    #[test]
    fn a_prompt_reply_goes_only_to_an_empty_prompt() {
        let (sh, mut rx) = shared();
        let refused = Err(json!({ "error": "not at an empty prompt" }));
        assert_eq!(apply(&sh, &start()), refused, "no prompt seen");
        at_prompt(&sh);
        assert!(empty(&sh));
        assert_eq!(apply(&sh, &start()), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"claude\r");
        // It is input itself: a second one waits for the next prompt.
        assert!(!empty(&sh));
        assert_eq!(apply(&sh, &start()), refused);
        at_prompt(&sh);
        // Any other reply fills the line.
        assert_eq!(apply(&sh, &Reply { text: Some("ec".into()), ..Default::default() }), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"ec");
        assert_eq!(apply(&sh, &start()), refused);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_prompt_reply_needs_the_terminals_own_shell_in_front() {
        let (sh, mut rx) = shared();
        for (prog, shell, probed) in [("ssh", false, true), ("ssh", true, true), ("zsh", true, false)] {
            at_prompt(&sh);
            *sh.fg.lock().unwrap() = Fg { prog: Some(prog.into()), shell, probed, ..Default::default() };
            assert!(!empty(&sh), "{prog} {shell} {probed}");
            assert_eq!(apply(&sh, &start()).unwrap_err()["error"], "not at an empty prompt");
        }
        // A command still to be pre-typed will fill the line.
        at_prompt(&sh);
        sh.shell.lock().unwrap().prefill = true;
        assert!(!empty(&sh));
        assert_eq!(apply(&sh, &start()).unwrap_err()["error"], "not at an empty prompt");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn no_input_gets_in_front_of_a_prompt_reply_that_was_taken() {
        let (sh, mut rx) = shared();
        for _ in 0..2000 {
            at_prompt(&sh);
            let gate = std::sync::Barrier::new(2);
            let taken = std::thread::scope(|s| {
                s.spawn(|| {
                    gate.wait();
                    let _line = sh.fill_line(b"x\r");
                    sh.input.send(b"x\r".to_vec()).unwrap();
                });
                gate.wait();
                apply(&sh, &start()).is_ok()
            });
            let got: Vec<Vec<u8>> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            match taken {
                true => assert_eq!(got, [b"claude\r".to_vec(), b"x\r".to_vec()]),
                false => assert_eq!(got, [b"x\r".to_vec()]),
            }
        }
    }

    /// A session showing the recorded screen `name`, its status as the output pump would have it.
    fn opencode(name: &str) -> (Shared, mpsc::UnboundedReceiver<Vec<u8>>) {
        let (sh, rx) = shared();
        show(&sh, name, |l| l);
        let (cols, lines) = crate::pty::ask::tests::sample(name);
        let ask = crate::pty::ask::opencode(&lines, cols).map(|s| s.ask);
        sh.set_ps(Some(Ps { app: Some("opencode".into()), ask, ..blocked(4, 100) }));
        tick();
        (sh, rx)
    }

    fn show(sh: &Shared, name: &str, row: impl Fn(String) -> String) {
        let (cols, lines) = crate::pty::ask::tests::sample(name);
        let mut emu = Emu::new(cols, lines.len() as u16);
        for (i, l) in lines.into_iter().enumerate() {
            emu.feed(format!("\x1b[{};1H{}", i + 1, row(l)).as_bytes());
        }
        *sh.emu.lock().unwrap() = emu;
    }

    fn allow(seq: Option<u64>) -> Reply {
        Reply { seq, keys: vec![ALLOW_ONCE.into()], ..Default::default() }
    }

    #[test]
    fn allow_once_presses_enter_on_the_box_that_was_shown() {
        for name in ["permission-120", "permission-40"] {
            let (sh, mut rx) = opencode(name);
            assert_eq!(apply(&sh, &allow(Some(4))), Ok(()), "{name}");
            assert_eq!(rx.try_recv().unwrap(), b"\r", "{name}");
            // Once.
            assert_eq!(apply(&sh, &allow(Some(4))).unwrap_err()["error"], "typed", "{name}");
        }
    }

    #[test]
    fn allow_once_presses_nothing_on_any_other_screen() {
        let refused = |sh: &Shared, rx: &mut mpsc::UnboundedReceiver<Vec<u8>>, why: &str| {
            assert_eq!(apply(sh, &allow(Some(4))), Err(json!({ "error": "other screen", "seq": 4 })), "{why}");
            assert!(rx.try_recv().is_err(), "{why}");
        };
        let (sh, mut rx) = opencode("permission-120");
        show(&sh, "permission-always-120", |l| l);
        refused(&sh, &mut rx, "the mouse went over \"Always allow\", and the phone does not know yet");
        show(&sh, "permission-120", |l| if l.contains("Always allow") { crate::screen::strip_escapes(&l) } else { l });
        refused(&sh, &mut rx, "nobody knows where the focus is");
        show(&sh, "permission-120", |l| l.replace("touch", "rm -f"));
        refused(&sh, &mut rx, "another command");
        show(&sh, "permission-120", |l| l.replace("touch 120", "touch 12 0"));
        refused(&sh, &mut rx, "a space more");
        show(&sh, "answer-120", |l| l);
        refused(&sh, &mut rx, "no box");
        show(&sh, "permission-120", |l| l);
        sh.emu.lock().unwrap().feed(b"\x1b[?2026h");
        refused(&sh, &mut rx, "a redraw is under way");
        let (sh, mut rx) = opencode("permission-long-120");
        refused(&sh, &mut rx, "a command that may go on");
        let (sh, mut rx) = opencode("edit-120");
        refused(&sh, &mut rx, "an edit, perhaps of more files");
        let (sh, mut rx) = opencode("question-120");
        refused(&sh, &mut rx, "a question");
        let (sh, mut rx) = opencode("permission-120");
        sh.set_ps(Some(Ps { app: Some("opencode".into()), ..blocked(4, 100) }));
        refused(&sh, &mut rx, "nothing was shown");
    }

    fn press(button: &str) -> Reply {
        Reply { seq: Some(4), keys: vec![format!("{PRESS}{button}")], ..Default::default() }
    }

    /// The box of `permission-reject-120` with the focus where it is on the button row of `name`.
    fn focus(sh: &Shared, name: &str) {
        let row = crate::pty::ask::tests::sample(name).1[37].clone();
        show(sh, "permission-reject-120", |l| if l.contains("Always allow") { row.clone() } else { l });
    }

    const OTHER: &str = "other screen";

    #[test]
    fn a_button_elsewhere_is_reached_before_it_is_pressed() {
        for reply in [allow(Some(4)), press("Allow once")] {
            let (sh, mut rx) = opencode("permission-reject-120");
            assert_eq!(apply(&sh, &reply), Ok(()));
            assert_eq!(rx.try_recv().unwrap(), b"\x1b[C", "from the last round to the first");
            finish(&sh);
            assert!(rx.try_recv().is_err(), "the focus is not there yet");
            focus(&sh, "permission-120");
            finish(&sh);
            assert_eq!(rx.try_recv().unwrap(), b"\r");
            finish(&sh);
            assert!(rx.try_recv().is_err(), "once");
        }
        let (sh, mut rx) = opencode("permission-two-120");
        assert_eq!(apply(&sh, &press("Allow once")), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\r", "a box of two buttons");
    }

    #[test]
    fn a_button_is_not_pressed_when_anything_else_happened() {
        let typed = |sh: &Shared| {
            tick();
            sh.note_input();
            focus(sh, "permission-120");
        };
        let another = |sh: &Shared| show(sh, "permission-120", |l| l);
        let idle = |sh: &Shared| {
            focus(sh, "permission-120");
            sh.set_ps(Some(Ps { app: Some("opencode".into()), ..with_state("idle", 5) }));
        };
        let late = |sh: &Shared| {
            focus(sh, "permission-120");
            let at = sh.input_ms.load(Ordering::Relaxed) - STEP_MS - 1;
            sh.input_ms.store(at, Ordering::Relaxed);
            sh.next.lock().unwrap().as_mut().unwrap().at = at;
        };
        for (why, then) in [("typed", &typed as &dyn Fn(&Shared)), ("another command", &another), ("idle", &idle), ("late", &late)] {
            let (sh, mut rx) = opencode("permission-reject-120");
            assert_eq!(apply(&sh, &press("Allow once")), Ok(()));
            rx.try_recv().unwrap();
            then(&sh);
            finish(&sh);
            assert!(rx.try_recv().is_err(), "{why}");
            focus(&sh, "permission-120");
            finish(&sh);
            assert!(rx.try_recv().is_err(), "{why}: it is over");
        }
    }

    #[test]
    fn always_allow_is_pressed_only_where_its_scope_was_shown() {
        let (sh, mut rx) = opencode("permission-120");
        assert_eq!(apply(&sh, &press("Always allow")), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[C");
        // The focus is there, whatever the box shows: nothing more goes by itself.
        let always = crate::pty::ask::tests::sample("permission-always-120").1[37].clone();
        show(&sh, "permission-120", |l| if l.contains("Always allow") { always.clone() } else { l });
        finish(&sh);
        show(&sh, "permission-always-120", |l| l);
        finish(&sh);
        assert!(rx.try_recv().is_err());
        // A box that has the focus there and does not say what it would allow.
        let (sh, mut rx) = opencode("permission-120");
        show(&sh, "permission-120", |l| if l.contains("Always allow") { always.clone() } else { l });
        assert_eq!(apply(&sh, &press("Always allow")).unwrap_err()["error"], OTHER);
        assert!(rx.try_recv().is_err());

        let (sh, mut rx) = opencode("permission-always-120");
        assert_eq!(apply(&sh, &press("Allow once")).unwrap_err()["error"], OTHER, "only what the card offers");
        assert_eq!(apply(&sh, &press("Always allow")), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\r");
        for name in ["scope-4-120", "scope-9-120"] {
            let (sh, mut rx) = opencode(name);
            assert_eq!(apply(&sh, &press("Always allow")).unwrap_err()["error"], OTHER, "{name}");
            assert!(rx.try_recv().is_err(), "{name}");
        }
    }

    #[test]
    fn a_scope_that_the_phone_may_not_confirm_is_not_pressed() {
        // Whole on the screen, but its command was never shown whole: the tracker says so.
        let (sh, mut rx) = opencode("permission-always-120");
        let set = |whole: bool, of: Option<&str>| {
            let mut ps = sh.ps.lock().unwrap().clone().unwrap();
            let ask = ps.ask.as_mut().unwrap();
            (ask.whole, ask.of) = (whole, of.map(String::from));
            sh.set_ps(Some(ps));
        };
        set(false, Some("touch a <<E"));
        assert_eq!(apply(&sh, &press("Always allow")).unwrap_err()["error"], OTHER);
        assert!(rx.try_recv().is_err());
        set(true, Some("touch a"));
        assert_eq!(apply(&sh, &press("Always allow")), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\r");
        let (sh, mut rx) = opencode("permission-always-120");
        let mut ps = sh.ps.lock().unwrap().clone().unwrap();
        ps.ask.as_mut().unwrap().whole = false;
        sh.set_ps(Some(ps));
        assert_eq!(apply(&sh, &Reply { seq: Some(4), keys: vec![BACK.into()], ..Default::default() }), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[D");
    }

    #[test]
    fn back_goes_to_the_first_button_and_presses_nothing() {
        let back = Reply { seq: Some(4), keys: vec![BACK.into()], ..Default::default() };
        for name in ["permission-always-120", "scope-9-120"] {
            let (sh, mut rx) = opencode(name);
            assert_eq!(apply(&sh, &back), Ok(()), "{name}");
            assert_eq!(rx.try_recv().unwrap(), b"\x1b[D", "{name}");
            show(&sh, "permission-120", |l| l);
            finish(&sh);
            assert!(rx.try_recv().is_err(), "{name}");
        }
        let (sh, mut rx) = opencode("permission-120");
        assert_eq!(apply(&sh, &back).unwrap_err()["error"], OTHER);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn only_a_button_of_the_box_can_be_pressed() {
        for (name, button) in [("permission-two-120", "Always allow"), ("permission-120", ""), ("permission-long-120", "Always allow"), ("edit-120", "Allow once"), ("edit-120", "Always allow"), ("question-120", "Allow once")] {
            let (sh, mut rx) = opencode(name);
            assert_eq!(apply(&sh, &press(button)).unwrap_err()["error"], OTHER, "{name} {button}");
            assert!(rx.try_recv().is_err(), "{name} {button}");
        }
    }

    fn reject() -> Reply {
        Reply { keys: vec![REJECT.into()], ..allow(Some(4)) }
    }

    /// The screen after Esc on a subagent's request.
    fn show_second_step(sh: &Shared) {
        show(sh, "permission-120", |l| {
            let l = l.replace("Permission required", "Reject permission").replace("$ touch 120.txt", "Tell OpenCode what to do differently");
            if l.contains("Always allow") { "  ┃    enter confirm  esc cancel".into() } else { l }
        });
    }

    #[test]
    fn a_refusal_goes_on_to_its_second_step() {
        let (sh, mut rx) = opencode("permission-120");
        assert_eq!(apply(&sh, &reject()), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"\x1b");
        finish(&sh);
        assert!(rx.try_recv().is_err(), "the first box is still there");
        show_second_step(&sh);
        finish(&sh);
        assert_eq!(rx.try_recv().unwrap(), b"\r");
        finish(&sh);
        assert!(rx.try_recv().is_err(), "once");
    }

    #[test]
    fn the_second_step_is_only_for_a_refusal_nobody_typed_after() {
        let (sh, mut rx) = opencode("permission-120");
        show_second_step(&sh);
        finish(&sh);
        assert!(rx.try_recv().is_err(), "no refusal");
        let typed = |sh: &Shared| {
            tick();
            sh.note_input();
        };
        let idle = |sh: &Shared| sh.set_ps(Some(Ps { app: Some("opencode".into()), ..with_state("idle", 5) }));
        let late = |sh: &Shared| {
            let at = sh.input_ms.load(Ordering::Relaxed) - STEP_MS - 1;
            sh.input_ms.store(at, Ordering::Relaxed);
            sh.next.lock().unwrap().as_mut().unwrap().at = at;
        };
        for (why, then) in [("typed", &typed as &dyn Fn(&Shared)), ("idle", &idle), ("late", &late)] {
            let (sh, mut rx) = opencode("permission-120");
            assert_eq!(apply(&sh, &reject()), Ok(()));
            rx.try_recv().unwrap();
            show_second_step(&sh);
            then(&sh);
            finish(&sh);
            assert!(rx.try_recv().is_err(), "{why}");
        }
        let (sh, mut rx) = shared();
        sh.set_ps(Some(blocked(4, 100)));
        tick();
        assert_eq!(apply(&sh, &reject()).unwrap_err()["error"], "other screen", "another program");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn allow_once_goes_alone_and_for_one_question() {
        let (sh, mut rx) = opencode("permission-120");
        for r in [
            allow(None),
            Reply { enter: true, ..allow(Some(4)) },
            Reply { text: Some("x".into()), ..allow(Some(4)) },
            Reply { keys: vec![ALLOW_ONCE.into(), "Enter".into()], ..allow(Some(4)) },
        ] {
            assert_eq!(apply(&sh, &r), Err(json!({ "error": "unknown key" })), "{r:?}");
        }
        assert_eq!(apply(&sh, &allow(Some(3))).unwrap_err()["error"], "changed");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn bad_input_is_refused() {
        let (sh, _rx) = shared();
        assert_eq!(apply(&sh, &Reply::default()).unwrap_err()["error"], "empty");
        assert_eq!(apply(&sh, &Reply { keys: vec!["Nope-Nope".into()], ..Default::default() }).unwrap_err()["error"], "unknown key");
        assert_eq!(apply(&sh, &Reply { text: Some("x".repeat(MAX_TEXT + 1)), ..Default::default() }).unwrap_err()["error"], "too long");
    }

    fn with_state(state: &str, seq: u64) -> Ps {
        Ps { state: state.into(), kind: None, ..blocked(seq, 100) }
    }

    /// `text` and Enter for who saw `seq`.
    fn line_of(text: &str, seq: Option<u64>) -> Say {
        Say { seq, text: Some(text.into()), enter: true, ..Default::default() }
    }

    #[test]
    fn say_refuses_a_question_without_answer() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(blocked(2, 100)));
        tick();
        for seq in [Some(2), Some(1), None] {
            assert_eq!(say(&sh, &line_of("go on", seq)), Err(json!({ "error": "asking" })), "{seq:?}");
        }
        assert!(rx.try_recv().is_err());
        // Nothing was typed by that: the answer still goes.
        assert_eq!(say(&sh, &Say { answer: true, ..line_of("y", Some(2)) }), Ok(Some(2)));
        assert_eq!(rx.try_recv().unwrap(), b"y\r");
    }

    #[test]
    fn say_with_a_stale_seq_is_changed() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(with_state("idle", 4)));
        let changed = Err(json!({ "error": "changed", "seq": 4, "state": "idle" }));
        assert_eq!(say(&sh, &line_of("x", Some(3))), changed);
        assert_eq!(say(&sh, &Say { answer: true, ..line_of("x", Some(3)) }), changed);
        // The status is gone.
        sh.set_ps(None);
        assert_eq!(say(&sh, &line_of("x", Some(4))), Err(json!({ "error": "changed", "seq": null })));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn say_without_a_status_needs_none() {
        let (sh, mut rx) = shared();
        assert_eq!(say(&sh, &line_of("x", None)), Ok(None));
        assert_eq!(rx.try_recv().unwrap(), b"x\r");
        sh.set_ps(Some(with_state("working", 1)));
        assert_eq!(say(&sh, &line_of("x", None)), Err(json!({ "error": "changed", "seq": 1, "state": "working" })));
        assert!(rx.try_recv().is_err());
    }

    /// `rapp host send`: not while somebody is typing. Keys less than `quiet_ms` ago refuse it; older ones do not.
    #[test]
    fn a_quiet_say_waits_for_the_keys_to_stop() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(with_state("idle", 1)));
        let quiet = Say { quiet_ms: Some(5_000), ..line_of("x", Some(1)) };
        // Nothing typed ever.
        assert_eq!(say(&sh, &quiet), Ok(Some(1)));
        assert_eq!(rx.try_recv().unwrap(), b"x\r");
        // That went in just now: it counts as typing too.
        assert_eq!(say(&sh, &quiet), Err(json!({ "error": "typed", "seq": 1 })));
        assert!(rx.try_recv().is_err());
        // Six seconds ago.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        sh.input_ms.store(now - 6_000, Ordering::Relaxed);
        assert_eq!(say(&sh, &quiet), Ok(Some(1)));
        // Without it, keys just now do not matter.
        assert_eq!(say(&sh, &line_of("y", Some(1))), Ok(Some(1)));
    }

    #[test]
    fn say_twice_in_one_state_goes() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(with_state("idle", 1)));
        tick();
        for text in ["a", "b"] {
            assert_eq!(say(&sh, &line_of(text, Some(1))), Ok(Some(1)));
        }
        assert_eq!((rx.try_recv().unwrap(), rx.try_recv().unwrap()), (b"a\r".to_vec(), b"b\r".to_vec()));
    }

    #[test]
    fn an_answer_goes_once() {
        let (sh, mut rx) = shared();
        sh.set_ps(Some(blocked(2, 100)));
        tick();
        let answer = Say { seq: Some(2), answer: true, keys: vec!["Down".into(), "Enter".into()], ..Default::default() };
        assert_eq!(say(&sh, &answer), Ok(Some(2)));
        assert_eq!(rx.try_recv().unwrap(), b"\x1b[B\r");
        assert_eq!(say(&sh, &answer), Err(json!({ "error": "typed", "seq": 2 })));
        assert!(rx.try_recv().is_err());
        // An answer is for a number: one without is for no question.
        sh.set_ps(Some(blocked(3, 100)));
        assert_eq!(say(&sh, &Say { seq: None, ..answer }).unwrap_err()["error"], "changed");
        assert!(rx.try_recv().is_err());
    }

    /// The number is the one the status gives, the shell's part included; what is sent fills the line.
    #[cfg(unix)]
    #[test]
    fn say_tells_the_seq_of_the_moment() {
        let (sh, mut rx) = shared();
        at_prompt(&sh);
        assert_eq!(sh.status().st().map(|s| s.seq), Some(1));
        assert_eq!(say(&sh, &line_of("ls", Some(1))), Ok(Some(1)));
        assert_eq!(rx.try_recv().unwrap(), b"ls\r");
        assert!(!empty(&sh));
        assert_ne!(sh.status().input, 0);
        // It ran and is over before the sender looks again.
        at_prompt(&sh);
        assert_eq!(say(&sh, &line_of("ls", Some(1))), Err(json!({ "error": "changed", "seq": 2, "state": "done" })));
        assert_eq!(say(&sh, &line_of("ls", Some(2))), Ok(Some(2)));
    }

    #[test]
    fn say_over_3000_bytes_sends_nothing() {
        let (sh, mut rx) = shared();
        // Bytes, not characters.
        for text in ["x".repeat(MAX_TEXT + 1), "中".repeat(MAX_TEXT / 3 + 1)] {
            assert_eq!(say(&sh, &line_of(&text, None)), Err(json!({ "error": "too long" })));
        }
        assert!(rx.try_recv().is_err());
        assert_eq!(say(&sh, &line_of(&"x".repeat(MAX_TEXT), None)), Ok(None));
        assert_eq!(rx.try_recv().unwrap().len(), MAX_TEXT + 1);
    }

    #[test]
    fn an_unknown_key_sends_nothing() {
        let (sh, mut rx) = shared();
        let s = Say { keys: vec!["Enter".into(), "Nope-Nope".into()], ..line_of("x", None) };
        assert_eq!(say(&sh, &s), Err(json!({ "error": "unknown key" })));
        assert_eq!(say(&sh, &Say::default()), Err(json!({ "error": "empty" })));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn say_takes_at_most_100_keys() {
        let (sh, mut rx) = shared();
        let keys = |n: usize| vec!["Down".to_string(); n];
        assert_eq!(say(&sh, &Say { keys: keys(MAX_KEYS + 1), ..Default::default() }), Err(json!({ "error": "too long" })));
        assert!(rx.try_recv().is_err());
        assert_eq!(say(&sh, &Say { keys: keys(MAX_KEYS), ..Default::default() }), Ok(None));
        assert_eq!(rx.try_recv().unwrap().len(), 300);
        // A reply has no such limit.
        assert_eq!(apply(&sh, &Reply { keys: keys(MAX_KEYS + 1), ..Default::default() }), Ok(()));
    }

    #[test]
    fn a_say_for_the_prompt_goes_only_to_an_empty_one() {
        let (sh, mut rx) = shared();
        let first = |seq| Say { when: Some(When::Prompt), ..line_of("claude", seq) };
        let refused = Err(json!({ "error": NOT_AT_PROMPT }));
        assert_eq!(say(&sh, &first(None)), refused);
        at_prompt(&sh);
        let seq = sh.st().map(|s| s.seq);
        assert_eq!(say(&sh, &first(seq)), Ok(seq));
        assert_eq!(rx.try_recv().unwrap(), b"claude\r");
        assert_eq!(say(&sh, &first(seq)), refused, "it is in the line now");
        assert!(rx.try_recv().is_err());
    }

    /// While the driver still collects lines (the shell has marked its prompt, but not begun to read it) it would cut
    /// a long one short.
    #[cfg(unix)]
    #[test]
    fn a_say_for_the_prompt_waits_until_the_shell_reads_keys() {
        use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
        let (sh, mut rx) = shared();
        let (mut master, mut slave) = (0, 0);
        let null = std::ptr::null_mut();
        // SAFETY: two descriptors for openpty to fill in, each then owned once.
        let (master, slave) = unsafe {
            assert_eq!(libc::openpty(&mut master, &mut slave, null, null as *mut _, null as *mut _), 0);
            (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
        };
        assert!(sh.pty.set((master, 1)).is_ok());
        at_prompt(&sh);
        let first = Say { when: Some(When::Prompt), ..line_of("claude", sh.st().map(|s| s.seq)) };
        assert_eq!(say(&sh, &first), Err(json!({ "error": NOT_AT_PROMPT })));
        assert!(rx.try_recv().is_err());
        // SAFETY: a termios is plain numbers; tcgetattr fills it in.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            assert_eq!(libc::tcgetattr(slave.as_raw_fd(), &mut t), 0);
            t.c_lflag &= !libc::ICANON;
            assert_eq!(libc::tcsetattr(slave.as_raw_fd(), libc::TCSANOW, &t), 0);
        }
        // `typed` looks up who is in front: there is nobody on this pty.
        assert_eq!(say(&sh, &first), Ok(first.seq));
        assert_eq!(rx.try_recv().unwrap(), b"claude\r");
    }
}
