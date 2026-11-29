//! Worker side of the secure-desktop helper pipe (Plan F Tasks 3–4).
//!
//! Creates the pipe FIRST (`D:P(A;;GA;;;{own})(A;;GA;;;SY)`, first instance, reject remote),
//! asks `rapp-svc` for a helper, waits for connection, and verifies the connected client is
//! SYSTEM and is the sibling `rapp-host.exe` before using it.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;

use rapp_svc_windows::layout::sibling;
use rapp_svc_windows::peer::{process_image, process_sid, SYSTEM_SID};
use rapp_svc_windows::proto::Request;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcessId, WaitForSingleObject,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

use crate::win::svc;

const HELPER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const PIPE_BUF_SIZE: u32 = 64 * 1024;

fn wide_null(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in pipe name"));
    }
    w.push(0);
    Ok(w)
}

/// Generates a valid helper pipe name: `\\.\pipe\rapp-helper.<session>.<pid>.<32 lowercase hex>`.
pub fn make_helper_pipe_name() -> io::Result<String> {
    let pid = unsafe { GetCurrentProcessId() };
    let mut session = 0u32;
    unsafe { ProcessIdToSessionId(pid, &mut session) }
        .map_err(|e| io::Error::other(format!("ProcessIdToSessionId: {e}")))?;
    let rand_hex = rapp_net::crypto::random_hex(16);
    Ok(format!(r"\\.\pipe\rapp-helper.{session}.{pid}.{rand_hex}"))
}

/// Owned listening pipe handle created by the worker for the secure-desktop helper.
pub struct HelperPipe {
    pub(crate) handle: HANDLE,
    pub(crate) name: String,
}

// SAFETY: Win32 named-pipe handle can move between threads and is closed once on drop.
unsafe impl Send for HelperPipe {}

impl HelperPipe {
    /// Creates the worker-side helper named pipe with DACL allowing only own user and SYSTEM,
    /// `FILE_FLAG_FIRST_PIPE_INSTANCE`, and `PIPE_REJECT_REMOTE_CLIENTS`.
    pub fn create(name: &str) -> io::Result<Self> {
        let my_sid = rapp_net::win::current_user_sid()?;
        let sddl = format!("D:P(A;;GA;;;{my_sid})(A;;GA;;;SY)");
        let sddl_w = wide_null(OsStr::new(&sddl))?;
        let mut sd = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl_w.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .map_err(|e| io::Error::other(format!("SDDL: {e}")))?;
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let name_w = wide_null(OsStr::new(name))?;
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name_w.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUF_SIZE,
                PIPE_BUF_SIZE,
                0,
                Some(&sa),
            )
        };
        unsafe {
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, name: name.to_string() })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Waits up to `timeout` for the helper to connect and verifies its identity:
    /// SYSTEM SID + sibling `rapp-host.exe` (unless `require_system == false` in test builds).
    pub fn accept_and_verify(&self, timeout: Duration, require_system: bool) -> io::Result<u32> {
        let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
            .map_err(|e| io::Error::other(format!("CreateEventW: {e}")))?;
        let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };

        let connected = unsafe { ConnectNamedPipe(self.handle, Some(&mut ov)) };
        if let Err(err) = connected {
            let code = unsafe { GetLastError() };
            if code == ERROR_IO_PENDING {
                let wait_ms = timeout.as_millis().min(u32::MAX as u128) as u32;
                let w = unsafe { WaitForSingleObject(event, wait_ms) };
                if w != WAIT_OBJECT_0 {
                    unsafe {
                        let _ = CancelIoEx(self.handle, Some(&ov));
                        let _ = CloseHandle(event);
                    }
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "timed out waiting for secure-helper",
                    ));
                }
                let mut transferred = 0u32;
                let res = unsafe { GetOverlappedResult(self.handle, &ov, &mut transferred, false) };
                unsafe {
                    let _ = CloseHandle(event);
                }
                if let Err(e) = res {
                    return Err(io::Error::other(format!("ConnectNamedPipe overlapped: {e}")));
                }
            } else if code != ERROR_PIPE_CONNECTED {
                unsafe {
                    let _ = CloseHandle(event);
                }
                return Err(io::Error::other(format!("ConnectNamedPipe: {err}")));
            } else {
                unsafe {
                    let _ = CloseHandle(event);
                }
            }
        } else {
            unsafe {
                let _ = CloseHandle(event);
            }
        }

        let mut client_pid = 0u32;
        unsafe { GetNamedPipeClientProcessId(self.handle, &mut client_pid) }
            .map_err(|e| io::Error::other(format!("GetNamedPipeClientProcessId: {e}")))?;

        verify_helper_peer(client_pid, require_system)?;
        Ok(client_pid)
    }
}

impl Drop for HelperPipe {
    fn drop(&mut self) {
        if !self.handle.is_invalid() && self.handle != INVALID_HANDLE_VALUE {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

/// Verifies that the connected helper process is SYSTEM and is the sibling `rapp-host.exe`.
pub fn verify_helper_peer(client_pid: u32, require_system: bool) -> io::Result<()> {
    let sid = process_sid(client_pid)?;
    if require_system && sid != SYSTEM_SID {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "secure-helper is not running as SYSTEM",
        ));
    }
    let img = process_image(client_pid)?;
    let cur = std::env::current_exe()?;
    let expected: PathBuf = if require_system {
        sibling(&cur, "rapp-host")
    } else {
        // In test-mode builds, the test binary itself may act as the helper.
        cur
    };
    if !img
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected.to_string_lossy())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "secure-helper image path mismatch",
        ));
    }
    Ok(())
}

/// Creates the helper pipe first, asks `rapp-svc` to start `secure-helper`, and verifies the
/// connecting helper process is SYSTEM + sibling `rapp-host.exe`.
pub fn request_and_accept_helper() -> io::Result<(HelperPipe, u32)> {
    let pipe_name = make_helper_pipe_name()?;
    let pipe = HelperPipe::create(&pipe_name)?;
    let resp = svc::ask(&Request::Helper { pipe: pipe_name })
        .map_err(|e| io::Error::other(format!("rapp-svc helper request: {e}")))?;
    if !resp.ok {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            resp.error.unwrap_or_else(|| "helper refused".into()),
        ));
    }
    let pid = pipe.accept_and_verify(HELPER_CONNECT_TIMEOUT, true)?;
    Ok((pipe, pid))
}
