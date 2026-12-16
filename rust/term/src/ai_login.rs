//! Whether an AI CLI is signed in, asked by the shell hook before it adds the default model (model tier spec §3): the CLI's
//! own status command, read-only and local, within [`WAIT`]. One that is not signed in starts as the person typed it, so
//! that its sign-in page is what they see; one of which that cannot be told does too. `rapp-term ai-login <cli> [args…]`
//! answers with its exit code alone.

use std::io::Read as _;
use std::os::fd::AsRawFd as _;
use std::os::unix::process::CommandExt as _;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The longest the status command may take: about 0.1 s each, as measured on 2026-12-17.
pub const WAIT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Login {
    Yes,
    No,
    /// Out of time, or an answer not known (a CLI too old for the command).
    Unsure,
    /// No such program on the PATH.
    Missing,
}

impl Login {
    /// What `rapp-term ai-login` exits with. The hook takes any other code (no such command, not run) as if it had not asked.
    pub fn code(self) -> i32 {
        match self {
            Login::Yes => 0,
            Login::No => 10,
            Login::Unsure => 11,
            Login::Missing => 12,
        }
    }
}

/// The status command of `prog`, and what it says, beside exit code 1, when not signed in (blanks left out, lower case;
/// Claude Code 2.1.349, Codex 0.172.0, agy of 2026-12-17). An older CLI may exit with 1 for a command it does not know.
fn status(prog: &str) -> Option<(&'static [&'static str], &'static str)> {
    Some(match prog {
        "claude" => (&["auth", "status"], "\"loggedin\":false"),
        "codex" => (&["login", "status"], "notloggedin"),
        "agy" => (&["login", "--status"], "notsignedin"),
        _ => return None,
    })
}

/// Whether `prog`, to be run with `args`, is signed in. Yes without asking when it needs no sign-in of its own: a
/// subcommand, help or the version, or a provider the person picked.
pub fn of(prog: &str, args: &[String], wait: Duration) -> Login {
    let Some((cmd, no)) = status(prog) else { return Login::Yes };
    if !crate::ai_start::asks_model(prog, args) || crate::ai_start::own_setup_here(prog) {
        return Login::Yes;
    }
    let mut c = Command::new(prog);
    c.args(cmd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // A session of its own: it cannot stop at the terminal, and what it started goes with it.
    // SAFETY: setsid is async-signal-safe and touches no memory.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Login::Missing,
        Err(_) => return Login::Unsure,
    };
    let end = Instant::now() + wait;
    let code = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            _ => break None,
        }
    };
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: a signal to the group it leads.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    let _ = child.wait();
    match code {
        Some(0) => Login::Yes,
        Some(1) => {
            let said = child.stdout.take().map(ready).unwrap_or_default() + &child.stderr.take().map(ready).unwrap_or_default();
            let said: String = said.to_lowercase().split_whitespace().collect();
            if said.contains(no) { Login::No } else { Login::Unsure }
        }
        _ => Login::Unsure,
    }
}

/// What is in the pipe now: never waits for a process that still holds the other end.
fn ready(mut pipe: impl std::io::Read + std::os::fd::AsRawFd) -> String {
    // SAFETY: the flags of a descriptor owned here.
    unsafe {
        let fl = libc::fcntl(pipe.as_raw_fd(), libc::F_GETFL);
        if fl < 0 || libc::fcntl(pipe.as_raw_fd(), libc::F_SETFL, fl | libc::O_NONBLOCK) < 0 {
            return String::new();
        }
    }
    let mut out = Vec::new();
    // An error (nothing more yet) keeps what was read.
    let _ = pipe.by_ref().take(64 * 1024).read_to_end(&mut out);
    String::from_utf8_lossy(&out).into_owned()
}

/// `rapp-term ai-login <cli> [args…]`.
pub fn main(argv: &[String]) -> i32 {
    let Some((prog, args)) = argv.split_first() else { return 2 };
    // Ctrl+C goes to this one too, and would leave the status command behind.
    // SAFETY: no handler is put in, the signal is only ignored.
    unsafe { libc::signal(libc::SIGINT, libc::SIG_IGN) };
    of(prog, args, WAIT).code()
}
