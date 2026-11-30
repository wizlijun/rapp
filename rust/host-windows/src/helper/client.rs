//! Worker side of the secure-desktop helper pipe (Plan F Tasks 3–5).
//!
//! Creates the pipe FIRST (`D:P(A;;GA;;;{own})(A;;GA;;;SY)`, first instance, reject remote),
//! asks `rapp-svc` for a helper, waits for connection, verifies the connected client is SYSTEM
//! and is the sibling `rapp-host.exe`, maps read-only shared-memory surfaces, and exchanges
//! framed `ToHelper` / `FromHelper` messages using overlapped full-duplex I/O.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rapp_svc_windows::layout::sibling;
use rapp_svc_windows::peer::{pipe_client_sid, process_image, process_sid, SYSTEM_SID};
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
    ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Memory::{
    MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS,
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

use crate::helper::proto::{
    copy_dirty_rects, decode_from_helper, decode_head, encode, FromHelper, ToHelper, HELPER_V,
    KIND_TO_HELPER,
};
use crate::win::d3d::Pixels;
use crate::win::svc;

const HELPER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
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

        let pipe_sid = pipe_client_sid(self.handle.0.cast()).ok();
        verify_helper_peer_with_sid(client_pid, pipe_sid.as_deref(), require_system)?;
        Ok(client_pid)
    }

    fn into_raw(mut self) -> HANDLE {
        let h = self.handle;
        self.handle = INVALID_HANDLE_VALUE;
        h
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
    verify_helper_peer_with_sid(client_pid, None, require_system)
}

fn verify_helper_peer_with_sid(
    client_pid: u32,
    pipe_sid: Option<&str>,
    require_system: bool,
) -> io::Result<()> {
    let sid = match pipe_sid {
        Some(s) => s.to_string(),
        None => process_sid(client_pid)?,
    };
    if require_system && sid != SYSTEM_SID {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "secure-helper is not running as SYSTEM",
        ));
    }
    match process_image(client_pid) {
        Ok(img) => {
            let cur = std::env::current_exe()?;
            let expected: PathBuf = if require_system { sibling(&cur, "rapp-host") } else { cur };
            if !img
                .to_string_lossy()
                .eq_ignore_ascii_case(&expected.to_string_lossy())
            {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "secure-helper image path mismatch",
                ));
            }
        }
        Err(e)
            if require_system
                && sid == SYSTEM_SID
                && e.kind() == io::ErrorKind::PermissionDenied =>
        {
            // Ordinary-user `rapp-host.exe` cannot `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)`
            // on a `LocalSystem` helper process; the kernel-verified pipe client SID (`S-1-5-18`)
            // on our 128-bit random pipe name already proves it is the SYSTEM helper.
        }
        Err(e) => return Err(e),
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

fn read_exact_ov(pipe: HANDLE, mut dst: &mut [u8]) -> io::Result<()> {
    let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|e| io::Error::other(format!("CreateEventW: {e}")))?;
    while !dst.is_empty() {
        let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
        let mut got = 0u32;
        let res = unsafe { ReadFile(pipe, Some(dst), Some(&mut got), Some(&mut ov)) };
        let n = match res {
            Ok(()) => got as usize,
            Err(_) => {
                if unsafe { GetLastError() } == ERROR_IO_PENDING {
                    let w = unsafe { WaitForSingleObject(event, u32::MAX) };
                    if w != WAIT_OBJECT_0 {
                        unsafe {
                            let _ = CloseHandle(event);
                        }
                        return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe read wait failed"));
                    }
                    let mut tr = 0u32;
                    if let Err(e) = unsafe { GetOverlappedResult(pipe, &ov, &mut tr, false) } {
                        unsafe {
                            let _ = CloseHandle(event);
                        }
                        return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
                    }
                    tr as usize
                } else {
                    unsafe {
                        let _ = CloseHandle(event);
                    }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe read closed"));
                }
            }
        };
        if n == 0 {
            unsafe {
                let _ = CloseHandle(event);
            }
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "pipe eof"));
        }
        dst = &mut dst[n..];
    }
    unsafe {
        let _ = CloseHandle(event);
    }
    Ok(())
}

