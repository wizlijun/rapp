//! What the pty's foreground process group is running, and where.

use std::path::PathBuf;

/// The foreground program of a holder. A failed read keeps the last value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fg {
    /// argv[0]'s file name (no leading `-`), else the process name.
    pub prog: Option<String>,
    /// The program's current directory.
    pub cwd: Option<PathBuf>,
    /// True when the foreground group is the process the holder started.
    pub shell: bool,
    /// True once a probe ran (so `shell` means something).
    pub probed: bool,
    /// The foreground process group (its leader's pid), as last probed.
    pub pgrp: Option<i32>,
    /// On Windows, the shell's latest OSC 7502 cwd (PowerShell `cd` updates `$PWD` without changing its Win32 PEB cwd).
    #[cfg(windows)]
    pub hook_cwd: Option<PathBuf>,
}

/// The file name of `argv0`, without a leading `-` (login shells are `-zsh`) and without a trailing `.exe`
/// (case-insensitive) so Windows titles read `claude`, not `claude.exe`.
pub fn prog_name(argv0: &str) -> String {
    let base = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
    crate::id::without_exe(base.trim_start_matches('-')).to_string()
}

/// Other names a program is in front by. Antigravity's CLI is started as `agy` and says so, yet on some installs it is in
/// front as `antigravity` (seen 2026-12-18) or `antigravity-cli`.
const ALSO: [(&str, &[&str]); 1] = [("agy", &["antigravity", "antigravity-cli"])];

/// Whether `fg`, the program in front, is `prog` (a start command's first word): the same file name, in any case, or a
/// name `prog` is also in front by.
pub fn same_prog(fg: &str, prog: &str) -> bool {
    let (fg, prog) = (prog_name(fg), prog_name(prog));
    let is = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    !prog.is_empty() && (is(&fg, &prog) || ALSO.iter().any(|(p, also)| is(&prog, p) && also.iter().any(|a| is(&fg, a))))
}

/// The names this process goes by: its argv[0] and its executable's file name. A child of the holder that still has
/// one of them before it was ever seen has been forked but is not its program yet.
fn own_names() -> &'static [String] {
    static OWN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    OWN.get_or_init(|| {
        let argv0 = std::env::args_os().next().map(PathBuf::from);
        let exe = std::env::current_exe().ok();
        let mut v: Vec<String> = argv0.into_iter().chain(exe).map(|p| prog_name(&p.to_string_lossy())).filter(|n| !n.is_empty()).collect();
        v.dedup();
        v
    })
}

impl Fg {
    /// Reads the foreground group again; true when anything changed.
    pub fn update(&mut self, pgrp: Option<i32>, child_pid: u32) -> bool {
        self.update_with(pgrp, child_pid, own_names(), probe)
    }

    /// `update` with the holder's own names and the reader given. Spawning returns once the child has begun its
    /// exec, and on macOS a look just then can still find the holder's image (its name, `rapp-term`). Before any look
    /// has worked, that one counts as a failed read: nothing in it is taken, so no title, timeline line or `shell`
    /// comes from a program that never ran. Once one has, any name is the program's (the shell may `exec rapp-term`),
    /// and so is any name further on in the group.
    fn update_with(
        &mut self,
        pgrp: Option<i32>,
        child_pid: u32,
        own: &[String],
        probe: impl Fn(i32) -> (Option<String>, Option<PathBuf>),
    ) -> bool {
        let before = self.clone();
        if let Some(g) = pgrp {
            let (prog, cwd) = probe(g);
            if !self.probed && g as u32 == child_pid && prog.as_ref().is_some_and(|p| own.contains(p)) {
                return false;
            }
            if prog.is_some() {
                self.prog = prog;
            }
            let is_shell = g as u32 == child_pid;
            #[cfg(windows)]
            let next_cwd = if is_shell { self.hook_cwd.clone().or(cwd) } else { cwd };
            #[cfg(not(windows))]
            let next_cwd = cwd;
            if next_cwd.is_some() {
                self.cwd = next_cwd;
            }
            self.shell = is_shell;
            self.probed = true;
            self.pgrp = Some(g);
        }
        *self != before
    }
}

