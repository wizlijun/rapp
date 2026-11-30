//! Real Windows implementation of `install::System` (registry, SCM, PATH broadcast,
//! firewall via `%SystemRoot%\System32\netsh.exe`, shortcuts, ACLs, terminal listing).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND,
    ERROR_SERVICE_ALREADY_RUNNING, ERROR_SERVICE_DOES_NOT_EXIST, ERROR_SERVICE_MARKED_FOR_DELETE,
    ERROR_SUCCESS, HANDLE, HLOCAL, HWND, INVALID_HANDLE_VALUE, LPARAM, WAIT_OBJECT_0,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegDeleteValueW, RegOpenKeyExW,
    RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_SET_VALUE, KEY_WOW64_64KEY, KEY_WRITE, REG_DWORD, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE,
    REG_SZ,
};
use windows_sys::Win32::System::Services::{
    ChangeServiceConfig2W, ChangeServiceConfigW, CloseServiceHandle, ControlService,
    CreateServiceW, DeleteService, OpenSCManagerW, OpenServiceW, QueryServiceConfigW,
    QueryServiceStatusEx, StartServiceW, QUERY_SERVICE_CONFIGW, SC_ACTION, SC_ACTION_RESTART,
    SC_HANDLE, SC_MANAGER_ALL_ACCESS, SC_MANAGER_CONNECT, SC_STATUS_PROCESS_INFO,
    SERVICE_ALL_ACCESS, SERVICE_AUTO_START, SERVICE_CONFIG_DESCRIPTION,
    SERVICE_CONFIG_FAILURE_ACTIONS, SERVICE_CONTROL_STOP, SERVICE_DESCRIPTIONW,
    SERVICE_ERROR_NORMAL, SERVICE_FAILURE_ACTIONSW, SERVICE_NO_CHANGE, SERVICE_QUERY_CONFIG,
    SERVICE_QUERY_STATUS, SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS, SERVICE_STATUS_PROCESS,
    SERVICE_STOP, SERVICE_STOPPED, SERVICE_WIN32_OWN_PROCESS,
};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, TerminateProcess, WaitForSingleObject,
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, SendMessageTimeoutW,
    HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_CLOSE, WM_SETTINGCHANGE,
};

use crate::guard;
use crate::install::{RegValue, RunningTerminal, ServiceInfo, System, SETTINGS_KEY};
use crate::proto::Mode;
use crate::service::SERVICE_NAME;
use crate::shortcut;

pub struct WinSystem;

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Full path to `%SystemRoot%\System32\netsh.exe` via `GetSystemDirectoryW` (never `PATH`).
pub(crate) fn netsh_path() -> String {
    let mut buf = [0u16; 260];
    // SAFETY: queries `%SystemRoot%\System32` into `buf`.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n > 0 && n < buf.len() {
        let mut dir = String::from_utf16_lossy(&buf[..n]);
        if !dir.ends_with('\\') {
            dir.push('\\');
        }
        dir.push_str("netsh.exe");
        dir
    } else {
        r"C:\Windows\System32\netsh.exe".to_string()
    }
}

fn split_hive(key: &str) -> io::Result<(HKEY, &str)> {
    if let Some(sub) = key.strip_prefix(r"HKLM\") {
        Ok((HKEY_LOCAL_MACHINE, sub))
    } else if let Some(sub) = key.strip_prefix(r"HKCU\") {
        Ok((HKEY_CURRENT_USER, sub))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("unsupported registry hive: {key}"),
        ))
    }
}

struct OwnedKey(HKEY);
impl Drop for OwnedKey {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                RegCloseKey(self.0);
            }
        }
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

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct OwnedSd(PSECURITY_DESCRIPTOR);
impl Drop for OwnedSd {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                LocalFree(self.0 as HLOCAL);
            }
        }
    }
}

