//! `rapp-host secure-helper`: pipe shell around local capture (`win::dda`), input (`win::input`),
//! and the four window operations (`win::windows`), using a shared memory section for pixels
//! (Plan F Task 4, Probe S1).
//!
//! Boundary invariant (§18.2 #9): this module performs NO filesystem, network, or process
//! operations — it only connects to the named pipe given by `--pipe`, verifies the worker peer,
//! follows the input desktop, and delegates to the existing local platform primitives.

use std::collections::HashMap;
use std::ffi::{c_void, OsStr};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use rapp_host_core::geometry::{Point, Size};
use rapp_host_core::platform::InputOps;
use rapp_host_core::protocol::{MouseButton, MouseKind};
use rapp_net::log::{Log, Lvl};
use rapp_svc_windows::layout::sibling;
use rapp_svc_windows::peer::{process_image, SYSTEM_SID};
use serde_json::json;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_HANDLE_OPTIONS, ERROR_IO_PENDING,
    GENERIC_READ, GENERIC_WRITE, HANDLE, HWND, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, ReadFile, WriteFile, FILE_ATTRIBUTE_NORMAL, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
    OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Memory::{
    CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE,
    MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE,
};
use windows::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, SetThreadDesktop,
    DESKTOP_ACCESS_FLAGS, DESKTOP_CONTROL_FLAGS, UOI_NAME,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetCurrentProcessId, OpenProcess, WaitForSingleObject,
    PROCESS_DUP_HANDLE,
};
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};

use crate::helper::proto::{
    copy_dirty_rects, decode_head, decode_to_helper, encode, FromHelper, ToHelper, WindowOp,
    HELPER_V, KIND_FROM_HELPER,
};
use crate::win::d3d::Pixels;
use crate::win::dda::{Lost, ScreenSource};
use crate::win::displays::utf16_slice_to_string;
use crate::win::input::WinInputOps;
use crate::win::windows::{bring_to_front, close_window, move_window_to, resize_window};

const DESKTOP_GENERIC_ALL: u32 = 0x1000_0000;
const MAC_KEY_A: u16 = 0x00;
const MAC_KEY_SPACE: u16 = 0x31;
const MAC_KEY_BACKSPACE: u16 = 0x33;
const MAC_KEY_LCTRL: u16 = 0x3B;

/// Dismisses the Windows 11 / Server 2022 lock-screen curtain (`LockApp.exe`) and prepares a
/// clean, focused password/PIN field in `LogonUI.exe` before password injection:
/// 1. Wakes a sleeping display with a net-zero mouse nudge.
/// 2. Taps `Space` — unlike bare modifier keys (`Left Shift`), `Space` reliably lifts the
///    Windows 11 lock-screen curtain (and also dismisses an "Incorrect password -> OK" dialog).
/// 3. Waits for the curtain animation to finish and `LogonUI` to focus the credential box.
/// 4. Sends `Ctrl+A` then `Backspace` so if the credential box was ALREADY focused (making
///    `Space` type a space character, or leaving prior partial text), the box is completely
///    cleared before `ToHelper::Text` arrives.
fn wake_lock_screen(
    mut follow_desktop: impl FnMut(),
    mut wake_display: impl FnMut(),
    mut key: impl FnMut(u16, u64, bool),
    mut sleep: impl FnMut(Duration),
) {
    follow_desktop();
    wake_display();
    sleep(Duration::from_millis(80));
    follow_desktop();

    // Lift the Windows 11 lock-screen curtain (or press a focused error OK button).
    key(MAC_KEY_SPACE, 0, true);
    key(MAC_KEY_SPACE, 0, false);

    // Wait for curtain slide-up + LogonUI credential focus (overlaps host-core's 1.0s WAKE_WAIT).
    sleep(Duration::from_millis(650));
    follow_desktop();

    // Clear the credential field in case it was already revealed and received the Space above.
    key(MAC_KEY_LCTRL, 0, true);
    key(MAC_KEY_A, crate::keymap::FLAG_CTRL, true);
    key(MAC_KEY_A, crate::keymap::FLAG_CTRL, false);
    key(MAC_KEY_LCTRL, 0, false);
    key(MAC_KEY_BACKSPACE, 0, true);
    key(MAC_KEY_BACKSPACE, 0, false);
    sleep(Duration::from_millis(120));
}

fn wide_null(s: &OsStr) -> io::Result<Vec<u16>> {
    let mut w: Vec<u16> = s.encode_wide().collect();
    if w.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "NUL in pipe name"));
    }
    w.push(0);
    Ok(w)
}

