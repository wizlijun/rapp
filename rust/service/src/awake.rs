//! 有活在跑时不睡 (awake spec 2026-12-27 §2): while a terminal of this device is at work or waits for you, the
//! device does not idle into sleep; once all are idle for `GRACE`, it may again. The switch is `Config::awake`
//! (default on). Only idle sleep is held back: a closed lid, a low battery and the screen lock go as the system says.
//! macOS: `caffeinate -i -w <service pid>`; Linux: `systemd-inhibit --what=sleep … cat`; Windows: a thread holding
//! `SetThreadExecutionState(ES_SYSTEM_REQUIRED)`. Each lets go when the service ends.

use crate::no_lock::{first_of_streak, Report};
use crate::state::State;
use rapp_net::log::Lvl;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// How often the terminals are looked at while the switch is on.
pub const POLL: Duration = Duration::from_secs(30);
/// The hold stays this long (seconds) after the last look that saw work: an AI tool between two turns is idle for
/// a moment, and the hold should not come and go with it.
pub const GRACE: u64 = 120;
/// A plain shell (no AI tool says what it is) counts as at work only while somebody typed into it this recently
/// (seconds), as the Host's stay-awake check counts it: a server left running in a shell does not hold the device.
pub const TYPED_WITHIN: u64 = crate::host::maze::inputs::TYPED_WITHIN;
/// How long one look at the terminals may take.
const TOLD_WAIT: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Awake {
    /// The device is held awake now.
    held: AtomicBool,
    /// Holding failed, and has not worked since.
    failing: AtomicBool,
    /// How many terminals were at work at the last look.
    busy: AtomicU32,
    /// The service is stopping: let go, whatever the switch says.
    stopping: AtomicBool,
}

impl Awake {
    pub fn held(&self) -> bool {
        self.held.load(Ordering::SeqCst)
    }

    pub fn failing(&self) -> bool {
        self.failing.load(Ordering::SeqCst)
    }

    pub fn busy(&self) -> u32 {
        self.busy.load(Ordering::SeqCst)
    }

    /// The service is stopping. The caller notifies `state.changed`.
    pub(crate) fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }
}

/// Whether one row of rapp-term's `told` answer is at work (§2.1): not opened to stay, not ended; waiting for you
/// (`blocked`), or working with an AI tool saying so, or working in a shell typed into in the last 30 minutes.
pub fn at_work(t: &Value, now: u64) -> bool {
    if t["keep"] == true || t["dead"] == true {
        return false;
    }
    let state = t["st"]["state"].as_str().or_else(|| t["ps"]["state"].as_str()).unwrap_or("");
    match state {
        "blocked" => true,
        "working" => {
            t["ps"]["app"].is_string()
                || crate::host::maze::seen::owner_typed(t).is_some_and(|at| now.saturating_sub(at) <= TYPED_WITHIN)
        }
        _ => false,
    }
}

/// How many terminals in a `told` answer are at work.
pub fn busy_terms(told: &Value, now: u64) -> u32 {
    told["terms"].as_array().into_iter().flatten().filter(|t| at_work(t, now)).count() as u32
}

/// Whether to hold: the switch is on, and work was seen at the last look or within `GRACE` before `now`.
pub fn want(on: bool, busy: u32, last_busy: Option<u64>, now: u64) -> bool {
    on && (busy > 0 || last_busy.is_some_and(|t| now.saturating_sub(t) < GRACE))
}

/// Looks at the terminals and holds the device awake while they work; ends after `Awake::stop` once let go.
pub fn spawn(state: Arc<State>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let (tx, rx) = watch::channel(false);
        tokio::join!(look(state.clone(), tx), hold(state, rx));
    })
}

