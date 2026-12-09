//! Windows terminal host selection, command-line quoting, and detached spawning (outside the service job).
//! The pure helpers compile on every OS so unit tests run on macOS and Linux too.

use std::path::{Path, PathBuf};

/// The terminal window host on Windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Host {
    /// Windows Terminal (`%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe`).
    WindowsTerminal(PathBuf),
    /// Classic console window (`CREATE_NEW_CONSOLE`).
    Console,
}

/// Picks Windows Terminal when `%LOCALAPPDATA%\Microsoft\WindowsApps\wt.exe` exists, else a console window.
pub fn host(local_app_data: Option<&Path>, exists: &dyn Fn(&Path) -> bool) -> Host {
    if let Some(dir) = local_app_data {
        let wt = dir.join("Microsoft").join("WindowsApps").join("wt.exe");
        if exists(&wt) {
            return Host::WindowsTerminal(wt);
        }
    }
    Host::Console
}

/// Picks the host for this Windows machine right now.
#[cfg(windows)]
pub fn host_here() -> Host {
    let dir = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    host(dir.as_deref(), &|p| p.is_file())
}

/// Quotes one argument according to Windows `CommandLineToArgvW` / MSVCRT rules
/// (backslashes immediately before a double quote or closing quote are doubled).
pub fn quote_arg(s: &str) -> String {
    if s.is_empty() {
        return "\"\"".to_string();
    }
    let needs_quotes = s.chars().any(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '"'));
    if !needs_quotes {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for c in s.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..backslashes * 2 + 1 {
                    out.push('\\');
                }
                out.push('"');
                backslashes = 0;
            }
            _ => {
                for _ in 0..backslashes {
                    out.push('\\');
                }
                backslashes = 0;
                out.push(c);
            }
        }
    }
    for _ in 0..backslashes * 2 {
        out.push('\\');
    }
    out.push('"');
    out
}

/// Joins an executable and its arguments into one Windows `CreateProcessW` command line.
pub fn join_command_line(program: &str, args: &[String]) -> String {
    let mut parts = Vec::with_capacity(1 + args.len());
    parts.push(quote_arg(program));
    for a in args {
        parts.push(quote_arg(a));
    }
    parts.join(" ")
}

/// The full command line for `CreateProcessW` to open `rapp_term` with `run_args` in `host`.
pub fn command_line(host: &Host, rapp_term: &Path, run_args: &[String], title: &str) -> String {
    let rt = rapp_term.to_string_lossy();
    match host {
        Host::WindowsTerminal(wt) => {
            let mut argv: Vec<String> = vec![
                wt.to_string_lossy().into_owned(),
                "-w".into(),
                "0".into(),
                "new-tab".into(),
                "--title".into(),
                title.into(),
                "--".into(),
                rt.into_owned(),
            ];
            argv.extend(run_args.iter().cloned());
            argv.iter().map(|a| quote_arg(a)).collect::<Vec<_>>().join(" ")
        }
        Host::Console => join_command_line(&rt, run_args),
    }
}

/// Spawns `command_line` detached from the caller's job object (`CREATE_BREAKAWAY_FROM_JOB`).
/// If the caller sits inside an outer job that forbids breakaway (`ERROR_ACCESS_DENIED`), retries once without
/// `CREATE_BREAKAWAY_FROM_JOB` (T5 finding). When `background` is true, requests a minimized, non-activating window
/// (`SW_SHOWMINNOACTIVE`) so the foreground app keeps focus. Returns the new process's PID.
#[cfg(windows)]
pub fn spawn_detached(command_line: &str, cwd: Option<&Path>, new_console: bool, background: bool) -> std::io::Result<u32> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ACCESS_DENIED, FALSE};
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE, PROCESS_INFORMATION,
        STARTF_USESHOWWINDOW, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;

    fn to_wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(std::iter::once(0)).collect()
    }

    let base_flags = if new_console { CREATE_NEW_CONSOLE } else { 0 };
    let cwd_w = cwd.map(|p| to_wide(p.as_os_str()));
    let cwd_ptr = cwd_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr());

    let try_spawn = |flags: u32| -> std::io::Result<u32> {
        let mut cmd_w = to_wide(OsStr::new(command_line));
        let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        if background {
            si.dwFlags |= STARTF_USESHOWWINDOW;
            si.wShowWindow = SW_SHOWMINNOACTIVE as u16;
        }
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            CreateProcessW(
                std::ptr::null(),
                cmd_w.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                FALSE,
                flags,
                std::ptr::null(),
                cwd_ptr,
                &si,
                &mut pi,
            )
        };
        if ok == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let pid = pi.dwProcessId;
        unsafe {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        Ok(pid)
    };

    match try_spawn(base_flags | CREATE_BREAKAWAY_FROM_JOB) {
        Ok(pid) => Ok(pid),
        Err(e) if e.raw_os_error().map(|c| c as u32) == Some(ERROR_ACCESS_DENIED) => try_spawn(base_flags),
        Err(e) => Err(e),
    }
}