fn system_log_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("rapp").join("logs")
}

/// Switches the calling thread onto the active input desktop and returns its name.
pub(crate) fn follow_input_desktop() -> Option<String> {
    let hdesk = unsafe {
        OpenInputDesktop(
            DESKTOP_CONTROL_FLAGS(0),
            false,
            DESKTOP_ACCESS_FLAGS(DESKTOP_GENERIC_ALL),
        )
    }
    .ok()?;
    let mut buf = [0u16; 128];
    let mut needed = 0u32;
    let name = if unsafe {
        GetUserObjectInformationW(
            HANDLE(hdesk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            (buf.len() * 2) as u32,
            Some(&mut needed),
        )
        .is_ok()
    } {
        utf16_slice_to_string(&buf)
    } else {
        "Default".to_string()
    };
    let _ = unsafe { SetThreadDesktop(hdesk) };
    let _ = unsafe { CloseDesktop(hdesk) };
    Some(name)
}

fn read_exact_overlapped(pipe: HANDLE, mut dst: &mut [u8]) -> io::Result<()> {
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

fn write_all_overlapped(pipe: HANDLE, mut src: &[u8]) -> io::Result<()> {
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

/// Shared memory surface created by the helper and duplicated read-only into the worker.
struct SharedSurface {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    bytes: usize,
    width: u32,
    height: u32,
    stride: u32,
    remote_handle: u64,
}

impl SharedSurface {
    fn create(worker_proc: HANDLE, width: u32, height: u32, stride: u32) -> io::Result<Self> {
        let bytes = (stride as usize)
            .checked_mul(height as usize)
            .filter(|&b| b > 0)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid surface size"))?;
        let size_u64 = bytes as u64;
        let hi = (size_u64 >> 32) as u32;
        let lo = (size_u64 & 0xFFFF_FFFF) as u32;

        let mapping = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                hi,
                lo,
                PCWSTR::null(),
            )
        }
        .map_err(|e| io::Error::other(format!("CreateFileMappingW: {e}")))?;

        let view = unsafe { MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, bytes) };
        if view.Value.is_null() {
            unsafe {
                let _ = CloseHandle(mapping);
            }
            return Err(io::Error::last_os_error());
        }

        // Duplicate read-only handle into the worker process (Plan F Decision 2).
        let mut remote = HANDLE::default();
        let dup_ok = unsafe {
            DuplicateHandle(
                GetCurrentProcess(),
                mapping,
                worker_proc,
                &mut remote,
                FILE_MAP_READ.0,
                false,
                DUPLICATE_HANDLE_OPTIONS(0),
            )
        };
        if let Err(e) = dup_ok {
            unsafe {
                let _ = UnmapViewOfFile(view);
                let _ = CloseHandle(mapping);
            }
            return Err(io::Error::other(format!("DuplicateHandle surface: {e}")));
        }

        Ok(Self {
            mapping,
            view,
            bytes,
            width,
            height,
            stride,
            remote_handle: remote.0 as u64,
        })
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: `self.view.Value` is mapped read-write for `self.bytes` bytes.
        unsafe { std::slice::from_raw_parts_mut(self.view.Value.cast::<u8>(), self.bytes) }
    }
}

impl Drop for SharedSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.view.Value.is_null() {
                let _ = UnmapViewOfFile(self.view);
            }
            if !self.mapping.is_invalid() {
                let _ = CloseHandle(self.mapping);
            }
        }
    }
}

/// One captured frame together with its dirty rectangles `[x, y, w, h]`.
pub type FeedFrame = (Pixels, Vec<[u32; 4]>);

/// Pluggable capture feed so production uses `win::dda::ScreenSource` and tests can inject
/// deterministic frames with explicit dirty rectangles over the real pipe and shared section.
pub trait FrameFeed: Send {
    fn open(&mut self, display: u32) -> Result<(), String>;
    fn close(&mut self, display: u32);
    /// Polls for a new frame on `display`, returning `Ok(Some((pixels, dirty_rects)))`.
    fn poll(&mut self, display: u32) -> Result<Option<FeedFrame>, Lost>;
}

struct DdaFeed {
    sources: HashMap<u32, ScreenSource>,
}

impl DdaFeed {
    fn new() -> Self {
        Self { sources: HashMap::new() }
    }
}

impl FrameFeed for DdaFeed {
    fn open(&mut self, display: u32) -> Result<(), String> {
        let _ = follow_input_desktop();
        let src = ScreenSource::open(display)?;
        self.sources.insert(display, src);
        Ok(())
    }

    fn close(&mut self, display: u32) {
        self.sources.remove(&display);
    }