/// The program name and current directory of process `pid`; none for what cannot be read.
pub fn probe(pid: i32) -> (Option<String>, Option<PathBuf>) {
    if pid <= 0 {
        return (None, None);
    }
    let prog = argv0(pid).map(|a| prog_name(&a)).filter(|n| !n.is_empty()).or_else(|| proc_name(pid));
    (prog, cwd(pid))
}

#[cfg(target_os = "macos")]
fn argv0(pid: i32) -> Option<String> {
    let buf = procargs2(pid)?;
    let (argv, _) = parse_procargs2(&buf, false)?;
    argv.into_iter().next()
}

/// The kernel's `KERN_PROCARGS2` record of process `pid`.
#[cfg(target_os = "macos")]
fn procargs2(pid: i32) -> Option<Vec<u8>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut size = 0usize;
    let null = std::ptr::null_mut();
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, null, &mut size, null, 0) } != 0 || size < 5 {
        return None;
    }
    let mut buf = vec![0u8; size];
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut size, null, 0) } != 0 {
        return None;
    }
    buf.truncate(size);
    Some(buf)
}

/// A `KERN_PROCARGS2` record: argc (i32), the exec path, NUL padding, argc argv strings, then the environment up to
/// an empty string. The argv, and (with `env`) the `ENV_KEPT` entries of the environment.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_procargs2(buf: &[u8], env: bool) -> Option<LaunchInfo> {
    let argc = i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?);
    let rest = buf.get(4..)?;
    let after_path = rest.iter().position(|&b| b == 0)?;
    let rest = &rest[after_path..];
    let start = rest.iter().position(|&b| b != 0)?;
    let mut strings = rest[start..].split(|&b| b == 0);
    let mut argv = Vec::new();
    for _ in 0..argc.max(0) {
        argv.push(String::from_utf8_lossy(strings.next()?).into_owned());
    }
    let kept = if env { kept_env(strings.take_while(|s| !s.is_empty())) } else { Vec::new() };
    Some((argv, kept))
}

/// Of `KEY=value` entries, only the `ENV_KEPT` ones.
pub(super) fn kept_env<'a>(entries: impl Iterator<Item = &'a [u8]>) -> Vec<(String, String)> {
    entries
        .filter_map(|e| {
            let eq = e.iter().position(|&b| b == b'=')?;
            let key = std::str::from_utf8(&e[..eq]).ok()?;
            ENV_KEPT.contains(&key).then(|| (key.to_string(), String::from_utf8_lossy(&e[eq + 1..]).into_owned()))
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn argv0(pid: i32) -> Option<String> {
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let first = raw.split(|&b| b == 0).next()?;
    String::from_utf8(first.to_vec()).ok().filter(|s| !s.is_empty())
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn argv0(_pid: i32) -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn proc_name(pid: i32) -> Option<String> {
    let mut buf = [0u8; 256];
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned())
}

#[cfg(target_os = "linux")]
fn proc_name(pid: i32) -> Option<String> {
    let s = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    Some(s.trim_end().to_string()).filter(|s| !s.is_empty())
}

#[cfg(windows)]
fn proc_name(pid: i32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid as u32) };
    if !h.is_null() {
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) };
        unsafe { CloseHandle(h) };
        if ok != 0 && len > 0 {
            let s = String::from_utf16_lossy(&buf[..len as usize]);
            let name = prog_name(&s);
            if !name.is_empty() {
                return Some(name);
            }
        }
    }
    snapshot_proc_name(pid as u32).map(|s| prog_name(&s)).filter(|n| !n.is_empty())
}

