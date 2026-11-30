//! Windows named pipe server with explicit protected DACLs, `FILE_FLAG_FIRST_PIPE_INSTANCE`,
//! `PIPE_REJECT_REMOTE_CLIENTS`, and OS-verified peer identity (`Peer`).

use std::ffi::OsStr;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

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
    FlushFileBuffers, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeInfo, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};

use crate::client;
use crate::peer::{peer_of, Peer};
use crate::proto::{Request, Response};
use crate::settings::valid_sid;

const MAX_REQUEST_BYTES: usize = 64 * 1024;
const PIPE_BUF_SIZE: u32 = 16 * 1024;
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;

/// Who is allowed to connect to a `rapp-svc` named pipe (plan F Task 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    /// System service mode after an owner is set: SYSTEM and the owner SID.
    OwnerAndSystem(String),
    /// System service mode during the claim window: SYSTEM and Interactive Users (`S-1-5-4`).
    SystemAndInteractive,
    /// System service mode when no owner is set and the claim window is closed: SYSTEM only.
    SystemOnly,
    /// User mode: current user SID and SYSTEM.
    User(String),
}

impl Access {
    fn to_sddl(&self) -> io::Result<String> {
        let is_system = rapp_net::win::current_user_sid()
            .ok()
            .is_some_and(|s| s == crate::peer::SYSTEM_SID);
        let owner_prefix = if is_system && !matches!(self, Access::User(_)) {
            "O:SY"
        } else {
            ""
        };
        match self {
            Access::OwnerAndSystem(sid) => {
                if !valid_sid(sid) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid SID for pipe ACL"));
                }
                // Allow owner, SYSTEM, and elevated Administrators (BA; non-elevated admins have BA
                // as deny-only, so only UAC-elevated installers/repair tools match BA).
                Ok(format!("{owner_prefix}D:P(A;;GRGW;;;{sid})(A;;GA;;;SY)(A;;GRGW;;;BA)"))
            }
            Access::User(sid) => {
                if !valid_sid(sid) {
                    return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid SID for pipe ACL"));
                }
                Ok(format!("D:P(A;;GRGW;;;{sid})(A;;GA;;;SY)"))
            }
            Access::SystemAndInteractive => {
                Ok(format!("{owner_prefix}D:P(A;;GA;;;SY)(A;;GRGW;;;BA)(A;;GRGW;;;IU)"))
            }
            Access::SystemOnly => Ok(format!("{owner_prefix}D:P(A;;GA;;;SY)(A;;GRGW;;;BA)")),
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

/// Owned security descriptor allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
struct OwnedSd(PSECURITY_DESCRIPTOR);

impl OwnedSd {
    fn from_access(access: &Access) -> io::Result<Self> {
        let sddl = access.to_sddl()?;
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

/// A single listening named pipe instance (`FILE_FLAG_FIRST_PIPE_INSTANCE | PIPE_REJECT_REMOTE_CLIENTS`).
pub struct PipeInstance {
    handle: HANDLE,
    pipe_mode: u32,
}

// SAFETY: a Win32 pipe handle can be passed across threads and closed once on drop.
unsafe impl Send for PipeInstance {}

impl PipeInstance {
    /// Creates a user-mode pipe allowing only `user_sid` and SYSTEM.
    pub fn create(name: &str, user_sid: &str) -> io::Result<Self> {
        Self::create_with_access(name, &Access::User(user_sid.to_string()))
    }

    /// Creates the exclusive first server instance of `name` with the given `Access` DACL.
    pub fn create_with_access(name: &str, access: &Access) -> io::Result<Self> {
        let w = wide(OsStr::new(name))?;
        let sd = OwnedSd::from_access(access)?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        let pipe_mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
        // SAFETY: `w` is NUL-terminated and `sa` points to a valid security descriptor for the call.
        let handle = unsafe {
            CreateNamedPipeW(
                w.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                pipe_mode,
                1,
                PIPE_BUF_SIZE,
                PIPE_BUF_SIZE,
                0,
                &sa,
            )
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle, pipe_mode })
    }

    /// Returns the raw Win32 handle (for tests and inspection).
    pub fn handle(&self) -> HANDLE {
        self.handle
    }

    /// Returns the `dwPipeMode` flags used to create this instance.
    pub fn pipe_mode(&self) -> u32 {
        self.pipe_mode
    }

    /// Queries `GetNamedPipeInfo` flags for this pipe handle.
    pub fn pipe_info_flags(&self) -> io::Result<u32> {
        let mut flags = 0u32;
        // SAFETY: `self.handle` is a valid named pipe handle.
        let ok = unsafe {
            GetNamedPipeInfo(
                self.handle,
                &mut flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(flags)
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

    /// Waits for one client connection, identifies the peer from the pipe handle, serves one
    /// JSON request line -> one JSON response line, then disconnects.
    pub fn accept_and_serve<F>(&self, mut handle_req: F) -> io::Result<()>
    where
        F: FnMut(&Peer, Request) -> Response,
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
        F: FnMut(&Peer, Request) -> Response,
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
        let peer = match peer_of(self.handle) {
            Ok(p) => p,
            Err(_) => {
                let resp = Response::err("peer identity unavailable");
                let _ = write_response(self.handle, &resp);
                return Ok(());
            }
        };
        let resp = match serde_json::from_slice::<Request>(&buf) {
            Ok(req) => handle_req(&peer, req),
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

/// Cloneable handle that instructs a running `Server` to reopen its pipe with a new `Access` DACL.
#[derive(Clone)]
pub struct ReopenHandle {
    name: String,
    pending: Arc<Mutex<Option<Access>>>,
}

impl ReopenHandle {
    /// Schedules reopening the pipe with `access`. If called from within the request handler,
    /// the server reopens immediately after disconnecting the current client.
    pub fn schedule(&self, access: Access) {
        *self.pending.lock().unwrap() = Some(access);
    }

    /// Schedules reopening and wakes the server if it is currently idle in `ConnectNamedPipe`.
    pub fn reopen_now(&self, access: Access) {
        self.schedule(access);
        client::wake_pipe(&self.name);
    }
}

/// Background named-pipe server created by `serve`.
pub struct Server {
    name: String,
    shutdown: Arc<AtomicBool>,
    pending: Arc<Mutex<Option<Access>>>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    /// Returns a cloneable handle that can reopen the pipe with a tighter `Access` DACL.
    pub fn reopener(&self) -> ReopenHandle {
        ReopenHandle { name: self.name.clone(), pending: self.pending.clone() }
    }

    /// Reopens the listening pipe with a new `Access` DACL (e.g. after `claim-owner`).
    pub fn reopen(&self, access: Access) {
        self.reopener().reopen_now(access);
    }

    /// Stops the server cleanly and waits for its thread to exit.
    pub fn shutdown(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return;
        }
        client::wake_pipe(&self.name);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

/// Serves `name` with `access`, passing OS-verified `&Peer` and parsed `Request` to `handle`.
pub fn serve(
    name: &str,
    access: Access,
    handle: impl Fn(&Peer, Request) -> Response + Send + Sync + 'static,
) -> io::Result<Server> {
    let initial = PipeInstance::create_with_access(name, &access)?;
    let shutdown = Arc::new(AtomicBool::new(false));
    let pending: Arc<Mutex<Option<Access>>> = Arc::new(Mutex::new(None));
    let name_owned = name.to_string();

    let s_stop = shutdown.clone();
    let s_pending = pending.clone();
    let s_name = name_owned.clone();
    let thread = thread::spawn(move || {
        let mut pipe = Some(initial);
        while !s_stop.load(Ordering::SeqCst) {
            if let Some(new_access) = s_pending.lock().unwrap().take() {
                // Drop old handle first so `FILE_FLAG_FIRST_PIPE_INSTANCE` succeeds on reopen.
                pipe = None;
                for _ in 0..20 {
                    match PipeInstance::create_with_access(&s_name, &new_access) {
                        Ok(p) => {
                            pipe = Some(p);
                            break;
                        }
                        Err(_) => thread::sleep(Duration::from_millis(25)),
                    }
                }
            }
            let Some(ref p) = pipe else {
                break;
            };
            if p.accept_and_serve(|peer, req| handle(peer, req)).is_err() {
                if s_stop.load(Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    });

    Ok(Server { name: name_owned, shutdown, pending, thread: Some(thread) })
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