/// Every `POLL` while the switch is on, the first a `POLL` after the start (and at once when it flips): how many
/// terminals work, and whether to hold.
/// Dropping `tx` once stopping tells the holder to let go and end.
async fn look(state: Arc<State>, tx: watch::Sender<bool>) {
    let mut changed = state.changed.subscribe();
    let mut last_busy: Option<u64> = None;
    let mut on = state.cfg.lock().unwrap().awake();
    // The first look waits a `POLL` too: a service just started has better things to ask rapp-term first.
    let mut next = tokio::time::Instant::now() + POLL;
    loop {
        // Until the next look: only the switch flipping or the service stopping comes sooner, not every change.
        loop {
            tokio::select! {
                _ = tokio::time::sleep_until(next) => break,
                r = changed.changed() => {
                    if r.is_err() || state.awake.stopping.load(Ordering::SeqCst) {
                        return;
                    }
                    if state.cfg.lock().unwrap().awake() != on {
                        break;
                    }
                }
            }
        }
        if state.awake.stopping.load(Ordering::SeqCst) {
            return;
        }
        on = state.cfg.lock().unwrap().awake();
        let now = now_secs();
        let busy = if on && crate::term::usable(&state) {
            busy_terms(&crate::term::local(&state, &json!({"op": "told"}), TOLD_WAIT).await, now)
        } else {
            0
        };
        last_busy = if !on { None } else if busy > 0 { Some(now) } else { last_busy };
        if state.awake.busy.swap(busy, Ordering::SeqCst) != busy {
            state.notify();
        }
        let w = want(on, busy, last_busy, now);
        tx.send_if_modified(|v| std::mem::replace(v, w) != w);
        next = tokio::time::Instant::now() + if on { POLL } else { Duration::from_secs(3600) };
    }
}

/// What the holder says, on `State` and in the log: `awake_hold` / `awake_release` when the hold comes and goes,
/// `awake_hold_failed` once per failing streak.
fn reporter(state: Arc<State>) -> impl Fn(Report) {
    let failing = AtomicBool::new(false);
    move |r: Report| {
        let log = first_of_streak(&failing, &r);
        let held = match &r {
            Report::Held(h) => Some(*h),
            Report::Off => Some(false),
            Report::Failed { .. } => None,
        };
        if let Some(h) = held {
            if h {
                state.awake.failing.store(false, Ordering::SeqCst);
            }
            if state.awake.held.swap(h, Ordering::SeqCst) != h {
                let ev = if h { "awake_hold" } else { "awake_release" };
                state.log.event(Lvl::Info, ev, json!({"busy": state.awake.busy()}));
                state.notify();
            }
        }
        if let Report::Failed { code, stderr } = r {
            if !state.awake.failing.swap(true, Ordering::SeqCst) {
                state.notify();
            }
            if log {
                state.log.event(Lvl::Warn, "awake_hold_failed", json!({"code": code, "stderr": stderr}));
            }
        }
    }
}

#[cfg(not(windows))]
async fn hold(state: Arc<State>, rx: watch::Receiver<bool>) {
    let make = || std::future::ready(command(std::env::consts::OS, std::process::id()));
    crate::no_lock::supervise(rx, make, Duration::from_secs(1), crate::no_lock::SETTLE, reporter(state)).await;
}

/// The child that holds this device out of idle sleep; None where this platform cannot.
#[cfg(not(windows))]
fn command(os: &str, pid: u32) -> Option<Result<tokio::process::Command, String>> {
    let (prog, args): (&str, Vec<String>) = match os {
        // -i: no idle sleep (the display may sleep, the screen may lock); -w: gone with the service.
        "macos" => ("/usr/bin/caffeinate", vec!["-i".into(), "-w".into(), pid.to_string()]),
        // sleep only, not idle: the screen still locks. `cat` ends when the service closes its stdin.
        "linux" => (
            "systemd-inhibit",
            ["--what=sleep", "--mode=block", "--who=rapp", "--why=a terminal is at work", "cat"].map(String::from).to_vec(),
        ),
        _ => return None,
    };
    let mut c = rapp_net::proc::tokio_command(prog);
    c.args(args);
    Some(Ok(c))
}

