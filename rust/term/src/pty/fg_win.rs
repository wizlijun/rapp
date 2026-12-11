//! Windows process inspection for `fg`: `proc_of`, `cwd`, `launch_info`, `program_env`, `exe_path`, and `own_uid`.

use super::fg::{kept_env, LaunchInfo};
use super::pr::Proc;
use std::ffi::{c_void, OsString};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{CloseHandle, FALSE, FILETIME, HANDLE};
use windows_sys::Win32::Security::{GetLengthSid, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

const STILL_ACTIVE: u32 = 259;
const MAX_ENV_BYTES: usize = 512 * 1024;
const MAX_STR_BYTES: usize = 64 * 1024;

#[repr(C)]
struct ProcessBasicInformation {
    exit_status: i32,
    peb_base_address: usize,
    affinity_mask: usize,
    base_priority: i32,
    unique_process_id: usize,
    inherited_from_unique_process_id: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct UnicodeString {
    length: u16,
    maximum_length: u16,
    buffer: usize,
}

type NtQueryInformationProcessFn = unsafe extern "system" fn(
    process_handle: HANDLE,
    process_information_class: u32,
    process_information: *mut c_void,
    process_information_length: u32,
    return_length: *mut u32,
) -> i32;

fn nt_query_info_process() -> Option<NtQueryInformationProcessFn> {
    static FN: std::sync::OnceLock<Option<NtQueryInformationProcessFn>> = std::sync::OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let name: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
        let h = GetModuleHandleW(name.as_ptr());
        if h.is_null() {
            return None;
        }
        let proc = GetProcAddress(h, c"NtQueryInformationProcess".as_ptr().cast())?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, NtQueryInformationProcessFn>(proc))
    })
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn open_proc(pid: u32, access: u32) -> Option<OwnedHandle> {
    let h = unsafe { OpenProcess(access, FALSE, pid) };
    (!h.is_null()).then_some(OwnedHandle(h))
}

fn query_pbi(h: HANDLE) -> Option<ProcessBasicInformation> {
    let query = nt_query_info_process()?;
    let mut pbi: ProcessBasicInformation = unsafe { zeroed() };
    let mut ret_len = 0u32;
    let status = unsafe { query(h, 0, (&mut pbi as *mut ProcessBasicInformation).cast(), size_of::<ProcessBasicInformation>() as u32, &mut ret_len) };
    (status >= 0).then_some(pbi)
}

fn proc_uid(h: HANDLE) -> Option<u32> {
    let mut tok: HANDLE = std::ptr::null_mut();
    if unsafe { OpenProcessToken(h, TOKEN_QUERY, &mut tok) } == 0 || tok.is_null() {
        return None;
    }
    let _tok = OwnedHandle(tok);
    let mut needed = 0u32;
    unsafe { GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 || needed > 4096 {
        return None;
    }
    let mut buf = vec![0u8; needed as usize];
    if unsafe { GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), needed, &mut needed) } == 0 {
        return None;
    }
    let user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
    let sid = user.User.Sid;
    if sid.is_null() {
        return None;
    }
    let sid_len = unsafe { GetLengthSid(sid) } as usize;
    if sid_len == 0 || sid_len > 256 {
        return None;
    }
    let bytes = unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), sid_len) };
    // Non-zero FNV-1a hash of the SID bytes (never 0, which Unix reserves for root).
    let mut hash: u32 = 0x811c_9dc5;
    for &b in bytes {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    Some(hash.max(1))
}

/// Stable non-zero user identifier for the current Windows process (derived from its user SID).
pub fn own_uid() -> u32 {
    static UID: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *UID.get_or_init(|| proc_uid(unsafe { GetCurrentProcess() }).unwrap_or(1))
}

/// Process identity for OSC 7577 ancestry checks on Windows.
pub fn proc_of(pid: u32) -> Option<Proc> {
    if pid == 0 {
        return None;
    }
    let h = open_proc(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut exit_code = 0u32;
    if unsafe { GetExitCodeProcess(h.0, &mut exit_code) } == 0 || exit_code != STILL_ACTIVE {
        return None;
    }
    let (mut c, mut e, mut k, mut u) = (
        FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
        FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
        FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
        FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 },
    );
    if unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) } == 0 {
        return None;
    }
    let start = (u64::from(c.dwHighDateTime) << 32) | u64::from(c.dwLowDateTime);
    let uid = proc_uid(h.0)?;
    let pbi = query_pbi(h.0)?;
    let ppid = u32::try_from(pbi.inherited_from_unique_process_id).ok()?;
    Some(Proc { uid, ppid, start })
}

pub fn exe_path(pid: i32) -> Option<PathBuf> {
    let pid = u32::try_from(pid).ok().filter(|&p| p > 0)?;
    let h = open_proc(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut len) } == 0 || len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

fn read_mem(h: HANDLE, addr: usize, dst: &mut [u8]) -> bool {
    if addr == 0 || dst.is_empty() {
        return false;
    }
    let mut read = 0usize;
    unsafe { ReadProcessMemory(h, addr as *const c_void, dst.as_mut_ptr().cast(), dst.len(), &mut read) != 0 && read == dst.len() }
}

fn read_usize(h: HANDLE, addr: usize) -> Option<usize> {
    let mut b = [0u8; size_of::<usize>()];
    read_mem(h, addr, &mut b).then(|| usize::from_ne_bytes(b))
}