fn write_all_ov(pipe: HANDLE, mut src: &[u8]) -> io::Result<()> {
    let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map_err(|e| io::Error::other(format!("CreateEventW: {e}")))?;
    while !src.is_empty() {
        let mut ov = OVERLAPPED { hEvent: event, ..Default::default() };
        let mut wrote = 0u32;
        let res = unsafe { WriteFile(pipe, Some(src), Some(&mut wrote), Some(&mut ov)) };
        let n = match res {
            Ok(()) => wrote as usize,
            Err(_) => {
                if unsafe { GetLastError() } == ERROR_IO_PENDING {
                    let w = unsafe { WaitForSingleObject(event, u32::MAX) };
                    if w != WAIT_OBJECT_0 {
                        unsafe {
                            let _ = CloseHandle(event);
                        }
                        return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe write wait failed"));
                    }
                    let mut tr = 0u32;
                    if let Err(e) = unsafe { GetOverlappedResult(pipe, &ov, &mut tr, false) } {
                        unsafe {
                            let _ = CloseHandle(event);
                        }
                        return Err(io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()));
                    }
                    tr as usize
                } else {
                    unsafe {
                        let _ = CloseHandle(event);
                    }
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe write closed"));
                }
            }
        };
        if n == 0 {
            unsafe {
                let _ = CloseHandle(event);
            }
            return Err(io::Error::new(io::ErrorKind::WriteZero, "pipe short write"));
        }
        src = &src[n..];
    }
    unsafe {
        let _ = CloseHandle(event);
    }
    Ok(())
}

/// Read-only view of a shared memory section duplicated into this worker by the helper.
struct MappedSurface {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    bytes: usize,
    width: usize,
    height: usize,
    stride: usize,
}

// SAFETY: read-only memory view accessed only under `SharedState` mutex.
unsafe impl Send for MappedSurface {}

impl MappedSurface {
    fn map(handle_u64: u64, bytes: u64, width: u32, height: u32, stride: u32) -> io::Result<Self> {
        let h = HANDLE(handle_u64 as *mut c_void);
        let bytes = bytes as usize;
        let view = unsafe { MapViewOfFile(h, FILE_MAP_READ, 0, 0, bytes) };
        if view.Value.is_null() {
            unsafe {
                let _ = CloseHandle(h);
            }
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            handle: h,
            view,
            bytes,
            width: width as usize,
            height: height as usize,
            stride: stride as usize,
        })
    }

    fn as_slice(&self) -> &[u8] {
        // SAFETY: `self.view.Value` is mapped read-only for `self.bytes` bytes.
        unsafe { std::slice::from_raw_parts(self.view.Value.cast::<u8>(), self.bytes) }
    }
}

