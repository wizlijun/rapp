//! Monitor enumeration, DPI/coordinate conversion, computer name, and user-mode permissions (Task 3).

use std::ffi::c_void;
use std::path::PathBuf;

use rapp_host_core::desktop::{ordered_displays, DesktopDisplay};
use rapp_host_core::geometry::{Point, Rect};
use rapp_host_core::platform::{DisplayInfo, OpenError, Permissions};
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR,
    MONITORINFOEXW,
};
use windows::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSDisconnected, WTSFreeMemory, WTSGetActiveConsoleSessionId,
    WTSQuerySessionInformationW, WTS_CONNECTSTATE_CLASS, WTS_CURRENT_SERVER_HANDLE,
    WTS_CURRENT_SESSION,
};
use windows::Win32::System::StationsAndDesktops::{
    GetProcessWindowStation, GetUserObjectInformationW, UOI_NAME,
};
use windows::Win32::System::SystemInformation::{
    ComputerNamePhysicalDnsHostname, GetComputerNameExW,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, MONITORINFOF_PRIMARY, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 0x0000_0001;

/// Physical pixel rectangle `(left, top, right, bottom)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PixelRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// Complete metadata for one active display monitor.
#[derive(Debug, Clone)]
pub struct MonitorRecord {
    pub id: u32,
    pub hmonitor: isize,
    pub device_name: String,
    pub device_path: String,
    pub friendly_name: String,
    pub main: bool,
    pub pixels: PixelRect,
    pub scale: f32,
    /// Global point rectangle (`physical / scale` relative to monitor layout).
    pub frame: Rect,
}

impl MonitorRecord {
    pub fn to_desktop_display(&self) -> DesktopDisplay {
        DesktopDisplay {
            id: self.id,
            name: self.friendly_name.clone(),
            main: self.main,
            frame: self.frame,
        }
    }

    pub fn to_display_info(&self) -> DisplayInfo {
        DisplayInfo { frame: self.frame, scale: self.scale }
    }
}

pub(crate) fn utf16_slice_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

fn monitor_dpi_scale(hmon: HMONITOR) -> f32 {
    let mut dpi_x: u32 = 96;
    let mut dpi_y: u32 = 96;
    let ok = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok() };
    if ok && dpi_x > 0 {
        (dpi_x as f32 / 96.0).clamp(0.5, 8.0)
    } else {
        1.0
    }
}

fn monitor_device_info(device_name_w: &[u16]) -> (String, String) {
    let mut dd = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        EnumDisplayDevicesW(
            PCWSTR(device_name_w.as_ptr()),
            0,
            &mut dd,
            EDD_GET_DEVICE_INTERFACE_NAME,
        )
        .as_bool()
    };
    if ok {
        let path = utf16_slice_to_string(&dd.DeviceID);
        let friendly = utf16_slice_to_string(&dd.DeviceString);
        let name = if friendly.trim().is_empty() {
            utf16_slice_to_string(device_name_w)
        } else {
            friendly
        };
        (path, name)
    } else {
        let fallback = utf16_slice_to_string(device_name_w);
        (String::new(), fallback)
    }
}

unsafe extern "system" fn enum_monitor_cb(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let out = unsafe { &mut *(data.0 as *mut Vec<MonitorRecord>) };
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if !unsafe { GetMonitorInfoW(hmon, &mut info.monitorInfo as *mut _).as_bool() } {
        return BOOL(1);
    }
    let rc = info.monitorInfo.rcMonitor;
    let pixels = PixelRect { left: rc.left, top: rc.top, right: rc.right, bottom: rc.bottom };
    if pixels.width() <= 0 || pixels.height() <= 0 {
        return BOOL(1);
    }
    let main = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;
    let device_name = utf16_slice_to_string(&info.szDevice);
    let (device_path, friendly_name) = monitor_device_info(&info.szDevice);
    let id_source = if device_path.is_empty() { &device_name } else { &device_path };
    let id = crate::ids::display_id(id_source);
    let scale = monitor_dpi_scale(hmon);
    let s = f64::from(scale);
    let frame = Rect::new(
        f64::from(pixels.left) / s,
        f64::from(pixels.top) / s,
        f64::from(pixels.width()) / s,
        f64::from(pixels.height()) / s,
    );
    out.push(MonitorRecord {
        id,
        hmonitor: hmon.0 as isize,
        device_name,
        device_path,
        friendly_name,
        main,
        pixels,
        scale,
        frame,
    });
    BOOL(1)
}

