//! Boundary 3 (spec §5.3): THE ONLY file in `rust/` allowed to start processes across login
//! sessions or with another identity, or query login-session user tokens.
//!
//! Only executables matching `layout::sibling(current_exe, name)` for
//! `name in {"rapp-host", "rapp-service", "rapp-svc", "rapp-term"}` may be started.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::path::{Component, Path};

use windows_sys::Win32::Foundation::{
    CloseHandle, LocalFree, SetHandleInformation, ERROR_ACCESS_DENIED, HANDLE, HANDLE_FLAG_INHERIT,
    HLOCAL, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityIdentification, SetTokenInformation,
    TokenElevationType, TokenElevationTypeLimited, TokenLinkedToken, TokenPrimary, TokenSessionId,
    TokenUser, PSID, SECURITY_ATTRIBUTES, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID,
    TOKEN_ALL_ACCESS, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_ELEVATION_TYPE,
    TOKEN_LINKED_TOKEN, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::RemoteDesktop::WTSQueryUserToken;
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, DeleteProcThreadAttributeList, GetCurrentProcess,
    InitializeProcThreadAttributeList, OpenProcessToken, ResumeThread, TerminateProcess,
    UpdateProcThreadAttribute, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_CONSOLE, CREATE_NO_WINDOW,
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    STARTF_USESHOWWINDOW, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWMINNOACTIVE;

use crate::layout;
use crate::supervise::JobObject;

const ALLOWED_SIBLINGS: [&str; 4] = ["rapp-host", "rapp-service", "rapp-svc", "rapp-term"];

/// A process started by `start_as_user` or `start_as_system`, with its owned handles.
pub struct Started {
    pub pid: u32,
    pub process: OwnedHandle,
    pub stdin: Option<OwnedHandle>,
    pub stdout: Option<OwnedHandle>,
    pub stderr: Option<OwnedHandle>,
}

/// Which standard-I/O pipes to create and wire to the child.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stdio {
    None,
    StdinOnly,
    All,
}

struct RawHandleGuard(HANDLE);
impl Drop for RawHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct EnvBlockGuard(*mut std::ffi::c_void);
impl Drop for EnvBlockGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: allocated by `CreateEnvironmentBlock`.
            unsafe {
                DestroyEnvironmentBlock(self.0);
            }
        }
    }
}

struct AttrList {
    buf: Vec<u64>,
    initialized: bool,
}

impl AttrList {
    fn with_handle_list(handles: &mut [HANDLE]) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: queries required buffer size for 1 attribute.
        unsafe {
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
        }
        if size == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buf = vec![0u64; size.div_ceil(8)];
        let ptr = buf.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        // SAFETY: `buf` is 8-byte aligned and sized to `size` bytes.
        if unsafe { InitializeProcThreadAttributeList(ptr, 1, 0, &mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let list = Self { buf, initialized: true };
        let ok = unsafe {
            UpdateProcThreadAttribute(
                list.as_ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_mut_ptr().cast(),
                std::mem::size_of_val(handles),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(list)
    }

    fn as_ptr(&self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buf.as_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST
    }
}

impl Drop for AttrList {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: initialized by `InitializeProcThreadAttributeList`.
            unsafe {
                DeleteProcThreadAttributeList(self.as_ptr());
            }
        }
    }
}

fn wide_null(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in Win32 string"));
    }
    w.push(0);
    Ok(w)
}

/// Validates that `exe` is strictly one of `{rapp-host, rapp-service, rapp-svc}.exe`
/// beside `current_exe`, with no traversal components (spec §7.3, §18.2 #2).
pub fn validate_sibling_exe(current_exe: &Path, exe: &Path) -> io::Result<()> {
    if exe.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "executable path contains parent directory traversal",
        ));
    }
    let exe_str = exe.to_string_lossy();
    for name in ALLOWED_SIBLINGS {
        let expected = layout::sibling(current_exe, name);
        if exe_str.eq_ignore_ascii_case(&expected.to_string_lossy()) {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::PermissionDenied,
        "executable is outside rapp-svc version directory",
    ))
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
    unsafe {
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
    }
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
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
    unsafe {
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        sid_to_string(tu.User.Sid)
    }
}

/// Queries the user SID of login `session` via `WTSQueryUserToken` (returns `None` if no user
/// is logged into `session`, e.g. login screen).
pub(crate) fn session_user_sid(session: u32) -> Option<String> {
    let mut tok: HANDLE = std::ptr::null_mut();
    // SAFETY: queries the primary user token of `session` (requires SYSTEM / SE_TCB_NAME).
    let ok = unsafe { WTSQueryUserToken(session, &mut tok) };
    if ok == 0 || tok.is_null() {
        return None;
    }
    let _guard = RawHandleGuard(tok);
    token_user_sid(tok).ok()
}

