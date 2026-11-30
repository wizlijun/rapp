//! Local named-pipe client for `rapp-svc`: connects, verifies server identity, sends one
//! `Request` line, reads one `Response` line.

use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND,
    ERROR_PIPE_BUSY, ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetSecurityInfo, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING,
    SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows_sys::Win32::System::Pipes::{GetNamedPipeServerProcessId, WaitNamedPipeW};
use windows_sys::Win32::System::Services::{
    CloseServiceHandle, OpenSCManagerW, OpenServiceW, QueryServiceConfigW, QueryServiceStatusEx,
    QUERY_SERVICE_CONFIGW, SC_HANDLE, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO,
    SERVICE_QUERY_CONFIG, SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START_PENDING,
    SERVICE_STATUS_PROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::proto::{Request, Response};

const SYSTEM_SID: &str = "S-1-5-18";
const ADMINS_SID: &str = "S-1-5-32-544";
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Debug)]
pub enum ClientError {
    NotListening,
    NotTrusted,
    Io(io::Error),
    Protocol(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClientError::NotListening => write!(f, "rapp-svc is not listening"),
            ClientError::NotTrusted => write!(f, "pipe server identity is not trusted"),
            ClientError::Io(e) => write!(f, "{e}"),
            ClientError::Protocol(s) => write!(f, "protocol error: {s}"),
        }
    }
}

impl std::error::Error for ClientError {}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: handle is owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in pipe name"));
    }
    w.push(0);
    Ok(w)
}

unsafe fn sid_to_string(sid: PSID) -> io::Result<String> {
    let mut ptr: *mut u16 = std::ptr::null_mut();
    if ConvertSidToStringSidW(sid, &mut ptr) == 0 || ptr.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut n = 0usize;
    while *ptr.add(n) != 0 {
        n += 1;
    }
    let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n));
    LocalFree(ptr as HLOCAL);
    Ok(s)
}

fn process_user_sid(pid: u32) -> io::Result<String> {
    // SAFETY: `OpenProcess` with query-limited info + `OpenProcessToken` + `GetTokenInformation`.
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _proc_guard = OwnedHandle(proc);
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(proc, TOKEN_QUERY, &mut tok) == 0 || tok.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _tok_guard = OwnedHandle(tok);
        let mut len = 0u32;
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut len) == 0 {
            return Err(io::Error::last_os_error());
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        sid_to_string(tu.User.Sid)
    }
}

struct OwnedSc(SC_HANDLE);

impl Drop for OwnedSc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CloseServiceHandle(self.0);
            }
        }
    }
}

fn pipe_owner_sid(handle: HANDLE) -> io::Result<String> {
    let mut owner: PSID = std::ptr::null_mut();
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: queries owner SID on our open named-pipe handle; `sd` is freed with `LocalFree`.
    let rc = unsafe {
        GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if rc != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(rc as i32));
    }
    let res = if owner.is_null() {
        Err(io::Error::new(io::ErrorKind::InvalidData, "pipe has no owner SID"))
    } else {
        unsafe { sid_to_string(owner) }
    };
    if !sd.is_null() {
        unsafe {
            LocalFree(sd as HLOCAL);
        }
    }
    res
}

fn wide_ptr_to_string(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe {
        let mut n = 0usize;
        while *ptr.add(n) != 0 {
            n += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n))
    }
}