/// Windows: a thread of its own holds `ES_SYSTEM_REQUIRED` (continuous) while `want` is true. A failed call is
/// tried again at the next `POLL`.
#[cfg(windows)]
async fn hold(state: Arc<State>, mut want: watch::Receiver<bool>) {
    use crate::no_lock::wait_for;
    let report = reporter(state);
    loop {
        if !wait_for(&mut want, true).await {
            return;
        }
        let (release, released) = std::sync::mpsc::channel::<()>();
        let (said, ok) = tokio::sync::oneshot::channel::<bool>();
        std::thread::spawn(move || {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED};
            // SAFETY: plain flags; the state belongs to this thread and ends with it.
            let prev = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
            let _ = said.send(prev != 0);
            if prev != 0 {
                let _ = released.recv();
                // SAFETY: as above.
                unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
            }
        });
        if !ok.await.unwrap_or(false) {
            report(Report::Failed { code: None, stderr: "SetThreadExecutionState failed".into() });
            tokio::select! {
                _ = tokio::time::sleep(POLL) => {}
                closed = wait_for(&mut want, false) => if !closed { return },
            }
            continue;
        }
        report(Report::Held(true));
        let open = wait_for(&mut want, false).await;
        drop(release);
        report(Report::Off);
        if !open {
            return;
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn row(v: Value) -> Value {
        let mut t = json!({"id": "term:pty:a", "name": "a", "dead": false});
        t.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        t
    }

    #[test]
    fn an_ai_tool_working_or_waiting_is_at_work() {
        assert!(at_work(&row(json!({"ps": {"state": "working", "app": "claude-code", "since": NOW - 7200}})), NOW));
        assert!(at_work(&row(json!({"ps": {"state": "blocked", "app": "codex", "since": NOW - 86_400}})), NOW), "waits for you: no time limit");
        assert!(at_work(&row(json!({"st": {"state": "blocked", "seq": 2}})), NOW), "told by the program");
        assert!(at_work(&row(json!({"host_agent": true, "ps": {"state": "working", "app": "claude-code"}})), NOW), "the Host's work counts too");
    }

    #[test]
    fn idle_done_kept_and_ended_terminals_are_not() {
        for s in ["idle", "done", "-", ""] {
            assert!(!at_work(&row(json!({"ps": {"state": s, "app": "claude-code"}})), NOW), "{s}");
        }
        assert!(!at_work(&row(json!({"keep": true, "ps": {"state": "working", "app": "claude-code"}})), NOW), "opened to stay");
        assert!(!at_work(&row(json!({"dead": true, "ps": {"state": "blocked", "app": "claude-code"}})), NOW), "ended");
        assert!(!at_work(&row(json!({})), NOW), "no state at all");
    }

    #[test]
    fn st_wins_over_ps() {
        assert!(!at_work(&row(json!({"st": {"state": "idle"}, "ps": {"state": "blocked", "app": "x"}})), NOW));
        assert!(at_work(&row(json!({"st": {"state": "working"}, "ps": {"state": "idle", "app": "x"}})), NOW));
    }

    #[test]
    fn a_plain_shell_works_only_while_typed_into() {
        let shell = |typed: Value| row(json!({"ps": {"state": "working"}, "typed": typed}));
        assert!(at_work(&shell(json!(NOW - 60)), NOW));
        assert!(at_work(&shell(json!(NOW - TYPED_WITHIN)), NOW));
        assert!(!at_work(&shell(json!(NOW - TYPED_WITHIN - 1)), NOW), "a server left running");
        assert!(!at_work(&shell(json!(0)), NOW), "never typed into");
        // An old rapp-term says no `typed`; its `input` stands in.
        assert!(at_work(&row(json!({"ps": {"state": "working"}, "input": NOW - 10})), NOW));
    }

    #[test]
    fn busy_terms_counts_the_rows_at_work() {
        let told = json!({"ok": true, "terms": [
            {"id": "a", "ps": {"state": "working", "app": "claude-code"}},
            {"id": "b", "ps": {"state": "idle", "app": "claude-code"}},
            {"id": "c", "ps": {"state": "blocked", "app": "codex"}},
            {"id": "d", "keep": true, "ps": {"state": "working", "app": "x"}},
        ]});
        assert_eq!(busy_terms(&told, NOW), 2);
        assert_eq!(busy_terms(&json!({"ok": true, "terms": []}), NOW), 0);
        assert_eq!(busy_terms(&json!({"error": "terminal sessions are off"}), NOW), 0, "no answer: nothing at work");
    }

    #[test]
    fn the_hold_outlasts_work_by_the_grace() {
        assert!(want(true, 1, Some(NOW), NOW));
        assert!(want(true, 0, Some(NOW - GRACE + 1), NOW), "between two turns");
        assert!(!want(true, 0, Some(NOW - GRACE), NOW), "idle for the grace: let go");
        assert!(!want(true, 0, None, NOW));
        assert!(!want(false, 3, Some(NOW), NOW), "switched off");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_command_holds_idle_sleep_only() {
        let args = |os| {
            let c = command(os, 4242).unwrap().unwrap();
            let c = c.as_std();
            std::iter::once(c.get_program()).chain(c.get_args()).map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(args("macos"), ["/usr/bin/caffeinate", "-i", "-w", "4242"]);
        let linux = args("linux");
        assert_eq!(linux[0], "systemd-inhibit");
        assert!(linux.contains(&"--what=sleep".to_string()) && linux.contains(&"--mode=block".to_string()), "{linux:?}");
        assert!(!linux.iter().any(|a| a.contains("idle")), "the screen still locks: {linux:?}");
        assert!(command("freebsd", 1).is_none());
    }
}