fn quote_win_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.bytes().any(|b| matches!(b, b' ' | b'\t' | b'"' | b'\n' | b'\r')) {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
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
                out.push(ch);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

fn build_cmdline(exe: &Path, args: &[String]) -> io::Result<Vec<u16>> {
    let mut cmd = quote_win_arg(&exe.to_string_lossy());
    for a in args {
        cmd.push(' ');
        cmd.push_str(&quote_win_arg(a));
    }
    wide_null(OsStr::new(&cmd))
}

fn create_inheritable_pipe(parent_is_writer: bool) -> io::Result<(HANDLE, HANDLE)> {
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 1,
    };
    let mut rd: HANDLE = std::ptr::null_mut();
    let mut wr: HANDLE = std::ptr::null_mut();
    // SAFETY: creates an anonymous pipe with inheritable ends.
    if unsafe { CreatePipe(&mut rd, &mut wr, &sa, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let (parent_end, child_end) = if parent_is_writer { (wr, rd) } else { (rd, wr) };
    // Probe S2: clear HANDLE_FLAG_INHERIT on parent end so child does not keep parent's end open.
    if unsafe { SetHandleInformation(parent_end, HANDLE_FLAG_INHERIT, 0) } == 0 {
        let err = io::Error::last_os_error();
        unsafe {
            CloseHandle(rd);
            CloseHandle(wr);
        }
        return Err(err);
    }
    Ok((parent_end, child_end))
}

/// Builds a sorted, double-NUL-terminated UTF-16 environment block from the base system block
/// plus `overrides`.
fn build_env_block(base_block: *const u16, overrides: &[(String, String)]) -> Vec<u16> {
    let mut entries: Vec<(String, String)> = Vec::new();
    if !base_block.is_null() {
        // SAFETY: `CreateEnvironmentBlock` produces a double-NUL-terminated UTF-16 block.
        unsafe {
            let mut p = base_block;
            while *p != 0 {
                let mut len = 0usize;
                while *p.add(len) != 0 {
                    len += 1;
                }
                let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                if let Some((k, v)) = s.split_once('=') {
                    if !k.is_empty() {
                        entries.push((k.to_string(), v.to_string()));
                    }
                }
                p = p.add(len + 1);
            }
        }
    }
    for (k, v) in overrides {
        entries.retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
        entries.push((k.clone(), v.clone()));
    }
    entries.sort_by_key(|(a, _)| a.to_ascii_uppercase());
    let mut out = Vec::new();
    for (k, v) in entries {
        out.extend(k.encode_utf16());
        out.push(b'=' as u16);
        out.extend(v.encode_utf16());
        out.push(0);
    }
    out.push(0);
    if out.len() == 1 {
        out.push(0);
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn spawn_with_token(
    primary_tok: HANDLE,
    exe: &Path,
    args: &[String],
    env_ptr: *const std::ffi::c_void,
    stdio: Stdio,
    job: Option<&JobObject>,
) -> io::Result<Started> {
    let exe_w = wide_null(exe.as_os_str())?;
    let mut cmd_w = build_cmdline(exe, args)?;
    let mut desktop_w = wide_null(OsStr::new(r"winsta0\default"))?;
    let workdir_w = layout::version_dir_of(exe).and_then(|d| wide_null(d.as_os_str()).ok());

    let mut parent_in: Option<RawHandleGuard> = None;
    let mut parent_out: Option<RawHandleGuard> = None;
    let mut parent_err: Option<RawHandleGuard> = None;
    let mut child_in: Option<RawHandleGuard> = None;
    let mut child_out: Option<RawHandleGuard> = None;
    let mut child_err: Option<RawHandleGuard> = None;
    let mut inherit_handles: Vec<HANDLE> = Vec::new();

    match stdio {
        Stdio::None => {}
        Stdio::StdinOnly => {
            let (p_in, c_in) = create_inheritable_pipe(true)?;
            parent_in = Some(RawHandleGuard(p_in));
            child_in = Some(RawHandleGuard(c_in));
            inherit_handles.push(c_in);
        }
        Stdio::All => {
            let (p_in, c_in) = create_inheritable_pipe(true)?;
            parent_in = Some(RawHandleGuard(p_in));
            child_in = Some(RawHandleGuard(c_in));
            inherit_handles.push(c_in);

            let (p_out, c_out) = create_inheritable_pipe(false)?;
            parent_out = Some(RawHandleGuard(p_out));
            child_out = Some(RawHandleGuard(c_out));
            inherit_handles.push(c_out);

            let (p_err, c_err) = create_inheritable_pipe(false)?;
            parent_err = Some(RawHandleGuard(p_err));
            child_err = Some(RawHandleGuard(c_err));
            inherit_handles.push(c_err);
        }
    }

    // SAFETY: zero-initialized Win32 struct.
    let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.lpDesktop = desktop_w.as_mut_ptr();

    let mut flags = CREATE_UNICODE_ENVIRONMENT | CREATE_NO_WINDOW | CREATE_SUSPENDED;
    let _attr_list = if !inherit_handles.is_empty() {
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = child_in.as_ref().map_or(INVALID_HANDLE_VALUE, |g| g.0);
        si.StartupInfo.hStdOutput = child_out.as_ref().map_or(INVALID_HANDLE_VALUE, |g| g.0);
        si.StartupInfo.hStdError = child_err.as_ref().map_or(INVALID_HANDLE_VALUE, |g| g.0);
        let list = AttrList::with_handle_list(&mut inherit_handles)?;
        si.lpAttributeList = list.as_ptr();
        flags |= EXTENDED_STARTUPINFO_PRESENT;
        Some(list)
    } else {
        None
    };

    let b_inherit = if inherit_handles.is_empty() { 0 } else { 1 };
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    let workdir_ptr = workdir_w.as_ref().map_or(std::ptr::null(), |w| w.as_ptr());

    // SAFETY: all pointers remain valid for the duration of `CreateProcessAsUserW`.
    let ok = unsafe {
        CreateProcessAsUserW(
            primary_tok,
            exe_w.as_ptr(),
            cmd_w.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            b_inherit,
            flags,
            env_ptr,
            workdir_ptr,
            &si.StartupInfo,
            &mut pi,
        )
    };
    // Drop child ends in the parent immediately.
    drop(child_in);
    drop(child_out);
    drop(child_err);

    if ok == 0 {
        return Err(io::Error::last_os_error());
    }

    let proc_guard = RawHandleGuard(pi.hProcess);
    let thread_guard = RawHandleGuard(pi.hThread);

    if let Some(j) = job {
        if let Err(e) = j.assign_handle(proc_guard.0) {
            // SAFETY: terminate suspended process that failed job assignment.
            unsafe {
                TerminateProcess(proc_guard.0, 1);
            }
            return Err(e);
        }
    }

    // SAFETY: process is suspended; resume after optional job assignment.
    if unsafe { ResumeThread(thread_guard.0) } == u32::MAX {
        let e = io::Error::last_os_error();
        unsafe {
            TerminateProcess(proc_guard.0, 1);
        }
        return Err(e);
    }

    // Transfer ownership of surviving handles out of guards.
    let take = |opt: &mut Option<RawHandleGuard>| -> Option<OwnedHandle> {
        opt.take().map(|mut g| {
            let h = g.0;
            g.0 = std::ptr::null_mut();
            // SAFETY: `h` is a valid Win32 handle exclusively owned here.
            unsafe { OwnedHandle::from_raw_handle(h.cast()) }
        })
    };
    let mut p_guard = proc_guard;
    let raw_proc = p_guard.0;
    p_guard.0 = std::ptr::null_mut();
    // SAFETY: `raw_proc` is a valid Win32 process handle exclusively owned here.
    let process = unsafe { OwnedHandle::from_raw_handle(raw_proc.cast()) };

    Ok(Started {
        pid: pi.dwProcessId,
        process,
        stdin: take(&mut parent_in),
        stdout: take(&mut parent_out),
        stderr: take(&mut parent_err),
    })
}

/// Starts `exe` as the user logged into `session`, failing if that session's user SID does not
/// match `expect_sid` or if `exe` is outside `rapp-svc`'s version directory.
pub fn start_as_user(
    session: u32,
    expect_sid: &str,
    exe: &Path,
    args: &[String],
    stdio: Stdio,
) -> io::Result<Started> {
    start_as_user_in_job(session, expect_sid, exe, args, stdio, None)
}

/// Same as `start_as_user`, optionally assigning the suspended process to `job` before resuming.
pub(crate) fn start_as_user_in_job(
    session: u32,
    expect_sid: &str,
    exe: &Path,
    args: &[String],
    stdio: Stdio,
    job: Option<&JobObject>,
) -> io::Result<Started> {
    let cur = std::env::current_exe()?;
    validate_sibling_exe(&cur, exe)?;

    let mut user_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: queries the normal (non-elevated) user token for `session`.
    if unsafe { WTSQueryUserToken(session, &mut user_tok) } == 0 || user_tok.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _user_guard = RawHandleGuard(user_tok);

    let actual_sid = token_user_sid(user_tok)?;
    if !actual_sid.eq_ignore_ascii_case(expect_sid) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "session user SID does not match owner",
        ));
    }

    let mut primary_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: duplicates the session user token into a primary token for `CreateProcessAsUserW`.
    if unsafe {
        DuplicateTokenEx(
            user_tok,
            TOKEN_ALL_ACCESS,
            std::ptr::null(),
            SecurityIdentification,
            TokenPrimary,
            &mut primary_tok,
        )
    } == 0
        || primary_tok.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let _primary_guard = RawHandleGuard(primary_tok);

    let mut env_block: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: builds a fresh environment block for the target user (no inheritance from SYSTEM).
    if unsafe { CreateEnvironmentBlock(&mut env_block, primary_tok, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _env_guard = EnvBlockGuard(env_block);

    spawn_with_token(primary_tok, exe, args, env_block, stdio, job)
}

/// If `user_tok` is a UAC split limited token, returns its linked elevated Administrator token.
fn linked_elevated_token(user_tok: HANDLE) -> Option<RawHandleGuard> {
    let mut elev_type: TOKEN_ELEVATION_TYPE = 0;
    let mut len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            user_tok,
            TokenElevationType,
            (&mut elev_type as *mut TOKEN_ELEVATION_TYPE).cast(),
            std::mem::size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut len,
        )
    };
    if ok == 0 || elev_type != TokenElevationTypeLimited {
        return None;
    }
    let mut linked = TOKEN_LINKED_TOKEN { LinkedToken: std::ptr::null_mut() };
    let mut linked_len = 0u32;
    let ok = unsafe {
        GetTokenInformation(
            user_tok,
            TokenLinkedToken,
            (&mut linked as *mut TOKEN_LINKED_TOKEN).cast(),
            std::mem::size_of::<TOKEN_LINKED_TOKEN>() as u32,
            &mut linked_len,
        )
    };
    if ok == 0 || linked.LinkedToken.is_null() {
        return None;
    }
    Some(RawHandleGuard(linked.LinkedToken))
}

/// Reads an environment variable value (case-insensitive) from a `CreateEnvironmentBlock` UTF-16 block.
fn env_block_get(block: *const u16, key: &str) -> Option<String> {
    if block.is_null() {
        return None;
    }
    // SAFETY: `CreateEnvironmentBlock` produces a double-NUL-terminated UTF-16 block.
    unsafe {
        let mut p = block;
        while *p != 0 {
            let mut len = 0usize;
            while *p.add(len) != 0 {
                len += 1;
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            if let Some((k, v)) = s.split_once('=') {
                if k.eq_ignore_ascii_case(key) && !v.is_empty() {
                    return Some(v.to_string());
                }
            }
            p = p.add(len + 1);
        }
    }
    None
}

/// Starts a detached console sibling `exe` (e.g. `rapp-term.exe run ...`) in `session` as the
/// verified `expect_sid` user with their linked Administrator token (when UAC split-token applies).
/// Fails if `exe` is outside `rapp-svc`'s version directory or the session SID mismatches.
pub fn start_as_elevated_user(
    session: u32,
    expect_sid: &str,
    exe: &Path,
    args: &[String],
    cwd: Option<&Path>,
    background: bool,
) -> io::Result<u32> {
    let cur = std::env::current_exe()?;
    validate_sibling_exe(&cur, exe)?;

    let mut user_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: queries the primary user token for `session` (requires SYSTEM / SE_TCB_NAME).
    if unsafe { WTSQueryUserToken(session, &mut user_tok) } == 0 || user_tok.is_null() {
        return Err(io::Error::last_os_error());
    }
    let _user_guard = RawHandleGuard(user_tok);

    let actual_sid = token_user_sid(user_tok)?;
    if !actual_sid.eq_ignore_ascii_case(expect_sid) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "session user SID does not match owner",
        ));
    }

    let linked_guard = linked_elevated_token(user_tok);
    let source_tok = linked_guard.as_ref().map_or(user_tok, |g| g.0);

    let mut primary_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: duplicates the elevated (or full/standard) user token into a primary token.
    if unsafe {
        DuplicateTokenEx(
            source_tok,
            TOKEN_ALL_ACCESS,
            std::ptr::null(),
            SecurityIdentification,
            TokenPrimary,
            &mut primary_tok,
        )
    } == 0
        || primary_tok.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let _primary_guard = RawHandleGuard(primary_tok);

    let mut env_block: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: builds a fresh environment block for the target user (no inheritance from SYSTEM).
    if unsafe { CreateEnvironmentBlock(&mut env_block, primary_tok, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _env_guard = EnvBlockGuard(env_block);

    let exe_w = wide_null(exe.as_os_str())?;
    let mut desktop_w = wide_null(OsStr::new(r"winsta0\default"))?;
    let workdir_w = cwd
        .filter(|p| p.is_dir())
        .and_then(|p| wide_null(p.as_os_str()).ok())
        .or_else(|| {
            env_block_get(env_block.cast(), "USERPROFILE")
                .map(std::path::PathBuf::from)
                .filter(|p| p.is_dir())
                .and_then(|p| wide_null(p.as_os_str()).ok())
        })
        .or_else(|| layout::version_dir_of(exe).and_then(|d| wide_null(d.as_os_str()).ok()));
    let workdir_ptr = workdir_w.as_ref().map_or(std::ptr::null(), |w| w.as_ptr());

    let mut try_spawn = |flags: u32| -> io::Result<u32> {
        let mut cmd_w = build_cmdline(exe, args)?;
        let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        si.lpDesktop = desktop_w.as_mut_ptr();
        if background {
            si.dwFlags |= STARTF_USESHOWWINDOW;
            si.wShowWindow = SW_SHOWMINNOACTIVE as u16;
        }
        let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
        let ok = unsafe {
            CreateProcessAsUserW(
                primary_tok,
                exe_w.as_ptr(),
                cmd_w.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                flags,
                env_block,
                workdir_ptr,
                &si,
                &mut pi,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let pid = pi.dwProcessId;
        unsafe {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
        }
        Ok(pid)
    };

    let base_flags = CREATE_UNICODE_ENVIRONMENT | CREATE_NEW_CONSOLE;
    match try_spawn(base_flags | CREATE_BREAKAWAY_FROM_JOB) {
        Ok(pid) => Ok(pid),
        Err(e) if e.raw_os_error().map(|c| c as u32) == Some(ERROR_ACCESS_DENIED) => {
            try_spawn(base_flags)
        }
        Err(e) => Err(e),
    }
}

/// Starts `exe` as SYSTEM in `session` with a fresh system environment block plus `env`,
/// refusing any `exe` outside `rapp-svc`'s version directory.
pub fn start_as_system(
    session: u32,
    exe: &Path,
    args: &[String],
    env: &[(String, String)],
    stdio: Stdio,
) -> io::Result<Started> {
    start_as_system_in_job(session, exe, args, env, stdio, None)
}

/// Same as `start_as_system`, optionally assigning the suspended process to `job` before resuming.
pub(crate) fn start_as_system_in_job(
    session: u32,
    exe: &Path,
    args: &[String],
    env: &[(String, String)],
    stdio: Stdio,
    job: Option<&JobObject>,
) -> io::Result<Started> {
    let cur = std::env::current_exe()?;
    validate_sibling_exe(&cur, exe)?;

    let mut own_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: opens this process's token to duplicate and retarget to `session`.
    if unsafe {
        OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_DUPLICATE
                | TOKEN_ASSIGN_PRIMARY
                | TOKEN_QUERY
                | TOKEN_ADJUST_DEFAULT
                | TOKEN_ADJUST_SESSIONID,
            &mut own_tok,
        )
    } == 0
        || own_tok.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let _own_guard = RawHandleGuard(own_tok);

    let mut sys_tok: HANDLE = std::ptr::null_mut();
    // SAFETY: creates a primary token copy from our SYSTEM token.
    if unsafe {
        DuplicateTokenEx(
            own_tok,
            TOKEN_ALL_ACCESS,
            std::ptr::null(),
            SecurityIdentification,
            TokenPrimary,
            &mut sys_tok,
        )
    } == 0
        || sys_tok.is_null()
    {
        return Err(io::Error::last_os_error());
    }
    let _sys_guard = RawHandleGuard(sys_tok);

    let mut sess = session;
    // SAFETY: sets `TokenSessionId` to the target login session.
    if unsafe {
        SetTokenInformation(
            sys_tok,
            TokenSessionId,
            (&mut sess as *mut u32).cast(),
            std::mem::size_of::<u32>() as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }

    let mut base_env: *mut std::ffi::c_void = std::ptr::null_mut();
    // SAFETY: null token requests the clean system environment block (no user inheritance).
    if unsafe { CreateEnvironmentBlock(&mut base_env, std::ptr::null_mut(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _base_guard = EnvBlockGuard(base_env);

    let custom_env = build_env_block(base_env.cast(), env);
    spawn_with_token(sys_tok, exe, args, custom_env.as_ptr().cast(), stdio, job)
}
