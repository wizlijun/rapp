//! Windows named pipe server with a protected DACL allowing only the current user and SYSTEM.

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED, ERROR_SUCCESS,
    HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo,
    SDDL_REVISION_1, SE_KERNEL_OBJECT,
};
use windows_sys::Win32::Security::{
    GetAce, ACCESS_ALLOWED_ACE, ACE_HEADER, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    PSID, SECURITY_ATTRIBUTES,
};
use windows_sys::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

use crate::proto::{Request, Response};

const MAX_REQUEST_BYTES: usize = 64 * 1024;
const PIPE_BUF_SIZE: u32 = 16 * 1024;
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

fn wide(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in pipe name"));
    }
    w.push(0);
    Ok(w)
}

/// Owned security descriptor allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
struct OwnedSd(PSECURITY_DESCRIPTOR);

impl OwnedSd {
    /// Protected DACL allowing only `user_sid` and Local SYSTEM (`SY` = `S-1-5-18`).
    fn for_user_and_system(user_sid: &str) -> io::Result<Self> {
        let sddl = format!("D:P(A;;GA;;;{user_sid})(A;;GA;;;SY)");
        let w = wide(OsStr::new(&sddl))?;
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `w` is NUL-terminated UTF-16; `sd` receives an OS-allocated descriptor freed via `LocalFree`.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 || sd.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(sd))
    }
}

impl Drop for OwnedSd {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
            unsafe {
                LocalFree(self.0 as HLOCAL);
            }
        }
    }
}

/// A single listening named pipe instance.
pub struct PipeInstance {
    handle: HANDLE,
}

// SAFETY: a Win32 pipe handle can be passed across threads and closed once on drop.
unsafe impl Send for PipeInstance {}

impl PipeInstance {
    pub fn create(name: &str, user_sid: &str) -> io::Result<Self> {
        let w = wide(OsStr::new(name))?;
        let sd = OwnedSd::for_user_and_system(user_sid)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // SAFETY: `w` is NUL-terminated and `sa` points to a valid security descriptor for the call.
        let handle = unsafe {
            CreateNamedPipeW(
                w.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                PIPE_BUF_SIZE,
                PIPE_BUF_SIZE,
                0,
                &sa,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle })
    }

    /// Reads back every allow-ACE SID from this pipe's DACL (for security audit tests).
    pub fn dacl_allow_sids(&self) -> io::Result<Vec<String>> {
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `self.handle` is a valid kernel handle; `sd` is freed with `LocalFree`.
        let code = unsafe {
            GetSecurityInfo(
                self.handle,
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut dacl,
                std::ptr::null_mut(),
                &mut sd,
            )
        };
        if code != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(code as i32));
        }
        let mut sids = Vec::new();
        // SAFETY: `dacl` points inside `sd`, which stays valid until `LocalFree(sd)` below.
        unsafe {
            if !dacl.is_null() {
                let count = (*dacl).AceCount;
                for i in 0..count {
                    let mut ace_ptr: *mut std::ffi::c_void = std::ptr::null_mut();
                    if GetAce(dacl, u32::from(i), &mut ace_ptr) != 0 && !ace_ptr.is_null() {
                        let hdr = &*(ace_ptr as *const ACE_HEADER);
                        if hdr.AceType == ACCESS_ALLOWED_ACE_TYPE {
                            let allowed = &*(ace_ptr as *const ACCESS_ALLOWED_ACE);
                            let sid_ptr = (&allowed.SidStart as *const u32) as PSID;
                            let mut str_sid: *mut u16 = std::ptr::null_mut();
                            if ConvertSidToStringSidW(sid_ptr, &mut str_sid) != 0 && !str_sid.is_null() {
                                let mut n = 0usize;
                                while *str_sid.add(n) != 0 {
                                    n += 1;
                                }
                                sids.push(String::from_utf16_lossy(std::slice::from_raw_parts(str_sid, n)));
                                LocalFree(str_sid as HLOCAL);
                            }
                        }
                    }
                }
            }
            if !sd.is_null() {
                LocalFree(sd as HLOCAL);
            }
        }
        Ok(sids)
    }

    /// Waits for one client connection, serves one JSON request line -> one JSON response line,
    /// then disconnects so the instance can be reused (or dropped).
    pub fn accept_and_serve<F>(&self, mut handle_req: F) -> io::Result<()>
    where
        F: FnMut(Request) -> Response,
    {
        // SAFETY: `self.handle` is a valid named pipe server handle.
        let connected = unsafe { ConnectNamedPipe(self.handle, std::ptr::null_mut()) };
        if connected == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_CONNECTED {
                return Err(io::Error::from_raw_os_error(err as i32));
            }
        }

        let res = self.serve_connected(&mut handle_req);
        // SAFETY: flush & disconnect the client end cleanly regardless of request outcome.
        unsafe {
            FlushFileBuffers(self.handle);
            DisconnectNamedPipe(self.handle);
        }
        res
    }

    fn serve_connected<F>(&self, handle_req: &mut F) -> io::Result<()>
    where
        F: FnMut(Request) -> Response,
    {
        let mut buf = Vec::with_capacity(256);
        let mut byte = [0u8; 1];
        loop {
            let mut n = 0u32;
            // SAFETY: `byte` is valid for 1 byte; `self.handle` is a connected pipe.
            let ok = unsafe {
                ReadFile(self.handle, byte.as_mut_ptr(), 1, &mut n, std::ptr::null_mut())
            };
            if ok == 0 {
                let err = unsafe { GetLastError() };
                if err == ERROR_BROKEN_PIPE {
                    break;
                }
                return Err(io::Error::from_raw_os_error(err as i32));
            }
            if n == 0 || byte[0] == b'\n' {
                break;
            }
            if buf.len() >= MAX_REQUEST_BYTES {
                let resp = Response::err("request too large");
                let _ = write_response(self.handle, &resp);
                return Ok(());
            }
            buf.push(byte[0]);
        }

        if buf.is_empty() {
            // A wake/probe connection that closed without sending a request.
            return Ok(());
        }
        let resp = match serde_json::from_slice::<Request>(&buf) {
            Ok(req) => handle_req(req),
            Err(_) => Response::err("invalid request"),
        };
        write_response(self.handle, &resp)
    }
}

impl Drop for PipeInstance {
    fn drop(&mut self) {
        if !self.handle.is_null() && self.handle != INVALID_HANDLE_VALUE {
            // SAFETY: handle is owned exclusively by this PipeInstance.
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

fn write_response(handle: HANDLE, resp: &Response) -> io::Result<()> {
    let mut line = serde_json::to_vec(resp)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    line.push(b'\n');
    let mut written_total = 0usize;
    while written_total < line.len() {
        let mut n = 0u32;
        let rem = &line[written_total..];
        // SAFETY: `rem` is valid for `rem.len()` bytes; `handle` is connected.
        let ok = unsafe {
            WriteFile(handle, rem.as_ptr(), rem.len() as u32, &mut n, std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "short write on pipe"));
        }
        written_total += n as usize;
    }
    Ok(())
}
