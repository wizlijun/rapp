//! The state the `rapp term` commands see. A program that reports its own (OSC 7501) has that one; without it, a shell
//! with rApp's hook has one from its prompts and runs. The session list's `ps` is the program's alone.

use super::ps::Ps;
use super::shell::ShellState;
use super::{holder, Shared};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct St {
    /// idle | working | done | blocked | error
    pub state: String,
    /// How often the program's status changed and the hook marked a new line or a run: it only goes up. Not `ps.seq`.
    pub seq: u64,
}

impl Shared {
    /// The state now; none when neither the program nor the shell's hook says.
    pub fn st(&self) -> Option<St> {
        // In the order `reply::apply` takes them.
        let ps = self.ps.lock().unwrap_or_else(|e| e.into_inner());
        let line = self.shell.lock().unwrap_or_else(|e| e.into_inner());
        self.st_with(&ps, &line)
    }

    /// [`Shared::st`] for who has `ps` and `shell` locked already.
    pub fn st_with(&self, ps: &Option<Ps>, line: &ShellState) -> Option<St> {
        let state = match ps {
            Some(p) => p.state.as_str(),
            None if !line.marked => return None,
            None if line.running.is_some() || line.norun && self.other_in_front() => "working",
            // The first line: nothing has run yet.
            None if line.turns == 1 => "idle",
            None => "done",
        };
        Some(St { state: state.to_string(), seq: self.ps_seq.load(Ordering::Relaxed) + line.turns })
    }

    /// Whether a program other than the terminal's own shell is known to be in front.
    fn other_in_front(&self) -> bool {
        let fg = self.fg.lock().unwrap_or_else(|e| e.into_inner());
        fg.probed && !holder::own_shell(&fg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::fg::Fg;
    use crate::pty::ps::Tracker;
    use crate::pty::reply::tests::shared;
    use crate::pty::shell::Report;

    fn hook(sh: &Shared, norun: bool) {
        let r = Report::State { cwd: None, venv: None, conda: None, conda_name: None, norun };
        sh.shell.lock().unwrap().apply(r);
    }

    fn mark(sh: &Shared, own: bool) {
        sh.shell.lock().unwrap().prompt(own);
    }

    fn run(sh: &Shared) {
        sh.shell.lock().unwrap().apply(Report::Run("ls".into()));
    }

    fn report(sh: &Shared, t: &mut Tracker, body: &str) {
        assert!(t.feed(format!("\x1b]7501;{body}\x07").as_bytes(), 1).changed);
        sh.set_ps(t.ps().cloned());
    }

    fn st(state: &str, seq: u64) -> Option<St> {
        Some(St { state: state.into(), seq })
    }

    #[test]
    fn the_program_goes_before_the_shell() {
        let (sh, _rx) = shared();
        hook(&sh, false);
        mark(&sh, true);
        run(&sh);
        assert_eq!(sh.st(), st("working", 2));
        report(&sh, &mut Tracker::default(), "state=blocked:kind=permission");
        assert_eq!(sh.st(), st("blocked", 3));
    }

    #[test]
    fn a_hooked_shell_has_a_state() {
        let (sh, _rx) = shared();
        hook(&sh, false);
        assert_eq!(sh.st(), None, "no prompt yet");
        mark(&sh, true);
        assert_eq!(sh.st(), st("idle", 1));
        mark(&sh, false);
        assert_eq!(sh.st(), st("idle", 1), "the same prompt, drawn again");
        run(&sh);
        assert_eq!(sh.st(), st("working", 2));
        mark(&sh, true);
        assert_eq!(sh.st(), st("done", 3));
        mark(&sh, false);
        assert_eq!(sh.st(), st("done", 3));
    }

    #[test]
    fn seq_never_goes_back() {
        let (sh, _rx) = shared();
        let mut t = Tracker::default();
        hook(&sh, false);
        mark(&sh, true);
        let mut last = sh.st().unwrap().seq;
        let mut up = |what: &str, state: &str| {
            let now = sh.st().unwrap();
            assert_eq!(now.state, state, "{what}");
            assert!(now.seq > last, "{what}: {} after {last}", now.seq);
            last = now.seq;
        };
        run(&sh);
        up("run", "working");
        report(&sh, &mut t, "state=working");
        up("the program works", "working");
        report(&sh, &mut t, "state=done");
        up("the program is done", "done");
        report(&sh, &mut t, "state=clear");
        up("the status is cleared", "working");
        mark(&sh, true);
        up("the prompt is back", "done");
        report(&sh, &mut t, "state=blocked");
        up("the next program", "blocked");
    }

    #[test]
    fn an_unhooked_shell_has_none() {
        let (sh, _rx) = shared();
        mark(&sh, true);
        mark(&sh, false);
        assert_eq!(sh.st(), None);
    }

    #[test]
    fn bash_without_runs_is_working_while_another_program_is_in_front() {
        let (sh, _rx) = shared();
        hook(&sh, true);
        mark(&sh, true);
        assert_eq!(sh.st(), st("idle", 1), "not looked up yet");
        let front = |prog: &str, shell: bool| {
            *sh.fg.lock().unwrap() = Fg { prog: Some(prog.into()), shell, probed: true, ..Default::default() };
        };
        front("bash", true);
        assert_eq!(sh.st(), st("idle", 1));
        front("sleep", false);
        assert_eq!(sh.st(), st("working", 1));
        front("bash", true);
        mark(&sh, true);
        assert_eq!(sh.st(), st("done", 2));
    }
}
