//! Win32 window enumeration, elevation check, foreground/move/resize/close, and `WindowOps` (Task 4).

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use rapp_host_core::geometry::{Point, Rect, Size};
use rapp_host_core::hit_test::ScreenWindow;
use rapp_host_core::platform::{OpenedApp, RawWindow, WindowOps};
use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenElevation,
    TokenIntegrityLevel, TOKEN_ELEVATION, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcess,
    OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, EnumWindows, GetAncestor, GetClassNameW, GetClientRect,
    GetForegroundWindow, GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
    SetForegroundWindow, SetWindowPos, ShowWindow, WindowFromPoint, GA_ROOT, GWL_EXSTYLE,
    GWL_STYLE, GW_OWNER, SM_CYCAPTION, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SW_RESTORE, WM_CLOSE,
};

use crate::appid::{app_id, fallback_name, is_frame_host, same_app};
use crate::classify::{
    eligible, explorer_window_counts, is_system_surface, kind, restorable, WindowFacts,
    WS_CAPTION, WS_SYSMENU, WS_THICKFRAME,
};
use crate::helper::client::HelperSlot;
use crate::helper::proto::{ToHelper, WindowOp};
use crate::ids::window_id;
use crate::win::displays::{
    enumerate_monitors, monitor_for_pixel_rect, pixel_rect_to_points, point_to_physical,
    utf16_slice_to_string, MonitorRecord, PixelRect,
};
use crate::win::lock;

/// Non-zero synthetic PID used to represent a secure-desktop UAC/CAD cover when not locked.
pub const UAC_COVER_PID: i32 = 0x7FFF_FFFF;
pub const UAC_COVER_NAME: &str = "系统确认（UAC）";
pub const UAC_COVER_BUNDLE: &str = "consent.exe";

/// Collected facts about one eligible top-level Win32 window.
#[derive(Debug, Clone)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub id: u32,
    pub pid: u32,
    pub app_id: String,
    pub app_name: String,
    pub facts: WindowFacts,
    pub extended_px: PixelRect,
    pub window_px: PixelRect,
    pub rect_pt: Rect,
    pub title: String,
    pub resizable: bool,
    pub close_button: bool,
    pub title_bar_pt: f32,
    pub owner_id: i32,
    pub foreground: bool,
}

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Full executable path of `pid` using `PROCESS_QUERY_LIMITED_INFORMATION` (works for elevated PIDs too).
pub fn exe_path_for_pid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
            .is_ok()
    };
    let _ = unsafe { CloseHandle(handle) };
    if !ok || len == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..len as usize]))
}

pub fn app_id_for_pid(pid: u32) -> Option<String> {
    exe_path_for_pid(pid).map(|p| app_id(&p))
}

