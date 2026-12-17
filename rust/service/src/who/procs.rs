//! The process table of this device, for `rapp who check` (an `app` or `process` check) and `rapp who scan`: `ps` on
//! macOS and Linux. Elsewhere (Windows, the owner's call of 2026-12-14 for the first stage) there is none, and those
//! checks are not reported.

use std::process::{Command, Stdio};

/// Whether this platform has a process table here.
pub(crate) const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "linux"));

/// Where `ps` is: not looked up on `PATH`, which a service started by launchd or systemd may not have.
const PS: [&str; 2] = ["/bin/ps", "/usr/bin/ps"];

/// One process: `comm` is its executable's path on macOS, its (at most 15-letter) name on Linux.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Proc {
    /// `rapp who scan` finds a listening process's path by it.
    pub pid: u32,
    // Kept for what the table has; nothing reads it yet (rapp-term's `whose` walks up to the terminal itself).
    #[allow(dead_code)]
    pub ppid: u32,
    pub comm: String,
}

/// Every process of this device; None when the table cannot be had (no `ps`, it failed, another platform). Blocks: run
/// it off the async threads.
pub(crate) fn list() -> Option<Vec<Proc>> {
    if !SUPPORTED {
        return None;
    }
    let ps = PS.iter().find(|p| std::path::Path::new(p).exists())?;
    let out = Command::new(ps)
        .args(["-A", "-o", "pid=,ppid=,comm="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let rows = parse(&String::from_utf8_lossy(&out.stdout));
    // `ps` itself is always there: none at all is a table that could not be read.
    (!rows.is_empty()).then_some(rows)
}

/// `ps -o pid=,ppid=,comm=`: two numbers, then the rest of the line (a path may have spaces). Lines that are not that
/// are skipped.
pub(crate) fn parse(out: &str) -> Vec<Proc> {
    out.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let (pid, rest) = line.split_once(char::is_whitespace)?;
            let rest = rest.trim_start();
            let (ppid, comm) = rest.split_once(char::is_whitespace)?;
            let comm = comm.trim();
            if comm.is_empty() {
                return None;
            }
            Some(Proc { pid: pid.parse().ok()?, ppid: ppid.parse().ok()?, comm: comm.to_string() })
        })
        .collect()
}

/// Whether a process is called `name`: the last part of its `comm`.
pub(crate) fn has_process(procs: &[Proc], name: &str) -> bool {
    procs.iter().any(|p| p.comm.rsplit('/').next() == Some(name))
}