fn utf16_cstr(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

fn process_user_sid(pid: u32) -> Option<String> {
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return None;
        }
        let _pg = OwnedHandle(proc);
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(proc, TOKEN_QUERY, &mut tok) == 0 || tok.is_null() {
            return None;
        }
        let _tg = OwnedHandle(tok);
        let mut len = 0u32;
        GetTokenInformation(tok, TokenUser, std::ptr::null_mut(), 0, &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        if GetTokenInformation(
            tok,
            TokenUser,
            buf.as_mut_ptr().cast(),
            (buf.len() * 8) as u32,
            &mut len,
        ) == 0
        {
            return None;
        }
        let tu = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut ptr: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(tu.User.Sid as PSID, &mut ptr) == 0 || ptr.is_null() {
            return None;
        }
        let mut n = 0usize;
        while *ptr.add(n) != 0 {
            n += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, n));
        LocalFree(ptr as HLOCAL);
        Some(s)
    }
}

struct EnumCtx {
    pid: u32,
    hwnds: Vec<HWND>,
    title: String,
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    let ctx = &mut *(lparam as *mut EnumCtx);
    let mut wpid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut wpid);
    if wpid == ctx.pid {
        ctx.hwnds.push(hwnd);
        if ctx.title.is_empty() {
            let mut buf = [0u16; 256];
            let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if n > 0 {
                ctx.title = String::from_utf16_lossy(&buf[..n as usize]);
            }
        }
    }
    1
}

fn windows_of_pid(pid: u32) -> (Vec<HWND>, String) {
    let mut ctx = EnumCtx {
        pid,
        hwnds: Vec::new(),
        title: String::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), (&mut ctx as *mut EnumCtx) as LPARAM);
    }
    (ctx.hwnds, ctx.title)
}

fn remove_tree_best_effort(dir: &Path) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    let self_exe = std::env::current_exe().ok();
    let is_self = |p: &Path| -> bool {
        self_exe.as_ref().is_some_and(|me| {
            p.to_string_lossy()
                .eq_ignore_ascii_case(&me.to_string_lossy())
        })
    };

    fn walk(p: &Path, is_self: &dyn Fn(&Path) -> bool) -> io::Result<()> {
        if !p.exists() {
            return Ok(());
        }
        if p.is_dir() {
            for entry in std::fs::read_dir(p)? {
                let entry = entry?;
                let child = entry.path();
                let _ = walk(&child, is_self);
            }
            match std::fs::remove_dir(p) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            }
        } else {
            if is_self(p) {
                return Ok(());
            }
            match std::fs::remove_file(p) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            }
        }
    }

    // If we are running from inside `dir`, remove everything else and let Inno remove `self_exe`
    // and the now-nearly-empty directory after we exit.
    let running_inside = self_exe.as_ref().is_some_and(|me| {
        me.to_string_lossy()
            .to_ascii_lowercase()
            .starts_with(&dir.to_string_lossy().to_ascii_lowercase())
    });
    let res = walk(dir, &is_self);
    if running_inside {
        Ok(())
    } else {
        res
    }
}