/// Reads `(FileDescription, ProductVersion/FileVersion)` from an executable's version resource.
pub fn exe_metadata(exe_path: &str) -> (Option<String>, Option<String>) {
    let wide = to_wide_null(exe_path);
    let mut handle: u32 = 0;
    let size = unsafe { GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), Some(&mut handle)) };
    if size == 0 {
        return (None, None);
    }
    let mut data = vec![0u8; size as usize];
    let ok = unsafe {
        GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            Some(handle),
            size,
            data.as_mut_ptr().cast::<c_void>(),
        )
        .is_ok()
    };
    if !ok {
        return (None, None);
    }

    // Query language + codepage translation table.
    let trans_q = to_wide_null(r"\VarFileInfo\Translation");
    let mut trans_ptr: *mut c_void = std::ptr::null_mut();
    let mut trans_len: u32 = 0;
    let mut langs: Vec<(u16, u16)> = Vec::new();
    if unsafe {
        VerQueryValueW(
            data.as_ptr().cast::<c_void>(),
            PCWSTR(trans_q.as_ptr()),
            &mut trans_ptr,
            &mut trans_len,
        )
        .as_bool()
    } && !trans_ptr.is_null()
        && trans_len >= 4
    {
        let count = (trans_len as usize) / 4;
        let pairs = unsafe { std::slice::from_raw_parts(trans_ptr as *const [u16; 2], count) };
        for &[lang, cp] in pairs {
            langs.push((lang, cp));
        }
    }
    // Common fallback codepages.
    langs.push((0x0409, 0x04B0)); // en-US Unicode
    langs.push((0x0804, 0x04B0)); // zh-CN Unicode
    langs.push((0x0409, 0x04E4)); // en-US Windows-1252

    let query_str = |key: &str| -> Option<String> {
        for &(lang, cp) in &langs {
            let path = format!(r"\StringFileInfo\{lang:04x}{cp:04x}\{key}");
            let q = to_wide_null(&path);
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len: u32 = 0;
            if unsafe {
                VerQueryValueW(
                    data.as_ptr().cast::<c_void>(),
                    PCWSTR(q.as_ptr()),
                    &mut ptr,
                    &mut len,
                )
                .as_bool()
            } && !ptr.is_null()
                && len > 0
            {
                let slice = unsafe { std::slice::from_raw_parts(ptr as *const u16, len as usize) };
                let s = utf16_slice_to_string(slice).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    };

    let desc = query_str("FileDescription");
    let ver = query_str("ProductVersion").or_else(|| query_str("FileVersion"));
    (desc, ver)
}

pub fn display_name_for_pid(pid: u32, id: &str) -> String {
    if let Some(path) = exe_path_for_pid(pid) {
        if let (Some(desc), _) = exe_metadata(&path) {
            return desc;
        }
    }
    fallback_name(id)
}

fn token_integrity_and_elevation(token: HANDLE) -> (Option<u32>, bool) {
    let mut elev = TOKEN_ELEVATION::default();
    let mut ret_len: u32 = 0;
    let elevated = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            Some((&mut elev as *mut TOKEN_ELEVATION).cast::<c_void>()),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok()
    } && elev.TokenIsElevated != 0;

    let mut needed: u32 = 0;
    let _ = unsafe { GetTokenInformation(token, TokenIntegrityLevel, None, 0, &mut needed) };
    let rid = if needed > 0 {
        let mut buf = vec![0u8; needed as usize];
        if unsafe {
            GetTokenInformation(
                token,
                TokenIntegrityLevel,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                needed,
                &mut needed,
            )
            .is_ok()
        } {
            let label = unsafe { &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL) };
            let sid = label.Label.Sid;
            if !sid.is_invalid() {
                let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
                if !count_ptr.is_null() {
                    let count = unsafe { *count_ptr };
                    if count > 0 {
                        let sub = unsafe { GetSidSubAuthority(sid, u32::from(count - 1)) };
                        if !sub.is_null() {
                            Some(unsafe { *sub })
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    (rid, elevated)
}

fn own_integrity_and_elevation() -> (u32, bool) {
    static OWN: OnceLock<(u32, bool)> = OnceLock::new();
    *OWN.get_or_init(|| {
        let mut token = HANDLE::default();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_ok() } {
            let (rid, elev) = token_integrity_and_elevation(token);
            let _ = unsafe { CloseHandle(token) };
            (rid.unwrap_or(0x2000), elev)
        } else {
            (0x2000, false)
        }
    })
}

/// True if `pid` runs at a higher integrity level / elevation than our host process (Probe H5).
///
/// `OpenProcess` / `OpenProcessToken` refusal counts as elevated per Plan D.
pub fn is_pid_elevated(pid: u32) -> bool {
    if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }
    let (own_rid, own_elev) = own_integrity_and_elevation();
    let Ok(proc_handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return true;
    };
    let mut token = HANDLE::default();
    let ok = unsafe { OpenProcessToken(proc_handle, TOKEN_QUERY, &mut token).is_ok() };
    let _ = unsafe { CloseHandle(proc_handle) };
    if !ok {
        return true;
    }
    let (rid, elev) = token_integrity_and_elevation(token);
    let _ = unsafe { CloseHandle(token) };
    if let Some(target_rid) = rid {
        if target_rid > own_rid {
            return true;
        }
    }
    elev && !own_elev
}

pub fn hwnd_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn hwnd_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn hwnd_pid(hwnd: HWND) -> u32 {
    let mut pid: u32 = 0;
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn hwnd_is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
    }
}

pub fn hwnd_rects(hwnd: HWND) -> Option<(PixelRect, PixelRect)> {
    let mut win_rc = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut win_rc).ok()? };
    let mut ext_rc = win_rc;
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut ext_rc as *mut RECT).cast::<c_void>(),
            std::mem::size_of::<RECT>() as u32,
        )
    };
    Some((
        PixelRect {
            left: ext_rc.left,
            top: ext_rc.top,
            right: ext_rc.right,
            bottom: ext_rc.bottom,
        },
        PixelRect {
            left: win_rc.left,
            top: win_rc.top,
            right: win_rc.right,
            bottom: win_rc.bottom,
        },
    ))
}