/// Returns `true` when Windows SCM confirms `pid` is the live `LocalSystem` process of the
/// registered `rapp` service running `rapp-svc.exe`. Works for ordinary (non-elevated) users,
/// unlike `OpenProcessToken` on a `LocalSystem` process which fails with `ERROR_ACCESS_DENIED`.
fn scm_confirms_rapp_service_pid(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
    if scm.is_null() {
        return false;
    }
    let _scm = OwnedSc(scm);
    let Ok(name_w) = wide(OsStr::new(crate::service::SERVICE_NAME)) else {
        return false;
    };
    let svc = unsafe {
        OpenServiceW(
            scm,
            name_w.as_ptr(),
            SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG,
        )
    };
    if svc.is_null() {
        return false;
    }
    let _svc = OwnedSc(svc);

    let mut ssp: SERVICE_STATUS_PROCESS = unsafe { std::mem::zeroed() };
    let mut bytes = 0u32;
    let ok = unsafe {
        QueryServiceStatusEx(
            svc,
            SC_STATUS_PROCESS_INFO,
            (&mut ssp as *mut SERVICE_STATUS_PROCESS).cast(),
            std::mem::size_of::<SERVICE_STATUS_PROCESS>() as u32,
            &mut bytes,
        )
    };
    if ok == 0
        || ssp.dwProcessId != pid
        || (ssp.dwCurrentState != SERVICE_RUNNING && ssp.dwCurrentState != SERVICE_START_PENDING)
    {
        return false;
    }

    let mut needed = 0u32;
    unsafe {
        QueryServiceConfigW(svc, std::ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return false;
    }
    let mut buf = vec![0u8; needed as usize];
    let ok = unsafe {
        QueryServiceConfigW(
            svc,
            buf.as_mut_ptr() as *mut QUERY_SERVICE_CONFIGW,
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return false;
    }
    let cfg = unsafe { &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
    let start_name = wide_ptr_to_string(cfg.lpServiceStartName);
    let is_local_system = start_name.eq_ignore_ascii_case("LocalSystem")
        || start_name.eq_ignore_ascii_case(r"NT AUTHORITY\LocalSystem");
    if !is_local_system {
        return false;
    }
    let bin = wide_ptr_to_string(cfg.lpBinaryPathName);
    let exe_part = bin
        .trim()
        .strip_prefix('"')
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| bin.split_whitespace().next().unwrap_or(""));
    std::path::Path::new(exe_part)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.eq_ignore_ascii_case("rapp-svc.exe"))
}

fn verify_server(handle: HANDLE, pipe: &str) -> Result<(), ClientError> {
    let mut pid = 0u32;
    // SAFETY: `handle` is an open client pipe handle and `pid` is a valid out pointer.
    let ok = unsafe { GetNamedPipeServerProcessId(handle, &mut pid) };
    if ok == 0 || pid == 0 {
        return Err(ClientError::NotTrusted);
    }
    let pipe_owner = pipe_owner_sid(handle).map_err(|_| ClientError::NotTrusted)?;

    if pipe == r"\\.\pipe\rapp-svc" {
        // An unprivileged user can never own a kernel pipe as SYSTEM (`S-1-5-18`) or
        // BUILTIN\Administrators (`S-1-5-32-544`, LocalSystem's default object owner).
        if pipe_owner != SYSTEM_SID && pipe_owner != ADMINS_SID {
            return Err(ClientError::NotTrusted);
        }
        // Path 1: Windows SCM directly confirms `pid` is the LocalSystem `rapp` service.
        if scm_confirms_rapp_service_pid(pid) {
            return Ok(());
        }
        // Path 2: Caller has token-query access to the server process (SYSTEM / privileged caller).
        if let Ok(server_sid) = process_user_sid(pid) {
            if server_sid != SYSTEM_SID {
                return Err(ClientError::NotTrusted);
            }
            let img = crate::peer::process_image(pid).map_err(|_| ClientError::NotTrusted)?;
            let is_svc = img
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case("rapp-svc.exe"));
            return if is_svc { Ok(()) } else { Err(ClientError::NotTrusted) };
        }
        // Path 3: Pipe object owner is explicitly `S-1-5-18` (set via `O:SY` by `rapp-svc` running
        // as LocalSystem, covering alternate test service names like `rapp-test`).
        if pipe_owner == SYSTEM_SID {
            if let Ok(img) = crate::peer::process_image(pid) {
                let is_svc = img
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("rapp-svc.exe"));
                if !is_svc {
                    return Err(ClientError::NotTrusted);
                }
            }
            return Ok(());
        }
        return Err(ClientError::NotTrusted);
    }

    let my_sid = rapp_net::win::current_user_sid().map_err(ClientError::Io)?;
    if let Ok(server_sid) = process_user_sid(pid) {
        if server_sid == my_sid || server_sid == SYSTEM_SID {
            Ok(())
        } else {
            Err(ClientError::NotTrusted)
        }
    } else if pipe_owner == SYSTEM_SID || pipe_owner == my_sid {
        Ok(())
    } else {
        Err(ClientError::NotTrusted)
    }
}