#[cfg(windows)]
fn snapshot_proc_name(target: u32) -> Option<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };

    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return None;
    }
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut found = None;
    if unsafe { Process32FirstW(snap, &mut entry) } != 0 {
        loop {
            if entry.th32ProcessID == target {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                found = Some(String::from_utf16_lossy(&entry.szExeFile[..len]));
                break;
            }
            if unsafe { Process32NextW(snap, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snap) };
    found
}

/// The foreground process for `shell_pid` on Windows: the newest (by creation time) descendant of `shell_pid`
/// excluding console host helpers (`conhost.exe`, `OpenConsole.exe`), or `shell_pid` itself when none exist.
#[cfg(windows)]
pub fn foreground(shell_pid: u32) -> Option<i32> {
    use std::collections::{HashMap, VecDeque};
    use windows_sys::Win32::Foundation::{CloseHandle, FALSE, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

    if shell_pid == 0 {
        return None;
    }
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return Some(shell_pid as i32);
    }
    let mut children: HashMap<u32, Vec<(u32, String)>> = HashMap::new();
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    if unsafe { Process32FirstW(snap, &mut entry) } != 0 {
        loop {
            let pid = entry.th32ProcessID;
            let ppid = entry.th32ParentProcessID;
            if pid != 0 && pid != ppid {
                let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                children.entry(ppid).or_default().push((pid, name));
            }
            if unsafe { Process32NextW(snap, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snap) };

    let mut queue = VecDeque::new();
    queue.push_back(shell_pid);
    let mut best: Option<(u64, u32)> = None;
    let mut visited = std::collections::HashSet::new();
    visited.insert(shell_pid);

    while let Some(parent) = queue.pop_front() {
        let Some(kids) = children.get(&parent) else { continue };
        for (pid, name) in kids {
            if !visited.insert(*pid) {
                continue;
            }
            if name.eq_ignore_ascii_case("conhost.exe") || name.eq_ignore_ascii_case("OpenConsole.exe") {
                continue;
            }
            queue.push_back(*pid);
            let created = process_creation_time(*pid);
            if best.is_none_or(|(bt, bp)| created > bt || (created == bt && *pid > bp)) {
                best = Some((created, *pid));
            }
        }
    }

    fn process_creation_time(pid: u32) -> u64 {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid) };
        if h.is_null() {
            return 0;
        }
        let (mut c, mut e, mut k, mut u) = (
            FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
            FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
            FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
            FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
        );
        let ok = unsafe { GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) };
        unsafe { CloseHandle(h) };
        if ok != 0 {
            ((c.dwHighDateTime as u64) << 32) | (c.dwLowDateTime as u64)
        } else {
            0
        }
    }

    Some(best.map_or(shell_pid, |(_, pid)| pid) as i32)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn proc_name(_pid: i32) -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
pub(super) fn cwd(pid: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, (&mut info as *mut libc::proc_vnodepathinfo).cast(), size) };
    if n < size {
        return None;
    }
    let path = &info.pvi_cdir.vip_path;
    let bytes: Vec<u8> = path.iter().flat_map(|row| row.iter()).map(|&c| c as u8).take_while(|&b| b != 0).collect();
    (!bytes.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(&bytes)))
}

#[cfg(target_os = "linux")]
pub(super) fn cwd(pid: i32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

#[cfg(windows)]
pub(super) fn cwd(pid: i32) -> Option<PathBuf> {
    super::fg_win::cwd(pid)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub(super) fn cwd(_pid: i32) -> Option<PathBuf> {
    None
}

/// Who runs process `pid`, what started it and when; none when there is no such process, when it is a zombie, or when
/// we may not look at it (on macOS those of another user).
#[cfg(target_os = "macos")]
pub fn proc_of(pid: u32) -> Option<super::pr::Proc> {
    let pid = i32::try_from(pid).ok().filter(|p| *p > 0)?;
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size) };
    if n < size || info.pbi_status == libc::SZOMB {
        return None;
    }
    // `pbi_uid` is the effective user.
    let start = info.pbi_start_tvsec * 1_000_000 + info.pbi_start_tvusec;
    Some(super::pr::Proc { uid: info.pbi_uid, ppid: info.pbi_ppid, start })
}