struct ChildSearch {
    host_pid: u32,
    found_pid: Option<u32>,
}

unsafe extern "system" fn enum_uwp_child_cb(child: HWND, data: LPARAM) -> BOOL {
    let search = unsafe { &mut *(data.0 as *mut ChildSearch) };
    let class = hwnd_class_name(child);
    if class == "Windows.UI.Core.CoreWindow" {
        let pid = hwnd_pid(child);
        if pid != 0 && pid != search.host_pid {
            search.found_pid = Some(pid);
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// For an `ApplicationFrameHost.exe` window, finds the real hosted UWP app's PID via its child `CoreWindow`.
pub fn uwp_real_pid(hwnd: HWND, host_pid: u32) -> Option<u32> {
    let mut search = ChildSearch { host_pid, found_pid: None };
    unsafe {
        let _ = EnumChildWindows(
            Some(hwnd),
            Some(enum_uwp_child_cb),
            LPARAM((&mut search as *mut ChildSearch) as isize),
        );
    }
    search.found_pid
}

/// Resolves `(real_pid, app_id)` for a top-level window (handling UWP `ApplicationFrameHost.exe`).
pub fn resolve_window_owner(hwnd: HWND) -> Option<(u32, String)> {
    let raw_pid = hwnd_pid(hwnd);
    let raw_id = app_id_for_pid(raw_pid)?;
    if is_frame_host(&raw_id) {
        let real_pid = uwp_real_pid(hwnd, raw_pid)?;
        let real_id = app_id_for_pid(real_pid)?;
        Some((real_pid, real_id))
    } else {
        Some((raw_pid, raw_id))
    }
}

fn title_bar_height_pt(hwnd: HWND, style: u32, extended_px: PixelRect, scale: f32) -> f32 {
    if (style & WS_CAPTION) != WS_CAPTION {
        return 0.0;
    }
    // Check if the window extends its client area into the caption (Chrome, VS Code, etc.).
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client).is_ok() } {
        let mut origin = POINT { x: client.left, y: client.top };
        if unsafe { ClientToScreen(hwnd, &mut origin).as_bool() } {
            let cap_px = origin.y - extended_px.top;
            if cap_px <= 2 {
                return 0.0;
            }
            if scale > 0.0 {
                return cap_px as f32 / scale;
            }
        }
    }
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let cap_px = unsafe { GetSystemMetrics(SM_CYCAPTION) };
    let eff_scale = if dpi > 0 { dpi as f32 / 96.0 } else { scale.max(1.0) };
    if cap_px > 0 {
        cap_px as f32 / eff_scale
    } else {
        0.0
    }
}

struct EnumState<'a> {
    filter_app: Option<&'a str>,
    monitors: &'a [MonitorRecord],
    foreground_hwnd: HWND,
    entries: Vec<WindowEntry>,
    name_cache: HashMap<u32, String>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, data: LPARAM) -> BOOL {
    let st = unsafe { &mut *(data.0 as *mut EnumState<'_>) };
    if st.entries.len() >= 256 {
        return BOOL(0);
    }
    if !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return BOOL(1);
    }
    let minimized = unsafe { IsIconic(hwnd).as_bool() };
    if minimized {
        return BOOL(1);
    }
    let cloaked = hwnd_is_cloaked(hwnd);
    if cloaked {
        return BOOL(1);
    }
    let class = hwnd_class_name(hwnd);
    if is_system_surface(&class) {
        return BOOL(1);
    }
    let Some((extended_px, window_px)) = hwnd_rects(hwnd) else {
        return BOOL(1);
    };
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 };
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    let owner_hwnd = unsafe { GetWindow(hwnd, GW_OWNER) }.unwrap_or_default();
    let has_owner = !owner_hwnd.0.is_null();
    let title = hwnd_title(hwnd);
    let facts = WindowFacts {
        class: class.clone(),
        style,
        ex_style,
        has_owner,
        visible: true,
        cloaked,
        minimized,
        width: extended_px.width(),
        height: extended_px.height(),
        title_empty: title.trim().is_empty(),
    };
    if !eligible(&facts) {
        return BOOL(1);
    }
    let Some((pid, id)) = resolve_window_owner(hwnd) else {
        return BOOL(1);
    };
    if same_app(&id, "explorer.exe") && !explorer_window_counts(&class) {
        return BOOL(1);
    }
    if let Some(filter) = st.filter_app {
        if !same_app(&id, filter) {
            return BOOL(1);
        }
    }

    let rect_pt = pixel_rect_to_points(extended_px, st.monitors);
    let scale = monitor_for_pixel_rect(extended_px, st.monitors).map_or(1.0, |m| m.scale);
    let title_bar_pt = title_bar_height_pt(hwnd, style, extended_px, scale);
    let app_name = st
        .name_cache
        .entry(pid)
        .or_insert_with(|| display_name_for_pid(pid, &id))
        .clone();
    let owner_id = if has_owner { window_id(owner_hwnd.0 as usize) as i32 } else { 0 };
    let foreground = hwnd == st.foreground_hwnd;

    st.entries.push(WindowEntry {
        hwnd: hwnd.0 as isize,
        id: window_id(hwnd.0 as usize),
        pid,
        app_id: id,
        app_name,
        facts,
        extended_px,
        window_px,
        rect_pt,
        title,
        resizable: (style & WS_THICKFRAME) != 0,
        close_button: (style & WS_SYSMENU) != 0,
        title_bar_pt,
        owner_id,
        foreground,
    });
    BOOL(1)
}