/// Returns `true` when the current process already holds an elevated Administrator token.
#[cfg(windows)]
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut tok: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) } == 0 || tok.is_null() {
        return false;
    }
    let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TokenElevation,
            (&mut elev as *mut TOKEN_ELEVATION).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
    };
    unsafe {
        CloseHandle(tok);
    }
    ok != 0 && elev.TokenIsElevated != 0
}

/// Asks the `rapp` Windows system service (`\\.\pipe\rapp-svc`) to spawn a detached elevated
/// `rapp-term.exe run ...` in the owner's desktop session (no UAC prompt).
/// Returns `true` when `rapp-svc` accepted and started the elevated terminal; `false` when the
/// system service is unavailable (e.g. per-user install or tests) so callers fall back cleanly.
#[cfg(windows)]
pub fn spawn_elevated_via_svc(run_args: &[String], cwd: Option<&Path>, background: bool) -> bool {
    use rapp_svc_windows::client;
    use rapp_svc_windows::proto::Request;
    use std::time::Duration;

    const SYSTEM_PIPE: &str = r"\\.\pipe\rapp-svc";
    let req = Request::SpawnTerm {
        args: run_args.to_vec(),
        cwd: cwd.map(|p| p.to_string_lossy().into_owned()),
        background,
    };
    matches!(client::request(SYSTEM_PIPE, &req, Duration::from_secs(3)), Ok(resp) if resp.ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quote_arg_table() {
        assert_eq!(quote_arg(""), "\"\"");
        assert_eq!(quote_arg("abc"), "abc");
        assert_eq!(quote_arg("a b"), "\"a b\"");
        assert_eq!(quote_arg(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(quote_arg(r"C:\dir with space\"), r#""C:\dir with space\\""#);
        assert_eq!(quote_arg("中文"), "中文");
        assert_eq!(quote_arg("中文 终端"), "\"中文 终端\"");
    }

    #[test]
    fn wt_command_line() {
        let wt = PathBuf::from(r"C:\Users\u\AppData\Local\Microsoft\WindowsApps\wt.exe");
        let rt = Path::new(r"C:\Program Files\rApp\rapp-term.exe");
        let args = vec![
            "run".into(),
            "--dir".into(),
            r"C:\Users\u\AppData\Local\rApp\term".into(),
            "--ticket".into(),
            "abc".into(),
            "--".into(),
            r"C:\Windows\System32\cmd.exe".into(),
        ];
        let got = command_line(&Host::WindowsTerminal(wt), rt, &args, "my shell");
        assert_eq!(
            got,
            r#"C:\Users\u\AppData\Local\Microsoft\WindowsApps\wt.exe -w 0 new-tab --title "my shell" -- "C:\Program Files\rApp\rapp-term.exe" run --dir C:\Users\u\AppData\Local\rApp\term --ticket abc -- C:\Windows\System32\cmd.exe"#
        );
        let con = command_line(&Host::Console, rt, &args, "my shell");
        assert_eq!(
            con,
            r#""C:\Program Files\rApp\rapp-term.exe" run --dir C:\Users\u\AppData\Local\rApp\term --ticket abc -- C:\Windows\System32\cmd.exe"#
        );
    }

    #[test]
    fn host_picks_console_without_wt() {
        let base = Path::new("/local");
        assert_eq!(host(None, &|_| true), Host::Console);
        assert_eq!(host(Some(base), &|_| false), Host::Console);
        let want = base.join("Microsoft").join("WindowsApps").join("wt.exe");
        assert_eq!(host(Some(base), &|p| p == want), Host::WindowsTerminal(want));
    }
}
