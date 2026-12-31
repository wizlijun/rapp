//! The Claude desktop app's main process and when it started (install/check spec §9.4, §7.3): the Claude app reads its
//! configuration only when it starts. What this program may not look at (a sandbox) is said as not known, never as not running.

use std::time::SystemTime;

/// What is known of the Claude app. Only Unknown is made where there is no Claude app (Linux).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub enum Claude {
    /// Running; the earliest start of its main processes.
    Running(SystemTime),
    NotRunning,
    Unknown,
}

/// The main process's program on macOS.
#[cfg(any(target_os = "macos", test))]
pub fn is_claude_path(p: &str) -> bool {
    p.ends_with("/Claude.app/Contents/MacOS/Claude")
}

/// The main process's image on Windows.
#[cfg(any(windows, test))]
pub fn is_claude_image(name: &str) -> bool {
    name.eq_ignore_ascii_case("Claude.exe")
}

/// The earliest of `starts`; `blind`: some process could not be looked at.
#[cfg(any(target_os = "macos", windows, test))]
pub fn judge(starts: &[SystemTime], blind: bool) -> Claude {
    match starts.iter().min() {
        Some(t) => Claude::Running(*t),
        None if blind => Claude::Unknown,
        None => Claude::NotRunning,
    }
}

#[cfg(target_os = "macos")]
pub fn claude() -> Claude {
    use std::time::{Duration, UNIX_EPOCH};
    let mut pids = vec![0 as libc::pid_t; 8192];
    // SAFETY: the buffer is as long as said.
    let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * std::mem::size_of::<libc::pid_t>()) as libc::c_int) };
    if n <= 0 {
        return Claude::Unknown;
    }
    pids.truncate((n as usize).min(pids.len()));
    let (mut starts, mut blind) = (Vec::new(), false);
    for pid in pids.into_iter().filter(|p| *p > 0) {
        let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: the buffer is as long as said.
        let len = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
        if len <= 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM) {
                blind = true;
            }
            continue;
        }
        let path = String::from_utf8_lossy(&buf[..len as usize]);
        if !is_claude_path(&path) {
            continue;
        }
        // SAFETY: proc_bsdinfo is plain data; the size is its own.
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size) };
        if got == size {
            starts.push(UNIX_EPOCH + Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec));
        } else {
            blind = true;
        }
    }
    judge(&starts, blind)
}

#[cfg(windows)]
pub fn claude() -> Claude {
    use std::time::{Duration, UNIX_EPOCH};
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    // SAFETY: plain Win32 calls; every handle opened is closed.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return Claude::Unknown;
        }
        let (mut starts, mut blind) = (Vec::new(), false);
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            if is_claude_image(&String::from_utf16_lossy(&e.szExeFile[..len])) {
                let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, e.th32ProcessID);
                if h.is_null() {
                    blind = true;
                } else {
                    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
                    let (mut c, mut x, mut k, mut u) = (zero, zero, zero, zero);
                    if GetProcessTimes(h, &mut c, &mut x, &mut k, &mut u) != 0 {
                        // 100 ns since 1601.
                        let t = ((c.dwHighDateTime as u64) << 32) | c.dwLowDateTime as u64;
                        let unix = t.saturating_sub(116_444_736_000_000_000) / 10;
                        starts.push(UNIX_EPOCH + Duration::from_micros(unix));
                    } else {
                        blind = true;
                    }
                    CloseHandle(h);
                }
            }
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
        judge(&starts, blind)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn claude() -> Claude {
    Claude::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn the_main_process_only() {
        assert!(is_claude_path("/Applications/Claude.app/Contents/MacOS/Claude"));
        assert!(is_claude_path("/Users/a/Applications/Claude.app/Contents/MacOS/Claude"));
        for not in ["/Applications/Claude.app/Contents/Frameworks/Claude Helper.app/Contents/MacOS/Claude Helper", "/usr/local/bin/claude", "/Applications/Claude.app/Contents/MacOS/Claude2"] {
            assert!(!is_claude_path(not), "{not}");
        }
        assert!(is_claude_image("claude.exe") && is_claude_image("Claude.exe") && !is_claude_image("claude-code.exe"));
    }

    #[test]
    fn the_earliest_and_blind_is_not_known() {
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(100);
        assert_eq!(judge(&[t + Duration::from_secs(5), t], false), Claude::Running(t));
        assert_eq!(judge(&[t], true), Claude::Running(t));
        assert_eq!(judge(&[], true), Claude::Unknown);
        assert_eq!(judge(&[], false), Claude::NotRunning);
        // Whatever it finds here, it does not panic.
        let _ = claude();
    }
}