/// Who runs process `pid`, what started it and when; none when there is no such process, when it is a zombie, or when
/// we may not look at it.
#[cfg(target_os = "linux")]
pub fn proc_of(pid: u32) -> Option<super::pr::Proc> {
    // The name in `stat` may be any bytes.
    let read = |name: &str| Some(String::from_utf8_lossy(&std::fs::read(format!("/proc/{pid}/{name}")).ok()?).into_owned());
    parse_proc(&read("stat")?, &read("status")?)
}

#[cfg(windows)]
pub fn proc_of(pid: u32) -> Option<super::pr::Proc> {
    super::fg_win::proc_of(pid)
}

#[cfg(windows)]
pub fn own_uid() -> u32 {
    super::fg_win::own_uid()
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn proc_of(_pid: u32) -> Option<super::pr::Proc> {
    None
}

/// Linux's `/proc/<pid>/stat` and `status` of one process. The name in `stat` is in parentheses and may hold spaces and
/// parentheses itself: the fields are counted behind the last one.
#[cfg(unix)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_proc(stat: &str, status: &str) -> Option<super::pr::Proc> {
    let mut fields = stat.rsplit_once(')')?.1.split_whitespace();
    if matches!(fields.next()?, "Z" | "X") {
        return None;
    }
    let ppid = fields.next()?.parse().ok()?;
    // The 22nd field of the line, in clock ticks since the system started.
    let start = fields.nth(17)?.parse().ok()?;
    // The real user, then the effective one.
    let uid = status.lines().find_map(|l| l.strip_prefix("Uid:"))?.split_whitespace().nth(1)?.parse().ok()?;
    Some(super::pr::Proc { uid, ppid, start })
}

/// A process's argv, and the `ENV_KEPT` entries of its starting environment.
pub type LaunchInfo = (Vec<String>, Vec<(String, String)>);

/// The environment variables a snapshot keeps of a foreground program; no other is ever kept. (The whole environment is read
/// only to run the program again for its list of conversations, as it runs: [`program_env`].)
pub const ENV_KEPT: [&str; 3] = ["VIRTUAL_ENV", "CONDA_PREFIX", "CONDA_DEFAULT_ENV"];

/// The argv of process `pid` and, of its starting environment, only the `ENV_KEPT` entries; none when unreadable.
#[cfg(target_os = "macos")]
pub fn launch_info(pid: i32) -> Option<LaunchInfo> {
    if pid <= 0 {
        return None;
    }
    parse_procargs2(&procargs2(pid)?, true).filter(|(argv, _)| !argv.is_empty())
}

/// The argv of process `pid` and, of its starting environment, only the `ENV_KEPT` entries; none when unreadable.
#[cfg(target_os = "linux")]
pub fn launch_info(pid: i32) -> Option<LaunchInfo> {
    if pid <= 0 {
        return None;
    }
    let raw = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv: Vec<String> = raw.split(|&b| b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    if argv.is_empty() {
        return None;
    }
    let env = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
    Some((argv, kept_env(env.split(|&b| b == 0))))
}

/// The argv of process `pid` and, of its starting environment, only the `ENV_KEPT` entries; none when unreadable.
#[cfg(windows)]
pub fn launch_info(pid: i32) -> Option<LaunchInfo> {
    if pid <= 0 {
        return None;
    }
    super::fg_win::launch_info(pid)
}

/// The argv of process `pid` and, of its starting environment, only the `ENV_KEPT` entries; none when unreadable.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn launch_info(_pid: i32) -> Option<LaunchInfo> {
    None
}

/// The file process `pid` runs the program `prog` from, to run it again for something else: what it was started as, or for a
/// script the file its interpreter was given; one given from `cwd` (`./agy`) there. None when that cannot be read, or it is
/// no file of that name.
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub fn program_path(pid: i32, prog: &str, cwd: Option<&std::path::Path>) -> Option<PathBuf> {
    if pid <= 0 {
        return None;
    }
    let (argv, _) = launch_info(pid)?;
    let whole = |p: PathBuf| if p.is_absolute() { Some(p) } else { cwd.map(|d| d.join(p)) };
    exe_path(pid)
        .into_iter()
        .chain(argv.get(1).map(PathBuf::from))
        .filter_map(whole)
        .find(|p| prog_name(&p.to_string_lossy()).eq_ignore_ascii_case(prog))
}

