//! Named-pipe peer identity: SID, login session, PID, executable path, SYSTEM/interactive flags.
//!
//! Identity always comes from the OS pipe handle (`GetNamedPipeClientProcessId`,
//! `GetNamedPipeClientSessionId`, `ImpersonateNamedPipeClient` + `OpenThreadToken` + `RevertToSelf`),
//! never from fields inside a JSON request.

use std::io;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE, HLOCAL};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    GetTokenInformation, RevertToSelf, TokenGroups, TokenUser, PSID, TOKEN_GROUPS, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::System::Pipes::{
    GetNamedPipeClientProcessId, GetNamedPipeClientSessionId, ImpersonateNamedPipeClient,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentThread, OpenProcess, OpenProcessToken, OpenThreadToken, QueryFullProcessImageNameW,
    PROCESS_QUERY_LIMITED_INFORMATION,
};

pub const SYSTEM_SID: &str = "S-1-5-18";
pub const ADMINS_SID: &str = "S-1-5-32-544";
const INTERACTIVE_SID: &str = "S-1-5-4";
const SE_GROUP_ENABLED: u32 = 0x0000_0004;

/// Verified identity of the client connected to a named pipe instance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    pub sid: String,
    pub session: u32,
    pub pid: u32,
    pub image: PathBuf,
    pub is_system: bool,
    pub is_admin: bool,
    pub interactive: bool,
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: handle is owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct RevertGuard;
impl Drop for RevertGuard {
    fn drop(&mut self) {
        // SAFETY: paired with a successful `ImpersonateNamedPipeClient`.
        unsafe {
            let _ = RevertToSelf();
        }
    }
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

fn token_user_sid(tok: HANDLE) -> io::Result<String> {
    let mut len = 0u32;
    // SAFETY: queries required buffer size for `TokenUser`.
    unsafe {
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
    }
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` is 8-byte aligned and holds at least `len` bytes.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TokenUser,
            buf.as_mut_ptr().cast(),
            (buf.len() * 8) as u32,
            &mut len,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `TokenUser` starts with `TOKEN_USER`.
    unsafe {
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        sid_to_string(tu.User.Sid)
    }
}

fn token_has_enabled_group(tok: HANDLE, target_sid: &str) -> bool {
    let mut len = 0u32;
    // SAFETY: queries required buffer size for `TokenGroups`.
    unsafe {
        GetTokenInformation(tok, TokenGroups, std::ptr::null_mut(), 0, &mut len);
    }
    if len == 0 {
        return false;
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` is 8-byte aligned and holds at least `len` bytes.
    let ok = unsafe {
        GetTokenInformation(
            tok,
            TokenGroups,
            buf.as_mut_ptr().cast(),
            (buf.len() * 8) as u32,
            &mut len,
        )
    };
    if ok == 0 {
        return false;
    }
    // SAFETY: `TokenGroups` starts with `TOKEN_GROUPS` followed by `GroupCount` entries.
    unsafe {
        let tg = &*(buf.as_ptr() as *const TOKEN_GROUPS);
        let count = tg.GroupCount as usize;
        let groups = std::slice::from_raw_parts(tg.Groups.as_ptr(), count);
        for g in groups {
            if (g.Attributes & SE_GROUP_ENABLED) == 0 {
                continue;
            }
            if let Ok(s) = sid_to_string(g.Sid) {
                if s.eq_ignore_ascii_case(target_sid) {
                    return true;
                }
            }
        }
    }
    false
}

/// Full executable path of `pid` (`PROCESS_QUERY_LIMITED_INFORMATION`).
pub fn process_image(pid: u32) -> io::Result<PathBuf> {
    // SAFETY: opens `pid` with query-limited rights and queries its Win32 image path.
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _guard = OwnedHandle(proc);
        let mut buf = vec![0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(proc, 0, buf.as_mut_ptr(), &mut len) == 0 || len == 0 {
            return Err(io::Error::last_os_error());
        }
        let s = String::from_utf16_lossy(&buf[..len as usize]);
        Ok(PathBuf::from(s))
    }
}

/// User SID of a process by PID (`PROCESS_QUERY_LIMITED_INFORMATION`).
pub fn process_sid(pid: u32) -> io::Result<String> {
    // SAFETY: opens `pid` and its token for `TOKEN_QUERY`.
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
        token_user_sid(tok)
    }
}

/// Reads the connected named-pipe client's user SID via identification-level impersonation.
/// Works even when the pipe server is an ordinary user and the client runs as `LocalSystem`
/// (where `OpenProcess` / `OpenProcessToken` on the client PID would fail with `ERROR_ACCESS_DENIED`).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn pipe_client_sid(pipe: HANDLE) -> io::Result<String> {
    unsafe {
        if ImpersonateNamedPipeClient(pipe) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _revert = RevertGuard;
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut tok) == 0 || tok.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _tok_guard = OwnedHandle(tok);
        token_user_sid(tok)
    }
}

/// Extracts the verified peer identity from a connected named-pipe server handle.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn peer_of(pipe: HANDLE) -> io::Result<Peer> {
    let mut pid = 0u32;
    let mut session = 0u32;
    // SAFETY: `pipe` is a connected server named pipe handle.
    unsafe {
        if GetNamedPipeClientProcessId(pipe, &mut pid) == 0 {
            return Err(io::Error::last_os_error());
        }
        if GetNamedPipeClientSessionId(pipe, &mut session) == 0 {
            return Err(io::Error::last_os_error());
        }
    }

    // Impersonate at identification level solely to read the client's token, then revert at once.
    let (sid, has_interactive_group, is_admin) = unsafe {
        if ImpersonateNamedPipeClient(pipe) == 0 {
            return Err(io::Error::last_os_error());
        }
        let _revert = RevertGuard;
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenThreadToken(GetCurrentThread(), TOKEN_QUERY, 1, &mut tok) == 0 || tok.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _tok_guard = OwnedHandle(tok);
        let sid = token_user_sid(tok)?;
        let inter = token_has_enabled_group(tok, INTERACTIVE_SID);
        let admin = token_has_enabled_group(tok, ADMINS_SID);
        (sid, inter, admin)
    };

    let image = process_image(pid)?;
    let is_system = sid == SYSTEM_SID;
    let interactive = session != 0 && !is_system && has_interactive_group;

    Ok(Peer { sid, session, pid, image, is_system, is_admin, interactive })
}