/// Enumerates active displays once per mirror set, ordered primary first, then left-to-right, top-to-bottom.
pub fn enumerate_monitors() -> Vec<MonitorRecord> {
    let mut raw: Vec<MonitorRecord> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(enum_monitor_cb),
            LPARAM((&mut raw as *mut Vec<MonitorRecord>) as isize),
        );
    }
    // Deduplicate mirrored displays sharing the exact same pixel bounds (preferring primary).
    raw.sort_by_key(|m| !m.main);
    let mut unique: Vec<MonitorRecord> = Vec::new();
    for m in raw {
        if !unique.iter().any(|u| u.pixels == m.pixels) {
            unique.push(m);
        }
    }
    // Order matching `host_core::desktop::ordered_displays`.
    let ordered = ordered_displays(unique.iter().map(MonitorRecord::to_desktop_display).collect());
    let mut result = Vec::with_capacity(unique.len());
    for d in ordered {
        if let Some(pos) = unique.iter().position(|m| m.id == d.id) {
            result.push(unique.remove(pos));
        }
    }
    result.extend(unique);
    result
}

/// Finds a monitor by `display_id` (or the primary monitor when `None`).
pub fn find_monitor(display_id: Option<u32>) -> Option<MonitorRecord> {
    let monitors = enumerate_monitors();
    match display_id {
        Some(id) => monitors.into_iter().find(|m| m.id == id),
        None => monitors.iter().find(|m| m.main).cloned().or_else(|| monitors.into_iter().next()),
    }
}

/// Finds the monitor holding the centre of `rect_px` (or primary monitor fallback).
pub fn monitor_for_pixel_rect(rect: PixelRect, monitors: &[MonitorRecord]) -> Option<&MonitorRecord> {
    let cx = rect.left + rect.width() / 2;
    let cy = rect.top + rect.height() / 2;
    monitors
        .iter()
        .find(|m| cx >= m.pixels.left && cx < m.pixels.right && cy >= m.pixels.top && cy < m.pixels.bottom)
        .or_else(|| monitors.iter().find(|m| m.main))
        .or_else(|| monitors.first())
}

/// Converts a physical pixel rectangle into global points using the monitor containing its centre.
pub fn pixel_rect_to_points(rect: PixelRect, monitors: &[MonitorRecord]) -> Rect {
    let Some(m) = monitor_for_pixel_rect(rect, monitors) else {
        return Rect::new(
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.width()),
            f64::from(rect.height()),
        );
    };
    let s = f64::from(m.scale);
    Rect::new(
        m.frame.min_x() + f64::from(rect.left - m.pixels.left) / s,
        m.frame.min_y() + f64::from(rect.top - m.pixels.top) / s,
        f64::from(rect.width()) / s,
        f64::from(rect.height()) / s,
    )
}

/// Converts a global point into physical screen pixels.
pub fn point_to_physical(pt: Point, monitors: &[MonitorRecord]) -> (i32, i32) {
    let mon = monitors
        .iter()
        .find(|m| m.frame.contains_point(pt))
        .or_else(|| monitors.iter().find(|m| m.main))
        .or_else(|| monitors.first());
    if let Some(m) = mon {
        let s = f64::from(m.scale);
        let px = m.pixels.left + ((pt.x - m.frame.min_x()) * s).round() as i32;
        let py = m.pixels.top + ((pt.y - m.frame.min_y()) * s).round() as i32;
        (px, py)
    } else {
        (pt.x.round() as i32, pt.y.round() as i32)
    }
}

/// Virtual desktop bounds in physical pixels `(left, top, width, height)`.
pub fn virtual_screen_pixels() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        )
    }
}