/// The file process `pid` runs the program `prog` from: none here, where that is not read.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn program_path(_pid: i32, _prog: &str, _cwd: Option<&std::path::Path>) -> Option<PathBuf> {
    None
}

/// The whole starting environment of process `pid`, to run its program again as it runs; kept nowhere. None when unreadable
/// (macOS: of its own programs, such as an interpreter).
#[cfg(target_os = "macos")]
pub fn program_env(pid: i32) -> Option<Vec<(std::ffi::OsString, std::ffi::OsString)>> {
    if pid <= 0 {
        return None;
    }
    let buf = procargs2(pid)?;
    let argc = i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?);
    let rest = buf.get(4..)?;
    let rest = &rest[rest.iter().position(|&b| b == 0)?..];
    let rest = &rest[rest.iter().position(|&b| b != 0)?..];
    let mut strings = rest.split(|&b| b == 0).skip(usize::try_from(argc).ok()?);
    let env = entries(strings.by_ref().take_while(|s| !s.is_empty()));
    (!env.is_empty()).then_some(env)
}

/// The whole starting environment of process `pid`, to run its program again as it runs; kept nowhere. None when unreadable.
#[cfg(target_os = "linux")]
pub fn program_env(pid: i32) -> Option<Vec<(std::ffi::OsString, std::ffi::OsString)>> {
    if pid <= 0 {
        return None;
    }
    let raw = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let env = entries(raw.split(|&b| b == 0).filter(|e| !e.is_empty()));
    (!env.is_empty()).then_some(env)
}

/// The whole starting environment of process `pid`, to run its program again as it runs; kept nowhere. None when unreadable.
#[cfg(windows)]
pub fn program_env(pid: i32) -> Option<Vec<(std::ffi::OsString, std::ffi::OsString)>> {
    if pid <= 0 {
        return None;
    }
    super::fg_win::program_env(pid)
}

/// The whole starting environment of process `pid`: none here, where it is not read.
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
pub fn program_env(_pid: i32) -> Option<Vec<(std::ffi::OsString, std::ffi::OsString)>> {
    None
}

/// `KEY=value` entries as names and values.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn entries<'a>(raw: impl Iterator<Item = &'a [u8]>) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    use std::os::unix::ffi::OsStrExt;
    raw.filter_map(|e| {
        let eq = e.iter().position(|&b| b == b'=').filter(|&i| i > 0)?;
        Some((std::ffi::OsStr::from_bytes(&e[..eq]).to_owned(), std::ffi::OsStr::from_bytes(&e[eq + 1..]).to_owned()))
    })
    .collect()
}

/// The path process `pid` was started from (the interpreter of a script).
#[cfg(target_os = "macos")]
fn exe_path(pid: i32) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    let buf = procargs2(pid)?;
    let rest = buf.get(4..)?;
    let path = &rest[..rest.iter().position(|&b| b == 0)?];
    (!path.is_empty()).then(|| PathBuf::from(std::ffi::OsStr::from_bytes(path)))
}