    fn poll(&mut self, display: u32) -> Result<Option<FeedFrame>, Lost> {
        let Some(src) = self.sources.get_mut(&display) else {
            return Ok(None);
        };
        match src.next(Duration::from_millis(10)) {
            Ok(Some(px)) => {
                let dirty = vec![[0, 0, px.width as u32, px.height as u32]];
                Ok(Some((px.clone(), dirty)))
            }
            Ok(None) => Ok(None),
            Err(Lost::Rebuild) => {
                let _ = follow_input_desktop();
                self.sources.remove(&display);
                match ScreenSource::open(display) {
                    Ok(rebuilt) => {
                        self.sources.insert(display, rebuilt);
                        Ok(None)
                    }
                    Err(e) => Err(Lost::Gone(e)),
                }
            }
            Err(Lost::Gone(r)) => Err(Lost::Gone(r)),
        }
    }
}

struct DisplayState {
    surface: Option<SharedSurface>,
    seq: u64,
    pending_ack: bool,
}

fn verify_worker_server(pipe: HANDLE, require_system: bool) -> io::Result<u32> {
    let mut server_pid = 0u32;
    unsafe { GetNamedPipeServerProcessId(pipe, &mut server_pid) }
        .map_err(|e| io::Error::other(format!("GetNamedPipeServerProcessId: {e}")))?;

    let my_pid = unsafe { GetCurrentProcessId() };
    let mut my_sess = 0u32;
    let mut srv_sess = 0u32;
    unsafe { ProcessIdToSessionId(my_pid, &mut my_sess) }
        .map_err(|e| io::Error::other(format!("ProcessIdToSessionId(self): {e}")))?;
    unsafe { ProcessIdToSessionId(server_pid, &mut srv_sess) }
        .map_err(|e| io::Error::other(format!("ProcessIdToSessionId(server): {e}")))?;
    if my_sess != srv_sess {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "worker is in a different login session",
        ));
    }

    let img = process_image(server_pid)?;
    let cur = std::env::current_exe()?;
    let expected = if require_system { sibling(&cur, "rapp-host") } else { cur };
    if !img
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected.to_string_lossy())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "pipe server image is not sibling rapp-host.exe",
        ));
    }
    Ok(server_pid)
}

fn mouse_kind_from_u8(v: u8) -> MouseKind {
    match v {
        0 => MouseKind::Move,
        1 => MouseKind::Down,
        2 => MouseKind::Up,
        _ => MouseKind::Drag,
    }
}

fn mouse_button_from_u8(v: u8) -> MouseButton {
    match v {
        1 => MouseButton::Right,
        _ => MouseButton::Left,
    }
}