/// Lists eligible top-level windows front-to-back, optionally filtered to one app id.
pub fn enumerate_windows(filter_app: Option<&str>) -> Vec<WindowEntry> {
    let monitors = enumerate_monitors();
    let foreground_hwnd = unsafe { GetForegroundWindow() };
    let mut state = EnumState {
        filter_app,
        monitors: &monitors,
        foreground_hwnd,
        entries: Vec::new(),
        name_cache: HashMap::new(),
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_cb),
            LPARAM((&mut state as *mut EnumState<'_>) as isize),
        );
    }
    state.entries
}

struct MinimizedSearch<'a> {
    app: &'a str,
    found: Vec<isize>,
}

unsafe extern "system" fn enum_minimized_cb(hwnd: HWND, data: LPARAM) -> BOOL {
    let st = unsafe { &mut *(data.0 as *mut MinimizedSearch<'_>) };
    if st.found.len() >= 64 {
        return BOOL(0);
    }
    let minimized = unsafe { IsIconic(hwnd).as_bool() };
    if !minimized || !unsafe { IsWindowVisible(hwnd).as_bool() } {
        return BOOL(1);
    }
    let class = hwnd_class_name(hwnd);
    if is_system_surface(&class) {
        return BOOL(1);
    }
    let facts = WindowFacts {
        class: class.clone(),
        style: unsafe { GetWindowLongW(hwnd, GWL_STYLE) as u32 },
        ex_style: unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 },
        has_owner: !unsafe { GetWindow(hwnd, GW_OWNER) }.unwrap_or_default().0.is_null(),
        visible: true,
        cloaked: hwnd_is_cloaked(hwnd),
        minimized,
        width: 0,
        height: 0,
        title_empty: hwnd_title(hwnd).trim().is_empty(),
    };
    if !restorable(&facts) {
        return BOOL(1);
    }
    let Some((_, id)) = resolve_window_owner(hwnd) else {
        return BOOL(1);
    };
    if same_app(&id, "explorer.exe") && !explorer_window_counts(&class) {
        return BOOL(1);
    }
    if same_app(&id, st.app) {
        st.found.push(hwnd.0 as isize);
    }
    BOOL(1)
}

/// The app's minimized top-level windows, front to back (`enumerate_windows` leaves them out).
pub fn minimized_windows(app: &str) -> Vec<HWND> {
    let mut search = MinimizedSearch { app, found: Vec::new() };
    unsafe {
        let _ = EnumWindows(
            Some(enum_minimized_cb),
            LPARAM((&mut search as *mut MinimizedSearch<'_>) as isize),
        );
    }
    search.found.into_iter().map(|h| HWND(h as *mut c_void)).collect()
}

/// Restores the app's frontmost minimized window and brings it to the front. True when there
/// was one to restore. Never called for a probe.
pub fn restore_minimized(app: &str) -> bool {
    let Some(hwnd) = minimized_windows(app).into_iter().next() else {
        return false;
    };
    let _ = bring_to_front(hwnd);
    true
}

/// Finds the live `HWND` for a window `id` (optionally verifying it belongs to `filter_app`).
pub fn find_hwnd_by_id(id: u32, filter_app: Option<&str>) -> Option<HWND> {
    enumerate_windows(filter_app)
        .into_iter()
        .find(|w| w.id == id)
        .map(|w| HWND(w.hwnd as *mut c_void))
}

/// Returns the top-level window under a global point `at`.
pub fn top_level_hwnd_at(at: Point) -> Option<HWND> {
    let monitors = enumerate_monitors();
    let (px, py) = point_to_physical(at, &monitors);
    let h = unsafe { WindowFromPoint(POINT { x: px, y: py }) };
    if h.0.is_null() {
        return None;
    }
    let root = unsafe { GetAncestor(h, GA_ROOT) };
    let target = if !root.0.is_null() { root } else { h };
    if target.0.is_null() { None } else { Some(target) }
}

/// Brings `hwnd` to the foreground without modifying registry lock timeouts (Task 7 / Probe H5).
pub fn bring_to_front(hwnd: HWND) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    if unsafe { IsIconic(hwnd).as_bool() } {
        let _ = unsafe { ShowWindow(hwnd, SW_RESTORE) };
    }
    if unsafe { SetForegroundWindow(hwnd).as_bool() } && unsafe { GetForegroundWindow() == hwnd } {
        return true;
    }
    let fg = unsafe { GetForegroundWindow() };
    let cur_tid = unsafe { GetCurrentThreadId() };
    let fg_tid = if !fg.0.is_null() { unsafe { GetWindowThreadProcessId(fg, None) } } else { 0 };
    let tgt_tid = unsafe { GetWindowThreadProcessId(hwnd, None) };

    let attached_fg = fg_tid != 0 && fg_tid != cur_tid && unsafe { AttachThreadInput(cur_tid, fg_tid, true).as_bool() };
    let attached_tgt = tgt_tid != 0 && tgt_tid != cur_tid && tgt_tid != fg_tid
        && unsafe { AttachThreadInput(cur_tid, tgt_tid, true).as_bool() };

    let _ = unsafe { BringWindowToTop(hwnd) };
    let _ = unsafe { SetForegroundWindow(hwnd) };

    if attached_tgt {
        let _ = unsafe { AttachThreadInput(cur_tid, tgt_tid, false) };
    }
    if attached_fg {
        let _ = unsafe { AttachThreadInput(cur_tid, fg_tid, false) };
    }
    unsafe { GetForegroundWindow() == hwnd }
}

/// Moves a window so its visible extended frame lands at `origin_pt`.
pub fn move_window_to(hwnd: HWND, origin_pt: Point) -> bool {
    let Some((ext, win)) = hwnd_rects(hwnd) else {
        return false;
    };
    let monitors = enumerate_monitors();
    let (target_x, target_y) = point_to_physical(origin_pt, &monitors);
    let pad_l = ext.left - win.left;
    let pad_t = ext.top - win.top;
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            None,
            target_x - pad_l,
            target_y - pad_t,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok()
    };
    if !ok {
        return false;
    }
    let Some((after, _)) = hwnd_rects(hwnd) else {
        return true;
    };
    (after.left - target_x).abs() <= 4 && (after.top - target_y).abs() <= 4
}

/// Resizes a window so its visible extended frame becomes `size_pt`.
pub fn resize_window(hwnd: HWND, size_pt: Size) -> bool {
    let Some((ext, win)) = hwnd_rects(hwnd) else {
        return false;
    };
    let monitors = enumerate_monitors();
    let scale = monitor_for_pixel_rect(ext, &monitors).map_or(1.0, |m| m.scale);
    let pad_w = (ext.left - win.left) + (win.right - ext.right);
    let pad_h = (ext.top - win.top) + (win.bottom - ext.bottom);
    let target_w = (size_pt.width * f64::from(scale)).round() as i32 + pad_w;
    let target_h = (size_pt.height * f64::from(scale)).round() as i32 + pad_h;
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            target_w.max(1),
            target_h.max(1),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok()
    }
}

