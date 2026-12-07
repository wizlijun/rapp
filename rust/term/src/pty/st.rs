//! The state the `rapp term` commands see. The program says it (OSC 7501), or the shell with rApp's hook by its prompts
//! and runs: whichever spoke last, in the order of the output. A program's `done` outlives it, and must not hide the
//! next command. While the program is `blocked` it always decides. The session list's `ps` is the program's alone.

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
        let shell_last = line.marked && self.shell_last.load(Ordering::Relaxed);
        let state = match ps {
            Some(p) if !shell_last || p.state == "blocked" => p.state.as_str(),
            _ if !line.marked => return None,
            _ if line.running.is_some() || line.norun && self.other_in_front() => "working",
            // The first line: nothing has run yet.
            _ if line.turns == 1 => "idle",
            _ => "done",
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
    use crate::pty::fit::Window;
    use crate::pty::grid::Emu;
    use crate::pty::ps::Tracker;
    use crate::pty::reply::tests::shared;
    use std::sync::Mutex;

    /// The hook is in place.
    const HOOK: &str = "\x1b]7502;state;cwd=L3Q=\x07";
    const RUN: &str = "\x1b]7502;run;bHM=\x07";
    const MARK: &str = "\x1b]133;A;rapp=1\x07";
    /// A mark that is not the hook's.
    const OTHER_MARK: &str = "\x1b]133;A\x07";
    const IDLE: &str = "\x1b]7501;state=idle\x07";
    const WORKING: &str = "\x1b]7501;state=working\x07";
    const DONE: &str = "\x1b]7501;state=done\x07";
    const ERROR: &str = "\x1b]7501;state=error\x07";
    const BLOCKED: &str = "\x1b]7501;state=blocked:kind=permission\x07";
    const CLEAR: &str = "\x1b]7501;state=clear\x07";

    /// A pty that gives one of `reads` at a time, and notes the state once the one before has been dealt with.
    struct Pty<'a> {
        sh: &'a Shared,
        reads: std::vec::IntoIter<String>,
        seen: &'a mut Vec<Option<St>>,
    }

    impl std::io::Read for Pty<'_> {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.seen.push(self.sh.st());
            let Some(r) = self.reads.next() else { return Ok(0) };
            b[..r.len()].copy_from_slice(r.as_bytes());
            Ok(r.len())
        }
    }

    /// The state after each of `reads`, which go through the output pump.
    fn pump<const N: usize>(sh: &Shared, reads: [&[&str]; N]) -> [Option<St>; N] {
        let mut seen = Vec::new();
        let reads = reads.map(|r| r.concat()).to_vec().into_iter();
        let pty = Pty { sh, reads, seen: &mut seen };
        let (tx, _drained) = tokio::sync::oneshot::channel();
        let window = Mutex::new(Window::new(Vec::new()));
        holder::pump_output(pty, &window, sh, tx, Emu::feed, Some(Tracker::default()), |_: &Shared| {});
        // The first is from before any of them.
        seen.split_off(1).try_into().unwrap()
    }

    fn st(state: &str, seq: u64) -> Option<St> {
        Some(St { state: state.into(), seq })
    }

    #[test]
    fn a_program_that_reports_after_its_run_decides() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK], &[RUN], &[IDLE], &[WORKING], &[DONE]]);
        assert_eq!(got, [st("idle", 1), st("working", 2), st("idle", 3), st("working", 4), st("done", 5)]);
        // Both in one read.
        let (sh, _rx) = shared();
        assert_eq!(pump(&sh, [&[HOOK, MARK], &[RUN, IDLE]]), [st("idle", 1), st("idle", 3)]);
    }

    #[test]
    fn a_status_left_by_a_program_does_not_hide_the_next_run() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK], &[RUN, DONE], &[MARK], &[RUN], &[MARK]]);
        assert_eq!(got, [st("idle", 1), st("done", 3), st("done", 4), st("working", 5), st("done", 6)]);
        assert_eq!(sh.status().ps.unwrap().state, "done", "the list still has the program's");
    }

    #[test]
    fn a_prompt_after_the_programs_last_report_decides() {
        for reads in [[&[HOOK, MARK, RUN][..], &[ERROR], &[MARK]], [&[HOOK, MARK], &[RUN], &[ERROR, MARK]]] {
            let (sh, _rx) = shared();
            assert_eq!(pump(&sh, reads)[2], st("done", 4), "{reads:?}");
        }
    }

    #[test]
    fn a_program_that_says_the_same_as_the_last_one_decides_too() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK, RUN, ERROR], &[MARK], &[RUN], &[ERROR]]);
        assert_eq!(got.map(|s| s.unwrap().state), ["error", "done", "working", "error"]);
    }

    #[test]
    fn a_mark_that_is_not_the_hooks_decides_nothing() {
        let (sh, _rx) = shared();
        assert_eq!(pump(&sh, [&[HOOK, MARK, RUN, ERROR], &[OTHER_MARK]]), [st("error", 3), st("error", 3)]);
    }

    #[test]
    fn a_blocked_program_decides_whatever_the_hook_says() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK, RUN], &[BLOCKED], &[RUN], &[HOOK]]);
        assert_eq!(got, [st("working", 2), st("blocked", 3), st("blocked", 4), st("blocked", 4)]);
        // Both in one read; a prompt ends the question itself.
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK], &[BLOCKED, RUN], &[MARK]]);
        assert_eq!(got, [st("idle", 1), st("blocked", 3), st("done", 5)]);
    }

    #[test]
    fn a_program_in_a_shell_without_the_hook_decides() {
        let (sh, _rx) = shared();
        assert_eq!(pump(&sh, [&[DONE], &[MARK]]), [st("done", 1), st("done", 1)]);
    }

    #[test]
    fn a_hooked_shell_has_a_state() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK], &[MARK], &[OTHER_MARK], &[RUN], &[MARK], &[OTHER_MARK]]);
        assert_eq!(got, [None, st("idle", 1), st("idle", 1), st("working", 2), st("done", 3), st("done", 3)]);
    }

    #[test]
    fn seq_never_goes_back() {
        let (sh, _rx) = shared();
        let got = pump(&sh, [&[HOOK, MARK], &[RUN], &[WORKING], &[DONE], &[CLEAR], &[MARK], &[BLOCKED]]).map(Option::unwrap);
        assert!(got.windows(2).all(|w| w[0].seq < w[1].seq), "{got:?}");
        assert_eq!(got.map(|s| s.state), ["idle", "working", "working", "done", "working", "done", "blocked"]);
    }

    #[test]
    fn an_unhooked_shell_has_none() {
        let (sh, _rx) = shared();
        assert_eq!(pump(&sh, [&[MARK], &[OTHER_MARK]]), [None, None]);
    }

    #[test]
    fn bash_without_runs_is_working_while_another_program_is_in_front() {
        let (sh, _rx) = shared();
        assert_eq!(pump(&sh, [&["\x1b]7502;state;norun=MQ==\x07", MARK]]), [st("idle", 1)], "not looked up yet");
        let front = |prog: &str, shell: bool| {
            *sh.fg.lock().unwrap() = Fg { prog: Some(prog.into()), shell, probed: true, ..Default::default() };
        };
        front("bash", true);
        assert_eq!(sh.st(), st("idle", 1));
        front("sleep", false);
        assert_eq!(sh.st(), st("working", 1));
        front("bash", true);
        assert_eq!(pump(&sh, [&[MARK]]), [st("done", 2)]);
    }
}