/// The path process `pid` was started from (the interpreter of a script).
#[cfg(target_os = "linux")]
fn exe_path(pid: i32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// The path process `pid` was started from.
#[cfg(windows)]
fn exe_path(pid: i32) -> Option<PathBuf> {
    super::fg_win::exe_path(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn procargs2_record_parses() {
        let mut rec = 2i32.to_ne_bytes().to_vec();
        rec.extend_from_slice(b"/bin/x\0\0\0x\0a b\0HOME=/h\0VIRTUAL_ENV=/v\0TOKEN=s\0\0junk=1\0CONDA_PREFIX=/no\0");
        let (argv, env) = parse_procargs2(&rec, true).unwrap();
        assert_eq!((argv, env), (vec!["x".to_string(), "a b".into()], vec![("VIRTUAL_ENV".to_string(), "/v".to_string())]));
        assert_eq!(parse_procargs2(&rec, false).unwrap().1, vec![]);
        assert_eq!(parse_procargs2(&rec[..3], true), None);
        // Fewer strings than argc says: unreadable.
        let mut short = 3i32.to_ne_bytes().to_vec();
        short.extend_from_slice(b"/bin/x\0x");
        assert_eq!(parse_procargs2(&short, true), None);
    }

    /// Run by `launch_info_reads_argv_and_only_the_kept_env` in a process of its own: a program to read.
    #[test]
    #[ignore]
    fn sleeper() {
        if std::env::var_os("RAPP_FG_SLEEPER").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux", windows))]
    #[test]
    fn launch_info_reads_argv_and_only_the_kept_env() {
        // This test binary, not /bin/sleep: macOS keeps the environment of its own (platform) programs unreadable.
        let exe = std::env::current_exe().unwrap();
        let args = ["--exact", "pty::fg::tests::sleeper", "--ignored", "--nocapture"];
        let mut child = std::process::Command::new(&exe)
            .args(args)
            .env_remove("CONDA_PREFIX")
            .env("RAPP_FG_SLEEPER", "1")
            .env("VIRTUAL_ENV", "/x/venv")
            .env("CONDA_DEFAULT_ENV", "ml")
            .env("RAPP_SECRET_TEST", "hunter2")
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        #[cfg(any(target_os = "linux", windows))]
        let got = {
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                let g = launch_info(child.id() as i32);
                if g.as_ref().is_some_and(|(argv, _)| argv.len() > 1) || std::time::Instant::now() >= deadline {
                    break g;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        #[cfg(not(any(target_os = "linux", windows)))]
        let got = launch_info(child.id() as i32);
        let all = program_env(child.id() as i32).unwrap_or_default();
        let _ = child.kill();
        let _ = child.wait();
        let (argv, mut env) = got.expect("readable");
        env.sort();
        assert_eq!(argv[1..], args);
        assert_eq!(env, [("CONDA_DEFAULT_ENV".to_string(), "ml".to_string()), ("VIRTUAL_ENV".into(), "/x/venv".into())]);
        assert_eq!(launch_info(0), None);
        // The whole of it, for running the program again only.
        assert!(all.iter().any(|(k, v)| k == "RAPP_SECRET_TEST" && v == "hunter2"), "{} entries", all.len());
        assert_eq!(program_env(0), None);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn program_path_is_the_file_it_runs() {
        use std::os::unix::fs::PermissionsExt as _;
        let d = tempfile::tempdir().unwrap();
        let script = d.path().join("agy");
        std::fs::write(&script, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut child = std::process::Command::new(&script).spawn().unwrap();
        let pid = child.id() as i32;
        // The interpreter takes a moment to be the process.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut got = None;
        while got.is_none() && std::time::Instant::now() < end {
            got = program_path(pid, "agy", None);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let other = program_path(pid, "codex", None);
        let _ = child.kill();
        let _ = child.wait();
        // Started as `./agy`: found from the directory it was started in.
        let mut rel = std::process::Command::new("./agy").current_dir(d.path()).spawn().unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
        let mut from_dir = None;
        while from_dir.is_none() && std::time::Instant::now() < end {
            from_dir = program_path(rel.id() as i32, "agy", Some(d.path()));
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = rel.kill();
        let _ = rel.wait();
        assert_eq!(from_dir.map(|p| p.canonicalize().unwrap()), Some(script.canonicalize().unwrap()));
        assert_eq!(got.map(|p| p.canonicalize().unwrap()), Some(script.canonicalize().unwrap()));
        assert_eq!(other, None);
        // A program run from its own file: this test binary.
        let me = std::env::current_exe().unwrap();
        let name = prog_name(&me.to_string_lossy());
        assert_eq!(program_path(std::process::id() as i32, &name, None).map(|p| p.canonicalize().unwrap()), Some(me.canonicalize().unwrap()));
        assert_eq!(program_path(0, "agy", None), None);
    }

    #[test]
    fn prog_name_strips_dash_and_path() {
        assert_eq!(prog_name("-zsh"), "zsh");
        assert_eq!(prog_name("/usr/local/bin/claude"), "claude");
    }

    #[test]
    fn same_prog_by_name_or_another_it_goes_by() {
        assert!(same_prog("claude", "claude"));
        assert!(same_prog("/usr/local/bin/claude", "claude"));
        assert!(same_prog("agy", "/Users/u/.local/bin/agy"));
        assert!(same_prog("antigravity", "agy"));
        assert!(same_prog("Antigravity-CLI", "agy"));
        assert!(!same_prog("antigravity", "claude"));
        assert!(!same_prog("agy", "antigravity"), "only the other way round");
        assert!(!same_prog("strategy", "agy"));
        assert!(!same_prog("codex", "claude"));
        assert!(!same_prog("", ""));
    }

    #[test]
    fn prog_name_strips_exe() {
        assert_eq!(prog_name(r"C:\x\Claude.EXE"), "Claude");
        assert_eq!(prog_name(r"C:\Windows\System32\cmd.exe"), "cmd");
        assert_eq!(prog_name("/x/中文"), "中文");
        assert_eq!(prog_name("/x/中文.exe"), "中文");
        assert_eq!(prog_name("-zsh"), "zsh");
        assert_eq!(prog_name("/usr/local/bin/claude"), "claude");
    }

    // Windows: no reader of another process yet (the fallbacks above answer None).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn probe_self_reads_cwd() {
        let got = probe(std::process::id() as i32).1.unwrap();
        let want = std::env::current_dir().unwrap();
        assert_eq!(got.canonicalize().unwrap(), want.canonicalize().unwrap());
    }

    // Windows: no reader of another process yet (the fallbacks above answer None).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn probe_self_reads_prog() {
        assert!(probe(std::process::id() as i32).0.is_some_and(|n| !n.is_empty()));
    }

    /// Forked, but not yet its program: the child still has the holder's name. Nothing is taken from that look.
    #[test]
    fn the_child_counts_once_it_runs_its_program() {
        let own = ["rapp-term".to_string()];
        let seen = |name: &'static str| move |_: i32| (Some(name.to_string()), Some(PathBuf::from("/h")));
        let mut fg = Fg::default();
        assert!(!fg.update_with(Some(7), 7, &own, seen("rapp-term")));
        assert_eq!(fg, Fg::default());
        assert!(fg.update_with(Some(7), 7, &own, seen("sh")));
        assert_eq!((fg.prog.as_deref(), fg.shell, fg.probed), (Some("sh"), true, true));
        // A program of the same name further on is that program.
        assert!(fg.update_with(Some(9), 7, &own, seen("rapp-term")));
        assert_eq!((fg.prog.as_deref(), fg.shell), (Some("rapp-term"), false));
        // So is the child itself once it has been seen as its program: `exec rapp-term run -- zsh` in the shell.
        assert!(fg.update_with(Some(7), 7, &own, seen("rapp-term")));
        assert_eq!((fg.prog.as_deref(), fg.shell, fg.pgrp), (Some("rapp-term"), true, Some(7)));
    }

    // Windows: no reader of another process yet (the fallbacks above answer None).
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn update_keeps_last_on_failure() {
        let mut fg = Fg::default();
        let me = std::process::id();
        // This process stands in for the child: none of its names are the holder's.
        assert!(fg.update_with(Some(me as i32), me, &[], probe));
        assert!(fg.shell);
        let good = fg.clone();
        assert!(!fg.update_with(Some(i32::MAX), 1, &[], probe) || fg.shell != good.shell);
        assert_eq!((fg.prog.clone(), fg.cwd.clone()), (good.prog, good.cwd));
        assert!(!fg.shell);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn a_process_is_known_until_it_ends() {
        let pid = std::process::id();
        let me = proc_of(pid).unwrap();
        assert_eq!((me.uid, me.ppid), unsafe { (libc::geteuid(), libc::getppid() as u32) });
        assert_eq!(proc_of(pid), Some(me));
        let mut child = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let of_child = proc_of(child.id());
        child.kill().unwrap();
        // Not waited for, so it stays as a zombie: no more a process than one that is gone.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while proc_of(child.id()).is_some() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let (zombie, there) = (proc_of(child.id()), unsafe { libc::kill(child.id() as i32, 0) } == 0);
        child.wait().unwrap();
        assert_eq!(of_child.map(|p| (p.uid, p.ppid)), Some((me.uid, pid)));
        assert_eq!((zombie, there), (None, true));
        assert_eq!(proc_of(child.id()), None);
        assert_eq!((proc_of(0), proc_of(u32::MAX)), (None, None));
    }

    #[cfg(unix)]
    #[test]
    fn a_name_like_the_rest_of_the_line_does_not_mislead() {
        let stat = |state: &str| format!("42 (a) S 1 (b)) {state} 7 42 40 34816 42 4194560 1 2 3 4 5 6 7 8 20 0 1 0 987654 99 98\n");
        let status = "Name:\ta) S 1 (b)\nUmask:\t0022\nPPid:\t7\nUid:\t501\t502\t503\t504\nGid:\t20\t20\t20\t20\n";
        let want = crate::pty::pr::Proc { uid: 502, ppid: 7, start: 987654 };
        assert_eq!(parse_proc(&stat("S"), status), Some(want));
        for gone in ["Z", "X"] {
            assert_eq!(parse_proc(&stat(gone), status), None, "{gone}");
        }
        assert_eq!(parse_proc("", status), None);
        assert_eq!(parse_proc("42 (a) S 7", status), None);
        assert_eq!(parse_proc(&stat("S"), "Name:\ta\n"), None);
    }

    #[cfg(unix)]
    #[test]
    fn status_roundtrips_without_new_fields() {
        let old = r#"{"v":1,"name":"a","command":"sh","cols":80,"rows":24,"activity":1,"viewers":0,"pid":2}"#;
        let st: crate::pty::local::Status = serde_json::from_str(old).unwrap();
        assert_eq!((st.fg, st.cwd, st.shell, st.tty), (None, None, None, None));
    }

    #[cfg(windows)]
    #[test]
    fn windows_hook_cwd_not_clobbered_by_shell_peb_probe() {
        let mut fg = Fg {
            cwd: Some(PathBuf::from(r"C:\work")),
            hook_cwd: Some(PathBuf::from(r"C:\work")),
            ..Default::default()
        };
        let own: Vec<String> = vec!["rapp-term".into()];
        // PowerShell's PEB cwd stays at C:\Users\me after `cd C:\work`; probing the shell keeps hook_cwd.
        fg.update_with(Some(100), 100, &own, |_| (Some("powershell".into()), Some(PathBuf::from(r"C:\Users\me"))));
        assert_eq!(fg.cwd.as_deref(), Some(std::path::Path::new(r"C:\work")));
        assert!(fg.shell);
        // A child program in front uses its own PEB cwd.
        fg.update_with(Some(200), 100, &own, |_| (Some("python".into()), Some(PathBuf::from(r"C:\child"))));
        assert_eq!(fg.cwd.as_deref(), Some(std::path::Path::new(r"C:\child")));
        assert!(!fg.shell);
        // Returning to the shell restores hook_cwd instead of the stale PEB cwd.
        fg.update_with(Some(100), 100, &own, |_| (Some("powershell".into()), Some(PathBuf::from(r"C:\Users\me"))));
        assert_eq!(fg.cwd.as_deref(), Some(std::path::Path::new(r"C:\work")));
        assert!(fg.shell);
    }
}