/// Politely asks `hwnd` to close via `WM_CLOSE`.
pub fn close_window(hwnd: HWND) -> bool {
    unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() }
}

/// `WindowOps` implementation for a Windows session (app or desktop).
pub struct WinWindowOps {
    target_app: Option<String>,
    helper: Option<Arc<HelperSlot>>,
    locked_override: Option<bool>,
    started: Instant,
    appeared: HashMap<u32, f64>,
    last_fg_app: Option<String>,
}

impl WinWindowOps {
    pub fn new(target_app: Option<String>) -> Self {
        Self::with_helper(target_app, None)
    }

    pub fn with_helper(target_app: Option<String>, helper: Option<Arc<HelperSlot>>) -> Self {
        Self {
            target_app,
            helper,
            locked_override: None,
            started: Instant::now(),
            appeared: HashMap::new(),
            last_fg_app: None,
        }
    }

    /// Test hook to force session lock state independent of the physical test machine.
    pub fn set_locked_override(&mut self, locked: Option<bool>) {
        self.locked_override = locked;
    }

    fn helper_window_op(&self, hwnd: HWND, op: WindowOp) -> bool {
        let Some(ref slot) = self.helper else {
            return false;
        };
        let msg = ToHelper::Window { hwnd: hwnd.0 as u64, op };
        if let Some(c) = slot.get() {
            if c.send(&msg).is_ok() {
                return true;
            }
        }
        if let Some(c) = slot.get_or_connect() {
            if c.send(&msg).is_ok() {
                return true;
            }
        }
        false
    }