impl Drop for MappedSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.view.Value.is_null() {
                let _ = UnmapViewOfFile(self.view);
            }
            if !self.handle.is_invalid() {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

struct DisplaySlot {
    surface: Option<MappedSurface>,
    pixels: Option<Pixels>,
    seq: u64,
    gone: bool,
}

struct ClientState {
    ready: bool,
    desktop: String,
    displays: HashMap<u32, DisplaySlot>,
    last_error: Option<String>,
}

/// Live duplex connection to `rapp-host secure-helper`.
pub struct HelperClient {
    pipe: usize,
    write_lock: Mutex<()>,
    alive: AtomicBool,
    closed: AtomicBool,
    state: Mutex<ClientState>,
    cv: Condvar,
    reader: Mutex<Option<JoinHandle<()>>>,
}

impl HelperClient {
    /// Connects to `rapp-svc`, starts `secure-helper`, verifies it is SYSTEM + sibling `rapp-host.exe`,
    /// completes the `Hello`/`Ready` handshake, and returns a live `HelperClient`.
    pub fn connect_system() -> io::Result<Arc<Self>> {
        let (pipe, _pid) = request_and_accept_helper()?;
        Self::from_connected_pipe(pipe, true)
    }

    /// Wraps an already-connected `HelperPipe` (used by `connect_system` and ordinary-user tests).
    pub fn from_connected_pipe(pipe: HelperPipe, auto_ack: bool) -> io::Result<Arc<Self>> {
        let raw = pipe.into_raw();
        let client = Arc::new(Self {
            pipe: raw.0 as usize,
            write_lock: Mutex::new(()),
            alive: AtomicBool::new(true),
            closed: AtomicBool::new(false),
            state: Mutex::new(ClientState {
                ready: false,
                desktop: "Default".to_string(),
                displays: HashMap::new(),
                last_error: None,
            }),
            cv: Condvar::new(),
            reader: Mutex::new(None),
        });

        let c_read = client.clone();
        let handle = thread::Builder::new()
            .name("rapp-helper-client".into())
            .spawn(move || c_read.reader_loop(auto_ack))
            .map_err(|e| io::Error::other(format!("spawn reader: {e}")))?;
        *client.reader.lock().unwrap() = Some(handle);

        // Handshake: send Hello and wait for Ready.
        client.send(&ToHelper::Hello { v: HELPER_V })?;
        let deadline = Instant::now() + HELLO_TIMEOUT;
        let mut st = client.state.lock().unwrap();
        while !st.ready && client.alive.load(Ordering::SeqCst) {
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                drop(st);
                client.close();
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "timed out waiting for helper Ready",
                ));
            }
            let (guard, _) = client.cv.wait_timeout(st, rem).unwrap();
            st = guard;
        }
        if !st.ready {
            let err = st.last_error.clone().unwrap_or_else(|| "helper closed before Ready".into());
            drop(st);
            client.close();
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, err));
        }
        drop(st);
        Ok(client)
    }

    fn raw_handle(&self) -> HANDLE {
        HANDLE(self.pipe as *mut c_void)
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    /// Last desktop name reported by the helper (`"Default"`, `"Winlogon"`, etc.).
    pub fn desktop(&self) -> String {
        self.state.lock().unwrap().desktop.clone()
    }

    /// True when the helper reports an active input desktop other than `"Default"`.
    pub fn is_secure_desktop(&self) -> bool {
        !self.state.lock().unwrap().desktop.eq_ignore_ascii_case("Default")
    }

    /// Sends one `ToHelper` message over the pipe. Sensitive text buffers are zeroed after send.
    pub fn send(&self, msg: &ToHelper) -> io::Result<()> {
        if !self.alive.load(Ordering::SeqCst) {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "helper disconnected"));
        }
        let mut bytes = encode(KIND_TO_HELPER, msg);
        let _guard = self.write_lock.lock().unwrap();
        let res = if self.alive.load(Ordering::SeqCst) {
            write_all_ov(self.raw_handle(), &bytes)
        } else {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "helper disconnected"))
        };
        if matches!(msg, ToHelper::Text { .. }) {
            bytes.fill(0);
        }
        if res.is_err() {
            self.alive.store(false, Ordering::SeqCst);
            self.cv.notify_all();
        }
        res
    }

    /// Sends `ToHelper::Ack` (used automatically when `auto_ack` is true, or manually in tests).
    pub fn ack(&self, display: u32, seq: u64) -> io::Result<()> {
        self.send(&ToHelper::Ack { display, seq })
    }

    /// Starts or stops helper capture for `display`.
    pub fn set_capture(&self, display: u32, on: bool) -> io::Result<()> {
        if on {
            let mut st = self.state.lock().unwrap();
            if let Some(slot) = st.displays.get_mut(&display) {
                slot.gone = false;
            }
        }
        self.send(&ToHelper::Capture { display, on })
    }

    /// Waits up to `wait` for a frame newer than `after_seq` on `display`.
    pub fn wait_frame(
        &self,
        display: u32,
        after_seq: u64,
        wait: Duration,
    ) -> Result<Option<(u64, Pixels)>, String> {
        let deadline = Instant::now() + wait;
        let mut st = self.state.lock().unwrap();
        loop {
            if let Some(slot) = st.displays.get(&display) {
                if slot.gone {
                    return Err("display gone".into());
                }
                if slot.seq > after_seq {
                    if let Some(ref px) = slot.pixels {
                        return Ok(Some((slot.seq, px.clone())));
                    }
                }
            }
            if !self.alive.load(Ordering::SeqCst) {
                return Err("helper disconnected".into());
            }
            let rem = deadline.saturating_duration_since(Instant::now());
            if rem.is_zero() {
                return Ok(None);
            }
            let (guard, _) = self.cv.wait_timeout(st, rem).unwrap();
            st = guard;
        }
    }

    /// Returns the latest received sequence number for `display` (0 if none yet).
    pub fn latest_seq(&self, display: u32) -> u64 {
        self.state
            .lock()
            .unwrap()
            .displays
            .get(&display)
            .map_or(0, |s| s.seq)
    }

    /// Closes the pipe handle, signaling EOF to `secure-helper` so it exits 0.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::SeqCst) {
            return;
        }
        self.alive.store(false, Ordering::SeqCst);
        let h = self.raw_handle();
        unsafe {
            let _ = CancelIoEx(h, None);
            let _ = CloseHandle(h);
        }
        self.cv.notify_all();
        if let Some(t) = self.reader.lock().unwrap().take() {
            if t.thread().id() != thread::current().id() {
                let _ = t.join();
            }
        }
    }

    fn reader_loop(&self, auto_ack: bool) {
        let h = self.raw_handle();
        let mut head = [0u8; 5];
        loop {
            if read_exact_ov(h, &mut head).is_err() {
                break;
            }
            let Some((kind, len)) = decode_head(&head) else {
                break;
            };
            let mut payload = vec![0u8; len];
            if len > 0 && read_exact_ov(h, &mut payload).is_err() {
                break;
            }
            let Ok(msg) = decode_from_helper(kind, &payload) else {
                break;
            };
            let mut ack_to_send: Option<(u32, u64)> = None;
            {
                let mut st = self.state.lock().unwrap();
                match msg {
                    FromHelper::Ready { v, desktop } => {
                        if v == HELPER_V {
                            st.ready = true;
                            st.desktop = desktop;
                        } else {
                            st.last_error = Some(format!("version mismatch {v}"));
                            break;
                        }
                    }
                    FromHelper::Desktop { name } => {
                        st.desktop = name;
                    }
                    FromHelper::Surface { display, handle, bytes, width, height, stride } => {
                        if let Ok(surf) = MappedSurface::map(handle, bytes, width, height, stride) {
                            let slot = st.displays.entry(display).or_insert(DisplaySlot {
                                surface: None,
                                pixels: None,
                                seq: 0,
                                gone: false,
                            });
                            slot.pixels = Some(Pixels {
                                bgra: vec![0u8; (stride as usize) * (height as usize)],
                                width: width as usize,
                                height: height as usize,
                                stride: stride as usize,
                            });
                            slot.surface = Some(surf);
                            slot.gone = false;
                        }
                    }
                    FromHelper::Frame { display, seq, dirty } => {
                        if let Some(slot) = st.displays.get_mut(&display) {
                            if let (Some(surf), Some(px)) =
                                (slot.surface.as_ref(), slot.pixels.as_mut())
                            {
                                copy_dirty_rects(
                                    &mut px.bgra,
                                    px.stride,
                                    surf.as_slice(),
                                    surf.stride,
                                    surf.width,
                                    surf.height,
                                    &dirty,
                                );
                                slot.seq = seq;
                                if auto_ack {
                                    ack_to_send = Some((display, seq));
                                }
                            }
                        }
                    }
                    FromHelper::Gone { display } => {
                        if let Some(slot) = st.displays.get_mut(&display) {
                            slot.surface = None;
                            slot.gone = true;
                        }
                    }
                    FromHelper::Error { text } => {
                        st.last_error = Some(text);
                    }
                }
                self.cv.notify_all();
            }
            if let Some((disp, seq)) = ack_to_send {
                let _ = self.ack(disp, seq);
            }
        }
        self.alive.store(false, Ordering::SeqCst);
        self.cv.notify_all();
    }
}

