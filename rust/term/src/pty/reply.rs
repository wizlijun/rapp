//! A reply to a session with no view open.
//!
//! The bytes go straight into `shared.input`, like the local keyboard: no `view`, no `fit`, no viewer count, so the
//! host window keeps its size and whoever it follows. With a `seq` the reply is for one status snapshot: it is
//! refused when the snapshot moved on, or when somebody typed into the session since that state began. With
//! `when: "prompt"` it is a command for the shell: refused unless the shell is at an empty prompt.

use super::Shared;
use crate::keys;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

/// The most text one reply carries, in UTF-8 bytes: the request head is one line of at most 4096.
pub const MAX_TEXT: usize = 3000;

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
    if r.text.as_ref().is_some_and(|t| t.len() > MAX_TEXT) {
        return Err(json!({ "error": "too long" }));
    }
    let modes = shared.emu.lock().unwrap_or_else(|e| e.into_inner()).modes();
    let mut b = Vec::new();
    if let Some(t) = r.text.as_deref().filter(|t| !t.is_empty()) {
        if modes.bracketed_paste {
            b.extend_from_slice(b"\x1b[200~");
        }
        b.extend_from_slice(t.as_bytes());
        if modes.bracketed_paste {
            b.extend_from_slice(b"\x1b[201~");
        }
    }
    if r.enter {
        b.push(b'\r');
    }
    for k in &r.keys {
        match keys::to_bytes(k, modes) {
            Some(k) => b.extend(k),
            None => return Err(json!({ "error": "unknown key" })),
        }
    }
    if b.is_empty() {
        return Err(json!({ "error": "empty" }));
    }
    // Held while the bytes are queued, so the output pump cannot move the snapshot between the check and the send.
    let ps = shared.ps.lock().unwrap_or_else(|e| e.into_inner());
    // So is the command line, which all other input is queued under: none can come between the checks and the send.
    let mut line = shared.shell.lock().unwrap_or_else(|e| e.into_inner());
    if r.when == Some(When::Prompt) && !shared.at_empty_prompt(&line) {
        return Err(json!({ "error": "not at an empty prompt" }));
    }
    if let Some(want) = r.seq {
        let Some(p) = ps.as_ref() else {
            return Err(json!({ "error": "changed", "seq": null }));
        };
        if p.seq != want {
            return Err(json!({ "error": "changed", "seq": p.seq, "state": p.state }));
        }
        // Only typing since this very question began counts (`since` outlives a same-state question).
        if shared.input_ms.load(Ordering::Relaxed) >= shared.seq_ms.load(Ordering::Relaxed) {
            return Err(json!({ "error": "typed", "seq": p.seq }));
        }
    }
    // Noted before the bytes go, still under the lock: a program that asks again at once cannot set its new
    // question's time before this reply's.
    shared.note_input();
    shared.typed(&mut line, &b);
    if shared.input.send(b).is_err() {
        return Err(json!({ "error": "ended" }));
    }
    drop(line);
    drop(ps);
    Ok(())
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
                name: Mutex::new("t".into()),
                command: "cat".into(),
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
            title: Mutex::new(None),
            fg: Mutex::default(),
            fg_rev: watch::channel(0).0,
            shell: Mutex::default(),
            input_at: AtomicU64::new(0),
            input_ms: AtomicU64::new(0),
            seq_ms: AtomicU64::new(0),
            ps_seq: AtomicU64::new(0),
            shell_last: AtomicBool::new(false),
            dirty: watch::channel(0).0,
            tty: None,
            term_program: None,
            #[cfg(unix)]
            pty: std::sync::OnceLock::new(),
            end: tokio::sync::Notify::new(),
            prompted: tokio::sync::Notify::new(),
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
        }
    }

    #[test]
    fn text_enter_and_keys_go_in_order() {
        let (sh, mut rx) = shared();
        let r = Reply { text: Some("yes".into()), enter: true, keys: vec!["Esc".into()], ..Default::default() };
        assert_eq!(apply(&sh, &r), Ok(()));
        assert_eq!(rx.try_recv().unwrap(), b"yes\r\x1b");
        assert_ne!(sh.input_at.load(Ordering::Relaxed), 0);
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

    #[test]
    fn bad_input_is_refused() {
        let (sh, _rx) = shared();
        assert_eq!(apply(&sh, &Reply::default()).unwrap_err()["error"], "empty");
        assert_eq!(apply(&sh, &Reply { keys: vec!["Nope-Nope".into()], ..Default::default() }).unwrap_err()["error"], "unknown key");
        assert_eq!(apply(&sh, &Reply { text: Some("x".repeat(MAX_TEXT + 1)), ..Default::default() }).unwrap_err()["error"], "too long");
    }
}