fn open_pipe(pipe: &str, timeout: Duration) -> Result<OwnedHandle, ClientError> {
    let w = wide(OsStr::new(pipe)).map_err(ClientError::Io)?;
    let deadline = Instant::now() + timeout;
    loop {
        // SAFETY: `w` is NUL-terminated UTF-16.
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                std::ptr::null_mut(),
            )
        };
        if h != INVALID_HANDLE_VALUE && !h.is_null() {
            return Ok(OwnedHandle(h));
        }
        let err = unsafe { GetLastError() };
        if err == ERROR_FILE_NOT_FOUND {
            return Err(ClientError::NotListening);
        }
        if err == ERROR_PIPE_BUSY {
            let now = Instant::now();
            if now >= deadline {
                return Err(ClientError::Io(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for pipe",
                )));
            }
            let wait_ms = (deadline - now).as_millis().clamp(1, 200) as u32;
            // SAFETY: `w` is NUL-terminated UTF-16.
            unsafe {
                WaitNamedPipeW(w.as_ptr(), wait_ms);
            }
            continue;
        }
        return Err(ClientError::Io(io::Error::from_raw_os_error(err as i32)));
    }
}

/// Connects to `pipe`, checks server identity, sends `req`, and returns the parsed `Response`.
pub fn request(pipe: &str, req: &Request, timeout: Duration) -> Result<Response, ClientError> {
    let handle = open_pipe(pipe, timeout)?;
    verify_server(handle.0, pipe)?;

    let mut line = serde_json::to_vec(req).map_err(|e| ClientError::Protocol(e.to_string()))?;
    line.push(b'\n');
    let mut written = 0usize;
    while written < line.len() {
        let mut n = 0u32;
        let rem = &line[written..];
        // SAFETY: `rem` is valid for `rem.len()` bytes; `handle.0` is open.
        let ok = unsafe {
            WriteFile(handle.0, rem.as_ptr(), rem.len() as u32, &mut n, std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(ClientError::Io(io::Error::last_os_error()));
        }
        written += n as usize;
    }
    // SAFETY: flush the written request before reading the response.
    unsafe {
        FlushFileBuffers(handle.0);
    }

    let mut buf = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    loop {
        let mut n = 0u32;
        // SAFETY: `byte` is 1 byte long; `handle.0` is open.
        let ok = unsafe { ReadFile(handle.0, byte.as_mut_ptr(), 1, &mut n, std::ptr::null_mut()) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_BROKEN_PIPE {
                break;
            }
            return Err(ClientError::Io(io::Error::from_raw_os_error(err as i32)));
        }
        if n == 0 || byte[0] == b'\n' {
            break;
        }
        if buf.len() >= MAX_RESPONSE_BYTES {
            return Err(ClientError::Protocol("response too large".into()));
        }
        buf.push(byte[0]);
    }
    serde_json::from_slice(&buf).map_err(|e| ClientError::Protocol(e.to_string()))
}

/// Sends a wake-up connect+close so a server blocked in `ConnectNamedPipe` can observe shutdown.
pub(crate) fn wake_pipe(pipe: &str) {
    let _ = open_pipe(pipe, Duration::from_millis(200));
}

/// Returns the PID of the process currently listening on `pipe`, if trusted and reachable.
pub fn server_pid(pipe: &str) -> Option<u32> {
    let handle = open_pipe(pipe, Duration::from_millis(500)).ok()?;
    verify_server(handle.0, pipe).ok()?;
    let mut pid = 0u32;
    // SAFETY: `handle.0` is an open client pipe handle and `pid` is a valid out pointer.
    if unsafe { GetNamedPipeServerProcessId(handle.0, &mut pid) } != 0 && pid != 0 {
        Some(pid)
    } else {
        None
    }
}