/// Runs the helper server loop connected to `pipe_name` using `feed`.
/// When `require_system` is true, refuses to run unless current user SID is `S-1-5-18` (returns 2).
pub fn run_with_feed(
    pipe_name: &str,
    require_system: bool,
    mut feed: Box<dyn FrameFeed>,
    log: Log,
) -> i32 {
    if require_system {
        let sid = rapp_net::win::current_user_sid().unwrap_or_default();
        if sid != SYSTEM_SID {
            eprintln!("rapp-host secure-helper: requires SYSTEM");
            return 2;
        }
    }

    let Ok(w) = wide_null(OsStr::new(pipe_name)) else {
        return 1;
    };
    let pipe = match unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            (GENERIC_READ | GENERIC_WRITE).0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL
                | FILE_FLAG_OVERLAPPED
                | SECURITY_SQOS_PRESENT
                | SECURITY_IDENTIFICATION,
            None,
        )
    } {
        Ok(h) if !h.is_invalid() && h != INVALID_HANDLE_VALUE => h,
        _ => return 1,
    };

    let worker_pid = match verify_worker_server(pipe, require_system) {
        Ok(pid) => pid,
        Err(e) => {
            log.event(Lvl::Warn, "helper_peer_rejected", json!({"error": e.to_string()}));
            unsafe {
                let _ = CloseHandle(pipe);
            }
            return 2;
        }
    };

    let worker_proc = match unsafe { OpenProcess(PROCESS_DUP_HANDLE, false, worker_pid) } {
        Ok(h) => h,
        Err(_) => {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            return 1;
        }
    };

    let (cmd_tx, cmd_rx): (Sender<ToHelper>, Receiver<ToHelper>) = mpsc::channel();
    let pipe_raw = pipe.0 as usize;
    let reader = thread::spawn(move || {
        let h = HANDLE(pipe_raw as *mut c_void);
        let mut head = [0u8; 5];
        loop {
            if read_exact_overlapped(h, &mut head).is_err() {
                break;
            }
            let Some((kind, len)) = decode_head(&head) else {
                break;
            };
            let mut payload = vec![0u8; len];
            if len > 0 && read_exact_overlapped(h, &mut payload).is_err() {
                break;
            }
            let Ok(msg) = decode_to_helper(kind, &payload) else {
                break;
            };
            // Wipe payload buffer immediately so typed text / unlock passwords do not linger.
            payload.fill(0);
            if cmd_tx.send(msg).is_err() {
                break;
            }
        }
    });

    let send = |msg: &FromHelper| -> bool {
        let bytes = encode(KIND_FROM_HELPER, msg);
        write_all_overlapped(pipe, &bytes).is_ok()
    };

    let mut last_desktop = follow_input_desktop().unwrap_or_else(|| "Default".to_string());
    let mut input = WinInputOps::new();
    let mut displays: HashMap<u32, DisplayState> = HashMap::new();
    let mut got_hello = false;

    'main: loop {
        // Drain all queued commands without blocking when capturing, else block briefly.
        let wait = if displays.is_empty() {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(5)
        };
        match cmd_rx.recv_timeout(wait) {
            Ok(mut msg) => {
                // Handle first message and any already queued messages.
                loop {
                    match msg {
                        ToHelper::Hello { v } => {
                            if v != HELPER_V {
                                let _ = send(&FromHelper::Error {
                                    text: format!("unsupported helper version {v}"),
                                });
                                break 'main;
                            }
                            got_hello = true;
                            if !send(&FromHelper::Ready {
                                v: HELPER_V,
                                desktop: last_desktop.clone(),
                            }) {
                                break 'main;
                            }
                        }
                        ToHelper::Capture { display, on } => {
                            if on {
                                if let std::collections::hash_map::Entry::Vacant(slot) =
                                    displays.entry(display)
                                {
                                    match feed.open(display) {
                                        Ok(()) => {
                                            slot.insert(DisplayState {
                                                surface: None,
                                                seq: 0,
                                                pending_ack: false,
                                            });
                                        }
                                        Err(e) => {
                                            let _ = send(&FromHelper::Error { text: e });
                                        }
                                    }
                                }
                            } else {
                                feed.close(display);
                                displays.remove(&display);
                            }
                        }
                        ToHelper::Ack { display, seq } => {
                            if let Some(st) = displays.get_mut(&display) {
                                if st.seq == seq {
                                    st.pending_ack = false;
                                }
                            }
                        }
                        ToHelper::Mouse { kind, x, y, button, clicks, .. } => {
                            let _ = follow_input_desktop();
                            input.mouse(
                                mouse_kind_from_u8(kind),
                                mouse_button_from_u8(button),
                                Point::new(x, y),
                                clicks,
                            );
                        }
                        ToHelper::Scroll { x, y, dx, dy, .. } => {
                            let _ = follow_input_desktop();
                            input.scroll(Point::new(x, y), dx as f32, dy as f32);
                        }
                        ToHelper::Key { code, down, flags } => {
                            let _ = follow_input_desktop();
                            input.key(code, flags, down);
                        }
                        ToHelper::Text { mut units } => {
                            let _ = follow_input_desktop();
                            input.text(&units);
                            // Zero UTF-16 units in memory immediately after injection.
                            units.fill(0);
                        }
                        ToHelper::Release { keys, buttons } => {
                            let _ = follow_input_desktop();
                            let btns: Vec<MouseButton> =
                                buttons.into_iter().map(mouse_button_from_u8).collect();
                            input.release(&keys, &btns);
                        }
                        ToHelper::Wake => {
                            wake_lock_screen(
                                || {
                                    let _ = follow_input_desktop();
                                },
                                WinInputOps::wake_display,
                                |code, flags, down| input.key(code, flags, down),
                                thread::sleep,
                            );
                        }
                        ToHelper::Window { hwnd, op } => {
                            let _ = follow_input_desktop();
                            let h = HWND(hwnd as *mut c_void);
                            match op {
                                WindowOp::Raise => {
                                    let _ = bring_to_front(h);
                                }
                                WindowOp::Move { x, y } => {
                                    let _ = move_window_to(h, Point::new(f64::from(x), f64::from(y)));
                                }
                                WindowOp::Resize { w, h: rh } => {
                                    let _ = resize_window(h, Size::new(f64::from(w), f64::from(rh)));
                                }
                                WindowOp::Close => {
                                    let _ = close_window(h);
                                }
                            }
                        }
                    }
                    match cmd_rx.try_recv() {
                        Ok(next) => msg = next,
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => break 'main,
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break 'main,
        }

        // Track active input desktop transitions.
        if got_hello {
            if let Some(cur) = follow_input_desktop() {
                if cur != last_desktop {
                    last_desktop = cur.clone();
                    if !send(&FromHelper::Desktop { name: cur }) {
                        break 'main;
                    }
                }
            }
        }

        // Poll active display captures; never touch a display's surface while `pending_ack` is true.
        let active_ids: Vec<u32> = displays.keys().copied().collect();
        for disp in active_ids {
            let Some(st) = displays.get_mut(&disp) else {
                continue;
            };
            if st.pending_ack {
                continue;
            }
            match feed.poll(disp) {
                Ok(Some((px, dirty))) => {
                    let w = px.width as u32;
                    let h = px.height as u32;
                    let stride = px.stride as u32;
                    let need_new = st.surface.as_ref().is_none_or(|s| {
                        s.width != w || s.height != h || s.stride != stride
                    });
                    let effective_dirty = if need_new {
                        match SharedSurface::create(worker_proc, w, h, stride) {
                            Ok(surf) => {
                                let msg = FromHelper::Surface {
                                    display: disp,
                                    handle: surf.remote_handle,
                                    bytes: surf.bytes as u64,
                                    width: w,
                                    height: h,
                                    stride,
                                };
                                st.surface = Some(surf);
                                if !send(&msg) {
                                    break 'main;
                                }
                                vec![[0, 0, w, h]]
                            }
                            Err(e) => {
                                let _ = send(&FromHelper::Error {
                                    text: format!("surface create: {e}"),
                                });
                                continue;
                            }
                        }
                    } else {
                        dirty
                    };
                    if let Some(ref mut surf) = st.surface {
                        let surf_stride = surf.stride as usize;
                        copy_dirty_rects(
                            surf.as_mut_slice(),
                            surf_stride,
                            &px.bgra,
                            px.stride,
                            px.width,
                            px.height,
                            &effective_dirty,
                        );
                        st.seq += 1;
                        st.pending_ack = true;
                        if !send(&FromHelper::Frame {
                            display: disp,
                            seq: st.seq,
                            dirty: effective_dirty,
                        }) {
                            break 'main;
                        }
                    }
                }
                Ok(None) => {}
                Err(Lost::Rebuild) => {}
                Err(Lost::Gone(_)) => {
                    feed.close(disp);
                    displays.remove(&disp);
                    if !send(&FromHelper::Gone { display: disp }) {
                        break 'main;
                    }
                }
            }
        }
    }

    drop(displays);
    unsafe {
        let _ = CloseHandle(worker_proc);
        let _ = CloseHandle(pipe);
    }
    let _ = reader.join();
    0
}

/// Entry point for `rapp-host secure-helper --pipe <name>`.
pub fn run_secure_helper(args: &[String]) -> i32 {
    let mut pipe: Option<String> = None;
    #[allow(unused_mut)]
    let mut require_system = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--pipe" => {
                pipe = args.get(i + 1).cloned();
                i += 2;
            }
            #[cfg(any(test, feature = "helper-test"))]
            "--test-no-system" => {
                require_system = false;
                i += 1;
            }
            _ => i += 1,
        }
    }
    let Some(pipe_name) = pipe else {
        eprintln!("usage: rapp-host secure-helper --pipe <name>");
        return 2;
    };
    let log = Log::file(&system_log_dir(), "helper.log");
    run_with_feed(&pipe_name, require_system, Box::new(DdaFeed::new()), log)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wake_lock_screen_dismisses_curtain_and_clears_field() {
        let events = std::cell::RefCell::new(Vec::<String>::new());
        wake_lock_screen(
            || events.borrow_mut().push("desktop".into()),
            || events.borrow_mut().push("wake_display".into()),
            |code, flags, down| {
                events.borrow_mut().push(format!("key:{code:#x}:{flags:#x}:{down}"));
            },
            |d| events.borrow_mut().push(format!("sleep:{}", d.as_millis())),
        );
        assert_eq!(
            events.into_inner(),
            vec![
                "desktop",
                "wake_display",
                "sleep:80",
                "desktop",
                "key:0x31:0x0:true",
                "key:0x31:0x0:false",
                "sleep:650",
                "desktop",
                "key:0x3b:0x0:true",
                "key:0x0:0x40000:true",
                "key:0x0:0x40000:false",
                "key:0x3b:0x0:false",
                "key:0x33:0x0:true",
                "key:0x33:0x0:false",
                "sleep:120",
            ]
        );
    }
}