impl Drop for HelperClient {
    fn drop(&mut self) {
        self.close();
    }
}

type HelperConnector = Arc<dyn Fn() -> io::Result<Arc<HelperClient>> + Send + Sync>;

/// Shared, lazily-reconnected handle to the session's `HelperClient`.
///
/// Production system mode uses `HelperSlot::system()`, while tests inject a deterministic
/// connector via `HelperSlot::with_connector(...)`.
pub struct HelperSlot {
    inner: Mutex<Option<Arc<HelperClient>>>,
    connect: HelperConnector,
}

impl HelperSlot {
    /// Production system-mode slot that asks `rapp-svc` to start `secure-helper`.
    pub fn system() -> Self {
        Self {
            inner: Mutex::new(None),
            connect: Arc::new(HelperClient::connect_system),
        }
    }

    /// Custom slot with an explicit connector (for tests with fake or test-mode helpers).
    pub fn with_connector<F>(f: F) -> Self
    where
        F: Fn() -> io::Result<Arc<HelperClient>> + Send + Sync + 'static,
    {
        Self { inner: Mutex::new(None), connect: Arc::new(f) }
    }

    /// Pre-populated slot backed by an already-connected `HelperClient` that never reconnects.
    pub fn fixed(client: Arc<HelperClient>) -> Self {
        Self {
            inner: Mutex::new(Some(client)),
            connect: Arc::new(|| Err(io::Error::new(io::ErrorKind::NotConnected, "helper unavailable"))),
        }
    }

    /// Returns the currently connected helper if alive (never attempts to reconnect).
    pub fn get(&self) -> Option<Arc<HelperClient>> {
        let mut guard = self.inner.lock().unwrap();
        if let Some(ref c) = *guard {
            if c.is_alive() {
                return Some(c.clone());
            }
            *guard = None;
        }
        None
    }

    /// Returns the current live helper, or tries the connector once if none is connected.
    pub fn get_or_connect(&self) -> Option<Arc<HelperClient>> {
        if let Some(c) = self.get() {
            return Some(c);
        }
        let fresh = (self.connect)().ok()?;
        let mut guard = self.inner.lock().unwrap();
        *guard = Some(fresh.clone());
        Some(fresh)
    }

    /// True if a live helper is currently connected.
    pub fn is_connected(&self) -> bool {
        self.get().is_some()
    }

    /// True if a live helper is connected and reports a non-Default input desktop.
    pub fn is_secure_desktop(&self) -> bool {
        self.get().is_some_and(|c| c.is_secure_desktop())
    }
}
