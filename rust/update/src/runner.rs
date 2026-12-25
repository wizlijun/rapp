//! Every external program the update goes through, behind one trait so tests can fake them.

use std::io;
use std::path::Path;
use std::process::Stdio;

pub const CURL: &str = "/usr/bin/curl";
pub const DITTO: &str = "/usr/bin/ditto";
pub const CODESIGN: &str = "/usr/bin/codesign";
pub const PLUTIL: &str = "/usr/bin/plutil";
pub const TCCUTIL: &str = "/usr/bin/tccutil";
pub const OPEN: &str = "/usr/bin/open";
pub const PS: &str = "/bin/ps";
pub const DF: &str = "/bin/df";
/// `scutil --proxy`: the system's proxy setting on macOS.
pub const SCUTIL: &str = "/usr/sbin/scutil";
/// `ioreg -c IOHIDSystem -d 4 -k HIDIdleTime`: how long since the last keyboard or mouse input.
pub const IOREG: &str = "/usr/sbin/ioreg";
pub const LSREGISTER: &str =
    "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

#[cfg(windows)]
fn system32_tool(name: &str) -> String {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY: queries `%SystemRoot%\System32` into `buf`.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n > 0 && n < buf.len() {
        let mut dir = String::from_utf16_lossy(&buf[..n]);
        if !dir.ends_with('\\') {
            dir.push('\\');
        }
        dir.push_str(name);
        dir
    } else {
        format!(r"C:\Windows\System32\{name}")
    }
}

/// Full path to `curl`: `/usr/bin/curl` on Unix, `<System32>\curl.exe` on Windows.
pub fn curl() -> String {
    #[cfg(windows)]
    {
        system32_tool("curl.exe")
    }
    #[cfg(not(windows))]
    {
        CURL.to_string()
    }
}

/// Full path to `reg.exe` (Windows): `<System32>\reg.exe`.
#[cfg(windows)]
pub fn reg() -> String {
    system32_tool("reg.exe")
}

/// Full path to `tar`: `<System32>\tar.exe` on Windows, `/usr/bin/tar` elsewhere.
pub fn tar() -> String {
    #[cfg(windows)]
    {
        system32_tool("tar.exe")
    }
    #[cfg(not(windows))]
    {
        "/usr/bin/tar".to_string()
    }
}

#[cfg(windows)]
pub(crate) fn win_free_bytes(dir: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut avail: u64 = 0;
    // SAFETY: `wide` is NUL-terminated UTF-16 and `avail` is a valid out pointer.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        Some(avail)
    } else {
        None
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

impl Out {
    pub fn ok(stdout: impl Into<String>) -> Self {
        Out { code: 0, stdout: stdout.into(), stderr: String::new() }
    }

    pub fn fail(code: i32, stderr: impl Into<String>) -> Self {
        Out { code, stdout: String::new(), stderr: stderr.into() }
    }
}

pub trait Runner: Send + Sync {
    fn run(&self, prog: &str, args: &[String]) -> io::Result<Out>;

    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    /// Available bytes on `dir`'s volume. Defaults to parsing `df -k` through `self.run`
    /// so scripted `FakeRunner` tests work uniformly across all platforms; `SystemRunner`
    /// overrides this on Windows to call `GetDiskFreeSpaceExW` directly.
    fn free_bytes(&self, dir: &Path) -> Option<u64> {
        let o = self
            .run(DF, &["-k".to_string(), dir.display().to_string()])
            .ok()
            .filter(|o| o.code == 0)?;
        let line = o.stdout.lines().rev().find(|l| !l.trim().is_empty())?;
        line.split_whitespace().nth(3)?.parse::<u64>().ok()?.checked_mul(1024)
    }
}

/// Runs the real programs, stdin closed. A signal-killed child reports code -1.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&self, prog: &str, args: &[String]) -> io::Result<Out> {
        let o = rapp_net::proc::command(prog).args(args).stdin(Stdio::null()).output()?;
        Ok(Out {
            code: o.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&o.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&o.stderr).into_owned(),
        })
    }

    #[cfg(windows)]
    fn free_bytes(&self, dir: &Path) -> Option<u64> {
        win_free_bytes(dir)
    }
}