    fn secure_not_locked(&self) -> bool {
        let locked = self.locked_override.unwrap_or_else(lock::is_locked);
        if locked {
            return false;
        }
        if let Some(ref slot) = self.helper {
            if slot.is_connected() {
                return slot.is_secure_desktop();
            }
        }
        !lock::input_desktop_is_default()
    }
}

impl WindowOps for WinWindowOps {
    fn list(&mut self) -> Vec<RawWindow> {
        let Some(app) = self.target_app.as_deref() else {
            return Vec::new();
        };
        let now = self.started.elapsed().as_secs_f64();
        let entries = enumerate_windows(Some(app));
        let mut live_ids = Vec::with_capacity(entries.len());
        let mut out = Vec::with_capacity(entries.len());
        for e in entries {
            live_ids.push(e.id);
            let appeared = *self.appeared.entry(e.id).or_insert(now);
            out.push(RawWindow {
                id: e.id,
                rect: e.rect_pt,
                title: e.title,
                kind: kind(&e.facts),
                resizable: e.resizable,
                close_button: e.close_button,
                title_bar: e.title_bar_pt,
                owner: e.owner_id,
                minimized: e.facts.minimized,
                foreground: e.foreground,
                appeared,
            });
        }
        self.appeared.retain(|id, _| live_ids.contains(id));
        out
    }