impl System for WinSystem {
    fn reg_get(&self, key: &str, value: &str) -> Option<RegValue> {
        let (hive, sub) = split_hive(key).ok()?;
        let sub_w = wide(sub);
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegOpenKeyExW(
                hive,
                sub_w.as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut hkey,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let _guard = OwnedKey(hkey);
        let val_w = wide(value);
        let mut kind = 0u32;
        let mut bytes = 0u32;
        let rc = unsafe {
            RegQueryValueExW(
                hkey,
                val_w.as_ptr(),
                std::ptr::null_mut(),
                &mut kind,
                std::ptr::null_mut(),
                &mut bytes,
            )
        };
        if rc != ERROR_SUCCESS {
            return None;
        }
        match kind {
            REG_DWORD if bytes == 4 => {
                let mut v = 0u32;
                let mut sz = 4u32;
                let rc = unsafe {
                    RegQueryValueExW(
                        hkey,
                        val_w.as_ptr(),
                        std::ptr::null_mut(),
                        &mut kind,
                        (&mut v as *mut u32).cast(),
                        &mut sz,
                    )
                };
                (rc == ERROR_SUCCESS).then_some(RegValue::Dword(v))
            }
            REG_SZ | REG_EXPAND_SZ => {
                if bytes == 0 {
                    return Some(if kind == REG_EXPAND_SZ {
                        RegValue::ExpandSz(String::new())
                    } else {
                        RegValue::Sz(String::new())
                    });
                }
                let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
                let rc = unsafe {
                    RegQueryValueExW(
                        hkey,
                        val_w.as_ptr(),
                        std::ptr::null_mut(),
                        &mut kind,
                        buf.as_mut_ptr().cast(),
                        &mut bytes,
                    )
                };
                if rc != ERROR_SUCCESS {
                    return None;
                }
                let len = (bytes as usize) / 2;
                let s = utf16_cstr(&buf[..len.min(buf.len())]);
                if kind == REG_EXPAND_SZ {
                    Some(RegValue::ExpandSz(s))
                } else {
                    Some(RegValue::Sz(s))
                }
            }
            _ => None,
        }
    }

    fn reg_set(&mut self, key: &str, value: &str, v: RegValue) -> io::Result<()> {
        let (hive, sub) = split_hive(key)?;
        let sub_w = wide(sub);

        let mut _sd_guard: Option<OwnedSd> = None;
        let mut sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: std::ptr::null_mut(),
            bInheritHandle: 0,
        };
        let sa_ptr = if key.eq_ignore_ascii_case(SETTINGS_KEY) {
            let sddl = wide("D:P(A;CI;GA;;;SY)(A;CI;GA;;;BA)(A;CI;GR;;;AU)");
            let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            let ok = unsafe {
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut sd,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 || sd.is_null() {
                return Err(io::Error::last_os_error());
            }
            sa.lpSecurityDescriptor = sd;
            _sd_guard = Some(OwnedSd(sd));
            &sa as *const SECURITY_ATTRIBUTES
        } else {
            std::ptr::null()
        };

        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = unsafe {
            RegCreateKeyExW(
                hive,
                sub_w.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE | KEY_SET_VALUE | KEY_WOW64_64KEY,
                sa_ptr,
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if rc != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(rc as i32));
        }
        let _guard = OwnedKey(hkey);

        let val_w = wide(value);
        let rc = match v {
            RegValue::Sz(s) => {
                let data = wide(&s);
                unsafe {
                    RegSetValueExW(
                        hkey,
                        val_w.as_ptr(),
                        0,
                        REG_SZ,
                        data.as_ptr().cast(),
                        (data.len() * 2) as u32,
                    )
                }
            }
            RegValue::ExpandSz(s) => {
                let data = wide(&s);
                unsafe {
                    RegSetValueExW(
                        hkey,
                        val_w.as_ptr(),
                        0,
                        REG_EXPAND_SZ,
                        data.as_ptr().cast(),
                        (data.len() * 2) as u32,
                    )
                }
            }
            RegValue::Dword(n) => unsafe {
                RegSetValueExW(
                    hkey,
                    val_w.as_ptr(),
                    0,
                    REG_DWORD,
                    (&n as *const u32).cast(),
                    4,
                )
            },
        };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(rc as i32))
        }
    }

    fn reg_delete(&mut self, key: &str, value: Option<&str>) -> io::Result<()> {
        let (hive, sub) = split_hive(key)?;
        let sub_w = wide(sub);
        match value {
            Some(val) => {
                let mut hkey: HKEY = std::ptr::null_mut();
                let rc = unsafe {
                    RegOpenKeyExW(
                        hive,
                        sub_w.as_ptr(),
                        0,
                        KEY_SET_VALUE | KEY_WOW64_64KEY,
                        &mut hkey,
                    )
                };
                if rc == ERROR_FILE_NOT_FOUND {
                    return Ok(());
                }
                if rc != ERROR_SUCCESS {
                    return Err(io::Error::from_raw_os_error(rc as i32));
                }
                let _guard = OwnedKey(hkey);
                let val_w = wide(val);
                let rc = unsafe { RegDeleteValueW(hkey, val_w.as_ptr()) };
                if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(io::Error::from_raw_os_error(rc as i32))
                }
            }
            None => {
                let rc = unsafe { RegDeleteTreeW(hive, sub_w.as_ptr()) };
                if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
                    Ok(())
                } else {
                    Err(io::Error::from_raw_os_error(rc as i32))
                }
            }
        }
    }

    fn service(&self) -> Option<ServiceInfo> {
        let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        if scm.is_null() {
            return None;
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let svc = unsafe {
            OpenServiceW(
                scm,
                name_w.as_ptr(),
                SERVICE_QUERY_CONFIG | SERVICE_QUERY_STATUS,
            )
        };
        if svc.is_null() {
            return None;
        }
        let _svc = OwnedSc(svc);

        let mut needed = 0u32;
        unsafe {
            QueryServiceConfigW(svc, std::ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            return None;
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
            return None;
        }
        let cfg = unsafe { &*(buf.as_ptr() as *const QUERY_SERVICE_CONFIGW) };
        let command = if cfg.lpBinaryPathName.is_null() {
            String::new()
        } else {
            unsafe {
                let mut n = 0usize;
                while *cfg.lpBinaryPathName.add(n) != 0 {
                    n += 1;
                }
                String::from_utf16_lossy(std::slice::from_raw_parts(cfg.lpBinaryPathName, n))
            }
        };
        let auto_start = cfg.dwStartType == SERVICE_AUTO_START;

        let mut ssp: SERVICE_STATUS_PROCESS = unsafe { std::mem::zeroed() };
        let mut bytes = 0u32;
        let running = unsafe {
            QueryServiceStatusEx(
                svc,
                SC_STATUS_PROCESS_INFO,
                (&mut ssp as *mut SERVICE_STATUS_PROCESS).cast(),
                std::mem::size_of::<SERVICE_STATUS_PROCESS>() as u32,
                &mut bytes,
            ) != 0
                && ssp.dwCurrentState == SERVICE_RUNNING
        };

        Some(ServiceInfo {
            command,
            auto_start,
            running,
        })
    }

    fn service_create(&mut self, command: &str) -> io::Result<()> {
        let scm =
            unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ALL_ACCESS) };
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let disp_w = wide("rApp");
        let cmd_w = wide(command);
        let mut svc: SC_HANDLE = std::ptr::null_mut();
        let mut last_err = 0u32;
        for _ in 0..25 {
            svc = unsafe {
                CreateServiceW(
                    scm,
                    name_w.as_ptr(),
                    disp_w.as_ptr(),
                    SERVICE_ALL_ACCESS,
                    SERVICE_WIN32_OWN_PROCESS,
                    SERVICE_AUTO_START,
                    SERVICE_ERROR_NORMAL,
                    cmd_w.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            };
            if !svc.is_null() {
                break;
            }
            last_err = unsafe { GetLastError() };
            if last_err != ERROR_SERVICE_MARKED_FOR_DELETE {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        if svc.is_null() {
            return Err(io::Error::from_raw_os_error(last_err as i32));
        }
        let _svc = OwnedSc(svc);

        // Description
        let mut desc_w = wide("rApp remote access service");
        let desc = SERVICE_DESCRIPTIONW {
            lpDescription: desc_w.as_mut_ptr(),
        };
        unsafe {
            let _ = ChangeServiceConfig2W(
                svc,
                SERVICE_CONFIG_DESCRIPTION,
                (&desc as *const SERVICE_DESCRIPTIONW).cast(),
            );
        }

        // Failure actions: restart after 5 s, 5 s, 60 s; reset after 1 day (86400 s).
        let mut actions = [
            SC_ACTION {
                Type: SC_ACTION_RESTART,
                Delay: 5_000,
            },
            SC_ACTION {
                Type: SC_ACTION_RESTART,
                Delay: 5_000,
            },
            SC_ACTION {
                Type: SC_ACTION_RESTART,
                Delay: 60_000,
            },
        ];
        let fa = SERVICE_FAILURE_ACTIONSW {
            dwResetPeriod: 86_400,
            lpRebootMsg: std::ptr::null_mut(),
            lpCommand: std::ptr::null_mut(),
            cActions: actions.len() as u32,
            lpsaActions: actions.as_mut_ptr(),
        };
        let ok = unsafe {
            ChangeServiceConfig2W(
                svc,
                SERVICE_CONFIG_FAILURE_ACTIONS,
                (&fa as *const SERVICE_FAILURE_ACTIONSW).cast(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    fn service_repoint(&mut self, command: &str) -> io::Result<()> {
        let scm =
            unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_ALL_ACCESS) };
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let svc = unsafe { OpenServiceW(scm, name_w.as_ptr(), SERVICE_ALL_ACCESS) };
        if svc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _svc = OwnedSc(svc);
        let cmd_w = wide(command);
        let ok = unsafe {
            ChangeServiceConfigW(
                svc,
                SERVICE_NO_CHANGE,
                SERVICE_AUTO_START,
                SERVICE_NO_CHANGE,
                cmd_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err == ERROR_SERVICE_MARKED_FOR_DELETE {
                drop(_svc);
                drop(_scm);
                return self.service_create(command);
            }
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        Ok(())
    }

    fn service_stop(&mut self, wait: Duration) -> io::Result<()> {
        let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let svc = unsafe { OpenServiceW(scm, name_w.as_ptr(), SERVICE_STOP | SERVICE_QUERY_STATUS) };
        if svc.is_null() {
            let err = unsafe { GetLastError() };
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(());
            }
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let _svc = OwnedSc(svc);

        let mut st: SERVICE_STATUS = unsafe { std::mem::zeroed() };
        unsafe {
            let _ = ControlService(svc, SERVICE_CONTROL_STOP, &mut st);
        }

        let deadline = Instant::now() + wait;
        let mut last_pid = 0u32;
        loop {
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
            if ok == 0 || ssp.dwCurrentState == SERVICE_STOPPED {
                return Ok(());
            }
            if ssp.dwProcessId != 0 {
                last_pid = ssp.dwProcessId;
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }

        if last_pid != 0 {
            let _ = self.stop_pid(last_pid, Duration::from_secs(2));
        }
        Ok(())
    }

    fn service_start(&mut self) -> io::Result<()> {
        let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let svc = unsafe { OpenServiceW(scm, name_w.as_ptr(), SERVICE_START) };
        if svc.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _svc = OwnedSc(svc);
        let ok = unsafe { StartServiceW(svc, 0, std::ptr::null()) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_SERVICE_ALREADY_RUNNING {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
        Ok(())
    }

    fn service_delete(&mut self) -> io::Result<()> {
        let scm = unsafe { OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT) };
        if scm.is_null() {
            return Err(io::Error::last_os_error());
        }
        let _scm = OwnedSc(scm);
        let name_w = wide(SERVICE_NAME);
        let svc = unsafe { OpenServiceW(scm, name_w.as_ptr(), SERVICE_ALL_ACCESS) };
        if svc.is_null() {
            let err = unsafe { GetLastError() };
            if err == ERROR_SERVICE_DOES_NOT_EXIST {
                return Ok(());
            }
            return Err(io::Error::from_raw_os_error(err as i32));
        }
        let _svc = OwnedSc(svc);
        let ok = unsafe { DeleteService(svc) };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_SERVICE_MARKED_FOR_DELETE {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }
        Ok(())
    }

    fn firewall_set(&mut self, program: &Path) -> io::Result<()> {
        let _ = self.firewall_remove();
        let netsh = netsh_path();
        let prog_arg = format!("program={}", program.display());
        let out = rapp_net::proc::command(&netsh)
            .args([
                "advfirewall",
                "firewall",
                "add",
                "rule",
                "name=rapp",
                "dir=in",
                "action=allow",
                "protocol=UDP",
                "localport=22028",
                &prog_arg,
                "profile=any",
            ])
            .stdin(Stdio::null())
            .output()?;
        if out.status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "netsh add rule exited {:?}",
                out.status.code()
            )))
        }
    }

    fn firewall_remove(&mut self) -> io::Result<()> {
        let netsh = netsh_path();
        let _ = rapp_net::proc::command(&netsh)
            .args(["advfirewall", "firewall", "delete", "rule", "name=rapp"])
            .stdin(Stdio::null())
            .output()?;
        Ok(())
    }

    fn firewall_program(&self) -> Option<PathBuf> {
        let netsh = netsh_path();
        let out = rapp_net::proc::command(&netsh)
            .args([
                "advfirewall",
                "firewall",
                "show",
                "rule",
                "name=rapp",
                "verbose",
            ])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let trimmed = line.trim();
            if let Some((_, rhs)) = trimmed.split_once(':') {
                let v = rhs.trim();
                if v.to_ascii_lowercase().ends_with("rapp-service.exe") {
                    return Some(PathBuf::from(v));
                }
            }
        }
        None
    }

    fn shortcut_set(&mut self, all_users: bool, target: &Path, icon: &Path) -> io::Result<()> {
        shortcut::set(all_users, target, icon)
    }

    fn shortcut_remove(&mut self, all_users: bool) -> io::Result<()> {
        shortcut::remove(all_users)
    }

    fn shortcut_exists(&self, all_users: bool) -> bool {
        shortcut::exists(all_users)
    }

    fn broadcast_environment(&mut self) {
        let env_w = wide("Environment");
        let mut result = 0usize;
        // SAFETY: standard `WM_SETTINGCHANGE` broadcast for Environment updates.
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SETTINGCHANGE,
                0,
                env_w.as_ptr() as LPARAM,
                SMTO_ABORTIFHUNG,
                5_000,
                &mut result,
            );
        }
    }

    fn secure_dir(&mut self, dir: &Path, mode: Mode) -> io::Result<()> {
        if mode == Mode::System {
            guard::align(dir)?;
        }
        Ok(())
    }

    fn remove_dir(&mut self, dir: &Path) -> io::Result<()> {
        remove_tree_best_effort(dir)
    }

    fn program_data_dir(&self) -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("rapp")
    }

    fn local_appdata_dir(&self) -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("USERPROFILE")
                    .map(|u| PathBuf::from(u).join("AppData").join("Local"))
            })
            .unwrap_or_else(std::env::temp_dir);
        base.join("rapp")
    }

    fn list_terminals(&self, install: &Path, _mode: Mode) -> Vec<RunningTerminal> {
        let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return Vec::new();
        }
        let _sg = OwnedHandle(snap);

        let install_prefix = {
            let mut s = install.to_string_lossy().to_ascii_lowercase();
            if !s.ends_with('\\') {
                s.push('\\');
            }
            s
        };

        let mut pe: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        if unsafe { Process32FirstW(snap, &mut pe) } == 0 {
            return Vec::new();
        }

        let mut out = Vec::new();
        loop {
            let exe_name = utf16_cstr(&pe.szExeFile);
            if exe_name.eq_ignore_ascii_case("rapp-term.exe") {
                if let Ok(img) = crate::peer::process_image(pe.th32ProcessID) {
                    if img
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with(&install_prefix)
                    {
                        let user = process_user_sid(pe.th32ProcessID).unwrap_or_default();
                        let (_, title) = windows_of_pid(pe.th32ProcessID);
                        out.push(RunningTerminal {
                            pid: pe.th32ProcessID,
                            user,
                            title,
                        });
                    }
                }
            }
            if unsafe { Process32NextW(snap, &mut pe) } == 0 {
                break;
            }
        }
        out
    }

    fn end_terminals(&mut self, terminals: &[RunningTerminal], wait: Duration) -> io::Result<()> {
        for t in terminals {
            let (hwnds, _) = windows_of_pid(t.pid);
            for hwnd in hwnds {
                unsafe {
                    let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
            }
        }
        let deadline = Instant::now() + wait;
        for t in terminals {
            let rem = deadline.saturating_duration_since(Instant::now());
            let _ = self.stop_pid(t.pid, rem);
        }
        Ok(())
    }

    fn stop_pid(&mut self, pid: u32, wait: Duration) -> io::Result<()> {
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid) };
        if h.is_null() {
            return Ok(());
        }
        let _hg = OwnedHandle(h);
        let ms = wait.as_millis().min(u32::MAX as u128) as u32;
        let rc = unsafe { WaitForSingleObject(h, ms) };
        if rc != WAIT_OBJECT_0 {
            unsafe {
                let _ = TerminateProcess(h, 0);
                WaitForSingleObject(h, 5_000);
            }
        }
        Ok(())
    }

    fn start_user_supervisor(&mut self, exe: &Path) -> io::Result<()> {
        let try_spawn = |breakaway: bool| -> io::Result<()> {
            let mut flags = CREATE_NO_WINDOW | DETACHED_PROCESS;
            if breakaway {
                flags |= CREATE_BREAKAWAY_FROM_JOB;
            }
            let mut cmd = rapp_net::proc::command(exe);
            cmd.arg("user")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .creation_flags(flags);
            if let Some(dir) = exe.parent() {
                cmd.current_dir(dir);
            }
            cmd.spawn().map(|_| ())
        };
        match try_spawn(true) {
            Ok(()) => Ok(()),
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => try_spawn(false),
            Err(e) => Err(e),
        }
    }
}