/// Current window station name (e.g. `"WinSta0"` on an interactive desktop).
fn window_station_name() -> Option<String> {
    let hwinsta = unsafe { GetProcessWindowStation() }.ok()?;
    let mut buf = [0u16; 128];
    let mut needed: u32 = 0;
    let ok = unsafe {
        GetUserObjectInformationW(
            windows::Win32::Foundation::HANDLE(hwinsta.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            (buf.len() * 2) as u32,
            Some(&mut needed),
        )
        .is_ok()
    };
    if !ok {
        return None;
    }
    Some(utf16_slice_to_string(&buf))
}

/// True when our session is disconnected and not on the active console.
fn is_session_disconnected() -> bool {
    let pid = unsafe { GetCurrentProcessId() };
    let mut our_session: u32 = 0;
    if unsafe { ProcessIdToSessionId(pid, &mut our_session).is_err() } {
        return false;
    }
    let console = unsafe { WTSGetActiveConsoleSessionId() };
    if console == our_session {
        return false;
    }
    let mut ptr: windows::core::PWSTR = windows::core::PWSTR::null();
    let mut bytes: u32 = 0;
    let ok = unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            windows::Win32::System::RemoteDesktop::WTSConnectState,
            &mut ptr,
            &mut bytes,
        )
        .is_ok()
    };
    if !ok || ptr.0.is_null() {
        return false;
    }
    let state = if (bytes as usize) >= std::mem::size_of::<WTS_CONNECTSTATE_CLASS>() {
        unsafe { *(ptr.0 as *const WTS_CONNECTSTATE_CLASS) }
    } else {
        WTS_CONNECTSTATE_CLASS(0)
    };
    unsafe { WTSFreeMemory(ptr.0.cast::<c_void>()) };
    state == WTSDisconnected
}

/// Computes the user-mode `Permissions` struct (spec §6.1, Plan D Task 3).
pub fn check_permissions() -> Permissions {
    let winsta = window_station_name();
    if !winsta.as_deref().is_some_and(|n| n.eq_ignore_ascii_case("WinSta0")) {
        return Permissions {
            screen_recording: false,
            accessibility: true,
            platform: "windows".to_string(),
            applications: true,
            error: Some(OpenError::NotInteractive),
        };
    }
    if is_session_disconnected() {
        return Permissions {
            screen_recording: false,
            accessibility: true,
            platform: "windows".to_string(),
            applications: true,
            error: Some(OpenError::SessionDisconnected),
        };
    }
    if enumerate_monitors().is_empty() {
        return Permissions {
            screen_recording: false,
            accessibility: true,
            platform: "windows".to_string(),
            applications: true,
            error: Some(OpenError::NoDisplay),
        };
    }
    Permissions {
        screen_recording: true,
        accessibility: true,
        platform: "windows".to_string(),
        applications: true,
        error: None,
    }
}

/// Host computer name for desktop window titles.
pub fn computer_name() -> String {
    let mut size: u32 = 256;
    let mut buf = vec![0u16; size as usize];
    if unsafe {
        GetComputerNameExW(
            ComputerNamePhysicalDnsHostname,
            Some(windows::core::PWSTR(buf.as_mut_ptr())),
            &mut size,
        )
        .is_ok()
    } {
        let name = String::from_utf16_lossy(&buf[..size as usize]);
        if !name.trim().is_empty() {
            return name;
        }
    }
    std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows".to_string())
}

/// Resolves the rApp data root matching `rapp_net::config::home()`.
pub fn data_root() -> PathBuf {
    if let Some(h) = std::env::var_os("RAPP_HOME").filter(|v| !v.is_empty()) {
        return PathBuf::from(h);
    }
    let user = std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let config_dir = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| user.clone())
        .join("rapp");
    if let Ok(text) = std::fs::read_to_string(config_dir.join("data-root")) {
        if let Some(line) = text.lines().next().map(str::trim) {
            let b = line.as_bytes();
            let abs = line.starts_with('/')
                || line.starts_with("\\\\")
                || (b.len() >= 3
                    && b[0].is_ascii_alphabetic()
                    && b[1] == b':'
                    && (b[2] == b'\\' || b[2] == b'/'));
            if abs {
                return PathBuf::from(line);
            }
        }
    }
    user.join("rapp")
}