    fn screen(&mut self) -> Vec<ScreenWindow> {
        if self.secure_not_locked() {
            let monitors = enumerate_monitors();
            let frame = monitors
                .iter()
                .map(|m| m.frame)
                .reduce(|a, b| a.union(&b))
                .unwrap_or_else(|| Rect::new(0.0, 0.0, 1920.0, 1080.0));
            return vec![ScreenWindow {
                pid: UAC_COVER_PID,
                name: UAC_COVER_NAME.to_string(),
                layer: 0,
                alpha: 1.0,
                frame,
            }];
        }
        enumerate_windows(None)
            .into_iter()
            .map(|e| ScreenWindow {
                pid: e.pid as i32,
                name: e.app_name,
                layer: 0,
                alpha: 1.0,
                frame: e.rect_pt,
            })
            .collect()
    }

    fn raise(&mut self, id: u32) {
        if let Some(hwnd) = find_hwnd_by_id(id, self.target_app.as_deref()) {
            if is_pid_elevated(hwnd_pid(hwnd)) && self.helper_window_op(hwnd, WindowOp::Raise) {
                return;
            }
            let _ = bring_to_front(hwnd);
        }
    }

    fn close(&mut self, id: u32) {
        if let Some(hwnd) = find_hwnd_by_id(id, self.target_app.as_deref()) {
            if is_pid_elevated(hwnd_pid(hwnd)) && self.helper_window_op(hwnd, WindowOp::Close) {
                return;
            }
            let _ = close_window(hwnd);
        }
    }

    fn move_to(&mut self, id: u32, origin: Point) -> bool {
        let Some(hwnd) = find_hwnd_by_id(id, self.target_app.as_deref()) else {
            return false;
        };
        if is_pid_elevated(hwnd_pid(hwnd))
            && self.helper_window_op(
                hwnd,
                WindowOp::Move { x: origin.x.round() as i32, y: origin.y.round() as i32 },
            )
        {
            return true;
        }
        move_window_to(hwnd, origin)
    }

    fn resize(&mut self, id: u32, size: Size) {
        if let Some(hwnd) = find_hwnd_by_id(id, self.target_app.as_deref()) {
            if is_pid_elevated(hwnd_pid(hwnd))
                && self.helper_window_op(
                    hwnd,
                    WindowOp::Resize {
                        w: size.width.round() as i32,
                        h: size.height.round() as i32,
                    },
                )
            {
                return;
            }
            let _ = resize_window(hwnd, size);
        }
    }

    fn opened_app(&mut self) -> Option<OpenedApp> {
        let fg = unsafe { GetForegroundWindow() };
        if fg.0.is_null() {
            return None;
        }
        let class = hwnd_class_name(fg);
        if is_system_surface(&class) {
            return None;
        }
        let (pid, id) = resolve_window_owner(fg)?;
        if self.last_fg_app.as_deref().is_some_and(|prev| same_app(prev, &id)) {
            return None;
        }
        self.last_fg_app = Some(id.clone());
        if let Some(target) = self.target_app.as_deref() {
            if same_app(&id, target) {
                return None;
            }
        }
        let regular = !same_app(&id, "explorer.exe") || explorer_window_counts(&class);
        let name = display_name_for_pid(pid, &id);
        Some(OpenedApp { id, name, pid: pid as i32, regular })
    }
}
