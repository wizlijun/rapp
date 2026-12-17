//! The process table of this device, for `rapp who check` (an `app` or `process` check) and `rapp who scan`: `ps` on
//! macOS and Linux. Elsewhere (Windows, the owner's call of 2026-12-14 for the first stage) there is none, and those
//! checks are not reported.

use std::process::{Command, Stdio};

/// Whether this platform has a process table here.
pub(crate) const SUPPORTED: bool = cfg!(any(target_os = "macos", target_os = "linux"));

/// Where `ps` is: not looked up on `PATH`, which a service started by launchd or systemd may not have.
const PS: [&str; 2] = ["/bin/ps", "/usr/bin/ps"];

/// One process: `comm` is its executable's path on macOS. On Linux it is the name `ps` gives (cut to 15 bytes), or the
/// executable's whole path when that name may have been cut (`whole_name`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Proc {
    /// `rapp who scan` finds a listening process's path by it.
    pub pid: u32,
    /// `rapp who scan` tells rApp's own programs by it: this service's children.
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
    #[allow(unused_mut)]
    let mut rows = parse(&String::from_utf8_lossy(&out.stdout));
    #[cfg(target_os = "linux")]
    for p in rows.iter_mut().filter(|p| p.comm.len() >= LINUX_COMM) {
        let exe = std::fs::read_link(format!("/proc/{}/exe", p.pid)).ok().map(|e| e.to_string_lossy().into_owned());
        let argv0 = std::fs::read(format!("/proc/{}/cmdline", p.pid))
            .ok()
            .and_then(|b| b.split(|c| *c == 0).next().map(|a| String::from_utf8_lossy(a).into_owned()));
        p.comm = whole_name(std::mem::take(&mut p.comm), exe, argv0);
    }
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

/// The most bytes of a name Linux keeps for a process (`TASK_COMM_LEN` less its end): `ps` gives no more.
#[cfg(any(target_os = "linux", test))]
const LINUX_COMM: usize = 15;

/// The whole name of a process whose `comm` Linux may have cut to [`LINUX_COMM`] bytes: the path of its executable
/// (`/proc/<pid>/exe`, readable for this user's own processes), else the first word of its command line, either taken
/// only when its last part starts with `comm`. Neither: `comm` as it is.
#[cfg(any(target_os = "linux", test))]
pub(crate) fn whole_name(comm: String, exe: Option<String>, argv0: Option<String>) -> String {
    if comm.len() < LINUX_COMM {
        return comm;
    }
    let fits = |path: &str| path.rsplit('/').next().is_some_and(|last| last.as_bytes().starts_with(comm.as_bytes()));
    // A running executable that was replaced reads "<path> (deleted)".
    let exe = exe.map(|e| e.strip_suffix(" (deleted)").map(str::to_string).unwrap_or(e));
    exe.into_iter().chain(argv0).find(|p| fits(p)).unwrap_or(comm)
}

/// Whether a process is called `name`: the last part of its `comm`.
pub(crate) fn has_process(procs: &[Proc], name: &str) -> bool {
    procs.iter().any(|p| p.comm.rsplit('/').next() == Some(name))
}