/// Gracefully closes and stops any processes whose executable lives under `dir`, skipping this
/// process and any executable whose lowercase filename appears in `exclude_names` (such as
/// `rapp-term.exe` and `openconsole.exe`, which must survive reinstalls/upgrades per spec §12.1).
pub fn stop_processes_in_dir(dir: &Path, exclude_names: &[&str], wait: Duration) {
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return;
    }
    let _sg = OwnedHandle(snap);

    let mut prefix = dir.to_string_lossy().to_ascii_lowercase();
    if !prefix.ends_with('\\') {
        prefix.push('\\');
    }
    let my_pid = std::process::id();

    let mut pe: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    if unsafe { Process32FirstW(snap, &mut pe) } == 0 {
        return;
    }

    let mut pids = Vec::new();
    loop {
        let pid = pe.th32ProcessID;
        if pid != 0 && pid != my_pid {
            let exe_name = utf16_cstr(&pe.szExeFile).to_ascii_lowercase();
            let excluded = exclude_names
                .iter()
                .any(|ex| ex.eq_ignore_ascii_case(&exe_name));
            if !excluded {
                if let Ok(img) = crate::peer::process_image(pid) {
                    if img
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with(&prefix)
                    {
                        pids.push(pid);
                    }
                }
            }
        }
        if unsafe { Process32NextW(snap, &mut pe) } == 0 {
            break;
        }
    }

    for &pid in &pids {
        let (hwnds, _) = windows_of_pid(pid);
        for hwnd in hwnds {
            unsafe {
                let _ = PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
    }

    let mut sys = WinSystem;
    let deadline = Instant::now() + wait;
    for pid in pids {
        let rem = deadline.saturating_duration_since(Instant::now());
        let _ = sys.stop_pid(pid, rem);
    }
}