fn read_unicode_string(h: HANDLE, addr: usize) -> Option<String> {
    let mut raw = [0u8; size_of::<UnicodeString>()];
    if !read_mem(h, addr, &mut raw) {
        return None;
    }
    let us: UnicodeString = unsafe { std::ptr::read_unaligned(raw.as_ptr().cast()) };
    let byte_len = usize::from(us.length);
    if byte_len == 0 || byte_len > MAX_STR_BYTES || !byte_len.is_multiple_of(2) || us.buffer == 0 {
        return None;
    }
    let mut buf = vec![0u8; byte_len];
    if !read_mem(h, us.buffer, &mut buf) {
        return None;
    }
    let u16s: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    Some(String::from_utf16_lossy(&u16s))
}

#[cfg(target_pointer_width = "64")]
fn open_params(pid: i32) -> Option<(OwnedHandle, usize)> {
    let pid = u32::try_from(pid).ok().filter(|&p| p > 0)?;
    let h = open_proc(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let pbi = query_pbi(h.0)?;
    if pbi.peb_base_address == 0 {
        return None;
    }
    // x64 PEB.ProcessParameters is at offset 0x20.
    let params = read_usize(h.0, pbi.peb_base_address.checked_add(0x20)?)?;
    (params != 0).then_some((h, params))
}

#[cfg(not(target_pointer_width = "64"))]
fn open_params(_pid: i32) -> Option<(OwnedHandle, usize)> {
    None
}

/// Reads the current working directory of `pid` from its PEB `RTL_USER_PROCESS_PARAMETERS`.
pub fn cwd(pid: i32) -> Option<PathBuf> {
    let (h, params) = open_params(pid)?;
    // x64 RTL_USER_PROCESS_PARAMETERS.CurrentDirectory.DosPath is at offset 0x38.
    let raw = read_unicode_string(h.0, params.checked_add(0x38)?)?;
    if raw.is_empty() {
        return None;
    }
    // Strip trailing `\` unless it is a drive root like `C:\`.
    let trimmed = if raw.len() > 3 { raw.trim_end_matches('\\') } else { raw.as_str() };
    Some(PathBuf::from(trimmed))
}

fn read_env_block(h: HANDLE, params: usize) -> Option<Vec<String>> {
    // x64 RTL_USER_PROCESS_PARAMETERS: Environment at 0x80, EnvironmentSize at 0x3F0.
    let env_ptr = read_usize(h, params.checked_add(0x80)?)?;
    let env_size = read_usize(h, params.checked_add(0x3F0)?)?.min(MAX_ENV_BYTES);
    if env_ptr == 0 || env_size < 2 {
        return None;
    }
    let aligned = env_size & !1;
    let mut buf = vec![0u8; aligned];
    if !read_mem(h, env_ptr, &mut buf) {
        return None;
    }
    let u16s: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    let mut out = Vec::new();
    for part in u16s.split(|&c| c == 0) {
        if part.is_empty() {
            break;
        }
        out.push(String::from_utf16_lossy(part));
    }
    Some(out)
}

pub fn launch_info(pid: i32) -> Option<LaunchInfo> {
    let (h, params) = open_params(pid)?;
    // x64 RTL_USER_PROCESS_PARAMETERS.CommandLine is at offset 0x70.
    let cmd = read_unicode_string(h.0, params.checked_add(0x70)?)?;
    let argv = split_win_cmdline(&cmd);
    if argv.is_empty() {
        return None;
    }
    let env_lines = read_env_block(h.0, params).unwrap_or_default();
    let kept = kept_env(env_lines.iter().map(String::as_bytes));
    Some((argv, kept))
}

pub fn program_env(pid: i32) -> Option<Vec<(OsString, OsString)>> {
    let (h, params) = open_params(pid)?;
    let env_lines = read_env_block(h.0, params)?;
    let out: Vec<(OsString, OsString)> = env_lines
        .into_iter()
        .filter_map(|e| {
            let (k, v) = e.split_once('=')?;
            (!k.is_empty()).then(|| (OsString::from(k), OsString::from(v)))
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// Splits a Windows command line following `CommandLineToArgvW` / MSVC CRT rules.
pub(crate) fn split_win_cmdline(cmd: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut chars = cmd.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '\t' {
            chars.next();
            continue;
        }
        let mut arg = String::new();
        let mut in_quotes = false;
        while let Some(&ch) = chars.peek() {
            if !in_quotes && (ch == ' ' || ch == '\t') {
                break;
            }
            if ch == '\\' {
                let mut slashes = 0usize;
                while chars.peek() == Some(&'\\') {
                    chars.next();
                    slashes += 1;
                }
                if chars.peek() == Some(&'"') {
                    for _ in 0..(slashes / 2) {
                        arg.push('\\');
                    }
                    if slashes % 2 == 1 {
                        arg.push('"');
                        chars.next();
                    } else {
                        in_quotes = !in_quotes;
                        chars.next();
                    }
                } else {
                    for _ in 0..slashes {
                        arg.push('\\');
                    }
                }
            } else if ch == '"' {
                chars.next();
                if in_quotes && chars.peek() == Some(&'"') {
                    arg.push('"');
                    chars.next();
                } else {
                    in_quotes = !in_quotes;
                }
            } else {
                arg.push(ch);
                chars.next();
            }
        }
        args.push(arg);
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_win_cmdline_handles_quotes_and_backslashes() {
        assert_eq!(
            split_win_cmdline(r#""C:\Program Files\app.exe" --flag "a b" "c\"d" C:\dir\"#),
            vec![r"C:\Program Files\app.exe", "--flag", "a b", r#"c"d"#, r"C:\dir\"]
        );
    }

    #[test]
    fn proc_of_and_cwd_read_current_process() {
        let pid = std::process::id();
        let p = proc_of(pid).expect("current process proc_of");
        assert_eq!(p.uid, own_uid());
        assert!(p.start > 0);
        assert!(cwd(pid as i32).is_some_and(|d| d.is_dir()));
        assert!(exe_path(pid as i32).is_some_and(|e| e.is_file()));
    }
}
